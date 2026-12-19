//! 對話框共用的元件。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;

/// 關閉對話框的按鈕。不用 `DialogClose`：它會撐滿整列，讓按鈕寬度不一致。
pub(super) fn close_button(id: &'static str, label: String) -> Button {
    Button::new(id)
        .label(label)
        .on_click(|_, window, cx| window.close_dialog(cx))
}
