//! 使用者操作的流程：串起對話框與狀態模型，讓畫面只負責觸發。

mod disposal;
mod folder;

pub use disposal::{confirm_disposal, show_disposal_not_started, show_disposal_result};
pub use folder::pick_folder;
