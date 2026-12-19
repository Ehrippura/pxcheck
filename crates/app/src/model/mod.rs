//! 應用程式的狀態（GPUI Entity）與背景工作，不含畫面，也不產生介面文字。

mod disposal;
mod progress;
mod results;
mod review;
mod scan;
mod thumbnails;

pub use disposal::{DisposalSummary, LogStatus};
pub use results::ScanResults;
pub use review::{DisposalPlan, GroupAction, GroupMarks, Mark};
pub use scan::{Scan, ScanError, ScanEvent, ScanState, Selection};
pub use thumbnails::Thumbnail;
