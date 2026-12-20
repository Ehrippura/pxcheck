//! 顏色特徵：補足感知雜湊只看亮度的不足，區分構圖相同、配色不同的圖。
//!
//! 對每個像素取色度（最大與最小色版的差）與色相。色度高的像素算進對應的色相區間，
//! 色度低（接近灰階）的部分算成「無彩色」。整張圖統計成直方圖，與像素位置無關，
//! 因此旋轉、翻轉、縮放都不影響；整體調亮或調暗時色相與色度大致不變。

use image::DynamicImage;

/// 色相區間數，每個區間 30°。
pub const HUE_BINS: usize = 12;

/// [`ColorSignature::distance`] 不超過此值視為顏色相近（0 ~ 255）。
///
/// 校正結果（tests/similarity.rs 與實際照片）：縮放、重新壓縮、調亮的版本最大 20，
/// 調暗 40 的版本最大 50；換配色的實際桌布最小 95，合成圖片換成互補色最小 230，灰階版本 127。
pub const THRESHOLD: u32 = 64;

/// 彩色程度（像素色度的平均）低於此值時，視為接近灰階，色相的差異依比例打折。
const FULL_CHROMA: u32 = 16;

/// [`ColorSignature`] 寫入快取時的位元組數。
pub(crate) const BYTES: usize = 1 + HUE_BINS;

/// 一張圖的顏色分布。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct ColorSignature {
    /// 有彩色的比例：所有像素色度的平均，0 ~ 255。
    chroma: u8,
    /// 有彩色部分在各色相區間的比例，總和約 255；`chroma` 為 0 時全為 0。
    hues: [u8; HUE_BINS],
}

impl ColorSignature {
    /// 統計圖片的顏色分布。傳入縮小過的圖即可，每個像素都會看過一次。
    pub fn of(image: &DynamicImage) -> Self {
        let rgb = image.to_rgb8();
        let mut chroma_sum = 0f64;
        let mut hues = [0f64; HUE_BINS];
        for pixel in rgb.pixels() {
            let [r, g, b] = pixel.0.map(f64::from);
            let max = r.max(g).max(b);
            let min = r.min(g).min(b);
            let chroma = max - min;
            if chroma == 0.0 {
                continue;
            }
            chroma_sum += chroma;

            // 色相 0 ~ 6（每單位 60°），分給最接近的兩個區間，避免剛好落在邊界時跳動
            let hue = if max == r {
                ((g - b) / chroma).rem_euclid(6.0)
            } else if max == g {
                (b - r) / chroma + 2.0
            } else {
                (r - g) / chroma + 4.0
            };
            let position = hue * HUE_BINS as f64 / 6.0 - 0.5;
            let lower = position.floor();
            let upper_weight = position - lower;
            let lower = (lower as isize).rem_euclid(HUE_BINS as isize) as usize;
            hues[lower] += chroma * (1.0 - upper_weight);
            hues[(lower + 1) % HUE_BINS] += chroma * upper_weight;
        }

        let pixels = (rgb.width() as f64 * rgb.height() as f64).max(1.0);
        let mut quantized = [0u8; HUE_BINS];
        if chroma_sum > 0.0 {
            for (bin, value) in quantized.iter_mut().zip(hues) {
                *bin = (value / chroma_sum * 255.0).round() as u8;
            }
        }
        Self {
            chroma: (chroma_sum / pixels).round().min(255.0) as u8,
            hues: quantized,
        }
    }

    /// 兩張圖顏色分布的差異，0 ~ 255，取以下兩者中較大的：
    ///
    /// - 色相分布的差異：兩個直方圖差的絕對值總和的一半。其中一張接近灰階時色相不可靠，依比例打折。
    /// - 彩色程度的差異：`(1 - 較少 / 較多) × 127`，用來分開彩色圖與它的灰階版本。兩張都接近灰階時打折。
    pub fn distance(&self, other: &Self) -> u32 {
        let low = u32::from(self.chroma.min(other.chroma));
        let high = u32::from(self.chroma.max(other.chroma));
        let hue: u32 = self
            .hues
            .iter()
            .zip(&other.hues)
            .map(|(a, b)| u32::from(a.abs_diff(*b)))
            .sum::<u32>()
            / 2;
        let hue = hue * low.min(FULL_CHROMA) / FULL_CHROMA;
        let saturation = ((high - low) * 127)
            .checked_div(high)
            .map_or(0, |ratio| ratio * high.min(FULL_CHROMA) / FULL_CHROMA);
        hue.max(saturation).min(255)
    }

    /// 寫入雜湊快取用：彩色程度、各色相區間。
    pub(crate) fn to_bytes(&self) -> [u8; BYTES] {
        let mut bytes = [0u8; BYTES];
        bytes[0] = self.chroma;
        bytes[1..].copy_from_slice(&self.hues);
        bytes
    }

    pub(crate) fn from_bytes(bytes: [u8; BYTES]) -> Self {
        let mut hues = [0u8; HUE_BINS];
        hues.copy_from_slice(&bytes[1..]);
        Self {
            chroma: bytes[0],
            hues,
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{Rgb, RgbImage};

    use super::*;

    /// 左半邊 `left`、右半邊 `right` 的圖。
    fn two_colors(left: [u8; 3], right: [u8; 3]) -> DynamicImage {
        DynamicImage::ImageRgb8(RgbImage::from_fn(32, 16, |x, _| {
            Rgb(if x < 16 { left } else { right })
        }))
    }

    #[test]
    fn same_colors_in_other_places_are_identical() {
        let a = ColorSignature::of(&two_colors([200, 40, 40], [40, 40, 200]));
        let b = ColorSignature::of(&two_colors([40, 40, 200], [200, 40, 40]));
        assert_eq!(a, b);
        assert_eq!(a.distance(&b), 0);
    }

    #[test]
    fn brightness_changes_little_but_other_hues_change_a_lot() {
        let original = ColorSignature::of(&two_colors([200, 60, 40], [40, 160, 60]));
        let brighter = ColorSignature::of(&two_colors([230, 90, 70], [70, 190, 90]));
        let other_hues = ColorSignature::of(&two_colors([40, 60, 200], [160, 40, 160]));
        assert!(original.distance(&brighter) < THRESHOLD / 2);
        assert!(original.distance(&other_hues) > THRESHOLD * 2);
    }

    #[test]
    fn gray_copy_differs_from_colorful_original() {
        let colorful = ColorSignature::of(&two_colors([200, 60, 40], [40, 160, 60]));
        let gray = ColorSignature::of(&two_colors([100, 100, 100], [130, 130, 130]));
        assert_eq!(gray.distance(&gray), 0);
        assert!(colorful.distance(&gray) > THRESHOLD);
    }

    #[test]
    fn nearly_gray_images_ignore_hue_noise() {
        // 色度只有 2～4，色相完全不同也不算不同的配色
        let a = ColorSignature::of(&two_colors([102, 100, 100], [100, 100, 104]));
        let b = ColorSignature::of(&two_colors([100, 103, 100], [103, 100, 103]));
        assert!(a.distance(&b) <= THRESHOLD);
    }

    #[test]
    fn bytes_round_trip() {
        let signature = ColorSignature::of(&two_colors([200, 60, 40], [40, 160, 60]));
        assert_eq!(ColorSignature::from_bytes(signature.to_bytes()), signature);
    }
}
