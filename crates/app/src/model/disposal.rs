//! 在專用執行緒上把檔案移到資源回收筒或 `_duplicates` 資料夾，完成後以剩下的圖片重新分組。
//!
//! 不用 GPUI 的背景工作：它在 Windows 上於系統執行緒池中執行，而移到資源回收筒需要以
//! STA 模式初始化執行緒的 COM，不適合在執行緒池中進行。

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use pxcheck_core::{
    ActionLog, DisposalItem, DisposeError, Disposer, Group, ImageRecord, MoveToFolder, Moved,
    RecycleBin, dispose_all, find_groups,
};

use super::paths;

/// 移到資料夾時的目的地名稱，放在分析的資料夾中。分析時會略過這個資料夾。
pub const DUPLICATES_DIR: &str = "_duplicates";

/// 分析資料夾中存放移走檔案的資料夾。
pub fn duplicates_dir(root: &Path) -> PathBuf {
    root.join(DUPLICATES_DIR)
}

/// 移走標記刪除的檔案的方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum DisposalMethod {
    #[default]
    RecycleBin,
    /// 移到分析資料夾中的 [`DUPLICATES_DIR`]，保留子資料夾結構。
    DuplicatesFolder,
}

impl DisposalMethod {
    pub const ALL: [DisposalMethod; 2] =
        [DisposalMethod::RecycleBin, DisposalMethod::DuplicatesFolder];

    pub fn disposer(self, root: &Path) -> Box<dyn Disposer> {
        match self {
            DisposalMethod::RecycleBin => Box::new(RecycleBin),
            DisposalMethod::DuplicatesFolder => {
                Box::new(MoveToFolder::new(root, duplicates_dir(root)))
            }
        }
    }

    /// 能不能在 pxcheck 中把移走的檔案放回原處（macOS 無法從垃圾桶還原，要在 Finder 中「還原」）。
    pub fn can_restore(self) -> bool {
        match self {
            DisposalMethod::RecycleBin => cfg!(any(windows, all(unix, not(target_os = "macos")))),
            DisposalMethod::DuplicatesFolder => true,
        }
    }
}

/// 開啟操作記錄。無法開啟時照常處理，結果中說明沒有寫入記錄的原因。
pub(super) fn open_log() -> (Option<ActionLog>, LogStatus) {
    match paths::action_log() {
        Some(path) => match ActionLog::open(&path) {
            Ok(log) => (Some(log), LogStatus::Written(path)),
            Err(err) => (None, LogStatus::Failed(path, err)),
        },
        None => (None, LogStatus::NoLocation),
    }
}

/// 操作記錄的狀態。
#[derive(Debug)]
pub enum LogStatus {
    Written(PathBuf),
    /// 找不到存放記錄的資料夾。
    NoLocation,
    Failed(PathBuf, io::Error),
}

/// 處理結果，給使用者看。
#[derive(Debug)]
pub struct DisposalSummary {
    pub method: DisposalMethod,
    /// 移到資料夾時的目的地資料夾。
    pub destination: Option<PathBuf>,
    pub disposed: usize,
    pub freed: u64,
    /// 沒有移走的檔案與原因。
    pub failed: Vec<(PathBuf, DisposeError)>,
    /// 中途停止時沒有處理的數量。
    pub not_processed: usize,
    pub log: LogStatus,
}

/// 處理完成後的結果。
pub struct Finished {
    pub summary: DisposalSummary,
    /// 移走的檔案，復原時使用。
    pub moved: Vec<Moved>,
    /// 已經不存在的檔案（移走的，以及處理前就已不見的）。
    pub removed: HashSet<PathBuf>,
    /// 剩下的圖片，以及以它們重新分組的結果。
    pub images: Vec<ImageRecord>,
    pub groups: Vec<Group>,
    pub threshold: u32,
}

#[derive(Default)]
struct Shared {
    done: AtomicUsize,
    cancel: AtomicBool,
    finished: Mutex<Option<Finished>>,
}

/// 進行中的處理。由呼叫端定期以 [`DisposalJob::take_finished`] 檢查是否完成。
pub struct DisposalJob {
    total: usize,
    shared: Arc<Shared>,
}

impl DisposalJob {
    /// `root` 是分析的資料夾，移到 `_duplicates` 時以它決定目的地。
    pub fn start(
        items: Vec<DisposalItem>,
        method: DisposalMethod,
        root: &Path,
        images: Arc<Vec<ImageRecord>>,
        threshold: u32,
    ) -> io::Result<Self> {
        let total = items.len();
        let shared = Arc::new(Shared::default());
        let root = root.to_path_buf();
        thread::Builder::new()
            .name("pxcheck-dispose".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    let finished = run(&items, method, &root, &images, threshold, &shared);
                    *shared.finished.lock().unwrap() = Some(finished);
                }
            })?;
        Ok(Self { total, shared })
    }

    pub fn total(&self) -> usize {
        self.total
    }

    pub fn done(&self) -> usize {
        self.shared.done.load(Ordering::Relaxed)
    }

    /// 處理完目前的檔案後停止。
    pub fn cancel(&self) {
        self.shared.cancel.store(true, Ordering::Relaxed);
    }

    pub fn take_finished(&self) -> Option<Finished> {
        self.shared.finished.lock().unwrap().take()
    }
}

fn run(
    items: &[DisposalItem],
    method: DisposalMethod,
    root: &Path,
    images: &[ImageRecord],
    threshold: u32,
    shared: &Shared,
) -> Finished {
    let (mut log, mut log_status) = open_log();
    let disposer = method.disposer(root);
    let report = dispose_all(
        items,
        disposer.as_ref(),
        log.as_mut(),
        &shared.cancel,
        &|done| shared.done.store(done, Ordering::Relaxed),
    );
    if let (Some(err), LogStatus::Written(path)) = (report.log_error, &log_status) {
        log_status = LogStatus::Failed(path.clone(), err);
    }

    let not_processed = items.len() - report.results.len();
    let mut summary = DisposalSummary {
        method,
        destination: (method == DisposalMethod::DuplicatesFolder).then(|| duplicates_dir(root)),
        disposed: 0,
        freed: 0,
        failed: Vec::new(),
        not_processed,
        log: log_status,
    };
    let mut removed = HashSet::new();
    for (item, result) in items.iter().zip(report.results) {
        let path = &item.file.path;
        match result {
            Ok(_) => {
                summary.disposed += 1;
                summary.freed += item.file.size;
                removed.insert(path.clone());
            }
            Err(err) => {
                if matches!(err, DisposeError::NotFound) {
                    removed.insert(path.clone());
                }
                summary.failed.push((path.clone(), err));
            }
        }
    }

    let images: Vec<ImageRecord> = images
        .iter()
        .filter(|image| !removed.contains(&image.file.path))
        .cloned()
        .collect();
    let groups = find_groups(&images, threshold);

    Finished {
        summary,
        moved: report.moved,
        removed,
        images,
        groups,
        threshold,
    }
}
