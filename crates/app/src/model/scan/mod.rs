//! 掃描工作階段：選定的資料夾、設定、分析的狀態與結果、目前選取的群組、
//! 使用者的保留／刪除標記，以及移走標記刪除的檔案與復原。
//!
//! 設定改變時立即存檔，下次開啟時沿用。
//!
//! 選取與預覽見 `navigation.rs`，移走檔案與復原見 `disposing.rs`。
//!
//! 這裡只保存狀態、執行工作，不產生任何介面文字；錯誤以型別保存，
//! 由畫面在顯示時翻譯，切換語系後就能以新語言重新顯示。

mod disposing;
mod navigation;

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Entity, EventEmitter, SharedString, Task};
use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{
    Analysis, AnalyzeOptions, Group, GroupOrder, HashCache, Progress, ScanOptions, Sensitivity,
    analyze, find_groups,
};

use super::appearance::Appearance;
use super::disposal::{DisposalMethod, DisposalSummary, duplicates_dir};
use super::language::Language;
use super::paths;
use super::preview::Preview;
use super::progress::ProgressRelay;
use super::restore::{LastDisposal, RestoreSummary};
use super::results::ScanResults;
use super::review::{GroupAction, Mark, Marks};
use super::settings::Settings;
use super::thumbnails::Thumbnails;
use disposing::{Disposal, Restore};

/// 畫面更新進度的間隔。
const PROGRESS_INTERVAL: Duration = Duration::from_millis(100);

/// 掃描失敗的原因。
#[derive(Clone, Debug)]
pub enum ScanError {
    /// 系統的資料夾選擇視窗無法開啟（附上平台回報的訊息）。
    Dialog(SharedString),
    /// 讀取資料夾時發生 I/O 錯誤。
    Io(Arc<io::Error>),
}

#[derive(Clone, Debug)]
pub enum ScanState {
    /// 還沒選資料夾。
    Idle,
    /// 分析中；剛開始、還沒有進度回報時為 `None`。
    Running(Option<Progress>),
    /// 分析完成，結果見 [`Scan::results`]。
    Done,
    Cancelled,
    Failed(ScanError),
    /// 正在移走標記刪除的檔案。
    Disposing {
        method: DisposalMethod,
        done: usize,
        total: usize,
    },
    /// 正在把上一次移走的檔案放回原處，完成後重新分析。
    Restoring,
}

/// 需要畫面回應的事件。
pub enum ScanEvent {
    /// 移走檔案完成（或中途停止）。
    Disposed(Rc<DisposalSummary>),
    /// 復原完成。
    Restored(Rc<RestoreSummary>),
    /// 無法開始移走或復原（例如無法建立執行緒），檔案都沒有動。
    NotStarted(Rc<io::Error>),
}

/// 右側內容區顯示的項目。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Selection {
    Group(usize),
    Failures,
}

/// 進行中的分析。丟棄時通知背景工作停止。
struct Run {
    cancel: Arc<AtomicBool>,
    _task: Task<()>,
    _progress: Task<()>,
}

impl Drop for Run {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub struct Scan {
    folder: Option<PathBuf>,
    settings: Settings,
    hasher: Arc<dyn PerceptualHasher>,
    state: ScanState,
    results: Option<ScanResults>,
    selection: Option<Selection>,
    /// 目前的圖片在選取的群組中的位置，見 `navigation.rs`。
    member: usize,
    thumbnails: Entity<Thumbnails>,
    preview: Entity<Preview>,
    marks: Marks,
    run: Option<Run>,
    regroup: Option<Task<()>>,
    disposal: Option<Disposal>,
    /// 上一次移走的檔案，可以復原。換資料夾或再移一次時取代。
    last_disposal: Option<LastDisposal>,
    restore: Option<Restore>,
}

impl EventEmitter<ScanEvent> for Scan {}

impl Scan {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            folder: None,
            settings: Settings::load(),
            hasher: Arc::from(perceptual::default_hasher()),
            state: ScanState::Idle,
            results: None,
            selection: None,
            member: 0,
            thumbnails: cx.new(|_| Thumbnails::default()),
            preview: cx.new(|_| Preview::default()),
            marks: Marks::default(),
            run: None,
            regroup: None,
            disposal: None,
            last_disposal: None,
            restore: None,
        }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn recursive(&self) -> bool {
        self.settings.recursive
    }

    pub fn sensitivity(&self) -> Sensitivity {
        self.settings.sensitivity
    }

    pub fn order(&self) -> GroupOrder {
        self.settings.order
    }

    /// 上次分析的資料夾，讓使用者可以直接再開一次。
    pub fn last_folder(&self) -> Option<&Path> {
        self.settings.last_folder.as_deref()
    }

    pub fn appearance(&self) -> Appearance {
        self.settings.appearance
    }

    pub fn language(&self) -> Language {
        self.settings.language
    }

    pub fn state(&self) -> &ScanState {
        &self.state
    }

