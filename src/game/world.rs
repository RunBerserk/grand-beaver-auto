//! Game state and simulation: traffic, player, police heat, jobs and crimes.

use ::rand::rngs::StdRng;
use ::rand::{Rng, SeedableRng};
use macroquad::prelude::*;

use crate::city::{
    self, City, Dir, N_ROADS, ROAD_HALF, WORLD, angle_diff, junction_id, junction_pos,
    lane_junction, nearest_road, next_junction, road_c,
};
use crate::audio::Sfx;
use crate::fx::Fx;
use crate::lights::{Junction, Lights, Signal};
use crate::peds::Ped;
use crate::vehicle::{CIV_COLORS, CopAi, Ctrl, Input, LaneAi, Model, Turn, Vehicle};

const LANE_CARS: usize = 95;
const PEDS: usize = 70;
const PICKUPS: usize = 14;
const COPS_BY_STAR: [usize; 6] = [0, 2, 3, 5, 7, 9];
const HACK_COOLDOWN: f32 = 9.0;
const EMP_COOLDOWN: f32 = 16.0;
const FOOT_RADIUS: f32 = 7.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Downed {
    Cuffed,
    Flatlined,
}

#[derive(Clone, Debug)]
pub enum Job {
    Offer { at: Vec2 },
    Active { to: Vec2, time: f32, total: f32, reward: i64 },
}

pub struct Player {
    pub pos: Vec2,
    pub angle: f32,
    pub health: f32,
    pub step: f32,
    /// Previous (dir, junction, distance-to-stop) sample for red-light detection.
    lane_probe: Option<(Dir, usize, f32)>,
}

pub struct Game {
    pub city: City,
    pub lights: Lights,
    pub vehicles: Vec<Vehicle>,
    pub peds: Vec<Ped>,
    pub fx: Fx,
    pub rng: StdRng,
    pub player: Player,
    pub cash: i64,
    pub heat: f32,
    heat_cool: f32,
    pub seen: bool,
    pub job: Job,
    pub job_level: u32,
    pub pickups: Vec<(Vec2, i64)>,
    pub cam: Vec2,
    pub zoom: f32,
    pub time: f32,
    pub downed: Option<(Downed, f32)>,
    pub hack_cd: f32,
    pub emp_cd: f32,
    pub combo: u32,
    combo_timer: f32,
    drift: f32,
    near_cd: f32,
    crime_cd: f32,
    arrest: f32,
    cop_spawn_cd: f32,
    pub show_ai: bool,
    pub banner: Option<(String, Color, f32)>,
    pub hacked: Vec<(usize, f32)>,
    /// Sound events raised this frame (kind, world position); drained by the audio layer.
    pub sfx: Vec<(Sfx, Vec2)>,
    honk_cd: f32,
}

#[derive(Default)]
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
        Self {
            up: is_key_down(KeyCode::W) || is_key_down(KeyCode::Up),
            down: is_key_down(KeyCode::S) || is_key_down(KeyCode::Down),
            left: is_key_down(KeyCode::A) || is_key_down(KeyCode::Left),
            right: is_key_down(KeyCode::D) || is_key_down(KeyCode::Right),
            handbrake: is_key_down(KeyCode::Space),
            sprint: is_key_down(KeyCode::LeftShift),
            enter: is_key_pressed(KeyCode::F) || is_key_pressed(KeyCode::Enter),
            hack: is_key_pressed(KeyCode::Q),
            emp: is_key_pressed(KeyCode::E),
            toggle_ai: is_key_pressed(KeyCode::Tab),
        }
    }
}

/// An obstacle lane cars must not drive into.
#[derive(Clone, Copy)]
struct Obstacle {
    pos: Vec2,
    r: f32,
    owner: Option<usize>,
    player: bool,
}

impl Game {
    pub fn new(seed: u64) -> Self {
        let mut rng = StdRng::seed_from_u64(seed);
        let city = City::generate(&mut rng);
        let start = vec2(road_c(3) + ROAD_HALF + 8.0, road_c(3) + 120.0);
        let mut game = Self {
            lights: Lights::new(),
            vehicles: Vec::new(),
            peds: Vec::new(),
            fx: Fx::default(),
            player: Player {
                pos: start,
                angle: 0.0,
                health: 100.0,
                step: 0.0,
                lane_probe: None,
            },
            cash: 0,
            heat: 0.0,
            heat_cool: 0.0,
            seen: false,
            job: Job::Offer { at: Vec2::ZERO },
            job_level: 0,
            pickups: Vec::new(),
            cam: start,
            zoom: 1.0,
            time: 0.0,
            downed: None,
            hack_cd: 0.0,
            emp_cd: 0.0,
            combo: 0,
            combo_timer: 0.0,
            drift: 0.0,
            near_cd: 0.0,
            crime_cd: 0.0,
            arrest: 0.0,
            cop_spawn_cd: 0.0,
            show_ai: false,
            banner: None,
            hacked: Vec::new(),
            sfx: Vec::new(),
            honk_cd: 0.0,
            city,
            rng,
        };
        // A sports car waiting right next to the start.
        let curb = vec2(road_c(3) + LANE_PARK, road_c(3) + 170.0);
        game.vehicles.push(Vehicle::new(
            Model::Sports,
            curb,
            -std::f32::consts::FRAC_PI_2,
            Color::new(1.0, 0.2, 0.55, 1.0),
            Ctrl::Idle,
        ));
        let spots = game.city.lot_spots.clone();
        for (p, a) in spots {
            if game.rng.random_bool(0.55) {
                let model = if game.rng.random_bool(0.2) {
                    Model::Sports
                } else {
                    Model::random_civilian(&mut game.rng)
                };
                let color = civ_color(model, &mut game.rng);
                game.vehicles.push(Vehicle::new(model, p, a, color, Ctrl::Idle));
            }
        }
        for _ in 0..LANE_CARS {
            game.spawn_lane_car(false);
        }
        for _ in 0..PEDS {
            let p = Ped::spawn(&game.city, &mut game.rng);
            game.peds.push(p);
        }
        for _ in 0..PICKUPS {
            let p = game.city.random_curb(&mut game.rng);
            let v = game.rng.random_range(2..8) * 25;
            game.pickups.push((p, v));
        }
        game.new_offer();
        game.banner = Some(("WELCOME TO NEON GRIDLOCK".into(), NEON_CYAN, 3.0));
        game
    }

