//! Vehicles: specs, arcade physics and geometry.

use ::rand::Rng;
use macroquad::prelude::*;

use crate::city::{City, Dir};
use crate::fx::Fx;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Compact,
    Sedan,
    Taxi,
    Van,
    Sports,
    Police,
}

pub struct Spec {
    pub len: f32,
    pub wid: f32,
    pub accel: f32,
    pub max_speed: f32,
    pub grip: f32,
    pub turn: f32,
    pub mass: f32,
    pub health: f32,
    pub name: &'static str,
}

impl Model {
    pub fn spec(self) -> Spec {
        match self {
            Model::Compact => Spec { len: 30.0, wid: 16.0, accel: 300.0, max_speed: 330.0, grip: 7.0, turn: 3.2, mass: 0.8, health: 80.0, name: "Twig" },
            Model::Sedan => Spec { len: 36.0, wid: 18.0, accel: 320.0, max_speed: 380.0, grip: 7.5, turn: 2.9, mass: 1.0, health: 100.0, name: "Oak Cruiser" },
            Model::Taxi => Spec { len: 36.0, wid: 18.0, accel: 330.0, max_speed: 390.0, grip: 7.5, turn: 2.9, mass: 1.0, health: 110.0, name: "Cab-in" },
            Model::Van => Spec { len: 44.0, wid: 21.0, accel: 230.0, max_speed: 300.0, grip: 6.5, turn: 2.3, mass: 1.7, health: 170.0, name: "Raft Hauler" },
            Model::Sports => Spec { len: 36.0, wid: 18.0, accel: 470.0, max_speed: 540.0, grip: 8.5, turn: 3.3, mass: 0.95, health: 90.0, name: "Birch Rocket" },
            Model::Police => Spec { len: 38.0, wid: 19.0, accel: 420.0, max_speed: 470.0, grip: 8.0, turn: 3.1, mass: 1.25, health: 150.0, name: "Ranger" },
        }
    }

    pub fn random_civilian(rng: &mut impl Rng) -> Model {
        match rng.random_range(0..20) {
            0..=5 => Model::Compact,
            6..=12 => Model::Sedan,
            13..=15 => Model::Taxi,
            16..=18 => Model::Van,
            _ => Model::Sports,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Straight,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug)]
pub struct LaneAi {
    pub dir: Dir,
    pub speed: f32,
    pub cruise: f32,
    pub turn: Turn,
    /// Junction id the current `turn` was chosen for.
    pub planned: Option<usize>,
    /// Junction id just turned in (never turn twice in one box).
    pub turned_at: Option<usize>,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CopAi {
    pub waypoint: Option<Vec2>,
    pub stuck: f32,
    pub reverse: f32,
    pub stunned: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Ctrl {
    /// Kinematic lane-following civilian.
    Lane(LaneAi),
    /// Free physics without a driver (parked, knocked, wrecked).
    Idle,
    Player,
    Cop(CopAi),
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub throttle: f32,
    pub steer: f32,
    pub handbrake: bool,
}

#[derive(Clone, Debug)]
pub struct Vehicle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    pub model: Model,
    pub color: Color,
    pub health: f32,
    pub ctrl: Ctrl,
    pub wrecked: bool,
    /// Seconds until a burning car explodes (`None` = not burning).
    pub burn: Option<f32>,
    pub skidding: bool,
    pub brake_light: bool,
    pub honk: f32,
    /// Someone is behind the wheel (civilian or officer), even if currently stalled.
    pub driver: bool,
    /// Seconds spent stalled with a driver aboard.
    pub stalled: f32,
}

/// Bark tones for log cars.
pub const CIV_COLORS: [Color; 8] = [
    Color::new(0.55, 0.36, 0.2, 1.0),  // oak
    Color::new(0.36, 0.22, 0.12, 1.0), // walnut
    Color::new(0.62, 0.32, 0.18, 1.0), // cedar
    Color::new(0.7, 0.52, 0.3, 1.0),   // pine
    Color::new(0.5, 0.45, 0.38, 1.0),  // driftwood
    Color::new(0.55, 0.22, 0.15, 1.0), // cherry
    Color::new(0.38, 0.4, 0.22, 1.0),  // mossy
    Color::new(0.45, 0.3, 0.22, 1.0),  // spruce
];

impl Vehicle {
    pub fn new(model: Model, pos: Vec2, angle: f32, color: Color, ctrl: Ctrl) -> Self {
        Self {
            pos,
            vel: Vec2::ZERO,
            angle,
            ang_vel: 0.0,
            model,
            color,
            health: model.spec().health,
            ctrl,
            wrecked: false,
            burn: None,
            skidding: false,
            brake_light: false,
            honk: 0.0,
            driver: matches!(ctrl, Ctrl::Lane(_) | Ctrl::Cop(_)),
            stalled: 0.0,
        }
    }

