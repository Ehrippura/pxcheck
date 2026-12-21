//! 切換介面語言。

use gpui_kit::{App, Entity};

use crate::model::{Language, Scan};
use crate::{i18n, menu};

/// 套用語言：介面文字與選單列。開啟視窗時以設定中的語言套用一次。
pub fn apply_language(language: Language, cx: &mut App) {
    i18n::apply(language);
    // 選單列（macOS）的文字在設定時決定，要重新設定
    menu::set_menus(cx);
}

/// 記下設定、立即套用，並重繪所有視窗。
pub fn set_language(scan: &Entity<Scan>, language: Language, cx: &mut App) {
    scan.update(cx, |scan, cx| scan.set_language(language, cx));
    apply_language(language, cx);
    cx.refresh_windows();
}