    pub fn player_vehicle(&self) -> Option<usize> {
        self.vehicles.iter().position(|v| matches!(v.ctrl, Ctrl::Player))
    }

    /// Player position: the car they drive, or themselves on foot.
    pub fn player_pos(&self) -> Vec2 {
        match self.player_vehicle() {
            Some(i) => self.vehicles[i].pos,
            None => self.player.pos,
        }
    }

    fn player_vel(&self) -> Vec2 {
        self.player_vehicle()
            .map(|i| self.vehicles[i].vel)
            .unwrap_or(Vec2::ZERO)
    }

    pub fn stars(&self) -> usize {
        (self.heat.floor() as usize).min(5)
    }

    fn spawn_lane_car(&mut self, off_screen: bool) {
        for _ in 0..20 {
            let dir = Dir::ALL[self.rng.random_range(0..4)];
            let road = road_c(self.rng.random_range(0..N_ROADS));
            let lateral = dir.lane_lateral(road);
            let along_abs = self.rng.random_range(20.0..WORLD - 20.0);
            let (_, nearest) = nearest_road(along_abs);
            if (along_abs - nearest).abs() < ROAD_HALF + 30.0 {
                continue;
            }
            let along = along_abs * dir.sign();
            let pos = dir.compose(along, lateral);
            if off_screen && (pos - self.cam).length() < 750.0 {
                continue;
            }
            if self.vehicles.iter().any(|v| (v.pos - pos).length() < 60.0) {
                continue;
            }
            let model = Model::random_civilian(&mut self.rng);
            let cruise = self.rng.random_range(110.0..170.0) * if model == Model::Sports { 1.25 } else { 1.0 };
            let color = civ_color(model, &mut self.rng);
            let ai = LaneAi {
                dir,
                speed: cruise * 0.5,
                cruise,
                turn: Turn::Straight,
                planned: None,
                turned_at: None,
            };
            let mut v = Vehicle::new(model, pos, dir.angle(), color, Ctrl::Lane(ai));
            v.vel = dir.vec() * ai.speed;
            self.vehicles.push(v);
            return;
        }
    }

    fn new_offer(&mut self) {
        let from = self.player_pos();
        let at = loop {
            let p = self.city.random_curb(&mut self.rng);
            let d = (p - from).length();
            if (250.0..1100.0).contains(&d) {
                break p;
            }
        };
        self.job = Job::Offer { at };
    }

    pub fn objective(&self) -> Vec2 {
        match self.job {
            Job::Offer { at } => at,
            Job::Active { to, .. } => to,
        }
    }

    fn add_heat(&mut self, base: f32, seen_bonus: f32, pos: Vec2) {
        let witnessed = self.vehicles.iter().any(|v| {
            v.is_cop() && !v.wrecked && (v.pos - pos).length() < 520.0
        });
        let before = self.stars();
        self.heat = (self.heat + base + if witnessed { seen_bonus } else { 0.0 }).min(5.99);
        if witnessed {
            self.heat_cool = 0.0;
        }
        if self.stars() > before {
            self.sfx.push((Sfx::StarUp, pos));
            self.fx.shake = self.fx.shake.max(4.0);
        }
    }

    // ------------------------------------------------------------------ update

    pub fn update(&mut self, dt: f32, ctl: &Controls) {
        self.time += dt;
        if let Some((_, _, t)) = &mut self.banner {
            *t -= dt;
            if *t <= 0.0 {
                self.banner = None;
            }
        }
        if let Some((kind, t)) = &mut self.downed {
            *t -= dt;
            if *t <= 0.0 {
                let kind = *kind;
                self.respawn(kind);
            }
        }
        let alive = self.downed.is_none();

        if alive {
            if ctl.toggle_ai {
                self.show_ai = !self.show_ai;
            }
            if ctl.enter {
                self.toggle_vehicle();
            }
            if ctl.hack {
                self.signal_hack();
            }
            if ctl.emp {
                self.emp();
            }
        }
        self.hack_cd = (self.hack_cd - dt).max(0.0);
        self.emp_cd = (self.emp_cd - dt).max(0.0);
        self.near_cd = (self.near_cd - dt).max(0.0);
        self.honk_cd = (self.honk_cd - dt).max(0.0);
        self.crime_cd = (self.crime_cd - dt).max(0.0);
        self.hacked.retain_mut(|(_, t)| {
            *t -= dt;
            *t > 0.0
        });

        let vehicles = &self.vehicles;
        self.lights.update(dt, |js| count_queues(js, vehicles));

        self.drive_lane_cars(dt);
        let input = if alive { drive_input(ctl) } else { Input::default() };
        let target = self.player_pos() + self.player_vel() * 0.35;
        let player_on_foot = self.player_vehicle().is_none();
        for i in 0..self.vehicles.len() {
            let ctrl = self.vehicles[i].ctrl;
            let inp = match ctrl {
                Ctrl::Lane(_) => continue,
                Ctrl::Idle => Input {
                    handbrake: self.vehicles[i].speed() < 60.0,
                    ..Input::default()
                },
                Ctrl::Player => input,
                Ctrl::Cop(mut ai) => {
                    let inp = cop_input(&self.vehicles[i], &mut ai, target, &self.city, dt, player_on_foot);
                    self.vehicles[i].ctrl = Ctrl::Cop(ai);
                    inp
                }
            };
            let v = &mut self.vehicles[i];
            v.physics(inp, dt, &mut self.rng, &mut self.fx);
            if let Some((impact, at)) = v.collide_city(&self.city) {
                let is_player = matches!(v.ctrl, Ctrl::Player);
                if impact > 60.0 {
                    v.health -= (impact - 60.0) * if is_player { 0.05 } else { 0.1 };
                    self.fx.sparks(&mut self.rng, at, (impact / 40.0) as usize + 2);
                    self.sfx.push((if impact > 220.0 { Sfx::CrashBig } else { Sfx::CrashSmall }, at));
                    if is_player {
                        self.fx.shake = self.fx.shake.max(impact / 40.0);
                    }
                }
            }
        }

        if alive && player_on_foot {
            self.walk(dt, ctl);
        }

        self.vehicle_collisions();
        self.ped_hits();
        self.burn_and_explode(dt);

        let threat = self.player_vehicle().and_then(|i| {
            let v = &self.vehicles[i];
            (v.speed() > 150.0).then_some(v.pos)
        });
        for p in &mut self.peds {
            let t = threat.filter(|t| (p.pos - *t).length() < 110.0);
            p.update(dt, &self.city, t);
        }

        if alive {
            self.player_style(dt);
            self.police(dt);
            self.jobs(dt);
        }
        self.maintain_population(dt);
        self.update_camera(dt);
        self.fx.update(dt);
    }

