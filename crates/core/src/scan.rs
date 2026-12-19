//! 走訪資料夾，找出支援的圖片檔。

use std::io;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use walkdir::WalkDir;

use crate::error::{Error, Failure, FailureKind};
use crate::formats::is_supported_image;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScanOptions {
    /// 是否包含子資料夾。
    pub recursive: bool,
}

impl Default for ScanOptions {
    fn default() -> Self {
        Self { recursive: true }
    }
}

/// 掃描到的圖片檔（尚未讀取內容）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageFile {
    pub path: PathBuf,
    /// 檔案大小（bytes）。
    pub size: u64,
    pub modified: Option<SystemTime>,
}

#[derive(Debug, Default)]
pub struct ScanResult {
    /// 依路徑排序的圖片檔。
    pub files: Vec<ImageFile>,
    /// 無法讀取的子資料夾或檔案。
    pub failures: Vec<Failure>,
}

/// 掃描資料夾。
///
/// `on_found` 在每找到一張圖片時以目前數量呼叫；回傳 `false` 會取消掃描。
/// 不跟隨符號連結。
pub fn scan(
    root: &Path,
    options: &ScanOptions,
    mut on_found: impl FnMut(usize) -> bool,
) -> Result<ScanResult, Error> {
    // 先確認根資料夾可讀，讓「資料夾不存在、沒有權限」成為整體錯誤，而不是單一檔案的失敗
    std::fs::read_dir(root).map_err(|source| Error::Root {
        path: root.to_path_buf(),
        source,
    })?;

    let max_depth = if options.recursive { usize::MAX } else { 1 };
    let walker = WalkDir::new(root).max_depth(max_depth).sort_by_file_name();

    let mut result = ScanResult::default();
    for entry in walker {
        let entry = match entry {
            Ok(entry) => entry,
            Err(err) => {
                let path = err.path().unwrap_or(root).to_path_buf();
                let error = err
                    .into_io_error()
                    .unwrap_or_else(|| io::Error::other("filesystem loop"));
                result.failures.push(Failure {
                    path,
                    kind: FailureKind::Io(error),
                });
                continue;
            }
        };

        if !entry.file_type().is_file() || !is_supported_image(entry.path()) {
            continue;
        }

        match entry.metadata() {
            Ok(metadata) => {
                result.files.push(ImageFile {
                    path: entry.into_path(),
                    size: metadata.len(),
                    modified: metadata.modified().ok(),
                });
                if !on_found(result.files.len()) {
                    return Err(Error::Cancelled);
                }
            }
            Err(err) => {
                let error = err
                    .into_io_error()
                    .unwrap_or_else(|| io::Error::other("metadata unavailable"));
                result.failures.push(Failure {
                    path: entry.into_path(),
                    kind: FailureKind::Io(error),
                });
            }
        }
    }

    Ok(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn touch(path: &Path, bytes: &[u8]) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }

    fn names(result: &ScanResult, root: &Path) -> Vec<String> {
        result
            .files
            .iter()
            .map(|file| {
                file.path
                    .strip_prefix(root)
                    .unwrap()
                    .to_string_lossy()
                    .replace('\\', "/")
            })
            .collect()
    }

    fn sample_tree() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("二.PNG"), b"12");
        touch(&root.join("一.jpg"), b"1");
        touch(&root.join("說明.txt"), b"x");
        touch(&root.join("子資料夾/三.jpg"), b"123");
        touch(&root.join("子資料夾/更深/四.webp"), b"1234");
        dir
    }

    #[test]
    fn recursive_scan_finds_nested_images_sorted() {
        let dir = sample_tree();
        let result = scan(dir.path(), &ScanOptions { recursive: true }, |_| true).unwrap();
        assert_eq!(
            names(&result, dir.path()),
            [
                "一.jpg",
                "二.PNG",
                "子資料夾/三.jpg",
                "子資料夾/更深/四.webp"
            ]
        );
        assert!(result.failures.is_empty());
        assert_eq!(result.files[2].size, 3);
        assert!(result.files[0].modified.is_some());
    }

    #[test]
    fn top_level_scan_skips_subfolders() {
        let dir = sample_tree();
        let result = scan(dir.path(), &ScanOptions { recursive: false }, |_| true).unwrap();
        assert_eq!(names(&result, dir.path()), ["一.jpg", "二.PNG"]);
    }

    #[test]
    fn missing_root_is_an_error() {
        let dir = tempfile::tempdir().unwrap();
        let missing = dir.path().join("不存在");
        let err = scan(&missing, &ScanOptions::default(), |_| true).unwrap_err();
        assert!(matches!(err, Error::Root { .. }));
    }

    #[test]
    fn callback_can_cancel() {
        let dir = sample_tree();
        let err = scan(dir.path(), &ScanOptions::default(), |found| found < 2).unwrap_err();
        assert!(matches!(err, Error::Cancelled));
    }
}
