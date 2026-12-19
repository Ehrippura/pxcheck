// release 版在 Windows 上不顯示主控台視窗
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod commands;
mod fonts;
mod i18n;
mod model;
mod views;
mod window;

// 介面文字，見 i18n.rs
rust_i18n::i18n!("locales", fallback = "zh-TW");

fn main() {
    i18n::init();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx| {
            gpui_kit::init(cx);
            fonts::configure(&i18n::current_locale(), cx);
            window::quit_when_last_window_closes(cx);
            window::open_main_window(cx);
            cx.activate(true);
        });
}
