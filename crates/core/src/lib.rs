//! pxcheck 的比對核心，不依賴 GUI。
//!
//! 不產生介面文字：錯誤與狀態以型別回傳，由呼叫端翻譯。
//!
//! 主要入口是 [`analyze`]：掃描資料夾 → 讀檔、解碼、雜湊 → 分組。

pub mod analyze;
pub mod error;
pub mod formats;
pub mod group;
pub mod hash;
pub mod record;
pub mod scan;

pub use analyze::{Analysis, AnalyzeOptions, DEFAULT_THRESHOLD, Progress, analyze};
pub use error::{Error, Failure, FailureKind};
pub use group::{Group, GroupKind, GroupMember};
pub use hash::{ContentHash, PerceptualHash, similarity};
pub use record::ImageRecord;
pub use scan::{ImageFile, ScanOptions};
