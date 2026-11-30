//! Shared UI / effect colors and small color helpers.

use macroquad::prelude::Color;

pub const NEON_CYAN: Color = Color::new(0.1, 0.95, 1.0, 1.0);
pub const NEON_PINK: Color = Color::new(1.0, 0.2, 0.62, 1.0);
pub const NEON_GREEN: Color = Color::new(0.3, 1.0, 0.5, 1.0);
pub const NEON_YELLOW: Color = Color::new(1.0, 0.85, 0.2, 1.0);
pub const ALERT_RED: Color = Color::new(1.0, 0.3, 0.3, 1.0);

pub trait ColorExt {
    /// Same color with a new alpha.
    fn with_alpha(self, a: f32) -> Color;
    /// Scale RGB by `k` (values above 1 lighten), clamped to 1.
    fn darken(self, k: f32) -> Color;
}

impl ColorExt for Color {
    fn with_alpha(self, a: f32) -> Color {
        Color { a, ..self }
    }

    fn darken(self, k: f32) -> Color {
        Color::new(
            (self.r * k).min(1.0),
            (self.g * k).min(1.0),
            (self.b * k).min(1.0),
            self.a,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn with_alpha_keeps_rgb() {
        let c = NEON_PINK.with_alpha(0.25);
        assert_eq!(
            (c.r, c.g, c.b, c.a),
            (NEON_PINK.r, NEON_PINK.g, NEON_PINK.b, 0.25)
        );
    }

    #[test]
    fn darken_clamps() {
        let c = Color::new(0.8, 0.5, 0.1, 1.0).darken(2.0);
        assert_eq!((c.r, c.g, c.b), (1.0, 1.0, 0.2));
    }
}
