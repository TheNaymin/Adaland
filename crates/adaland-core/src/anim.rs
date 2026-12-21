//! Island motion: one spring per dimension plus the content cross-fade.

use crate::config::Animation;
use crate::layout::Shape;
use crate::spring::Spring;

const FADE_SECONDS: f32 = 0.26;
/// Part of the fade in which only the old content is visible.
const FADE_OUT: f32 = 0.3;

#[derive(Debug)]
pub struct Motion {
    w: Spring,
    h: Spring,
    gap: Spring,
    fade: f32,
    instant: bool,
}

impl Motion {
    pub fn new(shape: Shape) -> Self {
        let spring = |v| Spring::new(v, 400.0, 40.0);
        Self { w: spring(shape.w), h: spring(shape.h), gap: spring(shape.gap), fade: 1.0, instant: false }
    }

    pub fn set_style(&mut self, style: Animation) {
        self.instant = style == Animation::Off;
        let damping = if style == Animation::Lively { 28.8 } else { 40.0 };
        for s in [&mut self.w, &mut self.h, &mut self.gap] {
            s.retune(400.0, damping);
        }
    }

    /// Sets the new target. The current speed stays, so a late change is smooth.
    pub fn go(&mut self, to: Shape) {
        if self.instant {
            return self.snap(to);
        }
        self.w.target = to.w;
        self.h.target = to.h;
        self.gap.target = to.gap;
    }

    pub fn snap(&mut self, to: Shape) {
        self.w.snap(to.w);
        self.h.snap(to.h);
        self.gap.snap(to.gap);
        self.fade = 1.0;
    }

    pub fn start_fade(&mut self) {
        self.fade = if self.instant { 1.0 } else { 0.0 };
    }

    /// Returns `false` at rest; the caller must then stop its frame loop.
    pub fn advance(&mut self, dt: f32) -> bool {
        self.fade = (self.fade + dt / FADE_SECONDS).min(1.0);
        let moving = [self.w.advance(dt), self.h.advance(dt), self.gap.advance(dt)];
        moving.contains(&true) || self.fade < 1.0
    }

    pub fn shape(&self) -> Shape {
        Shape { w: self.w.value.max(0.0), h: self.h.value.max(0.0), gap: self.gap.value.max(0.0) }
    }

    /// Opacity of the old and the new content.
    pub fn opacity(&self) -> (f32, f32) {
        ((1.0 - self.fade / FADE_OUT).max(0.0), ((self.fade - FADE_OUT) / (1.0 - FADE_OUT)).max(0.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SMALL: Shape = Shape { w: 180.0, h: 2.0, gap: 0.0 };
    const BIG: Shape = Shape { w: 640.0, h: 112.0, gap: 8.0 };

    fn run(style: Animation) -> (u32, f32) {
        let mut m = Motion::new(SMALL);
        m.set_style(style);
        m.go(BIG);
        m.start_fade();
        let (mut frames, mut widest) = (0, 0.0f32);
        while m.advance(1.0 / 165.0) {
            frames += 1;
            widest = widest.max(m.shape().w);
            assert!(frames < 500);
        }
        assert_eq!(m.shape(), BIG);
        assert_eq!(m.opacity(), (0.0, 1.0));
        (frames, widest)
    }

    #[test]
    fn smooth_has_no_overshoot() {
        let (frames, widest) = run(Animation::Smooth);
        assert!(widest <= 640.1, "{widest}");
        assert!(frames < 120, "{frames}");
    }

    #[test]
    fn lively_overshoot_fits_the_surface() {
        let (_, widest) = run(Animation::Lively);
        assert!(widest > 641.0 && widest < crate::layout::SURFACE_W, "{widest}");
    }

    #[test]
    fn off_goes_to_the_target_at_once() {
        let mut m = Motion::new(SMALL);
        m.set_style(Animation::Off);
        m.go(BIG);
        m.start_fade();
        assert_eq!(m.shape(), BIG);
        assert!(!m.advance(0.0));
    }
}
