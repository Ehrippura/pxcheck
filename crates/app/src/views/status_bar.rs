use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Selectable as _, Sizable as _, h_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::model::{Scan, Selection};

/// 底部狀態列：分析結果摘要，以及檢視無法處理的檔案的按鈕。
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

        let scan = self.scan.clone();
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
            .child(div().flex_1())
            .when(failures > 0, |this| {
                this.child(
                    Button::new("show-failures")
                        .ghost()
                        .small()
                        .selected(showing_failures)
                        .label(t!("failures.show", count = failures).into_owned())
                        .on_click(move |_, _, cx| {
                            scan.update(cx, |scan, cx| scan.select(Selection::Failures, cx))
                        }),
                )
            })
            .into_any_element()
    }
}
