//! 多語系設定。
//!
//! 介面文字放在 `crates/app/locales/app.yml`，程式中以 `t!("key")` 取用。
//! 語系設定由 rust-i18n 全域保存，gpui-component 內建元件的文字也會跟著切換。
//!
//! 新增語系：在 `app.yml` 每個 key 下加上該語系的翻譯，加入 [`SUPPORTED_LOCALES`]，
//! 並在 `fonts.rs` 視需要指定字型。

/// 預設語系，也是缺少翻譯時的後備語系（見 `main.rs` 的 `i18n!`）。
pub const DEFAULT_LOCALE: &str = "zh-TW";

/// 已提供完整翻譯的語系。
pub const SUPPORTED_LOCALES: &[&str] = &["zh-TW"];

/// 套用預設語系。
///
/// 不依作業系統語言自動選擇：系統語言不一定是使用者想要的介面語言
/// （例如在日文 Windows 上使用繁體中文介面）。之後在設定中讓使用者選擇。
pub fn init() {
    set_locale(DEFAULT_LOCALE);
}

/// 切換語系。不支援的語系會改用預設語系。
pub fn set_locale(locale: &str) {
    let locale = if SUPPORTED_LOCALES.contains(&locale) {
        locale
    } else {
        DEFAULT_LOCALE
    };
    rust_i18n::set_locale(locale);
}

pub fn current_locale() -> String {
    rust_i18n::locale().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_i18n::t;

    #[test]
    fn supported_locales_have_translations() {
        let available = rust_i18n::available_locales!();
        for locale in SUPPORTED_LOCALES {
            assert!(
                available.iter().any(|available| available == locale),
                "缺少語系檔：{locale}"
            );
        }
    }

    #[test]
    fn translates_keys_and_interpolates() {
        // 缺少翻譯時 t! 會回傳 key 本身
        assert_eq!(t!("toolbar.pick_folder", locale = "zh-TW"), "選擇資料夾");
        assert_eq!(
            t!("status.counted", locale = "zh-TW", count = 3),
            "找到 3 張圖片（僅第一層）"
        );
    }

    #[test]
    fn unsupported_locale_falls_back_to_default() {
        set_locale("xx-YY");
        assert_eq!(current_locale(), DEFAULT_LOCALE);
    }
}
