//! 把分析結果與錯誤轉成目前語系的文字。

use std::fmt::Write as _;
use std::io;
use std::path::Path;

use pxcheck_core::{
    Analysis, AnalyzeOptions, Error, FailureKind, Group, GroupKind, Progress, similarity,
};
use rust_i18n::t;

use crate::args::ArgsError;

pub fn usage() -> String {
    t!("usage", threshold = pxcheck_core::DEFAULT_THRESHOLD).into_owned()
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
        ArgsError::InvalidThreshold(value) => {
            t!("error.invalid_threshold", value = value).into_owned()
        }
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
    let threshold = options.threshold;
    let scope = if options.scan.recursive {
        t!("summary.options_recursive", threshold = threshold)
    } else {
        t!("summary.options_top_level", threshold = threshold)
    };
    let _ = writeln!(
        out,
        "{}（{scope}）",
        t!("summary.folder", path = root.display())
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
                "  {}：{}",
                relative(root, &failure.path),
                failure_reason(&failure.kind)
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
            match member.distance {
                Some(distance) => t!(
                    "member.similar",
                    percent = (similarity(distance) * 100.0).round(),
                    distance = distance
                )
                .into_owned(),
                None => t!("member.undecodable").into_owned(),
            }
        };
        let _ = writeln!(
            out,
            "  {marker} {dimensions} · {} · {}（{note}）",
            format_size(image.file.size),
            relative(root, &image.file.path)
        );
    }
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
}
