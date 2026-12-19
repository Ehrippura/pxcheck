//! 移到資源回收筒前的確認內容，以及完成後的結果內容。對話框本身由 `commands` 開啟。

use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::model::{DisposalPlan, DisposalSummary, LogStatus, ScanResults};

use super::text;

/// 清單最多列出的檔案數，其餘只顯示數量。
const MAX_LISTED: usize = 200;
const LIST_MAX_HEIGHT: f32 = 220.;

/// 確認對話框的內容：張數、大小、整組都會移走的警告，以及檔案清單。
#[derive(Clone, IntoElement)]
pub struct ConfirmDisposal {
    body: String,
    warning: Option<String>,
    files: Vec<SharedString>,
    more: usize,
}

impl ConfirmDisposal {
    pub fn new(plan: &DisposalPlan, results: &ScanResults) -> Self {
        let files: Vec<SharedString> = plan
            .items
            .iter()
            .take(MAX_LISTED)
            .map(|item| relative(results, &item.file.path))
            .collect();
        Self {
            body: t!(
                "confirm.body",
                count = plan.items.len(),
                size = text::size(plan.bytes)
            )
            .into_owned(),
            warning: (plan.emptied_groups > 0)
                .then(|| t!("confirm.emptied_groups", count = plan.emptied_groups).into_owned()),
            more: plan.items.len() - files.len(),
            files,
        }
    }
}

impl RenderOnce for ConfirmDisposal {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .gap_3()
            .text_sm()
            .child(self.body)
            .when_some(self.warning, |this, warning| {
                this.child(div().text_color(theme.warning).child(warning))
            })
            .child(file_list(
                "dispose-files",
                self.files
                    .into_iter()
                    .map(|file| div().child(file).into_any_element()),
                cx,
            ))
            .when(self.more > 0, |this| {
                this.child(
                    div()
                        .text_color(theme.muted_foreground)
                        .child(t!("confirm.more", count = self.more).into_owned()),
                )
            })
    }
}

/// 結果對話框的內容：移走的張數與大小、沒有移走的檔案與原因、操作記錄的位置。
#[derive(Clone, IntoElement)]
pub struct DisposalResult {
    done: String,
    stopped: Option<String>,
    failed: Vec<(SharedString, SharedString)>,
    log: String,
    log_failed: bool,
}

impl DisposalResult {
    pub fn new(summary: &DisposalSummary, results: Option<&ScanResults>) -> Self {
        let failed = summary
            .failed
            .iter()
            .map(|(path, error)| {
                let path = match results {
                    Some(results) => relative(results, path),
                    None => path.display().to_string().into(),
                };
                (path, text::dispose_error(error).into())
            })
            .collect();
        Self {
            done: t!(
                "result.done",
                count = summary.disposed,
                size = text::size(summary.freed)
            )
            .into_owned(),
            stopped: (summary.not_processed > 0)
                .then(|| t!("result.stopped", count = summary.not_processed).into_owned()),
            failed,
            log: text::log_status(&summary.log),
            log_failed: !matches!(summary.log, LogStatus::Written(_)),
        }
    }

    /// 全部都處理成功。
    pub fn is_complete(&self) -> bool {
        self.stopped.is_none() && self.failed.is_empty()
    }
}

impl RenderOnce for DisposalResult {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let failed_count = self.failed.len();
        v_flex()
            .gap_3()
            .text_sm()
            .child(self.done)
            .when_some(self.stopped, |this, stopped| this.child(stopped))
            .when(failed_count > 0, |this| {
                this.child(t!("result.failed", count = failed_count).into_owned())
                    .child(file_list(
                        "failed-files",
                        self.failed.into_iter().map(|(path, reason)| {
                            v_flex()
                                .child(path)
                                .child(div().text_color(theme.danger).child(reason))
                                .into_any_element()
                        }),
                        cx,
                    ))
            })
            .child(
                div()
                    .text_xs()
                    .text_color(if self.log_failed {
                        theme.warning
                    } else {
                        theme.muted_foreground
                    })
                    .child(self.log),
            )
    }
}

fn relative(results: &ScanResults, path: &std::path::Path) -> SharedString {
    results.relative(path).display().to_string().into()
}

fn file_list(
    id: &'static str,
    rows: impl Iterator<Item = AnyElement>,
    cx: &App,
) -> impl IntoElement {
    let theme = cx.theme();
    div()
        .border_1()
        .border_color(theme.border)
        .rounded_md()
        .bg(theme.muted)
        .child(
            v_flex()
                .id(id)
                .max_h(px(LIST_MAX_HEIGHT))
                .overflow_y_scrollbar()
                .p_2()
                .gap_1()
                .text_xs()
                .children(rows),
        )
}
