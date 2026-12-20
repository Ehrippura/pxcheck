use std::path::{Component, Path, PathBuf, Prefix};

use gpui_kit::assets::IconName;
use gpui_kit::component::breadcrumb::{Breadcrumb, BreadcrumbItem};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{ActiveTheme as _, ElementExt as _, Icon, h_flex};
use gpui_kit::*;
use rust_i18n::t;

// 路徑框的尺寸。計算放得下幾段時也用這些值，所以樣式只在這裡設定。
// Breadcrumb 內部的分隔符號（size_3p5）與間距（gap_1p5）由 gpui-component 決定，與這裡相同。
/// 左右的留白（px_2）
const PADDING: Rems = Rems(0.5);
/// 「›」與文字之間的間距（gap_1p5）
const GAP: Rems = Rems(0.375);
/// 「›」的大小（size_3p5）
const ICON: Rems = Rems(0.875);
/// 字級（text_sm）
const FONT_SIZE: Rems = Rems(0.875);

/// 前面放不下的幾段以這一段代替。
const OMITTED: &str = "…";

/// 工具列中目前的資料夾，以「› F: › Photos › 2024 ›」的形式分段顯示。
///
/// 各段只顯示、不能點。放不下時像檔案總管一樣省略前面幾段，以「…」代替，
/// 最後一段（資料夾本身）一定顯示；滑鼠移上去顯示完整的路徑。
#[derive(IntoElement)]
pub struct FolderPath {
    folder: Option<PathBuf>,
}

impl FolderPath {
    pub fn new(folder: Option<PathBuf>) -> Self {
        Self { folder }
    }
}

impl RenderOnce for FolderPath {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        // 上一次繪製時路徑框的寬度。第一次繪製時還不知道，先全部顯示，下一個 frame 再調整。
        let frame_width = window.use_keyed_state("folder-path-width", cx, |_, _| None::<Pixels>);
        let theme = cx.theme();
        let frame = h_flex()
            .id("folder-path")
            .flex_1()
            .min_w_0()
            .h_8()
            .px(PADDING)
            .gap(GAP)
            .overflow_hidden()
            .rounded(theme.radius)
            .bg(theme.muted)
            .text_size(FONT_SIZE);

        let Some(folder) = self.folder else {
            return frame.child(
                div()
                    .px_1()
                    .text_color(theme.muted_foreground)
                    .child(t!("toolbar.no_folder").into_owned()),
            );
        };

        let segments = segments(&folder);
        let last = segments.len() - 1;
        let first = match *frame_width.read(cx) {
            Some(width) => {
                let rem = window.rem_size();
                let gap = GAP.to_pixels(rem);
                let icon = ICON.to_pixels(rem);
                let widths: Vec<f32> = segments
                    .iter()
                    .enumerate()
                    .map(|(index, segment)| text_width(segment, weight(index == last), window))
                    .collect();
                // 扣掉左右的留白與前後的「›」
                let room = width - (PADDING.to_pixels(rem) + icon + gap) * 2.0;
                first_shown(
                    &widths,
                    (icon + gap * 2.0).into(),
                    text_width(OMITTED, FontWeight::NORMAL, window),
                    room.into(),
                )
            }
            None => 0,
        };

        let mut items = Vec::new();
        if first > 0 {
            items.push(BreadcrumbItem::new(OMITTED).flex_shrink_0());
        }
        items.extend(
            segments
                .into_iter()
                .enumerate()
                .skip(first)
                .map(|(index, segment)| {
                    // 算錯一點或只有最後一段也放不下時，以省略號縮短
                    BreadcrumbItem::new(segment)
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .font_weight(weight(index == last))
                }),
        );

        let full_path: SharedString = folder.display().to_string().into();
        frame
            .tooltip(move |window, cx| Tooltip::new(full_path.clone()).build(window, cx))
            .child(chevron(cx))
            .child(
                Breadcrumb::new()
                    .min_w_0()
                    .overflow_hidden()
                    .text_size(FONT_SIZE)
                    .children(items),
            )
            .child(chevron(cx))
            .on_prepaint(move |bounds, window, cx| {
                let width = bounds.size.width;
                if *frame_width.read(cx) != Some(width) {
                    // 繪製中要求重繪會被忽略，在下一個 frame 更新
                    window.on_next_frame(move |_, cx| {
                        frame_width.update(cx, |stored, cx| {
                            *stored = Some(width);
                            cx.notify();
                        })
                    });
                }
            })
    }
}

/// 路徑前後的「›」，與 Breadcrumb 的分隔符號相同。
fn chevron(cx: &App) -> impl IntoElement {
    Icon::new(IconName::ChevronRight)
        .size(ICON)
        .flex_shrink_0()
        .text_color(cx.theme().muted_foreground)
}

