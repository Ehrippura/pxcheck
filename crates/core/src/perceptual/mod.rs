//! 感知雜湊：判斷兩張圖「看起來」是否相似。
//!
//! 演算法以 [`PerceptualHasher`] trait 抽象，其餘程式只依賴這個 trait 與 [`PerceptualHash`]，
//! 不直接使用任何雜湊套件。
//!
//! # 替換或新增演算法
//!
//! 1. 在這個資料夾新增一個檔案，實作 [`PerceptualHasher`]（外部套件只在該檔案中使用）。
//! 2. 加入 [`builtin`] 清單，CLI 就能用 `--hasher <id>` 選擇它。
//! 3. 在 `tests/similarity.rs` 執行校正測試，依結果設定 `default_threshold`。
//! 4. 要改成預設演算法時，修改 [`default_hasher`]。

mod dhash;
mod phash;

pub use dhash::DHash;
pub use phash::PHash;

use image::DynamicImage;

/// 感知雜湊演算法。
///
/// 會在多個執行緒同時呼叫 [`hash`](Self::hash)，因此必須是 `Send + Sync`；
/// 需要每個執行緒各自狀態的實作請自行在內部處理（例如 `thread_local!`）。
pub trait PerceptualHasher: Send + Sync {
    /// 唯一識別碼，例如 `"phash"`。CLI 以此選擇演算法，之後的雜湊快取也以此區分。
    fn id(&self) -> &'static str;

    /// 產生的雜湊位元數，也就是兩個雜湊之間距離的最大值。
    fn bits(&self) -> u32;

    /// 預設門檻：距離不超過此值視為相似。依 `tests/similarity.rs` 的校正結果設定。
    fn default_threshold(&self) -> u32;

    /// 計算雜湊。`image` 已依 EXIF 方向轉正。
    /// 回傳的雜湊長度必須等於 [`bits`](Self::bits)。
    fn hash(&self, image: &DynamicImage) -> PerceptualHash;
}

/// 內建的所有演算法。
pub fn builtin() -> Vec<Box<dyn PerceptualHasher>> {
    vec![Box::new(PHash::new()), Box::new(DHash)]
}

/// 依識別碼取得內建演算法。
pub fn by_id(id: &str) -> Option<Box<dyn PerceptualHasher>> {
    builtin().into_iter().find(|hasher| hasher.id() == id)
}

/// 預設演算法。替換預設演算法時只需修改這裡。
pub fn default_hasher() -> Box<dyn PerceptualHasher> {
    Box::new(PHash::new())
}

/// 任意長度的二進位雜湊，以 Hamming 距離（相差的位元數）比較。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub struct PerceptualHash {
    bits: u32,
    /// 依序存放位元，每個 u64 由高位往低位；最後一個字未用到的位元為 0。
    words: Box<[u64]>,
}

impl PerceptualHash {
    /// 以 64 位元的值建立。
    pub fn from_u64(value: u64) -> Self {
        Self {
            bits: 64,
            words: Box::new([value]),
        }
    }

    /// 以位元組建立（第一個位元組的最高位是第一個位元），長度為 `bytes.len() * 8`。
    /// 多數雜湊套件以位元組輸出結果，可直接轉換。
    pub fn from_bytes(bytes: &[u8]) -> Self {
        let words = bytes
            .chunks(8)
            .map(|chunk| {
                let mut word = [0u8; 8];
                word[..chunk.len()].copy_from_slice(chunk);
                u64::from_be_bytes(word)
            })
            .collect();
        Self {
            bits: (bytes.len() * 8) as u32,
            words,
        }
    }

    /// 以位元序列建立，適合自行實作的演算法。
    pub fn from_bits(bits: impl IntoIterator<Item = bool>) -> Self {
        let mut words = Vec::new();
        let mut count = 0u32;
        for bit in bits {
            if count.is_multiple_of(64) {
                words.push(0u64);
            }
            if bit {
                *words.last_mut().unwrap() |= 1 << (63 - count % 64);
            }
            count += 1;
        }
        Self {
            bits: count,
            words: words.into_boxed_slice(),
        }
    }

    /// 位元數。
    pub fn bits(&self) -> u32 {
        self.bits
    }

    /// 存放位元的字，供雜湊快取寫入檔案。
    pub(crate) fn words(&self) -> &[u64] {
        &self.words
    }

