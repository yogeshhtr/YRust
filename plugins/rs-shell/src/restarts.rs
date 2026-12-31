//! How often a program that keeps dying is started again.
use std::time::{Duration, Instant};

/// So many starts are allowed within `WINDOW`; rare crashes do not add up.
const MAX: u32 = 3;
const WINDOW: Duration = Duration::from_secs(120);
/// How long the desktop is left alone after that.
pub(crate) const PAUSE: Duration = Duration::from_secs(300);

/// How long a bar may run without its window: it loads slowly on a busy disk.
const SLOW_START: Duration = Duration::from_secs(60);

/// Whether a bar whose window is missing since `since` is only starting: starting it again does nothing while it runs.
pub(crate) fn still_starting(since: Instant, now: Instant, running: impl FnOnce() -> bool) -> bool {
    now.duration_since(since) < SLOW_START && running()
}

pub(crate) struct Restarts { starts: u32, since: Instant }

impl Restarts {
    pub(crate) fn new(now: Instant) -> Self { Self { starts: 0, since: now } }

    /// Counts one more start, failed ones too; false = it keeps dying, do not start it.
    pub(crate) fn allow(&mut self, now: Instant) -> bool {
        if now.duration_since(self.since) > WINDOW { *self = Self::new(now); }
        self.starts += 1;
        self.starts <= MAX
    }
}

/// How long a bar has to run before the next failure is a new one.
const STABLE: Duration = Duration::from_secs(600);

/// The rest after a bar that would not stay up: Windows' own taskbar meanwhile, then another try. 5, 15, then 45 minutes.
#[derive(Default)]
pub(crate) struct Rest { until: Option<Instant>, times: u32, up_since: Option<Instant> }

impl Rest {
    pub(crate) fn resting(&self) -> bool { self.until.is_some() }

    pub(crate) fn begin(&mut self, now: Instant) -> Duration {
        let pause = PAUSE * 3u32.pow(self.times.min(2));
        self.times += 1;
        self.until = Some(now + pause);
        self.up_since = None;
        pause
    }

    /// Whether to try again: the time is up, or the account has just come `back` to the screen.
    pub(crate) fn over(&self, now: Instant, back: bool) -> bool { back || self.until.is_none_or(|t| now >= t) }

    pub(crate) fn end(&mut self) { self.until = None; }

    pub(crate) fn bar_is_up(&mut self, now: Instant) {
        if now.duration_since(*self.up_since.get_or_insert(now)) >= STABLE { self.times = 0; }
    }

    pub(crate) fn bar_is_gone(&mut self) { self.up_since = None; }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bar_that_keeps_dying_gets_another_try_later_and_later() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut r = Rest::default();
        assert!(!r.resting());
        assert_eq!(r.begin(t), PAUSE);
        assert!(r.resting() && !r.over(at(299), false) && r.over(at(300), false));
        assert!(r.over(at(1), true), "the account is back on the screen: at once");
        r.end();
        assert!(!r.resting());
        assert_eq!([r.begin(t), r.begin(t), r.begin(t)], [PAUSE * 3, PAUSE * 9, PAUSE * 9]);
        r.end();
        // up for ten minutes in a row: the next failure is a new one
        r.bar_is_up(at(0));
        r.bar_is_gone();
        r.bar_is_up(at(500));
        r.bar_is_up(at(700));
        assert_eq!(r.begin(at(700)), PAUSE * 9);
        r.bar_is_up(at(1000));
        r.bar_is_up(at(1600));
        assert_eq!(r.begin(at(1600)), PAUSE);
    }

    #[test]
    fn three_starts_in_two_minutes_and_then_no_more() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut r = Restarts::new(t);
        assert!([6, 12, 18].into_iter().all(|s| r.allow(at(s))));
        assert!(!r.allow(at(24)));
        assert!(r.allow(at(121)), "a new window: counted from the start");
    }

    #[test]
    fn a_slow_bar_is_not_a_dead_one() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        assert!([0, 8, 30, 59].into_iter().all(|s| still_starting(t, at(s), || true)));
        assert!(!still_starting(t, at(2), || false), "it ended: start it again");
        assert!(!still_starting(t, at(61), || true), "it hangs");
    }

    #[test]
    fn rare_crashes_never_stop_it() {
        let t = Instant::now();
        let mut r = Restarts::new(t);
        assert!((1..20).all(|i| r.allow(t + Duration::from_secs(i * 60 * 10))));
    }
}
