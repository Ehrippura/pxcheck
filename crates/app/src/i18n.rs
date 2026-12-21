//! 多語系設定。
//!
//! 介面文字放在 `crates/app/locales/app.yml`，程式中以 `t!("key")` 取用。
//! 語系設定由 rust-i18n 全域保存，gpui-component 內建元件的文字也會跟著切換。
//!
//! 新增語系：在 `app.yml` 每個 key 下加上該語系的翻譯，並加入 [`Language`]。
//! 字型維持系統預設，不依語系指定。

use crate::model::Language;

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

/// 套用預設語言。設定中的語言在開啟視窗時套用（見 `commands::apply_language`）。
///
/// 不依作業系統語言自動選擇：系統語言不一定是使用者想要的介面語言
/// （例如在日文 Windows 上使用繁體中文介面）。
pub fn init() {
    apply(Language::default());
}

/// 切換介面文字的語言。
pub fn apply(language: Language) {
    rust_i18n::set_locale(language.locale());
}

#[cfg(test)]
mod tests {
    use super::*;
    use rust_i18n::t;

    #[test]
    fn every_language_has_translations() {
        let available = rust_i18n::available_locales!();
        for language in Language::ALL {
            let locale = language.locale();
            assert!(
                available.iter().any(|available| *available == locale),
                "缺少語系：{locale}"
            );
        }
    }

    /// 預設語言就是缺少翻譯時的後備語系（`main.rs` 的 `i18n!`）。
    #[test]
    fn default_language_is_the_fallback() {
        assert_eq!(Language::default().locale(), "zh-TW");
        assert_eq!(
            t!("toolbar.pick_folder", locale = "xx-YY"),
            t!("toolbar.pick_folder", locale = "zh-TW")
        );
    }

    #[test]
    fn translates_keys_and_interpolates() {
        // 缺少翻譯時 t! 會回傳 key 本身
        assert_eq!(t!("toolbar.pick_folder", locale = "zh-TW"), "選擇資料夾");
        assert_eq!(t!("toolbar.pick_folder", locale = "en"), "Choose folder");
        assert_eq!(t!("toolbar.pick_folder", locale = "ja"), "フォルダーを選択");
        assert_eq!(
            t!("progress.hashing", locale = "zh-TW", done = 3, total = 10),
            "分析中 3 / 10"
        );
        assert_eq!(
            t!("progress.hashing", locale = "en", done = 3, total = 10),
            "Analyzing 3 / 10"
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
        for language in Language::ALL {
            let locale = language.locale();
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

    /// 語言選單以各語言自己的名稱列出，例如英文介面中也顯示「日本語」。
    #[test]
    fn languages_are_named_in_their_own_language() {
        let names: Vec<_> = Language::ALL
            .iter()
            .map(|language| t!("language.name", locale = language.locale()))
            .collect();
        assert_eq!(names, ["繁體中文", "English", "日本語"]);
    }

    /// 每個語系的 key 都一樣：程式沒用到、但只在部分語系有的 key 多半是改名時漏改。
    #[test]
    fn every_language_has_the_same_keys() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("locales/app.yml");
        let source = std::fs::read_to_string(path).unwrap();
        let mut keys_by_locale = std::collections::BTreeMap::<&str, Vec<String>>::new();
        let mut parents: Vec<(usize, &str)> = Vec::new();
        for line in source.lines() {
            let trimmed = line.trim_start();
            if trimmed.is_empty() || trimmed.starts_with('#') || trimmed.starts_with('_') {
                continue;
            }
            let indent = line.len() - trimmed.len();
            let Some((name, _)) = trimmed.split_once(':') else {
                continue;
            };
            if Language::ALL
                .iter()
                .any(|language| language.locale() == name)
            {
                let key: Vec<_> = parents
                    .iter()
                    .filter(|(depth, _)| *depth < indent)
                    .map(|(_, part)| *part)
                    .collect();
                keys_by_locale.entry(name).or_default().push(key.join("."));
            } else if name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_') {
                parents.retain(|(depth, _)| *depth < indent);
                parents.push((indent, name));
            }
        }
        let expected = &keys_by_locale[Language::default().locale()];
        assert!(expected.len() > 100, "只找到 {} 個 key", expected.len());
        for language in Language::ALL {
            let locale = language.locale();
            assert_eq!(
                keys_by_locale.get(locale),
                Some(expected),
                "{locale} 的 key 不同"
            );
        }
    }
}
