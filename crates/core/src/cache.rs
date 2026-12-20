//! 雜湊快取：記住每個檔案的分析結果。下次分析時，路徑、大小與修改時間都沒變的檔案
//! 不必重新讀取與解碼。
//!
//! - 只快取成功解碼的圖片。無法讀取或解碼的檔案每次都重新處理，才能列出原因。
//! - 一個演算法一個快取檔。檔頭記錄演算法識別碼與位元數，不符時視為空的快取。
//! - 以大小與修改時間判斷檔案是否改變。內容改了、但大小與修改時間都沒變的情況
//!   （例如刻意還原修改時間）不會被發現。
//! - 每次分析後，移除分析範圍內已經不存在的檔案，以及超過 [`MAX_AGE_DAYS`] 天沒有再出現的檔案。
//!
//! 快取檔的格式見 [`HashCache::save`]。

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::color::{self, ColorSignature};
use crate::content_hash::ContentHash;
use crate::features::Features;
use crate::perceptual::{PerceptualHash, PerceptualHasher, words_for};
use crate::record::ImageRecord;
use crate::scan::ImageFile;
use crate::transform::Transform;

/// 超過這麼多天沒有在分析中出現的檔案會從快取移除。
pub const MAX_AGE_DAYS: u32 = 180;

const MAGIC: &[u8; 8] = b"PXCHASH\0";
/// 版本不同的快取檔視為空的快取，第一次分析時重建。
/// - 第 2 版加入旋轉、翻轉後的雜湊與顏色分布。
/// - 第 3 版：原方向的感知雜湊改以縮小的圖計算（見 `features::HASH_SIZE`），格式不變，
///   但與舊版的雜湊略有差異，不混用。
const VERSION: u32 = 3;
/// 讀取時字串長度的上限，避免損毀的檔案讓程式配置大量記憶體。
const MAX_STRING_BYTES: u32 = 64 * 1024;
const SECONDS_PER_DAY: u64 = 86_400;

/// 判斷檔案是否改變的依據。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Stamp {
    size: u64,
    /// 修改時間，1970-01-01 起的秒數與奈秒。
    secs: u64,
    nanos: u32,
}

impl Stamp {
    /// 不知道修改時間（或早於 1970 年）的檔案無法判斷是否改變，不快取。
    fn of(file: &ImageFile) -> Option<Self> {
        let since_epoch = file.modified?.duration_since(UNIX_EPOCH).ok()?;
        Some(Self {
            size: file.size,
            secs: since_epoch.as_secs(),
            nanos: since_epoch.subsec_nanos(),
        })
    }
}

#[derive(Clone, Debug)]
struct Entry {
    stamp: Stamp,
    content_hash: ContentHash,
    dimensions: (u32, u32),
    features: Features,
    /// 最後一次在分析中出現的日子（1970-01-01 起的天數）。
    last_seen: u32,
}

/// 一個感知雜湊演算法的快取。
#[derive(Debug)]
pub struct HashCache {
    hasher_id: String,
    bits: u32,
    entries: HashMap<PathBuf, Entry>,
}

impl HashCache {
    /// 空的快取。
    pub fn new(hasher: &dyn PerceptualHasher) -> Self {
        Self {
            hasher_id: hasher.id().to_string(),
            bits: hasher.bits(),
            entries: HashMap::new(),
        }
    }

    /// 讀取快取檔。
    ///
    /// 檔案不存在、內容損毀、版本不同或屬於其他演算法時回傳空的快取；
    /// 只有無法讀取檔案（例如沒有權限）時才回傳錯誤。
    pub fn load(path: &Path, hasher: &dyn PerceptualHasher) -> io::Result<Self> {
        let file = match File::open(path) {
            Ok(file) => file,
            Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(Self::new(hasher)),
            Err(err) => return Err(err),
        };
        match Self::read(&mut BufReader::new(file), hasher) {
            Ok(cache) => Ok(cache),
            Err(err)
                if matches!(
                    err.kind(),
                    io::ErrorKind::InvalidData | io::ErrorKind::UnexpectedEof
                ) =>
            {
                Ok(Self::new(hasher))
            }
            Err(err) => Err(err),
        }
    }

