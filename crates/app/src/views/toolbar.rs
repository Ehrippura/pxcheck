use std::rc::Rc;

use gpui_kit::component::ActiveTheme as _;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::*;
use rust_i18n::t;

type ClickHandler = Rc<dyn Fn(&ClickEvent, &mut Window, &mut App)>;

/// 頂端工具列：選擇資料夾按鈕與目前的資料夾路徑。
#[derive(IntoElement)]
pub struct Toolbar {
    folder: Option<SharedString>,
    on_pick_folder: Option<ClickHandler>,
}

impl Toolbar {
    pub fn new(folder: Option<SharedString>) -> Self {
        Self {
            folder,
            on_pick_folder: None,
        }
    }

    pub fn on_pick_folder(
        mut self,
        handler: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.on_pick_folder = Some(Rc::new(handler));
        self
    }
}

impl RenderOnce for Toolbar {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();

        let mut pick_button = Button::new("pick-folder")
            .primary()
            .label(t!("toolbar.pick_folder").into_owned());
        if let Some(handler) = self.on_pick_folder {
            pick_button = pick_button.on_click(move |event, window, cx| handler(event, window, cx));
        }

        let (folder_text, folder_color) = match self.folder {
            Some(folder) => (folder, theme.foreground),
            None => (
                t!("toolbar.no_folder").into_owned().into(),
                theme.muted_foreground,
            ),
        };

        div()
            .flex()
            .items_center()
            .gap_3()
            .px_4()
            .py_3()
            .border_b_1()
            .border_color(theme.border)
            .child(pick_button)
            .child(
                div()
                    .flex_1()
                    .overflow_hidden()
                    .text_ellipsis()
                    .whitespace_nowrap()
                    .text_color(folder_color)
                    .child(folder_text),
            )
    }
}
