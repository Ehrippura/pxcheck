//! 一張圖用來比對的特徵：感知雜湊（含旋轉、翻轉後的版本）與顏色分布。

use std::borrow::Cow;

use image::DynamicImage;

use crate::color::{self, ColorSignature};
use crate::perceptual::{PerceptualHash, PerceptualHasher};
use crate::transform::Transform;

/// 算旋轉、翻轉後的雜湊與顏色分布時，先把圖縮到長邊不超過這個大小。
const WORKING_SIZE: u32 = 256;

/// 旋轉、翻轉後的方向使用的門檻：原門檻的一半。
///
/// 多比 7 個方向，碰巧很像的機會也跟著變多；沒有顏色可以區分的圖（灰階、接近灰階）
/// 只能靠雜湊，所以這些方向要求更接近。像素被轉過、翻轉過的複本通常與原圖幾乎一樣，
/// 合成圖片中最大只有 4（pHash）。
pub fn transformed_threshold(threshold: u32) -> u32 {
    threshold / 2
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Features {
    /// 轉正後原圖的感知雜湊。
    pub hash: PerceptualHash,
    /// 旋轉、翻轉後的感知雜湊，依 [`Transform::OTHERS`] 的順序。
    pub transformed: Box<[PerceptualHash]>,
    pub colors: ColorSignature,
}

impl Features {
    /// `image` 已依 EXIF 方向轉正。
    ///
    /// 原方向的雜湊以整張圖計算，與門檻校正時相同（改用縮小的圖時，調亮的版本距離會變大）。
    /// 其他方向與顏色以縮小的圖計算，省去把整張大圖轉 7 次的時間。
    pub fn compute(image: &DynamicImage, hasher: &dyn PerceptualHasher) -> Self {
        let small = if image.width().max(image.height()) > WORKING_SIZE {
            Cow::Owned(image.thumbnail(WORKING_SIZE, WORKING_SIZE))
        } else {
            Cow::Borrowed(image)
        };
        Self {
            hash: hasher.hash(image),
            transformed: Transform::OTHERS
                .iter()
                .map(|transform| hasher.hash(&transform.apply(&small)))
                .collect(),
            colors: ColorSignature::of(&small),
        }
    }

    /// `other` 要經過哪個旋轉或翻轉才像這張圖，以及那時的感知雜湊距離。
    ///
    /// 原方向的距離不超過 `threshold` 時就是原方向；否則取距離最小的方向，
    /// 距離相同時以原方向優先。
    pub fn closest(&self, other: &Features, threshold: u32) -> (u32, Transform) {
        let identity = self.hash.distance(&other.hash);
        if identity <= threshold {
            return (identity, Transform::Identity);
        }
        let mut best = (identity, Transform::Identity);
        for (transform, hash) in Transform::OTHERS.iter().zip(other.transformed.iter()) {
            let distance = self.hash.distance(hash);
            if distance < best.0 {
                best = (distance, *transform);
            }
        }
        best
    }

    /// 兩張圖是否相似：顏色分布相近，而且原方向的感知雜湊距離不超過 `threshold`，
    /// 或某個旋轉、翻轉後的方向不超過 [`transformed_threshold`]。
    pub fn is_similar(&self, other: &Features, threshold: u32) -> bool {
        let transformed = transformed_threshold(threshold);
        self.colors.distance(&other.colors) <= color::THRESHOLD
            && (self.hash.distance(&other.hash) <= threshold
                || other
                    .transformed
                    .iter()
                    .any(|hash| self.hash.distance(hash) <= transformed))
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;
    use crate::perceptual::default_hasher;

    /// 灰底上放幾個亮度不同、位置不對稱的方塊：任何旋轉或翻轉都會改變它。
    /// 不用平滑的漸層：那種圖的 DCT 係數多半接近中位數，pHash 的位元很容易翻轉。
    fn asymmetric(width: u32, height: u32, tint: [f32; 3]) -> DynamicImage {
        // (左, 上, 右, 下, 亮度)，以寬高的比例表示
        let blocks = [
            (0.05, 0.10, 0.30, 0.35, 240.0),
            (0.55, 0.15, 0.90, 0.40, 20.0),
            (0.20, 0.60, 0.45, 0.95, 190.0),
            (0.65, 0.55, 0.80, 0.90, 70.0),
        ];
        DynamicImage::ImageRgb8(RgbImage::from_fn(width, height, |x, y| {
            let (fx, fy) = (x as f32 / width as f32, y as f32 / height as f32);
            let value = blocks
                .iter()
                .find(|&&(left, top, right, bottom, _)| {
                    (left..right).contains(&fx) && (top..bottom).contains(&fy)
                })
                .map_or(120.0, |block| block.4);
            Rgb(tint.map(|t| (value * t).clamp(0.0, 255.0) as u8))
        }))
    }

    #[test]
    fn finds_rotated_and_mirrored_copies() {
        let hasher = default_hasher();
        let original = asymmetric(400, 300, [1.0, 0.8, 0.6]);
        let features = Features::compute(&original, hasher.as_ref());
        assert_eq!(features.transformed.len(), Transform::OTHERS.len());

        // 原圖經過 t 的版本，要再經過 t 的反向才會像原圖
        let threshold = hasher.default_threshold();
        for transform in Transform::OTHERS {
            let copy = Features::compute(&transform.apply(&original), hasher.as_ref());
            let (distance, found) = features.closest(&copy, threshold);
            assert!(
                distance <= transformed_threshold(threshold),
                "{transform:?}：{distance}"
            );
            assert_eq!(found, transform.inverse());
            assert!(features.is_similar(&copy, threshold));
        }
    }

    #[test]
    fn same_shape_in_other_colors_is_not_similar() {
        let hasher = default_hasher();
        let warm = Features::compute(&asymmetric(400, 300, [1.0, 0.7, 0.3]), hasher.as_ref());
        let cool = Features::compute(&asymmetric(400, 300, [0.3, 0.7, 1.0]), hasher.as_ref());
        let threshold = hasher.default_threshold();
        assert!(warm.closest(&cool, threshold).0 <= threshold);
        assert!(!warm.is_similar(&cool, threshold));
    }
}
