//! 相似度的寬嚴程度：給介面用的三段門檻，依演算法的預設門檻換算。

use crate::perceptual::PerceptualHasher;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum Sensitivity {
    /// 只找幾乎一樣的圖（縮放、重新壓縮、轉向），門檻為預設的一半。
    Strict,
    /// 預設門檻，依合成圖片校正。
    #[default]
    Normal,
    /// 也找差異較大的版本（例如調過亮度、輕微裁切），門檻為預設的 1.5 倍，誤判較多。
    Loose,
}

impl Sensitivity {
    pub const ALL: [Sensitivity; 3] =
        [Sensitivity::Strict, Sensitivity::Normal, Sensitivity::Loose];

    /// 這個演算法在此寬嚴程度下的門檻。
    pub fn threshold(self, hasher: &dyn PerceptualHasher) -> u32 {
        let default = hasher.default_threshold();
        let threshold = match self {
            Sensitivity::Strict => default / 2,
            Sensitivity::Normal => default,
            Sensitivity::Loose => default + default / 2,
        };
        threshold.min(hasher.bits())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perceptual::{self, PHash};

    #[test]
    fn thresholds_scale_with_hasher_default() {
        let phash = PHash::new();
        assert_eq!(Sensitivity::Strict.threshold(&phash), 5);
        assert_eq!(Sensitivity::Normal.threshold(&phash), 10);
        assert_eq!(Sensitivity::Loose.threshold(&phash), 15);
    }

    #[test]
    fn thresholds_increase_and_stay_in_range() {
        for hasher in perceptual::builtin() {
            let thresholds = Sensitivity::ALL.map(|s| s.threshold(hasher.as_ref()));
            assert!(
                thresholds.windows(2).all(|pair| pair[0] < pair[1]),
                "{}",
                hasher.id()
            );
            assert!(thresholds.iter().all(|&t| t <= hasher.bits()));
        }
    }
}
