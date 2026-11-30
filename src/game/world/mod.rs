//! Game state and the per-frame simulation step.
//!
//! [`Game`] owns the city, traffic, pedestrians and player state. Behavior is split by
//! concern across the submodules; each adds an `impl Game` block.

mod combat;
mod jobs;
mod player;
mod police;
mod traffic;

use ::rand::rngs::StdRng;
use ::rand::{Rng, SeedableRng};
use macroquad::prelude::*;

pub use jobs::{Job, Pickup};
pub use player::{EMP_COOLDOWN, HACK_COOLDOWN, Player, Style};
pub use police::Heat;

use crate::audio::Sfx;
use crate::city::{City, ROAD_HALF, road_c};
use crate::fx::Fx;
use crate::input::Controls;
use crate::lights::Lights;
use crate::palette::NEON_CYAN;
use crate::peds::Ped;
use crate::vehicle::{Ctrl, Input, Model, Vehicle};

const LANE_CARS: usize = 95;
const PEDS: usize = 70;
const PICKUPS: usize = 14;
const FOOT_RADIUS: f32 = 7.0;
/// How long the player stays down before respawning.
const DOWNED_SECONDS: f32 = 3.5;
/// Cars hitting buildings faster than this take damage.
const WALL_DAMAGE_SPEED: f32 = 60.0;
/// Pedestrians flee from player cars faster than this...
const THREAT_SPEED: f32 = 150.0;
/// ...within this distance.
const THREAT_RADIUS: f32 = 110.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Downed {
    Cuffed,
    Flatlined,
}

/// The player is out of action and will respawn when `remaining` runs out.
#[derive(Clone, Copy, Debug)]
pub struct DownedState {
    pub kind: Downed,
    pub remaining: f32,
}

impl DownedState {
    fn new(kind: Downed) -> Self {
        Self {
            kind,
            remaining: DOWNED_SECONDS,
        }
    }

    /// Seconds since going down.
    pub fn elapsed(&self) -> f32 {
        DOWNED_SECONDS - self.remaining
    }
}

/// Big center-screen message.
#[derive(Clone, Debug)]
pub struct Banner {
    pub text: String,
    pub color: Color,
    pub remaining: f32,
}

/// A sound the simulation wants played at a world position.
#[derive(Clone, Copy, Debug)]
pub struct SoundEvent {
    pub sfx: Sfx,
    pub pos: Vec2,
}

/// Countdown timers (seconds); an ability or event is ready when its timer is zero.
#[derive(Clone, Copy, Debug, Default)]
pub struct Cooldowns {
    pub hack: f32,
    pub emp: f32,
    near_miss: f32,
    honk: f32,
    crime: f32,
    cop_spawn: f32,
}

impl Cooldowns {
    fn tick(&mut self, dt: f32) {
        for t in [
            &mut self.hack,
            &mut self.emp,
            &mut self.near_miss,
            &mut self.honk,
            &mut self.crime,
            &mut self.cop_spawn,
        ] {
            *t = (*t - dt).max(0.0);
        }
    }
}

