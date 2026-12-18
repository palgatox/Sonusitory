//! Animation: easing curves and a critically damped spring for smooth scrolling.

use eframe::egui::{self, Id};

pub const FAST: f32 = 0.15;
pub const MEDIUM: f32 = 0.30;

pub fn ease_out_cubic(t: f32) -> f32 {
    1.0 - (1.0 - t.clamp(0.0, 1.0)).powi(3)
}

pub fn ease_in_out(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    if t < 0.5 { 4.0 * t * t * t } else { 1.0 - (-2.0 * t + 2.0).powi(3) / 2.0 }
}

/// 0–1 value that follows `on` with easing (hover, selection...).
pub fn toggle(ctx: &egui::Context, id: Id, on: bool, secs: f32) -> f32 {
    ease_in_out(ctx.animate_bool_with_time(id, on, secs))
}

/// Critically damped spring: reaches the target without bouncing.
#[derive(Debug, Clone, Copy, Default)]
pub struct Spring {
    pub value: f32,
    velocity: f32,
}

impl Spring {
    pub fn new(value: f32) -> Self {
        Self { value, velocity: 0.0 }
    }

    /// Advances `dt` seconds towards `target`. `omega` ≈ speed (rad/s).
    pub fn step(&mut self, target: f32, dt: f32, omega: f32) -> bool {
        let dt = dt.min(0.05);
        let x = self.value - target;
        let exp = (-omega * dt).exp();
        let temp = (self.velocity + omega * x) * dt;
        self.velocity = (self.velocity - omega * temp) * exp;
        self.value = target + (x + temp) * exp;
        let settled = (self.value - target).abs() < 0.25 && self.velocity.abs() < 1.0;
        if settled {
            self.value = target;
            self.velocity = 0.0;
        }
        !settled
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_converges_without_overshoot() {
        let mut s = Spring::new(0.0);
        let mut max: f32 = 0.0;
        for _ in 0..240 {
            s.step(100.0, 1.0 / 60.0, 12.0);
            max = max.max(s.value);
        }
        assert_eq!(s.value, 100.0);
        assert!(max <= 100.0 + 1e-3);
    }

    #[test]
    fn easing_endpoints() {
        assert_eq!(ease_out_cubic(0.0), 0.0);
        assert_eq!(ease_out_cubic(1.0), 1.0);
        assert_eq!(ease_in_out(0.5), 0.5);
    }
}
