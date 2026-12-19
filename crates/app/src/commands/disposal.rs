//! 移走標記刪除的檔案：確認 → 處理 → 顯示結果，以及復原的結果。

use std::io;
use std::rc::Rc;

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::dialog::DialogFooter;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use super::dialog::close_button;
use crate::i18n::platform_key;
use crate::model::{DisposalMethod, DisposalSummary, LogStatus, RestoreSummary, Scan};
use crate::views::{ConfirmDisposal, DisposalResult, RestoreResult, text};

const DIALOG_WIDTH: f32 = 560.;

/// 列出要移走的檔案、選擇移走的方式，確認後開始處理。沒有標記刪除的檔案時不做任何事。
pub fn confirm_disposal(scan: Entity<Scan>, window: &mut Window, cx: &mut App) {
    let state = scan.read(cx);
    let (Some(plan), Some(results)) = (state.disposal_plan(), state.results()) else {
        return;
    };
    let content = ConfirmDisposal::new(&plan, results, scan.clone());
    let plan = Rc::new(plan);

    window.open_dialog(cx, move |dialog, _, cx| {
        let method = scan.read(cx).disposal_method();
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
                            .label(text::disposal_action(method))
                            .on_click(move |_, window, cx| {
                                window.close_dialog(cx);
                                scan.update(cx, |scan, cx| scan.dispose(&plan, cx));
                            }),
                    ),
            )
    });
}

/// 顯示處理結果，可以開啟操作記錄或復原。
pub fn show_disposal_result(
    scan: &Entity<Scan>,
    summary: &DisposalSummary,
    window: &mut Window,
    cx: &mut App,
) {
    let state = scan.read(cx);
    let content = DisposalResult::new(summary, state.results());
    let can_undo = state.undoable().is_some();
    let title = match (content.is_complete(), summary.method) {
        (false, _) => t!("result.title_incomplete"),
        (true, DisposalMethod::RecycleBin) => t!(platform_key("result.title")),
        (true, DisposalMethod::DuplicatesFolder) => t!("result.title_folder"),
    }
    .into_owned();
    let scan = scan.clone();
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
                    .when(can_undo, |footer| {
                        let scan = scan.clone();
                        footer.child(
                            Button::new("undo-disposal")
                                .label(t!("result.undo").into_owned())
                                .on_click(move |_, window, cx| {
                                    window.close_dialog(cx);
                                    scan.update(cx, |scan, cx| scan.undo_disposal(cx));
                                }),
                        )
                    })
                    .child(close_button("close-result", t!("result.close").into_owned()).primary()),
            )
    });
}

/// 顯示復原的結果。
pub fn show_restore_result(summary: &RestoreSummary, window: &mut Window, cx: &mut App) {
    let content = RestoreResult::new(summary);
    let title = if content.is_complete() {
        t!("restore.title")
    } else {
        t!("restore.title_incomplete")
    }
    .into_owned();
    window.open_dialog(cx, move |dialog, _, _| {
        dialog
            .title(title.clone())
            .width(px(DIALOG_WIDTH))
            .child(content.clone())
            .footer(
                DialogFooter::new().child(
                    close_button("close-restore", t!("result.close").into_owned()).primary(),
                ),
            )
    });
}

/// 無法開始移走或復原（例如無法建立執行緒）。檔案都沒有動。
pub fn show_not_started(error: &Rc<io::Error>, window: &mut Window, cx: &mut App) {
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
