//! 雜湊快取的完整流程：第二次分析沿用快取，結果和沒有快取時相同；檔案改變後重新讀取。

mod support;

use std::path::Path;
use std::sync::atomic::AtomicBool;

use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{Analysis, AnalyzeOptions, HashCache, analyze};

const SEEDS: u64 = 3;

fn run(dir: &Path, hasher: &dyn PerceptualHasher, cache: Option<&mut HashCache>) -> Analysis {
    analyze(
        dir,
        &AnalyzeOptions::default(),
        hasher,
        cache,
        &AtomicBool::new(false),
        &|_| {},
    )
    .unwrap()
}

/// 各組成員的檔名與距離，用來比較兩次分析的結果。
fn summary(analysis: &Analysis) -> Vec<Vec<(String, Option<u32>)>> {
    analysis
        .groups
        .iter()
        .map(|group| {
            group
                .members
                .iter()
                .map(|member| {
                    let path = &analysis.images[member.index].file.path;
                    let name = path.file_name().unwrap().to_string_lossy().into_owned();
                    (name, member.distance)
                })
                .collect()
        })
        .collect()
}

#[test]
fn second_analysis_reuses_the_cache_and_finds_the_same_groups() {
    let dir = tempfile::tempdir().unwrap();
    for seed in 0..SEEDS {
        for (name, bytes) in support::variant_files(seed) {
            std::fs::write(dir.path().join(name), bytes).unwrap();
        }
    }
    let cache_dir = tempfile::tempdir().unwrap();
    let cache_path = cache_dir.path().join("phash.bin");
    let hasher = perceptual::default_hasher();

    let uncached = run(dir.path(), hasher.as_ref(), None);
    assert_eq!(uncached.cached, 0);

    let mut cache = HashCache::load(&cache_path, hasher.as_ref()).unwrap();
    let first = run(dir.path(), hasher.as_ref(), Some(&mut cache));
    assert_eq!(first.cached, 0);
    assert_eq!(cache.len(), first.images.len());
    cache.save(&cache_path).unwrap();

    let mut cache = HashCache::load(&cache_path, hasher.as_ref()).unwrap();
    let second = run(dir.path(), hasher.as_ref(), Some(&mut cache));
    assert_eq!(second.cached, second.images.len());
    assert_eq!(summary(&second), summary(&uncached));
    for (a, b) in second.images.iter().zip(&uncached.images) {
        assert_eq!(a.file, b.file);
        assert_eq!(a.content_hash, b.content_hash);
        assert_eq!(a.perceptual_hash, b.perceptual_hash);
        assert_eq!(a.dimensions, b.dimensions);
    }

    // 換掉一個檔案的內容（大小不同），這個檔案要重新讀取
    let target = dir.path().join("s0_half.png");
    let replacement = std::fs::read(dir.path().join("s1_original.png")).unwrap();
    assert_ne!(
        replacement.len() as u64,
        std::fs::metadata(&target).unwrap().len()
    );
    std::fs::write(&target, &replacement).unwrap();
    // 刪掉一個檔案，快取也要忘記它
    std::fs::remove_file(dir.path().join("s2_copy.png")).unwrap();

    let third = run(dir.path(), hasher.as_ref(), Some(&mut cache));
    assert_eq!(third.cached, third.images.len() - 1);
    assert_eq!(cache.len(), third.images.len());
    let replaced = third
        .images
        .iter()
        .find(|image| image.file.path == target)
        .unwrap();
    let original = third
        .images
        .iter()
        .find(|image| image.file.path.ends_with("s1_original.png"))
        .unwrap();
    assert_eq!(replaced.content_hash, original.content_hash);
}
