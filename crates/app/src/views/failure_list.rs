use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use rust_i18n::t;

use crate::model::ScanResults;

use super::text;

/// 右側內容區：無法讀取或解碼的檔案與原因。
#[derive(IntoElement)]
pub struct FailureList {
    rows: Vec<(String, String)>,
}

impl FailureList {
    pub fn new(results: &ScanResults) -> Self {
        let rows = results
            .failures()
            .iter()
            .map(|failure| {
                (
                    results.relative(&failure.path).display().to_string(),
                    text::failure_reason(&failure.kind),
                )
            })
            .collect();
        Self { rows }
    }
}

impl RenderOnce for FailureList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(t!("failures.title", count = self.rows.len()).into_owned()),
            )
            .child(
                div().flex_1().min_h_0().overflow_hidden().child(
                    v_flex().size_full().overflow_y_scrollbar().children(
                        self.rows.into_iter().map(|(path, reason)| {
                            h_flex()
                                .px_4()
                                .py_2()
                                .gap_4()
                                .border_b_1()
                                .border_color(theme.border)
                                .text_sm()
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .overflow_hidden()
                                        .text_ellipsis()
                                        .whitespace_nowrap()
                                        .child(path),
                                )
                                .child(div().text_color(theme.danger).child(reason))
                        }),
                    ),
                ),
            )
    }
}
