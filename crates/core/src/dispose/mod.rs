//! 移走使用者標記刪除的檔案，以及把移走的檔案放回原處。
//!
//! 移走的方式以 [`Disposer`] trait 抽象，實作有 [`RecycleBin`]（資源回收筒）與
//! [`MoveToFolder`]（移到指定資料夾）。
//!
//! 移走每個檔案之前都會先確認：
//! - 檔案還在，大小與修改時間和分析時相同（分析後被修改過的檔案不處理）。
//! - 同一組中要保留的檔案至少還有一個存在，避免連最後一份都移走。
//!
//! 放回原處時不覆蓋：原本的位置已經有檔案時略過。

mod move_to_folder;
mod recycle_bin;

pub use move_to_folder::MoveToFolder;
pub use recycle_bin::RecycleBin;

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::SystemTime;

use crate::action_log::ActionLog;
use crate::scan::ImageFile;

/// 移走檔案的方式。
pub trait Disposer: Send + Sync {
    /// 寫入操作記錄的識別名稱，例如 `recycle-bin`。
    fn id(&self) -> &'static str;

    /// 移走一個檔案，回傳移到的位置（不知道時為 `None`，例如資源回收筒）。
    /// 失敗時回傳平台的錯誤說明，只寫入記錄、不直接顯示。
    fn dispose(&self, path: &Path) -> Result<Option<PathBuf>, String>;

    /// 把以 [`dispose`](Self::dispose) 移走的檔案放回原處，結果與 `moved` 依序對應。
    fn restore(&self, moved: &[Moved]) -> Vec<Result<(), RestoreError>>;
}

/// 已移走的檔案，放回原處時使用。
#[derive(Clone, Debug)]
pub struct Moved {
    /// 分析時的檔案資訊；路徑是原本的位置。
    pub file: ImageFile,
    /// 移到的位置，不知道時為 `None`。
    pub destination: Option<PathBuf>,
    /// 移走的時間。
    pub at: SystemTime,
}

/// 單一檔案沒有放回原處的原因。
#[derive(Clone, Debug, thiserror::Error)]
pub enum RestoreError {
    /// 原本的位置已經有檔案，不覆蓋。
    #[error("a file already exists at the original location")]
    Occupied,
    /// 找不到移走的檔案（例如已從資源回收筒清除，或被移到別處）。
    #[error("the moved file is gone")]
    Missing,
    /// 這個平台不支援（macOS 無法從垃圾桶還原）。
    #[error("not supported on this platform")]
    Unsupported,
    /// 搬移失敗，附上平台的錯誤說明。
    #[error("{0}")]
    Failed(String),
}

/// 一個要移走的檔案。
#[derive(Clone, Debug)]
pub struct DisposalItem {
    /// 分析時的檔案資訊，用來確認檔案在分析後沒有變動。
    pub file: ImageFile,
    /// 同一組中不會移走的檔案。不為空時至少要有一個仍然存在才會移走這個檔案；
    /// 為空表示使用者選擇把整組都移走。
    pub keep: Vec<PathBuf>,
}

/// 單一檔案沒有移走的原因。
#[derive(Debug, thiserror::Error)]
pub enum DisposeError {
    #[error("file not found")]
    NotFound,
    /// 大小或修改時間與分析時不同。
    #[error("file changed after it was analyzed")]
    Changed,
    /// 同一組要保留的檔案都已經不存在。
    #[error("none of the files to keep in its group exists")]
    NoKeptFile,
    /// 無法讀取檔案資訊（例如沒有權限）。
    #[error("cannot read file: {0}")]
    Io(io::Error),
    /// 移動失敗，附上平台的錯誤說明。
    #[error("{0}")]
    Failed(String),
}

/// [`dispose_all`] 的結果。
#[derive(Debug)]
pub struct DisposalReport {
    /// 與傳入的檔案依序對應；取消時只包含已處理的檔案。成功時是移到的位置（知道時）。
    pub results: Vec<Result<Option<PathBuf>, DisposeError>>,
    /// 移走的檔案，可以用 [`restore_all`] 放回原處。
    pub moved: Vec<Moved>,
    /// 寫入操作記錄失敗時的錯誤。記錄失敗不會中止處理。
    pub log_error: Option<io::Error>,
}

/// [`restore_all`] 的結果。
#[derive(Debug)]
pub struct RestoreReport {
    /// 與傳入的檔案依序對應。
    pub results: Vec<Result<(), RestoreError>>,
    pub log_error: Option<io::Error>,
}

/// 依序移走每個檔案，每處理完一個就寫一行操作記錄並回報已處理的數量。
///
/// `cancel` 為 true 時在下一個檔案之前停止。
pub fn dispose_all(
    items: &[DisposalItem],
    disposer: &dyn Disposer,
    mut log: Option<&mut ActionLog>,
    cancel: &AtomicBool,
    progress: &dyn Fn(usize),
) -> DisposalReport {
    let mut results = Vec::with_capacity(items.len());
    let mut moved = Vec::new();
    let mut log_error = None;

    for item in items {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let result = dispose(item, disposer);
        if let Ok(destination) = &result {
            moved.push(Moved {
                file: item.file.clone(),
                destination: destination.clone(),
                at: SystemTime::now(),
            });
        }
        if let Some(log) = log.as_deref_mut()
            && log_error.is_none()
            && let Err(err) = log.record(disposer.id(), &item.file, &result)
        {
            log_error = Some(err);
        }
        results.push(result);
        progress(results.len());
    }

    DisposalReport {
        results,
        moved,
        log_error,
    }
}

