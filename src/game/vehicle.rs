//! Vehicles: model specs, controllers, arcade physics and collisions.

use ::rand::Rng;
use macroquad::prelude::*;

use crate::city::{City, Dir};
use crate::fx::Fx;
use crate::palette::{NEON_CYAN, NEON_PINK};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Model {
    Compact,
    Sedan,
    Taxi,
    Van,
    Sports,
    Police,
}

/// Static handling and durability numbers for a [`Model`].
#[derive(Debug)]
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

const COMPACT: Spec = Spec {
    len: 30.0,
    wid: 16.0,
    accel: 300.0,
    max_speed: 330.0,
    grip: 7.0,
    turn: 3.2,
    mass: 0.8,
    health: 80.0,
    name: "Twig",
};
const SEDAN: Spec = Spec {
    len: 36.0,
    wid: 18.0,
    accel: 320.0,
    max_speed: 380.0,
    grip: 7.5,
    turn: 2.9,
    mass: 1.0,
    health: 100.0,
    name: "Oak Cruiser",
};
const TAXI: Spec = Spec {
    accel: 330.0,
    max_speed: 390.0,
    health: 110.0,
    name: "Cab-in",
    ..SEDAN
};
const VAN: Spec = Spec {
    len: 44.0,
    wid: 21.0,
    accel: 230.0,
    max_speed: 300.0,
    grip: 6.5,
    turn: 2.3,
    mass: 1.7,
    health: 170.0,
    name: "Raft Hauler",
};
const SPORTS: Spec = Spec {
    accel: 470.0,
    max_speed: 540.0,
    grip: 8.5,
    turn: 3.3,
    mass: 0.95,
    health: 90.0,
    name: "Birch Rocket",
    ..SEDAN
};
const POLICE: Spec = Spec {
    len: 38.0,
    wid: 19.0,
    accel: 420.0,
    max_speed: 470.0,
    grip: 8.0,
    turn: 3.1,
    mass: 1.25,
    health: 150.0,
    name: "Ranger",
};

/// Bark tones for log cars.
const BARK: [Color; 8] = [
    Color::new(0.55, 0.36, 0.2, 1.0),  // oak
    Color::new(0.36, 0.22, 0.12, 1.0), // walnut
    Color::new(0.62, 0.32, 0.18, 1.0), // cedar
    Color::new(0.7, 0.52, 0.3, 1.0),   // pine
    Color::new(0.5, 0.45, 0.38, 1.0),  // driftwood
    Color::new(0.55, 0.22, 0.15, 1.0), // cherry
    Color::new(0.38, 0.4, 0.22, 1.0),  // mossy
    Color::new(0.45, 0.3, 0.22, 1.0),  // spruce
];
/// Racing-stripe colors for birch rockets.
const STRIPES: [Color; 4] = [
    NEON_PINK,
    NEON_CYAN,
    Color::new(0.95, 0.4, 0.1, 1.0),
    Color::new(0.6, 0.95, 0.2, 1.0),
];
const TAXI_YELLOW: Color = Color::new(0.98, 0.78, 0.12, 1.0);
const RANGER_GREEN: Color = Color::new(0.16, 0.3, 0.2, 1.0);

