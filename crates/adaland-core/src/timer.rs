//! Countdown and stopwatch. Times are ms of one monotonic clock. Nothing here reads a clock.

const MIN_MS: i64 = 60_000;
const MAX_LEN_MS: i64 = 180 * MIN_MS;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Run {
    Idle,
    /// Absolute end time.
    Running(u64),
    /// Remaining ms.
    Paused(u64),
}

#[derive(Debug, Clone)]
pub struct Countdown {
    length_ms: u64,
    /// Length of this run; grows when `adjust` adds time.
    total_ms: u64,
    run: Run,
}

impl Countdown {
    pub fn new(minutes: u32) -> Self {
        let length_ms = (minutes.clamp(1, 180) as u64) * MIN_MS as u64;
        Self { length_ms, total_ms: length_ms, run: Run::Idle }
    }

    /// Config change. A running or paused countdown is not disturbed.
    pub fn set_length(&mut self, minutes: u32) {
        self.length_ms = (minutes.clamp(1, 180) as u64) * MIN_MS as u64;
        if self.run == Run::Idle {
            self.total_ms = self.length_ms;
        }
    }

    pub fn adjust(&mut self, minutes: i32, now: u64) {
        let delta = minutes as i64 * MIN_MS;
        match self.run {
            Run::Idle => {
                self.length_ms = (self.length_ms as i64 + delta).clamp(MIN_MS, MAX_LEN_MS) as u64;
                self.total_ms = self.length_ms;
            }
            Run::Running(_) | Run::Paused(_) => {
                let left = (self.remaining_ms(now) + delta).clamp(1000, MAX_LEN_MS) as u64;
                self.total_ms = self.total_ms.max(left);
                self.run = if self.is_running() { Run::Running(now + left) } else { Run::Paused(left) };
            }
        }
    }

    pub fn toggle(&mut self, now: u64) {
        self.run = match self.run {
            Run::Idle => {
                self.total_ms = self.length_ms;
                Run::Running(now + self.length_ms)
            }
            Run::Running(end) => Run::Paused(end.saturating_sub(now)),
            Run::Paused(left) => Run::Running(now + left),
        };
    }

    pub fn reset(&mut self) {
        self.run = Run::Idle;
        self.total_ms = self.length_ms;
    }

    pub fn is_running(&self) -> bool {
        matches!(self.run, Run::Running(_))
    }

    /// Running or paused.
    pub fn is_active(&self) -> bool {
        self.run != Run::Idle
    }

    /// Never negative.
    pub fn remaining_ms(&self, now: u64) -> i64 {
        match self.run {
            Run::Idle => self.length_ms as i64,
            Run::Running(end) => end.saturating_sub(now) as i64,
            Run::Paused(left) => left as i64,
        }
    }

    /// Remaining time rounded up to a full second: 5:00 shows first, 0:00 only at the end.
    pub fn shown_ms(&self, now: u64) -> i64 {
        (self.remaining_ms(now) + 999) / 1000 * 1000
    }

    pub fn fraction(&self, now: u64) -> f32 {
        if self.total_ms == 0 {
            return 0.0;
        }
        (self.remaining_ms(now) as f64 / self.total_ms as f64).clamp(0.0, 1.0) as f32
    }

    /// `true` exactly once when the countdown ends. It is idle again after that.
    pub fn poll(&mut self, now: u64) -> bool {
        match self.run {
            Run::Running(end) if now >= end => {
                self.reset();
                true
            }
            _ => false,
        }
    }

    /// Next absolute time (> `now`) the screen or `poll` needs. `None` when not running.
    pub fn next_change(&self, now: u64, visible: bool) -> Option<u64> {
        let Run::Running(end) = self.run else {
            return None;
        };
        if end <= now {
            return Some(now + 1);
        }
        if !visible {
            return Some(end);
        }
        let shown_s = (end - now).div_ceil(1000);
        Some(end - (shown_s - 1) * 1000)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Work,
    Break,
    LongBreak,
}

/// Order of work and breaks. The countdown measures the time.
#[derive(Debug, Clone, PartialEq)]
pub struct Pomodoro {
    phase: Phase,
    /// Finished work phases of this round.
    done: u32,
}

impl Pomodoro {
    /// Work phases before the long break.
    pub const ROUND: u32 = 4;
    const LONG_BREAK: u32 = 3;

    pub fn new() -> Self {
        Self { phase: Phase::Work, done: 0 }
    }

    pub fn phase(&self) -> Phase {
        self.phase
    }

    /// Number of this work phase, or of the one before this break.
    pub fn number(&self) -> u32 {
        self.done + (self.phase == Phase::Work) as u32
    }

    /// The phase is over.
    pub fn end_phase(&mut self) -> Phase {
        self.phase = match self.phase {
            Phase::Work => {
                self.done += 1;
                if self.done == Self::ROUND { Phase::LongBreak } else { Phase::Break }
            }
            Phase::Break => Phase::Work,
            Phase::LongBreak => {
                self.done = 0;
                Phase::Work
            }
        };
        self.phase
    }

