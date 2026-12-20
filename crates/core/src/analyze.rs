//! 整體流程：掃描 → 讀檔、解碼、雜湊 → 分組。

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rayon::prelude::*;

use crate::cache::HashCache;
use crate::content_hash::ContentHash;
use crate::decode::decode;
use crate::error::{Error, Failure, FailureKind};
use crate::features::Features;
use crate::group::{Group, find_groups};
use crate::perceptual::PerceptualHasher;
use crate::record::ImageRecord;
use crate::scan::{ImageFile, ScanOptions, scan};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AnalyzeOptions {
    pub scan: ScanOptions,
    /// 感知雜湊距離不超過此值視為相似（0 ~ 演算法的位元數）。
    /// `None` 使用演算法的預設門檻。
    pub threshold: Option<u32>,
}

/// 進度通知。可能從多個執行緒呼叫，呼叫端需自行節流。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Progress {
    /// 掃描資料夾中，已找到 `found` 張圖片。
    Scanning { found: usize },
    /// 讀檔與計算雜湊中。
    Hashing { done: usize, total: usize },
    /// 比對與分組中。
    Grouping,
}

/// 分析結果。
#[derive(Debug)]
pub struct Analysis {
    /// 使用的感知雜湊演算法識別碼。
    pub hasher_id: &'static str,
    /// 感知雜湊的位元數，換算相似度時使用（見 [`Analysis::similarity`]）。
    pub hash_bits: u32,
    /// 實際使用的門檻。
    pub threshold: u32,
    /// 成功讀取的圖片（含無法解碼、只能以內容比對的），依路徑排序。
    pub images: Vec<ImageRecord>,
    /// 疑似重複的群組，成員以索引指向 `images`。
    pub groups: Vec<Group>,
    /// 無法讀取或解碼的檔案。
    pub failures: Vec<Failure>,
    /// 其中有幾張圖片沿用雜湊快取的結果，沒有重新讀檔。
    pub cached: usize,
}

impl Analysis {
    /// 把群組成員的距離換算成相似度（0.0 ~ 1.0）。
    pub fn similarity(&self, distance: u32) -> f32 {
        crate::perceptual::similarity(distance, self.hash_bits)
    }
}

/// 分析資料夾中的重複與相似圖片。
///
/// - `hasher` 是感知雜湊演算法，通常用 [`crate::perceptual::default_hasher`]。
/// - `cache` 是同一個演算法的雜湊快取：大小與修改時間沒變的檔案沿用快取的結果，
///   分析完成後以這次的結果更新快取（取消時不更新）。由呼叫端負責讀取與儲存。
/// - `cancel` 設為 `true` 後會盡快停止並回傳 [`Error::Cancelled`]。
/// - 讀檔與解碼以 rayon 平行處理；同時處理的張數等於執行緒數。
pub fn analyze(
    root: &Path,
    options: &AnalyzeOptions,
    hasher: &dyn PerceptualHasher,
    cache: Option<&mut HashCache>,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Analysis, Error> {
    let is_cancelled = || cancel.load(Ordering::Relaxed);
    let threshold = options
        .threshold
        .unwrap_or_else(|| hasher.default_threshold());

    progress(Progress::Scanning { found: 0 });
    let scanned = scan(root, &options.scan, |found| {
        progress(Progress::Scanning { found });
        !is_cancelled()
    })?;

    let total = scanned.files.len();
    let done = AtomicUsize::new(0);
    progress(Progress::Hashing { done: 0, total });

    let reusable = cache.as_deref();
    let processed: Vec<Processed> = scanned
        .files
        .into_par_iter()
        .map(|file| {
            if is_cancelled() {
                return Processed::Skipped;
            }
            let processed = match reusable {
                Some(cache) => match cache.lookup(file) {
                    Ok(record) => Processed::Cached(record),
                    Err(file) => process(hasher, file),
                },
                None => process(hasher, file),
            };
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(Progress::Hashing { done, total });
            processed
        })
        .collect();
    if is_cancelled() {
        return Err(Error::Cancelled);
    }

    let mut analysis = Analysis {
        hasher_id: hasher.id(),
        hash_bits: hasher.bits(),
        threshold,
        images: Vec::with_capacity(processed.len()),
        groups: Vec::new(),
        failures: scanned.failures,
        cached: 0,
    };
    for item in processed {
        match item {
            Processed::Image(record, failure) => {
                analysis.images.push(record);
                analysis.failures.extend(failure);
            }
            Processed::Cached(record) => {
                analysis.images.push(record);
                analysis.cached += 1;
            }
            Processed::Unreadable(failure) => analysis.failures.push(failure),
            Processed::Skipped => {}
        }
    }

    progress(Progress::Grouping);
    analysis.groups = find_groups(&analysis.images, threshold);
    if is_cancelled() {
        return Err(Error::Cancelled);
    }

    if let Some(cache) = cache {
        cache.update(root, options.scan.recursive, &analysis.images);
    }
    analysis.failures.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(analysis)
}

enum Processed {
    /// 讀取成功；無法解碼時附上解碼失敗的原因。
    Image(ImageRecord, Option<Failure>),
    /// 沿用雜湊快取的結果。
    Cached(ImageRecord),
    Unreadable(Failure),
    Skipped,
}

/// 讀檔一次，同時算內容雜湊與（可解碼時）感知雜湊、顏色等比對用的特徵。
fn process(hasher: &dyn PerceptualHasher, file: ImageFile) -> Processed {
    let bytes = match std::fs::read(&file.path) {
        Ok(bytes) => bytes,
        Err(err) => {
            return Processed::Unreadable(Failure {
                path: file.path,
                kind: FailureKind::Io(err),
            });
        }
    };

    let content_hash = ContentHash::of(&bytes);
    let (dimensions, features, failure) = match decode(&bytes) {
        Ok(image) => (
            Some((image.width(), image.height())),
            Some(Features::compute(&image, hasher)),
            None,
        ),
        Err(kind) => (
            None,
            None,
            Some(Failure {
                path: file.path.clone(),
                kind,
            }),
        ),
    };

    Processed::Image(
        ImageRecord {
            file,
            dimensions,
            features,
            content_hash,
        },
        failure,
    )
}