    fn respawn(&mut self, kind: Downed) {
        let (pos, loss, msg) = match kind {
            Downed::Cuffed => (vec2(road_c(1) + ROAD_HALF + 8.0, road_c(1) + 140.0), 0.25, "Released from the Precinct"),
            Downed::Flatlined => (vec2(road_c(5) - ROAD_HALF - 8.0, road_c(5) + 140.0), 0.15, "Patched up at Neon General"),
        };
        if let Some(i) = self.player_vehicle() {
            self.vehicles[i].ctrl = Ctrl::Idle;
        }
        self.cash -= (self.cash as f32 * loss) as i64;
        self.player.pos = pos;
        self.player.health = 100.0;
        self.player.lane_probe = None;
        self.heat = 0.0;
        self.combo = 0;
        self.downed = None;
        for v in &mut self.vehicles {
            if v.is_cop() {
                v.ctrl = Ctrl::Idle;
            }
        }
        self.vehicles.retain(|v| !v.is_cop() || (v.pos - pos).length() > 900.0);
        self.cam = pos;
        if let Job::Active { .. } = self.job {
            self.new_offer();
        }
        self.banner = Some((msg.into(), NEON_CYAN, 2.5));
    }

    fn down(&mut self, kind: Downed) {
        if self.downed.is_none() {
            self.downed = Some((kind, 3.5));
            let s = match kind {
                Downed::Cuffed => Sfx::Cuffed,
                Downed::Flatlined => Sfx::Flatlined,
            };
            self.sfx.push((s, self.player_pos()));
        }
    }

    fn toggle_vehicle(&mut self) {
        if let Some(i) = self.player_vehicle() {
            let v = &mut self.vehicles[i];
            if v.speed() > 90.0 {
                return;
            }
            v.ctrl = Ctrl::Idle;
            let side = v.model.spec().wid * 0.5 + 10.0;
            let left = v.pos - v.right() * side;
            let right = v.pos + v.right() * side;
            self.player.pos = if self.city.point_blocked(left) { right } else { left };
            self.player.angle = v.angle;
            self.player.lane_probe = None;
            self.sfx.push((Sfx::Door, self.player.pos));
            return;
        }
        let pos = self.player.pos;
        let best = self
            .vehicles
            .iter()
            .enumerate()
            .filter(|(_, v)| !v.wrecked && v.speed() < 70.0)
            .map(|(i, v)| (i, (v.pos - pos).length() - v.model.spec().len * 0.5))
            .filter(|(_, d)| *d < 26.0)
            .min_by(|a, b| a.1.total_cmp(&b.1));
        let Some((i, _)) = best else { return };
        let (had_driver, is_cop, vpos) = {
            let v = &self.vehicles[i];
            (matches!(v.ctrl, Ctrl::Lane(_) | Ctrl::Cop(_)), v.is_cop(), v.pos)
        };
        if had_driver {
            let ped = Ped::bail(vpos + (vpos - pos).normalize_or(vec2(1.0, 0.0)) * 22.0, pos, &self.city, &mut self.rng);
            self.peds.push(ped);
            if is_cop {
                self.add_heat(1.5, 0.5, vpos);
                self.fx.text(vpos, "STOLE A COP CAR!", NEON_PINK);
            } else {
                self.add_heat(0.35, 0.6, vpos);
                self.fx.text(vpos, "CARJACKED", NEON_PINK);
            }
        }
        let v = &mut self.vehicles[i];
        if let Ctrl::Lane(ai) = v.ctrl {
            v.vel = ai.dir.vec() * ai.speed;
        }
        v.ctrl = Ctrl::Player;
        v.driver = false;
        let name = v.model.spec().name;
        let at = v.pos;
        self.fx.text(at - vec2(0.0, 30.0), name, NEON_CYAN);
        self.sfx.push((Sfx::Door, at));
    }

    fn walk(&mut self, dt: f32, ctl: &Controls) {
        let mut d = Vec2::ZERO;
        if ctl.up {
            d.y -= 1.0;
        }
        if ctl.down {
            d.y += 1.0;
        }
        if ctl.left {
            d.x -= 1.0;
        }
        if ctl.right {
            d.x += 1.0;
        }
        if d.length_squared() > 0.0 {
            let speed = if ctl.sprint { 190.0 } else { 115.0 };
            let d = d.normalize();
            self.player.pos += d * speed * dt;
            self.player.angle = d.y.atan2(d.x);
            self.player.step += dt * if ctl.sprint { 16.0 } else { 11.0 };
        }
        self.city.collide_circle(&mut self.player.pos, FOOT_RADIUS);
    }

    fn signal_hack(&mut self) {
        if self.hack_cd > 0.0 {
            return;
        }
        let pos = self.player_pos();
        let angle = match self.player_vehicle() {
            Some(i) => self.vehicles[i].angle,
            None => self.player.angle,
        };
        let (dir, _) = Dir::from_angle(angle);
        // Hack the next three junctions along the way you're facing: an instant green wave.
        let lateral = dir.lateral(pos);
        let mut along = dir.along(pos);
        let mut hacked = 0;
        for k in 0..3 {
            let Some(cross) = next_junction(dir, along) else { break };
            let jid = lane_junction(dir, lateral, cross);
            self.lights.hack(jid, dir.vertical(), 5.5 + k as f32 * 1.5);
            self.hacked.push((jid, 5.5 + k as f32 * 1.5));
            self.fx.ring(junction_pos(jid), NEON_GREEN);
            along = road_c(cross) * dir.sign() + ROAD_HALF + 1.0;
            hacked += 1;
        }
        if hacked > 0 {
            self.hack_cd = HACK_COOLDOWN;
            self.fx.text(pos - vec2(0.0, 34.0), "GREEN WAVE HACK", NEON_GREEN);
            self.sfx.push((Sfx::Hack, pos));
        }
    }

