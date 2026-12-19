//! 掃描工作階段：選定的資料夾、設定、分析的狀態與結果、目前選取的群組。
//!
//! 這裡只保存狀態、執行工作，不產生任何介面文字；錯誤以型別保存，
//! 由畫面在顯示時翻譯，切換語系後就能以新語言重新顯示。

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use gpui_kit::{AppContext as _, Context, Entity, SharedString, Task};
use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{
    AnalyzeOptions, Group, Progress, ScanOptions, Sensitivity, analyze, find_groups,
};

use super::progress::ProgressRelay;
use super::results::ScanResults;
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
    recursive: bool,
    sensitivity: Sensitivity,
    hasher: Arc<dyn PerceptualHasher>,
    state: ScanState,
    results: Option<ScanResults>,
    selection: Option<Selection>,
    thumbnails: Entity<Thumbnails>,
    run: Option<Run>,
    regroup: Option<Task<()>>,
}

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
            run: None,
            regroup: None,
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

    pub fn is_running(&self) -> bool {
        matches!(self.state, ScanState::Running(_))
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

    /// 選定資料夾並開始分析。
    pub fn open(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.folder = Some(folder);
        self.rescan(cx);
    }

    /// 重新分析目前的資料夾，取代進行中的分析。
    pub fn rescan(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.folder.clone() else {
            return;
        };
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

    /// 取消進行中的分析。
    pub fn cancel(&mut self, cx: &mut Context<Self>) {
        if self.is_running() {
            self.run = None;
            self.state = ScanState::Cancelled;
            cx.notify();
        }
    }

    /// 切換是否包含子資料夾。已選資料夾時會重新分析。
    pub fn set_recursive(&mut self, recursive: bool, cx: &mut Context<Self>) {
        if self.recursive == recursive {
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
        if self.sensitivity == sensitivity {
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
