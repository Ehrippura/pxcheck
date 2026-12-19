//! 整體流程：掃描 → 讀檔、解碼、雜湊 → 分組。

use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use rayon::prelude::*;

use crate::error::{Error, Failure, FailureKind};
use crate::group::{Group, find_groups};
use crate::hash::{ContentHash, PerceptualHasher, decode};
use crate::record::ImageRecord;
use crate::scan::{ImageFile, ScanOptions, scan};

/// 預設的相似門檻：64 位元中最多差幾位元算相似。依合成圖片測試校正，見 tests/similarity.rs。
pub const DEFAULT_THRESHOLD: u32 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AnalyzeOptions {
    pub scan: ScanOptions,
    /// 感知雜湊距離不超過此值視為相似（0 ~ 64）。
    pub threshold: u32,
}

impl Default for AnalyzeOptions {
    fn default() -> Self {
        Self {
            scan: ScanOptions::default(),
            threshold: DEFAULT_THRESHOLD,
        }
    }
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
#[derive(Debug, Default)]
pub struct Analysis {
    /// 成功讀取的圖片（含無法解碼、只能以內容比對的），依路徑排序。
    pub images: Vec<ImageRecord>,
    /// 疑似重複的群組，成員以索引指向 `images`。
    pub groups: Vec<Group>,
    /// 無法讀取或解碼的檔案。
    pub failures: Vec<Failure>,
}

/// 分析資料夾中的重複與相似圖片。
///
/// - `cancel` 設為 `true` 後會盡快停止並回傳 [`Error::Cancelled`]。
/// - 讀檔與解碼以 rayon 平行處理；同時處理的張數等於執行緒數。
pub fn analyze(
    root: &Path,
    options: &AnalyzeOptions,
    cancel: &AtomicBool,
    progress: &(dyn Fn(Progress) + Sync),
) -> Result<Analysis, Error> {
    let is_cancelled = || cancel.load(Ordering::Relaxed);

    progress(Progress::Scanning { found: 0 });
    let scanned = scan(root, &options.scan, |found| {
        progress(Progress::Scanning { found });
        !is_cancelled()
    })?;

    let total = scanned.files.len();
    let done = AtomicUsize::new(0);
    progress(Progress::Hashing { done: 0, total });

    let processed: Vec<Processed> = scanned
        .files
        .into_par_iter()
        .map_init(PerceptualHasher::new, |hasher, file| {
            if is_cancelled() {
                return Processed::Skipped;
            }
            let processed = process(hasher, file);
            let done = done.fetch_add(1, Ordering::Relaxed) + 1;
            progress(Progress::Hashing { done, total });
            processed
        })
        .collect();
    if is_cancelled() {
        return Err(Error::Cancelled);
    }

    let mut analysis = Analysis {
        failures: scanned.failures,
        ..Analysis::default()
    };
    for item in processed {
        match item {
            Processed::Image(record, failure) => {
                analysis.images.push(record);
                analysis.failures.extend(failure);
            }
            Processed::Unreadable(failure) => analysis.failures.push(failure),
            Processed::Skipped => {}
        }
    }

    progress(Progress::Grouping);
    analysis.groups = find_groups(&analysis.images, options.threshold);
    if is_cancelled() {
        return Err(Error::Cancelled);
    }

    analysis.failures.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(analysis)
}

enum Processed {
    /// 讀取成功；無法解碼時附上解碼失敗的原因。
    Image(ImageRecord, Option<Failure>),
    Unreadable(Failure),
    Skipped,
}

/// 讀檔一次，同時算內容雜湊與（可解碼時）感知雜湊。
fn process(hasher: &PerceptualHasher, file: ImageFile) -> Processed {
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
    let (dimensions, perceptual_hash, failure) = match decode(&bytes) {
        Ok(image) => (
            Some((image.width(), image.height())),
            Some(hasher.hash(&image)),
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
            perceptual_hash,
            content_hash,
        },
        failure,
    )
}