    fn emp(&mut self) {
        if self.emp_cd > 0.0 {
            return;
        }
        let pos = self.player_pos();
        self.emp_cd = EMP_COOLDOWN;
        self.fx.ring(pos, NEON_CYAN);
        self.sfx.push((Sfx::Emp, pos));
        self.fx.shake = self.fx.shake.max(6.0);
        let mut hits = 0;
        for v in &mut self.vehicles {
            if (v.pos - pos).length() > 240.0 {
                continue;
            }
            if let Ctrl::Cop(ai) = &mut v.ctrl {
                ai.stunned = 4.0;
                hits += 1;
            }
            if let Ctrl::Lane(ai) = &mut v.ctrl {
                ai.speed = 0.0;
            }
        }
        self.fx.text(pos - vec2(0.0, 34.0), format!("EMP x{hits}"), NEON_CYAN);
    }

    fn drive_lane_cars(&mut self, dt: f32) {
        let mut obstacles: Vec<Obstacle> = Vec::with_capacity(self.vehicles.len() * 2 + self.peds.len());
        for (i, v) in self.vehicles.iter().enumerate() {
            let (cs, r) = v.circles();
            let player = matches!(v.ctrl, Ctrl::Player);
            for c in cs {
                obstacles.push(Obstacle { pos: c, r, owner: Some(i), player });
            }
        }
        for p in &self.peds {
            obstacles.push(Obstacle { pos: p.pos, r: 6.0, owner: None, player: false });
        }
        if self.player_vehicle().is_none() {
            obstacles.push(Obstacle { pos: self.player.pos, r: FOOT_RADIUS, owner: None, player: true });
        }

        for i in 0..self.vehicles.len() {
            let Ctrl::Lane(mut ai) = self.vehicles[i].ctrl else { continue };
            let v = &mut self.vehicles[i];
            let was_honking = v.honk > 0.0;
            lane_step(v, &mut ai, i, &self.lights.junctions, &obstacles, dt, &mut self.rng);
            if !was_honking && v.honk > 0.0 && self.honk_cd <= 0.0 {
                self.honk_cd = 1.2;
                self.sfx.push((Sfx::Honk, v.pos));
            }
            v.ctrl = Ctrl::Lane(ai);
        }
    }

    fn vehicle_collisions(&mut self) {
        let n = self.vehicles.len();
        let player_idx = self.player_vehicle();
        for i in 0..n {
            for j in (i + 1)..n {
                let (a, b) = {
                    let (lo, hi) = self.vehicles.split_at_mut(j);
                    (&mut lo[i], &mut hi[0])
                };
                if (a.pos - b.pos).length_squared() > 70.0 * 70.0 {
                    continue;
                }
                if a.is_lane() && b.is_lane() {
                    continue;
                }
                let Some(hit) = resolve_pair(a, b) else { continue };
                let involves_player = player_idx == Some(i) || player_idx == Some(j);
                if hit.impact > 50.0 {
                    self.fx.sparks(&mut self.rng, hit.point, (hit.impact / 35.0) as usize + 2);
                    self.sfx.push((if hit.impact > 200.0 { Sfx::CrashBig } else { Sfx::CrashSmall }, hit.point));
                    if involves_player {
                        self.fx.shake = self.fx.shake.max(hit.impact / 35.0);
                    }
                }
                if involves_player && hit.impact > 110.0 && self.crime_cd <= 0.0 {
                    let other = if player_idx == Some(i) { j } else { i };
                    let cop = self.vehicles[other].is_cop();
                    self.crime_cd = 0.6;
                    if cop {
                        self.add_heat(0.6, 0.0, hit.point);
                    } else {
                        self.add_heat(0.08, 0.25, hit.point);
                    }
                }
            }
        }
    }

    fn ped_hits(&mut self) {
        let player_idx = self.player_vehicle();
        let mut crimes = 0;
        let mut player_hit: Option<(f32, Vec2)> = None;
        for (vi, v) in self.vehicles.iter_mut().enumerate() {
            let speed = v.speed();
            let (cs, r) = v.circles();
            for p in &mut self.peds {
                if p.is_down() {
                    continue;
                }
                if cs.iter().any(|c| (p.pos - *c).length() < r + 6.0) {
                    if speed > 60.0 {
                        p.knock(v.vel * 0.9 + (p.pos - v.pos).normalize_or(Vec2::X) * 80.0);
                        if Some(vi) == player_idx {
                            crimes += 1;
                        }
                    } else {
                        let away = (p.pos - v.pos).normalize_or(Vec2::X);
                        p.pos = v.pos + away * (v.model.spec().len * 0.5 + 8.0);
                    }
                }
            }
            if player_idx.is_none() && self.downed.is_none() {
                for c in cs {
                    let d = self.player.pos - c;
                    let min = r + FOOT_RADIUS;
                    if d.length() < min {
                        let n = d.normalize_or(Vec2::X);
                        self.player.pos = c + n * min;
                        let rel = v.vel.dot(-n).max(0.0);
                        if rel > 90.0 {
                            player_hit = Some((rel, n));
                        }
                    }
                }
            }
        }
        for _ in 0..crimes {
            self.add_heat(0.4, 0.6, self.player_pos());
            self.fx.text(self.player_pos() - vec2(0.0, 30.0), "PEDESTRIAN DOWN", NEON_PINK);
            self.sfx.push((Sfx::Thud, self.player_pos()));
        }
        if let Some((rel, n)) = player_hit {
            self.player.health -= rel * 0.18;
            self.player.pos += n * 18.0;
            self.fx.shake = self.fx.shake.max(8.0);
            if self.player.health <= 0.0 {
                self.down(Downed::Flatlined);
            }
        }
    }

