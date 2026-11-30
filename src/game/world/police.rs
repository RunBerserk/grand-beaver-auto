//! Heat (wanted level), crimes, Ranger dispatch, pursuit AI and arrests.

use ::rand::Rng;
use macroquad::prelude::*;

use super::{Downed, Game};
use crate::audio::Sfx;
use crate::city::{City, N_ROADS, angle_diff, junction_id, junction_pos, nearest_road};
use crate::palette::NEON_GREEN;
use crate::vehicle::{CopAi, Ctrl, Input, Model, Vehicle};

/// Rangers on duty per star.
const COPS_BY_STAR: [usize; 6] = [0, 2, 3, 5, 7, 9];
const MAX_HEAT: f32 = 5.99;
/// Crimes within this distance of a cop count as witnessed.
const WITNESS_RANGE: f32 = 520.0;
/// Seconds out of sight before heat starts to drop.
const COOL_DELAY: f32 = 6.0;
const COOL_RATE: f32 = 0.22;
const SPAWN_INTERVAL: f32 = 1.2;
/// Seconds pinned next to a cop before getting cuffed.
const ARREST_IN_CAR: f32 = 2.2;
const ARREST_ON_FOOT: f32 = 1.0;

/// Wanted level: `level` in `[0, 6)`; whole numbers are stars.
#[derive(Clone, Copy, Debug, Default)]
pub struct Heat {
    pub level: f32,
    /// A cop has line of sight to the player right now.
    pub seen: bool,
    /// Seconds since a cop last saw the player.
    cool: f32,
    /// Accumulated arrest time.
    arrest: f32,
}

impl Heat {
    pub fn stars(&self) -> usize {
        (self.level.floor() as usize).min(5)
    }

    fn clear(&mut self) {
        *self = Self::default();
    }
}

/// How much heat a crime adds, and the extra if a cop saw it.
#[derive(Clone, Copy, Debug)]
pub(super) struct Crime {
    base: f32,
    witnessed: f32,
}

impl Crime {
    pub const RED_LIGHT: Crime = Crime::new(0.22, 0.5);
    pub const CARJACK: Crime = Crime::new(0.35, 0.6);
    pub const STEAL_COP_CAR: Crime = Crime::new(1.5, 0.5);
    pub const HIT_PEDESTRIAN: Crime = Crime::new(0.4, 0.6);
    pub const RAM_COP: Crime = Crime::new(0.6, 0.0);
    pub const RAM_CIVILIAN: Crime = Crime::new(0.08, 0.25);
    pub const WRECK_COP: Crime = Crime::new(1.0, 0.2);
    pub const WRECK_CAR: Crime = Crime::new(0.2, 0.2);

    const fn new(base: f32, witnessed: f32) -> Self {
        Self { base, witnessed }
    }
}

impl Game {
    /// Raise heat for a crime at `pos`; more if a Ranger is close enough to see it.
    pub(super) fn commit_crime(&mut self, crime: Crime, pos: Vec2) {
        let witnessed = self
            .vehicles
            .iter()
            .any(|v| v.is_cop() && !v.wrecked && v.pos.distance(pos) < WITNESS_RANGE);
        let before = self.stars();
        let added = crime.base + if witnessed { crime.witnessed } else { 0.0 };
        self.heat.level = (self.heat.level + added).min(MAX_HEAT);
        if witnessed {
            self.heat.cool = 0.0;
        }
        if self.stars() > before {
            self.sound(Sfx::StarUp, pos);
            self.fx.screen_shake(4.0);
        }
    }

    pub(super) fn police(&mut self, dt: f32) {
        self.update_heat(dt);
        self.dispatch();
        self.update_arrest(dt);
    }

    /// Line of sight keeps heat up; staying hidden lets it cool off.
    fn update_heat(&mut self, dt: f32) {
        let ppos = self.player_pos();
        self.heat.seen = self.vehicles.iter().any(|v| {
            matches!(v.ctrl, Ctrl::Cop(_))
                && v.pos.distance(ppos) < WITNESS_RANGE
                && self.city.line_of_sight(v.pos, ppos)
        });
        if self.heat.seen {
            self.heat.cool = 0.0;
            return;
        }
        self.heat.cool += dt;
        if self.heat.level > 0.0 && self.heat.cool > COOL_DELAY {
            let before = self.stars();
            self.heat.level = (self.heat.level - COOL_RATE * dt).max(0.0);
            if before > 0 && self.stars() == 0 {
                self.announce("YOU SHOOK THE HEAT", NEON_GREEN, 2.5);
            }
        }
    }

