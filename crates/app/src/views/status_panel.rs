use std::io;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::model::{ScanError, ScanStatus};

/// 內容區：顯示目前的掃描狀態。
#[derive(IntoElement)]
pub struct StatusPanel {
    status: ScanStatus,
}

impl StatusPanel {
    pub fn new(status: ScanStatus) -> Self {
        Self { status }
    }
}

impl RenderOnce for StatusPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();

        div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .child(div().text_xl().child(status_message(&self.status)))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child(t!("status.milestone_note").into_owned()),
            )
    }
}

fn status_message(status: &ScanStatus) -> String {
    match status {
        ScanStatus::Idle => t!("status.idle").into_owned(),
        ScanStatus::Running => t!("status.counting").into_owned(),
        ScanStatus::Counted(count) => t!("status.counted", count = count).into_owned(),
        ScanStatus::Failed(error) => error_message(error),
    }
}

/// 把錯誤翻譯成目前語系的訊息。
///
/// 常見的 I/O 錯誤使用自己的翻譯，不直接顯示作業系統的訊息，
/// 因為那會跟著系統語言（例如日文 Windows 會顯示日文）。
fn error_message(error: &ScanError) -> String {
    match error {
        ScanError::Dialog(detail) => t!("error.dialog", detail = detail).into_owned(),
        ScanError::Io(err) => match err.kind() {
            io::ErrorKind::NotFound => t!("error.not_found").into_owned(),
            io::ErrorKind::PermissionDenied => t!("error.permission_denied").into_owned(),
            _ => t!("error.io", detail = err).into_owned(),
        },
    }
}
