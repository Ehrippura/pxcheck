//! 淺色／深色主題的套用。
//!
//! 畫面的顏色都取自 gpui-component 的主題（`cx.theme()`），它內建淺色與深色兩套，
//! 這裡只決定用哪一套。macOS 另外設定 `NSApplication.appearance`，讓標題列等原生的部分
//! 一起改變；Windows 與 Linux 上沒有作用，標題列維持系統的樣式。

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{App, Window, WindowAppearance};

use crate::model::Appearance;

/// 依設定套用主題。開啟視窗與使用者切換時呼叫。
pub fn apply(appearance: Appearance, window: &mut Window, cx: &mut App) {
    cx.set_window_appearance(match appearance {
        Appearance::System => None,
        Appearance::Light => Some(WindowAppearance::Light),
        Appearance::Dark => Some(WindowAppearance::Dark),
    });
    let mode = match appearance {
        // 從指定的外觀改回跟隨系統時，視窗的外觀可能稍後才更新，
        // 屆時由 `appearance_changed` 再套用一次。
        Appearance::System => ThemeMode::from(window.appearance()),
        Appearance::Light => ThemeMode::Light,
        Appearance::Dark => ThemeMode::Dark,
    };
    Theme::change(mode, Some(window), cx);
}

/// 視窗的外觀改變時呼叫（系統切換淺色／深色，或 macOS 上套用了指定的外觀）。
/// 只有跟隨系統時才需要換主題。
pub fn appearance_changed(appearance: Appearance, window: &mut Window, cx: &mut App) {
    if appearance == Appearance::System {
        Theme::change(window.appearance(), Some(window), cx);
    }
}
