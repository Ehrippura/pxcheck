//! 介面語言。套用的方式見 `i18n.rs`。

/// 介面語言。預設為繁體中文，不依作業系統語言決定：
/// 系統語言不一定是使用者想要的介面語言（例如在日文 Windows 上使用繁體中文介面）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
    #[default]
    TraditionalChinese,
    English,
    Japanese,
}

impl Language {
    pub const ALL: [Language; 3] = [
        Language::TraditionalChinese,
        Language::English,
        Language::Japanese,
    ];

    /// rust-i18n 的語系代碼。與 gpui-component 的語系代碼相同，內建元件的文字也會跟著切換。
    pub const fn locale(self) -> &'static str {
        match self {
            Language::TraditionalChinese => "zh-TW",
            Language::English => "en",
            Language::Japanese => "ja",
        }
    }
}
