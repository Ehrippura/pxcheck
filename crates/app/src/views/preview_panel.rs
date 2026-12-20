//! 預覽大圖：取代內容區，顯示目前的圖片。可以用按鈕或快捷鍵換圖、標記、關閉。

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Disableable as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::keymap::{self, NextImage, PreviousImage, ToggleDelete, ToggleKeep, TogglePreview};
use crate::model::{Mark, PreviewImage, Scan, Selection};

use super::text;

#[derive(IntoElement)]
pub struct PreviewPanel {
    title: String,
    name: String,
    details: String,
    relation: String,
    mark: Option<Mark>,
    image: PreviewImage,
    first: bool,
    last: bool,
}

impl PreviewPanel {
    /// 預覽開著、而且有目前的圖片時才建立。
    pub fn new(scan: &Scan, cx: &App) -> Option<Self> {
        let image = scan.preview().read(cx).image()?.clone();
        let results = scan.results()?;
        let Some(Selection::Group(index)) = scan.selection() else {
            return None;
        };
        let group = results.group(index)?;
        let position = scan.current_member();
        let member = group.members.get(position)?;
        let record = results.image(member.index);
        let path = &record.file.path;

        let size = text::size(record.file.size);
        let details = match record.dimensions {
            Some((width, height)) => format!("{width}×{height} · {size}"),
            None => size,
        };
        Some(Self {
            title: t!(
                "preview.title",
                group = index + 1,
                position = position + 1,
                count = group.members.len()
            )
            .into_owned(),
            name: path
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default(),
            details: format!("{details} · {}", results.folder_label(path)),
            relation: match text::member_orientation(member) {
                Some(orientation) => format!(
                    "{} · {orientation}",
                    text::member_relation(member, position == 0, results)
                ),
                None => text::member_relation(member, position == 0, results),
            },
            mark: scan.marks().get(path),
            image,
            first: position == 0,
            last: position + 1 == group.members.len(),
        })
    }
}

impl RenderOnce for PreviewPanel {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let picture = match self.image {
            PreviewImage::Ready(image) => img(image)
                .size_full()
                .object_fit(ObjectFit::Contain)
                .into_any_element(),
            PreviewImage::Loading => message(t!("thumbnail.loading").into_owned()),
            PreviewImage::Failed => message(t!("thumbnail.failed").into_owned()),
        };
        let mark = self.mark;

        let header = h_flex()
            .px_4()
            .py_2()
            .gap_3()
            .border_b_1()
            .border_color(theme.border)
            .child(
                v_flex()
                    .flex_1()
                    .min_w_0()
                    .child(
                        h_flex()
                            .gap_3()
                            .child(div().font_weight(FontWeight::SEMIBOLD).child(self.title))
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(self.name),
                            ),
                    )
                    .child(
                        h_flex()
                            .gap_3()
                            .text_sm()
                            .text_color(theme.muted_foreground)
                            .child(self.relation)
                            .child(
                                div()
                                    .min_w_0()
                                    .overflow_hidden()
                                    .text_ellipsis()
                                    .whitespace_nowrap()
                                    .child(self.details),
                            ),
                    ),
            )
            .child(
                action_button("preview-previous", PreviousImage)
                    .icon(IconName::ChevronLeft)
                    .tooltip_with_action(
                        t!("shortcuts.previous_image").into_owned(),
                        &PreviousImage,
                        Some(keymap::CONTEXT),
                    )
                    .disabled(self.first),
            )
            .child(
                action_button("preview-next", NextImage)
                    .icon(IconName::ChevronRight)
                    .tooltip_with_action(
                        t!("shortcuts.next_image").into_owned(),
                        &NextImage,
                        Some(keymap::CONTEXT),
                    )
                    .disabled(self.last),
            )
            .child(
                action_button("preview-keep", ToggleKeep)
                    .label(t!("mark.keep").into_owned())
                    .tooltip_with_action(
                        t!("shortcuts.toggle_keep").into_owned(),
                        &ToggleKeep,
                        Some(keymap::CONTEXT),
                    )
                    .map(|button| {
                        if mark == Some(Mark::Keep) {
                            button.success()
                        } else {
                            button.outline()
                        }
                    }),
            )
            .child(
                action_button("preview-delete", ToggleDelete)
                    .label(t!("mark.delete").into_owned())
                    .tooltip_with_action(
                        t!("shortcuts.toggle_delete").into_owned(),
                        &ToggleDelete,
                        Some(keymap::CONTEXT),
                    )
                    .map(|button| {
                        if mark == Some(Mark::Delete) {
                            button.danger()
                        } else {
                            button.outline()
                        }
                    }),
            )
            .child(
                action_button("preview-close", TogglePreview)
                    .label(t!("preview.close").into_owned())
                    .tooltip_with_action(
                        t!("preview.close_tip").into_owned(),
                        &TogglePreview,
                        Some(keymap::CONTEXT),
                    ),
            );

        v_flex().flex_1().min_h_0().child(header).child(
            div()
                .flex_1()
                .min_h_0()
                .p_4()
                .bg(theme.muted)
                .flex()
                .items_center()
                .justify_center()
                .child(picture),
        )
    }
}

/// 按下時送出快捷鍵的動作，與按鍵走同一條路。
fn action_button(id: &'static str, action: impl Action) -> Button {
    Button::new(id)
        .small()
        .on_click(move |_, window, cx| window.dispatch_action(action.boxed_clone(), cx))
}

fn message(text: String) -> AnyElement {
    div().text_sm().child(text).into_any_element()
}