/// 確認後移走一個檔案。
pub fn dispose(
    item: &DisposalItem,
    disposer: &dyn Disposer,
) -> Result<Option<PathBuf>, DisposeError> {
    check(item)?;
    disposer
        .dispose(&item.file.path)
        .map_err(DisposeError::Failed)
}

/// 把移走的檔案放回原處，每個檔案寫一行操作記錄。`disposer` 要和移走時的相同。
pub fn restore_all(
    moved: &[Moved],
    disposer: &dyn Disposer,
    log: Option<&mut ActionLog>,
) -> RestoreReport {
    let results = disposer.restore(moved);
    debug_assert_eq!(results.len(), moved.len());
    let mut log_error = None;
    if let Some(log) = log {
        for (file, result) in moved.iter().zip(&results) {
            if let Err(err) = log.record_restore(disposer.id(), file, result) {
                log_error = Some(err);
                break;
            }
        }
    }
    RestoreReport { results, log_error }
}

fn check(item: &DisposalItem) -> Result<(), DisposeError> {
    let metadata = fs::metadata(&item.file.path).map_err(|err| match err.kind() {
        io::ErrorKind::NotFound => DisposeError::NotFound,
        _ => DisposeError::Io(err),
    })?;
    if metadata.len() != item.file.size || metadata.modified().ok() != item.file.modified {
        return Err(DisposeError::Changed);
    }
    if !item.keep.is_empty() && !item.keep.iter().any(|path| path.is_file()) {
        return Err(DisposeError::NoKeptFile);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::Mutex;

    use super::*;

    /// 只記錄被要求移走的路徑，並真的刪除檔案。
    #[derive(Default)]
    struct FakeDisposer {
        disposed: Mutex<Vec<PathBuf>>,
    }

    impl Disposer for FakeDisposer {
        fn id(&self) -> &'static str {
            "fake"
        }

        fn dispose(&self, path: &Path) -> Result<Option<PathBuf>, String> {
            fs::remove_file(path).map_err(|err| err.to_string())?;
            self.disposed.lock().unwrap().push(path.to_path_buf());
            Ok(None)
        }

        fn restore(&self, moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
            moved
                .iter()
                .map(|_| Err(RestoreError::Unsupported))
                .collect()
        }
    }

    fn write(dir: &Path, name: &str, contents: &[u8]) -> ImageFile {
        let path = dir.join(name);
        fs::write(&path, contents).unwrap();
        let metadata = fs::metadata(&path).unwrap();
        ImageFile {
            path,
            size: metadata.len(),
            modified: metadata.modified().ok(),
        }
    }

    #[test]
    fn disposes_unchanged_file_when_a_kept_file_exists() {
        let dir = tempfile::tempdir().unwrap();
        let keep = write(dir.path(), "keep.jpg", b"same");
        let copy = write(dir.path(), "copy.jpg", b"same");
        let disposer = FakeDisposer::default();

        let item = DisposalItem {
            file: copy.clone(),
            keep: vec![keep.path.clone()],
        };
        dispose(&item, &disposer).unwrap();

        assert!(!copy.path.exists());
        assert!(keep.path.exists());
        assert_eq!(*disposer.disposed.lock().unwrap(), vec![copy.path]);
    }

    #[test]
    fn skips_missing_changed_and_orphaned_files() {
        let dir = tempfile::tempdir().unwrap();
        let keep = write(dir.path(), "keep.jpg", b"same");
        let disposer = FakeDisposer::default();

        let missing = DisposalItem {
            file: ImageFile {
                path: dir.path().join("missing.jpg"),
                size: 4,
                modified: None,
            },
            keep: vec![keep.path.clone()],
        };
        assert!(matches!(
            dispose(&missing, &disposer),
            Err(DisposeError::NotFound)
        ));

        let changed = write(dir.path(), "changed.jpg", b"same");
        fs::write(&changed.path, b"edited after analysis").unwrap();
        let changed = DisposalItem {
            file: changed,
            keep: vec![keep.path.clone()],
        };
        assert!(matches!(
            dispose(&changed, &disposer),
            Err(DisposeError::Changed)
        ));

        let orphan = DisposalItem {
            file: write(dir.path(), "orphan.jpg", b"same"),
            keep: vec![dir.path().join("deleted-meanwhile.jpg")],
        };
        assert!(matches!(
            dispose(&orphan, &disposer),
            Err(DisposeError::NoKeptFile)
        ));
        assert!(orphan.file.path.exists());

        // 使用者選擇整組移走時沒有要保留的檔案
        let whole_group = DisposalItem {
            file: write(dir.path(), "whole.jpg", b"same"),
            keep: Vec::new(),
        };
        dispose(&whole_group, &disposer).unwrap();

        assert_eq!(
            *disposer.disposed.lock().unwrap(),
            vec![whole_group.file.path]
        );
    }

    #[test]
    fn dispose_all_logs_each_file_and_stops_when_cancelled() {
        let dir = tempfile::tempdir().unwrap();
        let keep = write(dir.path(), "keep.jpg", b"same");
        let items: Vec<_> = ["a.jpg", "b.jpg", "c.jpg"]
            .into_iter()
            .map(|name| DisposalItem {
                file: write(dir.path(), name, b"same"),
                keep: vec![keep.path.clone()],
            })
            .collect();
        let log_path = dir.path().join("logs").join("actions.log");
        let mut log = ActionLog::open(&log_path).unwrap();
        let disposer = FakeDisposer::default();
        let cancel = AtomicBool::new(false);
        let reported = Mutex::new(Vec::new());

        let report = dispose_all(&items, &disposer, Some(&mut log), &cancel, &|done| {
            reported.lock().unwrap().push(done);
            if done == 2 {
                cancel.store(true, Ordering::Relaxed);
            }
        });

        assert_eq!(report.results.len(), 2);
        assert!(report.results.iter().all(Result::is_ok));
        assert_eq!(report.moved.len(), 2);
        assert_eq!(report.moved[1].file.path, items[1].file.path);
        assert!(report.log_error.is_none());
        assert_eq!(*reported.lock().unwrap(), vec![1, 2]);
        assert!(items[2].file.path.exists());

        let lines: Vec<String> = fs::read_to_string(&log_path)
            .unwrap()
            .lines()
            .map(str::to_owned)
            .collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].contains("\tfake\tok\t4\t"));
        assert!(lines[0].ends_with("a.jpg"));
    }

    /// 會把一個暫存檔移到系統的資源回收筒，確認在其中，再以 [`restore_all`] 還原。
    /// 會動到使用者的資源回收筒，預設不執行：`cargo test -p pxcheck-core -- --ignored recycle_bin`
    #[cfg(any(windows, all(unix, not(target_os = "macos"))))]
    #[test]
    #[ignore]
    fn recycle_bin_moves_file_and_it_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("pxcheck-recycle-test-{}.txt", std::process::id());
        let file = write(dir.path(), &name, b"pxcheck recycle bin test");
        let original = fs::canonicalize(&file.path).unwrap();

        let item = DisposalItem {
            file: file.clone(),
            keep: Vec::new(),
        };
        let report = dispose_all(
            std::slice::from_ref(&item),
            &RecycleBin,
            None,
            &AtomicBool::new(false),
            &|_| {},
        );
        assert!(report.results[0].is_ok());
        assert!(!file.path.exists());

        let in_bin = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .find(|item| item.name == name.as_str())
            .expect("the file is in the recycle bin");
        assert_eq!(
            fs::canonicalize(in_bin.original_parent).unwrap(),
            original.parent().unwrap()
        );

        let restored = restore_all(&report.moved, &RecycleBin, None);
        assert!(restored.results[0].is_ok(), "{:?}", restored.results);
        assert_eq!(fs::read(&file.path).unwrap(), b"pxcheck recycle bin test");
    }

    /// 會把一個暫存檔移到使用者的垃圾桶，確認在其中後取回。macOS 無法在 pxcheck 中還原，
    /// 沒有「完整磁碟取用權限」時也無法列出垃圾桶，但能以已知的路徑取回。
    /// 預設不執行：`cargo test -p pxcheck-core -- --ignored recycle_bin`
    #[cfg(target_os = "macos")]
    #[test]
    #[ignore]
    fn recycle_bin_moves_file_to_the_trash() {
        let dir = tempfile::tempdir().unwrap();
        let nanos = SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let name = format!("pxcheck-recycle-test-{}-{nanos}.txt", std::process::id());
        let file = write(dir.path(), &name, b"pxcheck recycle bin test");

        let item = DisposalItem {
            file: file.clone(),
            keep: Vec::new(),
        };
        let report = dispose_all(
            std::slice::from_ref(&item),
            &RecycleBin,
            None,
            &AtomicBool::new(false),
            &|_| {},
        );
        assert!(report.results[0].is_ok(), "{:?}", report.results);
        assert!(!file.path.exists());

        let in_trash = std::path::Path::new(&std::env::var_os("HOME").unwrap())
            .join(".Trash")
            .join(&name);
        fs::rename(&in_trash, &file.path).expect("the file is in the trash");
        assert_eq!(fs::read(&file.path).unwrap(), b"pxcheck recycle bin test");
    }

    /// 移不到垃圾桶時回傳 `trash` 印出的原因。
    #[cfg(target_os = "macos")]
    #[test]
    fn recycle_bin_reports_why_a_file_was_not_moved() {
        let dir = tempfile::tempdir().unwrap();
        let error = RecycleBin
            .dispose(&dir.path().join("missing.jpg"))
            .unwrap_err();
        assert!(error.contains("missing.jpg"), "{error}");
        assert!(!error.contains("Error Domain="), "{error}");
    }
}
