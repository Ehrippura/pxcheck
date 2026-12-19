//! 快捷鍵：把動作（見 `keymap.rs`）接到工作階段的操作，以及說明對話框中的清單。

use gpui_kit::component::kbd::Kbd;
use gpui_kit::component::{h_flex, v_flex};
use gpui_kit::*;
use rust_i18n::t;

use crate::commands;
use crate::keymap::{self, *};
use crate::model::{GroupAction, Mark, Scan};

/// 在主畫面的根元素上處理所有快捷鍵動作。
pub fn handle_actions(element: Div, scan: &Entity<Scan>) -> Div {
    let picker = scan.clone();
    element
        .on_action(update::<PreviousGroup>(scan, |scan, cx| {
            scan.select_adjacent_group(-1, cx)
        }))
        .on_action(update::<NextGroup>(scan, |scan, cx| {
            scan.select_adjacent_group(1, cx)
        }))
        .on_action(update::<PreviousImage>(scan, |scan, cx| {
            scan.move_current_member(-1, cx)
        }))
        .on_action(update::<NextImage>(scan, |scan, cx| {
            scan.move_current_member(1, cx)
        }))
        .on_action(update::<ToggleKeep>(scan, |scan, cx| {
            scan.toggle_current_mark(Mark::Keep, cx)
        }))
        .on_action(update::<ToggleDelete>(scan, |scan, cx| {
            scan.toggle_current_mark(Mark::Delete, cx)
        }))
        .on_action(update::<KeepSuggested>(scan, |scan, cx| {
            scan.mark_selected_group(GroupAction::KeepSuggested, cx)
        }))
        .on_action(update::<KeepAll>(scan, |scan, cx| {
            scan.mark_selected_group(GroupAction::KeepAll, cx)
        }))
        .on_action(update::<TogglePreview>(scan, |scan, cx| {
            scan.toggle_preview(cx)
        }))
        .on_action(update::<Cancel>(scan, |scan, cx| {
            if !scan.close_preview(cx) {
                scan.cancel(cx);
            }
        }))
        .on_action(update::<Rescan>(scan, |scan, cx| scan.rescan(cx)))
        .on_action(move |_: &PickFolder, _, cx| {
            // 與工具列的按鈕相同，忙碌時不能換資料夾
            if !picker.read(cx).is_busy() {
                commands::pick_folder(picker.clone(), cx);
            }
        })
        .on_action(|_: &ShowShortcuts, window, cx| commands::show_shortcuts(window, cx))
}

/// 收到動作 `A` 時對工作階段呼叫 `f`。
fn update<A: Action>(
    scan: &Entity<Scan>,
    f: impl Fn(&mut Scan, &mut Context<Scan>) + 'static,
) -> impl Fn(&A, &mut Window, &mut App) + 'static {
    let scan = scan.clone();
    move |_, _, cx| scan.update(cx, |scan, cx| f(scan, cx))
}

/// 說明對話框的內容：每個動作的按鍵與說明。按鍵從綁定中查詢。
#[derive(IntoElement, Clone)]
pub struct ShortcutList;

impl RenderOnce for ShortcutList {
    fn render(self, window: &mut Window, _: &mut App) -> impl IntoElement {
        v_flex()
            .gap_1()
            .children(keymap::help().into_iter().map(|(action, description)| {
                h_flex()
                    .gap_3()
                    .child(
                        h_flex()
                            .w(px(88.))
                            .justify_end()
                            .children(Kbd::binding_for_action(
                                action.as_ref(),
                                Some(keymap::CONTEXT),
                                window,
                            )),
                    )
                    .child(div().text_sm().child(t!(description).into_owned()))
            }))
    }
}
