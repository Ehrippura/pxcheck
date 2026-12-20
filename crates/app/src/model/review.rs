//! 使用者對每張圖的決定（保留或刪除），以及據此產生的移除清單。
//!
//! 決定以檔案路徑為 key：換相似度重新分組後，同一個檔案的決定仍然有效。
//! 只有目前在群組中的圖片會被移走，不在任何群組中的標記不會生效。

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use pxcheck_core::{DisposalItem, Group, GroupKind};

use super::results::ScanResults;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Keep,
    Delete,
}

/// 對整組的操作。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupAction {
    /// 保留建議的那張，其餘標記刪除。
    KeepSuggested,
    /// 全部保留（不是重複）。
    KeepAll,
    /// 清除這組的標記。
    Clear,
}

/// 一組中已標記的數量。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GroupMarks {
    pub total: usize,
    pub marked: usize,
    pub deleting: usize,
}

impl GroupMarks {
    /// 使用者還沒有對這組做任何決定。
    pub fn is_untouched(&self) -> bool {
        self.marked == 0
    }
}

/// 要移走的檔案。
#[derive(Clone, Debug, Default)]
pub struct DisposalPlan {
    pub items: Vec<DisposalItem>,
    pub bytes: u64,
    /// 所有圖片都標記刪除、不會留下任何一張的群組數。
    pub emptied_groups: usize,
}

impl DisposalPlan {
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

#[derive(Default)]
pub struct Marks {
    marks: HashMap<PathBuf, Mark>,
}

impl Marks {
    pub fn get(&self, path: &Path) -> Option<Mark> {
        self.marks.get(path).copied()
    }

    /// 設定一張圖的決定；`None` 表示清除。
    pub fn set(&mut self, path: &Path, mark: Option<Mark>) {
        match mark {
            Some(mark) => {
                self.marks.insert(path.to_path_buf(), mark);
            }
            None => {
                self.marks.remove(path);
            }
        }
    }

    pub fn clear(&mut self) {
        self.marks.clear();
    }

    pub fn apply(&mut self, group: &Group, results: &ScanResults, action: GroupAction) {
        for (position, member) in group.members.iter().enumerate() {
            let mark = match action {
                GroupAction::KeepSuggested if position == 0 => Some(Mark::Keep),
                GroupAction::KeepSuggested => Some(Mark::Delete),
                GroupAction::KeepAll => Some(Mark::Keep),
                GroupAction::Clear => None,
            };
            self.set(&results.image(member.index).file.path, mark);
        }
    }

    /// 對所有還沒處理過、內容完全相同的群組：保留建議的那張，其餘標記刪除。
    /// 回傳處理的群組數。
    pub fn resolve_identical(&mut self, results: &ScanResults) -> usize {
        let mut resolved = 0;
        for group in results.groups() {
            if group.kind == GroupKind::Identical && self.group_marks(group, results).is_untouched()
            {
                self.apply(group, results, GroupAction::KeepSuggested);
                resolved += 1;
            }
        }
        resolved
    }

    pub fn group_marks(&self, group: &Group, results: &ScanResults) -> GroupMarks {
        let mut marks = GroupMarks {
            total: group.members.len(),
            ..GroupMarks::default()
        };
        for member in &group.members {
            match self.get(&results.image(member.index).file.path) {
                Some(Mark::Keep) => marks.marked += 1,
                Some(Mark::Delete) => {
                    marks.marked += 1;
                    marks.deleting += 1;
                }
                None => {}
            }
        }
        marks
    }

    /// 已處理過的群組數，以及可以一鍵處理的（還沒處理、內容完全相同的）群組數。
    pub fn progress(&self, results: &ScanResults) -> (usize, usize) {
        let mut touched = 0;
        let mut identical_untouched = 0;
        for group in results.groups() {
            if self.group_marks(group, results).is_untouched() {
                if group.kind == GroupKind::Identical {
                    identical_untouched += 1;
                }
            } else {
                touched += 1;
            }
        }
        (touched, identical_untouched)
    }

    /// 標記刪除的張數與總大小。
    pub fn pending(&self, results: &ScanResults) -> (usize, u64) {
        let mut count = 0;
        let mut bytes = 0;
        for group in results.groups() {
            for member in &group.members {
                let file = &results.image(member.index).file;
                if self.get(&file.path) == Some(Mark::Delete) {
                    count += 1;
                    bytes += file.size;
                }
            }
        }
        (count, bytes)
    }

