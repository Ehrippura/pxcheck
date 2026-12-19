//! pxcheck 的比對核心，不依賴 GUI。
//!
//! 不產生介面文字：錯誤與狀態以型別回傳，由呼叫端翻譯。
//!
//! 主要入口是 [`analyze`]：掃描資料夾 → 讀檔、解碼、雜湊 → 分組。
//! 感知雜湊演算法可替換，見 [`perceptual`]。

pub mod analyze;
pub mod content_hash;
pub mod decode;
pub mod error;
pub mod formats;
pub mod group;
pub mod perceptual;
pub mod record;
pub mod scan;
pub mod sensitivity;
pub mod thumbnail;

pub use analyze::{Analysis, AnalyzeOptions, Progress, analyze};
pub use content_hash::ContentHash;
pub use error::{Error, Failure, FailureKind};
pub use group::{Group, GroupKind, GroupMember, find_groups};
pub use perceptual::{PerceptualHash, PerceptualHasher, similarity};
pub use record::ImageRecord;
pub use scan::{ImageFile, ScanOptions};
pub use sensitivity::Sensitivity;
pub use thumbnail::load_thumbnail;
