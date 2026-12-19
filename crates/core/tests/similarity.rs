//! 以合成圖片驗證完整流程與門檻：
//! 縮放、重新壓 JPEG、調亮度、EXIF 轉向的版本要和原圖同組，不同的圖不能同組。

mod support;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use pxcheck_core::{
    AnalyzeOptions, DEFAULT_THRESHOLD, Error, FailureKind, GroupKind, Progress, analyze,
};

const SEEDS: u64 = 12;

fn write_samples(dir: &Path) {
    for seed in 0..SEEDS {
        for (name, bytes) in support::variant_files(seed) {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}

/// 檔名開頭的 `s{seed}`。
fn seed_of(path: &Path) -> String {
    let name = path.file_name().unwrap().to_string_lossy();
    name.split('_').next().unwrap().to_string()
}

#[test]
fn variants_group_with_their_original_and_nothing_else() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());

    let analysis = analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();

    assert!(analysis.failures.is_empty(), "{:?}", analysis.failures);
    assert_eq!(
        analysis.images.len(),
        (SEEDS as usize) * support::VARIANTS.len()
    );
    assert_eq!(
        analysis.groups.len(),
        SEEDS as usize,
        "每個 seed 應該剛好一組"
    );

    let mut seen = BTreeSet::new();
    for group in &analysis.groups {
        let seeds: BTreeSet<_> = group
            .members
            .iter()
            .map(|member| seed_of(&analysis.images[member.index].file.path))
            .collect();
        assert_eq!(seeds.len(), 1, "不同的圖被分在同一組：{seeds:?}");
        assert_eq!(group.members.len(), support::VARIANTS.len());
        assert_eq!(group.kind, GroupKind::Similar);
        assert!(seen.insert(seeds.into_iter().next().unwrap()));

        // 原圖和完全相同的複本解析度最高、檔案最大之一，建議保留的應是 PNG 原圖或複本
        let keep = &analysis.images[group.keep()].file.path;
        let keep_name = keep.file_name().unwrap().to_string_lossy();
        assert!(
            keep_name.ends_with("_original.png") || keep_name.ends_with("_copy.png"),
            "建議保留：{keep_name}"
        );
        let identical = group.members.iter().filter(|m| m.identical_to_keep).count();
        assert_eq!(identical, 2, "原圖與複本應標示為完全相同");
    }
}

#[test]
fn threshold_separates_variants_from_other_images() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());
    let analysis = analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();

    let hashes: Vec<_> = analysis
        .images
        .iter()
        .map(|image| (seed_of(&image.file.path), image.perceptual_hash.unwrap()))
        .collect();

    let mut same_max = 0;
    let mut different_min = u32::MAX;
    for (i, (seed_a, hash_a)) in hashes.iter().enumerate() {
        for (seed_b, hash_b) in &hashes[i + 1..] {
            let distance = hash_a.distance(*hash_b);
            if seed_a == seed_b {
                same_max = same_max.max(distance);
            } else {
                different_min = different_min.min(distance);
            }
        }
    }

    eprintln!(
        "同一張圖的變形之間最大距離 = {same_max}，不同圖之間最小距離 = {different_min}，門檻 = {DEFAULT_THRESHOLD}"
    );
    for variant in support::VARIANTS {
        let max = analysis
            .images
            .iter()
            .filter(|image| {
                image
                    .file
                    .path
                    .to_string_lossy()
                    .contains(&format!("_{variant}."))
            })
            .map(|image| {
                let original = analysis
                    .images
                    .iter()
                    .find(|other| {
                        seed_of(&other.file.path) == seed_of(&image.file.path)
                            && other.file.path.to_string_lossy().contains("_original.")
                    })
                    .unwrap();
                original
                    .perceptual_hash
                    .unwrap()
                    .distance(image.perceptual_hash.unwrap())
            })
            .max()
            .unwrap();
        eprintln!("  {variant}：與原圖最大距離 {max}");
    }
    assert!(same_max <= DEFAULT_THRESHOLD);
    assert!(different_min > DEFAULT_THRESHOLD);
}

#[test]
fn exif_orientation_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in support::variant_files(0) {
        std::fs::write(dir.path().join(name), bytes).unwrap();
    }
    let analysis = analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();

    let rotated = analysis
        .images
        .iter()
        .find(|image| image.file.path.ends_with("s0_rotated_exif.jpg"))
        .unwrap();
    // 檔案中存的是 480×640，轉正後應為 640×480
    assert_eq!(rotated.dimensions, Some((640, 480)));
}

#[test]
fn broken_files_are_reported_and_identical_ones_still_group() {
    let dir = tempfile::tempdir().unwrap();
    std::fs::write(dir.path().join("壞掉.jpg"), b"not really a jpeg").unwrap();
    std::fs::write(dir.path().join("壞掉 - 複製.jpg"), b"not really a jpeg").unwrap();
    std::fs::write(
        dir.path().join("正常.png"),
        support::png_bytes(&support::base_image(1, 64, 64)),
    )
    .unwrap();

    let analysis = analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();

    assert_eq!(analysis.images.len(), 3);
    assert_eq!(analysis.failures.len(), 2);
    assert!(
        analysis
            .failures
            .iter()
            .all(|failure| matches!(failure.kind, FailureKind::Unsupported(_)))
    );
    assert_eq!(analysis.groups.len(), 1);
    assert_eq!(analysis.groups[0].kind, GroupKind::Identical);
}

#[test]
fn reports_progress_and_can_cancel() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());

    let events = Mutex::new(Vec::new());
    analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        &AtomicBool::new(false),
        &|progress| events.lock().unwrap().push(progress),
    )
    .unwrap();
    let events = events.into_inner().unwrap();
    let total = (SEEDS as usize) * support::VARIANTS.len();
    assert!(events.contains(&Progress::Scanning { found: total }));
    assert!(events.contains(&Progress::Hashing { done: total, total }));
    assert_eq!(events.last(), Some(&Progress::Grouping));

    let err = analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        &AtomicBool::new(true),
        &|_| {},
    )
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled));
}
