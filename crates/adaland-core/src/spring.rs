//! Damped spring used for island size and position.

/// Longest integration step. A late frame is split, so the spring stays stable.
const MAX_STEP: f32 = 1.0 / 240.0;
/// Longest time one `advance` call simulates, e.g. after the PC wakes up.
const MAX_ELAPSED: f32 = 0.1;

#[derive(Debug, Clone, Copy)]
pub struct Spring {
    pub value: f32,
    pub target: f32,
    velocity: f32,
    stiffness: f32,
    damping: f32,
}

impl Spring {
    pub fn new(value: f32, stiffness: f32, damping: f32) -> Self {
        Self { value, target: value, velocity: 0.0, stiffness, damping }
    }

    /// Changes the feel without a jump: position and velocity stay.
    pub fn retune(&mut self, stiffness: f32, damping: f32) {
        self.stiffness = stiffness;
        self.damping = damping;
    }

    /// Goes to `value` at once and stops there.
    pub fn snap(&mut self, value: f32) {
        self.value = value;
        self.target = value;
        self.velocity = 0.0;
    }

    /// Moves the spring by `dt` seconds. Returns `false` when it is at rest:
    /// the caller must then stop its frame loop, so idle CPU use is zero.
    pub fn advance(&mut self, dt: f32) -> bool {
        let mut left = dt.clamp(0.0, MAX_ELAPSED);
        while left > 0.0 {
            let step = left.min(MAX_STEP);
            let force = (self.target - self.value) * self.stiffness - self.velocity * self.damping;
            self.velocity += force * step;
            self.value += self.velocity * step;
            left -= step;
        }
        if (self.target - self.value).abs() < 0.05 && self.velocity.abs() < 0.5 {
            self.value = self.target;
            self.velocity = 0.0;
            return false;
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settles_on_target_and_reports_rest() {
        let mut s = Spring::new(120.0, 320.0, 26.0);
        s.target = 360.0;
        let frames = (0..300).take_while(|_| s.advance(1.0 / 60.0)).count();
        assert!(frames > 5 && frames < 120, "frames: {frames}");
        assert_eq!(s.value, 360.0);
    }

    #[test]
    fn stays_stable_after_a_long_gap() {
        let mut s = Spring::new(0.0, 320.0, 26.0);
        s.target = 100.0;
        s.advance(3600.0);
        assert!(s.value.is_finite() && s.value.abs() < 200.0);
    }
}
