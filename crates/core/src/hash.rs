//! 圖片解碼與雜湊：內容雜湊（blake3）判斷完全相同，感知雜湊（pHash）判斷相似。

use std::io::Cursor;

use image::{DynamicImage, ImageDecoder, ImageReader, metadata::Orientation};
use image_hasher::{HashAlg, Hasher, HasherConfig};

use crate::error::FailureKind;

/// 檔案內容的 blake3 雜湊，相同代表兩個檔案逐位元組相同。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContentHash(pub [u8; 32]);

impl ContentHash {
    pub fn of(bytes: &[u8]) -> Self {
        Self(*blake3::hash(bytes).as_bytes())
    }
}

/// 64-bit 感知雜湊。兩張圖的 Hamming 距離越小越相似。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct PerceptualHash(pub u64);

impl PerceptualHash {
    pub const BITS: u32 = u64::BITS;

    /// 兩個雜湊相差的位元數（0 ~ 64）。
    pub fn distance(self, other: Self) -> u32 {
        (self.0 ^ other.0).count_ones()
    }
}

/// 距離換算成相似度（0.0 ~ 1.0）。
pub fn similarity(distance: u32) -> f32 {
    1.0 - distance.min(PerceptualHash::BITS) as f32 / PerceptualHash::BITS as f32
}

/// 計算 pHash：灰階 → 縮成 16×16 → DCT → 取左上 8×8 低頻 → 與中位數比較。
///
/// 建立時會準備 DCT 計算表，建議每個執行緒建立一個重複使用。
pub struct PerceptualHasher {
    hasher: Hasher<[u8; 8]>,
}

impl PerceptualHasher {
    pub fn new() -> Self {
        let hasher = HasherConfig::with_bytes_type::<[u8; 8]>()
            .hash_size(8, 8)
            .hash_alg(HashAlg::Median)
            .preproc_dct()
            .to_hasher();
        Self { hasher }
    }

    pub fn hash(&self, image: &DynamicImage) -> PerceptualHash {
        let hash = self.hasher.hash_image(image);
        let bytes: [u8; 8] = hash
            .as_bytes()
            .try_into()
            .expect("hasher is configured for 8-byte hashes");
        PerceptualHash(u64::from_be_bytes(bytes))
    }
}

impl Default for PerceptualHasher {
    fn default() -> Self {
        Self::new()
    }
}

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
    fn distance_counts_differing_bits() {
        let a = PerceptualHash(0b1011);
        let b = PerceptualHash(0b0110);
        assert_eq!(a.distance(b), 3);
        assert_eq!(a.distance(a), 0);
        assert_eq!(PerceptualHash(0).distance(PerceptualHash(u64::MAX)), 64);
    }

    #[test]
    fn similarity_maps_distance_to_ratio() {
        assert_eq!(similarity(0), 1.0);
        assert_eq!(similarity(32), 0.5);
        assert_eq!(similarity(64), 0.0);
        assert_eq!(similarity(100), 0.0);
    }

    #[test]
    fn content_hash_distinguishes_bytes() {
        assert_eq!(ContentHash::of(b"abc"), ContentHash::of(b"abc"));
        assert_ne!(ContentHash::of(b"abc"), ContentHash::of(b"abd"));
    }

    #[test]
    fn decode_rejects_garbage() {
        assert!(decode(b"not an image").is_err());
    }
}
