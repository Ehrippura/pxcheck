//! 把模型與比對核心的型別翻譯成目前語系的文字。畫面上的文字都經過這裡或 `t!`。

use std::io;

use pxcheck_core::{
    DisposeError, FailureKind, GroupKind, GroupMember, GroupOrder, Progress, RestoreError,
    Sensitivity, Transform,
};
use rust_i18n::t;

use crate::i18n::platform_key;
use crate::model::{
    Appearance, DisposalMethod, GroupMarks, Language, LogStatus, ScanError, ScanResults,
};

/// 常見的 I/O 錯誤使用自己的翻譯，不直接顯示作業系統的訊息，
/// 因為那會跟著系統語言（例如日文 Windows 會顯示日文）。
pub fn scan_error(error: &ScanError) -> String {
    match error {
        ScanError::Dialog(detail) => t!("error.dialog", detail = detail).into_owned(),
        ScanError::Io(err) => match err.kind() {
            io::ErrorKind::NotFound => t!("error.not_found").into_owned(),
            io::ErrorKind::PermissionDenied => t!("error.permission_denied").into_owned(),
            _ => t!("error.io", detail = err).into_owned(),
        },
    }
}

pub fn appearance(appearance: Appearance) -> String {
    match appearance {
        Appearance::System => t!("appearance.system"),
        Appearance::Light => t!("appearance.light"),
        Appearance::Dark => t!("appearance.dark"),
    }
    .into_owned()
}

/// 語言以它自己的名稱顯示（例如英文介面中也顯示「日本語」），看不懂目前的語言也找得到。
pub fn language(language: Language) -> String {
    t!("language.name", locale = language.locale()).into_owned()
}

pub fn group_order(order: GroupOrder) -> String {
    match order {
        GroupOrder::Kind => t!("order.kind"),
        GroupOrder::Reclaimable => t!("order.reclaimable"),
        GroupOrder::Count => t!("order.count"),
        GroupOrder::Path => t!("order.path"),
    }
    .into_owned()
}

