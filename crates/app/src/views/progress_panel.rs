use gpui_kit::component::progress::Progress as ProgressBar;
use gpui_kit::component::v_flex;
use gpui_kit::*;

/// 進行中的工作：說明文字與進度條。能算出比例時顯示百分比，否則顯示不確定的進度動畫。
#[derive(IntoElement)]
pub struct ProgressPanel {
    label: String,
    fraction: Option<f32>,
}

impl ProgressPanel {
    /// `fraction` 為完成比例（0.0 ~ 1.0）。
    pub fn new(label: String, fraction: Option<f32>) -> Self {
        Self { label, fraction }
    }
}

impl RenderOnce for ProgressPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let bar = match self.fraction {
            Some(fraction) => ProgressBar::new("progress").value(fraction * 100.0),
            None => ProgressBar::new("progress").loading(true),
        };

        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .child(div().text_lg().child(self.label))
            .child(div().w(px(420.)).child(bar))
    }
}
