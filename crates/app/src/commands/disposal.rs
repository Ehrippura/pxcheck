//! 把標記刪除的檔案移到資源回收筒：確認 → 處理 → 顯示結果。

use std::io;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::model::{DisposalSummary, LogStatus, Scan};
use crate::views::{ConfirmDisposal, DisposalResult};

const DIALOG_WIDTH: f32 = 560.;

/// 關閉對話框的按鈕。不用 `DialogClose`：它會撐滿整列，讓按鈕寬度不一致。
fn close_button(id: &'static str, label: String) -> Button {
    Button::new(id)
        .label(label)
        .on_click(|_, window, cx| window.close_dialog(cx))
}

/// 列出要移走的檔案請使用者確認，確認後開始處理。沒有標記刪除的檔案時不做任何事。
pub fn confirm_disposal(scan: Entity<Scan>, window: &mut Window, cx: &mut App) {
    let state = scan.read(cx);
    let (Some(plan), Some(results)) = (state.disposal_plan(), state.results()) else {
        return;
    };
    let content = ConfirmDisposal::new(&plan, results);
    let plan = Rc::new(plan);

    window.open_dialog(cx, move |dialog, _, _| {
        let (scan, plan) = (scan.clone(), plan.clone());
        dialog
            .title(t!("confirm.title").into_owned())
            .width(px(DIALOG_WIDTH))
            .child(content.clone())
            .footer(
                DialogFooter::new()
                    .child(close_button(
                        "cancel-dispose",
                        t!("confirm.cancel").into_owned(),
                    ))
                    .child(
                        Button::new("confirm-dispose")
                            .danger()
                            .label(t!("confirm.ok").into_owned())
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                scan.update(cx, |scan, cx| scan.dispose(&plan, cx));
                            }),
                    ),
            )
    });
}

/// 顯示處理結果，可以開啟操作記錄。
pub fn show_disposal_result(
    scan: &Entity<Scan>,
    summary: &DisposalSummary,
    window: &mut Window,
    cx: &mut App,
) {
    let content = DisposalResult::new(summary, scan.read(cx).results());
    let title = if content.is_complete() {
        t!("result.title")
    } else {
        t!("result.title_incomplete")
    }
    .into_owned();
    let log_path = match &summary.log {
        LogStatus::Written(path) => Some(path.clone()),
        _ => None,
    };

    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .width(px(DIALOG_WIDTH))
            .child(content.clone())
            .footer(
                DialogFooter::new()
                    .when_some(log_path.clone(), |footer, path| {
                        footer.child(
                            Button::new("open-log")
                                .label(t!("result.open_log").into_owned())
                                .on_click(move |_, _, cx| cx.open_with_system(&path)),
                        )
                    })
                    .child(close_button("close-result", t!("result.close").into_owned()).primary()),
            )
    });
}

/// 無法開始處理（例如無法建立執行緒）。檔案都沒有動。
pub fn show_disposal_not_started(error: &Rc<io::Error>, window: &mut Window, cx: &mut App) {
    let message = t!("result.not_started", detail = error).into_owned();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(t!("result.title_incomplete").into_owned())
            .width(px(DIALOG_WIDTH))
            .child(message.clone())
            .footer(
                DialogFooter::new()
                    .child(close_button("close-result", t!("result.close").into_owned()).primary()),
            )
    });
}
