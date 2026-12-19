//! 復原：把上一次移走的檔案放回原處。在專用執行緒上進行，理由同 `disposal.rs`。

use std::io;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::thread;

use pxcheck_core::{Moved, RestoreError, restore_all};

use super::disposal::{DisposalMethod, LogStatus, open_log};

/// 上一次移走的檔案，可以放回原處。
pub struct LastDisposal {
    pub method: DisposalMethod,
    /// 當時分析的資料夾。
    pub root: PathBuf,
    pub moved: Vec<Moved>,
}

/// 復原的結果，給使用者看。
#[derive(Debug)]
pub struct RestoreSummary {
    pub restored: usize,
    /// 沒有放回的檔案（原本的位置）與原因。
    pub failed: Vec<(PathBuf, RestoreError)>,
    pub log: LogStatus,
}

/// 進行中的復原。由呼叫端定期以 [`RestoreJob::take_finished`] 檢查是否完成。
pub struct RestoreJob {
    finished: Arc<Mutex<Option<RestoreSummary>>>,
}

impl RestoreJob {
    pub fn start(last: &LastDisposal) -> io::Result<Self> {
        let finished = Arc::new(Mutex::new(None));
        let (method, root, moved) = (last.method, last.root.clone(), last.moved.clone());
        thread::Builder::new()
            .name("pxcheck-restore".into())
            .spawn({
                let finished = finished.clone();
                move || {
                    let summary = run(method, &root, &moved);
                    *finished.lock().unwrap() = Some(summary);
                }
            })?;
        Ok(Self { finished })
    }

    pub fn take_finished(&self) -> Option<RestoreSummary> {
        self.finished.lock().unwrap().take()
    }
}

fn run(method: DisposalMethod, root: &Path, moved: &[Moved]) -> RestoreSummary {
    let (mut log, mut log_status) = open_log();
    let report = restore_all(moved, method.disposer(root).as_ref(), log.as_mut());
    if let (Some(err), LogStatus::Written(path)) = (report.log_error, &log_status) {
        log_status = LogStatus::Failed(path.clone(), err);
    }

    let mut summary = RestoreSummary {
        restored: 0,
        failed: Vec::new(),
        log: log_status,
    };
    for (file, result) in moved.iter().zip(report.results) {
        match result {
            Ok(()) => summary.restored += 1,
            Err(err) => summary.failed.push((file.file.path.clone(), err)),
        }
    }
    summary
}
