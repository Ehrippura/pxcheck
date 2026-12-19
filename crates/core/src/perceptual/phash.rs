//! pHash，以 `image_hasher` 實作。整個專案只有這個檔案使用 `image_hasher`。

use image::DynamicImage;
use image_hasher::{HashAlg, Hasher, HasherConfig};

use super::{PerceptualHash, PerceptualHasher};

/// pHash：灰階 → 縮成 16×16 → DCT → 取左上 8×8 低頻 → 與中位數比較，共 64 位元。
///
/// 對縮放、重新壓縮、亮度調整都很穩定，是預設演算法。
pub struct PHash {
    hasher: Hasher<[u8; 8]>,
}

impl PHash {
    pub fn new() -> Self {
        let hasher = HasherConfig::with_bytes_type::<[u8; 8]>()
            .hash_size(8, 8)
            .hash_alg(HashAlg::Median)
            .preproc_dct()
            .to_hasher();
        Self { hasher }
    }
}

impl Default for PHash {
    fn default() -> Self {
        Self::new()
    }
}

impl PerceptualHasher for PHash {
    fn id(&self) -> &'static str {
        "phash"
    }

    fn bits(&self) -> u32 {
        64
    }

    /// 校正結果：同一張圖的變形最大距離 8，不同圖最小距離 22（見 tests/similarity.rs）。
    fn default_threshold(&self) -> u32 {
        10
    }

    fn hash(&self, image: &DynamicImage) -> PerceptualHash {
        PerceptualHash::from_bytes(self.hasher.hash_image(image).as_bytes())
    }
}