/// 最後一段（資料夾本身）用粗體。
fn weight(is_last: bool) -> FontWeight {
    if is_last {
        FontWeight::SEMIBOLD
    } else {
        FontWeight::NORMAL
    }
}

/// 以目前的字型量一段文字的寬度。
fn text_width(text: &str, weight: FontWeight, window: &Window) -> f32 {
    let mut font = window.text_style().font();
    font.weight = weight;
    let run = TextRun {
        len: text.len(),
        font,
        color: Hsla::default(),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let size = FONT_SIZE.to_pixels(window.rem_size());
    window
        .text_system()
        .shape_line(text.to_owned().into(), size, &[run], None)
        .width
        .into()
}

/// 從第幾段開始顯示。
///
/// `widths` 是各段文字的寬度，`separator` 是段與段之間的「›」連同兩側間距的寬度，
/// `omitted` 是代替前面幾段的「…」的寬度，`room` 是可以放這些的寬度。
/// 全部放得下時為 0；否則省略前面幾段，直到放得下為止，最後一段一定顯示。
fn first_shown(widths: &[f32], separator: f32, omitted: f32, room: f32) -> usize {
    let count = widths.len();
    let needed = |first: usize| {
        let shown = widths[first..].iter().sum::<f32>() + separator * (count - first - 1) as f32;
        if first > 0 {
            shown + omitted + separator
        } else {
            shown
        }
    };
    if count == 0 || needed(0) <= room {
        return 0;
    }
    (1..count)
        .find(|&first| needed(first) <= room)
        .unwrap_or(count - 1)
}

/// 把路徑分成要顯示的各段。磁碟代號顯示為「F:」，根目錄（`\`、`/`）本身不算一段。
fn segments(path: &Path) -> Vec<String> {
    let segments: Vec<String> = path
        .components()
        .filter_map(|component| match component {
            Component::Prefix(prefix) => Some(match prefix.kind() {
                Prefix::Disk(drive) | Prefix::VerbatimDisk(drive) => {
                    format!("{}:", char::from(drive))
                }
                _ => prefix.as_os_str().to_string_lossy().into_owned(),
            }),
            Component::RootDir => None,
            other => Some(other.as_os_str().to_string_lossy().into_owned()),
        })
        .collect();
    if segments.is_empty() {
        // 只有根目錄（例如 `/`）時直接顯示它
        vec![path.display().to_string()]
    } else {
        segments
    }
}

#[cfg(test)]
mod tests {
    // 不用 `super::*`：其中的 `gpui_kit::*` 會帶進 gpui 的 `test` 巨集，蓋掉內建的 `#[test]`
    use std::path::Path;

    use super::{first_shown, segments};

    #[test]
    fn drops_leading_segments_until_the_rest_fits() {
        // 各段 30、40、50、60，分隔符號 10，「…」5
        let widths = [30.0, 40.0, 50.0, 60.0];
        // 全部：180 + 3 個分隔符號 = 210
        assert_eq!(first_shown(&widths, 10.0, 5.0, 210.0), 0);
        // 「… › 40 › 50 › 60」：5 + 10 + 150 + 20 = 185
        assert_eq!(first_shown(&widths, 10.0, 5.0, 209.0), 1);
        assert_eq!(first_shown(&widths, 10.0, 5.0, 185.0), 1);
        // 「… › 50 › 60」：5 + 10 + 110 + 10 = 135
        assert_eq!(first_shown(&widths, 10.0, 5.0, 184.0), 2);
        // 連「… › 60」（75）也放不下時仍顯示最後一段
        assert_eq!(first_shown(&widths, 10.0, 5.0, 20.0), 3);
        assert_eq!(first_shown(&[60.0], 10.0, 5.0, 20.0), 0);
        assert_eq!(first_shown(&[], 10.0, 5.0, 20.0), 0);
    }

    #[cfg(windows)]
    #[test]
    fn windows_paths_start_with_the_drive() {
        assert_eq!(
            segments(Path::new(r"F:\Programming\Project\pxcheck")),
            ["F:", "Programming", "Project", "pxcheck"]
        );
        assert_eq!(segments(Path::new(r"\\?\F:\照片")), ["F:", "照片"]);
        assert_eq!(segments(Path::new(r"F:\")), ["F:"]);
        assert_eq!(
            segments(Path::new(r"\\server\share\photos")),
            [r"\\server\share", "photos"]
        );
    }

    #[cfg(unix)]
    #[test]
    fn unix_paths_skip_the_root() {
        assert_eq!(
            segments(Path::new("/Users/me/照片")),
            ["Users", "me", "照片"]
        );
        assert_eq!(segments(Path::new("/")), ["/"]);
    }
}
