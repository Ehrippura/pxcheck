//! 在專用執行緒上把檔案移到資源回收筒，完成後以剩下的圖片重新分組。
//!
//! 不用 GPUI 的背景工作：它在 Windows 上於系統執行緒池中執行，而移到資源回收筒需要以
//! STA 模式初始化執行緒的 COM，不適合在執行緒池中進行。

use std::collections::HashSet;
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;

use pxcheck_core::{
    ActionLog, DisposalItem, DisposeError, Group, ImageRecord, RecycleBin, dispose_all, find_groups,
};

/// 操作記錄的位置，例如 Windows 上的 `%LOCALAPPDATA%\pxcheck\actions.log`。
fn log_path() -> Option<PathBuf> {
    dirs::data_local_dir().map(|dir| dir.join("pxcheck").join("actions.log"))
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
    pub fn start(
        items: Vec<DisposalItem>,
        images: Arc<Vec<ImageRecord>>,
        threshold: u32,
    ) -> io::Result<Self> {
        let total = items.len();
        let shared = Arc::new(Shared::default());
        thread::Builder::new()
            .name("pxcheck-dispose".into())
            .spawn({
                let shared = shared.clone();
                move || {
                    let finished = run(&items, &images, threshold, &shared);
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
    images: &[ImageRecord],
    threshold: u32,
    shared: &Shared,
) -> Finished {
    let (mut log, mut log_status) = match log_path() {
        Some(path) => match ActionLog::open(&path) {
            Ok(log) => (Some(log), LogStatus::Written(path)),
            Err(err) => (None, LogStatus::Failed(path, err)),
        },
        None => (None, LogStatus::NoLocation),
    };

    let report = dispose_all(items, &RecycleBin, log.as_mut(), &shared.cancel, &|done| {
        shared.done.store(done, Ordering::Relaxed)
    });
    if let (Some(err), LogStatus::Written(path)) = (report.log_error, &log_status) {
        log_status = LogStatus::Failed(path.clone(), err);
    }

    let not_processed = items.len() - report.results.len();
    let mut summary = DisposalSummary {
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
            Ok(()) => {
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
        removed,
        images,
        groups,
        threshold,
    }
}
