//! 一次分析的結果，以及換門檻後的重新分組、換排序、移走檔案後的更新。

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use pxcheck_core::{Analysis, Failure, Group, GroupOrder, ImageRecord, sort_groups};

pub struct ScanResults {
    /// 分析的資料夾，顯示路徑時以此為起點。
    root: PathBuf,
    /// 以 `Arc` 保存，重新分組時可以直接交給背景執行緒。
    images: Arc<Vec<ImageRecord>>,
    groups: Vec<Group>,
    failures: Vec<Failure>,
    hash_bits: u32,
    threshold: u32,
    order: GroupOrder,
}

impl ScanResults {
    pub fn new(root: PathBuf, analysis: Analysis, order: GroupOrder) -> Self {
        let mut results = Self {
            root,
            images: Arc::new(analysis.images),
            groups: Vec::new(),
            failures: analysis.failures,
            hash_bits: analysis.hash_bits,
            threshold: analysis.threshold,
            order,
        };
        results.set_groups(analysis.groups, analysis.threshold);
        results
    }

    pub fn images(&self) -> &Arc<Vec<ImageRecord>> {
        &self.images
    }

    pub fn image(&self, index: usize) -> &ImageRecord {
        &self.images[index]
    }

    pub fn groups(&self) -> &[Group] {
        &self.groups
    }

    pub fn group(&self, index: usize) -> Option<&Group> {
        self.groups.get(index)
    }

    pub fn failures(&self) -> &[Failure] {
        &self.failures
    }

    pub fn threshold(&self) -> u32 {
        self.threshold
    }

    /// 換成以新門檻算出的群組，依目前的排序方式排列。
    pub fn set_groups(&mut self, mut groups: Vec<Group>, threshold: u32) {
        sort_groups(&self.images, &mut groups, self.order);
        self.groups = groups;
        self.threshold = threshold;
    }

    /// 換排序方式。
    pub fn set_order(&mut self, order: GroupOrder) {
        self.order = order;
        sort_groups(&self.images, &mut self.groups, order);
    }

    /// 移走部分檔案後，換成剩下的圖片與重新分組的結果。
    pub fn remove_files(
        &mut self,
        removed: &HashSet<PathBuf>,
        images: Vec<ImageRecord>,
        groups: Vec<Group>,
        threshold: u32,
    ) {
        self.images = Arc::new(images);
        self.set_groups(groups, threshold);
        self.failures
            .retain(|failure| !removed.contains(&failure.path));
    }

    /// 包含指定圖片的群組。
    pub fn group_containing(&self, image: usize) -> Option<usize> {
        self.groups
            .iter()
            .position(|group| group.members.iter().any(|member| member.index == image))
    }

    /// 包含指定檔案的群組。
    pub fn group_containing_path(&self, path: &Path) -> Option<usize> {
        let image = self
            .images
            .iter()
            .position(|image| image.file.path == path)?;
        self.group_containing(image)
    }

    /// 群組成員的檔案路徑，依成員順序（建議保留的在前）。
    pub fn member_paths(&self, group: &Group) -> Vec<PathBuf> {
        group
            .members
            .iter()
            .map(|member| self.images[member.index].file.path.clone())
            .collect()
    }

    /// 距離換算成相似度（0.0 ~ 1.0）。
    pub fn similarity(&self, distance: u32) -> f32 {
        pxcheck_core::similarity(distance, self.hash_bits)
    }

    /// 相對於分析資料夾的路徑；不在其下時原樣回傳。
    pub fn relative<'a>(&self, path: &'a Path) -> &'a Path {
        path.strip_prefix(&self.root).unwrap_or(path)
    }

    /// 檔案所在的資料夾，以分析資料夾的名稱開頭，例如 `照片\2024`。
    pub fn folder_label(&self, path: &Path) -> String {
        let parent = self.relative(path).parent().unwrap_or(Path::new(""));
        let label = match self.root.file_name() {
            Some(root_name) if path.starts_with(&self.root) => {
                let mut label = PathBuf::from(root_name);
                // 空路徑也會 join 出結尾的分隔符號
                if !parent.as_os_str().is_empty() {
                    label.push(parent);
                }
                label
            }
            _ => parent.to_path_buf(),
        };
        label.display().to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn results(root: &str) -> ScanResults {
        ScanResults {
            root: PathBuf::from(root),
            images: Arc::new(Vec::new()),
            groups: Vec::new(),
            failures: Vec::new(),
            hash_bits: 64,
            threshold: 10,
            order: GroupOrder::default(),
        }
    }

    /// 依平台的分隔符號組出路徑，與 walkdir 回傳的路徑相同。
    fn path(parts: &[&str]) -> PathBuf {
        parts.iter().collect()
    }

    #[test]
    fn folder_label_starts_with_root_name() {
        let results = results("/照片");
        assert_eq!(results.folder_label(&path(&["/照片", "a.jpg"])), "照片");
        assert_eq!(
            results.folder_label(&path(&["/照片", "2024", "夏天", "a.jpg"])),
            path(&["照片", "2024", "夏天"]).display().to_string()
        );
    }

    #[test]
    fn relative_strips_root() {
        let results = results("/照片");
        assert_eq!(
            results.relative(Path::new("/照片/2024/a.jpg")),
            Path::new("2024/a.jpg")
        );
        assert_eq!(
            results.relative(Path::new("/其他/a.jpg")),
            Path::new("/其他/a.jpg")
        );
    }
}
