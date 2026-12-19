//! 選單列與結束程式。
//!
//! gpui 不會自動建立選單：沒有設定時，macOS 的應用程式選單是空的，Cmd+Q 也沒有作用。
//! Windows 與 Linux 的視窗沒有選單列，只有快捷鍵（見 `keymap.rs`）。

use gpui_kit::{App, Menu, MenuItem};
use rust_i18n::t;

use crate::keymap::Quit;

pub fn init(cx: &mut App) {
    cx.on_action(|_: &Quit, cx| cx.quit());
    // 選單文字在這裡決定，之後若能在程式中切換語系，切換後要重新設定。
    // macOS 會以程式名稱顯示第一個選單，這裡的名稱不會出現在畫面上。
    cx.set_menus([
        Menu::new("pxcheck").items([MenuItem::action(t!("menu.quit").into_owned(), Quit)])
    ]);
}
