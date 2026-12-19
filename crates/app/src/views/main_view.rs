use gpui_kit::component::ActiveTheme as _;
use gpui_kit::*;

use crate::commands;
use crate::model::FolderScan;

use super::status_panel::StatusPanel;
use super::toolbar::Toolbar;

/// 主視窗的根畫面：持有狀態模型，組合工具列與內容區。
pub struct MainView {
    scan: Entity<FolderScan>,
    _subscriptions: Vec<Subscription>,
}

impl MainView {
    pub fn new(cx: &mut Context<Self>) -> Self {
        let scan = cx.new(|_| FolderScan::new());
        let subscriptions = vec![cx.observe(&scan, |_, _, cx| cx.notify())];
        Self {
            scan,
            _subscriptions: subscriptions,
        }
    }
}

impl Render for MainView {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let scan = self.scan.read(cx);
        let folder = scan
            .folder()
            .map(|folder| SharedString::from(folder.display().to_string()));
        let status = scan.status().clone();

        let scan = self.scan.clone();
        let toolbar = Toolbar::new(folder)
            .on_pick_folder(move |_, _, cx| commands::pick_folder(scan.clone(), cx));

        let theme = cx.theme();
        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(toolbar)
            .child(StatusPanel::new(status))
    }
}
