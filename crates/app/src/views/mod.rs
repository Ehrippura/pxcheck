//! 畫面。`MainView` 是視窗的根畫面，其餘為只負責繪製的元件。
//! 介面文字經由 `t!` 或 `text` 模組取得，不寫死在程式碼裡。

mod disposal_dialog;
mod failure_list;
mod group_detail;
mod group_list;
mod image_card;
mod main_view;
mod message_panel;
mod progress_panel;
mod status_bar;
mod text;
mod toolbar;

pub use disposal_dialog::{ConfirmDisposal, DisposalResult};
pub use main_view::MainView;