pub fn failure_reason(kind: &FailureKind) -> String {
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

/// 移走方式的名稱，用在選項上。
pub fn disposal_method(method: DisposalMethod) -> String {
    match method {
        DisposalMethod::RecycleBin => t!(platform_key("method.recycle_bin")),
        DisposalMethod::DuplicatesFolder => t!("method.duplicates_folder"),
    }
    .into_owned()
}

/// 移走檔案的按鈕文字，例如「移到資源回收筒」（macOS 與 Linux 為「移到垃圾桶」）。
pub fn disposal_action(method: DisposalMethod) -> String {
    match method {
        DisposalMethod::RecycleBin => t!(platform_key("method.recycle_bin_action")),
        DisposalMethod::DuplicatesFolder => t!("method.duplicates_folder_action"),
    }
    .into_owned()
}

pub fn disposal_progress(method: DisposalMethod, done: usize, total: usize) -> String {
    match method {
        DisposalMethod::RecycleBin => {
            t!(
                platform_key("progress.disposing"),
                done = done,
                total = total
            )
        }
        DisposalMethod::DuplicatesFolder => {
            t!("progress.disposing_folder", done = done, total = total)
        }
    }
    .into_owned()
}

/// 沒有放回原處的原因。
pub fn restore_error(error: &RestoreError) -> String {
    match error {
        RestoreError::Occupied => t!("restore.occupied").into_owned(),
        RestoreError::Missing => t!(platform_key("restore.missing")).into_owned(),
        RestoreError::Unsupported => t!("restore.unsupported").into_owned(),
        RestoreError::Failed(detail) => t!("restore.failed_detail", detail = detail).into_owned(),
    }
}

/// 沒有移走的原因。平台的錯誤說明可能是系統語言，只附在後面。
pub fn dispose_error(error: &DisposeError) -> String {
    match error {
        DisposeError::NotFound => t!("dispose.not_found").into_owned(),
        DisposeError::Changed => t!("dispose.changed").into_owned(),
        DisposeError::NoKeptFile => t!("dispose.no_kept_file").into_owned(),
        DisposeError::Io(err) if err.kind() == io::ErrorKind::PermissionDenied => {
            t!("dispose.permission_denied").into_owned()
        }
        DisposeError::Io(err) => t!("dispose.io", detail = err).into_owned(),
        DisposeError::Failed(detail) => t!("dispose.failed", detail = detail).into_owned(),
    }
}

pub fn log_status(status: &LogStatus) -> String {
    match status {
        LogStatus::Written(path) => t!("result.log", path = path.display()).into_owned(),
        LogStatus::NoLocation => t!("result.log_no_location").into_owned(),
        LogStatus::Failed(path, err) => {
            t!("result.log_failed", path = path.display(), detail = err).into_owned()
        }
    }
}

/// 群組清單中顯示的處理狀態；還沒處理時為 `None`。
pub fn group_marks(marks: GroupMarks) -> Option<String> {
    if marks.deleting > 0 {
        Some(t!("list.deleting", count = marks.deleting).into_owned())
    } else if marks.marked == marks.total {
        Some(t!("list.all_kept").into_owned())
    } else if marks.marked > 0 {
        Some(
            t!(
                "list.partly_marked",
                marked = marks.marked,
                total = marks.total
            )
            .into_owned(),
        )
    } else {
        None
    }
}

/// 分析的進度，以及能算出比例時的完成比例（0.0 ~ 1.0）。
pub fn progress_fraction(progress: Option<Progress>) -> Option<f32> {
    match progress {
        Some(Progress::Hashing { done, total }) if total > 0 => Some(done as f32 / total as f32),
        _ => None,
    }
}

pub fn progress(progress: Option<Progress>) -> String {
    match progress {
        None => t!("progress.starting").into_owned(),
        Some(Progress::Scanning { found }) => t!("progress.scanning", found = found).into_owned(),
        Some(Progress::Hashing { done, total }) => {
            t!("progress.hashing", done = done, total = total).into_owned()
        }
        Some(Progress::Grouping) => t!("progress.grouping").into_owned(),
    }
}

pub fn group_kind(kind: GroupKind) -> String {
    match kind {
        GroupKind::Identical => t!("group.identical").into_owned(),
        GroupKind::Similar => t!("group.similar").into_owned(),
    }
}

/// 成員與建議保留那張的關係。`is_keep` 為 true 時就是建議保留的那張。
pub fn member_relation(member: &GroupMember, is_keep: bool, results: &ScanResults) -> String {
    if is_keep {
        return t!("member.keep").into_owned();
    }
    if member.identical_to_keep {
        return t!("member.identical").into_owned();
    }
    match member.distance {
        Some(distance) => t!(
            "member.similar",
            percent = (results.similarity(distance) * 100.0).round(),
            distance = distance
        )
        .into_owned(),
        None => t!("member.undecodable").into_owned(),
    }
}

/// 旋轉、翻轉後才相似時，說明這張是建議保留的那張經過什麼轉換的版本，例如「順時針轉 90°的版本」。
pub fn member_orientation(member: &GroupMember) -> Option<String> {
    let transform = transform(member.transform.inverse())?;
    Some(t!("member.orientation", transform = transform).into_owned())
}

/// 旋轉、翻轉的說明；不必轉換時為 `None`。
fn transform(transform: Transform) -> Option<String> {
    let text = match transform {
        Transform::Identity => return None,
        Transform::Rotate90 => t!("transform.rotate90"),
        Transform::Rotate180 => t!("transform.rotate180"),
        Transform::Rotate270 => t!("transform.rotate270"),
        Transform::FlipHorizontal => t!("transform.flip_horizontal"),
        Transform::FlipVertical => t!("transform.flip_vertical"),
        Transform::Rotate90FlipHorizontal => t!("transform.rotate90_flip_horizontal"),
        Transform::Rotate270FlipHorizontal => t!("transform.rotate270_flip_horizontal"),
    };
    Some(text.into_owned())
}

pub fn sensitivity(sensitivity: Sensitivity) -> String {
    match sensitivity {
        Sensitivity::Strict => t!("sensitivity.strict").into_owned(),
        Sensitivity::Normal => t!("sensitivity.normal").into_owned(),
        Sensitivity::Loose => t!("sensitivity.loose").into_owned(),
    }
}

pub fn sensitivity_tip(sensitivity: Sensitivity) -> String {
    match sensitivity {
        Sensitivity::Strict => t!("sensitivity.strict_tip").into_owned(),
        Sensitivity::Normal => t!("sensitivity.normal_tip").into_owned(),
        Sensitivity::Loose => t!("sensitivity.loose_tip").into_owned(),
    }
}

/// 1024 進位，保留一位小數。單位是國際通用的符號，不需翻譯。
pub fn size(bytes: u64) -> String {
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
        assert_eq!(size(0), "0 B");
        assert_eq!(size(1023), "1023 B");
        assert_eq!(size(1024), "1.0 KB");
        assert_eq!(size(1536 * 1024), "1.5 MB");
        assert_eq!(size(3 * 1024 * 1024 * 1024), "3.0 GB");
    }
}
