//! Crashes, pedestrians getting bowled over, burning wrecks and explosions.

use ::rand::Rng;
use macroquad::prelude::*;

use super::police::Crime;
use super::{FOOT_RADIUS, Game, SoundEvent, crash_sound};
use crate::audio::Sfx;
use crate::palette::NEON_PINK;
use crate::vehicle::{self, Ctrl};

/// Closing speed above which a crash makes sparks and noise.
const LOUD_CRASH: f32 = 50.0;
/// Closing speed above which ramming counts as a crime.
const CRIMINAL_CRASH: f32 = 110.0;
/// Cars faster than this knock pedestrians over instead of nudging them.
const KNOCKDOWN_SPEED: f32 = 60.0;
const BURN_SECONDS: f32 = 3.5;
const BLAST_RADIUS: f32 = 110.0;

impl Game {
    /// Pairwise car collisions, plus the crime / feedback when the player is involved.
    pub(super) fn vehicle_collisions(&mut self) {
        let player = self.player_vehicle();
        let n = self.vehicles.len();
        for i in 0..n {
            for j in (i + 1)..n {
                let (head, tail) = self.vehicles.split_at_mut(j);
                let (a, b) = (&mut head[i], &mut tail[0]);
                if a.pos.distance_squared(b.pos) > 70.0 * 70.0 || (a.is_lane() && b.is_lane()) {
                    continue;
                }
                let Some(hit) = vehicle::collide(a, b) else {
                    continue;
                };
                let involves_player = player == Some(i) || player == Some(j);
                if hit.speed > LOUD_CRASH {
                    self.fx
                        .sparks(&mut self.rng, hit.point, (hit.speed / 35.0) as usize + 2);
                    self.sound(crash_sound(hit.speed, 200.0), hit.point);
                    if involves_player {
                        self.fx.screen_shake(hit.speed / 35.0);
                    }
                }
                if involves_player && hit.speed > CRIMINAL_CRASH && self.cooldowns.crime <= 0.0 {
                    let other = if player == Some(i) { j } else { i };
                    self.cooldowns.crime = 0.6;
                    let crime = if self.vehicles[other].is_cop() {
                        Crime::RAM_COP
                    } else {
                        Crime::RAM_CIVILIAN
                    };
                    self.commit_crime(crime, hit.point);
                }
            }
        }
    }

    /// Cars vs pedestrians and vs the player on foot.
    pub(super) fn ped_hits(&mut self) {
        let player_car = self.player_vehicle();
        let player_on_foot = player_car.is_none() && self.downed.is_none();
        let mut peds_hit_by_player = 0;
        let mut player_hit: Option<(f32, Vec2)> = None;

        for (vi, v) in self.vehicles.iter_mut().enumerate() {
            let speed = v.speed();
            let (circles, r) = v.circles();
            for p in self.peds.iter_mut().filter(|p| !p.is_down()) {
                if !circles.iter().any(|c| p.pos.distance(*c) < r + 6.0) {
                    continue;
                }
                let away = (p.pos - v.pos).normalize_or(Vec2::X);
                if speed > KNOCKDOWN_SPEED {
                    p.knock(v.vel * 0.9 + away * 80.0);
                    if Some(vi) == player_car {
                        peds_hit_by_player += 1;
                    }
                } else {
                    p.pos = v.pos + away * (v.spec().len * 0.5 + 8.0);
                }
            }
            if player_on_foot {
                for c in circles {
                    let min = r + FOOT_RADIUS;
                    let d = self.player.pos - c;
                    if d.length() < min {
                        let n = d.normalize_or(Vec2::X);
                        self.player.pos = c + n * min;
                        let closing = v.vel.dot(-n).max(0.0);
                        if closing > 90.0 {
                            player_hit = Some((closing, n));
                        }
                    }
                }
            }
        }

        for _ in 0..peds_hit_by_player {
            let pos = self.player_pos();
            self.commit_crime(Crime::HIT_PEDESTRIAN, pos);
            self.fx
                .text(pos - vec2(0.0, 30.0), "PEDESTRIAN DOWN", NEON_PINK);
            self.sound(Sfx::Thud, pos);
        }
        if let Some((closing, n)) = player_hit {
            self.player.pos += n * 18.0;
            self.fx.screen_shake(8.0);
            self.hurt(closing * 0.18);
        }
    }

    /// Smoke from damaged cars; dead cars burn for a few seconds, then explode.
    pub(super) fn burn_and_explode(&mut self, dt: f32) {
        let mut blasts = Vec::new();
        for (i, v) in self
            .vehicles
            .iter_mut()
            .enumerate()
            .filter(|(_, v)| !v.wrecked)
        {
            let max = v.spec().health;
            if v.health < max * 0.35 && self.rng.random_bool(0.3) {
                let dark = if v.health < max * 0.15 { 0.6 } else { 0.0 };
                let engine = v.pos + v.forward() * v.spec().len * 0.3;
                self.fx.smoke(&mut self.rng, engine, vec2(0.0, -20.0), dark);
            }
            if v.health <= 0.0 && v.burn.is_none() {
                v.burn = Some(BURN_SECONDS);
                if matches!(v.ctrl, Ctrl::Lane(_) | Ctrl::Cop(_)) {
                    v.ctrl = Ctrl::Idle;
                }
            }
            if let Some(t) = &mut v.burn {
                *t -= dt;
                if self.rng.random_bool(0.8) {
                    self.fx.fire(&mut self.rng, v.pos);
                }
                if *t <= 0.0 {
                    v.burn = None;
                    v.wrecked = true;
                    blasts.push(i);
                }
            }
        }
        for i in blasts {
            self.explode(i);
        }
    }

    /// Blow up vehicle `i`: shockwave damage, knockback, and heat if it was near the player.
    fn explode(&mut self, i: usize) {
        let pos = self.vehicles[i].pos;
        let was_cop = self.vehicles[i].is_cop();
        self.fx.explosion(&mut self.rng, pos);
        self.sounds.push(SoundEvent {
            sfx: Sfx::Explosion,
            pos,
        });
        if self.vehicles[i].is_player() {
            self.vehicles[i].ctrl = Ctrl::Idle;
            self.player.pos = pos;
            self.knock_out(super::Downed::Flatlined);
        }
        self.vehicles[i].vel = Vec2::ZERO;
        if self.player_pos().distance(pos) < 600.0 {
            let crime = if was_cop {
                Crime::WRECK_COP
            } else {
                Crime::WRECK_CAR
            };
            self.commit_crime(crime, pos);
        }

        for (j, v) in self.vehicles.iter_mut().enumerate() {
            let d = v.pos - pos;
            let dist = d.length();
            if j == i || dist >= BLAST_RADIUS {
                continue;
            }
            let k = 1.0 - dist / BLAST_RADIUS;
            v.health -= 70.0 * k;
            if v.is_lane() {
                v.ctrl = Ctrl::Idle;
            }
            v.vel += d.normalize_or(Vec2::X) * 320.0 * k;
            v.ang_vel += 4.0 * k;
        }
        for p in self.peds.iter_mut().filter(|p| p.pos.distance(pos) < 120.0) {
            p.knock((p.pos - pos).normalize_or(Vec2::X) * 260.0);
        }
        if self.player_vehicle().is_none() && self.downed.is_none() {
            let d = self.player.pos - pos;
            if d.length() < BLAST_RADIUS {
                self.player.pos += d.normalize_or(Vec2::X) * 30.0;
                self.hurt(90.0 * (1.0 - d.length() / BLAST_RADIUS));
            }
        }
    }
}