    /// Bring the number of pursuing Rangers in line with the star level.
    fn dispatch(&mut self) {
        let ppos = self.player_pos();
        let stars = self.stars();
        let active = self
            .vehicles
            .iter()
            .filter(|v| matches!(v.ctrl, Ctrl::Cop(_)))
            .count();
        if active < COPS_BY_STAR[stars] && self.cooldowns.cop_spawn <= 0.0 {
            self.cooldowns.cop_spawn = SPAWN_INTERVAL;
            self.spawn_cop(ppos);
        }
        for v in &mut self.vehicles {
            if stars == 0 {
                // Heat is gone: cruisers stand down and later rejoin traffic as patrols.
                if let Ctrl::Cop(_) = v.ctrl {
                    v.ctrl = Ctrl::Idle;
                }
            } else if v.is_cop() && v.is_lane() && v.pos.distance(ppos) < 800.0 {
                // Patrol cars nearby join the chase.
                v.ctrl = Ctrl::Cop(CopAi::default());
            }
        }
    }

    fn arrest_time(&self) -> f32 {
        if self.player_vehicle().is_some() {
            ARREST_IN_CAR
        } else {
            ARREST_ON_FOOT
        }
    }

    /// Sitting still next to an active Ranger gets you cuffed.
    fn update_arrest(&mut self, dt: f32) {
        let ppos = self.player_pos();
        let cop_within = |r: f32| {
            self.vehicles
                .iter()
                .any(|v| v.is_hunting() && v.pos.distance(ppos) < r)
        };
        let pinned = match self.player_car() {
            Some(car) => car.speed() < 35.0 && cop_within(75.0),
            None => cop_within(55.0),
        };
        if self.stars() > 0 && pinned {
            self.heat.arrest += dt;
            if self.heat.arrest > self.arrest_time() {
                self.heat.arrest = 0.0;
                self.knock_out(Downed::Cuffed);
            }
        } else {
            self.heat.arrest = (self.heat.arrest - dt * 0.5).max(0.0);
        }
    }

    /// Arrest progress in `[0, 1]` for the HUD.
    pub fn arrest_progress(&self) -> f32 {
        (self.heat.arrest / self.arrest_time()).min(1.0)
    }

    pub(super) fn clear_heat(&mut self) {
        self.heat.clear();
    }

    /// Spawn a Ranger at an off-screen junction a moderate distance from `near`.
    fn spawn_cop(&mut self, near: Vec2) {
        for _ in 0..30 {
            let ix = self.rng.random_range(0..N_ROADS);
            let iy = self.rng.random_range(0..N_ROADS);
            let p = junction_pos(junction_id(ix, iy));
            if !(450.0..1300.0).contains(&p.distance(near)) || self.on_screen(p, 40.0) {
                continue;
            }
            if self.vehicles.iter().any(|v| v.pos.distance(p) < 50.0) {
                continue;
            }
            let to = near - p;
            let color = Model::Police.paint(&mut self.rng);
            let mut cop = Vehicle::new(
                Model::Police,
                p,
                to.to_angle(),
                color,
                Ctrl::Cop(CopAi::default()),
            );
            cop.vel = cop.forward() * 150.0;
            self.vehicles.push(cop);
            return;
        }
    }
}

/// Next junction to drive toward when the player is out of sight: a greedy hop along the
/// road grid that minimizes (distance to hop) + (Manhattan distance from hop to target).
fn grid_waypoint(pos: Vec2, target: Vec2, city: &City) -> Vec2 {
    let (ix, _) = nearest_road(pos.x);
    let (iy, _) = nearest_road(pos.y);
    let here = junction_pos(junction_id(ix, iy));
    [(0, 0), (1, 0), (-1, 0), (0, 1), (0, -1)]
        .into_iter()
        .filter_map(|(dx, dy)| {
            let nx = ix.checked_add_signed(dx).filter(|&n| n < N_ROADS)?;
            let ny = iy.checked_add_signed(dy).filter(|&n| n < N_ROADS)?;
            Some(junction_pos(junction_id(nx, ny)))
        })
        .filter(|&p| city.line_of_sight(pos, p))
        .min_by(|a, b| {
            let cost = |p: Vec2| p.distance(pos) + (p - target).abs().element_sum();
            cost(*a).total_cmp(&cost(*b))
        })
        .unwrap_or(here)
}

