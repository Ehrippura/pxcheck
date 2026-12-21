//! 命令列參數解析。

use std::ffi::OsString;
use std::path::PathBuf;

use pxcheck_core::perceptual::{self, PerceptualHasher};
use pxcheck_core::{AnalyzeOptions, ScanOptions};

/// 可用的語言（rust-i18n 的語系代碼）。第一個是預設語言，也是缺少翻譯時的後備語系
/// （見 `main.rs` 的 `i18n!`）。不依作業系統語言決定。
pub const LANGUAGES: [&str; 3] = ["zh-TW", "en", "ja"];

#[derive(Debug, PartialEq, Eq)]
pub enum Command {
    Help,
    Analyze(AnalyzeArgs),
}

/// 解析後、尚未檢查演算法與門檻的參數。
#[derive(Debug, PartialEq, Eq)]
pub struct AnalyzeArgs {
    pub folder: PathBuf,
    pub recursive: bool,
    pub threshold: Option<u32>,
    /// 感知雜湊演算法識別碼；`None` 使用預設演算法。
    pub hasher: Option<String>,
    /// 雜湊快取檔。
    pub cache: Option<PathBuf>,
}

/// 檢查完成、可以直接執行的參數。
pub struct Resolved {
    pub folder: PathBuf,
    pub options: AnalyzeOptions,
    pub hasher: Box<dyn PerceptualHasher>,
    pub cache: Option<PathBuf>,
}

/// 參數錯誤，由呼叫端翻譯成訊息。
#[derive(Debug, PartialEq, Eq)]
pub enum ArgsError {
    MissingFolder,
    UnknownOption(String),
    ExtraArgument(String),
    /// 選項後面缺少值。
    MissingValue(String),
    InvalidThreshold(String),
    ThresholdOutOfRange {
        value: u32,
        max: u32,
    },
    UnknownHasher(String),
    UnknownLanguage(String),
}

/// 找出 `--lang` 指定的語言。要在解析其他參數前套用，參數的錯誤訊息才會是這個語言。
/// 沒有指定時為預設語言；指定多次時以最後一個為準。
pub fn language(args: &[OsString]) -> Result<&'static str, ArgsError> {
    let mut language = LANGUAGES[0];
    let mut args = args.iter();
    while let Some(arg) = args.next() {
        if arg == "--lang" {
            let value = args
                .next()
                .ok_or_else(|| ArgsError::MissingValue("--lang".into()))?
                .to_string_lossy();
            language = LANGUAGES
                .into_iter()
                .find(|known| *known == value)
                .ok_or_else(|| ArgsError::UnknownLanguage(value.into_owned()))?;
        }
    }
    Ok(language)
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, ArgsError> {
    let mut folder = None;
    let mut threshold = None;
    let mut hasher = None;
    let mut cache = None;
    let mut recursive = true;

    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--top-level") => recursive = false,
            Some(option @ ("-t" | "--threshold")) => {
                let value = next_value(&mut args, option)?;
                let parsed = value
                    .parse::<u32>()
                    .map_err(|_| ArgsError::InvalidThreshold(value))?;
                threshold = Some(parsed);
            }
            Some(option @ "--hasher") => hasher = Some(next_value(&mut args, option)?),
            Some(option @ "--cache") => {
                cache = Some(PathBuf::from(next_value(&mut args, option)?));
            }
            // 已由 `language` 處理，這裡只略過值
            Some(option @ "--lang") => {
                next_value(&mut args, option)?;
            }
            Some(option) if option.starts_with('-') && option.len() > 1 => {
                return Err(ArgsError::UnknownOption(option.to_string()));
            }
            _ if folder.is_none() => folder = Some(PathBuf::from(arg)),
            _ => return Err(ArgsError::ExtraArgument(arg.to_string_lossy().into_owned())),
        }
    }

    Ok(Command::Analyze(AnalyzeArgs {
        folder: folder.ok_or(ArgsError::MissingFolder)?,
        recursive,
        threshold,
        hasher,
        cache,
    }))
}

fn next_value(
    args: &mut impl Iterator<Item = OsString>,
    option: &str,
) -> Result<String, ArgsError> {
    args.next()
        .map(|value| value.to_string_lossy().into_owned())
        .ok_or_else(|| ArgsError::MissingValue(option.to_string()))
}

