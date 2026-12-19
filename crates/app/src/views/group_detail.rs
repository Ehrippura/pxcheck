use gpui_kit::component::scroll::ScrollableElement as _;
use gpui_kit::component::{ActiveTheme as _, h_flex, v_flex};
use gpui_kit::*;
use pxcheck_core::Group;
use rust_i18n::t;

use crate::model::{ScanResults, Thumbnails};

use super::image_card::{CardRole, ImageCard};
use super::text;

/// 右側內容區：選取的群組中每張圖的卡片。
#[derive(IntoElement)]
pub struct GroupDetail {
    number: usize,
    cards: Vec<ImageCard>,
    header: String,
}

impl GroupDetail {
    /// `index` 是群組在清單中的位置（從 0 開始）。
    pub fn new(
        index: usize,
        group: &Group,
        results: &ScanResults,
        thumbnails: &Thumbnails,
    ) -> Self {
        let header = t!(
            "group.header",
            number = index + 1,
            kind = text::group_kind(group.kind),
            count = group.members.len()
        )
        .into_owned();

        let cards = group
            .members
            .iter()
            .enumerate()
            .map(|(position, member)| {
                let image = results.image(member.index);
                let path = &image.file.path;
                let is_keep = position == 0;
                let role = if is_keep {
                    CardRole::Keep
                } else if member.identical_to_keep {
                    CardRole::Identical
                } else {
                    CardRole::Similar
                };
                let folder = results.folder_label(path);
                let size = text::size(image.file.size);
                let details = match image.dimensions {
                    Some((width, height)) => format!("{width}×{height} · {size}"),
                    None => size,
                };

                ImageCard {
                    role,
                    relation: text::member_relation(member, is_keep, results),
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    folder,
                    details,
                    thumbnail: thumbnails.get(path).cloned(),
                }
            })
            .collect();

        Self {
            number: index,
            cards,
            header,
        }
    }
}

impl RenderOnce for GroupDetail {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        v_flex()
            .flex_1()
            .min_w_0()
            .h_full()
            .child(
                h_flex()
                    .px_4()
                    .py_3()
                    .border_b_1()
                    .border_color(theme.border)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.header),
            )
            .child(
                div().flex_1().min_h_0().overflow_hidden().child(
                    v_flex()
                        .size_full()
                        // 每個群組各自的捲動位置，切換群組時從頂端開始
                        .id(("group-detail", self.number))
                        .overflow_y_scrollbar()
                        .child(div().p_4().flex().flex_wrap().gap_4().children(self.cards)),
                ),
            )
    }
}