impl Model {
    pub const fn spec(self) -> &'static Spec {
        match self {
            Model::Compact => &COMPACT,
            Model::Sedan => &SEDAN,
            Model::Taxi => &TAXI,
            Model::Van => &VAN,
            Model::Sports => &SPORTS,
            Model::Police => &POLICE,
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

    /// Body color: bark for plain logs, paint for taxis, stripe color for birch rockets.
    pub fn paint(self, rng: &mut impl Rng) -> Color {
        match self {
            Model::Taxi => TAXI_YELLOW,
            Model::Police => RANGER_GREEN,
            Model::Sports => STRIPES[rng.random_range(0..STRIPES.len())],
            _ => BARK[rng.random_range(0..BARK.len())],
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Turn {
    Straight,
    Left,
    Right,
}

/// State of a kinematic lane-following civilian.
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

impl LaneAi {
    pub fn new(dir: Dir, speed: f32, cruise: f32) -> Self {
        Self {
            dir,
            speed,
            cruise,
            turn: Turn::Straight,
            planned: None,
            turned_at: None,
        }
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct CopAi {
    pub stuck: f32,
    pub reverse: f32,
    pub stunned: f32,
}

#[derive(Clone, Copy, Debug)]
pub enum Ctrl {
    /// Kinematic lane-following civilian.
    Lane(LaneAi),
    /// Free physics without input (parked, knocked, wrecked).
    Idle,
    Player,
    Cop(CopAi),
}

/// Driver input for the physics model.
#[derive(Clone, Copy, Debug, Default)]
pub struct Input {
    pub throttle: f32,
    pub steer: f32,
    pub handbrake: bool,
}

/// A collision: closing speed and contact point.
#[derive(Clone, Copy, Debug)]
pub struct Impact {
    pub speed: f32,
    pub point: Vec2,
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

    pub fn spec(&self) -> &'static Spec {
        self.model.spec()
    }

    pub fn forward(&self) -> Vec2 {
        Vec2::from_angle(self.angle)
    }

    pub fn right(&self) -> Vec2 {
        self.forward().perp()
    }

    pub fn speed(&self) -> f32 {
        self.vel.length()
    }

    pub fn is_lane(&self) -> bool {
        matches!(self.ctrl, Ctrl::Lane(_))
    }

    pub fn is_player(&self) -> bool {
        matches!(self.ctrl, Ctrl::Player)
    }

    /// A police model, whether chasing, patrolling or parked.
    pub fn is_cop(&self) -> bool {
        self.model == Model::Police
    }

    /// A cop currently in pursuit (not stunned).
    pub fn is_hunting(&self) -> bool {
        matches!(self.ctrl, Ctrl::Cop(ai) if ai.stunned <= 0.0)
    }

    /// Mass used in collisions; lane cars are heavier so they don't get shoved around.
    fn collision_mass(&self) -> f32 {
        let m = self.spec().mass;
        if self.is_lane() { m * 2.5 } else { m }
    }

    /// Two collision circles (front, back) and their radius.
    pub fn circles(&self) -> ([Vec2; 2], f32) {
        let s = self.spec();
        let r = s.wid * 0.5;
        let off = (s.len * 0.5 - r).max(0.0);
        let f = self.forward();
        ([self.pos + f * off, self.pos - f * off], r)
    }

    /// Arcade top-down car physics for driven / free vehicles.
    pub fn physics(&mut self, input: Input, dt: f32, rng: &mut impl Rng, fx: &mut Fx) {
        const BRAKE: f32 = 700.0;
        let spec = self.spec();
        let (f, r) = (self.forward(), self.right());
        let mut vf = self.vel.dot(f);
        let mut vl = self.vel.dot(r);
        let damaged = if self.health < spec.health * 0.3 {
            0.7
        } else {
            1.0
        };
        let max = spec.max_speed * damaged;

        self.brake_light = false;
        if input.throttle > 0.0 {
            if vf < -10.0 {
                vf += BRAKE * input.throttle * dt;
                self.brake_light = true;
            } else if vf < max {
                let falloff = 1.0 - (vf / max).clamp(0.0, 1.0) * 0.6;
                vf += spec.accel * input.throttle * falloff * damaged * dt;
            }
        } else if input.throttle < 0.0 {
            if vf > 10.0 {
                vf -= BRAKE * -input.throttle * dt;
                self.brake_light = true;
            } else if vf > -max * 0.35 {
                vf -= spec.accel * 0.6 * -input.throttle * dt;
            }
        } else {
            let coast = 90.0 * dt;
            vf = if vf.abs() < coast {
                0.0
            } else {
                vf - coast * vf.signum()
            };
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

        let (f, r) = (self.forward(), self.right());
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

    /// Resolve against buildings and world edges, returning the hardest impact.
    pub fn collide_city(&mut self, city: &City) -> Option<Impact> {
        let (circles, r) = self.circles();
        let mut worst: Option<Impact> = None;
        for c in circles {
            let mut p = c;
            let Some(n) = city.collide_circle(&mut p, r) else {
                continue;
            };
            self.pos += p - c;
            let vn = self.vel.dot(n);
            if vn >= 0.0 {
                continue;
            }
            self.vel -= n * vn * 1.35;
            self.vel *= 0.85;
            let side = (c - self.pos).perp_dot(n);
            self.ang_vel += side.signum() * (-vn / 300.0).min(2.5);
            if worst.is_none_or(|w| -vn > w.speed) {
                worst = Some(Impact {
                    speed: -vn,
                    point: p - n * r,
                });
            }
        }
        worst
    }
}

/// Circle-pair collision between two vehicles with impulse exchange and damage.
///
/// Lane cars hit hard are knocked out of their lane (they become [`Ctrl::Idle`]);
/// lighter bumps just stop them.
pub fn collide(a: &mut Vehicle, b: &mut Vehicle) -> Option<Impact> {
    const RESTITUTION: f32 = 0.35;
    const DAMAGE_THRESHOLD: f32 = 60.0;

    let (ca, ra) = a.circles();
    let (cb, rb) = b.circles();
    let (n, pen, point) = ca
        .iter()
        .flat_map(|&pa| cb.iter().map(move |&pb| (pa, pb)))
        .filter_map(|(pa, pb)| {
            let d = pa - pb;
            let pen = ra + rb - d.length();
            (pen > 0.0).then(|| (d.normalize_or(Vec2::X), pen, (pa + pb) * 0.5))
        })
        .max_by(|x, y| x.1.total_cmp(&y.1))?;

    let (ma, mb) = (a.collision_mass(), b.collision_mass());
    let vn = (a.vel - b.vel).dot(n);
    let impact = (-vn).max(0.0);

    let (a_player, b_player) = (a.is_player(), b.is_player());
    for (v, other_is_player) in [(&mut *a, b_player), (&mut *b, a_player)] {
        if let Ctrl::Lane(ai) = &mut v.ctrl {
            if impact > 70.0 || (other_is_player && impact > 40.0) {
                v.ctrl = Ctrl::Idle;
            } else {
                ai.speed = 0.0;
            }
        }
    }

    // Positional correction: kinematic lane cars don't move.
    let push = |v: &Vehicle, m: f32| if v.is_lane() { 0.0 } else { 1.0 / m };
    let (push_a, push_b) = (push(a, ma), push(b, mb));
    let total = (push_a + push_b).max(1e-4);
    a.pos += n * pen * push_a / total;
    b.pos -= n * pen * push_b / total;

    if vn < 0.0 {
        let j = -(1.0 + RESTITUTION) * vn / (1.0 / ma + 1.0 / mb);
        let spin = (impact / 260.0).min(3.0);
        if !a.is_lane() {
            a.vel += n * (j / ma);
            a.ang_vel += (point - a.pos).perp_dot(n).signum() * spin;
        }
        if !b.is_lane() {
            b.vel -= n * (j / mb);
            b.ang_vel -= (point - b.pos).perp_dot(n).signum() * spin;
        }
        if impact > DAMAGE_THRESHOLD {
            let dmg = (impact - DAMAGE_THRESHOLD) * 0.09 * 2.0 / (ma + mb);
            // Arcade-forgiving: the player's ride shrugs off more punishment.
            let toughness = |player: bool| if player { 0.5 } else { 1.0 };
            a.health -= dmg * mb * toughness(a_player);
            b.health -= dmg * ma * toughness(b_player);
        }
    }
    Some(Impact {
        speed: impact,
        point,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parked(model: Model, pos: Vec2) -> Vehicle {
        Vehicle::new(model, pos, 0.0, WHITE, Ctrl::Idle)
    }

    #[test]
    fn specs_derive_from_sedan() {
        assert_eq!(Model::Taxi.spec().len, Model::Sedan.spec().len);
        assert!(Model::Sports.spec().max_speed > Model::Sedan.spec().max_speed);
    }

    #[test]
    fn separated_cars_do_not_collide() {
        let mut a = parked(Model::Sedan, vec2(0.0, 0.0));
        let mut b = parked(Model::Sedan, vec2(100.0, 0.0));
        assert!(collide(&mut a, &mut b).is_none());
    }

    #[test]
    fn head_on_crash_pushes_apart_and_damages() {
        let mut a = parked(Model::Sedan, vec2(0.0, 0.0));
        let mut b = parked(Model::Sedan, vec2(30.0, 0.0));
        a.vel = vec2(300.0, 0.0);
        b.vel = vec2(-300.0, 0.0);
        let hit = collide(&mut a, &mut b).expect("overlapping cars collide");
        assert!(hit.speed > 500.0);
        assert!(a.vel.x < 0.0 && b.vel.x > 0.0, "velocities reverse");
        assert!(b.pos.x - a.pos.x > 30.0, "pushed apart");
        assert!(a.health < Model::Sedan.spec().health);
        assert_eq!(a.health, b.health, "equal masses take equal damage");
    }

    #[test]
    fn hard_hit_knocks_lane_car_out_of_lane() {
        let mut lane = Vehicle::new(
            Model::Sedan,
            vec2(30.0, 0.0),
            0.0,
            WHITE,
            Ctrl::Lane(LaneAi::new(Dir::E, 0.0, 120.0)),
        );
        let mut rammer = parked(Model::Sedan, vec2(0.0, 0.0));
        rammer.vel = vec2(400.0, 0.0);
        collide(&mut rammer, &mut lane);
        assert!(matches!(lane.ctrl, Ctrl::Idle));
    }
}
