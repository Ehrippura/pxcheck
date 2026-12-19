//! 圖片解碼。

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageReader, metadata::Orientation};

use crate::error::FailureKind;

/// 從記憶體中的檔案內容解碼圖片，並依 EXIF 方向轉正。
///
/// 手機照片常以橫向儲存再用 EXIF 標記方向；不轉正的話，同一張照片
/// 轉過方向的版本會被當成不同的圖。
pub fn decode(bytes: &[u8]) -> Result<DynamicImage, FailureKind> {
    let reader = ImageReader::new(Cursor::new(bytes)).with_guessed_format()?;
    let mut decoder = reader.into_decoder()?;
    // 讀不到方向資訊時視為不需轉向，不當成錯誤
    let orientation = decoder.orientation().unwrap_or(Orientation::NoTransforms);
    let mut image = DynamicImage::from_decoder(decoder)?;
    image.apply_orientation(orientation);
    Ok(image)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_garbage() {
        assert!(matches!(
            decode(b"not an image"),
            Err(FailureKind::Unsupported(_))
        ));
    }
}