/// Pursuit driving: chase the player directly when visible, otherwise follow the grid.
/// Feelers steer around buildings; a stuck cruiser backs up for a moment.
pub(super) fn cop_input(
    v: &Vehicle,
    ai: &mut CopAi,
    target: Vec2,
    city: &City,
    dt: f32,
    player_on_foot: bool,
) -> Input {
    if ai.stunned > 0.0 {
        ai.stunned -= dt;
        return Input {
            handbrake: true,
            ..Input::default()
        };
    }
    let dist = target.distance(v.pos);
    let goal = if dist < 750.0 && city.line_of_sight(v.pos, target) {
        target
    } else {
        grid_waypoint(v.pos, target, city)
    };

    let err = angle_diff((goal - v.pos).to_angle(), v.angle);
    let mut steer = (err * 2.5).clamp(-1.0, 1.0);
    let blocked =
        |offset: f32| city.point_blocked(v.pos + Vec2::from_angle(v.angle + offset) * 48.0);
    match (blocked(0.35), blocked(-0.35)) {
        (true, false) => steer = -1.0,
        (false, true) => steer = 1.0,
        _ => {}
    }

    let speed = v.vel.dot(v.forward());
    let mut throttle = if err.abs() < 1.7 { 1.0 } else { 0.35 };
    if player_on_foot && dist < 90.0 {
        // Pull up next to a player on foot instead of running them over.
        throttle = if speed > 40.0 { -1.0 } else { 0.0 };
    }
    if ai.reverse > 0.0 {
        ai.reverse -= dt;
        return Input {
            throttle: -1.0,
            steer: -steer,
            handbrake: false,
        };
    }
    if speed.abs() < 25.0 && throttle > 0.5 {
        ai.stuck += dt;
        if ai.stuck > 1.1 {
            ai.stuck = 0.0;
            ai.reverse = 0.8;
        }
    } else {
        ai.stuck = 0.0;
    }
    Input {
        throttle,
        steer,
        handbrake: err.abs() > 1.1 && speed > 220.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::road_c;

    #[test]
    fn stars_are_whole_heat_levels() {
        let heat = Heat {
            level: 2.7,
            ..Heat::default()
        };
        assert_eq!(heat.stars(), 2);
        let max = Heat {
            level: MAX_HEAT,
            ..Heat::default()
        };
        assert_eq!(max.stars(), 5);
    }

    #[test]
    fn witnessed_crime_adds_more_heat() {
        let mut unseen = Game::new(1);
        unseen.vehicles.retain(|v| !v.is_cop());
        let pos = unseen.player_pos();
        unseen.commit_crime(Crime::CARJACK, pos);

        let mut seen = Game::new(1);
        seen.vehicles.retain(|v| !v.is_cop());
        let cop_pos = pos + vec2(100.0, 0.0);
        seen.vehicles
            .push(Vehicle::new(Model::Police, cop_pos, 0.0, WHITE, Ctrl::Idle));
        seen.commit_crime(Crime::CARJACK, pos);

        assert!((unseen.heat.level - 0.35).abs() < 1e-5);
        assert!((seen.heat.level - 0.95).abs() < 1e-5);
    }

    #[test]
    fn waypoint_moves_toward_target() {
        let city = City {
            blocks: Vec::new(),
            buildings: Vec::new(),
            trees: Vec::new(),
            parking: Vec::new(),
        };
        // Just past junction (1, 1), heading east toward the target.
        let start = vec2(road_c(1) + 10.0, road_c(1));
        let target = vec2(road_c(5), road_c(1));
        let wp = grid_waypoint(start, target, &city);
        assert_eq!(wp, vec2(road_c(2), road_c(1)));
    }
}
