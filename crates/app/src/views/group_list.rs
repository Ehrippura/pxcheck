use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::menu::{DropdownMenu as _, PopupMenuItem};
use gpui_kit::component::scroll::Scrollbar;
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use pxcheck_core::{GroupKind, GroupOrder};
use rust_i18n::t;

use crate::model::{Scan, Selection};

use super::text;

const ROW_HEIGHT: f32 = 56.;
pub const LIST_WIDTH: f32 = 300.;

/// 左側的群組清單：上方是處理進度、一鍵處理完全相同的群組與排序方式，下方是各組。
/// 只繪製看得到的列，群組很多時也不會變慢。`uniform_list` 本身不畫捲軸，
/// 另外疊上 gpui-component 的 `Scrollbar`。
#[derive(IntoElement)]
pub struct GroupList {
    scan: Entity<Scan>,
    scroll: UniformListScrollHandle,
}

impl GroupList {
    pub fn new(scan: Entity<Scan>, scroll: UniformListScrollHandle) -> Self {
        Self { scan, scroll }
    }
}

impl RenderOnce for GroupList {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let state = self.scan.read(cx);
        let (count, touched, identical_untouched) = state.results().map_or((0, 0, 0), |results| {
            let (touched, identical_untouched) = state.marks().progress(results);
            (results.groups().len(), touched, identical_untouched)
        });
        let order = state.order();

        let scan = self.scan.clone();
        let header = h_flex()
            .h(px(40.))
            .px_3()
            .gap_2()
            .border_b_1()
            .border_color(theme.border)
            .text_sm()
            .child(
                div()
                    .flex_1()
                    .text_color(theme.muted_foreground)
                    .child(t!("list.progress", done = touched, total = count).into_owned()),
            )
            .when(identical_untouched > 0, |this| {
                this.child(
                    Button::new("resolve-identical")
                        .ghost()
                        .small()
                        .label(t!("list.resolve_identical").into_owned())
                        .tooltip(
                            t!("list.resolve_identical_tip", count = identical_untouched)
                                .into_owned(),
                        )
                        .on_click(move |_, _, cx| {
                            scan.update(cx, |scan, cx| scan.resolve_identical(cx))
                        }),
                )
            })
            .child(order_menu(self.scan.clone(), order));

        let scan = self.scan.clone();
        let rows = uniform_list("groups", count, move |range, _, cx| {
            let state = scan.read(cx);
            let Some(results) = state.results() else {
                return Vec::new();
            };
            let selected = state.selection();
            let theme = cx.theme();

            range
                .filter_map(|index| {
                    let group = results.group(index)?;
                    let keep = results.image(group.keep());
                    let name = keep
                        .file
                        .path
                        .file_name()
                        .map(|name| name.to_string_lossy().into_owned())
                        .unwrap_or_default();
                    let marks = state.marks().group_marks(group, results);
                    let status_color = if marks.deleting > 0 {
                        theme.danger
                    } else {
                        theme.success
                    };
                    let is_selected = selected == Some(Selection::Group(index));
                    let kind_color = match group.kind {
                        GroupKind::Identical => theme.warning,
                        GroupKind::Similar => theme.info,
                    };
                    let scan = scan.clone();

                    Some(
                        v_flex()
                            .id(index)
                            .w_full()
                            .h(px(ROW_HEIGHT))
                            .px_3()
                            .justify_center()
                            .gap_0p5()
                            .border_b_1()
                            .border_color(theme.border)
                            .when(is_selected, |row| row.bg(theme.list_active))
                            .when(!is_selected, |row| {
                                row.hover(|row| row.bg(theme.list_hover))
                            })
                            .cursor_pointer()
                            .on_click(move |_, _, cx| {
                                scan.update(cx, |scan, cx| scan.select(Selection::Group(index), cx))
                            })
                            .child(
                                h_flex()
                                    .gap_2()
                                    .text_sm()
                                    .child(
                                        div().font_weight(FontWeight::SEMIBOLD).child(
                                            t!("group.number", number = index + 1).into_owned(),
                                        ),
                                    )
                                    .child(
                                        div()
                                            .text_color(kind_color)
                                            .child(text::group_kind(group.kind)),
                                    )
                                    .child(div().flex_1())
                                    .child(div().text_color(theme.muted_foreground).child(
                                        t!("group.count", count = group.members.len()).into_owned(),
                                    )),
                            )
                            .child(
                                h_flex()
                                    .gap_2()
                                    .text_xs()
                                    .child(
                                        div()
                                            .flex_1()
                                            .min_w_0()
                                            .text_color(theme.muted_foreground)
                                            .overflow_hidden()
                                            .text_ellipsis()
                                            .whitespace_nowrap()
                                            .child(name),
                                    )
                                    .children(text::group_marks(marks).map(|status| {
                                        div().flex_none().text_color(status_color).child(status)
                                    })),
                            ),
                    )
                })
                .collect()
        })
        .track_scroll(&self.scroll)
        .size_full();

        v_flex()
            .w(px(LIST_WIDTH))
            .h_full()
            .flex_none()
            .border_r_1()
            .border_color(theme.border)
            .child(header)
            .child(
                // 捲軸以絕對位置疊在清單右側，容器需要是 relative
                div()
                    .relative()
                    .flex_1()
                    .min_h_0()
                    .child(rows)
                    .child(Scrollbar::vertical(&self.scroll)),
            )
    }
}

/// 選擇排序方式的按鈕與選單。
fn order_menu(scan: Entity<Scan>, current: GroupOrder) -> impl IntoElement {
    Button::new("group-order")
        .ghost()
        .small()
        .icon(IconName::SortDescending)
        .tooltip(t!("list.order_tip", order = text::group_order(current)).into_owned())
        .dropdown_menu_with_anchor(Anchor::TopRight, move |menu, _, _| {
            GroupOrder::ALL.into_iter().fold(
                menu.label(t!("list.order_title").into_owned()),
                |menu, order| {
                    let scan = scan.clone();
                    menu.item(
                        PopupMenuItem::new(text::group_order(order))
                            .checked(order == current)
                            .on_click(move |_, _, cx| {
                                scan.update(cx, |scan, cx| scan.set_order(order, cx))
                            }),
                    )
                },
            )
        })
}
