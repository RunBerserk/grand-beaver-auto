//! Particles, skid marks, floating text and screen shake.

use ::rand::Rng;
use macroquad::prelude::*;

#[derive(Clone, Copy)]
pub struct Particle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
    pub grow: f32,
    pub color: Color,
    pub glow: bool,
}

#[derive(Clone, Copy)]
pub struct Skid {
    pub a: Vec2,
    pub b: Vec2,
    pub life: f32,
}

#[derive(Clone)]
pub struct FloatText {
    pub pos: Vec2,
    pub text: String,
    pub color: Color,
    pub life: f32,
}

/// A scorch mark left on the ground.
#[derive(Clone, Copy)]
pub struct Decal {
    pub pos: Vec2,
    pub radius: f32,
    pub color: Color,
}

#[derive(Default)]
pub struct Fx {
    pub particles: Vec<Particle>,
    pub skids: Vec<Skid>,
    pub texts: Vec<FloatText>,
    pub decals: Vec<Decal>,
    pub shake: f32,
    pub flash: f32,
}

const MAX_PARTICLES: usize = 2500;
const MAX_SKIDS: usize = 1800;

impl Fx {
    pub fn update(&mut self, dt: f32) {
        for p in &mut self.particles {
            p.life -= dt;
            p.pos += p.vel * dt;
            p.vel *= 1.0 - (2.5 * dt).min(1.0);
            p.size += p.grow * dt;
        }
        self.particles.retain(|p| p.life > 0.0);
        for s in &mut self.skids {
            s.life -= dt * 0.08;
        }
        self.skids.retain(|s| s.life > 0.0);
        for t in &mut self.texts {
            t.life -= dt;
            t.pos.y -= 28.0 * dt;
        }
        self.texts.retain(|t| t.life > 0.0);
        self.shake = (self.shake - dt * 30.0).max(0.0);
        self.flash = (self.flash - dt * 2.5).max(0.0);
        if self.decals.len() > 200 {
            self.decals.remove(0);
        }
    }

    fn push(&mut self, p: Particle) {
        if self.particles.len() < MAX_PARTICLES {
            self.particles.push(p);
        }
    }

    /// Shake the screen at least this hard.
    pub fn screen_shake(&mut self, amount: f32) {
        self.shake = self.shake.max(amount);
    }

    pub fn skid(&mut self, a: Vec2, b: Vec2) {
        if self.skids.len() >= MAX_SKIDS {
            self.skids.remove(0);
        }
        self.skids.push(Skid { a, b, life: 1.0 });
    }

    pub fn smoke(&mut self, rng: &mut impl Rng, pos: Vec2, vel: Vec2, dark: f32) {
        let g = rng.random_range(0.55..0.75) * (1.0 - dark);
        self.push(Particle {
            pos,
            vel: vel + vec2(rng.random_range(-20.0..20.0), rng.random_range(-20.0..20.0)),
            life: 0.9,
            max_life: 0.9,
            size: rng.random_range(4.0..7.0),
            grow: 14.0,
            color: Color::new(g, g, g + 0.05, 0.35),
            glow: false,
        });
    }

    pub fn sparks(&mut self, rng: &mut impl Rng, pos: Vec2, n: usize) {
        for _ in 0..n {
            let a = rng.random_range(0.0..std::f32::consts::TAU);
            let s = rng.random_range(80.0..320.0);
            self.push(Particle {
                pos,
                vel: vec2(a.cos(), a.sin()) * s,
                life: rng.random_range(0.15..0.45),
                max_life: 0.45,
                size: rng.random_range(1.2..2.6),
                grow: -2.0,
                color: Color::new(1.0, rng.random_range(0.6..0.95), 0.3, 1.0),
                glow: true,
            });
        }
    }

    pub fn fire(&mut self, rng: &mut impl Rng, pos: Vec2) {
        self.push(Particle {
            pos: pos + vec2(rng.random_range(-6.0..6.0), rng.random_range(-6.0..6.0)),
            vel: vec2(
                rng.random_range(-15.0..15.0),
                rng.random_range(-40.0..-10.0),
            ),
            life: 0.5,
            max_life: 0.5,
            size: rng.random_range(4.0..8.0),
            grow: -4.0,
            color: Color::new(1.0, rng.random_range(0.3..0.7), 0.05, 0.9),
            glow: true,
        });
    }

    pub fn explosion(&mut self, rng: &mut impl Rng, pos: Vec2) {
        for _ in 0..70 {
            let a = rng.random_range(0.0..std::f32::consts::TAU);
            let s = rng.random_range(40.0..380.0);
            self.push(Particle {
                pos,
                vel: vec2(a.cos(), a.sin()) * s,
                life: rng.random_range(0.4..1.1),
                max_life: 1.1,
                size: rng.random_range(6.0..16.0),
                grow: 10.0,
                color: Color::new(1.0, rng.random_range(0.25..0.8), 0.05, 0.85),
                glow: true,
            });
        }
        for _ in 0..30 {
            self.smoke(rng, pos, vec2(0.0, 0.0), 0.7);
        }
        self.sparks(rng, pos, 40);
        self.decals.push(Decal {
            pos,
            radius: 34.0,
            color: Color::new(0.0, 0.0, 0.0, 0.55),
        });
        self.screen_shake(18.0);
        self.flash = 0.6;
    }

    pub fn ring(&mut self, pos: Vec2, color: Color) {
        for k in 0..48 {
            let a = k as f32 / 48.0 * std::f32::consts::TAU;
            self.push(Particle {
                pos,
                vel: vec2(a.cos(), a.sin()) * 520.0,
                life: 0.45,
                max_life: 0.45,
                size: 3.5,
                grow: 0.0,
                color,
                glow: true,
            });
        }
    }

    pub fn text(&mut self, pos: Vec2, text: impl Into<String>, color: Color) {
        self.texts.push(FloatText {
            pos,
            text: text.into(),
            color,
            life: 1.6,
        });
    }
}
