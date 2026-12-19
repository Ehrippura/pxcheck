//! 移走標記刪除的檔案（資源回收筒或 `_duplicates`）：開始、更新進度、完成後套用結果。
//! 以及復原：把上一次移走的檔案放回原處後重新分析。

use std::rc::Rc;

use gpui_kit::{Context, Task};

use super::{PROGRESS_INTERVAL, Scan, ScanEvent, ScanState, Selection};
use crate::model::disposal::{DisposalJob, DisposalMethod, Finished};
use crate::model::restore::{LastDisposal, RestoreJob, RestoreSummary};
use crate::model::review::DisposalPlan;

/// 進行中的移走檔案。
pub(super) struct Disposal {
    pub(super) job: DisposalJob,
    _poll: Task<()>,
}

/// 進行中的復原。
pub(super) struct Restore {
    job: RestoreJob,
    _poll: Task<()>,
}

impl Scan {
    pub fn disposal_method(&self) -> DisposalMethod {
        self.settings.disposal
    }

    pub fn set_disposal_method(&mut self, method: DisposalMethod, cx: &mut Context<Self>) {
        if self.settings.disposal != method {
            self.settings.disposal = method;
            self.save_settings();
            cx.notify();
        }
    }

    /// 可以復原時，回傳上一次移走的檔案數。
    pub fn undoable(&self) -> Option<usize> {
        let last = self.last_disposal.as_ref()?;
        (matches!(self.state, ScanState::Done)
            && !last.moved.is_empty()
            && last.method.can_restore())
        .then_some(last.moved.len())
    }

    /// 把上一次移走的檔案放回原處，完成後發出 [`ScanEvent::Restored`] 並重新分析。
    pub fn undo_disposal(&mut self, cx: &mut Context<Self>) {
        if self.undoable().is_none() {
            return;
        }
        let Some(last) = self.last_disposal.take() else {
            return;
        };
        let job = match RestoreJob::start(&last) {
            Ok(job) => job,
            Err(err) => {
                self.last_disposal = Some(last);
                cx.emit(ScanEvent::NotStarted(Rc::new(err)));
                return;
            }
        };

        self.regroup = None;
        self.close_preview(cx);
        self.state = ScanState::Restoring;
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
                let polling = this.update(cx, |this, cx| this.poll_restore(cx));
                if !matches!(polling, Ok(true)) {
                    break;
                }
            }
        });
        self.restore = Some(Restore { job, _poll: poll });
        cx.notify();
    }

    /// 完成時套用結果。回傳是否還要繼續檢查。
    fn poll_restore(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(restore) = &self.restore else {
            return false;
        };
        let Some(summary) = restore.job.take_finished() else {
            return true;
        };
        self.restore = None;
        self.finish_restore(summary, cx);
        false
    }

    fn finish_restore(&mut self, summary: RestoreSummary, cx: &mut Context<Self>) {
        // 放回的檔案要重新列入分析；大小與修改時間沒變，雜湊快取可以直接沿用
        self.state = ScanState::Done;
        cx.emit(ScanEvent::Restored(Rc::new(summary)));
        self.rescan(cx);
    }

    /// 目前標記刪除的檔案。
    pub fn disposal_plan(&self) -> Option<DisposalPlan> {
        let plan = self.marks.plan(self.results()?);
        (!plan.is_empty()).then_some(plan)
    }

    /// 以設定的方式移走 `plan` 中的檔案。完成後以剩下的圖片重新分組，並發出
    /// [`ScanEvent::Disposed`]。
    pub fn dispose(&mut self, plan: &DisposalPlan, cx: &mut Context<Self>) {
        let (Some(results), Some(root)) = (self.results(), self.folder.as_deref()) else {
            return;
        };
        if plan.is_empty() {
            return;
        }
        let method = self.settings.disposal;
        let images = results.images().clone();
        let threshold = self.threshold();
        let job = match DisposalJob::start(plan.items.clone(), method, root, images, threshold) {
            Ok(job) => job,
            Err(err) => {
                cx.emit(ScanEvent::NotStarted(Rc::new(err)));
                return;
            }
        };

        // 處理完會以新的門檻重新分組
        self.regroup = None;
        self.close_preview(cx);
        self.state = ScanState::Disposing {
            method,
            done: 0,
            total: job.total(),
        };
        let poll = cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor().timer(PROGRESS_INTERVAL).await;
                let polling = this.update(cx, |this, cx| this.poll_disposal(cx));
                if !matches!(polling, Ok(true)) {
                    break;
                }
            }
        });
        self.disposal = Some(Disposal { job, _poll: poll });
        cx.notify();
    }

    /// 更新進度；完成時套用結果。回傳是否還要繼續檢查。
    fn poll_disposal(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(disposal) = &self.disposal else {
            return false;
        };
        if let Some(finished) = disposal.job.take_finished() {
            self.disposal = None;
            self.finish_disposal(finished, cx);
            return false;
        }
        let current = disposal.job.done();
        if let ScanState::Disposing { done, .. } = &mut self.state
            && *done != current
        {
            *done = current;
            cx.notify();
        }
        true
    }

    fn finish_disposal(&mut self, finished: Finished, cx: &mut Context<Self>) {
        let Finished {
            summary,
            moved,
            removed,
            images,
            groups,
            threshold,
        } = finished;
        if let Some(root) = self.folder.clone() {
            self.last_disposal = Some(LastDisposal {
                method: summary.method,
                root,
                moved,
            });
        }

        // 盡量停在原本看的那組；那組已經不在時停在同樣的位置
        let previous = match self.selection {
            Some(Selection::Group(index)) => self.results.as_ref().and_then(|results| {
                let group = results.group(index)?;
                let keep = results.image(group.keep()).file.path.clone();
                Some((index, keep))
            }),
            _ => None,
        };

        if let Some(results) = &mut self.results {
            results.remove_files(&removed, images, groups, threshold);
        }
        for path in &removed {
            self.marks.set(path, None);
        }
        self.state = ScanState::Done;

        if self.selection != Some(Selection::Failures)
            && let Some(results) = &self.results
        {
            let count = results.groups().len();
            self.selection = previous
                .and_then(|(index, keep)| {
                    results
                        .group_containing_path(&keep)
                        .or(Some(index.min(count.saturating_sub(1))))
                })
                .or(Some(0))
                .filter(|_| count > 0)
                .map(Selection::Group);
        }
        self.member = 0;
        self.selection_changed(cx);
        cx.emit(ScanEvent::Disposed(Rc::new(summary)));
        cx.notify();
    }
}
