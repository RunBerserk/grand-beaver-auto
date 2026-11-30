//! The player: walking, getting in and out of cars, abilities, style bonuses, respawns.

use macroquad::prelude::*;

use super::police::Crime;
use super::{Downed, DownedState, FOOT_RADIUS, Game, Job};
use crate::audio::Sfx;
use crate::city::{
    Dir, ROAD_HALF, junction_pos, lane_junction, nearest_road, next_junction, road_c,
};
use crate::input::Controls;
use crate::lights::Signal;
use crate::palette::{ALERT_RED, NEON_CYAN, NEON_GREEN, NEON_PINK};
use crate::peds::Ped;
use crate::vehicle::{Ctrl, Vehicle};

const MAX_HEALTH: f32 = 100.0;
const WALK_SPEED: f32 = 115.0;
const SPRINT_SPEED: f32 = 190.0;
/// How close (beyond a car's half-length) you must be to get in.
const ENTER_RANGE: f32 = 26.0;
const MAX_ENTER_SPEED: f32 = 70.0;
const MAX_EXIT_SPEED: f32 = 90.0;

pub const HACK_COOLDOWN: f32 = 9.0;
pub const EMP_COOLDOWN: f32 = 16.0;
const HACKED_JUNCTIONS: usize = 3;
const EMP_RADIUS: f32 = 240.0;
const EMP_STUN: f32 = 4.0;

const GREEN_WAVE_SPEED: f32 = 230.0;
const COMBO_WINDOW: f32 = 7.0;
const NEAR_MISS_SPEED: f32 = 240.0;
const NEAR_MISS_GAP: f32 = 9.0;
const NEAR_MISS_REWARD: i64 = 15;
const DRIFT_SPEED: f32 = 170.0;
const DRIFT_MIN_SECONDS: f32 = 0.9;

pub struct Player {
    pub pos: Vec2,
    pub angle: f32,
    pub health: f32,
    /// Walk-cycle phase for animation.
    pub step: f32,
    /// Last red-light probe while driving, to detect crossing a stop line.
    lane_probe: Option<LaneProbe>,
}

impl Player {
    pub(super) fn new(pos: Vec2) -> Self {
        Self {
            pos,
            angle: 0.0,
            health: MAX_HEALTH,
            step: 0.0,
            lane_probe: None,
        }
    }
}

/// Where the player's car is relative to the next stop line on its lane.
#[derive(Clone, Copy, Debug, PartialEq)]
struct LaneProbe {
    dir: Dir,
    junction: usize,
    to_stop: f32,
}

/// Driving-style bonuses in progress.
#[derive(Clone, Copy, Debug, Default)]
pub struct Style {
    /// Consecutive green lights crossed at speed.
    pub combo: u32,
    combo_timer: f32,
    /// Seconds of the current drift.
    drift: f32,
}

impl Game {
    pub(super) fn handle_actions(&mut self, controls: &Controls) {
        if controls.toggle_ai {
            self.show_ai = !self.show_ai;
        }
        if controls.enter {
            match self.player_vehicle() {
                Some(i) => self.exit_vehicle(i),
                None => self.enter_nearest_vehicle(),
            }
        }
        if controls.hack {
            self.signal_hack();
        }
        if controls.emp {
            self.emp();
        }
    }

    fn exit_vehicle(&mut self, i: usize) {
        let v = &mut self.vehicles[i];
        if v.speed() > MAX_EXIT_SPEED {
            return;
        }
        v.ctrl = Ctrl::Idle;
        // Step out on the driver's (left) side unless a wall is in the way.
        let side = v.right() * (v.spec().wid * 0.5 + 10.0);
        let (left, right) = (v.pos - side, v.pos + side);
        self.player.pos = if self.city.point_blocked(left) {
            right
        } else {
            left
        };
        self.player.angle = v.angle;
        self.player.lane_probe = None;
        self.sound(Sfx::Door, self.player.pos);
    }

