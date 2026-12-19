//! 移到作業系統的資源回收筒，以及從資源回收筒還原。

use std::path::{Path, PathBuf};

use super::{Disposer, Moved, RestoreError};

/// 移到作業系統的資源回收筒（macOS 為垃圾桶，Linux 為 freedesktop 的 Trash）。
///
/// 在 Windows 上只會回收，不會永久刪除：無法回收的檔案（例如網路磁碟上的）
/// 會回傳錯誤並留在原處。
///
/// 在 Windows 上會以 STA 模式初始化呼叫執行緒的 COM，因此要在自己建立的執行緒上呼叫，
/// 不要在執行緒池（例如 rayon 或 GUI 框架的背景工作）中呼叫。
///
/// 在 macOS 上執行系統的 `/usr/bin/trash`，需要 macOS 15 以上。
///
/// 還原只支援 Windows 與 Linux；macOS 上回傳 [`RestoreError::Unsupported`]，
/// 要在 Finder 的垃圾桶中「還原」。
pub struct RecycleBin;

impl Disposer for RecycleBin {
    fn id(&self) -> &'static str {
        "recycle-bin"
    }

    fn dispose(&self, path: &Path) -> Result<Option<PathBuf>, String> {
        move_to_trash(path)?;
        Ok(None)
    }

    fn restore(&self, moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
        restore::restore(moved)
    }
}

/// macOS 上每個檔案執行一次系統的 `/usr/bin/trash`（macOS 15 起內建）。
///
/// 在 macOS 27 上比較過的做法（見 PLAN.md 的 M5 進度）：
/// - `trash` 預設的 Finder（AppleScript）：每個檔案約 185 ms，會播放音效、可能詢問是否允許控制 Finder。
/// - NSFileManager 的 `trashItemAtURL`：每個檔案約 6 ms，但同一個程序中只有第一次移動的檔案
///   能在 Finder 中「還原」。一次傳多個檔案給 `/usr/bin/trash` 也一樣。
/// - 每個檔案執行一次 `/usr/bin/trash`：每個約 26 ms，都能在 Finder 中「還原」。
#[cfg(target_os = "macos")]
fn move_to_trash(path: &Path) -> Result<(), String> {
    use std::process::Command;

    const TRASH: &str = "/usr/bin/trash";

    // 以絕對路徑傳入，避免以 `-` 開頭的檔名被當成選項（trash 不支援 `--`）
    let path = std::path::absolute(path).map_err(|err| err.to_string())?;
    let output = Command::new(TRASH)
        .arg(&path)
        .output()
        .map_err(|err| format!("{TRASH}: {err}"))?;
    if output.status.success() {
        return Ok(());
    }
    let message = error_message(&String::from_utf8_lossy(&output.stderr));
    if message.is_empty() {
        Err(format!("{TRASH}: {}", output.status))
    } else {
        Err(message)
    }
}

/// 從 `trash` 的錯誤輸出取出 NSError 的說明。輸出的格式為
/// `… Error Domain=NSCocoaErrorDomain Code=4 "The file “a.jpg” doesn’t exist." UserInfo={…}`，
/// 取出其中的 `The file “a.jpg” doesn’t exist.`；格式不符時回傳整段輸出。
#[cfg(target_os = "macos")]
fn error_message(stderr: &str) -> String {
    stderr
        .lines()
        .find_map(|line| {
            let error = &line[line.find("Error Domain=")?..];
            let start = error.find(" \"")? + 2;
            let len = error[start..].find("\" UserInfo=")?;
            Some(error[start..start + len].to_owned())
        })
        .unwrap_or_else(|| stderr.trim().to_owned())
}

#[cfg(not(target_os = "macos"))]
fn move_to_trash(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|err| err.to_string())
}

/// 從資源回收筒還原。`trash` 只在 Windows 與 freedesktop（Linux 等）上提供列出與還原。
#[cfg(any(windows, all(unix, not(target_os = "macos"))))]
mod restore {
    use std::fs;
    use std::path::Path;
    use std::time::UNIX_EPOCH;

    use super::super::{Moved, RestoreError};

    /// 在資源回收筒中找檔案時，刪除時間允許的誤差（秒）。
    /// 系統記錄的刪除時間與移動當下取得的時間可能有些微差距。
    const DELETED_TIME_SLACK: i64 = 5;

    pub(super) fn restore(moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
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
}

/// macOS 無法在 pxcheck 中從垃圾桶還原（沒有程式介面），要在 Finder 的垃圾桶中「還原」。
#[cfg(not(any(windows, all(unix, not(target_os = "macos")))))]
mod restore {
    use super::super::{Moved, RestoreError};

    pub(super) fn restore(moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
        moved
            .iter()
            .map(|_| Err(RestoreError::Unsupported))
            .collect()
    }
}

#[cfg(all(test, target_os = "macos"))]
mod tests {
    use super::error_message;

    #[test]
    fn error_message_takes_the_description_of_the_ns_error() {
        let stderr = "2026-12-20 06:19:16.796 trash[20694:3778135] # Error attempting to move \
            /tmp/a \"b\".jpg to the trash folder, Error Domain=NSCocoaErrorDomain Code=513 \
            \"“a \"b\".jpg” couldn’t be moved to the trash because you don’t have permission to access it.\" \
            UserInfo={NSURL=file:///tmp/a%20%22b%22.jpg, NSUnderlyingError=0x757d098960 \
            {Error Domain=NSOSStatusErrorDomain Code=-5000 \"afpAccessDenied\"}}\n";
        assert_eq!(
            error_message(stderr),
            "“a \"b\".jpg” couldn’t be moved to the trash because you don’t have permission to access it."
        );
    }

    #[test]
    fn error_message_falls_back_to_the_whole_output() {
        assert_eq!(error_message("  something else\n"), "something else");
        assert_eq!(error_message(""), "");
    }
}
