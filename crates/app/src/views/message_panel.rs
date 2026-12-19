use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// 內容區置中的訊息，例如尚未選資料夾、已取消、發生錯誤、沒有找到重複。
#[derive(IntoElement)]
pub struct MessagePanel {
    message: String,
    hint: Option<String>,
}

impl MessagePanel {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }
}

impl RenderOnce for MessagePanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_2()
            .child(div().text_xl().child(self.message))
            .when_some(self.hint, |this, hint| {
                this.child(
                    div()
                        .text_sm()
                        .text_color(theme.muted_foreground)
                        .child(hint),
                )
            })
    }
}
