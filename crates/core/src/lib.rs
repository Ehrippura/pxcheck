//! pxcheck 的比對核心，不依賴 GUI。
//!
//! M0 只提供副檔名判斷與單層資料夾的圖片計數；掃描、雜湊與分組在 M1 加入。

use std::io;
use std::path::Path;

/// 支援的圖片副檔名（小寫）。
pub const IMAGE_EXTENSIONS: &[&str] = &["jpg", "jpeg", "png", "gif", "webp", "bmp", "tif", "tiff"];

/// 依副檔名判斷是否為支援的圖片，大小寫不拘。
pub fn is_supported_image(path: &Path) -> bool {
    path.extension()
        .and_then(|ext| ext.to_str())
        .is_some_and(|ext| {
            IMAGE_EXTENSIONS
                .iter()
                .any(|supported| ext.eq_ignore_ascii_case(supported))
        })
}

/// 計算資料夾第一層中支援的圖片檔數量（不含子資料夾）。
pub fn count_images(dir: &Path) -> io::Result<usize> {
    let mut count = 0;
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        if entry.file_type()?.is_file() && is_supported_image(&entry.path()) {
            count += 1;
        }
    }
    Ok(count)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn recognizes_extensions_case_insensitively() {
        assert!(is_supported_image(Path::new("a.jpg")));
        assert!(is_supported_image(Path::new("照片/B.JPEG")));
        assert!(is_supported_image(Path::new("c.WebP")));
        assert!(!is_supported_image(Path::new("d.txt")));
        assert!(!is_supported_image(Path::new("noext")));
        assert!(!is_supported_image(Path::new(".jpg")));
    }

    #[test]
    fn counts_only_images_in_top_level() {
        let dir = std::env::temp_dir().join(format!("pxcheck-core-test-{}", std::process::id()));
        let sub = dir.join("子資料夾");
        std::fs::create_dir_all(&sub).unwrap();
        for name in ["一.jpg", "二.PNG", "notes.txt"] {
            std::fs::write(dir.join(name), b"x").unwrap();
        }
        std::fs::write(sub.join("三.jpg"), b"x").unwrap();

        let result = count_images(&dir);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(result.unwrap(), 2);
    }

    #[test]
    fn missing_dir_is_an_error() {
        let missing = PathBuf::from("this/path/does/not/exist/pxcheck");
        assert!(count_images(&missing).is_err());
    }
}
