//! 淺色／深色主題的套用。
//!
//! 畫面的顏色都取自 gpui-component 的主題（`cx.theme()`），它內建淺色與深色兩套，
//! 這裡決定用哪一套，並調整深色的背景色。macOS 另外設定 `NSApplication.appearance`，
//! 讓標題列等原生的部分一起改變；Windows 與 Linux 上沒有作用，標題列維持系統的樣式。

use std::rc::Rc;

use gpui_kit::component::{Theme, ThemeConfig, ThemeMode};
use gpui_kit::{App, Window, WindowAppearance};

use crate::model::Appearance;

/// 調整過的深色主題的名稱。與 gpui-component 內建的名稱不同，
/// 主題清單重新載入時才不會被換回內建的那套。
const DARK_THEME_NAME: &str = "pxcheck Dark";

/// 深色主題的主背景。內建的是 #0a0a0a，接近純黑，改成較亮的黑灰。
const DARK_BACKGROUND: &str = "#181818";

/// 深色主題的狀態列。內建的深色主題中狀態列比主背景稍亮，維持這個層次。
const DARK_STATUS_BAR: &str = "#1f1f1f";

/// 換掉內建深色主題的背景色。啟動時、開啟視窗之前呼叫一次；
/// 之後切換到深色時（`Theme::change`）就會套用這裡的顏色。
pub fn init(cx: &mut App) {
    let theme = Theme::global_mut(cx);
    theme.dark_theme = Rc::new(customize_dark(&theme.dark_theme));
}

/// 以內建的深色主題為底，換掉背景色。
///
/// 內建主題中與主背景同色的部分（選單、清單等）一起改，維持原本的層次；
/// 對話框直接使用主背景。
fn customize_dark(base: &ThemeConfig) -> ThemeConfig {
    let mut config = base.clone();
    config.name = DARK_THEME_NAME.into();
    let colors = &mut config.colors;
    for color in [
        &mut colors.background,
        &mut colors.popover,
        &mut colors.list,
        &mut colors.sidebar,
        &mut colors.table,
        &mut colors.accordion,
        &mut colors.group_box,
        &mut colors.tab_active,
    ] {
        *color = Some(DARK_BACKGROUND.into());
    }
    for color in [&mut colors.title_bar, &mut colors.status_bar] {
        *color = Some(DARK_STATUS_BAR.into());
    }
    config
}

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

#[cfg(test)]
mod tests {
    use gpui_kit::component::try_parse_color;

    use super::*;

    /// 顏色字串寫錯時 gpui-component 會改用內建的顏色，不會出錯，所以實際套用一次確認。
    #[test]
    fn dark_colors_are_applied() {
        let mut base = ThemeConfig::default();
        base.mode = ThemeMode::Dark;
        let mut theme = Theme::default();
        theme.apply_config(&Rc::new(customize_dark(&base)));

        let colors = &theme.colors;
        let background = try_parse_color(DARK_BACKGROUND).unwrap();
        assert_eq!(colors.background, background);
        assert_eq!(colors.popover, background);
        assert_eq!(colors.list, background);
        assert_eq!(colors.status_bar, try_parse_color(DARK_STATUS_BAR).unwrap());
        assert_eq!(theme.dark_theme.name, DARK_THEME_NAME);
    }
}