    fn burn_and_explode(&mut self, dt: f32) {
        let mut explosions = Vec::new();
        for (i, v) in self.vehicles.iter_mut().enumerate() {
            if v.wrecked {
                continue;
            }
            let max = v.model.spec().health;
            if v.health < max * 0.35 && self.rng.random_bool(0.3) {
                let dark = if v.health < max * 0.15 { 0.6 } else { 0.0 };
                self.fx.smoke(&mut self.rng, v.pos + v.forward() * v.model.spec().len * 0.3, vec2(0.0, -20.0), dark);
            }
            if v.health <= 0.0 && v.burn.is_none() {
                v.burn = Some(3.5);
                if let Ctrl::Lane(_) | Ctrl::Cop(_) = v.ctrl {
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
                    explosions.push((i, v.pos, v.is_cop()));
                }
            }
        }
        for (i, pos, cop) in explosions {
            self.fx.explosion(&mut self.rng, pos);
            self.sfx.push((Sfx::Explosion, pos));
            if matches!(self.vehicles[i].ctrl, Ctrl::Player) {
                self.vehicles[i].ctrl = Ctrl::Idle;
                self.player.pos = pos;
                self.down(Downed::Flatlined);
            }
            self.vehicles[i].vel = Vec2::ZERO;
            let near_player = (self.player_pos() - pos).length() < 600.0;
            if near_player {
                self.add_heat(if cop { 1.0 } else { 0.2 }, 0.2, pos);
            }
            for (j, v) in self.vehicles.iter_mut().enumerate() {
                if j == i {
                    continue;
                }
                let d = v.pos - pos;
                let dist = d.length();
                if dist < 110.0 {
                    let k = 1.0 - dist / 110.0;
                    v.health -= 70.0 * k;
                    if v.is_lane() {
                        v.ctrl = Ctrl::Idle;
                    }
                    v.vel += d.normalize_or(Vec2::X) * 320.0 * k;
                    v.ang_vel += 4.0 * k;
                }
            }
            for p in &mut self.peds {
                let d = p.pos - pos;
                if d.length() < 120.0 {
                    p.knock(d.normalize_or(Vec2::X) * 260.0);
                }
            }
            if self.player_vehicle().is_none() && self.downed.is_none() {
                let d = self.player.pos - pos;
                if d.length() < 110.0 {
                    self.player.health -= 90.0 * (1.0 - d.length() / 110.0);
                    self.player.pos += d.normalize_or(Vec2::X) * 30.0;
                    if self.player.health <= 0.0 {
                        self.down(Downed::Flatlined);
                    }
                }
            }
        }
    }

    /// Red lights, green waves, near misses and drifts for the player's car.
    fn player_style(&mut self, dt: f32) {
        self.combo_timer -= dt;
        if self.combo_timer <= 0.0 {
            self.combo = 0;
        }
        let Some(i) = self.player_vehicle() else {
            self.player.lane_probe = None;
            self.drift = 0.0;
            return;
        };
        let (pos, speed, skidding, len, vel) = {
            let v = &self.vehicles[i];
            (v.pos, v.speed(), v.skidding, v.model.spec().len, v.vel)
        };

        // Signal crossings.
        let (dir, err) = Dir::from_angle(vel.y.atan2(vel.x));
        let lateral = dir.lateral(pos);
        let (_, road) = nearest_road(lateral);
        let probe = if err < 0.5 && (lateral - road).abs() < ROAD_HALF && speed > 30.0 {
            let along = dir.along(pos);
            next_junction(dir, along).map(|cross| {
                let jid = lane_junction(dir, lateral, cross);
                let stop = road_c(cross) * dir.sign() - ROAD_HALF;
                (dir, jid, stop - (along + len * 0.5))
            })
        } else {
            None
        };
        if let (Some((pd, pj, pdist)), Some((d, j, dist))) = (self.player.lane_probe, probe)
            && pd == d
            && pj == j
            && pdist > 0.0
            && dist <= 0.0
        {
            match self.lights.junctions[j].signal(d.vertical()) {
                Signal::Red => {
                    self.combo = 0;
                    self.add_heat(0.22, 0.5, pos);
                    self.fx.text(pos - vec2(0.0, 30.0), "RAN A RED", Color::new(1.0, 0.3, 0.3, 1.0));
                    self.sfx.push((Sfx::RedLight, pos));
                }
                Signal::Green | Signal::Yellow if speed > 230.0 => {
                    self.combo += 1;
                    self.combo_timer = 7.0;
                    let bonus = 10 * self.combo as i64;
                    self.cash += bonus;
                    self.fx.text(pos - vec2(0.0, 30.0), format!("GREEN WAVE x{}  +${bonus}", self.combo), NEON_GREEN);
                    self.sfx.push((Sfx::Combo, pos));
                }
                _ => {}
            }
        }
        self.player.lane_probe = probe;

        // Near misses with civilian traffic.
        if speed > 240.0 && self.near_cd <= 0.0 {
            let close = self.vehicles.iter().enumerate().any(|(j, o)| {
                if j == i || !o.is_lane() {
                    return false;
                }
                let gap = (o.pos - pos).length() - (len + o.model.spec().len) * 0.5;
                (0.0..9.0).contains(&gap)
            });
            if close {
                self.near_cd = 0.8;
                self.cash += 15;
                self.fx.text(pos - vec2(0.0, 40.0), "NEAR MISS +$15", NEON_CYAN);
                self.sfx.push((Sfx::NearMiss, pos));
            }
        }

        // Drifting.
        if skidding && speed > 170.0 {
            self.drift += dt;
        } else if self.drift > 0.0 {
            if self.drift > 0.9 {
                let pay = (self.drift * 25.0) as i64;
                self.cash += pay;
                self.fx.text(pos - vec2(0.0, 40.0), format!("DRIFT {:.1}s  +${pay}", self.drift), NEON_PINK);
                self.sfx.push((Sfx::Pickup, pos));
            }
            self.drift = 0.0;
        }
    }

    fn police(&mut self, dt: f32) {
        let ppos = self.player_pos();
        let stars = self.stars();
        let player_car = self.player_vehicle();

        // Line of sight → heat stays hot.
        self.seen = self.vehicles.iter().any(|v| {
            matches!(v.ctrl, Ctrl::Cop(_))
                && (v.pos - ppos).length() < 520.0
                && self.city.line_of_sight(v.pos, ppos)
        });
        if self.seen {
            self.heat_cool = 0.0;
        } else {
            self.heat_cool += dt;
            if self.heat > 0.0 && self.heat_cool > 6.0 {
                let before = self.stars();
                self.heat = (self.heat - 0.22 * dt).max(0.0);
                if before > 0 && self.stars() == 0 {
                    self.banner = Some(("YOU SHOOK THE HEAT".into(), NEON_GREEN, 2.5));
                }
            }
        }

        // Spawn / recall.
        let active = self.vehicles.iter().filter(|v| matches!(v.ctrl, Ctrl::Cop(_))).count();
        let want = COPS_BY_STAR[stars];
        self.cop_spawn_cd -= dt;
        if active < want && self.cop_spawn_cd <= 0.0 {
            self.cop_spawn_cd = 1.2;
            self.spawn_cop(ppos);
        }
        for v in &mut self.vehicles {
            if stars == 0 {
                // Heat is gone: cruisers stand down and go back to patrolling traffic.
                if let Ctrl::Cop(_) = v.ctrl {
                    v.ctrl = Ctrl::Idle;
                }
            } else if v.is_cop() && v.is_lane() && (v.pos - ppos).length() < 800.0 {
                // Patrol cars nearby join the chase.
                v.ctrl = Ctrl::Cop(CopAi::default());
            }
        }

        // Arrest.
        let cop_near = |r: f32| {
            self.vehicles.iter().any(|v| {
                matches!(v.ctrl, Ctrl::Cop(ai) if ai.stunned <= 0.0) && (v.pos - ppos).length() < r
            })
        };
        let pinned = match player_car {
            Some(i) => self.vehicles[i].speed() < 35.0 && cop_near(75.0),
            None => cop_near(55.0),
        };
        if stars > 0 && pinned {
            self.arrest += dt;
            if self.arrest > if player_car.is_some() { 2.2 } else { 1.0 } {
                self.arrest = 0.0;
                self.down(Downed::Cuffed);
            }
        } else {
            self.arrest = (self.arrest - dt * 0.5).max(0.0);
        }
    }

