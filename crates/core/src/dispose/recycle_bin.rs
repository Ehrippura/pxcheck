//! 移到作業系統的資源回收筒，以及從資源回收筒還原。

use std::fs;
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use super::{Disposer, Moved, RestoreError};

/// 移到作業系統的資源回收筒（macOS 為垃圾桶，Linux 為 freedesktop 的 Trash）。
///
/// 在 Windows 上只會回收，不會永久刪除：無法回收的檔案（例如網路磁碟上的）
/// 會回傳錯誤並留在原處。
///
/// 在 Windows 上會以 STA 模式初始化呼叫執行緒的 COM，因此要在自己建立的執行緒上呼叫，
/// 不要在執行緒池（例如 rayon 或 GUI 框架的背景工作）中呼叫。
///
/// 還原只支援 Windows 與 Linux；macOS 上回傳 [`RestoreError::Unsupported`]。
pub struct RecycleBin;

/// 在資源回收筒中找檔案時，刪除時間允許的誤差（秒）。
/// 系統記錄的刪除時間與移動當下取得的時間可能有些微差距。
const DELETED_TIME_SLACK: i64 = 5;

impl Disposer for RecycleBin {
    fn id(&self) -> &'static str {
        "recycle-bin"
    }

    fn dispose(&self, path: &Path) -> Result<Option<PathBuf>, String> {
        trash::delete(path).map_err(|err| err.to_string())?;
        Ok(None)
    }

    #[cfg(any(windows, all(unix, not(target_os = "macos"))))]
    fn restore(&self, moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
        let items = match trash::os_limited::list() {
            Ok(items) => items,
            Err(err) => {
                let error = RestoreError::Failed(err.to_string());
                return moved.iter().map(|_| Err(error.clone())).collect();
            }
        };
        moved
            .iter()
            .map(|file| {
                if file.file.path.exists() {
                    return Err(RestoreError::Occupied);
                }
                let since = file
                    .at
                    .duration_since(UNIX_EPOCH)
                    .map(|since| since.as_secs() as i64)
                    .unwrap_or(0)
                    - DELETED_TIME_SLACK;
                // 同一個路徑可能被刪除過不只一次，取這次移走之後最新的那一個
                let item = items
                    .iter()
                    .filter(|item| {
                        item.time_deleted >= since
                            && same_location(&item.original_path(), &file.file.path)
                    })
                    .max_by_key(|item| item.time_deleted)
                    .ok_or(RestoreError::Missing)?;
                trash::os_limited::restore_all([item.clone()]).map_err(|err| match err {
                    trash::Error::RestoreCollision { .. } => RestoreError::Occupied,
                    other => RestoreError::Failed(other.to_string()),
                })
            })
            .collect()
    }

    #[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
    fn restore(&self, moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
        moved
            .iter()
            .map(|_| Err(RestoreError::Unsupported))
            .collect()
    }
}

/// 兩個路徑是否指同一個位置。資源回收筒記錄的原始路徑寫法可能不同（大小寫、短檔名等），
/// 檔名相同時再比較實際的上層資料夾。
fn same_location(a: &Path, b: &Path) -> bool {
    if a == b {
        return true;
    }
    let (Some(a_name), Some(b_name)) = (a.file_name(), b.file_name()) else {
        return false;
    };
    if a_name != b_name {
        return false;
    }
    match (a.parent(), b.parent()) {
        (Some(a_parent), Some(b_parent)) => {
            match (fs::canonicalize(a_parent), fs::canonicalize(b_parent)) {
                (Ok(a), Ok(b)) => a == b,
                _ => false,
            }
        }
        _ => false,
    }
}
