//! 以合成圖片驗證完整流程與門檻：
//! 縮放、重新壓 JPEG、調亮度、EXIF 轉向的版本要和原圖同組，不同的圖不能同組。
//!
//! 分組與門檻的測試會對 [`perceptual::builtin`] 的每個演算法各跑一次；
//! 新增演算法後執行 `cargo test -p pxcheck-core --test similarity -- --nocapture`
//! 可看到各變形的距離，用來設定該演算法的 `default_threshold`。

mod support;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{Analysis, AnalyzeOptions, Error, FailureKind, GroupKind, Progress, analyze};

const SEEDS: u64 = 12;

fn write_samples(dir: &Path) {
    for seed in 0..SEEDS {
        for (name, bytes) in support::variant_files(seed) {
            std::fs::write(dir.join(name), bytes).unwrap();
        }
    }
}

fn run(dir: &Path, hasher: &dyn PerceptualHasher) -> Analysis {
    analyze(
        dir,
        &AnalyzeOptions::default(),
        hasher,
        None,
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap()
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

    for hasher in perceptual::builtin() {
        let id = hasher.id();
        let analysis = run(dir.path(), hasher.as_ref());

        assert_eq!(analysis.hasher_id, id);
        assert_eq!(analysis.threshold, hasher.default_threshold());
        assert!(
            analysis.failures.is_empty(),
            "{id}：{:?}",
            analysis.failures
        );
        assert_eq!(
            analysis.images.len(),
            (SEEDS as usize) * support::VARIANTS.len()
        );
        assert_eq!(
            analysis.groups.len(),
            SEEDS as usize,
            "{id}：每個 seed 應該剛好一組"
        );

        let mut seen = BTreeSet::new();
        for group in &analysis.groups {
            let seeds: BTreeSet<_> = group
                .members
                .iter()
                .map(|member| seed_of(&analysis.images[member.index].file.path))
                .collect();
            assert_eq!(seeds.len(), 1, "{id}：不同的圖被分在同一組：{seeds:?}");
            assert_eq!(group.members.len(), support::VARIANTS.len(), "{id}");
            assert_eq!(group.kind, GroupKind::Similar);
            assert!(seen.insert(seeds.into_iter().next().unwrap()));

            // 原圖和完全相同的複本解析度最高、檔案最大之一，建議保留的應是 PNG 原圖或複本
            let keep = &analysis.images[group.keep()].file.path;
            let keep_name = keep.file_name().unwrap().to_string_lossy();
            assert!(
                keep_name.ends_with("_original.png") || keep_name.ends_with("_copy.png"),
                "{id}：建議保留 {keep_name}"
            );
            let identical = group.members.iter().filter(|m| m.identical_to_keep).count();
            assert_eq!(identical, 2, "{id}：原圖與複本應標示為完全相同");
        }
    }
}

#[test]
fn threshold_separates_variants_from_other_images() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());

    for hasher in perceptual::builtin() {
        let id = hasher.id();
        let threshold = hasher.default_threshold();
        let analysis = run(dir.path(), hasher.as_ref());

        let hashes: Vec<_> = analysis
            .images
            .iter()
            .map(|image| {
                (
                    seed_of(&image.file.path),
                    image.perceptual_hash.as_ref().unwrap(),
                )
            })
            .collect();

        let mut same_max = 0;
        let mut different_min = u32::MAX;
        for (i, (seed_a, hash_a)) in hashes.iter().enumerate() {
            for (seed_b, hash_b) in &hashes[i + 1..] {
                let distance = hash_a.distance(hash_b);
                if seed_a == seed_b {
                    same_max = same_max.max(distance);
                } else {
                    different_min = different_min.min(distance);
                }
            }
        }

        eprintln!(
            "[{id}，{} 位元] 同一張圖的變形之間最大距離 = {same_max}，不同圖之間最小距離 = {different_min}，門檻 = {threshold}",
            hasher.bits()
        );
        for variant in support::VARIANTS {
            eprintln!(
                "  {variant}：與原圖最大距離 {}",
                max_distance_to_original(&analysis, variant)
            );
        }
        assert!(same_max <= threshold, "{id}：門檻太小");
        assert!(different_min > threshold, "{id}：門檻太大");
    }
}

/// 每個 seed 中，指定變形與原圖的距離的最大值。
fn max_distance_to_original(analysis: &Analysis, variant: &str) -> u32 {
    let hash_of = |seed: &str, variant: &str| {
        analysis
            .images
            .iter()
            .find(|image| {
                let path = image.file.path.to_string_lossy();
                seed_of(&image.file.path) == seed && path.contains(&format!("_{variant}."))
            })
            .and_then(|image| image.perceptual_hash.as_ref())
            .unwrap()
    };
    (0..SEEDS)
        .map(|seed| {
            let seed = format!("s{seed}");
            hash_of(&seed, "original").distance(hash_of(&seed, variant))
        })
        .max()
        .unwrap()
}

#[test]
fn exif_orientation_is_applied() {
    let dir = tempfile::tempdir().unwrap();
    for (name, bytes) in support::variant_files(0) {
        std::fs::write(dir.path().join(name), bytes).unwrap();
    }
    let analysis = run(dir.path(), perceptual::default_hasher().as_ref());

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

    let analysis = run(dir.path(), perceptual::default_hasher().as_ref());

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
fn explicit_threshold_overrides_hasher_default() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());
    let hasher = perceptual::default_hasher();

    let options = AnalyzeOptions {
        threshold: Some(0),
        ..AnalyzeOptions::default()
    };
    let analysis = analyze(
        dir.path(),
        &options,
        hasher.as_ref(),
        None,
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap();
    assert_eq!(analysis.threshold, 0);
    // 門檻 0 時，每組至少有原圖與完全相同的複本，變形大多不會同組
    for group in &analysis.groups {
        assert!(group.members.len() < support::VARIANTS.len());
    }
}

#[test]
fn reports_progress_and_can_cancel() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());
    let hasher = perceptual::default_hasher();

    let events = Mutex::new(Vec::new());
    analyze(
        dir.path(),
        &AnalyzeOptions::default(),
        hasher.as_ref(),
        None,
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
        hasher.as_ref(),
        None,
        &AtomicBool::new(true),
        &|_| {},
    )
    .unwrap_err();
    assert!(matches!(err, Error::Cancelled));
}
