//! 產生測試用的合成圖片與其變形版本。
//!
//! 也被 `examples/make_samples.rs` 引用，用來產生手動測試的範例資料夾。

#![allow(dead_code)]

use std::io::Cursor;

use image::codecs::jpeg::JpegEncoder;
use image::imageops::{self, FilterType};
use image::{DynamicImage, ImageEncoder, ImageFormat, Rgb, RgbImage};

/// 可重現的簡易亂數（xorshift64*），避免測試依賴亂數套件。
pub struct Rng(u64);

impl Rng {
    pub fn new(seed: u64) -> Self {
        Self(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1)
    }

    pub fn next_u64(&mut self) -> u64 {
        self.0 ^= self.0 >> 12;
        self.0 ^= self.0 << 25;
        self.0 ^= self.0 >> 27;
        self.0.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// [0, 1)
    pub fn next_f32(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 / (1u64 << 24) as f32
    }

    pub fn range(&mut self, min: f32, max: f32) -> f32 {
        min + (max - min) * self.next_f32()
    }
}

/// 以多個大小、顏色不同的光斑疊在漸層背景上，產生內容平滑、彼此差異大的圖片。
pub fn base_image(seed: u64, width: u32, height: u32) -> RgbImage {
    let mut rng = Rng::new(seed);
    let background = [
        rng.range(0.0, 255.0),
        rng.range(0.0, 255.0),
        rng.range(0.0, 255.0),
    ];
    let gradient = (rng.range(-1.0, 1.0), rng.range(-1.0, 1.0));

    struct Blob {
        x: f32,
        y: f32,
        inv_two_sigma_sq: f32,
        color: [f32; 3],
    }
    let blobs: Vec<Blob> = (0..7)
        .map(|_| {
            let sigma = rng.range(0.05, 0.22) * width.min(height) as f32;
            Blob {
                x: rng.range(0.0, width as f32),
                y: rng.range(0.0, height as f32),
                inv_two_sigma_sq: 1.0 / (2.0 * sigma * sigma),
                color: [
                    rng.range(-200.0, 200.0),
                    rng.range(-200.0, 200.0),
                    rng.range(-200.0, 200.0),
                ],
            }
        })
        .collect();

    RgbImage::from_fn(width, height, |x, y| {
        let (fx, fy) = (x as f32, y as f32);
        let shade = 60.0 * (gradient.0 * fx / width as f32 + gradient.1 * fy / height as f32);
        let mut pixel = [
            background[0] + shade,
            background[1] + shade,
            background[2] + shade,
        ];
        for blob in &blobs {
            let d2 = (fx - blob.x).powi(2) + (fy - blob.y).powi(2);
            let weight = (-d2 * blob.inv_two_sigma_sq).exp();
            for (channel, color) in pixel.iter_mut().zip(blob.color) {
                *channel += color * weight;
            }
        }
        Rgb(pixel.map(|value| value.clamp(0.0, 255.0) as u8))
    })
}

/// 等比例縮放。
pub fn resized(image: &RgbImage, factor: f32) -> RgbImage {
    let width = ((image.width() as f32) * factor).round() as u32;
    let height = ((image.height() as f32) * factor).round() as u32;
    imageops::resize(image, width, height, FilterType::Triangle)
}

/// 每個像素加上 `delta` 的亮度。
pub fn brightened(image: &RgbImage, delta: i16) -> RgbImage {
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        for channel in &mut pixel.0 {
            *channel = (*channel as i16 + delta).clamp(0, 255) as u8;
        }
    }
    out
}

pub fn png_bytes(image: &RgbImage) -> Vec<u8> {
    let mut bytes = Vec::new();
    DynamicImage::ImageRgb8(image.clone())
        .write_to(&mut Cursor::new(&mut bytes), ImageFormat::Png)
        .unwrap();
    bytes
}

pub fn jpeg_bytes(image: &RgbImage, quality: u8) -> Vec<u8> {
    jpeg_with_exif(image, quality, None)
}

/// 把 `upright` 逆時針轉 90° 後存檔，並以 EXIF 方向 6（顯示時順時針轉 90°）標記。
/// 正確處理 EXIF 方向的程式讀到的應該是 `upright`。
pub fn jpeg_rotated_with_exif(upright: &RgbImage, quality: u8) -> Vec<u8> {
    let stored = imageops::rotate270(upright);
    jpeg_with_exif(&stored, quality, Some(exif_orientation(6)))
}

