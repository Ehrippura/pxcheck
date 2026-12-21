//! 應用程式的狀態（GPUI Entity）與背景工作，不含畫面，也不產生介面文字。

mod appearance;
mod disposal;
mod language;
mod paths;
mod preview;
mod progress;
mod restore;
mod results;
mod review;
mod scan;
mod settings;
mod thumbnails;

pub use appearance::Appearance;
pub use disposal::{DisposalMethod, DisposalSummary, LogStatus, duplicates_dir};
pub use language::Language;
pub use preview::PreviewImage;
pub use restore::RestoreSummary;
pub use results::ScanResults;
pub use review::{DisposalPlan, GroupAction, GroupMarks, Mark};
pub use scan::{Scan, ScanError, ScanEvent, ScanState, Selection};
pub use thumbnails::Thumbnail;
