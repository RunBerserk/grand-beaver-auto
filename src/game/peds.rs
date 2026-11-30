//! Pedestrians strolling around block sidewalks.

use ::rand::Rng;
use macroquad::prelude::*;

use crate::city::{BlockKind, City, SIDEWALK};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PedState {
    Walk,
    Flee(f32),
    Down(f32),
}

#[derive(Clone, Debug)]
pub struct Ped {
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub block: usize,
    pub t: f32,
    pub dir: f32,
    pub speed: f32,
    pub state: PedState,
    /// Vest color.
    pub shirt: Color,
    pub fur: Color,
    pub step: f32,
}

const FURS: [Color; 4] = [
    Color::new(0.47, 0.3, 0.17, 1.0),
    Color::new(0.38, 0.24, 0.14, 1.0),
    Color::new(0.55, 0.37, 0.22, 1.0),
    Color::new(0.3, 0.2, 0.13, 1.0),
];

const SHIRTS: [Color; 7] = [
    Color::new(0.9, 0.3, 0.4, 1.0),
    Color::new(0.3, 0.6, 0.95, 1.0),
    Color::new(0.95, 0.8, 0.3, 1.0),
    Color::new(0.4, 0.85, 0.5, 1.0),
    Color::new(0.75, 0.45, 0.95, 1.0),
    Color::new(0.9, 0.9, 0.92, 1.0),
    Color::new(0.25, 0.25, 0.3, 1.0),
];

fn path_rect(city: &City, block: usize) -> Rect {
    let r = city.blocks[block].rect;
    let h = SIDEWALK * 0.5;
    Rect::new(r.x + h, r.y + h, r.w - SIDEWALK, r.h - SIDEWALK)
}

fn perimeter_point(r: Rect, t: f32) -> (Vec2, Vec2) {
    let p = 2.0 * (r.w + r.h);
    let t = t.rem_euclid(p);
    if t < r.w {
        (vec2(r.x + t, r.y), vec2(1.0, 0.0))
    } else if t < r.w + r.h {
        (vec2(r.right(), r.y + t - r.w), vec2(0.0, 1.0))
    } else if t < 2.0 * r.w + r.h {
        (
            vec2(r.right() - (t - r.w - r.h), r.bottom()),
            vec2(-1.0, 0.0),
        )
    } else {
        (
            vec2(r.x, r.bottom() - (t - 2.0 * r.w - r.h)),
            vec2(0.0, -1.0),
        )
    }
}

fn project(r: Rect, p: Vec2) -> f32 {
    let candidates = [
        ((p.x - r.x).clamp(0.0, r.w), (p.y - r.y).abs()),
        (r.w + (p.y - r.y).clamp(0.0, r.h), (p.x - r.right()).abs()),
        (
            r.w + r.h + (r.right() - p.x).clamp(0.0, r.w),
            (p.y - r.bottom()).abs(),
        ),
        (
            2.0 * r.w + r.h + (r.bottom() - p.y).clamp(0.0, r.h),
            (p.x - r.x).abs(),
        ),
    ];
    candidates
        .iter()
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map(|c| c.0)
        .unwrap_or(0.0)
}

impl Ped {
    pub fn spawn(city: &City, rng: &mut impl Rng) -> Self {
        let candidates: Vec<usize> = city
            .blocks
            .iter()
            .enumerate()
            .filter(|(_, b)| b.kind != BlockKind::Lot)
            .map(|(i, _)| i)
            .collect();
        let block = candidates[rng.random_range(0..candidates.len())];
        let r = path_rect(city, block);
        let t = rng.random_range(0.0..2.0 * (r.w + r.h));
        let (pos, _) = perimeter_point(r, t);
        Self {
            pos,
            vel: Vec2::ZERO,
            angle: 0.0,
            block,
            t,
            dir: if rng.random_bool(0.5) { 1.0 } else { -1.0 },
            speed: rng.random_range(28.0..48.0),
            state: PedState::Walk,
            shirt: SHIRTS[rng.random_range(0..SHIRTS.len())],
            fur: FURS[rng.random_range(0..FURS.len())],
            step: rng.random_range(0.0..6.0),
        }
    }

    /// A ped bailing out of a car (carjack victim).
    pub fn bail(pos: Vec2, from: Vec2, city: &City, rng: &mut impl Rng) -> Self {
        let mut p = Self::spawn(city, rng);
        p.pos = pos;
        p.state = PedState::Flee(5.0);
        p.vel = (pos - from).normalize_or(vec2(1.0, 0.0)) * 120.0;
        p.rejoin(city);
        p.pos = pos;
        p
    }

    fn rejoin(&mut self, city: &City) {
        // Nearest block whose sidewalk ring is closest.
        let mut best = (self.block, f32::MAX);
        for (i, b) in city.blocks.iter().enumerate() {
            if b.kind == BlockKind::Lot {
                continue;
            }
            let r = path_rect(city, i);
            let t = project(r, self.pos);
            let d = (perimeter_point(r, t).0 - self.pos).length();
            if d < best.1 {
                best = (i, d);
            }
        }
        self.block = best.0;
        self.t = project(path_rect(city, self.block), self.pos);
    }

    pub fn knock(&mut self, vel: Vec2) {
        self.state = PedState::Down(2.5);
        self.vel = vel;
    }

    pub fn is_down(&self) -> bool {
        matches!(self.state, PedState::Down(_))
    }

    pub fn update(&mut self, dt: f32, city: &City, threat: Option<Vec2>) {
        self.step += dt * 10.0;
        match self.state {
            PedState::Walk => {
                if let Some(t) = threat {
                    self.state = PedState::Flee(3.0);
                    self.vel = (self.pos - t).normalize_or(vec2(1.0, 0.0)) * 130.0;
                    return;
                }
                let r = path_rect(city, self.block);
                self.t += self.dir * self.speed * dt;
                let (target, tangent) = perimeter_point(r, self.t);
                // Ease back onto the path if displaced.
                let to = target - self.pos;
                if to.length() > 2.0 {
                    let step = (self.speed * 1.5 * dt).min(to.length());
                    self.pos += to.normalize() * step;
                    self.angle = to.y.atan2(to.x);
                } else {
                    self.pos = target;
                    self.angle = (tangent * self.dir).y.atan2((tangent * self.dir).x);
                }
            }
            PedState::Flee(t) => {
                let t = t - dt;
                if let Some(th) = threat {
                    let away = (self.pos - th).normalize_or(vec2(1.0, 0.0));
                    self.vel = self.vel.lerp(away * 140.0, (4.0 * dt).min(1.0));
                }
                self.pos += self.vel * dt;
                city.collide_circle(&mut self.pos, 5.0);
                self.angle = self.vel.y.atan2(self.vel.x);
                self.step += dt * 8.0;
                if t <= 0.0 {
                    self.state = PedState::Walk;
                    self.rejoin(city);
                } else {
                    self.state = PedState::Flee(t);
                }
            }
            PedState::Down(t) => {
                let t = t - dt;
                self.pos += self.vel * dt;
                self.vel *= 1.0 - (4.0 * dt).min(1.0);
                self.angle += self.vel.length() * dt * 0.05;
                city.collide_circle(&mut self.pos, 5.0);
                if t <= 0.0 {
                    self.state = PedState::Flee(2.0);
                    self.vel = Vec2::ZERO;
                } else {
                    self.state = PedState::Down(t);
                }
            }
        }
    }
}
