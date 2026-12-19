//! 錯誤型別。
//!
//! core 不產生介面文字：呼叫端依變體自行翻譯，`Display` 只供記錄與除錯。

use std::io;
use std::path::PathBuf;

/// 整體流程無法繼續的錯誤。
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// 無法讀取要掃描的資料夾本身。
    #[error("cannot read folder {path}: {source}")]
    Root { path: PathBuf, source: io::Error },
    /// 呼叫端要求取消。
    #[error("cancelled")]
    Cancelled,
}

/// 單一檔案處理失敗的原因。不會中止整體流程，會記錄在結果中。
#[derive(Debug, thiserror::Error)]
pub enum FailureKind {
    /// 讀取失敗（權限不足、檔案在掃描途中被移除等）。
    #[error("read failed: {0}")]
    Io(#[from] io::Error),
    /// 檔案格式不支援（例如副檔名是 .jpg 但內容是別的格式）。
    #[error("unsupported format: {0}")]
    Unsupported(String),
    /// 圖片太大，超過解碼的記憶體上限。
    #[error("image too large to decode")]
    TooLarge,
    /// 檔案損毀，無法解碼。
    #[error("corrupt image: {0}")]
    Corrupt(String),
}

impl From<image::ImageError> for FailureKind {
    fn from(error: image::ImageError) -> Self {
        use image::ImageError;
        match error {
            ImageError::IoError(err) => Self::Io(err),
            ImageError::Unsupported(err) => Self::Unsupported(err.to_string()),
            ImageError::Limits(_) => Self::TooLarge,
            other => Self::Corrupt(other.to_string()),
        }
    }
}

/// 單一檔案的處理失敗。
#[derive(Debug)]
pub struct Failure {
    pub path: PathBuf,
    pub kind: FailureKind,
}
