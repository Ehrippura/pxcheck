//! pxcheck 的比對核心，不依賴 GUI。
//!
//! 不產生介面文字：錯誤與狀態以型別回傳，由呼叫端翻譯。
//!
//! 主要入口是 [`analyze`]：掃描資料夾 → 讀檔、解碼、雜湊 → 分組。
//! 相似的判斷除了感知雜湊，也看顏色分布（[`color`]），並比對旋轉、翻轉後的版本（[`transform`]）。
//! 以 [`HashCache`] 記住每個檔案的雜湊，重新分析同一個資料夾時不必重新讀檔。
//! 感知雜湊演算法可替換，見 [`perceptual`]。
//! 使用者決定刪除的檔案以 [`dispose_all`] 移到資源回收筒或指定資料夾，並寫入 [`ActionLog`]；
//! 之後可以用 [`restore_all`] 放回原處。

pub mod action_log;
pub mod analyze;
pub mod cache;
pub mod color;
pub mod content_hash;
pub mod decode;
pub mod dispose;
pub mod error;
pub mod features;
pub mod formats;
pub mod group;
pub mod perceptual;
pub mod record;
pub mod scan;
pub mod sensitivity;
pub mod thumbnail;
pub mod transform;

pub use action_log::ActionLog;
pub use analyze::{Analysis, AnalyzeOptions, Progress, analyze};
pub use cache::HashCache;
pub use color::ColorSignature;
pub use content_hash::ContentHash;
pub use dispose::{
    DisposalItem, DisposalReport, DisposeError, Disposer, MoveToFolder, Moved, RecycleBin,
    RestoreError, RestoreReport, dispose_all, restore_all,
};
pub use error::{Error, Failure, FailureKind};
pub use features::Features;
pub use group::{Group, GroupKind, GroupMember, GroupOrder, find_groups, sort_groups};
pub use perceptual::{PerceptualHash, PerceptualHasher, similarity};
pub use record::ImageRecord;
pub use scan::{ImageFile, ScanOptions};
pub use sensitivity::Sensitivity;
pub use thumbnail::load_thumbnail;
pub use transform::Transform;
