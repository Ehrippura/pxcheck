// release 版在 Windows 上不顯示主控台視窗
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

use std::path::PathBuf;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;

/// 掃描狀態。M0 只做單層資料夾的圖片計數。
enum Status {
    Idle,
    Counting,
    Counted(usize),
    Failed(SharedString),
}

struct PxCheckApp {
    folder: Option<PathBuf>,
    status: Status,
}

impl PxCheckApp {
    fn new() -> Self {
        Self {
            folder: None,
            status: Status::Idle,
        }
    }

    fn pick_folder(&mut self, _: &ClickEvent, _: &mut Window, cx: &mut Context<Self>) {
        let picked = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            // 在 Windows 上這是對話框確認按鈕的文字
            prompt: Some("選擇此資料夾".into()),
        });

        cx.spawn(async move |this, cx| {
            let folder = match picked.await {
                Ok(Ok(Some(mut paths))) => match paths.pop() {
                    Some(folder) => folder,
                    None => return,
                },
                // 使用者取消
                Ok(Ok(None)) | Err(_) => return,
                Ok(Err(err)) => {
                    let message: SharedString = format!("無法開啟資料夾選擇視窗：{err}").into();
                    this.update(cx, |this, cx| {
                        this.status = Status::Failed(message);
                        cx.notify();
                    })
                    .ok();
                    return;
                }
            };

            this.update(cx, |this, cx| {
                this.folder = Some(folder.clone());
                this.status = Status::Counting;
                cx.notify();
            })
            .ok();

            let result = cx
                .background_executor()
                .spawn(async move { pxcheck_core::count_images(&folder) })
                .await;

            this.update(cx, |this, cx| {
                this.status = match result {
                    Ok(count) => Status::Counted(count),
                    Err(err) => Status::Failed(format!("讀取資料夾失敗：{err}").into()),
                };
                cx.notify();
            })
            .ok();
        })
        .detach();
    }
}

impl Render for PxCheckApp {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = cx.theme();

        let folder_text: SharedString = match &self.folder {
            Some(folder) => folder.display().to_string().into(),
            None => "尚未選擇資料夾".into(),
        };

        let status_text: SharedString = match &self.status {
            Status::Idle => "請先選擇要檢查的資料夾".into(),
            Status::Counting => "讀取中…".into(),
            Status::Counted(count) => format!("找到 {count} 張圖片（僅第一層）").into(),
            Status::Failed(message) => message.clone(),
        };

        let toolbar = div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                Button::new("pick-folder")
                    .primary()
                    .label("選擇資料夾")
                    .on_click(cx.listener(Self::pick_folder)),
            )
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(if self.folder.is_some() {
                        theme.foreground
                    } else {
                        theme.muted_foreground
                    })
                    .child(folder_text),
            );

        let body = div()
            .flex_1()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap_2()
            .child(div().text_xl().child(status_text))
            .child(
                div()
                    .text_sm()
                    .text_color(theme.muted_foreground)
                    .child("M0：環境驗證 —— 相似圖片比對將在 M1、M2 加入"),
            );

        div()
            .size_full()
            .flex()
            .flex_col()
            .bg(theme.background)
            .text_color(theme.foreground)
            .child(toolbar)
            .child(body)
    }
}

/// 指定介面字型。
///
/// Windows 預設的 `.SystemUIFont` 在日文、韓文系統上會解析成日韓字型，
/// 這類字型把反斜線畫成 ¥ 或 ₩，路徑會顯示成 `C:¥Users¥...`。
/// 改用系統內建的繁中 UI 字型，反斜線與中文都能正常顯示。
fn configure_fonts(cx: &mut App) {
    #[cfg(target_os = "windows")]
    gpui_kit::component::theme::Theme::update(cx, |theme| {
        theme.font_family = "Microsoft JhengHei UI".into();
    });
    #[cfg(not(target_os = "windows"))]
    let _ = cx;
}

fn main() {
    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .run(|cx: &mut App| {
            gpui_kit::init(cx);
            configure_fonts(cx);

            // 關閉最後一個視窗時結束程式（Windows/Linux 預設不會自動結束）
            cx.on_window_closed(|cx, _| {
                if cx.windows().is_empty() {
                    cx.quit();
                }
            })
            .detach();

            let bounds = Bounds::centered(None, size(px(1100.), px(720.)), cx);
            let options = WindowOptions {
                window_bounds: Some(WindowBounds::Windowed(bounds)),
                titlebar: Some(TitlebarOptions {
                    title: Some("pxcheck".into()),
                    ..Default::default()
                }),
                ..Default::default()
            };

            gpui_kit::open_window(options, cx, |_, cx| cx.new(|_| PxCheckApp::new()))
                .detach_and_log_err(cx);
            cx.activate(true);
        });
}
