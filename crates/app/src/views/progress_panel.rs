use gpui_kit::component::progress::Progress as ProgressBar;
use gpui_kit::component::v_flex;
use gpui_kit::*;
use pxcheck_core::Progress;

use super::text;

/// 分析中的進度。讀檔與雜湊階段顯示百分比，其餘階段顯示不確定的進度動畫。
#[derive(IntoElement)]
pub struct ProgressPanel {
    progress: Option<Progress>,
}

impl ProgressPanel {
    pub fn new(progress: Option<Progress>) -> Self {
        Self { progress }
    }
}

impl RenderOnce for ProgressPanel {
    fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let bar = match self.progress {
            Some(Progress::Hashing { done, total }) if total > 0 => {
                ProgressBar::new("progress").value(done as f32 * 100.0 / total as f32)
            }
            _ => ProgressBar::new("progress").loading(true),
        };

        v_flex()
            .flex_1()
            .items_center()
            .justify_center()
            .gap_3()
            .child(div().text_lg().child(text::progress(self.progress)))
            .child(div().w(px(420.)).child(bar))
    }
}
