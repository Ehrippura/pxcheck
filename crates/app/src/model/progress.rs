//! 背景分析的進度轉送：分析在其他執行緒回報，介面定時讀取最新的進度。

use std::sync::Mutex;

use pxcheck_core::Progress;

/// 保存最新進度。回報可能來自多個執行緒，讀取時只需要最新的一筆。
#[derive(Debug, Default)]
pub struct ProgressRelay {
    latest: Mutex<Option<Progress>>,
}

impl ProgressRelay {
    pub fn report(&self, progress: Progress) {
        let mut latest = self.latest.lock().unwrap_or_else(|err| err.into_inner());
        // 多個執行緒同時回報時可能亂序，不讓完成數倒退
        if let (Some(Progress::Hashing { done: old, .. }), Progress::Hashing { done: new, .. }) =
            (*latest, progress)
            && new < old
        {
            return;
        }
        *latest = Some(progress);
    }

    pub fn latest(&self) -> Option<Progress> {
        *self.latest.lock().unwrap_or_else(|err| err.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_latest_and_ignores_out_of_order_counts() {
        let relay = ProgressRelay::default();
        assert_eq!(relay.latest(), None);

        relay.report(Progress::Scanning { found: 3 });
        relay.report(Progress::Hashing { done: 5, total: 10 });
        relay.report(Progress::Hashing { done: 4, total: 10 });
        assert_eq!(
            relay.latest(),
            Some(Progress::Hashing { done: 5, total: 10 })
        );

        relay.report(Progress::Grouping);
        assert_eq!(relay.latest(), Some(Progress::Grouping));
    }
}
