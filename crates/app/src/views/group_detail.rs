use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use pxcheck_core::Group;
use rust_i18n::t;

use crate::keymap::{self, KeepAll, KeepSuggested};
use crate::model::{GroupAction, Scan};

use super::image_card::{CardRole, ImageCard};
use super::text;

/// 右側內容區：選取的群組中每張圖的卡片，以及對整組的操作。
///
/// 卡片直接放在捲動區域中，`scroll` 才能捲到目前的圖片（由主畫面控制）。
#[derive(IntoElement)]
pub struct GroupDetail {
    index: usize,
    header: String,
    marked: bool,
    cards: Vec<ImageCard>,
    scan: Entity<Scan>,
    scroll: ScrollHandle,
}

impl GroupDetail {
    /// `index` 是群組在清單中的位置（從 0 開始）。
    pub fn new(
        index: usize,
        group: &Group,
        scan: Entity<Scan>,
        scroll: ScrollHandle,
        cx: &App,
    ) -> Self {
        let state = scan.read(cx);
        let results = state
            .results()
            .expect("group detail is only shown with results");
        let thumbnails = state.thumbnails().read(cx);
        let marks = state.marks();
        let current = state.current_member();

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
                let size = text::size(image.file.size);
                let details = match image.dimensions {
                    Some((width, height)) => format!("{width}×{height} · {size}"),
                    None => size,
                };

                ImageCard {
                    id: member.index,
                    position,
                    current: position == current,
                    path: path.clone(),
                    role,
                    relation: text::member_relation(member, is_keep, results),
                    orientation: text::member_orientation(member),
                    name: path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default(),
                    folder: results.folder_label(path),
                    details,
                    thumbnail: thumbnails.get(path).cloned(),
                    mark: marks.get(path),
                    scan: scan.clone(),
                }
            })
            .collect();

        Self {
            index,
            header,
            marked: !marks.group_marks(group, results).is_untouched(),
            cards,
            scan: scan.clone(),
            scroll,
        }
    }
}

impl RenderOnce for GroupDetail {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let index = self.index;
        let action = |id: &'static str, label: String, action: GroupAction| {
            let scan = self.scan.clone();
            Button::new(id)
                .small()
                .label(label)
                .on_click(move |_, _, cx| {
                    scan.update(cx, |scan, cx| scan.mark_group(index, action, cx))
                })
        };

        let header = h_flex()
            .px_4()
            .py_2()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .child(
                div()
                    .flex_1()
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(self.header),
            )
            .when(self.marked, |this| {
                this.child(
                    action(
                        "clear-marks",
                        t!("group.clear").into_owned(),
                        GroupAction::Clear,
                    )
                    .ghost(),
                )
            })
            .child(
                action(
                    "keep-all",
                    t!("group.keep_all").into_owned(),
                    GroupAction::KeepAll,
                )
                .outline()
                .tooltip_with_action(
                    t!("group.keep_all_tip").into_owned(),
                    &KeepAll,
                    Some(keymap::CONTEXT),
                ),
            )
            .child(
                action(
                    "keep-suggested",
                    t!("group.keep_suggested").into_owned(),
                    GroupAction::KeepSuggested,
                )
                .primary()
                .tooltip_with_action(
                    t!("group.keep_suggested_tip").into_owned(),
                    &KeepSuggested,
                    Some(keymap::CONTEXT),
                ),
            );

        v_flex().flex_1().min_w_0().h_full().child(header).child(
            // 捲軸以絕對位置疊在右側，容器需要是 relative
            div()
                .flex_1()
                .min_h_0()
                .relative()
                .child(
                    div()
                        .id("group-cards")
                        .size_full()
                        .overflow_y_scroll()
                        .track_scroll(&self.scroll)
                        .p_4()
                        .flex()
                        .flex_wrap()
                        .content_start()
                        .gap_4()
                        .children(self.cards),
                )
                .child(Scrollbar::vertical(&self.scroll)),
        )
    }
}