    /// 正在分析、移動或復原檔案。這段期間不能換資料夾或改設定。
    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            ScanState::Running(_) | ScanState::Disposing { .. } | ScanState::Restoring
        )
    }

    /// 正在移動或復原檔案，不能中斷去做別的事。
    fn is_disposing(&self) -> bool {
        matches!(
            self.state,
            ScanState::Disposing { .. } | ScanState::Restoring
        )
    }

    /// 分析完成時的結果。
    pub fn results(&self) -> Option<&ScanResults> {
        match self.state {
            ScanState::Done => self.results.as_ref(),
            _ => None,
        }
    }

    pub fn thumbnails(&self) -> &Entity<Thumbnails> {
        &self.thumbnails
    }

    pub fn marks(&self) -> &Marks {
        &self.marks
    }

    /// 選定資料夾並開始分析。換成別的資料夾時清除所有標記。
    pub fn open(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        if self.is_disposing() {
            return;
        }
        if self.folder.as_ref() != Some(&folder) {
            self.marks.clear();
            self.last_disposal = None;
        }
        self.folder = Some(folder.clone());
        if self.settings.last_folder.as_ref() != Some(&folder) {
            self.settings.last_folder = Some(folder);
            self.save_settings();
        }
        self.rescan(cx);
    }

    /// 重新分析目前的資料夾，取代進行中的分析。標記會保留。
    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
        if self.is_disposing() {
            return;
        }
        self.run = None;
        self.regroup = None;
        self.results = None;
        self.selection = None;
        self.member = 0;
        self.state = ScanState::Running(None);
        self.thumbnails
            .update(cx, |thumbnails, cx| thumbnails.clear(cx));
        self.close_preview(cx);

        let cancel = Arc::new(AtomicBool::new(false));
        let relay = Arc::new(ProgressRelay::default());
        let options = AnalyzeOptions {
            scan: ScanOptions {
                recursive: self.settings.recursive,
                // 移到 _duplicates 的檔案不再列入分析
                exclude: vec![duplicates_dir(&folder)],
            },
            threshold: Some(self.threshold()),
        };

        let job = cx.background_executor().spawn({
            let (folder, hasher, cancel, relay) = (
                folder.clone(),
                self.hasher.clone(),
                cancel.clone(),
                relay.clone(),
            );
            async move {
                analyze_cached(&folder, &options, hasher.as_ref(), &cancel, &|progress| {
                    relay.report(progress)
                })
            }
        });
        let task = cx.spawn(async move |this, cx| {
            let result = job.await;
            this.update(cx, |this, cx| this.finish(folder, result, cx))
                .ok();
        });
        let progress = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
                let latest = relay.latest();
                let running = this.update(cx, |this, cx| match &mut this.state {
                    ScanState::Running(progress) => {
                        if *progress != latest {
                            *progress = latest;
                            cx.notify();
                        }
                        true
                    }
                    _ => false,
                });
                if !matches!(running, Ok(true)) {
                    break;
                }
            }
        });

        self.run = Some(Run {
            cancel,
            _task: task,
            _progress: progress,
        });
        cx.notify();
    }

    /// 取消進行中的分析；移動檔案時在目前的檔案處理完後停止。
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        match self.state {
            ScanState::Running(_) => {
                self.run = None;
                self.state = ScanState::Cancelled;
                cx.notify();
            }
            ScanState::Disposing { .. } => {
                if let Some(disposal) = &self.disposal {
                    disposal.job.cancel();
                }
            }
            // 復原很快，而且中途停下會讓檔案一半在原處、一半在別處
            ScanState::Restoring => {}
            _ => {}
        }
    }

    /// 切換是否包含子資料夾。已選資料夾時會重新分析。
    pub fn set_recursive(&mut self, recursive: bool, cx: &mut Context<Self>) {
        if self.settings.recursive == recursive || self.is_disposing() {
            return;
        }
        self.settings.recursive = recursive;
        self.save_settings();
        if self.folder.is_some() {
            self.rescan(cx);
        } else {
            cx.notify();
        }
    }

    /// 切換寬嚴程度。已有結果時只重新分組，不需要重新讀檔。
    pub fn set_sensitivity(&mut self, sensitivity: Sensitivity, cx: &mut Context<Self>) {
        if self.settings.sensitivity == sensitivity || self.is_disposing() {
            return;
        }
        self.settings.sensitivity = sensitivity;
        self.save_settings();
        self.regroup_if_needed(cx);
        cx.notify();
    }

    /// 換淺色／深色。只記下設定，套用主題見 `theme.rs`。分析或移動檔案時也可以換。
    pub fn set_appearance(&mut self, appearance: Appearance, cx: &mut Context<Self>) {
        if self.settings.appearance == appearance {
            return;
        }
        self.settings.appearance = appearance;
        self.save_settings();
        cx.notify();
    }

    /// 換介面語言。只記下設定，套用見 `commands::set_language`。分析或移動檔案時也可以換：
    /// 狀態與錯誤都以型別保存，畫面重繪時就以新的語言顯示。
    pub fn set_language(&mut self, language: Language, cx: &mut Context<Self>) {
        if self.settings.language == language {
            return;
        }
        self.settings.language = language;
        self.save_settings();
        cx.notify();
    }

    /// 換群組的排列方式，停在原本看的那組。
    pub fn set_order(&mut self, order: GroupOrder, cx: &mut Context<Self>) {
        if self.settings.order == order {
            return;
        }
        self.settings.order = order;
        self.save_settings();
        let previous = self.selected_group().map(Group::keep);
        if let Some(results) = &mut self.results {
            results.set_order(order);
            self.select_first_group(previous, cx);
        }
        cx.notify();
    }

    /// 設定一張圖的決定；`None` 表示清除。
    pub fn mark(&mut self, path: &Path, mark: Option<Mark>, cx: &mut Context<Self>) {
        if self.results().is_some() {
            self.marks.set(path, mark);
            cx.notify();
        }
    }

    /// 目前的圖片標記為 `mark`；已經是 `mark` 時取消。
    pub fn toggle_current_mark(&mut self, mark: Mark, cx: &mut Context<Self>) {
        let Some(path) = self.current_path().map(Path::to_path_buf) else {
            return;
        };
        let next = (self.marks.get(&path) != Some(mark)).then_some(mark);
        self.mark(&path, next, cx);
    }

    /// 對選取的群組做決定，見 [`Scan::mark_group`]。
    pub fn mark_selected_group(&mut self, action: GroupAction, cx: &mut Context<Self>) {
        if let Some(Selection::Group(index)) = self.selection {
            self.mark_group(index, action, cx);
        }
    }

    /// 對整組做決定。保留建議的或全部保留之後跳到下一組，方便逐組檢查。
    pub fn mark_group(&mut self, index: usize, action: GroupAction, cx: &mut Context<Self>) {
        let (ScanState::Done, Some(results)) = (&self.state, &self.results) else {
            return;
        };
        let Some(group) = results.group(index) else {
            return;
        };
        self.marks.apply(group, results, action);
        let next = index + 1;
        if action != GroupAction::Clear && next < results.groups().len() {
            self.select(Selection::Group(next), cx);
        }
        cx.notify();
    }

    /// 所有還沒處理過、內容完全相同的群組：保留建議的那張，其餘標記刪除。
    pub fn resolve_identical(&mut self, cx: &mut Context<Self>) {
        let (ScanState::Done, Some(results)) = (&self.state, &self.results) else {
            return;
        };
        if self.marks.resolve_identical(results) > 0 {
            cx.notify();
        }
    }

    /// 記錄在開始分析前就發生的錯誤（例如資料夾選擇視窗無法開啟）。
    pub fn fail(&mut self, error: ScanError, cx: &mut Context<Self>) {
        self.run = None;
        self.state = ScanState::Failed(error);
        cx.notify();
    }

    fn finish(
        &mut self,
        folder: PathBuf,
        result: Result<Analysis, pxcheck_core::Error>,
        cx: &mut Context<Self>,
    ) {
        self.run = None;
        self.state = match result {
            Ok(analysis) => {
                self.results = Some(ScanResults::new(folder, analysis, self.settings.order));
                ScanState::Done
            }
            Err(pxcheck_core::Error::Root { source, .. }) => {
                ScanState::Failed(ScanError::Io(Arc::new(source)))
            }
            Err(pxcheck_core::Error::Cancelled) => ScanState::Cancelled,
        };
        self.select_first_group(None, cx);
        // 分析期間若改了寬嚴程度，結果的門檻會不同
        self.regroup_if_needed(cx);
        cx.notify();
    }

    fn regroup_if_needed(&mut self, cx: &mut Context<Self>) {
        let Some(results) = &self.results else {
            return;
        };
        let threshold = self.threshold();
        if results.threshold() == threshold {
            self.regroup = None;
            return;
        }

        let images = results.images().clone();
        let job = cx
            .background_executor()
            .spawn(async move { find_groups(&images, threshold) });
        self.regroup = Some(cx.spawn(async move |this, cx| {
            let groups = job.await;
            this.update(cx, |this, cx| {
                // 換群組後盡量停在原本看的那張圖所在的群組
                let previous = this.selected_group().map(Group::keep);
                if let Some(results) = &mut this.results {
                    results.set_groups(groups, threshold);
                }
                this.regroup = None;
                this.select_first_group(previous, cx);
                cx.notify();
            })
            .ok();
        }));
    }

    fn threshold(&self) -> u32 {
        self.settings.sensitivity.threshold(self.hasher.as_ref())
    }

    /// 設定無法寫入時只影響下次開啟，不打斷使用者。
    fn save_settings(&self) {
        let _ = self.settings.save();
    }
}

/// 分析資料夾，使用並更新雜湊快取。
///
/// 快取只影響速度：無法讀取或寫入時照常分析，不通知使用者。
fn analyze_cached(
    folder: &Path,
    options: &AnalyzeOptions,
    hasher: &dyn PerceptualHasher,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Analysis, pxcheck_core::Error> {
    let path = paths::hash_cache(hasher.id());
    let mut cache = path
        .as_deref()
        .and_then(|path| HashCache::load(path, hasher).ok());
    let result = analyze(folder, options, hasher, cache.as_mut(), cancel, progress);
    if let (Ok(_), Some(cache), Some(path)) = (&result, &cache, &path) {
        let _ = cache.save(path);
    }
    result
}
