//! 把分析結果與錯誤轉成目前語系的文字。

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use pxcheck_core::perceptual;
use pxcheck_core::{
    Analysis, AnalyzeOptions, Error, FailureKind, Group, GroupKind, GroupMember, Progress,
    Transform,
};
use rust_i18n::t;

use crate::args::{ArgsError, LANGUAGES};

pub fn usage() -> String {
    t!(
        "usage",
        hashers = hasher_list(),
        languages = language_list()
    )
    .into_owned()
}

/// 可用的語言，例如「zh-TW、en、ja」。
fn language_list() -> String {
    LANGUAGES.join(&t!("separator"))
}

/// 內建演算法清單，例如「phash（預設，門檻 10）、dhash（門檻 12）」。
fn hasher_list() -> String {
    let default_id = perceptual::default_hasher().id();
    perceptual::builtin()
        .iter()
        .map(|hasher| {
            let key = if hasher.id() == default_id {
                "hasher.default_entry"
            } else {
                "hasher.entry"
            };
            t!(
                key,
                id = hasher.id(),
                threshold = hasher.default_threshold()
            )
            .into_owned()
        })
        .collect::<Vec<_>>()
        .join(&t!("separator"))
}

pub fn args_error(error: &ArgsError) -> String {
    match error {
        ArgsError::MissingFolder => t!("error.missing_folder").into_owned(),
        ArgsError::UnknownOption(option) => {
            t!("error.unknown_option", option = option).into_owned()
        }
        ArgsError::ExtraArgument(argument) => {
            t!("error.extra_argument", argument = argument).into_owned()
        }
        ArgsError::MissingValue(option) => t!("error.missing_value", option = option).into_owned(),
        ArgsError::InvalidThreshold(value) => {
            t!("error.invalid_threshold", value = value).into_owned()
        }
        ArgsError::ThresholdOutOfRange { value, max } => {
            t!("error.threshold_out_of_range", value = value, max = max).into_owned()
        }
        ArgsError::UnknownHasher(id) => {
            t!("error.unknown_hasher", id = id, hashers = hasher_list()).into_owned()
        }
        ArgsError::UnknownLanguage(language) => t!(
            "error.unknown_language",
            language = language,
            languages = language_list()
        )
        .into_owned(),
    }
}

pub fn analyze_error(error: &Error) -> String {
    match error {
        Error::Root { path, source } => {
            let path = path.display();
            match source.kind() {
                io::ErrorKind::NotFound => t!("error.root_not_found", path = path).into_owned(),
                io::ErrorKind::PermissionDenied => {
                    t!("error.root_permission_denied", path = path).into_owned()
                }
                _ => t!("error.root_io", path = path, detail = source).into_owned(),
            }
        }
        Error::Cancelled => t!("error.cancelled").into_owned(),
    }
}

pub fn cache_load_error(path: &Path, error: &io::Error) -> String {
    t!("error.cache_load", path = path.display(), detail = error).into_owned()
}

pub fn cache_save_error(path: &Path, error: &io::Error) -> String {
    t!("error.cache_save", path = path.display(), detail = error).into_owned()
}

pub fn progress(progress: Progress) -> String {
    match progress {
        Progress::Scanning { found } => t!("progress.scanning", found = found).into_owned(),
        Progress::Hashing { done, total } => {
            t!("progress.hashing", done = done, total = total).into_owned()
        }
        Progress::Grouping => t!("progress.grouping").into_owned(),
    }
}

/// 完整報告：摘要、各群組成員、無法處理的檔案。路徑以相對於 `root` 顯示。
pub fn analysis(root: &Path, options: &AnalyzeOptions, analysis: &Analysis) -> String {
    let mut out = String::new();
    let (hasher, threshold) = (analysis.hasher_id, analysis.threshold);
    let scope = if options.scan.recursive {
        t!(
            "summary.options_recursive",
            hasher = hasher,
            threshold = threshold
        )
    } else {
        t!(
            "summary.options_top_level",
            hasher = hasher,
            threshold = threshold
        )
    };
    let _ = writeln!(
        out,
        "{}",
        t!("summary.folder", path = root.display(), scope = scope)
    );

    if analysis.groups.is_empty() {
        let _ = writeln!(out, "{}", t!("summary.none"));
    } else {
        let _ = writeln!(
            out,
            "{}",
            t!(
                "summary.counts",
                images = analysis.images.len(),
                groups = analysis.groups.len()
            )
        );
    }
    if analysis.cached > 0 {
        let _ = writeln!(out, "{}", t!("summary.cached", count = analysis.cached));
    }

    for (number, group) in analysis.groups.iter().enumerate() {
        out.push('\n');
        write_group(&mut out, root, analysis, number + 1, group);
    }

    if !analysis.failures.is_empty() {
        let _ = writeln!(
            out,
            "\n{}",
            t!("failures.header", count = analysis.failures.len())
        );
        for failure in &analysis.failures {
            let _ = writeln!(
                out,
                "  {}",
                t!(
                    "failures.entry",
                    path = relative(root, &failure.path),
                    reason = failure_reason(&failure.kind)
                )
            );
        }
    }
    out
}