    pub fn minutes(&self, work: u32, rest: u32) -> u32 {
        match self.phase {
            Phase::Work => work,
            Phase::Break => rest,
            Phase::LongBreak => rest * Self::LONG_BREAK,
        }
    }
}

impl Default for Pomodoro {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Default)]
pub struct Stopwatch {
    /// Elapsed ms before the current run.
    acc_ms: u64,
    since: Option<u64>,
}

impl Stopwatch {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn toggle(&mut self, now: u64) {
        match self.since.take() {
            Some(start) => self.acc_ms += now.saturating_sub(start),
            None => self.since = Some(now),
        }
    }

    pub fn reset(&mut self) {
        *self = Self::default();
    }

    pub fn is_running(&self) -> bool {
        self.since.is_some()
    }

    /// Running or paused with time on it.
    pub fn is_active(&self) -> bool {
        self.since.is_some() || self.acc_ms > 0
    }

    pub fn elapsed_ms(&self, now: u64) -> i64 {
        (self.acc_ms + self.since.map_or(0, |s| now.saturating_sub(s))) as i64
    }

    /// Next full second while visible. `None` when hidden or not running.
    pub fn next_change(&self, now: u64, visible: bool) -> Option<u64> {
        if !visible || !self.is_running() {
            return None;
        }
        Some(now + 1000 - self.elapsed_ms(now) as u64 % 1000)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: u64 = 1000;

    #[test]
    fn pomodoro_round() {
        let mut p = Pomodoro::new();
        let mut seen = Vec::new();
        for _ in 0..9 {
            seen.push((p.phase(), p.number(), p.minutes(25, 5)));
            p.end_phase();
        }
        let (w, b) = (Phase::Work, Phase::Break);
        let round = [(w, 1, 25), (b, 1, 5), (w, 2, 25), (b, 2, 5), (w, 3, 25), (b, 3, 5), (w, 4, 25), (Phase::LongBreak, 4, 15)];
        assert_eq!(seen[..8], round);
        assert_eq!(seen[8], (w, 1, 25), "a new round");
    }

    #[test]
    fn a_long_sleep_ends_one_phase_only() {
        let mut c = Countdown::new(25);
        c.toggle(0);
        let late = 10 * 3600 * S;
        assert!(c.poll(late));
        c.set_length(5);
        c.toggle(late);
        assert!(!c.poll(late));
        assert_eq!(c.remaining_ms(late), 5 * MIN_MS);
    }

    #[test]
    fn idle_length_and_adjust() {
        let mut c = Countdown::new(5);
        assert_eq!((c.remaining_ms(0), c.shown_ms(0), c.fraction(0)), (300_000, 300_000, 1.0));
        assert!(!c.is_active() && !c.is_running());
        c.adjust(-10, 0);
        assert_eq!(c.remaining_ms(0), 60_000);
        c.adjust(1000, 0);
        assert_eq!(c.remaining_ms(0), 180 * 60_000);
        c.adjust(i32::MIN, 0);
        assert_eq!(c.remaining_ms(0), 60_000);
        assert_eq!(Countdown::new(0).remaining_ms(0), 60_000);
        assert_eq!(Countdown::new(9999).remaining_ms(0), 180 * 60_000);
        assert_eq!(c.next_change(0, true), None);
    }

    #[test]
    fn run_pause_resume_keeps_rest() {
        let mut c = Countdown::new(5);
        c.toggle(1000);
        assert!(c.is_running() && c.is_active());
        assert_eq!(c.remaining_ms(11_000), 290_000);
        c.toggle(11_000);
        assert!(!c.is_running() && c.is_active());
        assert_eq!(c.remaining_ms(500_000), 290_000);
        assert!(!c.poll(10_000_000));
        c.toggle(500_000);
        assert_eq!(c.remaining_ms(510_000), 280_000);
        assert!(!c.poll(510_000));
        c.reset();
        assert!(!c.is_active());
        assert_eq!(c.remaining_ms(0), 300_000);
    }

    #[test]
    fn shown_rounds_up() {
        let mut c = Countdown::new(1);
        c.toggle(0);
        assert_eq!(c.shown_ms(0), 60_000);
        assert_eq!(c.shown_ms(1), 60_000);
        assert_eq!(c.shown_ms(999), 60_000);
        assert_eq!(c.shown_ms(1000), 59_000);
        assert_eq!(c.shown_ms(59_999), 1000);
        assert_eq!(c.shown_ms(60_000), 0);
        assert_eq!(c.shown_ms(99_999_999), 0);
        assert_eq!(c.remaining_ms(99_999_999), 0);
    }

    #[test]
    fn ends_once_even_after_a_long_sleep() {
        let mut c = Countdown::new(5);
        c.toggle(0);
        assert!(!c.poll(299_999));
        let two_hours = 2 * 3600 * S;
        assert!(c.poll(two_hours));
        assert!(!c.poll(two_hours));
        assert!(!c.poll(two_hours + 1));
        assert!(!c.is_active());
        assert_eq!(c.remaining_ms(two_hours), 300_000);
        let mut c = Countdown::new(5);
        c.toggle(0);
        assert!(c.poll(300_000));
    }

    #[test]
    fn fraction_and_adjust_while_active() {
        let mut c = Countdown::new(10);
        c.toggle(0);
        assert_eq!(c.fraction(300_000), 0.5);
        c.adjust(-2, 300_000);
        assert_eq!(c.remaining_ms(300_000), 180_000);
        assert_eq!(c.fraction(300_000), 0.3);
        c.adjust(5, 300_000);
        assert_eq!(c.remaining_ms(300_000), 480_000);
        c.adjust(1000, 300_000);
        assert_eq!(c.remaining_ms(300_000), 180 * 60_000);
        assert_eq!(c.fraction(300_000), 1.0);
        c.adjust(-1000, 300_000);
        assert_eq!(c.remaining_ms(300_000), 1000);
        assert!(c.is_running());
        assert!(c.poll(301_000));
        // Paused adjust keeps it paused.
        c.toggle(0);
        c.toggle(1000);
        c.adjust(-1000, 5000);
        assert!(!c.is_running() && c.is_active());
        assert_eq!(c.remaining_ms(9999), 1000);
        // Adjust on an expired running countdown does not go negative.
        let mut c = Countdown::new(1);
        c.toggle(0);
        c.adjust(-5, 90_000);
        assert_eq!(c.remaining_ms(90_000), 1000);
    }

    #[test]
    fn set_length_does_not_disturb_a_run() {
        let mut c = Countdown::new(5);
        c.toggle(0);
        c.set_length(20);
        assert_eq!(c.remaining_ms(1000), 299_000);
        assert_eq!(c.fraction(150_000), 0.5);
        assert!(c.poll(300_000));
        assert_eq!(c.remaining_ms(0), 20 * 60_000);
        c.set_length(0);
        assert_eq!(c.remaining_ms(0), 60_000);
        assert_eq!(c.fraction(0), 1.0);
    }

    #[test]
    fn next_change_never_busy_loops() {
        let mut c = Countdown::new(1);
        c.toggle(0);
        for now in (0..61_000u64).step_by(37) {
            for visible in [true, false] {
                let n = c.next_change(now, visible).unwrap();
                assert!(n > now, "now {now} visible {visible} next {n}");
                if visible && now < 60_000 {
                    // The shown value changes exactly at `n` and not before.
                    assert_eq!(c.shown_ms(n - 1), c.shown_ms(now), "now {now}");
                    assert_ne!(c.shown_ms(n), c.shown_ms(now), "now {now}");
                }
            }
        }
        // Visible: next whole second. Hidden: only the end.
        assert_eq!(c.next_change(0, true), Some(1000));
        assert_eq!(c.next_change(1000, true), Some(2000));
        assert_eq!(c.next_change(1500, true), Some(2000));
        assert_eq!(c.next_change(59_500, true), Some(60_000));
        assert_eq!(c.next_change(5000, false), Some(60_000));
        // Expired but not polled: still after now.
        assert_eq!(c.next_change(70_000, true), Some(70_001));
        assert_eq!(c.next_change(70_000, false), Some(70_001));
        c.toggle(10_000);
        assert_eq!(c.next_change(10_000, true), None);
    }

    #[test]
    fn stopwatch() {
        let mut w = Stopwatch::new();
        assert!(!w.is_active() && !w.is_running());
        assert_eq!(w.elapsed_ms(5000), 0);
        assert_eq!(w.next_change(0, true), None);
        w.toggle(1000);
        assert!(w.is_running() && w.is_active());
        assert_eq!(w.elapsed_ms(3500), 2500);
        assert_eq!(w.next_change(3500, true), Some(4000));
        assert_eq!(w.next_change(4000, true), Some(5000));
        assert_eq!(w.next_change(3500, false), None);
        w.toggle(4500);
        assert!(!w.is_running() && w.is_active());
        assert_eq!(w.elapsed_ms(99_999), 3500);
        assert_eq!(w.next_change(5000, true), None);
        w.toggle(10_000);
        assert_eq!(w.elapsed_ms(10_700), 4200);
        assert_eq!(w.next_change(10_700, true), Some(11_500));
        for now in 10_000..12_000u64 {
            assert!(w.next_change(now, true).unwrap() > now);
        }
        w.reset();
        assert!(!w.is_active());
        assert_eq!(w.elapsed_ms(20_000), 0);
        // Toggle with a clock that went back does not panic.
        w.toggle(100);
        w.toggle(50);
        assert_eq!(w.elapsed_ms(0), 0);
    }
}
