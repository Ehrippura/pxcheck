//! 圖片的旋轉與翻轉。
//!
//! EXIF 標記的方向在解碼時已經轉正；這裡處理的是像素本身被轉過或鏡像的複本：
//! 對縮小的圖套用每一種轉換各算一次感知雜湊，比對時取最接近的方向。

use image::DynamicImage;

/// 長方形可能的 8 種方向（4 種旋轉，各自可以再左右翻轉）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Transform {
    /// 不轉換。
    Identity,
    /// 順時針旋轉 90°。
    Rotate90,
    Rotate180,
    /// 順時針旋轉 270°（逆時針 90°）。
    Rotate270,
    /// 左右翻轉。
    FlipHorizontal,
    /// 上下翻轉。
    FlipVertical,
    /// 順時針旋轉 90° 再左右翻轉。
    Rotate90FlipHorizontal,
    /// 順時針旋轉 270° 再左右翻轉。
    Rotate270FlipHorizontal,
}

impl Transform {
    /// 除了 [`Transform::Identity`] 以外的 7 種。
    pub const OTHERS: [Transform; 7] = [
        Transform::Rotate90,
        Transform::Rotate180,
        Transform::Rotate270,
        Transform::FlipHorizontal,
        Transform::FlipVertical,
        Transform::Rotate90FlipHorizontal,
        Transform::Rotate270FlipHorizontal,
    ];

    /// 反向的轉換：先套用 `self` 再套用 `self.inverse()` 會回到原圖。
    /// 只有順時針 90° 與 270° 互為反向，其餘的反向都是自己。
    pub fn inverse(self) -> Self {
        match self {
            Transform::Rotate90 => Transform::Rotate270,
            Transform::Rotate270 => Transform::Rotate90,
            other => other,
        }
    }

    pub fn apply(self, image: &DynamicImage) -> DynamicImage {
        match self {
            Transform::Identity => image.clone(),
            Transform::Rotate90 => image.rotate90(),
            Transform::Rotate180 => image.rotate180(),
            Transform::Rotate270 => image.rotate270(),
            Transform::FlipHorizontal => image.fliph(),
            Transform::FlipVertical => image.flipv(),
            Transform::Rotate90FlipHorizontal => image.rotate90().fliph(),
            Transform::Rotate270FlipHorizontal => image.rotate270().fliph(),
        }
    }
}

#[cfg(test)]
mod tests {
    use image::{GrayImage, Luma};

    use super::*;

    #[test]
    fn all_eight_orientations_are_distinct() {
        // 3×2，每個像素的值都不同，任何兩種轉換的結果都不會一樣
        let image =
            DynamicImage::ImageLuma8(GrayImage::from_fn(3, 2, |x, y| Luma([(y * 3 + x) as u8])));
        let mut results: Vec<(u32, u32, Vec<u8>)> = std::iter::once(Transform::Identity)
            .chain(Transform::OTHERS)
            .map(|transform| {
                let out = transform.apply(&image);
                (out.width(), out.height(), out.into_bytes())
            })
            .collect();
        assert_eq!(results[1].0, 2, "旋轉 90° 後寬高對調");
        results.sort();
        results.dedup();
        assert_eq!(results.len(), 8);
    }

    #[test]
    fn inverse_restores_the_original() {
        let image =
            DynamicImage::ImageLuma8(GrayImage::from_fn(3, 2, |x, y| Luma([(y * 3 + x) as u8])));
        for transform in Transform::OTHERS {
            let restored = transform.inverse().apply(&transform.apply(&image));
            assert_eq!(restored, image, "{transform:?}");
        }
    }
}