fn write_group(out: &mut String, root: &Path, analysis: &Analysis, number: usize, group: &Group) {
    let kind = match group.kind {
        GroupKind::Identical => t!("group.identical"),
        GroupKind::Similar => t!("group.similar"),
    };
    let _ = writeln!(
        out,
        "{}",
        t!(
            "group.header",
            number = number,
            kind = kind,
            count = group.members.len()
        )
    );

    for (position, member) in group.members.iter().enumerate() {
        let image = &analysis.images[member.index];
        let marker = if position == 0 { "★" } else { " " };
        let dimensions = match image.dimensions {
            Some((width, height)) => format!("{width}×{height}"),
            None => t!("member.undecodable").into_owned(),
        };
        let note = if position == 0 {
            t!("member.keep").into_owned()
        } else if member.identical_to_keep {
            t!("member.identical").into_owned()
        } else {
            similarity_note(analysis, member)
        };
        let _ = writeln!(
            out,
            "  {marker} {}",
            t!(
                "member.line",
                dimensions = dimensions,
                size = format_size(image.file.size),
                path = relative(root, &image.file.path),
                note = note
            )
        );
    }
}

/// 與建議保留那張的相似程度；旋轉、翻轉後才相似時，說明這張是建議保留的那張經過什麼轉換的版本。
fn similarity_note(analysis: &Analysis, member: &GroupMember) -> String {
    let Some(distance) = member.distance else {
        return t!("member.undecodable").into_owned();
    };
    let percent = (analysis.similarity(distance) * 100.0).round();
    let transform = match member.transform.inverse() {
        Transform::Identity => {
            return t!("member.similar", percent = percent, distance = distance).into_owned();
        }
        Transform::Rotate90 => t!("transform.rotate90"),
        Transform::Rotate180 => t!("transform.rotate180"),
        Transform::Rotate270 => t!("transform.rotate270"),
        Transform::FlipHorizontal => t!("transform.flip_horizontal"),
        Transform::FlipVertical => t!("transform.flip_vertical"),
        Transform::Rotate90FlipHorizontal => t!("transform.rotate90_flip_horizontal"),
        Transform::Rotate270FlipHorizontal => t!("transform.rotate270_flip_horizontal"),
    };
    t!(
        "member.similar_transformed",
        transform = transform,
        percent = percent,
        distance = distance
    )
    .into_owned()
}

fn failure_reason(kind: &FailureKind) -> String {
    match kind {
        FailureKind::Io(err) => match err.kind() {
            io::ErrorKind::NotFound => t!("failures.not_found").into_owned(),
            io::ErrorKind::PermissionDenied => t!("failures.permission_denied").into_owned(),
            _ => t!("failures.io", detail = err).into_owned(),
        },
        FailureKind::Unsupported(_) => t!("failures.unsupported").into_owned(),
        FailureKind::TooLarge => t!("failures.too_large").into_owned(),
        FailureKind::Corrupt(_) => t!("failures.corrupt").into_owned(),
    }
}

fn relative(root: &Path, path: &Path) -> String {
    path.strip_prefix(root)
        .unwrap_or(path)
        .display()
        .to_string()
}

/// 1024 進位，保留一位小數。
pub fn format_size(bytes: u64) -> String {
    const UNITS: [&str; 4] = ["KB", "MB", "GB", "TB"];
    if bytes < 1024 {
        return format!("{bytes} B");
    }
    let mut value = bytes as f64 / 1024.0;
    let mut unit = 0;
    while value >= 1024.0 && unit < UNITS.len() - 1 {
        value /= 1024.0;
        unit += 1;
    }
    format!("{value:.1} {}", UNITS[unit])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_sizes() {
        assert_eq!(format_size(0), "0 B");
        assert_eq!(format_size(1023), "1023 B");
        assert_eq!(format_size(1024), "1.0 KB");
        assert_eq!(format_size(1536), "1.5 KB");
        assert_eq!(format_size(3 * 1024 * 1024 + 300 * 1024), "3.3 MB");
    }

    /// 程式中以 t 巨集取用的每個 key 在每個語言都要有翻譯，避免 key 打錯或漏加。
    /// 依情況選擇、存在變數中的 key 另外列出。
    #[test]
    fn every_key_is_translated_in_every_language() {
        let src = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let mut keys = vec![
            "hasher.entry".to_string(),
            "hasher.default_entry".to_string(),
        ];
        for entry in std::fs::read_dir(src).unwrap() {
            let source = std::fs::read_to_string(entry.unwrap().path()).unwrap();
            for (start, _) in source.match_indices("t!(\"") {
                // 排除 format! 這類名稱以 t 結尾的巨集
                if source[..start].ends_with(|c: char| c.is_alphanumeric() || c == '_') {
                    continue;
                }
                let rest = &source[start + 4..];
                keys.push(rest[..rest.find('"').unwrap()].to_string());
            }
        }
        assert!(keys.len() > 30, "只找到 {} 個 key", keys.len());
        for language in LANGUAGES {
            for key in &keys {
                assert_ne!(
                    t!(key.as_str(), locale = language),
                    key.as_str(),
                    "{language} 缺少翻譯：{key}"
                );
            }
        }
    }

    /// 英文的訊息不夾雜中日文的全形標點。
    #[test]
    fn english_lines_use_ascii_punctuation() {
        let line = t!(
            "member.line",
            locale = "en",
            dimensions = "10×10",
            size = "1.0 KB",
            path = "a.jpg",
            note = "identical"
        );
        assert_eq!(line, "10×10 · 1.0 KB · a.jpg (identical)");
        let entry = t!(
            "failures.entry",
            locale = "en",
            path = "a.jpg",
            reason = "x"
        );
        assert_eq!(entry, "a.jpg: x");
    }
}