    pub fn arrest_progress(&self) -> f32 {
        let need = if self.player_vehicle().is_some() { 2.2 } else { 1.0 };
        (self.arrest / need).min(1.0)
    }

    fn spawn_cop(&mut self, near: Vec2) {
        let half = crate::render::virtual_size() * 0.5 / self.zoom;
        for _ in 0..30 {
            let ix = self.rng.random_range(0..N_ROADS);
            let iy = self.rng.random_range(0..N_ROADS);
            let p = junction_pos(junction_id(ix, iy));
            let d = (p - near).length();
            let visible = (p.x - self.cam.x).abs() < half.x + 40.0 && (p.y - self.cam.y).abs() < half.y + 40.0;
            if !(450.0..1300.0).contains(&d) || visible {
                continue;
            }
            if self.vehicles.iter().any(|v| (v.pos - p).length() < 50.0) {
                continue;
            }
            let to = near - p;
            let mut v = Vehicle::new(Model::Police, p, to.y.atan2(to.x), Color::new(0.1, 0.12, 0.2, 1.0), Ctrl::Cop(CopAi::default()));
            v.vel = v.forward() * 150.0;
            self.vehicles.push(v);
            return;
        }
    }

    fn jobs(&mut self, dt: f32) {
        let pos = self.player_pos();
        for k in 0..self.pickups.len() {
            let (p, value) = self.pickups[k];
            if (p - pos).length() < 26.0 {
                self.cash += value;
                self.fx.text(p, format!("+${value}"), NEON_GREEN);
                self.fx.sparks(&mut self.rng, p, 12);
                self.sfx.push((Sfx::Pickup, p));
                let np = self.city.random_curb(&mut self.rng);
                self.pickups[k] = (np, self.rng.random_range(2..8) * 25);
            }
        }
        match self.job.clone() {
            Job::Offer { at } => {
                if (at - pos).length() < 34.0 {
                    let to = loop {
                        let p = self.city.random_curb(&mut self.rng);
                        let d = (p - at).length();
                        if (800.0..1900.0).contains(&d) {
                            break p;
                        }
                    };
                    let dist = (to - at).length();
                    let level = self.job_level as f32;
                    let time = (dist / 190.0 + 14.0 - level * 0.8).max(dist / 300.0 + 6.0);
                    let reward = 150 + 50 * self.job_level as i64 + (dist / 6.0) as i64;
                    self.job = Job::Active { to, time, total: time, reward };
                    self.banner = Some((format!("COURIER JOB: deliver in {time:.0}s for ${reward}"), NEON_YELLOW, 3.0));
                    self.sfx.push((Sfx::JobStart, at));
                }
            }
            Job::Active { to, time, total, reward } => {
                let time = time - dt;
                if (to - pos).length() < 38.0 {
                    let bonus = (time * 8.0) as i64;
                    self.cash += reward + bonus;
                    self.job_level += 1;
                    self.fx.ring(to, NEON_YELLOW);
                    self.sfx.push((Sfx::Cash, to));
                    self.banner = Some((format!("DELIVERED!  +${reward}  time bonus +${bonus}"), NEON_GREEN, 3.0));
                    self.new_offer();
                } else if time <= 0.0 {
                    self.banner = Some(("JOB FAILED - too slow".into(), Color::new(1.0, 0.3, 0.3, 1.0), 3.0));
                    self.sfx.push((Sfx::JobFail, pos));
                    self.new_offer();
                } else {
                    self.job = Job::Active { to, time, total, reward };
                }
            }
        }
    }

    /// Stalled drivers shake it off and merge back into their lane after a few seconds.
    fn rejoin_traffic(&mut self, dt: f32) {
        for v in &mut self.vehicles {
            let idle = matches!(v.ctrl, Ctrl::Idle);
            if !idle || !v.driver || v.wrecked || v.burn.is_some() || v.speed() > 8.0 {
                v.stalled = 0.0;
                continue;
            }
            v.stalled += dt;
            if v.stalled < 3.0 {
                continue;
            }
            let (dir, err) = Dir::from_angle(v.angle);
            let lateral = dir.lateral(v.pos);
            let (_, road) = nearest_road(lateral);
            let lane = dir.lane_lateral(road);
            if err < 0.7 && (lateral - lane).abs() < 16.0 {
                v.pos = dir.compose(dir.along(v.pos), lane);
                v.ctrl = Ctrl::Lane(LaneAi {
                    dir,
                    speed: 0.0,
                    cruise: self.rng.random_range(100.0..150.0),
                    turn: Turn::Straight,
                    planned: None,
                    turned_at: None,
                });
                v.stalled = 0.0;
            }
        }
    }

    fn maintain_population(&mut self, dt: f32) {
        self.rejoin_traffic(dt);
        let cam = self.cam;
        let far = |v: &Vehicle| (v.pos - cam).length() > 1300.0;
        let mut kept = Vec::with_capacity(self.vehicles.len());
        for v in self.vehicles.drain(..) {
            let dist = (v.pos - cam).length();
            let stuck_forever = v.driver && v.stalled > 3.0 && dist > 650.0;
            let disposable = match v.ctrl {
                Ctrl::Idle => v.wrecked || stuck_forever || (city::on_road(v.pos) && !v.driver),
                _ => false,
            };
            if stuck_forever || (disposable && far(&v)) {
                continue;
            }
            kept.push(v);
        }
        self.vehicles = kept;
        let lane = self.vehicles.iter().filter(|v| v.is_lane()).count();
        if lane < LANE_CARS {
            self.spawn_lane_car(true);
        }
        if self.peds.len() > PEDS + 10 {
            let cam = self.cam;
            if let Some(k) = self.peds.iter().position(|p| (p.pos - cam).length() > 1000.0) {
                self.peds.swap_remove(k);
            }
        }
    }

