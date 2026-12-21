//! 快捷鍵：動作（action）與預設按鍵。動作由主畫面處理（見 `views/shortcuts.rs`）。
//!
//! 按鍵只在主畫面範圍內有效；對話框開啟時，按鍵交給對話框。結束程式例外，在任何地方都有效。
//! 說明對話框依 [`help`] 的順序列出，按鍵從綁定中查詢，改按鍵時只需修改 [`bindings`]。

use gpui_kit::{Action, App, KeyBinding, actions};

/// 主畫面的按鍵範圍（key context）。
pub const CONTEXT: &str = "MainView";

/// 選擇資料夾：macOS 用 Cmd，其他平台用 Ctrl。
/// （`KeyBinding::new` 不處理依平台轉換的 `secondary-`。）
#[cfg(target_os = "macos")]
const PICK_FOLDER_KEY: &str = "cmd-o";
#[cfg(not(target_os = "macos"))]
const PICK_FOLDER_KEY: &str = "ctrl-o";

/// 結束程式：macOS 用 Cmd+Q（也列在選單中，見 `menu.rs`），其他平台用 Ctrl+Q。
#[cfg(target_os = "macos")]
const QUIT_KEY: &str = "cmd-q";
#[cfg(not(target_os = "macos"))]
const QUIT_KEY: &str = "ctrl-q";

actions!(
    pxcheck,
    [
        /// 上一組。
        PreviousGroup,
        /// 下一組。
        NextGroup,
        /// 組內的上一張。
        PreviousImage,
        /// 組內的下一張。
        NextImage,
        /// 目前的圖片標記保留，再按一次取消。
        ToggleKeep,
        /// 目前的圖片標記刪除，再按一次取消。
        ToggleDelete,
        /// 整組只保留建議的，跳到下一組。
        KeepSuggested,
        /// 整組全部保留，跳到下一組。
        KeepAll,
        /// 預覽目前的圖片，再按一次關閉。
        TogglePreview,
        /// 關閉預覽；沒有預覽時取消分析或移動。
        Cancel,
        /// 選擇資料夾。
        PickFolder,
        /// 重新掃描。
        Rescan,
        /// 顯示快捷鍵說明。
        ShowShortcuts,
        /// 結束程式。
        Quit,
    ]
);

pub fn bind(cx: &mut App) {
    cx.bind_keys(bindings());
}

/// 預設按鍵。按鍵寫錯時 `KeyBinding::new` 會 panic，測試會先發現。
fn bindings() -> Vec<KeyBinding> {
    let context = Some(CONTEXT);
    vec![
        KeyBinding::new("up", PreviousGroup, context),
        KeyBinding::new("down", NextGroup, context),
        KeyBinding::new("left", PreviousImage, context),
        KeyBinding::new("right", NextImage, context),
        KeyBinding::new("k", ToggleKeep, context),
        KeyBinding::new("d", ToggleDelete, context),
        KeyBinding::new("enter", KeepSuggested, context),
        KeyBinding::new("a", KeepAll, context),
        KeyBinding::new("space", TogglePreview, context),
        KeyBinding::new("escape", Cancel, context),
        KeyBinding::new(PICK_FOLDER_KEY, PickFolder, context),
        KeyBinding::new("f5", Rescan, context),
        KeyBinding::new("f1", ShowShortcuts, context),
        // 不限主畫面，對話框開啟時也能結束
        KeyBinding::new(QUIT_KEY, Quit, None),
    ]
}

/// 說明對話框列出的動作與說明文字的 key（見 `locales/app.yml` 的 `shortcuts`）。
pub fn help() -> Vec<(Box<dyn Action>, &'static str)> {
    vec![
        (Box::new(PreviousGroup), "shortcuts.previous_group"),
        (Box::new(NextGroup), "shortcuts.next_group"),
        (Box::new(PreviousImage), "shortcuts.previous_image"),
        (Box::new(NextImage), "shortcuts.next_image"),
        (Box::new(ToggleKeep), "shortcuts.toggle_keep"),
        (Box::new(ToggleDelete), "shortcuts.toggle_delete"),
        (Box::new(KeepSuggested), "shortcuts.keep_suggested"),
        (Box::new(KeepAll), "shortcuts.keep_all"),
        (Box::new(TogglePreview), "shortcuts.toggle_preview"),
        (Box::new(Cancel), "shortcuts.cancel"),
        (Box::new(PickFolder), "shortcuts.pick_folder"),
        (Box::new(Rescan), "shortcuts.rescan"),
        (Box::new(ShowShortcuts), "shortcuts.show"),
        (Box::new(Quit), "shortcuts.quit"),
    ]
}

#[cfg(test)]
mod tests {
    use rust_i18n::t;

    use super::*;
    use crate::model::Language;

    /// 說明清單的文字 key 存在變數中，i18n 的 key 掃描測試找不到，在這裡另外檢查。
    #[test]
    fn help_descriptions_are_translated() {
        for language in Language::ALL {
            let locale = language.locale();
            for (_, key) in help() {
                assert_ne!(t!(key, locale = locale), key, "{locale} 缺少翻譯：{key}");
            }
        }
    }

    #[test]
    fn every_bound_action_is_listed_in_help() {
        let listed: Vec<_> = help().iter().map(|(action, _)| action.name()).collect();
        let bindings = bindings();
        assert_eq!(bindings.len(), listed.len());
        for binding in &bindings {
            let name = binding.action().name();
            assert!(listed.contains(&name), "說明中沒有 {name}");
        }
    }
}
