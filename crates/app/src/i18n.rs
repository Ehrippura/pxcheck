//! 多語系設定。
//!
//! 介面文字放在 `crates/app/locales/app.yml`，程式中以 `t!("key")` 取用。
//! 語系設定由 rust-i18n 全域保存，gpui-component 內建元件的文字也會跟著切換。
//!
//! 新增語系：在 `app.yml` 每個 key 下加上該語系的翻譯，並加入 [`SUPPORTED_LOCALES`]。
//! 字型維持系統預設，不依語系指定。

/// 預設語系，也是缺少翻譯時的後備語系（見 `main.rs` 的 `i18n!`）。
pub const DEFAULT_LOCALE: &str = "zh-TW";

/// 已提供完整翻譯的語系。
pub const SUPPORTED_LOCALES: &[&str] = &["zh-TW"];

/// 依平台而不同的文字，在語系檔中以平台名稱分開：`<key>.windows`、`<key>.macos`、`<key>.linux`。
/// 例如 Windows 的「資源回收筒」在 macOS 與 Linux 為「垃圾桶」。
/// 這裡是目前平台的名稱，Windows、macOS 以外的平台都用 Linux 的文字。
const PLATFORM: &str = if cfg!(windows) {
    "windows"
} else if cfg!(target_os = "macos") {
    "macos"
} else {
    "linux"
};

/// 依平台而不同的文字在目前平台的 key，例如 `platform_key("result.title")` 在 macOS 上為
/// `result.title.macos`。測試會檢查每個用到的 key 在每個平台都有翻譯。
pub fn platform_key(key: &str) -> String {
    format!("{key}.{PLATFORM}")
}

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
            t!("progress.hashing", locale = "zh-TW", done = 3, total = 10),
            "分析中 3 / 10"
        );
        // YAML 中沒加引號時，空白後的 # 會被當成註解而截斷
        assert_eq!(
            t!(
                "group.header",
                locale = "zh-TW",
                number = 2,
                kind = "相似",
                count = 4
            ),
            "群組 #2 · 相似 · 4 張"
        );
    }

    /// 程式中每個 `t!("key")` 在每個支援的語系都要有翻譯，避免 key 打錯或漏加。
    /// `platform_key("key")` 的 key 要在每個平台都有翻譯，不只是目前編譯的平台。
    #[test]
    fn every_key_used_in_code_is_translated() {
        const PLATFORMS: &[&str] = &["windows", "macos", "linux"];
        assert!(PLATFORMS.contains(&PLATFORM));
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut keys = keys_used_in(&src, "t!(\"");
        assert!(keys.len() > 20, "只找到 {} 個 key", keys.len());
        let platform_keys = keys_used_in(&src, "platform_key(\"");
        assert!(!platform_keys.is_empty(), "沒有找到依平台的 key");
        for key in &platform_keys {
            keys.extend(PLATFORMS.iter().map(|platform| format!("{key}.{platform}")));
        }
        for locale in SUPPORTED_LOCALES {
            for key in &keys {
                assert_ne!(
                    t!(key.as_str(), locale = locale),
                    key.as_str(),
                    "{locale} 缺少翻譯：{key}"
                );
            }
        }
    }

    /// 找出程式中緊接在 `marker`（例如 t 巨集的開頭與引號）之後、以字串寫出的 key。
    fn keys_used_in(dir: &std::path::Path, marker: &str) -> std::collections::BTreeSet<String> {
        let mut keys = std::collections::BTreeSet::new();
        for entry in std::fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                keys.extend(keys_used_in(&path, marker));
            } else if path.extension().is_some_and(|ext| ext == "rs") {
                let source = std::fs::read_to_string(&path).unwrap();
                for (start, _) in source.match_indices(marker) {
                    // 排除 format! 這類名稱以 t 結尾的巨集
                    let previous = source[..start].chars().next_back();
                    if previous.is_some_and(|c| c.is_alphanumeric() || c == '_') {
                        continue;
                    }
                    let rest = &source[start + marker.len()..];
                    let key = &rest[..rest.find('"').unwrap()];
                    // 這個檔案裡說明用的範例
                    if key != "key" {
                        keys.insert(key.to_string());
                    }
                }
            }
        }
        keys
    }

    #[test]
    fn unsupported_locale_falls_back_to_default() {
        set_locale("xx-YY");
        assert_eq!(&*rust_i18n::locale(), DEFAULT_LOCALE);
    }
}
