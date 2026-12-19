//! 使用者操作的流程：串起系統對話框與狀態模型，讓畫面只負責觸發。

use gpui_kit::{App, Entity, PathPromptOptions, SharedString};
use rust_i18n::t;

use crate::model::{FolderScan, ScanError};

/// 開啟系統的資料夾選擇視窗，選定後開始掃描。使用者取消時不做任何事。
pub fn pick_folder(scan: Entity<FolderScan>, cx: &mut App) {
    let picked = cx.prompt_for_paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        // 在 Windows 上這是對話框確認按鈕的文字，不是標題
        prompt: Some(t!("dialog.pick_folder_confirm").into_owned().into()),
    });

    cx.spawn(async move |cx| {
        let folder = match picked.await {
            Ok(Ok(Some(mut paths))) => paths.pop(),
            // 使用者取消，或對話框在回應前就被關閉
            Ok(Ok(None)) | Err(_) => None,
            Ok(Err(err)) => {
                let detail: SharedString = err.to_string().into();
                scan.update(cx, |scan, cx| scan.fail(ScanError::Dialog(detail), cx));
                None
            }
        };

        if let Some(folder) = folder {
            scan.update(cx, |scan, cx| scan.start(folder, cx));
        }
    })
    .detach();
}