    /// 寫入快取檔。先寫到暫存檔再改名，寫到一半中斷時不會留下損毀的快取。
    ///
    /// 格式（little endian）：
    ///
    /// ```text
    /// "PXCHASH\0"  版本 u32  演算法識別碼 str  位元數 u32  筆數 u64
    /// 每筆：路徑 str  大小 u64  修改時間秒 u64  奈秒 u32  內容雜湊 [u8; 32]
    ///       寬 u32  高 u32  感知雜湊 hash × 8（原方向，再依 Transform::OTHERS 的順序）
    ///       顏色 [u8; 13]（彩色程度、12 個色相區間）  最後出現的日子 u32
    /// hash = u64 × ⌈位元數 / 64⌉
    /// str = 長度 u32 + UTF-8
    /// ```
    ///
    /// 路徑不是合法 UTF-8 的檔案不寫入（只有 Unix 上可能發生）。
    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let temp = path.with_extension("tmp");
        let written = File::create(&temp).and_then(|file| {
            let mut writer = BufWriter::new(file);
            self.write(&mut writer)?;
            writer.flush()
        });
        let result = written.and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }

    /// 快取中的檔案數。
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// 檔案的大小與修改時間和快取中的相同時，回傳快取的分析結果；否則把檔案交還。
    pub(crate) fn lookup(&self, file: ImageFile) -> Result<ImageRecord, ImageFile> {
        let entry = match self.entries.get(&file.path) {
            Some(entry) if Stamp::of(&file) == Some(entry.stamp) => entry,
            _ => return Err(file),
        };
        Ok(ImageRecord {
            file,
            dimensions: Some(entry.dimensions),
            features: Some(entry.features.clone()),
            content_hash: entry.content_hash,
        })
    }

    /// 以一次分析的結果更新快取。
    ///
    /// `root` 與 `recursive` 是這次分析的範圍：範圍內、這次沒有成功解碼的檔案從快取移除
    /// （已刪除、已無法讀取或解碼）。範圍外的保留，但超過 [`MAX_AGE_DAYS`] 天沒有出現的會移除。
    pub(crate) fn update(&mut self, root: &Path, recursive: bool, images: &[ImageRecord]) {
        self.update_on(root, recursive, images, today());
    }

    fn update_on(&mut self, root: &Path, recursive: bool, images: &[ImageRecord], today: u32) {
        let in_scope = |path: &Path| {
            if recursive {
                path.starts_with(root)
            } else {
                path.parent() == Some(root)
            }
        };
        self.entries.retain(|path, entry| {
            !in_scope(path) && today.saturating_sub(entry.last_seen) <= MAX_AGE_DAYS
        });

        for image in images {
            let (Some(stamp), Some(dimensions), Some(features)) =
                (Stamp::of(&image.file), image.dimensions, &image.features)
            else {
                continue;
            };
            if features.hash.bits() != self.bits
                || features.transformed.len() != Transform::OTHERS.len()
            {
                continue;
            }
            self.entries.insert(
                image.file.path.clone(),
                Entry {
                    stamp,
                    content_hash: image.content_hash,
                    dimensions,
                    features: features.clone(),
                    last_seen: today,
                },
            );
        }
    }

    fn read(reader: &mut impl Read, hasher: &dyn PerceptualHasher) -> io::Result<Self> {
        let mut cache = Self::new(hasher);
        let mut magic = [0u8; 8];
        reader.read_exact(&mut magic)?;
        if &magic != MAGIC || read_u32(reader)? != VERSION {
            return Ok(cache);
        }
        let hasher_id = read_str(reader)?;
        let bits = read_u32(reader)?;
        if hasher_id != cache.hasher_id || bits != cache.bits {
            return Ok(cache);
        }

        let count = read_u64(reader)?;
        let words = words_for(bits);
        cache.entries.reserve(count.min(1 << 20) as usize);
        for _ in 0..count {
            let path = PathBuf::from(read_str(reader)?);
            let stamp = Stamp {
                size: read_u64(reader)?,
                secs: read_u64(reader)?,
                nanos: read_u32(reader)?,
            };
            let mut content_hash = [0u8; 32];
            reader.read_exact(&mut content_hash)?;
            let dimensions = (read_u32(reader)?, read_u32(reader)?);
            let mut read_hash = || -> io::Result<PerceptualHash> {
                let words = (0..words)
                    .map(|_| read_u64(reader))
                    .collect::<io::Result<Vec<_>>>()?;
                Ok(PerceptualHash::from_words(bits, words))
            };
            let hash = read_hash()?;
            let transformed = (0..Transform::OTHERS.len())
                .map(|_| read_hash())
                .collect::<io::Result<Box<[_]>>>()?;
            let mut colors = [0u8; color::BYTES];
            reader.read_exact(&mut colors)?;
            let last_seen = read_u32(reader)?;
            cache.entries.insert(
                path,
                Entry {
                    stamp,
                    content_hash: ContentHash(content_hash),
                    dimensions,
                    features: Features {
                        hash,
                        transformed,
                        colors: ColorSignature::from_bytes(colors),
                    },
                    last_seen,
                },
            );
        }
        Ok(cache)
    }

    fn write(&self, writer: &mut impl Write) -> io::Result<()> {
        let entries: Vec<(&str, &Entry)> = self
            .entries
            .iter()
            .filter_map(|(path, entry)| Some((path.to_str()?, entry)))
            .collect();

        writer.write_all(MAGIC)?;
        writer.write_all(&VERSION.to_le_bytes())?;
        write_str(writer, &self.hasher_id)?;
        writer.write_all(&self.bits.to_le_bytes())?;
        writer.write_all(&(entries.len() as u64).to_le_bytes())?;
        for (path, entry) in entries {
            write_str(writer, path)?;
            writer.write_all(&entry.stamp.size.to_le_bytes())?;
            writer.write_all(&entry.stamp.secs.to_le_bytes())?;
            writer.write_all(&entry.stamp.nanos.to_le_bytes())?;
            writer.write_all(&entry.content_hash.0)?;
            writer.write_all(&entry.dimensions.0.to_le_bytes())?;
            writer.write_all(&entry.dimensions.1.to_le_bytes())?;
            let features = &entry.features;
            for hash in std::iter::once(&features.hash).chain(features.transformed.iter()) {
                for word in hash.words() {
                    writer.write_all(&word.to_le_bytes())?;
                }
            }
            writer.write_all(&features.colors.to_bytes())?;
            writer.write_all(&entry.last_seen.to_le_bytes())?;
        }
        Ok(())
    }
}

