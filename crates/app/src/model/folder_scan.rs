//! 資料夾掃描的狀態與背景工作。
//!
//! 這裡只保存狀態、執行工作，不產生任何介面文字；錯誤以型別保存，
//! 由畫面在顯示時翻譯，切換語系後就能以新語言重新顯示。

use std::io;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use gpui_kit::{Context, SharedString, Task};
use pxcheck_core::scan::{self, ScanOptions};

/// 掃描失敗的原因。
#[derive(Clone, Debug)]
pub enum ScanError {
    /// 系統的資料夾選擇視窗無法開啟（附上平台回報的訊息）。
    Dialog(SharedString),
    /// 讀取資料夾時發生 I/O 錯誤。
    Io(Arc<io::Error>),
}

#[derive(Clone, Debug)]
pub enum ScanStatus {
    Idle,
    Running,
    /// M0：資料夾第一層的圖片數量。
    Counted(usize),
    Failed(ScanError),
}

pub struct FolderScan {
    folder: Option<PathBuf>,
    status: ScanStatus,
    /// 進行中的工作。開始新的掃描時會被取代，舊工作的結果就不會覆蓋新結果。
    task: Option<Task<()>>,
}

impl FolderScan {
    pub fn new() -> Self {
        Self {
            folder: None,
            status: ScanStatus::Idle,
            task: None,
        }
    }

    pub fn folder(&self) -> Option<&Path> {
        self.folder.as_deref()
    }

    pub fn status(&self) -> &ScanStatus {
        &self.status
    }

    /// 開始掃描指定資料夾，取代進行中的掃描。
    pub fn start(&mut self, folder: PathBuf, cx: &mut Context<Self>) {
        self.folder = Some(folder.clone());
        self.status = ScanStatus::Running;
        cx.notify();

        let task = cx.spawn(async move |this, cx| {
            // M2 會改成完整的 pxcheck_core::analyze
            let result = cx
                .background_executor()
                .spawn(async move {
                    let options = ScanOptions { recursive: false };
                    scan::scan(&folder, &options, |_| true).map(|scanned| scanned.files.len())
                })
                .await;

            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(count) => ScanStatus::Counted(count),
                    Err(pxcheck_core::Error::Root { source, .. }) => {
                        ScanStatus::Failed(ScanError::Io(Arc::new(source)))
                    }
                    // 這裡不會取消
                    Err(pxcheck_core::Error::Cancelled) => ScanStatus::Idle,
                };
                this.task = None;
                cx.notify();
            })
            .ok();
        });
        self.task = Some(task);
    }

    /// 記錄在開始掃描前就發生的錯誤（例如資料夾選擇視窗無法開啟）。
    pub fn fail(&mut self, error: ScanError, cx: &mut Context<Self>) {
        self.task = None;
        self.status = ScanStatus::Failed(error);
        cx.notify();
    }
}
