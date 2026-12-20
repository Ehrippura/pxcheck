//! 產生手動測試用的範例資料夾：`cargo run -p pxcheck-core --example make_samples -- <資料夾> [組數]`
//!
//! 每組包含原圖與複本、縮小、重新壓 JPEG、調亮、EXIF 轉向、旋轉、鏡像等版本，
//! 以及構圖相同但不該同組的換配色、灰階版本（與 tests/similarity.rs 相同）。

#[path = "../tests/support/mod.rs"]
mod support;

use std::path::PathBuf;

fn main() {
    let mut args = std::env::args_os().skip(1);
    let Some(dir) = args.next().map(PathBuf::from) else {
        eprintln!("用法：make_samples <資料夾> [組數]");
        std::process::exit(2);
    };
    let sets: u64 = args
        .next()
        .and_then(|value| value.to_str()?.parse().ok())
        .unwrap_or(3);

    std::fs::create_dir_all(&dir).expect("無法建立資料夾");
    for seed in 0..sets {
        for (name, bytes) in support::variant_files(seed) {
            std::fs::write(dir.join(name), bytes).expect("無法寫入檔案");
        }
    }
    println!(
        "已在 {} 產生 {} 組、共 {} 張圖片",
        dir.display(),
        sets,
        sets as usize * (support::VARIANTS.len() + support::DISTINCT.len())
    );
}
