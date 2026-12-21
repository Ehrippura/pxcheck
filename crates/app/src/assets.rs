//! 程式使用的圖示資源：gpui-kit 預設內嵌的一組，加上預設中沒有、需要另外內嵌的圖示。
//!
//! 預設只內嵌約 100 個圖示，其他 Lucide 圖示要列在 [`ExtraIcons`] 中，否則會顯示成空白。

use std::borrow::Cow;

use gpui_kit::assets::{Assets, icon_assets};
use gpui_kit::{AssetSource, Result, SharedString};

// 群組清單的排序按鈕、工具列的語言按鈕
icon_assets!(ExtraIcons, [ArrowUpDown, Languages]);

/// 先找另外內嵌的圖示，找不到再交給 gpui-kit 預設的那組。
pub struct AppAssets;

impl AssetSource for AppAssets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match ExtraIcons.load(path)? {
            Some(data) => Ok(Some(data)),
            None => Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        let mut paths = ExtraIcons.list(path)?;
        paths.extend(Assets.list(path)?);
        Ok(paths)
    }
}

#[cfg(test)]
mod tests {
    use gpui_kit::assets::IconName;

    use super::*;

    #[test]
    fn loads_extra_and_default_icons() {
        for icon in [IconName::ArrowUpDown, IconName::Languages, IconName::Check] {
            let path = icon.path();
            assert!(
                matches!(AppAssets.load(&path), Ok(Some(data)) if !data.is_empty()),
                "{path}"
            );
        }
    }
}