    /// 以 [`words`](Self::words) 的內容還原。字數必須等於 [`words_for`] 的結果。
    pub(crate) fn from_words(bits: u32, words: Vec<u64>) -> Self {
        debug_assert_eq!(words.len(), words_for(bits));
        Self {
            bits,
            words: words.into_boxed_slice(),
        }
    }

    /// 兩個雜湊相差的位元數。
    ///
    /// 不同演算法（長度不同）的雜湊無法比較，視為完全不同，回傳較長者的位元數。
    pub fn distance(&self, other: &Self) -> u32 {
        if self.bits != other.bits {
            return self.bits.max(other.bits);
        }
        self.words
            .iter()
            .zip(other.words.iter())
            .map(|(a, b)| (a ^ b).count_ones())
            .sum()
    }
}

/// 存放 `bits` 個位元需要的 u64 字數。
pub(crate) fn words_for(bits: u32) -> usize {
    bits.div_ceil(64) as usize
}

/// 距離換算成相似度（0.0 ~ 1.0）。`bits` 是雜湊的位元數。
pub fn similarity(distance: u32, bits: u32) -> f32 {
    if bits == 0 {
        return 0.0;
    }
    1.0 - distance.min(bits) as f32 / bits as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn distance_counts_differing_bits() {
        let a = PerceptualHash::from_u64(0b1011);
        let b = PerceptualHash::from_u64(0b0110);
        assert_eq!(a.distance(&b), 3);
        assert_eq!(a.distance(&a), 0);
        assert_eq!(
            PerceptualHash::from_u64(0).distance(&PerceptualHash::from_u64(u64::MAX)),
            64
        );
    }

    #[test]
    fn bytes_and_bits_and_u64_agree() {
        let value = 0x0123_4567_89AB_CDEFu64;
        let from_u64 = PerceptualHash::from_u64(value);
        let from_bytes = PerceptualHash::from_bytes(&value.to_be_bytes());
        let from_bits = PerceptualHash::from_bits((0..64).map(|i| value >> (63 - i) & 1 == 1));
        assert_eq!(from_u64, from_bytes);
        assert_eq!(from_u64, from_bits);
    }

    #[test]
    fn supports_lengths_beyond_64_bits() {
        let a = PerceptualHash::from_bytes(&[0xFF; 32]);
        let b = PerceptualHash::from_bytes(&[0x00; 32]);
        assert_eq!(a.bits(), 256);
        assert_eq!(a.distance(&b), 256);

        let mut bytes = [0u8; 20];
        bytes[19] = 0b0000_0011;
        let c = PerceptualHash::from_bytes(&bytes);
        assert_eq!(c.bits(), 160);
        assert_eq!(c.distance(&PerceptualHash::from_bytes(&[0; 20])), 2);
    }

    #[test]
    fn different_lengths_are_maximally_distant() {
        let short = PerceptualHash::from_bytes(&[0; 8]);
        let long = PerceptualHash::from_bytes(&[0; 32]);
        assert_eq!(short.distance(&long), 256);
    }

    #[test]
    fn similarity_maps_distance_to_ratio() {
        assert_eq!(similarity(0, 64), 1.0);
        assert_eq!(similarity(32, 64), 0.5);
        assert_eq!(similarity(64, 64), 0.0);
        assert_eq!(similarity(100, 64), 0.0);
        assert_eq!(similarity(64, 256), 0.75);
    }

    #[test]
    fn builtin_hashers_have_unique_ids_and_valid_defaults() {
        let hashers = builtin();
        let mut ids: Vec<_> = hashers.iter().map(|hasher| hasher.id()).collect();
        ids.sort();
        ids.dedup();
        assert_eq!(ids.len(), hashers.len(), "識別碼重複");
        for hasher in &hashers {
            assert!(hasher.default_threshold() < hasher.bits());
            assert_eq!(by_id(hasher.id()).unwrap().id(), hasher.id());
        }
        assert!(by_id("不存在").is_none());
        assert!(by_id(default_hasher().id()).is_some());
    }

    #[test]
    fn hash_length_matches_declared_bits() {
        let image = DynamicImage::new_rgb8(32, 24);
        for hasher in builtin() {
            assert_eq!(hasher.hash(&image).bits(), hasher.bits(), "{}", hasher.id());
        }
    }
}