    fn update_camera(&mut self, dt: f32) {
        let target = self.player_pos() + self.player_vel() * 0.45;
        self.cam = self.cam.lerp(target, (5.0 * dt).min(1.0));
        let speed = self.player_vel().length();
        let want = 1.15 - (speed / 520.0).min(1.0) * 0.4;
        self.zoom += (want - self.zoom) * (2.0 * dt).min(1.0);
    }
}

const LANE_PARK: f32 = ROAD_HALF - 9.0;

pub const NEON_CYAN: Color = Color::new(0.1, 0.95, 1.0, 1.0);
pub const NEON_PINK: Color = Color::new(1.0, 0.2, 0.62, 1.0);
pub const NEON_GREEN: Color = Color::new(0.3, 1.0, 0.5, 1.0);
pub const NEON_YELLOW: Color = Color::new(1.0, 0.85, 0.2, 1.0);

fn civ_color(model: Model, rng: &mut impl Rng) -> Color {
    match model {
        Model::Taxi => Color::new(0.98, 0.78, 0.12, 1.0),
        Model::Sports => [NEON_PINK, NEON_CYAN, Color::new(0.95, 0.4, 0.1, 1.0), Color::new(0.6, 0.95, 0.2, 1.0)]
            [rng.random_range(0..4)],
        _ => CIV_COLORS[rng.random_range(0..CIV_COLORS.len())],
    }
}

fn drive_input(ctl: &Controls) -> Input {
    let throttle = match (ctl.up, ctl.down) {
        (true, false) => 1.0,
        (false, true) => -1.0,
        _ => 0.0,
    };
    let steer = match (ctl.left, ctl.right) {
        (true, false) => -1.0,
        (false, true) => 1.0,
        _ => 0.0,
    };
    Input {
        throttle,
        steer,
        handbrake: ctl.handbrake,
    }
}

/// Refresh every junction's N/S/E/W queue counts from vehicles waiting on its approaches.
fn count_queues(junctions: &mut [Junction], vehicles: &[Vehicle]) {
    for j in junctions.iter_mut() {
        j.queues = [0; 4];
    }
    for v in vehicles {
        if v.wrecked {
            continue;
        }
        let dir = match v.ctrl {
            Ctrl::Lane(ai) => ai.dir,
            Ctrl::Player | Ctrl::Cop(_) => {
                let (d, err) = Dir::from_angle(v.angle);
                if err > 0.6 {
                    continue;
                }
                d
            }
            Ctrl::Idle => continue,
        };
        let lateral = dir.lateral(v.pos);
        let (_, road) = nearest_road(lateral);
        if (lateral - road).abs() > ROAD_HALF {
            continue;
        }
        let along = dir.along(v.pos);
        let Some(cross) = next_junction(dir, along) else { continue };
        let stop = road_c(cross) * dir.sign() - ROAD_HALF - 3.0;
        let dist = stop - (along + v.model.spec().len * 0.5);
        if dist > -4.0 && dist < 170.0 {
            let jid = lane_junction(dir, lateral, cross);
            junctions[jid].queues[dir.approach_slot()] += 1;
        }
    }
}

fn brake_speed(dist: f32) -> f32 {
    if dist <= 0.5 { 0.0 } else { (2.0 * 420.0 * dist).sqrt() }
}

fn lane_step(
    v: &mut Vehicle,
    ai: &mut LaneAi,
    me: usize,
    junctions: &[Junction],
    obstacles: &[Obstacle],
    dt: f32,
    rng: &mut StdRng,
) {
    let spec = v.model.spec();
    let d = ai.dir;
    let along = d.along(v.pos);
    let lateral = d.lateral(v.pos);
    let front = along + spec.len * 0.5;
    let mut allowed = ai.cruise;
    let mut turn_point: Option<(f32, usize, usize)> = None;

    if let Some(cross) = next_junction(d, along) {
        let jid = lane_junction(d, lateral, cross);
        if ai.planned != Some(jid) {
            ai.planned = Some(jid);
            ai.turn = if ai.turned_at == Some(jid) {
                Turn::Straight
            } else {
                match rng.random_range(0..10) {
                    0..=1 => Turn::Left,
                    2..=3 => Turn::Right,
                    _ => Turn::Straight,
                }
            };
        }
        let c = road_c(cross) * d.sign();
        let stop = c - ROAD_HALF - 3.0;
        let dist = stop - front;
        if dist > -4.0 {
            let must_stop = match junctions[jid].signal(d.vertical()) {
                Signal::Red => true,
                Signal::Yellow => dist > 28.0,
                Signal::Green => false,
            };
            if must_stop {
                allowed = allowed.min(brake_speed(dist));
            }
        }
        let tp = match ai.turn {
            Turn::Right => Some(c - city::LANE),
            Turn::Left => Some(c + city::LANE),
            Turn::Straight => None,
        };
        if let Some(tp) = tp {
            if tp - along < 70.0 && tp > along - 1.0 {
                allowed = allowed.min(if ai.turn == Turn::Right { 85.0 } else { 105.0 });
            }
            turn_point = Some((tp, cross, jid));
        }
    }

    let dv = d.vec();
    let mut honk = false;
    for o in obstacles {
        if o.owner == Some(me) {
            continue;
        }
        let rel = o.pos - v.pos;
        let ahead = rel.dot(dv);
        if ahead <= 0.0 || ahead > 220.0 {
            continue;
        }
        let lat = rel.perp_dot(dv).abs();
        if lat < spec.wid * 0.5 + o.r + 3.0 {
            let gap = ahead - spec.len * 0.5 - o.r;
            allowed = allowed.min(brake_speed(gap - 7.0));
            if o.player && gap < 45.0 {
                honk = true;
            }
        }
    }
    if honk {
        v.honk = 0.4;
    } else {
        v.honk = (v.honk - dt).max(0.0);
    }

    if ai.speed < allowed {
        ai.speed = (ai.speed + spec.accel * 0.45 * dt).min(allowed);
    } else {
        ai.speed = (ai.speed - 900.0 * dt).max(allowed);
    }
    v.brake_light = allowed < ai.cruise * 0.6;

    let new_along = along + ai.speed * dt;
    let mut pos = d.compose(new_along, lateral);
    if let Some((tp, cross, jid)) = turn_point
        && along < tp
        && new_along >= tp
    {
        let nd = if ai.turn == Turn::Right { d.right() } else { d.left() };
        let corner = d.compose(tp, lateral);
        let nlat = nd.lane_lateral(road_c(cross));
        let nalong = nd.along(corner) + (new_along - tp);
        pos = nd.compose(nalong, nlat);
        ai.dir = nd;
        ai.turned_at = Some(jid);
        ai.planned = None;
    }

    for c in [&mut pos.x, &mut pos.y] {
        if *c < -30.0 {
            *c += WORLD + 60.0;
        } else if *c > WORLD + 30.0 {
            *c -= WORLD + 60.0;
        }
    }
    v.pos = pos;
    v.vel = ai.dir.vec() * ai.speed;
    let target = ai.dir.angle();
    v.angle += angle_diff(target, v.angle) * (9.0 * dt).min(1.0);
}

