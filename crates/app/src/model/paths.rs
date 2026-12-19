//! pxcheck 在本機存放資料的位置。找不到系統的資料夾時為 `None`，呼叫端略過該功能。

use std::path::PathBuf;

const APP_DIR: &str = "pxcheck";

/// 操作記錄，例如 Windows 上的 `%LOCALAPPDATA%\pxcheck\actions.log`。
pub fn action_log() -> Option<PathBuf> {
    Some(dirs::data_local_dir()?.join(APP_DIR).join("actions.log"))
}

/// 雜湊快取，一個演算法一個檔案，例如 `%LOCALAPPDATA%\pxcheck\cache\phash.bin`。
/// 刪掉也沒關係，下次分析時會重新建立。
pub fn hash_cache(hasher_id: &str) -> Option<PathBuf> {
    Some(
        dirs::cache_dir()?
            .join(APP_DIR)
            .join("cache")
            .join(format!("{hasher_id}.bin")),
    )
}

/// 設定，例如 `%APPDATA%\pxcheck\settings.json`。
pub fn settings() -> Option<PathBuf> {
    Some(dirs::config_dir()?.join(APP_DIR).join("settings.json"))
}
