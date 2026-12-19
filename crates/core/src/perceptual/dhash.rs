//! dHash，只用 `image` 實作，不依賴雜湊套件。

use image::DynamicImage;
use image::imageops::FilterType;

use super::{PerceptualHash, PerceptualHasher};

/// dHash（difference hash）：灰階 → 縮成 9×8 → 每列比較相鄰像素的明暗，共 64 位元。
///
/// 計算比 pHash 快，對亮度變化穩定，但對壓縮雜訊較敏感。
pub struct DHash;

const WIDTH: u32 = 9;
const HEIGHT: u32 = 8;

impl PerceptualHasher for DHash {
    fn id(&self) -> &'static str {
        "dhash"
    }

    fn bits(&self) -> u32 {
        (WIDTH - 1) * HEIGHT
    }

    /// 校正結果：同一張圖的變形最大距離 9，不同圖最小距離 15，取中間（見 tests/similarity.rs）。
    /// 不同圖之間的距離比 pHash 近，誤判的空間較小。
    fn default_threshold(&self) -> u32 {
        12
    }

    fn hash(&self, image: &DynamicImage) -> PerceptualHash {
        let small = image
            .resize_exact(WIDTH, HEIGHT, FilterType::Triangle)
            .to_luma8();
        PerceptualHash::from_bits((0..HEIGHT).flat_map(|y| {
            let small = &small;
            (0..WIDTH - 1).map(move |x| small.get_pixel(x, y)[0] < small.get_pixel(x + 1, y)[0])
        }))
    }
}
