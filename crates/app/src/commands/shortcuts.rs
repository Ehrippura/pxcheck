//! 快捷鍵說明。

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::ButtonVariants as _;
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::*;
use rust_i18n::t;

use super::dialog::close_button;
use crate::views::ShortcutList;

const DIALOG_WIDTH: f32 = 440.;

/// 列出所有快捷鍵。
pub fn show_shortcuts(window: &mut Window, cx: &mut App) {
    window.open_dialog(cx, |dialog, _, _| {
        dialog
            .title(t!("shortcuts.title").into_owned())
            .width(px(DIALOG_WIDTH))
            .child(ShortcutList)
            .footer(DialogFooter::new().child(
                close_button("close-shortcuts", t!("shortcuts.close").into_owned()).primary(),
            ))
    });
}
