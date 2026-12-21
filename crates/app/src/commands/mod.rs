//! 使用者操作的流程：串起對話框與狀態模型，讓畫面只負責觸發。

mod appearance;
mod dialog;
mod disposal;
mod folder;
mod language;
mod shortcuts;

pub use appearance::set_appearance;
pub use disposal::{confirm_disposal, show_disposal_result, show_not_started, show_restore_result};
pub use folder::pick_folder;
pub use language::{apply_language, set_language};
pub use shortcuts::show_shortcuts;
