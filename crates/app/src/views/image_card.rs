use std::path::PathBuf;

use gpui_kit::assets::IconName;
use gpui_kit::component::button::{Button, ButtonVariants as _};
use gpui_kit::component::{ActiveTheme as _, Sizable as _, h_flex, v_flex};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::*;
use rust_i18n::t;

use crate::keymap::{self, ToggleDelete, ToggleKeep, TogglePreview};
use crate::model::{Mark, Scan, Thumbnail};

pub const CARD_WIDTH: f32 = 240.;
const THUMBNAIL_HEIGHT: f32 = 180.;
/// 標記刪除的圖縮圖變淡，一眼就能看出哪些會被移走。
const DELETE_OPACITY: f32 = 0.35;

/// 群組成員與建議保留那張的關係，決定卡片的強調色。
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum CardRole {
    Keep,
    Identical,
    Similar,
}

/// 群組中的一張圖：縮圖、與建議保留那張的關係、檔名、所在資料夾、尺寸與大小，
/// 以及保留／刪除、預覽、開啟檔案、顯示檔案位置的按鈕。
///
/// 目前的圖片（鍵盤操作的對象）外面多一圈框線；按卡片的任何地方會讓它成為目前的圖片。
/// 雙擊縮圖開啟預覽。
#[derive(IntoElement)]
pub struct ImageCard {
    /// 圖片在分析結果中的索引，用來區分各卡片的元件。
    pub id: usize,
    /// 在群組中的位置。
    pub position: usize,
    pub current: bool,
    pub path: PathBuf,
    pub role: CardRole,
    pub relation: String,
    /// 旋轉、翻轉後才相似時的說明，顯示在關係下方。
    pub orientation: Option<String>,
    pub name: String,
    pub folder: String,
    pub details: String,
    pub thumbnail: Option<Thumbnail>,
    pub mark: Option<Mark>,
    pub scan: Entity<Scan>,
}

impl RenderOnce for ImageCard {
    fn render(self, _: &mut Window, cx: &mut App) -> impl IntoElement {
        let theme = cx.theme();
        let relation_color = match self.role {
            CardRole::Keep => theme.primary,
            CardRole::Identical => theme.warning,
            CardRole::Similar => theme.foreground,
        };
        let border = match (self.mark, self.role) {
            (Some(Mark::Delete), _) => theme.danger,
            (Some(Mark::Keep), _) => theme.success,
            (None, CardRole::Keep) => theme.primary,
            (None, _) => theme.border,
        };
        let deleting = self.mark == Some(Mark::Delete);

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

        let preview_scan = self.scan.clone();
        let position = self.position;
        let thumbnail = div()
            .id(("thumbnail", self.id))
            .w_full()
            .h(px(THUMBNAIL_HEIGHT))
            .bg(theme.muted)
            .flex()
            .items_center()
            .justify_center()
            .when(deleting, |this| this.opacity(DELETE_OPACITY))
            .on_click(move |event, _, cx| {
                if event.click_count() == 2 {
                    preview_scan.update(cx, |scan, cx| {
                        scan.set_current_member(position, cx);
                        scan.open_preview(cx);
                    });
                }
            })
            .child(preview);

        let card = v_flex()
            .w(px(CARD_WIDTH))
            .border_2()
            .border_color(border)
            .rounded_md()
            .overflow_hidden()
            .child(thumbnail)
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
                    .when_some(self.orientation, |this, orientation| {
                        this.child(ellipsis(orientation).text_xs().text_color(theme.info))
                    })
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
                    )
                    .child(actions(
                        self.id,
                        self.position,
                        self.path,
                        self.mark,
                        self.scan.clone(),
                    )),
            );

        // 外圈的框線一直都在（不是目前的圖片時透明），切換時卡片不會跳動
        let scan = self.scan;
        div()
            .p(px(2.))
            .border_2()
            .rounded_lg()
            .border_color(if self.current {
                theme.ring
            } else {
                transparent_black()
            })
            .on_mouse_down(MouseButton::Left, move |_, _, cx| {
                scan.update(cx, |scan, cx| scan.set_current_member(position, cx))
            })
            .child(card)
    }
}

/// 保留／刪除（再按一次取消），以及預覽、開啟檔案、顯示檔案位置。
fn actions(
    id: usize,
    position: usize,
    path: PathBuf,
    mark: Option<Mark>,
    scan: Entity<Scan>,
) -> impl IntoElement {
    let toggle = |option: Mark| {
        let (scan, path) = (scan.clone(), path.clone());
        move |_: &ClickEvent, _: &mut Window, cx: &mut App| {
            let next = (mark != Some(option)).then_some(option);
            scan.update(cx, |scan, cx| scan.mark(&path, next, cx));
        }
    };

    let keep = Button::new(("keep", id))
        .small()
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
        })
        .on_click(toggle(Mark::Keep));
    let delete = Button::new(("delete", id))
        .small()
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
        })
        .on_click(toggle(Mark::Delete));

    let preview = Button::new(("preview", id))
        .ghost()
        .small()
        .icon(IconName::Maximize)
        .tooltip_with_action(
            t!("card.preview").into_owned(),
            &TogglePreview,
            Some(keymap::CONTEXT),
        )
        .on_click(move |_, _, cx| {
            scan.update(cx, |scan, cx| {
                scan.set_current_member(position, cx);
                scan.open_preview(cx);
            })
        });
    let open_path = path.clone();
    let open = Button::new(("open", id))
        .ghost()
        .small()
        .icon(IconName::ExternalLink)
        .tooltip(t!("card.open").into_owned())
        .on_click(move |_, _, cx| cx.open_with_system(&open_path));
    let reveal = Button::new(("reveal", id))
        .ghost()
        .small()
        .icon(IconName::FolderOpen)
        .tooltip(t!("card.reveal").into_owned())
        .on_click(move |_, _, cx| cx.reveal_path(&path));

    h_flex()
        .pt_1()
        .gap_1()
        .child(keep)
        .child(delete)
        .child(div().flex_1())
        .child(preview)
        .child(open)
        .child(reveal)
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
