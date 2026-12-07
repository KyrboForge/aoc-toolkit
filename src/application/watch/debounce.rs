use std::time::{Duration, Instant};

/// Trailing debounce: any number of changes coalesce into one signal once no
/// further change arrives for the quiet period.
pub(crate) struct Debounce {
    quiet: Duration,
    deadline: Option<Instant>,
}

impl Debounce {
    pub(crate) fn new(quiet: Duration) -> Self {
        Self {
            quiet,
            deadline: None,
        }
    }

    pub(crate) fn record(&mut self, now: Instant) {
        self.deadline = Some(now + self.quiet);
    }

    pub(crate) fn record_if_idle(&mut self, now: Instant) {
        self.deadline.get_or_insert(now + self.quiet);
    }

    /// Returns `true` once per burst, after it has settled.
    pub(crate) fn settled(&mut self, now: Instant) -> bool {
        let settled = self.deadline.is_some_and(|deadline| now >= deadline);
        if settled {
            self.deadline = None;
        }
        settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn coalesces_a_burst_and_fires_once_after_the_quiet_period() {
        let quiet = Duration::from_millis(300);
        let start = Instant::now();
        let at = |millis| start + Duration::from_millis(millis);
        let mut debounce = Debounce::new(quiet);
        assert!(!debounce.settled(at(1_000)));

        debounce.record(at(0));
        debounce.record(at(200));
        assert!(!debounce.settled(at(300)));
        assert!(!debounce.settled(at(499)));
        assert!(debounce.settled(at(500)));
        assert!(!debounce.settled(at(900)));
    }
}