fn jpeg_with_exif(image: &RgbImage, quality: u8, exif: Option<Vec<u8>>) -> Vec<u8> {
    let mut bytes = Vec::new();
    let mut encoder = JpegEncoder::new_with_quality(&mut bytes, quality);
    if let Some(exif) = exif {
        encoder.set_exif_metadata(exif).unwrap();
    }
    encoder
        .write_image(
            image.as_raw(),
            image.width(),
            image.height(),
            image::ExtendedColorType::Rgb8,
        )
        .unwrap();
    bytes
}

/// 只含 Orientation 標籤的最小 EXIF（TIFF 結構，little-endian）。
fn exif_orientation(orientation: u16) -> Vec<u8> {
    let mut exif = Vec::new();
    exif.extend_from_slice(b"II");
    exif.extend_from_slice(&42u16.to_le_bytes());
    exif.extend_from_slice(&8u32.to_le_bytes()); // IFD0 位置
    exif.extend_from_slice(&1u16.to_le_bytes()); // 1 個欄位
    exif.extend_from_slice(&0x0112u16.to_le_bytes()); // Orientation
    exif.extend_from_slice(&3u16.to_le_bytes()); // SHORT
    exif.extend_from_slice(&1u32.to_le_bytes()); // 數量 1
    exif.extend_from_slice(&orientation.to_le_bytes());
    exif.extend_from_slice(&[0, 0]); // 補滿 4 bytes
    exif.extend_from_slice(&0u32.to_le_bytes()); // 沒有下一個 IFD
    exif
}

/// 把顏色換成互補色，亮度不變：`2 × 亮度 − 原值`。灰階的感知雜湊幾乎不變，只能靠顏色區分。
/// 亮度用 Rec.709 的權重，與 `image` 轉灰階時相同。
pub fn recolored(image: &RgbImage) -> RgbImage {
    let mut out = image.clone();
    for pixel in out.pixels_mut() {
        let [r, g, b] = pixel.0.map(f32::from);
        let luma = 0.2126 * r + 0.7152 * g + 0.0722 * b;
        pixel.0 = [r, g, b].map(|value| (2.0 * luma - value).round().clamp(0.0, 255.0) as u8);
    }
    out
}

/// 灰階版本（仍存成 RGB）。
pub fn grayscale(image: &RgbImage) -> RgbImage {
    DynamicImage::ImageRgb8(image.clone()).grayscale().to_rgb8()
}

/// 一組測試圖片中要和原圖同組的變形。檔名格式為 `s{seed}_{variant}.{ext}`。
/// `rotated` 與 `mirrored` 是像素本身被轉過、翻轉過，沒有 EXIF 方向標記。
pub const VARIANTS: &[&str] = &[
    "original",
    "copy",
    "half",
    "q60",
    "bright",
    "rotated_exif",
    "rotated",
    "mirrored",
];

/// 構圖相同、但顏色不同，不能和原圖同組的版本。
pub const DISTINCT: &[&str] = &["recolored", "gray"];

/// 產生一組圖片：原圖、各種變形與 [`DISTINCT`] 的版本，回傳 (檔名, 內容)。
pub fn variant_files(seed: u64) -> Vec<(String, Vec<u8>)> {
    let base = base_image(seed, 640, 480);
    let original = png_bytes(&base);
    vec![
        (format!("s{seed}_original.png"), original.clone()),
        (format!("s{seed}_copy.png"), original),
        (format!("s{seed}_half.png"), png_bytes(&resized(&base, 0.5))),
        (format!("s{seed}_q60.jpg"), jpeg_bytes(&base, 60)),
        (
            format!("s{seed}_bright.png"),
            png_bytes(&brightened(&base, 25)),
        ),
        (
            format!("s{seed}_rotated_exif.jpg"),
            jpeg_rotated_with_exif(&base, 90),
        ),
        (
            format!("s{seed}_rotated.jpg"),
            jpeg_bytes(&imageops::rotate90(&base), 90),
        ),
        (
            format!("s{seed}_mirrored.jpg"),
            jpeg_bytes(&imageops::flip_horizontal(&base), 90),
        ),
        (
            format!("s{seed}_recolored.png"),
            png_bytes(&recolored(&base)),
        ),
        (format!("s{seed}_gray.png"), png_bytes(&grayscale(&base))),
    ]
}
