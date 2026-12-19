//! 移走使用者標記刪除的檔案。
//!
//! 移走的方式以 [`Disposer`] trait 抽象，目前的實作是 [`RecycleBin`]。
//! 要加入其他方式（例如移到指定資料夾）時，實作這個 trait 即可。
//!
//! 移走每個檔案之前都會先確認：
//! - 檔案還在，大小與修改時間和分析時相同（分析後被修改過的檔案不處理）。
//! - 同一組中要保留的檔案至少還有一個存在，避免連最後一份都移走。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use crate::action_log::ActionLog;
use crate::scan::ImageFile;

/// 移走檔案的方式。
pub trait Disposer: Send + Sync {
    /// 寫入操作記錄的識別名稱，例如 `recycle-bin`。
    fn id(&self) -> &'static str;

    /// 移走一個檔案。失敗時回傳平台的錯誤說明，只寫入記錄、不直接顯示。
    fn dispose(&self, path: &Path) -> Result<(), String>;
}

/// 移到作業系統的資源回收筒（macOS 為垃圾桶，Linux 為 freedesktop 的 Trash）。
///
/// 在 Windows 上只會回收，不會永久刪除：無法回收的檔案（例如網路磁碟上的）
/// 會回傳錯誤並留在原處。
///
/// 在 Windows 上會以 STA 模式初始化呼叫執行緒的 COM，因此要在自己建立的執行緒上呼叫，
/// 不要在執行緒池（例如 rayon 或 GUI 框架的背景工作）中呼叫。
pub struct RecycleBin;

impl Disposer for RecycleBin {
    fn id(&self) -> &'static str {
        "recycle-bin"
    }

    fn dispose(&self, path: &Path) -> Result<(), String> {
        trash::delete(path).map_err(|err| err.to_string())
    }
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
    /// 與傳入的檔案依序對應；取消時只包含已處理的檔案。
    pub results: Vec<Result<(), DisposeError>>,
    /// 寫入操作記錄失敗時的錯誤。記錄失敗不會中止處理。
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
    let mut log_error = None;

    for item in items {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let result = dispose(item, disposer);
        if let Some(log) = log.as_deref_mut()
            && log_error.is_none()
            && let Err(err) = log.record(disposer.id(), &item.file, &result)
        {
            log_error = Some(err);
        }
        results.push(result);
        progress(results.len());
    }

    DisposalReport { results, log_error }
}

/// 確認後移走一個檔案。
pub fn dispose(item: &DisposalItem, disposer: &dyn Disposer) -> Result<(), DisposeError> {
    check(item)?;
    disposer
        .dispose(&item.file.path)
        .map_err(DisposeError::Failed)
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

        fn dispose(&self, path: &Path) -> Result<(), String> {
            fs::remove_file(path).map_err(|err| err.to_string())?;
            self.disposed.lock().unwrap().push(path.to_path_buf());
            Ok(())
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

    /// 會把一個暫存檔移到系統的資源回收筒再還原。會動到使用者的資源回收筒，
    /// 預設不執行：`cargo test -p pxcheck-core -- --ignored recycle_bin`
    #[cfg(any(windows, all(unix, not(target_os = "macos"))))]
    #[test]
    #[ignore]
    fn recycle_bin_moves_file_and_it_can_be_restored() {
        let dir = tempfile::tempdir().unwrap();
        let name = format!("pxcheck-recycle-test-{}.txt", std::process::id());
        let file = write(dir.path(), &name, b"pxcheck recycle bin test");
        let original = fs::canonicalize(&file.path).unwrap();

        dispose(
            &DisposalItem {
                file: file.clone(),
                keep: Vec::new(),
            },
            &RecycleBin,
        )
        .unwrap();
        assert!(!file.path.exists());

        let item = trash::os_limited::list()
            .unwrap()
            .into_iter()
            .find(|item| item.name == name.as_str())
            .expect("the file is in the recycle bin");
        let in_bin = item.original_path();
        assert_eq!(
            fs::canonicalize(in_bin.parent().unwrap()).unwrap(),
            original.parent().unwrap()
        );

        trash::os_limited::restore_all([item]).unwrap();
        assert_eq!(fs::read(&file.path).unwrap(), b"pxcheck recycle bin test");
    }
}