impl AnalyzeArgs {
    /// 選出演算法，並以該演算法的位元數檢查門檻。
    pub fn resolve(self) -> Result<Resolved, ArgsError> {
        let hasher = match &self.hasher {
            Some(id) => {
                perceptual::by_id(id).ok_or_else(|| ArgsError::UnknownHasher(id.clone()))?
            }
            None => perceptual::default_hasher(),
        };
        if let Some(value) = self.threshold {
            let max = hasher.bits();
            if value > max {
                return Err(ArgsError::ThresholdOutOfRange { value, max });
            }
        }
        Ok(Resolved {
            folder: self.folder,
            options: AnalyzeOptions {
                scan: ScanOptions {
                    recursive: self.recursive,
                    ..ScanOptions::default()
                },
                threshold: self.threshold,
            },
            hasher,
            cache: self.cache,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Command, ArgsError> {
        parse(args.iter().map(OsString::from))
    }

    fn analyze_args(args: &[&str]) -> AnalyzeArgs {
        match parse_strs(args).unwrap() {
            Command::Analyze(args) => args,
            Command::Help => panic!("expected analyze"),
        }
    }

    #[test]
    fn defaults_to_recursive_default_hasher_and_threshold() {
        let resolved = analyze_args(&["照片"]).resolve().unwrap();
        assert_eq!(resolved.folder, PathBuf::from("照片"));
        assert!(resolved.options.scan.recursive);
        assert_eq!(resolved.options.threshold, None);
        assert_eq!(resolved.hasher.id(), perceptual::default_hasher().id());
    }

    #[test]
    fn parses_options_in_any_order() {
        let args = analyze_args(&[
            "-t",
            "4",
            "dir",
            "--top-level",
            "--hasher",
            "dhash",
            "--cache",
            "快取.bin",
        ]);
        assert_eq!(
            args,
            AnalyzeArgs {
                folder: PathBuf::from("dir"),
                recursive: false,
                threshold: Some(4),
                hasher: Some("dhash".into()),
                cache: Some(PathBuf::from("快取.bin")),
            }
        );
        let resolved = args.resolve().unwrap();
        assert_eq!(resolved.hasher.id(), "dhash");
        assert_eq!(resolved.options.threshold, Some(4));
    }

    #[test]
    fn rejects_bad_input() {
        assert_eq!(parse_strs(&[]), Err(ArgsError::MissingFolder));
        assert_eq!(
            parse_strs(&["--nope", "dir"]),
            Err(ArgsError::UnknownOption("--nope".into()))
        );
        assert_eq!(
            parse_strs(&["a", "b"]),
            Err(ArgsError::ExtraArgument("b".into()))
        );
        assert_eq!(
            parse_strs(&["-t", "abc", "dir"]),
            Err(ArgsError::InvalidThreshold("abc".into()))
        );
        assert_eq!(
            parse_strs(&["dir", "-t"]),
            Err(ArgsError::MissingValue("-t".into()))
        );
        assert_eq!(parse_strs(&["dir", "-h"]), Ok(Command::Help));
    }

    fn language_of(args: &[&str]) -> Result<&'static str, ArgsError> {
        let args: Vec<_> = args.iter().map(OsString::from).collect();
        language(&args)
    }

    #[test]
    fn picks_the_language_before_other_arguments() {
        assert_eq!(language_of(&["dir"]), Ok("zh-TW"));
        assert_eq!(language_of(&["--lang", "en", "--nope"]), Ok("en"));
        assert_eq!(
            language_of(&["--lang", "en", "dir", "--lang", "ja"]),
            Ok("ja")
        );
        assert_eq!(
            language_of(&["--lang", "fr", "dir"]),
            Err(ArgsError::UnknownLanguage("fr".into()))
        );
        assert_eq!(
            language_of(&["dir", "--lang"]),
            Err(ArgsError::MissingValue("--lang".into()))
        );
        // 其他參數的解析略過 --lang 與它的值
        assert_eq!(
            analyze_args(&["--lang", "en", "dir"]).folder,
            PathBuf::from("dir")
        );
    }

    #[test]
    fn resolve_checks_hasher_and_threshold_range() {
        assert_eq!(
            analyze_args(&["dir", "--hasher", "nope"]).resolve().err(),
            Some(ArgsError::UnknownHasher("nope".into()))
        );
        let bits = perceptual::default_hasher().bits();
        assert_eq!(
            analyze_args(&["dir", "-t", &(bits + 1).to_string()])
                .resolve()
                .err(),
            Some(ArgsError::ThresholdOutOfRange {
                value: bits + 1,
                max: bits
            })
        );
        assert!(
            analyze_args(&["dir", "-t", &bits.to_string()])
                .resolve()
                .is_ok()
        );
    }
}
