//! 單張圖片的分析結果。

use crate::content_hash::ContentHash;
use crate::perceptual::PerceptualHash;
use crate::scan::ImageFile;

#[derive(Clone, Debug)]
pub struct ImageRecord {
    pub file: ImageFile,
    /// 轉正後的寬高；無法解碼時為 `None`。
    pub dimensions: Option<(u32, u32)>,
    /// 無法解碼時為 `None`，這張圖只能以內容雜湊比對。
    pub perceptual_hash: Option<PerceptualHash>,
    pub content_hash: ContentHash,
}

impl ImageRecord {
    /// 像素數；無法解碼時為 0。
    pub fn pixels(&self) -> u64 {
        self.dimensions
            .map(|(width, height)| u64::from(width) * u64::from(height))
            .unwrap_or(0)
    }
}