pub struct Game {
    pub city: City,
    pub lights: Lights,
    pub vehicles: Vec<Vehicle>,
    pub peds: Vec<Ped>,
    pub fx: Fx,
    rng: StdRng,
    pub player: Player,
    pub cash: i64,
    pub heat: Heat,
    pub style: Style,
    pub job: Job,
    job_level: u32,
    pub pickups: Vec<Pickup>,
    pub cooldowns: Cooldowns,
    pub downed: Option<DownedState>,
    pub banner: Option<Banner>,
    /// Sounds raised this frame; drained by the audio layer.
    pub sounds: Vec<SoundEvent>,
    pub show_ai: bool,
    pub time: f32,
    pub cam: Vec2,
    pub zoom: f32,
    /// Half-extent of the visible world area at zoom 1 (set each frame by the caller).
    view_half: Vec2,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let city = City::generate(&mut rng);
        let start = vec2(road_c(3) + ROAD_HALF + 8.0, road_c(3) + 120.0);
        let mut game = Self {
            city,
            lights: Lights::new(),
            vehicles: Vec::new(),
            peds: Vec::new(),
            fx: Fx::default(),
            rng,
            player: Player::new(start),
            cash: 0,
            heat: Heat::default(),
            style: Style::default(),
            job: Job::Offer { at: Vec2::ZERO },
            job_level: 0,
            pickups: Vec::new(),
            cooldowns: Cooldowns::default(),
            downed: None,
            banner: None,
            sounds: Vec::new(),
            show_ai: false,
            time: 0.0,
            cam: start,
            zoom: 1.0,
            view_half: vec2(640.0, 400.0),
        };
        game.populate();
        game.new_offer();
        game.announce("WELCOME TO LODGEVILLE", NEON_CYAN, 3.0);
        game
    }

    fn populate(&mut self) {
        // A birch rocket waiting right next to the start.
        let curb = vec2(road_c(3) + ROAD_HALF - 9.0, road_c(3) + 170.0);
        self.vehicles.push(Vehicle::new(
            Model::Sports,
            curb,
            -std::f32::consts::FRAC_PI_2,
            Color::new(1.0, 0.2, 0.55, 1.0),
            Ctrl::Idle,
        ));
        for spot in &self.city.parking {
            if self.rng.random_bool(0.55) {
                let model = if self.rng.random_bool(0.2) {
                    Model::Sports
                } else {
                    Model::random_civilian(&mut self.rng)
                };
                let color = model.paint(&mut self.rng);
                self.vehicles
                    .push(Vehicle::new(model, spot.pos, spot.angle, color, Ctrl::Idle));
            }
        }
        for _ in 0..LANE_CARS {
            self.spawn_lane_car(false);
        }
        self.peds = (0..PEDS)
            .map(|_| Ped::spawn(&self.city, &mut self.rng))
            .collect();
        self.pickups = (0..PICKUPS)
            .map(|_| Pickup::random(&self.city, &mut self.rng))
            .collect();
    }

    // ------------------------------------------------------------------ queries

    /// Index of the car the player is driving, if any.
    pub fn player_vehicle(&self) -> Option<usize> {
        self.vehicles.iter().position(Vehicle::is_player)
    }

    pub fn player_car(&self) -> Option<&Vehicle> {
        self.vehicles.iter().find(|v| v.is_player())
    }

    /// Player position: the car they drive, or themselves on foot.
    pub fn player_pos(&self) -> Vec2 {
        self.player_car().map_or(self.player.pos, |v| v.pos)
    }

    fn player_vel(&self) -> Vec2 {
        self.player_car().map_or(Vec2::ZERO, |v| v.vel)
    }

    /// Heading of the player's car, or of the player on foot.
    pub fn player_angle(&self) -> f32 {
        self.player_car().map_or(self.player.angle, |v| v.angle)
    }

    pub fn stars(&self) -> usize {
        self.heat.stars()
    }

    // ------------------------------------------------------------------ events

    fn announce(&mut self, text: impl Into<String>, color: Color, seconds: f32) {
        self.banner = Some(Banner {
            text: text.into(),
            color,
            remaining: seconds,
        });
    }

    fn sound(&mut self, sfx: Sfx, pos: Vec2) {
        self.sounds.push(SoundEvent { sfx, pos });
    }

    // ------------------------------------------------------------------ update

    /// Advance the simulation by `dt` seconds. `view_half` is the half-size of the visible
    /// area at zoom 1, used to spawn things out of sight.
    pub fn update(&mut self, dt: f32, controls: &Controls, view_half: Vec2) {
        self.time += dt;
        self.view_half = view_half;
        self.tick_banner(dt);
        self.tick_downed(dt);
        let alive = self.downed.is_none();

        if alive {
            self.handle_actions(controls);
        }
        self.cooldowns.tick(dt);

        let vehicles = &self.vehicles;
        self.lights
            .update(dt, |junctions| traffic::count_queues(junctions, vehicles));

        self.drive_lane_cars(dt);
        let input = if alive {
            controls.drive()
        } else {
            Input::default()
        };
        self.drive_free_vehicles(input, dt);
        if alive && self.player_vehicle().is_none() {
            self.walk(controls, dt);
        }

        self.vehicle_collisions();
        self.ped_hits();
        self.burn_and_explode(dt);
        self.update_peds(dt);

        if alive {
            self.track_style(dt);
            self.police(dt);
            self.update_jobs(dt);
        }
        self.maintain_population(dt);
        self.update_camera(dt);
        self.fx.update(dt);
    }

    fn tick_banner(&mut self, dt: f32) {
        if let Some(b) = &mut self.banner {
            b.remaining -= dt;
            if b.remaining <= 0.0 {
                self.banner = None;
            }
        }
    }

    fn tick_downed(&mut self, dt: f32) {
        if let Some(d) = &mut self.downed {
            d.remaining -= dt;
            if d.remaining <= 0.0 {
                let kind = d.kind;
                self.respawn(kind);
            }
        }
    }

    /// Physics for every vehicle that isn't lane-following: the player, cops and idle cars.
    fn drive_free_vehicles(&mut self, player_input: Input, dt: f32) {
        let target = self.player_pos() + self.player_vel() * 0.35;
        let player_on_foot = self.player_vehicle().is_none();
        for v in &mut self.vehicles {
            let input = match v.ctrl {
                Ctrl::Lane(_) => continue,
                Ctrl::Idle => Input {
                    handbrake: v.speed() < 60.0,
                    ..Input::default()
                },
                Ctrl::Player => player_input,
                Ctrl::Cop(mut ai) => {
                    let input =
                        police::cop_input(v, &mut ai, target, &self.city, dt, player_on_foot);
                    v.ctrl = Ctrl::Cop(ai);
                    input
                }
            };
            v.physics(input, dt, &mut self.rng, &mut self.fx);

            if let Some(hit) = v.collide_city(&self.city)
                && hit.speed > WALL_DAMAGE_SPEED
            {
                let is_player = v.is_player();
                v.health -= (hit.speed - WALL_DAMAGE_SPEED) * if is_player { 0.05 } else { 0.1 };
                self.fx
                    .sparks(&mut self.rng, hit.point, (hit.speed / 40.0) as usize + 2);
                self.sounds.push(SoundEvent {
                    sfx: crash_sound(hit.speed, 220.0),
                    pos: hit.point,
                });
                if is_player {
                    self.fx.screen_shake(hit.speed / 40.0);
                }
            }
        }
    }

    fn update_peds(&mut self, dt: f32) {
        let threat = self
            .player_car()
            .filter(|v| v.speed() > THREAT_SPEED)
            .map(|v| v.pos);
        for p in &mut self.peds {
            let near = threat.filter(|t| p.pos.distance(*t) < THREAT_RADIUS);
            p.update(dt, &self.city, near);
        }
    }

    fn update_camera(&mut self, dt: f32) {
        let vel = self.player_vel();
        let target = self.player_pos() + vel * 0.45;
        self.cam = self.cam.lerp(target, (5.0 * dt).min(1.0));
        let want = 1.4 - (vel.length() / 520.0).min(1.0) * 0.5;
        self.zoom += (want - self.zoom) * (2.0 * dt).min(1.0);
    }

    /// True when `p` is inside the current camera view (plus `margin`).
    fn on_screen(&self, p: Vec2, margin: f32) -> bool {
        let half = self.view_half / self.zoom + Vec2::splat(margin);
        let d = (p - self.cam).abs();
        d.x < half.x && d.y < half.y
    }
}

/// Crash sound by impact speed.
fn crash_sound(speed: f32, big_above: f32) -> Sfx {
    if speed > big_above {
        Sfx::CrashBig
    } else {
        Sfx::CrashSmall
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const VIEW: Vec2 = vec2(640.0, 400.0);

    #[test]
    fn new_game_is_populated() {
        let game = Game::new(7);
        assert!(game.vehicles.iter().filter(|v| v.is_lane()).count() >= LANE_CARS / 2);
        assert_eq!(game.peds.len(), PEDS);
        assert_eq!(game.pickups.len(), PICKUPS);
        assert!(game.player_vehicle().is_none(), "player starts on foot");
        assert_eq!(game.stars(), 0);
    }

    #[test]
    fn simulation_runs_without_input() {
        let mut game = Game::new(3);
        for _ in 0..300 {
            game.update(1.0 / 60.0, &Controls::default(), VIEW);
        }
        assert!(game.time > 4.9);
        assert!(game.banner.is_none(), "welcome banner expired");
    }

    #[test]
    fn cooldowns_bottom_out_at_zero() {
        let mut c = Cooldowns {
            hack: 0.5,
            ..Cooldowns::default()
        };
        c.tick(1.0);
        assert_eq!(c.hack, 0.0);
    }
}
