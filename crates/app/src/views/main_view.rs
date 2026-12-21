use gpui_kit::component::button::Button;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use rust_i18n::t;

use crate::commands;
use crate::keymap;
use crate::model::{Scan, ScanEvent, ScanState, Selection};
use crate::theme;

use super::failure_list::FailureList;
use super::group_detail::GroupDetail;
use super::group_list::GroupList;
use super::message_panel::MessagePanel;
use super::preview_panel::PreviewPanel;
use super::progress_panel::ProgressPanel;
use super::shortcuts;
use super::status_bar::StatusBar;
use super::text;
use super::toolbar::Toolbar;

/// 主視窗的根畫面：持有狀態模型，依狀態組合工具列、內容區與狀態列，
/// 處理快捷鍵，並在移到資源回收筒完成時顯示結果。
pub struct MainView {
    scan: Entity<Scan>,
    /// 快捷鍵只在主畫面有焦點時有效。點按鈕不會搶走焦點，對話框關閉後焦點會回來。
    focus_handle: FocusHandle,
    group_scroll: UniformListScrollHandle,
    detail_scroll: ScrollHandle,
    /// 上次捲動到的選取項目與目前的圖片。改變時（例如處理完一組自動跳到下一組、
    /// 用方向鍵換圖）把清單與卡片捲到看得到的位置。
    followed: (Option<Selection>, usize),
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(window: &mut Window, cx: &mut Context<Self>) -> Self {
        let scan = cx.new(Scan::new);
        // 在第一次繪製前套用設定中的外觀與語言
        theme::apply(scan.read(cx).appearance(), window, cx);
        commands::apply_language(scan.read(cx).language(), cx);
        let thumbnails = scan.read(cx).thumbnails().clone();
        let preview = scan.read(cx).preview().clone();
        let subscriptions = vec![
            cx.observe(&scan, |this, scan, cx| {
                let scan = scan.read(cx);
                this.follow(scan.selection(), scan.current_member());
                cx.notify();
            }),
            cx.observe(&thumbnails, |_, _, cx| cx.notify()),
            cx.observe(&preview, |_, _, cx| cx.notify()),
            cx.observe_window_appearance(window, |this, window, cx| {
                let appearance = this.scan.read(cx).appearance();
                theme::appearance_changed(appearance, window, cx);
            }),
            cx.subscribe_in(&scan, window, |_, scan, event, window, cx| match event {
                ScanEvent::Disposed(summary) => {
                    commands::show_disposal_result(scan, summary, window, cx)
                }
                ScanEvent::Restored(summary) => commands::show_restore_result(summary, window, cx),
                ScanEvent::NotStarted(error) => commands::show_not_started(error, window, cx),
            }),
        ];
        let focus_handle = cx.focus_handle();
        focus_handle.focus(window, cx);
        Self {
            scan,
            focus_handle,
            group_scroll: UniformListScrollHandle::new(),
            detail_scroll: ScrollHandle::new(),
            followed: (None, 0),
            _subscriptions: subscriptions,
        }
    }

    fn follow(&mut self, selection: Option<Selection>, member: usize) {
        if (selection, member) == self.followed {
            return;
        }
        if selection != self.followed.0 {
            if let Some(Selection::Group(index)) = selection {
                // 已經看得到時不會捲動
                self.group_scroll
                    .scroll_to_item(index, ScrollStrategy::Nearest);
            }
            // 換組時卡片從頂端開始
            self.detail_scroll.set_offset(point(px(0.), px(0.)));
        }
        self.detail_scroll.scroll_to_item(member);
        self.followed = (selection, member);
    }

    fn content(&self, cx: &App) -> AnyElement {
        let scan = self.scan.read(cx);
        match scan.state() {
            ScanState::Idle => self.idle(cx),
            ScanState::Running(progress) => ProgressPanel::new(
                text::progress(*progress),
                text::progress_fraction(*progress),
            )
            .into_any_element(),
            ScanState::Disposing {
                method,
                done,
                total,
            } => ProgressPanel::new(
                text::disposal_progress(*method, *done, *total),
                (*total > 0).then(|| *done as f32 / *total as f32),
            )
            .into_any_element(),
            ScanState::Restoring => {
                ProgressPanel::new(t!("progress.restoring").into_owned(), None).into_any_element()
            }
            ScanState::Cancelled => MessagePanel::new(t!("message.cancelled"))
                .hint(t!("message.cancelled_hint"))
                .into_any_element(),
            ScanState::Failed(error) => {
                MessagePanel::new(text::scan_error(error)).into_any_element()
            }
            ScanState::Done => match PreviewPanel::new(scan, cx) {
                Some(preview) => preview.into_any_element(),
                None => self.results(cx),
            },
        }
    }

    /// 還沒選資料夾：有上次的資料夾時提供重新開啟的按鈕。
    fn idle(&self, cx: &App) -> AnyElement {
        let panel = MessagePanel::new(t!("message.idle"));
        let Some(folder) = self.scan.read(cx).last_folder() else {
            return panel.into_any_element();
        };
        let scan = self.scan.clone();
        let target = folder.to_path_buf();
        panel
            .hint(folder.display().to_string())
            .action(
                Button::new("open-last-folder")
                    .outline()
                    .label(t!("message.open_last").into_owned())
                    .on_click(move |_, _, cx| {
                        let folder = target.clone();
                        scan.update(cx, |scan, cx| scan.open(folder, cx));
                    }),
            )
            .into_any_element()
    }

    fn results(&self, cx: &App) -> AnyElement {
        let scan = self.scan.read(cx);
        let Some(results) = scan.results() else {
            return div().into_any_element();
        };
        let detail = match scan.selection() {
            Some(Selection::Group(index)) => results.group(index).map(|group| {
                GroupDetail::new(
                    index,
                    group,
                    self.scan.clone(),
                    self.detail_scroll.clone(),
                    cx,
                )
                .into_any_element()
            }),
            Some(Selection::Failures) => Some(FailureList::new(results).into_any_element()),
            None => None,
        };

        if results.images().is_empty() && detail.is_none() {
            let hint = if scan.recursive() {
                t!("message.no_images_hint_recursive")
            } else {
                t!("message.no_images_hint_top_level")
            };
            return MessagePanel::new(t!("message.no_images"))
                .hint(hint)
                .into_any_element();
        }
        if results.groups().is_empty() {
            return detail.unwrap_or_else(|| {
                MessagePanel::new(t!("message.no_groups"))
                    .hint(t!(
                        "message.no_groups_hint",
                        images = results.images().len()
                    ))
                    .into_any_element()
            });
        }

        h_flex()
            .flex_1()
            .min_h_0()
            .items_start()
            .child(GroupList::new(self.scan.clone(), self.group_scroll.clone()))
            .children(detail)
            .into_any_element()
    }
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();
        let root = v_flex()
            .size_full()
            .key_context(keymap::CONTEXT)
            .track_focus(&self.focus_handle)
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(Toolbar::new(self.scan.clone()))
            .child(self.content(cx))
            .child(StatusBar::new(self.scan.clone()));
        shortcuts::handle_actions(root, &self.scan)
    }
}
