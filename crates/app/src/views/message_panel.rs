use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;

/// 內容區置中的訊息，例如尚未選資料夾、已取消、發生錯誤、沒有找到重複。
/// 可以在下方加上一個操作按鈕。
#[derive(IntoElement)]
pub struct MessagePanel {
    message: String,
    hint: Option<String>,
    action: Option<AnyElement>,
}

impl MessagePanel {
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            hint: None,
            action: None,
        }
    }

    pub fn hint(mut self, hint: impl Into<String>) -> Self {
        self.hint = Some(hint.into());
        self
    }

    pub fn action(mut self, action: impl IntoElement) -> Self {
        self.action = Some(action.into_any_element());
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
            .when_some(self.action, |this, action| {
                this.child(div().mt_2().child(action))
            })
    }
}
