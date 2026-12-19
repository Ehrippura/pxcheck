//! 操作記錄：每處理一個檔案就附加一行，事後可以查到移走了哪些檔案、移到哪裡。
//!
//! 格式為 tab 分隔的純文字，一行一個檔案（以下的 `\t` 代表 tab）：
//!
//! ```text
//! 時間\t方式\t結果\t大小\t路徑[\t說明]
//! 2026-12-19T10:22:33+08:00\trecycle-bin\tok\t3145728\tF:\照片\a.jpg
//! 2026-12-19T10:22:34+08:00\trecycle-bin\tskipped\t1048576\tF:\照片\b.jpg\tfile changed after it was analyzed
//! 2026-12-19T10:22:35+08:00\tmove-to-folder\tok\t2097152\tF:\照片\c.jpg\tF:\照片\_duplicates\c.jpg
//! 2026-12-19T10:30:00+08:00\tmove-to-folder\trestored\t2097152\tF:\照片\c.jpg\tF:\照片\_duplicates\c.jpg
//! ```
//!
//! 結果：
//! - `ok`：已移走。說明是移到的位置（資源回收筒沒有）。
//! - `skipped`：檢查後沒有處理；`failed`：移動失敗。說明是原因。
//! - `restored`：已放回原處；`restore-failed`：沒有放回。說明是移到的位置或原因。
//!
//! 欄位中的控制字元（tab、換行等）寫成 `\u{9}` 的形式，讓每一行都能正確切開。
//! 記錄是給人與工具查詢用的，不翻譯。

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use crate::dispose::{DisposeError, Moved, RestoreError};
use crate::scan::ImageFile;

pub struct ActionLog {
    file: File,
    path: PathBuf,
}

impl ActionLog {
    /// 開啟記錄檔，不存在時建立（含上層資料夾），寫入時附加在最後。
    pub fn open(path: &Path) -> io::Result<Self> {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let file = OpenOptions::new().create(true).append(true).open(path)?;
        Ok(Self {
            file,
            path: path.to_path_buf(),
        })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// 寫入一個檔案的處理結果。每行直接寫入檔案，程式中途結束也不會遺失已寫的記錄。
    pub fn record(
        &mut self,
        method: &str,
        file: &ImageFile,
        result: &Result<Option<PathBuf>, DisposeError>,
    ) -> io::Result<()> {
        let (status, detail) = disposal_status(result);
        self.write(&line(&now(), method, status, file, detail))
    }

    /// 寫入一個檔案放回原處的結果。
    pub fn record_restore(
        &mut self,
        method: &str,
        moved: &Moved,
        result: &Result<(), RestoreError>,
    ) -> io::Result<()> {
        let (status, detail) = restore_status(moved, result);
        self.write(&line(&now(), method, status, &moved.file, detail))
    }

    fn write(&mut self, line: &str) -> io::Result<()> {
        self.file.write_all(line.as_bytes())
    }
}

/// 移走一個檔案的結果與說明。
fn disposal_status(
    result: &Result<Option<PathBuf>, DisposeError>,
) -> (&'static str, Option<String>) {
    match result {
        Ok(destination) => (
            "ok",
            destination.as_ref().map(|path| path.display().to_string()),
        ),
        Err(DisposeError::Failed(detail)) => ("failed", Some(detail.clone())),
        Err(err) => ("skipped", Some(err.to_string())),
    }
}

/// 放回一個檔案的結果與說明。
fn restore_status(
    moved: &Moved,
    result: &Result<(), RestoreError>,
) -> (&'static str, Option<String>) {
    match result {
        Ok(()) => (
            "restored",
            moved
                .destination
                .as_ref()
                .map(|path| path.display().to_string()),
        ),
        Err(err) => ("restore-failed", Some(err.to_string())),
    }
}

fn now() -> String {
    jiff::ZonedDateTime::now()
        .strftime("%Y-%m-%dT%H:%M:%S%:z")
        .to_string()
}

fn line(
    time: &str,
    method: &str,
    status: &str,
    file: &ImageFile,
    detail: Option<String>,
) -> String {
    let mut line = format!(
        "{time}\t{method}\t{status}\t{}\t{}",
        file.size,
        escape(&file.path.display().to_string())
    );
    if let Some(detail) = detail {
        line.push('\t');
        line.push_str(&escape(&detail));
    }
    line.push('\n');
    line
}

fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() {
            let _ = write!(escaped, "\\u{{{:x}}}", u32::from(c));
        } else {
            escaped.push(c);
        }
    }
    escaped
}

#[cfg(test)]
mod tests {
    use super::*;

    fn image(path: &str) -> ImageFile {
        ImageFile {
            path: PathBuf::from(path),
            size: 1024,
            modified: None,
        }
    }

    fn disposal_line(file: &ImageFile, result: Result<Option<PathBuf>, DisposeError>) -> String {
        let (status, detail) = disposal_status(&result);
        line(TIME, "test", status, file, detail)
    }

    const TIME: &str = "2026-12-19T10:22:33+08:00";

    #[test]
    fn formats_one_line_per_file() {
        assert_eq!(
            disposal_line(&image("照片/a.jpg"), Ok(None)),
            format!(
                "{TIME}\ttest\tok\t1024\t{}\n",
                PathBuf::from("照片/a.jpg").display()
            )
        );
        assert!(
            disposal_line(&image("b.jpg"), Ok(Some(PathBuf::from("dup.jpg"))))
                .ends_with("\tok\t1024\tb.jpg\tdup.jpg\n")
        );
        assert!(
            disposal_line(&image("c.jpg"), Err(DisposeError::Changed))
                .ends_with("\tskipped\t1024\tc.jpg\tfile changed after it was analyzed\n")
        );
        assert!(
            disposal_line(&image("d.jpg"), Err(DisposeError::Failed("in use".into())))
                .ends_with("\tfailed\t1024\td.jpg\tin use\n")
        );

        let moved = Moved {
            file: image("e.jpg"),
            destination: Some(PathBuf::from("dup.jpg")),
            at: std::time::SystemTime::UNIX_EPOCH,
        };
        let (status, detail) = restore_status(&moved, &Ok(()));
        assert!(
            line(TIME, "test", status, &moved.file, detail)
                .ends_with("\trestored\t1024\te.jpg\tdup.jpg\n")
        );
        let (status, detail) = restore_status(&moved, &Err(RestoreError::Occupied));
        assert!(
            line(TIME, "test", status, &moved.file, detail)
                .contains("\trestore-failed\t1024\te.jpg\t")
        );
    }

    #[test]
    fn escapes_control_characters() {
        assert_eq!(escape("a\tb\nc"), "a\\u{9}b\\u{a}c");
        assert_eq!(escape(r"F:\照片\a.jpg"), r"F:\照片\a.jpg");
    }

    #[test]
    fn appends_to_existing_log() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("nested").join("actions.log");
        ActionLog::open(&path)
            .unwrap()
            .record("test", &image("a.jpg"), &Ok(None))
            .unwrap();
        ActionLog::open(&path)
            .unwrap()
            .record("test", &image("b.jpg"), &Ok(None))
            .unwrap();

        let text = fs::read_to_string(&path).unwrap();
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(lines.len(), 2);
        assert!(lines[0].ends_with("a.jpg"));
        assert!(lines[1].ends_with("b.jpg"));
        // 時間含時區，例如 2026-12-19T10:22:33+08:00
        let time = lines[0].split('\t').next().unwrap();
        assert_eq!(time.len(), "2026-12-19T10:22:33+08:00".len(), "{time}");
    }
}
