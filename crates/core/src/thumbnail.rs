//! 縮圖：給介面顯示用的小圖。
//!
//! 不在分析時一併產生：1 萬張圖的縮圖會佔用數 GB 記憶體，而使用者一次只看一組。
//! 介面在顯示某一組時才載入該組的縮圖。

use std::path::Path;

use image::RgbaImage;

use crate::decode::decode;
use crate::error::FailureKind;

/// 讀取圖片並縮小到長邊不超過 `max_side`（已依 EXIF 方向轉正，保持比例，不放大）。
pub fn load_thumbnail(path: &Path, max_side: u32) -> Result<RgbaImage, FailureKind> {
    let bytes = std::fs::read(path)?;
    let image = decode(&bytes)?;
    let image = if image.width() > max_side || image.height() > max_side {
        image.thumbnail(max_side, max_side)
    } else {
        image
    };
    Ok(image.into_rgba8())
}

#[cfg(test)]
mod tests {
    use std::io::Cursor;

    use image::{DynamicImage, ImageFormat};

    use super::*;

    fn write_png(dir: &Path, name: &str, width: u32, height: u32) -> std::path::PathBuf {
        let mut bytes = Vec::new();
        DynamicImage::new_rgb8(width, height)
            .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
            .unwrap();
        let path = dir.join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn shrinks_long_side_and_keeps_aspect_ratio() {
        let dir = tempfile::tempdir().unwrap();
        let thumbnail = load_thumbnail(&write_png(dir.path(), "大.png", 800, 400), 200).unwrap();
        assert_eq!(thumbnail.dimensions(), (200, 100));

        let thumbnail = load_thumbnail(&write_png(dir.path(), "直.png", 300, 600), 200).unwrap();
        assert_eq!(thumbnail.dimensions(), (100, 200));
    }

    #[test]
    fn does_not_enlarge_small_images() {
        let dir = tempfile::tempdir().unwrap();
        let thumbnail = load_thumbnail(&write_png(dir.path(), "小.png", 40, 30), 200).unwrap();
        assert_eq!(thumbnail.dimensions(), (40, 30));
    }

    #[test]
    fn reports_missing_and_broken_files() {
        let dir = tempfile::tempdir().unwrap();
        assert!(matches!(
            load_thumbnail(&dir.path().join("不存在.png"), 200),
            Err(FailureKind::Io(_))
        ));
        let broken = dir.path().join("壞.jpg");
        std::fs::write(&broken, b"broken").unwrap();
        assert!(matches!(
            load_thumbnail(&broken, 200),
            Err(FailureKind::Unsupported(_))
        ));
    }
}
