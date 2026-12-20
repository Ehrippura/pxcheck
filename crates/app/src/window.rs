//! 視窗的建立與生命週期。

use gpui_kit::*;

use crate::views::MainView;

const APP_NAME: &str = "pxcheck";

pub fn open_main_window(cx: &mut App) {
    let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
    let options = WindowOptions {
        window_bounds: Some(WindowBounds::Windowed(bounds)),
        titlebar: Some(TitlebarOptions {
            title: Some(APP_NAME.into()),
            ..Default::default()
        }),
        // Linux：桌面環境以此（Wayland 的 app_id、X11 的 WM_CLASS）對應 pxcheck.desktop，
        // 在工作列等處顯示其中的圖示。其他平台不使用。
        app_id: Some(APP_NAME.into()),
        ..Default::default()
    };

    gpui_kit::open_window(options, cx, |window, cx| {
        cx.new(|cx| MainView::new(window, cx))
    })
    .detach_and_log_err(cx);
}

/// 關閉最後一個視窗時結束程式（Windows、Linux 預設不會自動結束）。
pub fn quit_when_last_window_closes(cx: &mut App) {
    cx.on_window_closed(|cx, _| {
        if cx.windows().is_empty() {
            cx.quit();
        }
    })
    .detach();
}