    pub fn forward(&self) -> Vec2 {
        vec2(self.angle.cos(), self.angle.sin())
    }

    pub fn right(&self) -> Vec2 {
        vec2(-self.angle.sin(), self.angle.cos())
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }

    pub fn is_lane(&self) -> bool {
        matches!(self.ctrl, Ctrl::Lane(_))
    }

    pub fn is_cop(&self) -> bool {
        self.model == Model::Police
    }

    /// Two collision circles (front, back) and their radius.
    pub fn circles(&self) -> ([Vec2; 2], f32) {
        let s = self.model.spec();
        let r = s.wid * 0.5;
        let off = (s.len * 0.5 - r).max(0.0);
        let f = self.forward();
        ([self.pos + f * off, self.pos - f * off], r)
    }

    /// Arcade top-down car physics for driven / free vehicles.
    pub fn physics(&mut self, input: Input, dt: f32, rng: &mut impl Rng, fx: &mut Fx) {
        let spec = self.model.spec();
        let f = self.forward();
        let r = self.right();
        let mut vf = self.vel.dot(f);
        let mut vl = self.vel.dot(r);
        let damaged = if self.health < spec.health * 0.3 { 0.7 } else { 1.0 };
        let max = spec.max_speed * damaged;

        self.brake_light = false;
        if input.throttle > 0.0 {
            if vf < -10.0 {
                vf += 700.0 * input.throttle * dt;
                self.brake_light = true;
            } else if vf < max {
                let falloff = 1.0 - (vf / max).clamp(0.0, 1.0) * 0.6;
                vf += spec.accel * input.throttle * falloff * damaged * dt;
            }
        } else if input.throttle < 0.0 {
            if vf > 10.0 {
                vf -= 700.0 * -input.throttle * dt;
                self.brake_light = true;
            } else if vf > -max * 0.35 {
                vf -= spec.accel * 0.6 * -input.throttle * dt;
            }
        } else {
            let coast = 90.0 * dt;
            vf = if vf.abs() < coast { 0.0 } else { vf - coast * vf.signum() };
        }
        vf *= 1.0 - (0.25 * dt).min(1.0);

        let grip = if input.handbrake { 1.2 } else { spec.grip };
        vl *= 1.0 - (grip * dt).min(1.0);
        if input.handbrake {
            vf *= 1.0 - (0.9 * dt).min(1.0);
            self.brake_light = true;
        }

        let speed_factor = (vf.abs() / 140.0).min(1.0) / (1.0 + vf.abs() / 900.0);
        let mut turn = input.steer * spec.turn * speed_factor * vf.signum();
        if input.handbrake {
            turn *= 1.6;
        }
        self.angle += (turn + self.ang_vel) * dt;
        self.ang_vel *= 1.0 - (5.0 * dt).min(1.0);

        let f = self.forward();
        let r = self.right();
        self.vel = f * vf + r * vl;
        self.pos += self.vel * dt;

        self.skidding = vl.abs() > 85.0 || (input.handbrake && vf.abs() > 90.0);
        if self.skidding {
            let back = self.pos - f * spec.len * 0.35;
            let half = r * spec.wid * 0.38;
            let step = self.vel * dt;
            fx.skid(back + half - step, back + half);
            fx.skid(back - half - step, back - half);
            if vl.abs() > 140.0 && rng.random_bool(0.5) {
                fx.smoke(rng, back, -self.vel * 0.1, 0.0);
            }
        }
    }

    /// Resolve against buildings and world edges. Returns impact speed if it hit something.
    pub fn collide_city(&mut self, city: &City) -> Option<(f32, Vec2)> {
        let (circles, r) = self.circles();
        let mut worst: Option<(f32, Vec2)> = None;
        for c in circles {
            let mut p = c;
            if let Some(n) = city.collide_circle(&mut p, r) {
                self.pos += p - c;
                let vn = self.vel.dot(n);
                if vn < 0.0 {
                    self.vel -= n * vn * 1.35;
                    self.vel *= 0.85;
                    let side = (c - self.pos).perp_dot(n);
                    self.ang_vel += side.signum() * (-vn / 300.0).min(2.5);
                    let impact = -vn;
                    if worst.is_none_or(|(w, _)| impact > w) {
                        worst = Some((impact, p - n * r));
                    }
                }
            }
        }
        worst
    }
}