/// 今天是 1970-01-01 起的第幾天。
fn today() -> u32 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|since| (since.as_secs() / SECONDS_PER_DAY) as u32)
        .unwrap_or(0)
}

fn read_u32(reader: &mut impl Read) -> io::Result<u32> {
    let mut bytes = [0u8; 4];
    reader.read_exact(&mut bytes)?;
    Ok(u32::from_le_bytes(bytes))
}

fn read_u64(reader: &mut impl Read) -> io::Result<u64> {
    let mut bytes = [0u8; 8];
    reader.read_exact(&mut bytes)?;
    Ok(u64::from_le_bytes(bytes))
}

fn read_str(reader: &mut impl Read) -> io::Result<String> {
    let len = read_u32(reader)?;
    if len > MAX_STRING_BYTES {
        return Err(io::Error::from(io::ErrorKind::InvalidData));
    }
    let mut bytes = vec![0u8; len as usize];
    reader.read_exact(&mut bytes)?;
    String::from_utf8(bytes).map_err(|_| io::Error::from(io::ErrorKind::InvalidData))
}

fn write_str(writer: &mut impl Write, value: &str) -> io::Result<()> {
    writer.write_all(&(value.len() as u32).to_le_bytes())?;
    writer.write_all(value.as_bytes())
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::perceptual::{DHash, PHash};

    fn file(path: &str, size: u64, secs: u64) -> ImageFile {
        ImageFile {
            path: PathBuf::from(path),
            size,
            modified: Some(UNIX_EPOCH + Duration::new(secs, 123)),
        }
    }

    /// 每個方向的雜湊都不同、顏色不是灰階的特徵，用來確認每個欄位都存回來了。
    fn features(hash: u64) -> Features {
        Features {
            hash: PerceptualHash::from_u64(hash),
            transformed: (1..=Transform::OTHERS.len() as u64)
                .map(|i| PerceptualHash::from_u64(hash ^ i))
                .collect(),
            colors: ColorSignature::of(&image::DynamicImage::ImageRgb8(image::RgbImage::from_fn(
                4,
                4,
                |x, y| image::Rgb([(x * 60) as u8, (y * 60) as u8, 90]),
            ))),
        }
    }

    fn record(file: ImageFile, hash: u64) -> ImageRecord {
        ImageRecord {
            content_hash: ContentHash::of(file.path.as_os_str().as_encoded_bytes()),
            file,
            dimensions: Some((640, 480)),
            features: Some(features(hash)),
        }
    }

    #[test]
    fn lookup_hits_only_when_size_and_modified_time_match() {
        let mut cache = HashCache::new(&PHash::new());
        cache.update(
            Path::new("相簿"),
            true,
            &[record(file("相簿/a.jpg", 100, 50), 7)],
        );

        let hit = cache.lookup(file("相簿/a.jpg", 100, 50)).unwrap();
        assert_eq!(hit.features, Some(features(7)));
        assert_eq!(hit.dimensions, Some((640, 480)));

        assert!(cache.lookup(file("相簿/a.jpg", 101, 50)).is_err());
        assert!(cache.lookup(file("相簿/a.jpg", 100, 51)).is_err());
        assert!(cache.lookup(file("相簿/b.jpg", 100, 50)).is_err());
        let unknown_time = ImageFile {
            modified: None,
            ..file("相簿/a.jpg", 100, 50)
        };
        assert!(cache.lookup(unknown_time).is_err());
    }

    #[test]
    fn saves_and_loads_entries() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("子資料夾/phash.bin");
        let hasher = PHash::new();

        let mut cache = HashCache::new(&hasher);
        cache.update(
            Path::new("相簿"),
            true,
            &[
                record(file("相簿/a.jpg", 100, 50), 7),
                record(file("相簿/深/b.png", 200, 60), u64::MAX),
            ],
        );
        cache.save(&path).unwrap();
        assert!(!path.with_extension("tmp").exists());

        let loaded = HashCache::load(&path, &hasher).unwrap();
        assert_eq!(loaded.len(), 2);
        let b = loaded.lookup(file("相簿/深/b.png", 200, 60)).unwrap();
        assert_eq!(b.features, Some(features(u64::MAX)));
        assert_eq!(
            b.content_hash,
            record(file("相簿/深/b.png", 200, 60), 0).content_hash
        );
    }

    #[test]
    fn missing_damaged_or_foreign_files_load_as_empty() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("cache.bin");
        assert!(HashCache::load(&path, &PHash::new()).unwrap().is_empty());

        let mut cache = HashCache::new(&PHash::new());
        cache.update(Path::new("a"), true, &[record(file("a/1.jpg", 1, 1), 1)]);
        cache.save(&path).unwrap();
        assert!(HashCache::load(&path, &DHash).unwrap().is_empty());

        // 舊版的快取檔：雜湊的算法不同，不沿用
        let bytes = fs::read(&path).unwrap();
        let mut old = bytes.clone();
        old[MAGIC.len()..MAGIC.len() + 4].copy_from_slice(&(VERSION - 1).to_le_bytes());
        fs::write(&path, &old).unwrap();
        assert!(HashCache::load(&path, &PHash::new()).unwrap().is_empty());

        fs::write(&path, &bytes[..bytes.len() - 3]).unwrap();
        assert!(HashCache::load(&path, &PHash::new()).unwrap().is_empty());

        fs::write(&path, b"not a cache").unwrap();
        assert!(HashCache::load(&path, &PHash::new()).unwrap().is_empty());
    }

    #[test]
    fn update_forgets_missing_files_in_scope_and_old_files_elsewhere() {
        let mut cache = HashCache::new(&PHash::new());
        let day = 20_000;
        cache.update_on(
            Path::new("其他"),
            true,
            &[record(file("其他/old.jpg", 1, 1), 1)],
            day,
        );
        cache.update_on(
            Path::new("相簿"),
            true,
            &[
                record(file("相簿/a.jpg", 1, 1), 1),
                record(file("相簿/子/b.jpg", 1, 1), 2),
                record(file("相簿/gone.jpg", 1, 1), 3),
            ],
            day,
        );
        assert_eq!(cache.len(), 4);

        // 只掃第一層：子資料夾中的檔案不在範圍內，保留
        cache.update_on(
            Path::new("相簿"),
            false,
            &[record(file("相簿/a.jpg", 1, 1), 1)],
            day + 1,
        );
        assert!(cache.lookup(file("相簿/gone.jpg", 1, 1)).is_err());
        assert!(cache.lookup(file("相簿/子/b.jpg", 1, 1)).is_ok());
        assert!(cache.lookup(file("其他/old.jpg", 1, 1)).is_ok());

        // 很久之後：沒再出現的其他資料夾的檔案被移除
        cache.update_on(
            Path::new("相簿"),
            true,
            &[record(file("相簿/a.jpg", 1, 1), 1)],
            day + MAX_AGE_DAYS + 1,
        );
        assert!(cache.lookup(file("其他/old.jpg", 1, 1)).is_err());
        assert!(cache.lookup(file("相簿/子/b.jpg", 1, 1)).is_err());
        assert_eq!(cache.len(), 1);
    }

    #[test]
    fn undecodable_images_are_not_cached() {
        let mut cache = HashCache::new(&PHash::new());
        let mut broken = record(file("a/壞.jpg", 1, 1), 1);
        broken.dimensions = None;
        broken.features = None;
        cache.update(Path::new("a"), true, &[broken]);
        assert!(cache.is_empty());
    }
}
