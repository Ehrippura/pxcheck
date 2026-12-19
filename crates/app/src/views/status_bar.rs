use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{
    ActiveTheme as _, Disableable as _, Selectable as _, Sizable as _, h_flex,
};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::commands;
use crate::keymap::{self, ShowShortcuts};
use crate::model::{Scan, Selection};

use super::text;

/// 底部狀態列：分析結果摘要、檢視無法處理的檔案、快捷鍵說明、復原上一次的移動、
/// 標記刪除的數量與移走檔案的按鈕。
#[derive(IntoElement)]
pub struct StatusBar {
    scan: Entity<Scan>,
}

impl StatusBar {
    pub fn new(scan: Entity<Scan>) -> Self {
        Self { scan }
    }
}

impl RenderOnce for StatusBar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let state = self.scan.read(cx);
        let Some(results) = state.results() else {
            return div().into_any_element();
        };
        let summary = t!(
            "status.summary",
            images = results.images().len(),
            groups = results.groups().len(),
            threshold = results.threshold()
        )
        .into_owned();
        let failures = results.failures().len();
        let showing_failures = state.selection() == Some(Selection::Failures);
        let (pending, pending_bytes) = state.marks().pending(results);

        let scan = self.scan.clone();
        let failures_button = (failures > 0).then(|| {
            Button::new("show-failures")
                .ghost()
                .small()
                .selected(showing_failures)
                .label(t!("failures.show", count = failures).into_owned())
                .on_click(move |_, _, cx| {
                    scan.update(cx, |scan, cx| scan.select(Selection::Failures, cx))
                })
        });

        let shortcuts_button = Button::new("show-shortcuts")
            .ghost()
            .small()
            .label(t!("shortcuts.button").into_owned())
            .tooltip_with_action(
                t!("shortcuts.show").into_owned(),
                &ShowShortcuts,
                Some(keymap::CONTEXT),
            )
            .on_click(|_, window, cx| commands::show_shortcuts(window, cx));

        let scan = self.scan.clone();
        let undo_button = state.undoable().map(|count| {
            Button::new("undo-disposal")
                .ghost()
                .small()
                .icon(IconName::Undo2)
                .label(t!("status.undo").into_owned())
                .tooltip(t!("status.undo_tip", count = count).into_owned())
                .on_click(move |_, _, cx| scan.update(cx, |scan, cx| scan.undo_disposal(cx)))
        });

        let scan = self.scan.clone();
        let dispose_button = Button::new("dispose")
            .danger()
            .small()
            .label(
                t!(
                    "status.dispose",
                    action = text::disposal_action(state.disposal_method())
                )
                .into_owned(),
            )
            .disabled(pending == 0)
            .on_click(move |_, window, cx| commands::confirm_disposal(scan.clone(), window, cx));

        h_flex()
            .px_4()
            .py_1()
            .gap_3()
            .border_t_1()
            .border_color(theme.border)
            .bg(theme.status_bar)
            .text_sm()
            .text_color(theme.muted_foreground)
            .child(summary)
            .children(failures_button)
            .child(div().flex_1())
            .child(shortcuts_button)
            .children(undo_button)
            .when(pending > 0, |this| {
                this.child(
                    div().text_color(theme.danger).child(
                        t!(
                            "status.pending",
                            count = pending,
                            size = text::size(pending_bytes)
                        )
                        .into_owned(),
                    ),
                )
            })
            .child(dispose_button)
            .into_any_element()
    }
}
