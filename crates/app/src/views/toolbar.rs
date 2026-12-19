use gpui_kit::component::button::{Button, ButtonGroup, ButtonVariants as _};
use gpui_kit::component::checkbox::Checkbox;
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex,
};
use gpui_kit::*;
use pxcheck_core::Sensitivity;
use rust_i18n::t;

use crate::commands;
use crate::keymap::{self, Cancel, PickFolder, Rescan};
use crate::model::Scan;

use super::text;

/// 頂端工具列：選擇資料夾、目前的資料夾、掃描選項、重新掃描／取消。
/// 分析或移動檔案期間只能取消，其他設定暫時停用。
#[derive(IntoElement)]
pub struct Toolbar {
    scan: Entity<Scan>,
}

impl Toolbar {
    pub fn new(scan: Entity<Scan>) -> Self {
        Self { scan }
    }
}

impl RenderOnce for Toolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let state = self.scan.read(cx);
        let (folder_text, folder_color) = match state.folder() {
            Some(folder) => (folder.display().to_string(), theme.foreground),
            None => (t!("toolbar.no_folder").into_owned(), theme.muted_foreground),
        };
        let recursive = state.recursive();
        let current = state.sensitivity();
        let busy = state.is_busy();
        let has_folder = state.folder().is_some();

        let scan = self.scan.clone();
        let pick_button = Button::new("pick-folder")
            .primary()
            .label(t!("toolbar.pick_folder").into_owned())
            .tooltip_with_action(
                t!("shortcuts.pick_folder").into_owned(),
                &PickFolder,
                Some(keymap::CONTEXT),
            )
            .disabled(busy)
            .on_click(move |_, _, cx| commands::pick_folder(scan.clone(), cx));

        let scan = self.scan.clone();
        let recursive_box = Checkbox::new("recursive")
            .label(t!("toolbar.recursive").into_owned())
            .checked(recursive)
            .disabled(busy)
            .on_click(move |checked, _, cx| {
                scan.update(cx, |scan, cx| scan.set_recursive(*checked, cx))
            });

        let scan = self.scan.clone();
        let sensitivity = ButtonGroup::new("sensitivity")
            .outline()
            .small()
            .children(Sensitivity::ALL.into_iter().map(|option| {
                Button::new(SharedString::from(format!("sensitivity-{option:?}")))
                    .label(text::sensitivity(option))
                    .tooltip(text::sensitivity_tip(option))
                    .selected(option == current)
                    .disabled(busy)
            }))
            .on_click(move |clicked: &Vec<usize>, _, cx| {
                if let Some(&index) = clicked.first() {
                    let option = Sensitivity::ALL[index];
                    scan.update(cx, |scan, cx| scan.set_sensitivity(option, cx));
                }
            });

        let scan = self.scan.clone();
        let action = if busy {
            Button::new("cancel")
                .label(t!("toolbar.cancel").into_owned())
                .tooltip_with_action(
                    t!("toolbar.cancel").into_owned(),
                    &Cancel,
                    Some(keymap::CONTEXT),
                )
                .on_click(move |_, _, cx| scan.update(cx, |scan, cx| scan.cancel(cx)))
        } else {
            Button::new("rescan")
                .label(t!("toolbar.rescan").into_owned())
                .tooltip_with_action(
                    t!("shortcuts.rescan").into_owned(),
                    &Rescan,
                    Some(keymap::CONTEXT),
                )
                .disabled(!has_folder)
                .on_click(move |_, _, cx| scan.update(cx, |scan, cx| scan.rescan(cx)))
        };

        h_flex()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(pick_button)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(folder_color)
                    .child(folder_text),
            )
            .child(recursive_box)
            .child(
                h_flex()
                    .gap_2()
                    .child(
                        div()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(t!("sensitivity.label").into_owned()),
                    )
                    .child(sensitivity),
            )
            .child(action)
    }
}
