//! 在終端機的同一行顯示進度。輸出被導向檔案時不顯示。

use std::io::{IsTerminal, Write};
use std::sync::Mutex;
use std::time::{Duration, Instant};

use pxcheck_core::Progress;

use crate::report;

const INTERVAL: Duration = Duration::from_millis(100);

pub struct ProgressLine {
    enabled: bool,
    /// 上次輸出的時間與長度（用來清除舊內容）。
    state: Mutex<(Option<Instant>, usize)>,
}

impl ProgressLine {
    pub fn new() -> Self {
        Self {
            enabled: std::io::stderr().is_terminal(),
            state: Mutex::new((None, 0)),
        }
    }

    /// 可從多個執行緒呼叫；每 100ms 最多更新一次，階段切換時立即更新。
    pub fn update(&self, progress: Progress) {
        if !self.enabled {
            return;
        }
        let mut state = self.state.lock().unwrap();
        let (last, width) = &mut *state;
        let force = matches!(
            progress,
            Progress::Grouping | Progress::Hashing { done: 0, .. }
        );
        if !force && last.is_some_and(|last| last.elapsed() < INTERVAL) {
            return;
        }
        *last = Some(Instant::now());

        let text = report::progress(progress);
        let mut stderr = std::io::stderr().lock();
        let _ = write!(
            stderr,
            "\r{}{}",
            text,
            " ".repeat(width.saturating_sub(text.len()))
        );
        let _ = stderr.flush();
        *width = text.len();
    }

    /// 清除進度行。
    pub fn finish(&self) {
        if !self.enabled {
            return;
        }
        let width = self.state.lock().unwrap().1;
        let mut stderr = std::io::stderr().lock();
        let _ = write!(stderr, "\r{}\r", " ".repeat(width));
        let _ = stderr.flush();
    }
}
