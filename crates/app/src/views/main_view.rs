use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use rust_i18n::t;

use crate::model::{Scan, ScanState, Selection};

use super::failure_list::FailureList;
use super::group_detail::GroupDetail;
use super::group_list::GroupList;
use super::message_panel::MessagePanel;
use super::progress_panel::ProgressPanel;
use super::status_bar::StatusBar;
use super::text;
use super::toolbar::Toolbar;

/// 主視窗的根畫面：持有狀態模型，依狀態組合工具列、內容區與狀態列。
pub struct MainView {
    scan: Entity<Scan>,
    group_scroll: UniformListScrollHandle,
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let scan = cx.new(Scan::new);
        let thumbnails = scan.read(cx).thumbnails().clone();
        let subscriptions = vec![
            cx.observe(&scan, |_, _, cx| cx.notify()),
            cx.observe(&thumbnails, |_, _, cx| cx.notify()),
        ];
        Self {
            scan,
            group_scroll: UniformListScrollHandle::new(),
            _subscriptions: subscriptions,
        }
    }

    fn content(&self, cx: &App) -> AnyElement {
        let scan = self.scan.read(cx);
        match scan.state() {
            ScanState::Idle => MessagePanel::new(t!("message.idle")).into_any_element(),
            ScanState::Running(progress) => ProgressPanel::new(*progress).into_any_element(),
            ScanState::Cancelled => MessagePanel::new(t!("message.cancelled"))
                .hint(t!("message.cancelled_hint"))
                .into_any_element(),
            ScanState::Failed(error) => {
                MessagePanel::new(text::scan_error(error)).into_any_element()
            }
            ScanState::Done => self.results(cx),
        }
    }

    fn results(&self, cx: &App) -> AnyElement {
        let scan = self.scan.read(cx);
        let Some(results) = scan.results() else {
            return div().into_any_element();
        };
        let detail = match scan.selection() {
            Some(Selection::Group(index)) => results.group(index).map(|group| {
                let thumbnails = scan.thumbnails().read(cx);
                GroupDetail::new(index, group, results, thumbnails).into_any_element()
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
        v_flex()
            .size_full()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(Toolbar::new(self.scan.clone()))
            .child(self.content(cx))
            .child(StatusBar::new(self.scan.clone()))
    }
}
