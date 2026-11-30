//! Keyboard input sampled once per frame.

use macroquad::prelude::*;

use crate::vehicle::Input;

/// Player controls for one frame. Movement keys are held states; actions are edge-triggered.
#[derive(Clone, Copy, Debug, Default)]
pub struct Controls {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub handbrake: bool,
    pub sprint: bool,
    pub enter: bool,
    pub hack: bool,
    pub emp: bool,
    pub toggle_ai: bool,
}

impl Controls {
    pub fn read() -> Self {
        let held = |keys: &[KeyCode]| keys.iter().any(|&k| is_key_down(k));
        let pressed = |keys: &[KeyCode]| keys.iter().any(|&k| is_key_pressed(k));
        Self {
            up: held(&[KeyCode::W, KeyCode::Up]),
            down: held(&[KeyCode::S, KeyCode::Down]),
            left: held(&[KeyCode::A, KeyCode::Left]),
            right: held(&[KeyCode::D, KeyCode::Right]),
            handbrake: held(&[KeyCode::Space]),
            sprint: held(&[KeyCode::LeftShift]),
            enter: pressed(&[KeyCode::F, KeyCode::Enter]),
            hack: pressed(&[KeyCode::Q]),
            emp: pressed(&[KeyCode::E]),
            toggle_ai: pressed(&[KeyCode::Tab]),
        }
    }

    /// Throttle in `[-1, 1]`: forward minus reverse.
    pub fn throttle(&self) -> f32 {
        axis(self.down, self.up)
    }

    /// Driving input for the player's car.
    pub fn drive(&self) -> Input {
        Input {
            throttle: self.throttle(),
            steer: axis(self.left, self.right),
            handbrake: self.handbrake,
        }
    }

    /// Screen-relative walking direction (unit length, or zero when idle).
    pub fn walk_dir(&self) -> Vec2 {
        vec2(axis(self.left, self.right), axis(self.up, self.down)).normalize_or_zero()
    }
}

/// `-1` when only `neg` is held, `+1` when only `pos` is held, else `0`.
fn axis(neg: bool, pos: bool) -> f32 {
    match (neg, pos) {
        (true, false) => -1.0,
        (false, true) => 1.0,
        _ => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opposing_keys_cancel() {
        let c = Controls {
            up: true,
            down: true,
            left: true,
            ..Controls::default()
        };
        assert_eq!(c.throttle(), 0.0);
        assert_eq!(c.drive().steer, -1.0);
    }

    #[test]
    fn diagonal_walk_is_normalized() {
        let c = Controls {
            up: true,
            right: true,
            ..Controls::default()
        };
        assert!((c.walk_dir().length() - 1.0).abs() < 1e-6);
        assert_eq!(Controls::default().walk_dir(), Vec2::ZERO);
    }
}
