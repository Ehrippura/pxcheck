use gpui_kit::component::{ActiveTheme as _, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::model::Thumbnail;

pub const CARD_WIDTH: f32 = 240.;
const THUMBNAIL_HEIGHT: f32 = 180.;

/// 群組成員與建議保留那張的關係，決定卡片的強調色。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardRole {
    Keep,
    Identical,
    Similar,
}

/// 群組中的一張圖：縮圖、與建議保留那張的關係、檔名、所在資料夾、尺寸與大小。
#[derive(IntoElement)]
pub struct ImageCard {
    pub role: CardRole,
    pub relation: String,
    pub name: String,
    pub folder: String,
    pub details: String,
    pub thumbnail: Option<Thumbnail>,
}

impl RenderOnce for ImageCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let (border, relation_color) = match self.role {
            CardRole::Keep => (theme.primary, theme.primary),
            CardRole::Identical => (theme.border, theme.warning),
            CardRole::Similar => (theme.border, theme.foreground),
        };

        let preview = match self.thumbnail {
            Some(Thumbnail::Ready(image)) => img(image)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            Some(Thumbnail::Failed) => placeholder(t!("thumbnail.failed"), theme.muted_foreground),
            Some(Thumbnail::Loading) | None => {
                placeholder(t!("thumbnail.loading"), theme.muted_foreground)
            }
        };

        v_flex()
            .w(px(CARD_WIDTH))
            .border_1()
            .border_color(border)
            .rounded_md()
            .overflow_hidden()
            .child(
                div()
                    .w_full()
                    .h(px(THUMBNAIL_HEIGHT))
                    .bg(theme.muted)
                    .flex()
                    .items_center()
                    .justify_center()
                    .child(preview),
            )
            .child(
                v_flex()
                    .p_2()
                    .gap_0p5()
                    .text_sm()
                    .child(
                        div()
                            .text_color(relation_color)
                            .when(self.role == CardRole::Keep, |this| {
                                this.font_weight(FontWeight::SEMIBOLD)
                            })
                            .child(self.relation),
                    )
                    .child(ellipsis(self.name).font_weight(FontWeight::SEMIBOLD))
                    .child(
                        ellipsis(self.folder)
                            .text_xs()
                            .text_color(theme.muted_foreground),
                    )
                    .child(
                        div()
                            .text_xs()
                            .text_color(theme.muted_foreground)
                            .child(self.details),
                    ),
            )
    }
}

fn placeholder(text: impl Into<SharedString>, color: Hsla) -> AnyElement {
    div()
        .text_sm()
        .text_color(color)
        .child(text.into())
        .into_any_element()
}

fn ellipsis(text: String) -> Div {
    div()
        .overflow_hidden()
        .text_ellipsis()
        .whitespace_nowrap()
        .child(text)
}
