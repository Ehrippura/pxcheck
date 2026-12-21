//! 使用者的設定，下次開啟時沿用。
//!
//! 存成 JSON（位置見 [`paths::settings`]）。檔案不存在、無法讀取或格式不對時使用預設值；
//! 個別欄位缺少或值不認得時，只有該欄位使用預設值。新增欄位時加上預設值即可，舊的設定檔照樣能讀。

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use pxcheck_core::{GroupOrder, Sensitivity};
use serde::{Deserialize, Deserializer, Serialize, Serializer};

use super::appearance::Appearance;
use super::disposal::DisposalMethod;
use super::language::Language;
use super::paths;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    /// 是否包含子資料夾。
    pub recursive: bool,
    #[serde(with = "named")]
    pub sensitivity: Sensitivity,
    /// 群組的排列方式。
    #[serde(with = "named")]
    pub order: GroupOrder,
    /// 移走標記刪除的檔案的方式。
    #[serde(with = "named")]
    pub disposal: DisposalMethod,
    /// 上次分析的資料夾。
    pub last_folder: Option<PathBuf>,
    /// 淺色、深色或跟隨系統。
    #[serde(with = "named")]
    pub appearance: Appearance,
    /// 介面語言。
    #[serde(with = "named")]
    pub language: Language,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            recursive: true,
            sensitivity: Sensitivity::default(),
            order: GroupOrder::default(),
            disposal: DisposalMethod::default(),
            last_folder: None,
            appearance: Appearance::default(),
            language: Language::default(),
        }
    }
}

impl Settings {
    /// 讀取設定；沒有設定檔或無法讀取時使用預設值。
    pub fn load() -> Self {
        paths::settings()
            .map(|path| Self::load_from(&path))
            .unwrap_or_default()
    }

    /// 寫入設定檔。找不到存放設定的資料夾時不做任何事。
    pub fn save(&self) -> io::Result<()> {
        match paths::settings() {
            Some(path) => self.save_to(&path),
            None => Ok(()),
        }
    }

    fn load_from(path: &Path) -> Self {
        fs::read(path)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// 先寫到暫存檔再改名，寫到一半中斷時不會留下損毀的設定檔。
    fn save_to(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let json = serde_json::to_vec_pretty(self).map_err(io::Error::other)?;
        let temp = path.with_extension("tmp");
        let result = fs::write(&temp, json).and_then(|()| fs::rename(&temp, path));
        if result.is_err() {
            let _ = fs::remove_file(&temp);
        }
        result
    }
}

/// 以名稱存檔的列舉值。不直接存 Rust 的變體名稱，改名時設定檔不受影響。
trait Named: Copy + Default + PartialEq + 'static {
    const NAMES: &'static [(Self, &'static str)];
}

impl Named for Sensitivity {
    const NAMES: &'static [(Self, &'static str)] = &[
        (Sensitivity::Strict, "strict"),
        (Sensitivity::Normal, "normal"),
        (Sensitivity::Loose, "loose"),
    ];
}

impl Named for DisposalMethod {
    const NAMES: &'static [(Self, &'static str)] = &[
        (DisposalMethod::RecycleBin, "recycle-bin"),
        (DisposalMethod::DuplicatesFolder, "duplicates-folder"),
    ];
}

impl Named for Appearance {
    const NAMES: &'static [(Self, &'static str)] = &[
        (Appearance::System, "system"),
        (Appearance::Light, "light"),
        (Appearance::Dark, "dark"),
    ];
}

/// 存語系代碼，與 rust-i18n、gpui-component 使用的相同。
impl Named for Language {
    const NAMES: &'static [(Self, &'static str)] = &[
        (
            Language::TraditionalChinese,
            Language::TraditionalChinese.locale(),
        ),
        (Language::English, Language::English.locale()),
        (Language::Japanese, Language::Japanese.locale()),
    ];
}

impl Named for GroupOrder {
    const NAMES: &'static [(Self, &'static str)] = &[
        (GroupOrder::Kind, "kind"),
        (GroupOrder::Reclaimable, "reclaimable"),
        (GroupOrder::Count, "count"),
        (GroupOrder::Path, "path"),
    ];
}

/// `#[serde(with = "named")]`：寫入名稱；讀到不認得的名稱時使用預設值。
mod named {
    use super::*;

    pub fn serialize<T: Named, S: Serializer>(value: &T, serializer: S) -> Result<S::Ok, S::Error> {
        let name = T::NAMES
            .iter()
            .find(|(known, _)| known == value)
            .map(|(_, name)| *name)
            .unwrap_or_default();
        serializer.serialize_str(name)
    }

    pub fn deserialize<'de, T: Named, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<T, D::Error> {
        let name = serde_json::Value::deserialize(deserializer)?;
        Ok(T::NAMES
            .iter()
            .find(|(_, known)| name.as_str() == Some(*known))
            .map(|(value, _)| *value)
            .unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn saves_and_loads() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("設定/settings.json");
        let settings = Settings {
            recursive: false,
            sensitivity: Sensitivity::Loose,
            order: GroupOrder::Reclaimable,
            disposal: DisposalMethod::DuplicatesFolder,
            last_folder: Some(PathBuf::from("F:/照片")),
            appearance: Appearance::Dark,
            language: Language::Japanese,
        };
        settings.save_to(&path).unwrap();
        assert_eq!(Settings::load_from(&path), settings);

        let json = fs::read_to_string(&path).unwrap();
        assert!(json.contains("\"sensitivity\": \"loose\""), "{json}");
        assert!(json.contains("\"order\": \"reclaimable\""), "{json}");
        assert!(
            json.contains("\"disposal\": \"duplicates-folder\""),
            "{json}"
        );
        assert!(json.contains("\"appearance\": \"dark\""), "{json}");
        assert!(json.contains("\"language\": \"ja\""), "{json}");
    }

    #[test]
    fn missing_or_unknown_values_fall_back_to_defaults() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("settings.json");
        assert_eq!(Settings::load_from(&path), Settings::default());

        fs::write(
            &path,
            r#"{ "recursive": false, "sensitivity": "extreme", "order": 3, "appearance": "sepia", "language": "xx", "future": 1 }"#,
        )
        .unwrap();
        let loaded = Settings::load_from(&path);
        assert!(!loaded.recursive);
        assert_eq!(loaded.sensitivity, Sensitivity::default());
        assert_eq!(loaded.order, GroupOrder::default());
        assert_eq!(loaded.appearance, Appearance::default());
        assert_eq!(loaded.language, Language::default());

        fs::write(&path, b"not json").unwrap();
        assert_eq!(Settings::load_from(&path), Settings::default());
    }
}
