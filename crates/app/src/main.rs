// release 版在 Windows 上不顯示主控台視窗
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod commands;
mod i18n;
mod keymap;
mod menu;
mod model;
mod theme;
mod views;
mod window;

// 介面文字，見 i18n.rs
rust_i18n::i18n!("locales", fallback = "zh-TW");

fn main() {
    i18n::init();

    gpui_kit::application()
        .with_assets(assets::AppAssets)
        .run(|cx| {
            // 字型維持系統預設（.SystemUIFont），由作業系統決定各語言的顯示
            gpui_kit::init(cx);
            theme::init(cx);
            keymap::bind(cx);
            menu::init(cx);
            window::quit_when_last_window_closes(cx);
            window::open_main_window(cx);
            cx.activate(true);
        });
}
