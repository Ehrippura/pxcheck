//! 依平台與語系指定介面字型。

use gpui_kit::App;
use gpui_kit::component::theme::Theme;

/// 依目前語系設定介面字型；沒有特別指定的組合維持 gpui-kit 預設（`.SystemUIFont`）。
pub fn configure(locale: &str, cx: &mut App) {
    if let Some(family) = ui_font_family(locale) {
        Theme::update(cx, |theme| theme.font_family = family.into());
    }
}

/// Windows 預設的 `.SystemUIFont` 會依「系統」語言解析：日文、韓文 Windows 上
/// 會變成日韓字型，這類字型把反斜線畫成 ¥ 或 ₩，路徑會顯示成 `C:¥Users¥...`。
/// 因此依「介面」語言指定字型。新增語系時在這裡補上對應字型。
fn ui_font_family(locale: &str) -> Option<&'static str> {
    if cfg!(target_os = "windows") {
        match locale {
            "zh-TW" | "zh-HK" => Some("Microsoft JhengHei UI"),
            _ => None,
        }
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    #[cfg(target_os = "windows")]
    fn traditional_chinese_uses_jhenghei_on_windows() {
        assert_eq!(ui_font_family("zh-TW"), Some("Microsoft JhengHei UI"));
    }

    #[test]
    fn unknown_locale_keeps_default_font() {
        assert_eq!(ui_font_family("xx"), None);
    }
}
