//! 介面用淺色或深色。套用的方式見 `theme.rs`。

/// 介面的外觀。預設跟隨系統，系統切換時一起改變。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Appearance {
    #[default]
    System,
    Light,
    Dark,
}

impl Appearance {
    pub const ALL: [Appearance; 3] = [Appearance::System, Appearance::Light, Appearance::Dark];
}