    /// 依目前的群組列出要移走的檔案，附上同組中不移走的檔案供移走前確認。
    pub fn plan(&self, results: &ScanResults) -> DisposalPlan {
        let mut plan = DisposalPlan::default();
        for group in results.groups() {
            let (deleting, keeping): (Vec<_>, Vec<_>) = group
                .members
                .iter()
                .map(|member| &results.image(member.index).file)
                .partition(|file| self.get(&file.path) == Some(Mark::Delete));
            if deleting.is_empty() {
                continue;
            }
            if keeping.is_empty() {
                plan.emptied_groups += 1;
            }
            let keep: Vec<PathBuf> = keeping.iter().map(|file| file.path.clone()).collect();
            for file in deleting {
                plan.bytes += file.size;
                plan.items.push(DisposalItem {
                    file: file.clone(),
                    keep: keep.clone(),
                });
            }
        }
        plan
    }
}

#[cfg(test)]
mod tests {
    use pxcheck_core::{
        Analysis, ContentHash, GroupMember, GroupOrder, ImageFile, ImageRecord, Transform,
    };

    use super::*;

    /// 兩組：#1 完全相同（a、b），#2 相似（c、d、e）。f 不在任何群組中。
    fn results() -> ScanResults {
        let image = |name: &str, size: u64| ImageRecord {
            file: ImageFile {
                path: PathBuf::from(name),
                size,
                modified: None,
            },
            dimensions: Some((10, 10)),
            features: None,
            content_hash: ContentHash::of(name.as_bytes()),
        };
        let group = |kind, indices: &[usize]| Group {
            kind,
            members: indices
                .iter()
                .map(|&index| GroupMember {
                    index,
                    distance: Some(0),
                    transform: Transform::Identity,
                    identical_to_keep: kind == GroupKind::Identical,
                })
                .collect(),
        };
        ScanResults::new(
            PathBuf::from("."),
            Analysis {
                hasher_id: "test",
                hash_bits: 64,
                threshold: 10,
                images: vec![
                    image("a", 1),
                    image("b", 2),
                    image("c", 10),
                    image("d", 20),
                    image("e", 40),
                    image("f", 80),
                ],
                groups: vec![
                    group(GroupKind::Identical, &[0, 1]),
                    group(GroupKind::Similar, &[2, 3, 4]),
                ],
                failures: Vec::new(),
                cached: 0,
            },
            GroupOrder::Kind,
        )
    }

    fn paths(plan: &DisposalPlan) -> Vec<&str> {
        plan.items
            .iter()
            .map(|item| item.file.path.to_str().unwrap())
            .collect()
    }

    #[test]
    fn keep_suggested_marks_the_others_for_deletion() {
        let results = results();
        let mut marks = Marks::default();
        marks.apply(&results.groups()[1], &results, GroupAction::KeepSuggested);

        assert_eq!(marks.get(Path::new("c")), Some(Mark::Keep));
        assert_eq!(marks.get(Path::new("d")), Some(Mark::Delete));
        assert_eq!(
            marks.group_marks(&results.groups()[1], &results),
            GroupMarks {
                total: 3,
                marked: 3,
                deleting: 2
            }
        );
        assert_eq!(marks.pending(&results), (2, 60));

        let plan = marks.plan(&results);
        assert_eq!(paths(&plan), ["d", "e"]);
        assert_eq!(plan.items[0].keep, [PathBuf::from("c")]);
        assert_eq!(plan.bytes, 60);
        assert_eq!(plan.emptied_groups, 0);

        marks.apply(&results.groups()[1], &results, GroupAction::Clear);
        assert!(marks.plan(&results).is_empty());
    }

    #[test]
    fn plan_counts_groups_left_empty_and_ignores_ungrouped_marks() {
        let results = results();
        let mut marks = Marks::default();
        marks.set(Path::new("a"), Some(Mark::Delete));
        marks.set(Path::new("b"), Some(Mark::Delete));
        marks.set(Path::new("f"), Some(Mark::Delete));

        let plan = marks.plan(&results);
        assert_eq!(paths(&plan), ["a", "b"]);
        assert!(plan.items.iter().all(|item| item.keep.is_empty()));
        assert_eq!(plan.emptied_groups, 1);
        assert_eq!(marks.pending(&results), (2, 3));
    }

    #[test]
    fn resolve_identical_skips_similar_and_touched_groups() {
        let results = results();
        let mut marks = Marks::default();
        assert_eq!(marks.progress(&results), (0, 1));

        assert_eq!(marks.resolve_identical(&results), 1);
        assert_eq!(paths(&marks.plan(&results)), ["b"]);
        assert_eq!(marks.progress(&results), (1, 0));

        // 已經處理過的群組不會被改掉
        marks.apply(&results.groups()[0], &results, GroupAction::KeepAll);
        assert_eq!(marks.resolve_identical(&results), 0);
        assert!(marks.plan(&results).is_empty());
    }
}
