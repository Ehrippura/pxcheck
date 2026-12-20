//! 以合成圖片驗證完整流程與門檻：
//! 縮放、重新壓 JPEG、調亮度、EXIF 轉向、旋轉、鏡像的版本要和原圖同組；
//! 不同的圖，以及構圖相同但換了配色、變成灰階的版本不能同組。
//!
//! 分組與門檻的測試會對 [`perceptual::builtin`] 的每個演算法各跑一次；
//! 新增演算法後執行 `cargo test -p pxcheck-core --test similarity -- --nocapture`
//! 可看到各變形的距離，用來設定該演算法的 `default_threshold`。

mod support;

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Mutex;
use std::sync::atomic::AtomicBool;

use pxcheck_core::features::transformed_threshold;
use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{
    Analysis, AnalyzeOptions, Error, FailureKind, Features, GroupKind, Progress, analyze, color,
};

const SEEDS: u64 = 12;
const FILES_PER_SEED: usize = support::VARIANTS.len() + support::DISTINCT.len();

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

/// 檔名中 seed 之後、副檔名之前的變形名稱。
fn variant_of(path: &Path) -> String {
    let stem = path.file_stem().unwrap().to_string_lossy();
    stem.split_once('_').unwrap().1.to_string()
}

fn is_distinct(path: &Path) -> bool {
    support::DISTINCT.contains(&variant_of(path).as_str())
}

/// 某個 seed 的某個變形的特徵。
fn features_of<'a>(analysis: &'a Analysis, seed: u64, variant: &str) -> &'a Features {
    analysis
        .images
        .iter()
        .find(|image| {
            seed_of(&image.file.path) == format!("s{seed}")
                && variant_of(&image.file.path) == variant
        })
        .and_then(|image| image.features.as_ref())
        .unwrap()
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
        assert_eq!(analysis.images.len(), (SEEDS as usize) * FILES_PER_SEED);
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
            let distinct: Vec<_> = group
                .members
                .iter()
                .map(|member| &analysis.images[member.index].file.path)
                .filter(|path| is_distinct(path))
                .collect();
            assert!(
                distinct.is_empty(),
                "{id}：換配色的版本被分進來：{distinct:?}"
            );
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

        // 同一張圖的變形之間取最接近的方向（含旋轉、翻轉）。不同圖之間分別看原方向
        // （校正預設門檻用）與最接近的方向（只供參考：平滑的合成圖片翻轉後可能和別的圖很像，
        // 實際分組時還要看顏色，見上一個測試）。
        let features: Vec<_> = analysis
            .images
            .iter()
            .map(|image| {
                (
                    seed_of(&image.file.path),
                    is_distinct(&image.file.path),
                    image.features.as_ref().unwrap(),
                )
            })
            .collect();

        let mut same_max = 0;
        let mut different_min = u32::MAX;
        let mut different_min_any_direction = u32::MAX;
        for (i, (seed_a, distinct_a, a)) in features.iter().enumerate() {
            for (seed_b, distinct_b, b) in &features[i + 1..] {
                if seed_a != seed_b {
                    different_min = different_min.min(a.hash.distance(&b.hash));
                    different_min_any_direction =
                        different_min_any_direction.min(a.closest(b, 0).0);
                } else if !distinct_a && !distinct_b {
                    same_max = same_max.max(a.closest(b, threshold).0);
                }
            }
        }

        eprintln!(
            "[{id}，{} 位元] 同一張圖的變形之間最大距離 = {same_max}，不同圖之間最小距離 = {different_min}\
             （含旋轉、翻轉 {different_min_any_direction}），門檻 = {threshold}",
            hasher.bits()
        );
        for variant in support::VARIANTS.iter().chain(support::DISTINCT) {
            let (distance, colors) = max_distance_to_original(&analysis, variant);
            eprintln!("  {variant}：與原圖最大距離 {distance}，顏色差異最大 {colors}");
        }
        assert!(same_max <= threshold, "{id}：門檻太小");
        assert!(different_min > threshold, "{id}：門檻太大");
        for variant in ["rotated", "mirrored"] {
            let (distance, _) = max_distance_to_original(&analysis, variant);
            assert!(
                distance <= transformed_threshold(threshold),
                "{id}：{variant} 的距離 {distance} 超過旋轉、翻轉的門檻"
            );
        }
        assert!(
            different_min_any_direction > transformed_threshold(threshold),
            "{id}：旋轉、翻轉後與別的圖太像"
        );
    }
}

/// 顏色門檻：同一張圖的變形與原圖的顏色差異都不超過門檻，換配色與灰階的版本都超過。
/// 換配色的版本感知雜湊多半很接近原圖，只能靠顏色區分。
#[test]
fn color_threshold_separates_recolored_versions() {
    let dir = tempfile::tempdir().unwrap();
    write_samples(dir.path());
    let analysis = run(dir.path(), perceptual::default_hasher().as_ref());

    let color_distance = |seed: u64, variant: &str| {
        features_of(&analysis, seed, "original")
            .colors
            .distance(&features_of(&analysis, seed, variant).colors)
    };
    let variants_max = (0..SEEDS)
        .flat_map(|seed| {
            support::VARIANTS
                .iter()
                .map(move |&variant| (seed, variant))
        })
        .map(|(seed, variant)| color_distance(seed, variant))
        .max()
        .unwrap();
    let distinct_min = (0..SEEDS)
        .flat_map(|seed| {
            support::DISTINCT
                .iter()
                .map(move |&variant| (seed, variant))
        })
        .map(|(seed, variant)| color_distance(seed, variant))
        .min()
        .unwrap();
    let recolored_close = (0..SEEDS)
        .filter(|&seed| {
            let original = features_of(&analysis, seed, "original");
            let recolored = features_of(&analysis, seed, "recolored");
            original.closest(recolored, analysis.threshold).0 <= analysis.threshold
        })
        .count();
    eprintln!(
        "顏色差異：變形最大 {variants_max}，換配色與灰階最小 {distinct_min}，門檻 {}；\
         換配色的版本中有 {recolored_close} / {SEEDS} 張的感知雜湊在門檻內",
        color::THRESHOLD
    );
    assert!(variants_max <= color::THRESHOLD, "顏色門檻太小");
    assert!(distinct_min > color::THRESHOLD, "顏色門檻太大");
    assert!(
        recolored_close > 0,
        "換配色的版本應該有感知雜湊接近原圖的，否則測不到顏色"
    );
}

/// 每個 seed 中，指定變形與原圖的（感知雜湊距離，顏色差異）各自的最大值。
fn max_distance_to_original(analysis: &Analysis, variant: &str) -> (u32, u32) {
    (0..SEEDS)
        .map(|seed| {
            let original = features_of(analysis, seed, "original");
            let other = features_of(analysis, seed, variant);
            (
                original.closest(other, analysis.threshold).0,
                original.colors.distance(&other.colors),
            )
        })
        .fold((0, 0), |(a, b), (c, d)| (a.max(c), b.max(d)))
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
    // 門檻 0 時只有雜湊完全相同的才同組，同組的張數比預設門檻時少
    let grouped: usize = analysis
        .groups
        .iter()
        .map(|group| group.members.len())
        .sum();
    assert!(
        grouped >= 2 * SEEDS as usize,
        "原圖與完全相同的複本一定同組"
    );
    assert!(grouped < SEEDS as usize * support::VARIANTS.len());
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
    let total = (SEEDS as usize) * FILES_PER_SEED;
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