fn cop_input(v: &Vehicle, ai: &mut CopAi, target: Vec2, city: &City, dt: f32, on_foot: bool) -> Input {
    if ai.stunned > 0.0 {
        ai.stunned -= dt;
        return Input { handbrake: true, ..Input::default() };
    }
    let dist = (target - v.pos).length();
    let goal = if dist < 750.0 && city.line_of_sight(v.pos, target) {
        target
    } else {
        // Greedy hop along the road grid toward the player.
        let (ix, _) = nearest_road(v.pos.x);
        let (iy, _) = nearest_road(v.pos.y);
        let mut best = (junction_pos(junction_id(ix, iy)), f32::MAX);
        let candidates = [(0i32, 0i32), (1, 0), (-1, 0), (0, 1), (0, -1)];
        for (dx, dy) in candidates {
            let nx = ix as i32 + dx;
            let ny = iy as i32 + dy;
            if nx < 0 || ny < 0 || nx >= N_ROADS as i32 || ny >= N_ROADS as i32 {
                continue;
            }
            let p = junction_pos(junction_id(nx as usize, ny as usize));
            if !city.line_of_sight(v.pos, p) {
                continue;
            }
            let to_player = (p.x - target.x).abs() + (p.y - target.y).abs();
            let cost = (p - v.pos).length() + to_player;
            if cost < best.1 {
                best = (p, cost);
            }
        }
        best.0
    };
    ai.waypoint = Some(goal);

    let to = goal - v.pos;
    let desired = to.y.atan2(to.x);
    let err = angle_diff(desired, v.angle);
    let mut steer = (err * 2.5).clamp(-1.0, 1.0);
    let f = v.forward();
    let probe = |a: f32| {
        let dir = vec2((v.angle + a).cos(), (v.angle + a).sin());
        city.point_blocked(v.pos + dir * 48.0)
    };
    if probe(0.35) && !probe(-0.35) {
        steer = -1.0;
    } else if probe(-0.35) && !probe(0.35) {
        steer = 1.0;
    }
    let mut throttle = if err.abs() < 1.7 { 1.0 } else { 0.35 };
    if on_foot && dist < 90.0 {
        throttle = if v.vel.dot(f) > 40.0 { -1.0 } else { 0.0 };
    }
    let speed = v.vel.dot(f);
    if ai.reverse > 0.0 {
        ai.reverse -= dt;
        return Input { throttle: -1.0, steer: -steer, handbrake: false };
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

struct PairHit {
    impact: f32,
    point: Vec2,
}

/// Circle-pair collision between two vehicles with impulse exchange and damage.
fn resolve_pair(a: &mut Vehicle, b: &mut Vehicle) -> Option<PairHit> {
    let (ca, ra) = a.circles();
    let (cb, rb) = b.circles();
    let mut best: Option<(Vec2, f32, Vec2)> = None;
    for pa in ca {
        for pb in cb {
            let d = pa - pb;
            let len = d.length();
            let pen = ra + rb - len;
            if pen > 0.0 && best.is_none_or(|(_, p, _)| pen > p) {
                best = Some((d.normalize_or(Vec2::X), pen, (pa + pb) * 0.5));
            }
        }
    }
    let (n, pen, point) = best?;
    let ma = if a.is_lane() { a.model.spec().mass * 2.5 } else { a.model.spec().mass };
    let mb = if b.is_lane() { b.model.spec().mass * 2.5 } else { b.model.spec().mass };
    let inv = 1.0 / ma + 1.0 / mb;
    let rel = a.vel - b.vel;
    let vn = rel.dot(n);
    let impact = (-vn).max(0.0);

    // Lane cars hit hard get knocked out of their lane and stop driving.
    let (a_player, b_player) = (matches!(a.ctrl, Ctrl::Player), matches!(b.ctrl, Ctrl::Player));
    for (v, other_is_player) in [(&mut *a, b_player), (&mut *b, a_player)] {
        if let Ctrl::Lane(ai) = &mut v.ctrl {
            if impact > 70.0 || (other_is_player && impact > 40.0) {
                v.ctrl = Ctrl::Idle;
            } else {
                ai.speed = 0.0;
            }
        }
    }

    let push_a = if a.is_lane() { 0.0 } else { 1.0 / ma };
    let push_b = if b.is_lane() { 0.0 } else { 1.0 / mb };
    let total = (push_a + push_b).max(1e-4);
    a.pos += n * pen * push_a / total;
    b.pos -= n * pen * push_b / total;

    if vn < 0.0 {
        let j = -(1.0 + 0.35) * vn / inv;
        if !a.is_lane() {
            a.vel += n * (j / ma);
            a.ang_vel += (point - a.pos).perp_dot(n).signum() * (impact / 260.0).min(3.0);
        }
        if !b.is_lane() {
            b.vel -= n * (j / mb);
            b.ang_vel -= (point - b.pos).perp_dot(n).signum() * (impact / 260.0).min(3.0);
        }
        if impact > 60.0 {
            let dmg = (impact - 60.0) * 0.09;
            // Arcade-forgiving: the player's ride shrugs off more punishment.
            let ka = if a_player { 0.5 } else { 1.0 };
            let kb = if b_player { 0.5 } else { 1.0 };
            a.health -= dmg * mb / (ma + mb) * 2.0 * ka;
            b.health -= dmg * ma / (ma + mb) * 2.0 * kb;
        }
    }
    Some(PairHit { impact, point })
}
