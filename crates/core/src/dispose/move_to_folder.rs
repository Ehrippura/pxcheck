//! 移到指定的資料夾，以及從該資料夾搬回原處。

use std::ffi::OsString;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use super::{Disposer, Moved, RestoreError};

/// 移到指定的資料夾，保留相對於分析資料夾的子資料夾結構，
/// 例如 `照片\2024\a.jpg` 移到 `照片\_duplicates\2024\a.jpg`。
///
/// 目的地已有同名檔案時在檔名後加上編號（`a (2).jpg`），不覆蓋。
/// 跨磁碟時先複製再刪除原檔。放回原處後，目的地中因此變空的資料夾會一併移除。
///
/// 目的地在分析資料夾之中時，分析時要略過它（見 [`crate::ScanOptions::exclude`]），
/// 否則移過去的檔案下次又會被找到。
pub struct MoveToFolder {
    root: PathBuf,
    target: PathBuf,
}

impl MoveToFolder {
    /// `root` 是分析的資料夾，`target` 是要移到的資料夾。
    pub fn new(root: impl Into<PathBuf>, target: impl Into<PathBuf>) -> Self {
        Self {
            root: root.into(),
            target: target.into(),
        }
    }

    /// 檔案要移到的位置。不在分析資料夾之下的檔案直接放在目的地資料夾中。
    fn destination(&self, path: &Path) -> PathBuf {
        let relative = match path.strip_prefix(&self.root) {
            Ok(relative) if relative.file_name().is_some() => relative.to_path_buf(),
            _ => PathBuf::from(path.file_name().unwrap_or(path.as_os_str())),
        };
        unused_path(self.target.join(relative))
    }
}

impl Disposer for MoveToFolder {
    fn id(&self) -> &'static str {
        "move-to-folder"
    }

    fn dispose(&self, path: &Path) -> Result<Option<PathBuf>, String> {
        let destination = self.destination(path);
        if let Some(parent) = destination.parent() {
            fs::create_dir_all(parent).map_err(|err| err.to_string())?;
        }
        move_file(path, &destination).map_err(|err| err.to_string())?;
        Ok(Some(destination))
    }

    fn restore(&self, moved: &[Moved]) -> Vec<Result<(), RestoreError>> {
        moved
            .iter()
            .map(|file| {
                let original = &file.file.path;
                if original.exists() {
                    return Err(RestoreError::Occupied);
                }
                let Some(destination) = file.destination.as_ref().filter(|path| path.is_file())
                else {
                    return Err(RestoreError::Missing);
                };
                if let Some(parent) = original.parent() {
                    fs::create_dir_all(parent)
                        .map_err(|err| RestoreError::Failed(err.to_string()))?;
                }
                move_file(destination, original)
                    .map_err(|err| RestoreError::Failed(err.to_string()))?;
                self.remove_empty_dirs(destination.parent());
                Ok(())
            })
            .collect()
    }
}

impl MoveToFolder {
    /// 從 `dir` 往上移除空的資料夾，直到目的地資料夾（含）為止。
    /// `remove_dir` 只會移除空資料夾，遇到還有東西的就停。
    fn remove_empty_dirs(&self, mut dir: Option<&Path>) {
        while let Some(current) = dir {
            if !current.starts_with(&self.target) || fs::remove_dir(current).is_err() {
                break;
            }
            dir = current.parent();
        }
    }
}

/// 移動檔案：先試著改名；跨磁碟時複製後刪除原檔，刪除失敗時移除複本。
fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    match fs::rename(from, to) {
        Err(err) if err.kind() == io::ErrorKind::CrossesDevices => {
            fs::copy(from, to)?;
            if let Err(err) = fs::remove_file(from) {
                let _ = fs::remove_file(to);
                return Err(err);
            }
            Ok(())
        }
        result => result,
    }
}

/// `path` 已存在時改用 `名稱 (2).副檔名`、`名稱 (3).副檔名`…中第一個不存在的。
fn unused_path(path: PathBuf) -> PathBuf {
    if !path.exists() {
        return path;
    }
    let stem = path.file_stem().unwrap_or_default().to_os_string();
    let extension = path.extension().map(|extension| extension.to_os_string());
    (2..)
        .map(|number| {
            let mut name = OsString::from(&stem);
            name.push(format!(" ({number})"));
            if let Some(extension) = &extension {
                name.push(".");
                name.push(extension);
            }
            path.with_file_name(name)
        })
        .find(|candidate| !candidate.exists())
        .expect("some numbered name is unused")
}

#[cfg(test)]
mod tests {
    use std::time::SystemTime;

    use super::*;
    use crate::scan::ImageFile;

    fn write(path: &Path, contents: &[u8]) -> ImageFile {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, contents).unwrap();
        ImageFile {
            path: path.to_path_buf(),
            size: contents.len() as u64,
            modified: fs::metadata(path).unwrap().modified().ok(),
        }
    }

    #[test]
    fn keeps_subfolders_and_never_overwrites() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("照片");
        let target = root.join("_duplicates");
        let disposer = MoveToFolder::new(&root, &target);

        let nested = write(&root.join("2024").join("a.jpg"), b"nested");
        let moved = disposer.dispose(&nested.path).unwrap().unwrap();
        assert_eq!(moved, target.join("2024").join("a.jpg"));
        assert!(!nested.path.exists());
        assert_eq!(fs::read(&moved).unwrap(), b"nested");

        // 同一個位置再移一次同名檔案：加上編號
        let again = write(&root.join("2024").join("a.jpg"), b"again");
        let second = disposer.dispose(&again.path).unwrap().unwrap();
        assert_eq!(second, target.join("2024").join("a (2).jpg"));
        assert_eq!(fs::read(&moved).unwrap(), b"nested");

        let outside = write(&dir.path().join("外面.png"), b"outside");
        let third = disposer.dispose(&outside.path).unwrap().unwrap();
        assert_eq!(third, target.join("外面.png"));
    }

    #[test]
    fn restores_to_the_original_place_unless_occupied() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().join("照片");
        let disposer = MoveToFolder::new(&root, root.join("_duplicates"));

        let a = write(&root.join("sub").join("a.jpg"), b"a");
        let b = write(&root.join("b.jpg"), b"b");
        let c = write(&root.join("c.jpg"), b"c");
        let moved: Vec<Moved> = [&a, &b, &c]
            .into_iter()
            .map(|file| Moved {
                file: file.clone(),
                destination: disposer.dispose(&file.path).unwrap(),
                at: SystemTime::now(),
            })
            .collect();
        // 移走後原本的子資料夾被刪掉、原位置又出現同名檔案、移走的檔案不見了
        fs::remove_dir(root.join("sub")).unwrap();
        fs::write(&b.path, b"new b").unwrap();
        fs::remove_file(moved[2].destination.as_ref().unwrap()).unwrap();

        let results = disposer.restore(&moved);
        assert!(results[0].is_ok());
        assert_eq!(fs::read(&a.path).unwrap(), b"a");
        assert!(matches!(results[1], Err(RestoreError::Occupied)));
        assert_eq!(fs::read(&b.path).unwrap(), b"new b");
        assert!(matches!(results[2], Err(RestoreError::Missing)));

        // 放回 a 後空掉的子資料夾被移除；b 還在，目的地資料夾保留
        let target = root.join("_duplicates");
        assert!(!target.join("sub").exists());
        assert!(target.join("b.jpg").exists());

        // 全部放回後目的地資料夾也被移除
        fs::remove_file(&b.path).unwrap();
        assert!(disposer.restore(&moved[1..2])[0].is_ok());
        assert!(!target.exists());
        assert!(root.exists());
    }
}