    fn enter_nearest_vehicle(&mut self) {
        let pos = self.player.pos;
        let nearest = self
            .vehicles
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.wrecked && v.speed() < MAX_ENTER_SPEED)
            .map(|(i, v)| (i, v.pos.distance(pos) - v.spec().len * 0.5))
            .filter(|&(_, d)| d < ENTER_RANGE)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = nearest else { return };

        let (had_driver, is_cop, vpos) = {
            let v = &self.vehicles[i];
            (
                matches!(v.ctrl, Ctrl::Lane(_) | Ctrl::Cop(_)),
                v.is_cop(),
                v.pos,
            )
        };
        if had_driver {
            // The driver bails out and runs.
            let out = vpos + (vpos - pos).normalize_or(Vec2::X) * 22.0;
            let ped = Ped::bail(out, pos, &self.city, &mut self.rng);
            self.peds.push(ped);
            let (crime, label) = if is_cop {
                (Crime::STEAL_COP_CAR, "STOLE A COP CAR!")
            } else {
                (Crime::CARJACK, "CARJACKED")
            };
            self.commit_crime(crime, vpos);
            self.fx.text(vpos, label, NEON_PINK);
        }

        let v = &mut self.vehicles[i];
        if let Ctrl::Lane(ai) = v.ctrl {
            v.vel = ai.dir.vec() * ai.speed;
        }
        v.ctrl = Ctrl::Player;
        v.driver = false;
        let (name, at) = (v.spec().name, v.pos);
        self.fx.text(at - vec2(0.0, 30.0), name, NEON_CYAN);
        self.sound(Sfx::Door, at);
    }

    pub(super) fn walk(&mut self, controls: &Controls, dt: f32) {
        let dir = controls.walk_dir();
        if dir != Vec2::ZERO {
            let (speed, cadence) = if controls.sprint {
                (SPRINT_SPEED, 16.0)
            } else {
                (WALK_SPEED, 11.0)
            };
            self.player.pos += dir * speed * dt;
            self.player.angle = dir.to_angle();
            self.player.step += dt * cadence;
        }
        self.city.collide_circle(&mut self.player.pos, FOOT_RADIUS);
    }

    /// Force the next junctions in the facing direction green: an instant green wave.
    fn signal_hack(&mut self) {
        if self.cooldowns.hack > 0.0 {
            return;
        }
        let pos = self.player_pos();
        let (dir, _) = Dir::from_angle(self.player_angle());
        let lateral = dir.lateral(pos);
        let mut along = dir.along(pos);
        let mut hacked = 0;
        for k in 0..HACKED_JUNCTIONS {
            let Some(cross) = next_junction(dir, along) else {
                break;
            };
            let jid = lane_junction(dir, lateral, cross);
            self.lights.hack(jid, dir.vertical(), 5.5 + k as f32 * 1.5);
            self.fx.ring(junction_pos(jid), NEON_GREEN);
            along = road_c(cross) * dir.sign() + ROAD_HALF + 1.0;
            hacked += 1;
        }
        if hacked > 0 {
            self.cooldowns.hack = HACK_COOLDOWN;
            self.fx
                .text(pos - vec2(0.0, 34.0), "GREEN WAVE HACK", NEON_GREEN);
            self.sound(Sfx::Hack, pos);
        }
    }

    /// Stall every Ranger (and stop civilians) within range.
    fn emp(&mut self) {
        if self.cooldowns.emp > 0.0 {
            return;
        }
        let pos = self.player_pos();
        self.cooldowns.emp = EMP_COOLDOWN;
        self.fx.ring(pos, NEON_CYAN);
        self.fx.screen_shake(6.0);
        self.sound(Sfx::Emp, pos);
        let mut stunned = 0;
        for v in self
            .vehicles
            .iter_mut()
            .filter(|v| v.pos.distance(pos) <= EMP_RADIUS)
        {
            match &mut v.ctrl {
                Ctrl::Cop(ai) => {
                    ai.stunned = EMP_STUN;
                    stunned += 1;
                }
                Ctrl::Lane(ai) => ai.speed = 0.0,
                _ => {}
            }
        }
        self.fx
            .text(pos - vec2(0.0, 34.0), format!("EMP x{stunned}"), NEON_CYAN);
    }

    /// Red lights, green waves, near misses and drifts for the player's car.
    pub(super) fn track_style(&mut self, dt: f32) {
        self.style.combo_timer -= dt;
        if self.style.combo_timer <= 0.0 {
            self.style.combo = 0;
        }
        let Some(i) = self.player_vehicle() else {
            self.player.lane_probe = None;
            self.style.drift = 0.0;
            return;
        };
        let car = self.vehicles[i].clone();
        self.check_signal_crossing(&car);
        self.check_near_miss(i, &car);
        self.check_drift(&car, dt);
    }

    fn check_signal_crossing(&mut self, car: &Vehicle) {
        let probe = lane_probe(car);
        if let (Some(prev), Some(now)) = (self.player.lane_probe, probe)
            && prev.dir == now.dir
            && prev.junction == now.junction
            && prev.to_stop > 0.0
            && now.to_stop <= 0.0
        {
            let speed = car.speed();
            let pos = car.pos;
            match self.lights.junctions[now.junction].signal(now.dir.vertical()) {
                Signal::Red => {
                    self.style.combo = 0;
                    self.commit_crime(Crime::RED_LIGHT, pos);
                    self.fx.text(pos - vec2(0.0, 30.0), "RAN A RED", ALERT_RED);
                    self.sound(Sfx::RedLight, pos);
                }
                Signal::Green | Signal::Yellow if speed > GREEN_WAVE_SPEED => {
                    self.style.combo += 1;
                    self.style.combo_timer = COMBO_WINDOW;
                    let bonus = 10 * i64::from(self.style.combo);
                    self.cash += bonus;
                    let label = format!("GREEN WAVE x{}  +${bonus}", self.style.combo);
                    self.fx.text(pos - vec2(0.0, 30.0), label, NEON_GREEN);
                    self.sound(Sfx::Combo, pos);
                }
                _ => {}
            }
        }
        self.player.lane_probe = probe;
    }

    fn check_near_miss(&mut self, me: usize, car: &Vehicle) {
        if car.speed() <= NEAR_MISS_SPEED || self.cooldowns.near_miss > 0.0 {
            return;
        }
        let len = car.spec().len;
        let close = self.vehicles.iter().enumerate().any(|(j, o)| {
            let gap = o.pos.distance(car.pos) - (len + o.spec().len) * 0.5;
            j != me && o.is_lane() && (0.0..NEAR_MISS_GAP).contains(&gap)
        });
        if close {
            self.cooldowns.near_miss = 0.8;
            self.cash += NEAR_MISS_REWARD;
            let label = format!("NEAR MISS +${NEAR_MISS_REWARD}");
            self.fx.text(car.pos - vec2(0.0, 40.0), label, NEON_CYAN);
            self.sound(Sfx::NearMiss, car.pos);
        }
    }

    fn check_drift(&mut self, car: &Vehicle, dt: f32) {
        if car.skidding && car.speed() > DRIFT_SPEED {
            self.style.drift += dt;
            return;
        }
        let drift = std::mem::take(&mut self.style.drift);
        if drift > DRIFT_MIN_SECONDS {
            let pay = (drift * 25.0) as i64;
            self.cash += pay;
            let label = format!("DRIFT {drift:.1}s  +${pay}");
            self.fx.text(car.pos - vec2(0.0, 40.0), label, NEON_PINK);
            self.sound(Sfx::Pickup, car.pos);
        }
    }

    /// Damage the player on foot; flatlines them at zero health.
    pub(super) fn hurt(&mut self, amount: f32) {
        self.player.health -= amount;
        if self.player.health <= 0.0 {
            self.knock_out(Downed::Flatlined);
        }
    }

    pub(super) fn knock_out(&mut self, kind: Downed) {
        if self.downed.is_some() {
            return;
        }
        self.downed = Some(DownedState::new(kind));
        let sfx = match kind {
            Downed::Cuffed => Sfx::Cuffed,
            Downed::Flatlined => Sfx::Flatlined,
        };
        self.sound(sfx, self.player_pos());
    }

    /// Back on your feet at the precinct or the clinic, a little poorer.
    pub(super) fn respawn(&mut self, kind: Downed) {
        let (pos, loss, msg) = match kind {
            Downed::Cuffed => (
                vec2(road_c(1) + ROAD_HALF + 8.0, road_c(1) + 140.0),
                0.25,
                "Released from the Ranger station",
            ),
            Downed::Flatlined => (
                vec2(road_c(5) - ROAD_HALF - 8.0, road_c(5) + 140.0),
                0.15,
                "Patched up at Lodgeville General",
            ),
        };
        if let Some(i) = self.player_vehicle() {
            self.vehicles[i].ctrl = Ctrl::Idle;
        }
        self.cash -= (self.cash as f32 * loss) as i64;
        self.player = Player::new(pos);
        self.clear_heat();
        self.style.combo = 0;
        self.downed = None;
        // Pursuers stand down; the ones close by are sent home.
        for v in self.vehicles.iter_mut().filter(|v| v.is_cop()) {
            v.ctrl = Ctrl::Idle;
        }
        self.vehicles
            .retain(|v| !v.is_cop() || v.pos.distance(pos) > 900.0);
        self.cam = pos;
        if matches!(self.job, Job::Active { .. }) {
            self.new_offer();
        }
        self.announce(msg, NEON_CYAN, 2.5);
    }
}

