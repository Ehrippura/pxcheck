//! 操作記錄：每處理一個檔案就附加一行，事後可以查到移走了哪些檔案、移到哪裡。
//!
//! 格式為 tab 分隔的純文字，一行一個檔案（以下的 `\t` 代表 tab）：
//!
//! ```text
//! 時間\t方式\t結果\t大小\t路徑[\t原因]
//! 2026-12-19T10:22:33+08:00\trecycle-bin\tok\t3145728\tF:\照片\a.jpg
//! 2026-12-19T10:22:34+08:00\trecycle-bin\tskipped\t1048576\tF:\照片\b.jpg\tfile changed after it was analyzed
//! ```
//!
//! 結果為 `ok`（已移走）、`skipped`（檢查後沒有處理）或 `failed`（移動失敗）。
//! 欄位中的控制字元（tab、換行等）寫成 `\u{9}` 的形式，讓每一行都能正確切開。
//! 記錄是給人與工具查詢用的，不翻譯。

use std::fmt::Write as _;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

use crate::dispose::DisposeError;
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
        result: &Result<(), DisposeError>,
    ) -> io::Result<()> {
        let time = jiff::ZonedDateTime::now()
            .strftime("%Y-%m-%dT%H:%M:%S%:z")
            .to_string();
        self.file
            .write_all(line(&time, method, file, result).as_bytes())
    }
}

fn line(time: &str, method: &str, file: &ImageFile, result: &Result<(), DisposeError>) -> String {
    let (status, reason) = match result {
        Ok(()) => ("ok", None),
        Err(DisposeError::Failed(detail)) => ("failed", Some(detail.clone())),
        Err(err) => ("skipped", Some(err.to_string())),
    };
    let mut line = format!(
        "{time}\t{method}\t{status}\t{}\t{}",
        file.size,
        escape(&file.path.display().to_string())
    );
    if let Some(reason) = reason {
        line.push('\t');
        line.push_str(&escape(&reason));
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

    #[test]
    fn formats_one_line_per_file() {
        let time = "2026-12-19T10:22:33+08:00";
        assert_eq!(
            line(time, "recycle-bin", &image("照片/a.jpg"), &Ok(())),
            format!(
                "{time}\trecycle-bin\tok\t1024\t{}\n",
                PathBuf::from("照片/a.jpg").display()
            )
        );
        assert!(
            line(
                time,
                "recycle-bin",
                &image("b.jpg"),
                &Err(DisposeError::Changed)
            )
            .ends_with("\tskipped\t1024\tb.jpg\tfile changed after it was analyzed\n")
        );
        assert!(
            line(
                time,
                "recycle-bin",
                &image("c.jpg"),
                &Err(DisposeError::Failed("in use".into()))
            )
            .ends_with("\tfailed\t1024\tc.jpg\tin use\n")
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
            .record("test", &image("a.jpg"), &Ok(()))
            .unwrap();
        ActionLog::open(&path)
            .unwrap()
            .record("test", &image("b.jpg"), &Ok(()))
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
