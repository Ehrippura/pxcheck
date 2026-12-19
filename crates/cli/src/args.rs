//! 命令列參數解析。

use std::ffi::OsString;
use std::path::PathBuf;

use pxcheck_core::{AnalyzeOptions, DEFAULT_THRESHOLD, PerceptualHash, ScanOptions};

#[derive(Debug, PartialEq)]
pub enum Command {
    Help,
    Analyze {
        folder: PathBuf,
        options: AnalyzeOptions,
    },
}

/// 參數錯誤，由呼叫端翻譯成訊息。
#[derive(Debug, PartialEq, Eq)]
pub enum ArgsError {
    MissingFolder,
    UnknownOption(String),
    ExtraArgument(String),
    InvalidThreshold(String),
}

pub fn parse(args: impl IntoIterator<Item = OsString>) -> Result<Command, ArgsError> {
    let mut folder = None;
    let mut threshold = DEFAULT_THRESHOLD;
    let mut recursive = true;

    let mut args = args.into_iter();
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("-h" | "--help") => return Ok(Command::Help),
            Some("--top-level") => recursive = false,
            Some("-t" | "--threshold") => {
                let value = args.next().unwrap_or_default();
                threshold = parse_threshold(&value.to_string_lossy())?;
            }
            Some(option) if option.starts_with('-') && option.len() > 1 => {
                return Err(ArgsError::UnknownOption(option.to_string()));
            }
            _ if folder.is_none() => folder = Some(PathBuf::from(arg)),
            _ => return Err(ArgsError::ExtraArgument(arg.to_string_lossy().into_owned())),
        }
    }

    let folder = folder.ok_or(ArgsError::MissingFolder)?;
    Ok(Command::Analyze {
        folder,
        options: AnalyzeOptions {
            scan: ScanOptions { recursive },
            threshold,
        },
    })
}

fn parse_threshold(value: &str) -> Result<u32, ArgsError> {
    value
        .parse::<u32>()
        .ok()
        .filter(|&threshold| threshold <= PerceptualHash::BITS)
        .ok_or_else(|| ArgsError::InvalidThreshold(value.to_string()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse_strs(args: &[&str]) -> Result<Command, ArgsError> {
        parse(args.iter().map(OsString::from))
    }

    fn analyze_options(command: Command) -> (PathBuf, AnalyzeOptions) {
        match command {
            Command::Analyze { folder, options } => (folder, options),
            Command::Help => panic!("expected analyze"),
        }
    }

    #[test]
    fn defaults_to_recursive_with_default_threshold() {
        let (folder, options) = analyze_options(parse_strs(&["照片"]).unwrap());
        assert_eq!(folder, PathBuf::from("照片"));
        assert!(options.scan.recursive);
        assert_eq!(options.threshold, DEFAULT_THRESHOLD);
    }

    #[test]
    fn parses_options_in_any_order() {
        let (folder, options) =
            analyze_options(parse_strs(&["-t", "4", "dir", "--top-level"]).unwrap());
        assert_eq!(folder, PathBuf::from("dir"));
        assert!(!options.scan.recursive);
        assert_eq!(options.threshold, 4);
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
            parse_strs(&["-t", "65", "dir"]),
            Err(ArgsError::InvalidThreshold("65".into()))
        );
        assert_eq!(
            parse_strs(&["dir", "-t"]),
            Err(ArgsError::InvalidThreshold("".into()))
        );
        assert_eq!(parse_strs(&["dir", "-h"]), Ok(Command::Help));
    }
}
