//! 從 `packaging/icon/pxcheck.png`（1024×1024、透明背景的圖案）產生各平台的圖示：
//!
//! - Windows：`crates/app/resources/windows/pxcheck.ico`，建置時嵌入 exe
//! - Linux：`packaging/linux/pxcheck.png`
//! - macOS：`packaging/macos/AppIcon.icon/Assets/pxcheck.png`，Icon Composer 文件的圖層。
//!   背景色（亮色白、暗色黑灰）與圓角由 `icon.json` 和系統處理，圖層維持原尺寸與位置。
//!
//! 換圖示時更新主圖後執行 `cargo run -p pxcheck-icons`，產生的檔案一起提交。

use std::error::Error;
use std::path::{Path, PathBuf};

use image::codecs::ico::{IcoEncoder, IcoFrame};
use image::imageops::{self, FilterType};
use image::{ExtendedColorType, Rgba32FImage, RgbaImage};

const MASTER: &str = "packaging/icon/pxcheck.png";
const MASTER_SIZE: u32 = 1024;
const WINDOWS_ICO: &str = "crates/app/resources/windows/pxcheck.ico";
const LINUX_PNG: &str = "packaging/linux/pxcheck.png";
const MACOS_LAYER: &str = "packaging/macos/AppIcon.icon/Assets/pxcheck.png";

/// Windows 圖示包含的尺寸：檔案總管、工作列與各種顯示比例會用到的大小
const WINDOWS_SIZES: [u32; 8] = [16, 20, 24, 32, 40, 48, 64, 256];
const LINUX_SIZE: u32 = 512;
/// Windows、Linux 的圖示沒有底板，圖案約占邊長的 94%，留一點邊距
const CONTENT_RATIO: f32 = 0.94;

fn main() -> Result<(), Box<dyn Error>> {
    let root = repo_root();
    let master = image::open(root.join(MASTER))?.to_rgba8();
    if master.dimensions() != (MASTER_SIZE, MASTER_SIZE) {
        return Err(format!("{MASTER} 必須是 {MASTER_SIZE}×{MASTER_SIZE}").into());
    }
    let bounds = content_bounds(&master).ok_or(format!("{MASTER} 沒有不透明的像素"))?;
    let square = crop(&master, square_around(bounds, MASTER_SIZE));

    write_ico(&square, &root.join(WINDOWS_ICO))?;
    resize(&square, LINUX_SIZE).save(root.join(LINUX_PNG))?;
    master.save(root.join(MACOS_LAYER))?;

    for path in [WINDOWS_ICO, LINUX_PNG, MACOS_LAYER] {
        println!("{path}");
    }
    Ok(())
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// 不透明像素的外接矩形 (x0, y0, x1, y1)，x1、y1 不含
fn content_bounds(image: &RgbaImage) -> Option<(u32, u32, u32, u32)> {
    let mut bounds: Option<(u32, u32, u32, u32)> = None;
    for (x, y, pixel) in image.enumerate_pixels() {
        if pixel[3] == 0 {
            continue;
        }
        bounds = Some(match bounds {
            None => (x, y, x + 1, y + 1),
            Some((x0, y0, x1, y1)) => (x0.min(x), y0.min(y), x1.max(x + 1), y1.max(y + 1)),
        });
    }
    bounds
}

/// 以圖案為中心、圖案占 `CONTENT_RATIO` 的正方形 (x, y, 邊長)，不超出圖片
fn square_around((x0, y0, x1, y1): (u32, u32, u32, u32), image_size: u32) -> (u32, u32, u32) {
    let content = (x1 - x0).max(y1 - y0) as f32;
    let side = ((content / CONTENT_RATIO).round() as u32).min(image_size);
    let place = |start: u32, end: u32| {
        let center = (start + end) as f32 / 2.0;
        let origin = (center - side as f32 / 2.0).round().max(0.0) as u32;
        origin.min(image_size - side)
    };
    (place(x0, x1), place(y0, y1), side)
}

fn crop(image: &RgbaImage, (x, y, side): (u32, u32, u32)) -> RgbaImage {
    imageops::crop_imm(image, x, y, side, side).to_image()
}

/// 以預乘 alpha 縮放：直接縮放的話，透明像素的 RGB（黑色）會混進邊緣，淺色底上出現暗邊
fn resize(image: &RgbaImage, size: u32) -> RgbaImage {
    let mut premultiplied = Rgba32FImage::new(image.width(), image.height());
    for (source, target) in image.pixels().zip(premultiplied.pixels_mut()) {
        let alpha = source[3] as f32 / 255.0;
        for channel in 0..3 {
            target[channel] = source[channel] as f32 / 255.0 * alpha;
        }
        target[3] = alpha;
    }
    let resized = imageops::resize(&premultiplied, size, size, FilterType::Lanczos3);
    let mut result = RgbaImage::new(size, size);
    for (source, target) in resized.pixels().zip(result.pixels_mut()) {
        // Lanczos 會稍微超出 0～1，先限制範圍
        let alpha = source[3].clamp(0.0, 1.0);
        if alpha <= 0.0 {
            continue;
        }
        for channel in 0..3 {
            target[channel] = to_u8(source[channel] / alpha);
        }
        target[3] = to_u8(alpha);
    }
    result
}

fn to_u8(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn write_ico(square: &RgbaImage, path: &Path) -> Result<(), Box<dyn Error>> {
    let frames = WINDOWS_SIZES
        .iter()
        .map(|&size| {
            let image = resize(square, size);
            IcoFrame::as_png(image.as_raw(), size, size, ExtendedColorType::Rgba8)
        })
        .collect::<Result<Vec<_>, _>>()?;
    IcoEncoder::new(std::fs::File::create(path)?).encode_images(&frames)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use image::Rgba;

    use super::*;

    #[test]
    fn square_is_centered_on_the_content() {
        // 寬 94、高 50 的圖案：正方形邊長 100，圖案置中
        let (x, y, side) = square_around((200, 300, 294, 350), 1024);
        assert_eq!(side, 100);
        assert_eq!((x, y), (197, 275));
    }

    #[test]
    fn square_stays_inside_the_image() {
        let (x, y, side) = square_around((0, 0, 100, 100), 1024);
        assert_eq!((x, y), (0, 0));
        assert_eq!(side, 106);
        assert_eq!(square_around((0, 0, 1000, 1000), 1024).2, 1024);
    }

    #[test]
    fn resized_edges_keep_their_color() {
        // 透明（RGB 為黑）背景上的白色方塊：縮小後半透明的邊緣仍是白色
        let mut image = RgbaImage::new(64, 64);
        for y in 16..48 {
            for x in 16..48 {
                image.put_pixel(x, y, Rgba([255, 255, 255, 255]));
            }
        }
        let small = resize(&image, 10);
        let edges: Vec<_> = small
            .pixels()
            .filter(|pixel| pixel[3] > 0 && pixel[3] < 255)
            .collect();
        assert!(!edges.is_empty());
        assert!(edges.iter().all(|pixel| pixel[0] >= 250));
    }

    #[test]
    fn content_bounds_ignore_transparent_pixels() {
        let mut image = RgbaImage::new(8, 8);
        image.put_pixel(2, 3, Rgba([0, 0, 0, 1]));
        image.put_pixel(5, 4, Rgba([0, 0, 0, 255]));
        assert_eq!(content_bounds(&image), Some((2, 3, 6, 5)));
        assert_eq!(content_bounds(&RgbaImage::new(4, 4)), None);
    }
}
