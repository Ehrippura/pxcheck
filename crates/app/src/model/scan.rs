//! 掃描工作階段：選定的資料夾、設定、分析的狀態與結果、目前選取的群組、
//! 使用者的保留／刪除標記，以及把標記刪除的檔案移到資源回收筒。
//!
//! 這裡只保存狀態、執行工作，不產生任何介面文字；錯誤以型別保存，
//! 由畫面在顯示時翻譯，切換語系後就能以新語言重新顯示。

use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Entity, EventEmitter, SharedString, Task};
use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{
    AnalyzeOptions, Group, Progress, ScanOptions, Sensitivity, analyze, find_groups,
};

use super::disposal::{DisposalJob, DisposalSummary, Finished};
use super::progress::ProgressRelay;
use super::results::ScanResults;
use super::review::{DisposalPlan, GroupAction, Mark, Marks};
use super::thumbnails::Thumbnails;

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
    /// 正在把標記刪除的檔案移到資源回收筒。
    Disposing {
        done: usize,
        total: usize,
    },
}

/// 需要畫面回應的事件。
pub enum ScanEvent {
    /// 移到資源回收筒完成（或中途停止）。
    Disposed(Rc<DisposalSummary>),
    /// 無法開始處理。
    DisposalNotStarted(Rc<io::Error>),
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

/// 進行中的移到資源回收筒。
struct Disposal {
    job: DisposalJob,
    _poll: Task<()>,
}

pub struct Scan {
    folder: Option<PathBuf>,
    recursive: bool,
    sensitivity: Sensitivity,
    hasher: Arc<dyn PerceptualHasher>,
    state: ScanState,
    results: Option<ScanResults>,
    selection: Option<Selection>,
    thumbnails: Entity<Thumbnails>,
    marks: Marks,
    run: Option<Run>,
    regroup: Option<Task<()>>,
    disposal: Option<Disposal>,
}

impl EventEmitter<ScanEvent> for Scan {}

impl Scan {
    pub fn new(cx: &mut Context<Self>) -> Self {
        Self {
            folder: None,
            recursive: true,
            sensitivity: Sensitivity::default(),
            hasher: Arc::from(perceptual::default_hasher()),
            state: ScanState::Idle,
            results: None,
            selection: None,
            thumbnails: cx.new(|_| Thumbnails::default()),
            marks: Marks::default(),
            run: None,
            regroup: None,
            disposal: None,
        }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn recursive(&self) -> bool {
        self.recursive
    }

    pub fn sensitivity(&self) -> Sensitivity {
        self.sensitivity
    }

    pub fn state(&self) -> &ScanState {
        &self.state
    }

    /// 正在分析或移動檔案。這段期間不能換資料夾或改設定。
    pub fn is_busy(&self) -> bool {
        matches!(
            self.state,
            ScanState::Running(_) | ScanState::Disposing { .. }
        )
    }

    fn is_disposing(&self) -> bool {
        matches!(self.state, ScanState::Disposing { .. })
    }

    /// 分析完成時的結果。
    pub fn results(&self) -> Option<&ScanResults> {
        match self.state {
            ScanState::Done => self.results.as_ref(),
            _ => None,
        }
    }

    pub fn selection(&self) -> Option<Selection> {
        self.selection
    }

    pub fn selected_group(&self) -> Option<&Group> {
        match self.selection? {
            Selection::Group(index) => self.results()?.group(index),
            Selection::Failures => None,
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
        }
        self.folder = Some(folder);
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
        self.state = ScanState::Running(None);
        self.thumbnails
            .update(cx, |thumbnails, cx| thumbnails.clear(cx));

        let cancel = Arc::new(AtomicBool::new(false));
        let relay = Arc::new(ProgressRelay::default());
        let options = AnalyzeOptions {
            scan: ScanOptions {
                recursive: self.recursive,
            },
            threshold: Some(self.sensitivity.threshold(self.hasher.as_ref())),
        };

        let job = cx.background_executor().spawn({
            let (folder, hasher, cancel, relay) = (
                folder.clone(),
                self.hasher.clone(),
                cancel.clone(),
                relay.clone(),
            );
            async move {
                analyze(&folder, &options, hasher.as_ref(), &cancel, &|progress| {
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
            _ => {}
        }
    }

    /// 切換是否包含子資料夾。已選資料夾時會重新分析。
    pub fn set_recursive(&mut self, recursive: bool, cx: &mut Context<Self>) {
        if self.recursive == recursive || self.is_disposing() {
            return;
        }
        self.recursive = recursive;
        if self.folder.is_some() {
            self.rescan(cx);
        } else {
            cx.notify();
        }
    }

    /// 切換寬嚴程度。已有結果時只重新分組，不需要重新讀檔。
    pub fn set_sensitivity(&mut self, sensitivity: Sensitivity, cx: &mut Context<Self>) {
        if self.sensitivity == sensitivity || self.is_disposing() {
            return;
        }
        self.sensitivity = sensitivity;
        self.regroup_if_needed(cx);
        cx.notify();
    }

    pub fn select(&mut self, selection: Selection, cx: &mut Context<Self>) {
        if self.selection != Some(selection) {
            self.selection = Some(selection);
            self.load_thumbnails(cx);
            cx.notify();
        }
    }

    /// 設定一張圖的決定；`None` 表示清除。
    pub fn mark(&mut self, path: &Path, mark: Option<Mark>, cx: &mut Context<Self>) {
        if self.results().is_some() {
            self.marks.set(path, mark);
            cx.notify();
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

    /// 目前標記刪除的檔案。
    pub fn disposal_plan(&self) -> Option<DisposalPlan> {
        let plan = self.marks.plan(self.results()?);
        (!plan.is_empty()).then_some(plan)
    }

    /// 把 `plan` 中的檔案移到資源回收筒。完成後以剩下的圖片重新分組，並發出
    /// [`ScanEvent::Disposed`]。
    pub fn dispose(&mut self, plan: &DisposalPlan, cx: &mut Context<Self>) {
        let Some(results) = self.results() else {
            return;
        };
        if plan.is_empty() {
            return;
        }
        let images = results.images().clone();
        let threshold = self.sensitivity.threshold(self.hasher.as_ref());
        let job = match DisposalJob::start(plan.items.clone(), images, threshold) {
            Ok(job) => job,
            Err(err) => {
                cx.emit(ScanEvent::DisposalNotStarted(Rc::new(err)));
                return;
            }
        };

        // 處理完會以新的門檻重新分組
        self.regroup = None;
        self.state = ScanState::Disposing {
            done: 0,
            total: job.total(),
        };
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
                let polling = this.update(cx, |this, cx| this.poll_disposal(cx));
                if !matches!(polling, Ok(true)) {
                    break;
                }
            }
        });
        self.disposal = Some(Disposal { job, _poll: poll });
        cx.notify();
    }

    /// 更新進度；完成時套用結果。回傳是否還要繼續檢查。
    fn poll_disposal(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(disposal) = &self.disposal else {
            return false;
        };
        if let Some(finished) = disposal.job.take_finished() {
            self.disposal = None;
            self.finish_disposal(finished, cx);
            return false;
        }
        let current = disposal.job.done();
        if let ScanState::Disposing { done, .. } = &mut self.state
            && *done != current
        {
            *done = current;
            cx.notify();
        }
        true
    }

    fn finish_disposal(&mut self, finished: Finished, cx: &mut Context<Self>) {
        let Finished {
            summary,
            removed,
            images,
            groups,
            threshold,
        } = finished;

        // 盡量停在原本看的那組；那組已經不在時停在同樣的位置
        let previous = match self.selection {
            Some(Selection::Group(index)) => self.results.as_ref().and_then(|results| {
                let group = results.group(index)?;
                let keep = results.image(group.keep()).file.path.clone();
                Some((index, keep))
            }),
            _ => None,
        };

        if let Some(results) = &mut self.results {
            results.remove_files(&removed, images, groups, threshold);
        }
        for path in &removed {
            self.marks.set(path, None);
        }
        self.state = ScanState::Done;

        if self.selection != Some(Selection::Failures)
            && let Some(results) = &self.results
        {
            let count = results.groups().len();
            self.selection = previous
                .and_then(|(index, keep)| {
                    results
                        .group_containing_path(&keep)
                        .or(Some(index.min(count.saturating_sub(1))))
                })
                .or(Some(0))
                .filter(|_| count > 0)
                .map(Selection::Group);
        }
        self.load_thumbnails(cx);
        cx.emit(ScanEvent::Disposed(Rc::new(summary)));
        cx.notify();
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
        result: Result<pxcheck_core::Analysis, pxcheck_core::Error>,
        cx: &mut Context<Self>,
    ) {
        self.run = None;
        self.state = match result {
            Ok(analysis) => {
                self.results = Some(ScanResults::new(folder, analysis));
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
        let threshold = self.sensitivity.threshold(self.hasher.as_ref());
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

    /// 選取包含 `image` 的群組；沒有時選第一組。看的是無法處理的檔案時不變。
    fn select_first_group(&mut self, image: Option<usize>, cx: &mut Context<Self>) {
        if self.selection == Some(Selection::Failures) && self.results().is_some() {
            return;
        }
        self.selection = self.results().and_then(|results| {
            let index = image
                .and_then(|image| results.group_containing(image))
                .unwrap_or(0);
            (index < results.groups().len()).then_some(Selection::Group(index))
        });
        self.load_thumbnails(cx);
    }

    /// 載入目前群組的縮圖，並預先載入下一組。
    fn load_thumbnails(&mut self, cx: &mut Context<Self>) {
        let mut paths = Vec::new();
        if let (Some(results), Some(Selection::Group(index))) = (self.results(), self.selection) {
            for group in [results.group(index), results.group(index + 1)]
                .into_iter()
                .flatten()
            {
                paths.extend(results.member_paths(group));
            }
        }
        self.thumbnails
            .update(cx, |thumbnails, cx| thumbnails.show(&paths, cx));
    }
}