/// Probe the player's car against the next stop line, if it is driving along a lane.
fn lane_probe(car: &Vehicle) -> Option<LaneProbe> {
    let (dir, err) = Dir::from_angle(car.vel.to_angle());
    let lateral = dir.lateral(car.pos);
    let on_lane = (lateral - nearest_road(lateral).1).abs() < ROAD_HALF;
    if err >= 0.5 || !on_lane || car.speed() <= 30.0 {
        return None;
    }
    let along = dir.along(car.pos);
    next_junction(dir, along).map(|cross| LaneProbe {
        dir,
        junction: lane_junction(dir, lateral, cross),
        to_stop: road_c(cross) * dir.sign() - ROAD_HALF - (along + car.spec().len * 0.5),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::input::Controls;

    const VIEW: Vec2 = vec2(640.0, 400.0);

    #[test]
    fn walk_to_starter_car_and_get_in() {
        let mut game = Game::new(7);
        let walk = Controls {
            down: true,
            ..Controls::default()
        };
        for _ in 0..20 {
            game.update(1.0 / 60.0, &walk, VIEW);
        }
        let enter = Controls {
            enter: true,
            ..Controls::default()
        };
        game.update(1.0 / 60.0, &enter, VIEW);
        let car = game.player_car().expect("player got into the birch rocket");
        assert_eq!(car.spec().name, "Birch Rocket");
        assert_eq!(game.stars(), 0, "an empty parked car is not a carjacking");
    }

    #[test]
    fn respawn_resets_player_and_heat() {
        let mut game = Game::new(7);
        game.cash = 1000;
        game.heat.level = 3.5;
        game.player.health = 1.0;
        game.knock_out(Downed::Flatlined);
        game.respawn(Downed::Flatlined);
        assert_eq!(game.player.health, MAX_HEALTH);
        assert_eq!(game.stars(), 0);
        assert_eq!(game.cash, 850);
        assert!(game.downed.is_none());
    }
}
