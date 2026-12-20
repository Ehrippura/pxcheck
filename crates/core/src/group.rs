//! 把完全相同或相似的圖片分成群組，並挑出建議保留的一張。

use std::cmp::{Ordering, Reverse};
use std::collections::HashMap;

use rayon::prelude::*;

use crate::features::Features;
use crate::record::ImageRecord;
use crate::transform::Transform;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GroupKind {
    /// 群組內所有檔案內容逐位元組相同。
    Identical,
    /// 至少有一張只是相似。
    Similar,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GroupMember {
    /// 在 `images` 中的索引。
    pub index: usize,
    /// 與建議保留那張的感知雜湊距離（取最接近的方向）；任一方無法解碼時為 `None`。
    pub distance: Option<u32>,
    /// 這張經過此旋轉或翻轉後最像建議保留的那張；[`Transform::Identity`] 表示不必轉換。
    /// 反過來說，這張是建議保留的那張經過 `transform.inverse()` 的版本。
    pub transform: Transform,
    /// 內容是否與建議保留的那張完全相同。
    pub identical_to_keep: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Group {
    pub kind: GroupKind,
    /// 成員，第一個是建議保留的那張，其餘依相似程度排序。
    pub members: Vec<GroupMember>,
}

impl Group {
    /// 建議保留的圖片在 `images` 中的索引。
    pub fn keep(&self) -> usize {
        self.members[0].index
    }

    /// 只保留建議的那張時可以釋放的空間：其餘成員的檔案大小總和。
    pub fn reclaimable(&self, images: &[ImageRecord]) -> u64 {
        self.members[1..]
            .iter()
            .map(|member| images[member.index].file.size)
            .sum()
    }
}

/// 群組的排列方式。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum GroupOrder {
    /// 完全相同的在前，成員多的在前（[`find_groups`] 的順序）。
    #[default]
    Kind,
    /// 可以釋放的空間大的在前，見 [`Group::reclaimable`]。
    Reclaimable,
    /// 成員多的在前。
    Count,
    /// 依建議保留那張的路徑。
    Path,
}

impl GroupOrder {
    pub const ALL: [GroupOrder; 4] = [
        GroupOrder::Kind,
        GroupOrder::Reclaimable,
        GroupOrder::Count,
        GroupOrder::Path,
    ];
}

/// 分組。
///
/// - 內容雜湊相同的圖片歸為一組。
/// - 顏色分布相近、而且原方向的感知雜湊距離 ≤ `threshold`（旋轉、翻轉後的方向用一半的門檻）
///   的兩張圖歸為一組（見 [`Features::is_similar`]）。
/// - 關係會連鎖：A 像 B、B 像 C 時 A、B、C 同組，即使 A 與 C 的距離超過門檻；
///   成員的 `distance` 一律是與建議保留那張的距離，讓使用者能看出差異。
pub fn find_groups(images: &[ImageRecord], threshold: u32) -> Vec<Group> {
    let mut sets = UnionFind::new(images.len());

    let mut first_with_content = HashMap::new();
    for (index, image) in images.iter().enumerate() {
        if let Some(&first) = first_with_content.get(&image.content_hash) {
            sets.union(first, index);
        } else {
            first_with_content.insert(image.content_hash, index);
        }
    }

    for (a, b) in similar_pairs(images, threshold) {
        sets.union(a, b);
    }

    let mut members_by_root: HashMap<usize, Vec<usize>> = HashMap::new();
    for index in 0..images.len() {
        members_by_root
            .entry(sets.find(index))
            .or_default()
            .push(index);
    }

    let mut groups: Vec<Group> = members_by_root
        .into_values()
        .filter(|members| members.len() > 1)
        .map(|members| build_group(images, members, threshold))
        .collect();
    sort_groups(images, &mut groups, GroupOrder::Kind);
    groups
}

/// 依 `order` 重新排列群組。其他條件都相同時依建議保留那張的路徑。
pub fn sort_groups(images: &[ImageRecord], groups: &mut [Group], order: GroupOrder) {
    let path = |group: &Group| &images[group.keep()].file.path;
    match order {
        GroupOrder::Kind => groups.sort_by(|a, b| compare_groups(images, a, b)),
        GroupOrder::Reclaimable => groups
            .sort_by_cached_key(|group| (Reverse(group.reclaimable(images)), path(group).clone())),
        GroupOrder::Count => groups.sort_by_cached_key(|group| {
            (
                Reverse(group.members.len()),
                Reverse(group.reclaimable(images)),
                path(group).clone(),
            )
        }),
        GroupOrder::Path => groups.sort_by(|a, b| path(a).cmp(path(b))),
    }
}

/// 兩兩比對，回傳相似的配對。
///
/// n 張圖需要 n(n-1)/2 次比對，每次是比較顏色的 13 個位元組，加上最多 8 個方向的
/// XOR 與 popcount；1 萬張約 5×10⁷ 次。數量再大（約 5 萬張以上）時可改用 BK-tree。
fn similar_pairs(images: &[ImageRecord], threshold: u32) -> Vec<(usize, usize)> {
    let decoded: Vec<(usize, &Features)> = images
        .iter()
        .enumerate()
        .filter_map(|(index, image)| image.features.as_ref().map(|features| (index, features)))
        .collect();

    decoded
        .par_iter()
        .enumerate()
        .flat_map_iter(|(position, &(a, features_a))| {
            decoded[position + 1..]
                .iter()
                .filter(move |(_, features_b)| features_a.is_similar(features_b, threshold))
                .map(move |&(b, _)| (a, b))
        })
        .collect()
}

fn build_group(images: &[ImageRecord], indices: Vec<usize>, threshold: u32) -> Group {
    let keep = *indices
        .iter()
        .max_by(|&&a, &&b| compare_keep_priority(&images[a], &images[b]))
        .expect("group has members");
    let keep_image = &images[keep];

    let mut members: Vec<GroupMember> = indices
        .into_iter()
        .map(|index| {
            let image = &images[index];
            let identical_to_keep = image.content_hash == keep_image.content_hash;
            let (distance, transform) = match (&keep_image.features, &image.features) {
                (Some(a), Some(b)) => {
                    let (distance, transform) = a.closest(b, threshold);
                    (Some(distance), transform)
                }
                _ if identical_to_keep => (Some(0), Transform::Identity),
                _ => (None, Transform::Identity),
            };
            GroupMember {
                index,
                distance,
                transform,
                identical_to_keep,
            }
        })
        .collect();

    members.sort_by_key(|member| {
        (
            member.index != keep,
            !member.identical_to_keep,
            member.distance.unwrap_or(u32::MAX),
            images[member.index].file.path.clone(),
        )
    });

    let kind = if members.iter().all(|member| member.identical_to_keep) {
        GroupKind::Identical
    } else {
        GroupKind::Similar
    };
    Group { kind, members }
}

/// 建議保留的優先順序：解析度高 > 檔案大 > 修改時間早 > 路徑短 > 路徑字典序前。
/// 回傳 `Greater` 代表 `a` 比 `b` 更該保留。
fn compare_keep_priority(a: &ImageRecord, b: &ImageRecord) -> Ordering {
    let key = |image: &ImageRecord| {
        (
            image.pixels(),
            image.file.size,
            // 不知道修改時間的排在知道的後面
            image.file.modified.is_some(),
            Reverse(image.file.modified),
            Reverse(image.file.path.as_os_str().len()),
            Reverse(image.file.path.clone()),
        )
    };
    key(a).cmp(&key(b))
}

/// 群組排序：完全相同的在前，成員多的在前，再依建議保留那張的路徑。
fn compare_groups(images: &[ImageRecord], a: &Group, b: &Group) -> Ordering {
    let rank = |kind: GroupKind| match kind {
        GroupKind::Identical => 0,
        GroupKind::Similar => 1,
    };
    rank(a.kind)
        .cmp(&rank(b.kind))
        .then_with(|| b.members.len().cmp(&a.members.len()))
        .then_with(|| images[a.keep()].file.path.cmp(&images[b.keep()].file.path))
}

struct UnionFind {
    parent: Vec<usize>,
    size: Vec<usize>,
}

impl UnionFind {
    fn new(len: usize) -> Self {
        Self {
            parent: (0..len).collect(),
            size: vec![1; len],
        }
    }

    fn find(&mut self, mut index: usize) -> usize {
        while self.parent[index] != index {
            self.parent[index] = self.parent[self.parent[index]];
            index = self.parent[index];
        }
        index
    }

    fn union(&mut self, a: usize, b: usize) {
        let (mut a, mut b) = (self.find(a), self.find(b));
        if a == b {
            return;
        }
        if self.size[a] < self.size[b] {
            std::mem::swap(&mut a, &mut b);
        }
        self.parent[b] = a;
        self.size[a] += self.size[b];
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;
    use std::time::{Duration, SystemTime};

    use super::*;
    use crate::color::ColorSignature;
    use crate::content_hash::ContentHash;
    use crate::perceptual::PerceptualHash;
    use crate::scan::ImageFile;

    /// 對稱的圖（每個方向的雜湊都相同），顏色都一樣。
    fn features(hash: u64) -> Features {
        Features {
            hash: PerceptualHash::from_u64(hash),
            transformed: vec![PerceptualHash::from_u64(hash); Transform::OTHERS.len()].into(),
            colors: ColorSignature::of(&image::DynamicImage::new_rgb8(1, 1)),
        }
    }

    fn record(name: &str, phash: Option<u64>, content: &[u8], pixels: (u32, u32)) -> ImageRecord {
        ImageRecord {
            file: ImageFile {
                path: PathBuf::from(name),
                size: 1000,
                modified: Some(SystemTime::UNIX_EPOCH + Duration::from_secs(100)),
            },
            dimensions: phash.map(|_| pixels),
            features: phash.map(features),
            content_hash: ContentHash::of(content),
        }
    }

    fn paths(images: &[ImageRecord], group: &Group) -> Vec<String> {
        group
            .members
            .iter()
            .map(|member| images[member.index].file.path.display().to_string())
            .collect()
    }

    #[test]
    fn identical_content_forms_identical_group() {
        let images = vec![
            record("a.jpg", Some(0), b"same", (10, 10)),
            record("b.jpg", Some(u64::MAX), b"other", (10, 10)),
            record("c.jpg", Some(0), b"same", (10, 10)),
        ];
        let groups = find_groups(&images, 8);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].kind, GroupKind::Identical);
        assert_eq!(paths(&images, &groups[0]), ["a.jpg", "c.jpg"]);
        assert!(groups[0].members.iter().all(|m| m.distance == Some(0)));
    }

    #[test]
    fn undecodable_identical_files_still_group() {
        let images = vec![
            record("a.jpg", None, b"broken", (0, 0)),
            record("b.jpg", None, b"broken", (0, 0)),
        ];
        let groups = find_groups(&images, 8);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].kind, GroupKind::Identical);
    }

    #[test]
    fn similar_hashes_within_threshold_group() {
        let images = vec![
            record("a.jpg", Some(0b0000), b"a", (10, 10)),
            record("b.jpg", Some(0b0111), b"b", (10, 10)),
            record("c.jpg", Some(0xFFFF_0000), b"c", (10, 10)),
        ];
        let groups = find_groups(&images, 3);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].kind, GroupKind::Similar);
        assert_eq!(paths(&images, &groups[0]), ["a.jpg", "b.jpg"]);
        assert_eq!(groups[0].members[1].distance, Some(3));

        assert!(find_groups(&images, 2).is_empty());
    }

    #[test]
    fn groups_chain_transitively_and_report_distance_to_keep() {
        // a~b 距離 4，b~c 距離 4，a~c 距離 8；門檻 4 時三張同組
        let images = vec![
            record("a.jpg", Some(0x00), b"a", (100, 100)),
            record("b.jpg", Some(0x0F), b"b", (10, 10)),
            record("c.jpg", Some(0xFF), b"c", (10, 10)),
        ];
        let groups = find_groups(&images, 4);
        assert_eq!(groups.len(), 1);
        assert_eq!(groups[0].keep(), 0);
        let distances: Vec<_> = groups[0].members.iter().map(|m| m.distance).collect();
        assert_eq!(distances, [Some(0), Some(4), Some(8)]);
    }

    #[test]
    fn rotated_copy_groups_and_reports_its_transform() {
        let mut rotated = record("rotated.jpg", Some(u64::MAX), b"r", (10, 10));
        let features = rotated.features.as_mut().unwrap();
        // 這張旋轉 180° 後的雜湊與 a 只差 1 位元
        let position = Transform::OTHERS
            .iter()
            .position(|&transform| transform == Transform::Rotate180)
            .unwrap();
        features.transformed[position] = PerceptualHash::from_u64(1);
        let images = vec![record("a.jpg", Some(0), b"a", (100, 100)), rotated];

        let groups = find_groups(&images, 2);
        assert_eq!(groups.len(), 1);
        let member = &groups[0].members[1];
        assert_eq!(member.distance, Some(1));
        assert_eq!(member.transform, Transform::Rotate180);
        assert_eq!(groups[0].members[0].transform, Transform::Identity);
    }

    #[test]
    fn different_colors_do_not_group() {
        let mut blue = record("blue.jpg", Some(0), b"blue", (10, 10));
        blue.features.as_mut().unwrap().colors =
            ColorSignature::of(&image::DynamicImage::ImageRgb8(
                image::RgbImage::from_pixel(4, 4, image::Rgb([20, 40, 200])),
            ));
        let images = vec![record("gray.jpg", Some(0), b"gray", (10, 10)), blue];
        assert!(find_groups(&images, 2).is_empty());
    }

    #[test]
    fn keep_prefers_resolution_then_size_then_older_then_shorter_path() {
        let mut low = record("low.jpg", Some(0), b"1", (100, 100));
        let high = record("high.jpg", Some(0), b"2", (200, 200));
        let groups = find_groups(&[low.clone(), high.clone()], 0);
        assert_eq!(groups[0].keep(), 1, "解析度高的優先");

        let mut big = low.clone();
        big.file.path = PathBuf::from("big.jpg");
        big.file.size = 5000;
        big.content_hash = ContentHash::of(b"3");
        let groups = find_groups(&[low.clone(), big], 0);
        assert_eq!(groups[0].keep(), 1, "檔案大的優先");

        let mut older = low.clone();
        older.file.path = PathBuf::from("older.jpg");
        older.file.modified = Some(SystemTime::UNIX_EPOCH);
        older.content_hash = ContentHash::of(b"4");
        let groups = find_groups(&[low.clone(), older], 0);
        assert_eq!(groups[0].keep(), 1, "修改時間早的優先");

        low.file.path = PathBuf::from("folder/low.jpg");
        let mut short = low.clone();
        short.file.path = PathBuf::from("x.jpg");
        short.content_hash = ContentHash::of(b"5");
        let groups = find_groups(&[low, short], 0);
        assert_eq!(groups[0].keep(), 1, "路徑短的優先");
    }

    #[test]
    fn identical_groups_sort_before_similar() {
        let images = vec![
            record("s1.jpg", Some(0), b"s1", (10, 10)),
            record("s2.jpg", Some(1), b"s2", (10, 10)),
            record("i1.jpg", Some(u64::MAX), b"i", (10, 10)),
            record("i2.jpg", Some(u64::MAX), b"i", (10, 10)),
        ];
        let groups = find_groups(&images, 2);
        assert_eq!(groups.len(), 2);
        assert_eq!(groups[0].kind, GroupKind::Identical);
        assert_eq!(groups[1].kind, GroupKind::Similar);
    }

    #[test]
    fn sorts_by_each_order() {
        let sized = |name: &str, hash: u64, content: &[u8], size: u64| {
            let mut image = record(name, Some(hash), content, (10, 10));
            image.file.size = size;
            image
        };
        // a：完全相同 2 張，可釋放 100
        // b：相似 3 張，可釋放 2 + 2
        // c：相似 2 張，可釋放 500
        let images = vec![
            sized("a1.jpg", 0x0000_0000_0000_0000, b"a", 100),
            sized("a2.jpg", 0x0000_0000_0000_0000, b"a", 100),
            sized("b1.jpg", 0x0000_FFFF_0000_0000, b"b1", 3),
            sized("b2.jpg", 0x0000_FFFF_0000_0001, b"b2", 2),
            sized("b3.jpg", 0x0000_FFFF_0000_0003, b"b3", 2),
            sized("c1.jpg", 0xFFFF_FFFF_FFFF_0000, b"c1", 600),
            sized("c2.jpg", 0xFFFF_FFFF_FFFF_0001, b"c2", 500),
        ];
        let mut groups = find_groups(&images, 2);
        let order = |groups: &[Group]| -> Vec<String> {
            groups
                .iter()
                .map(|group| images[group.keep()].file.path.display().to_string())
                .collect()
        };
        assert_eq!(order(&groups), ["a1.jpg", "b1.jpg", "c1.jpg"]);
        assert_eq!(groups[2].reclaimable(&images), 500);

        sort_groups(&images, &mut groups, GroupOrder::Reclaimable);
        assert_eq!(order(&groups), ["c1.jpg", "a1.jpg", "b1.jpg"]);
        sort_groups(&images, &mut groups, GroupOrder::Count);
        assert_eq!(order(&groups), ["b1.jpg", "c1.jpg", "a1.jpg"]);
        sort_groups(&images, &mut groups, GroupOrder::Path);
        assert_eq!(order(&groups), ["a1.jpg", "b1.jpg", "c1.jpg"]);
        sort_groups(&images, &mut groups, GroupOrder::Reclaimable);
        sort_groups(&images, &mut groups, GroupOrder::Kind);
        assert_eq!(order(&groups), ["a1.jpg", "b1.jpg", "c1.jpg"]);
    }
}
