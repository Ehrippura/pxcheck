//! 應用程式的狀態（GPUI Entity）與背景工作，不含畫面，也不產生介面文字。

mod progress;
mod results;
mod scan;
mod thumbnails;

pub use results::ScanResults;
pub use scan::{Scan, ScanError, ScanState, Selection};
pub use thumbnails::{Thumbnail, Thumbnails};
