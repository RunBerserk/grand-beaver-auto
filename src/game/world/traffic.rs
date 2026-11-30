//! Civilian traffic: lane following, queue counts for the signal policy, spawning, cleanup.

use ::rand::Rng;
use macroquad::prelude::*;

use super::{FOOT_RADIUS, Game, LANE_CARS, PEDS};
use crate::audio::Sfx;
use crate::city::{
    self, Dir, LANE, N_ROADS, ROAD_HALF, WORLD, angle_diff, lane_junction, nearest_road,
    next_junction, road_c,
};
use crate::lights::{Junction, Signal};
use crate::vehicle::{Ctrl, LaneAi, Model, Turn, Vehicle};

/// Cars stop this far before the junction box.
const STOP_GAP: f32 = 3.0;
/// Cars within this distance of a stop line count toward its queue.
const QUEUE_RANGE: f32 = 170.0;
/// Comfortable braking deceleration used to plan stops.
const BRAKE_DECEL: f32 = 420.0;
/// Maximum deceleration when something cuts in.
const HARD_BRAKE: f32 = 900.0;
/// How far ahead drivers watch for obstacles.
const LOOKAHEAD: f32 = 220.0;
/// Idle cars further than this from the camera may be removed.
const DESPAWN_DIST: f32 = 1300.0;
/// Seconds a stalled driver waits before merging back into traffic.
const STALL_SECONDS: f32 = 3.0;

/// Something lane cars must not drive into.
#[derive(Clone, Copy)]
struct Obstacle {
    pos: Vec2,
    radius: f32,
    /// Vehicle index, so cars ignore their own collision circles.
    owner: Option<usize>,
    is_player: bool,
}

/// Read-only surroundings for one lane-following step.
struct Surroundings<'a> {
    junctions: &'a [Junction],
    obstacles: &'a [Obstacle],
}

impl Game {
    /// Spawn one civilian on a random lane (optionally out of the camera's view).
    pub(super) fn spawn_lane_car(&mut self, off_screen: bool) {
        for _ in 0..20 {
            let dir = Dir::ALL[self.rng.random_range(0..4)];
            let lateral = dir.lane_lateral(road_c(self.rng.random_range(0..N_ROADS)));
            let along_abs = self.rng.random_range(20.0..WORLD - 20.0);
            let (_, nearest) = nearest_road(along_abs);
            if (along_abs - nearest).abs() < ROAD_HALF + 30.0 {
                continue; // not inside a junction
            }
            let pos = dir.compose(along_abs * dir.sign(), lateral);
            if off_screen && pos.distance(self.cam) < 750.0 {
                continue;
            }
            if self.vehicles.iter().any(|v| v.pos.distance(pos) < 60.0) {
                continue;
            }
            let model = Model::random_civilian(&mut self.rng);
            let boost = if model == Model::Sports { 1.25 } else { 1.0 };
            let cruise = self.rng.random_range(110.0..170.0) * boost;
            let color = model.paint(&mut self.rng);
            let ai = LaneAi::new(dir, cruise * 0.5, cruise);
            let mut v = Vehicle::new(model, pos, dir.angle(), color, Ctrl::Lane(ai));
            v.vel = dir.vec() * ai.speed;
            self.vehicles.push(v);
            return;
        }
    }

    fn obstacles(&self) -> Vec<Obstacle> {
        let mut out = Vec::with_capacity(self.vehicles.len() * 2 + self.peds.len() + 1);
        for (i, v) in self.vehicles.iter().enumerate() {
            let (circles, radius) = v.circles();
            out.extend(circles.map(|pos| Obstacle {
                pos,
                radius,
                owner: Some(i),
                is_player: v.is_player(),
            }));
        }
        out.extend(self.peds.iter().map(|p| Obstacle {
            pos: p.pos,
            radius: 6.0,
            owner: None,
            is_player: false,
        }));
        if self.player_vehicle().is_none() {
            out.push(Obstacle {
                pos: self.player.pos,
                radius: FOOT_RADIUS,
                owner: None,
                is_player: true,
            });
        }
        out
    }

    pub(super) fn drive_lane_cars(&mut self, dt: f32) {
        let obstacles = self.obstacles();
        let world = Surroundings {
            junctions: &self.lights.junctions,
            obstacles: &obstacles,
        };
        for (i, v) in self.vehicles.iter_mut().enumerate() {
            let Ctrl::Lane(mut ai) = v.ctrl else { continue };
            let was_honking = v.honk > 0.0;
            lane_step(v, &mut ai, i, &world, dt, &mut self.rng);
            v.ctrl = Ctrl::Lane(ai);
            if !was_honking && v.honk > 0.0 && self.cooldowns.honk <= 0.0 {
                self.cooldowns.honk = 1.2;
                self.sounds.push(super::SoundEvent {
                    sfx: Sfx::Honk,
                    pos: v.pos,
                });
            }
        }
    }

    /// Stalled drivers shake it off and merge back into their lane after a few seconds.
    fn rejoin_traffic(&mut self, dt: f32) {
        for v in &mut self.vehicles {
            let stalled = matches!(v.ctrl, Ctrl::Idle)
                && v.driver
                && !v.wrecked
                && v.burn.is_none()
                && v.speed() <= 8.0;
            if !stalled {
                v.stalled = 0.0;
                continue;
            }
            v.stalled += dt;
            if v.stalled < STALL_SECONDS {
                continue;
            }
            let (dir, err) = Dir::from_angle(v.angle);
            let lateral = dir.lateral(v.pos);
            let lane = dir.lane_lateral(nearest_road(lateral).1);
            if err < 0.7 && (lateral - lane).abs() < 16.0 {
                v.pos = dir.compose(dir.along(v.pos), lane);
                let cruise = self.rng.random_range(100.0..150.0);
                v.ctrl = Ctrl::Lane(LaneAi::new(dir, 0.0, cruise));
                v.stalled = 0.0;
            }
        }
    }

    /// Recycle far-away debris and keep traffic and pedestrian counts topped up.
    pub(super) fn maintain_population(&mut self, dt: f32) {
        self.rejoin_traffic(dt);
        let cam = self.cam;
        self.vehicles.retain(|v| {
            let dist = v.pos.distance(cam);
            let stuck_forever = v.driver && v.stalled > STALL_SECONDS && dist > 650.0;
            let disposable = matches!(v.ctrl, Ctrl::Idle)
                && (v.wrecked || stuck_forever || (city::on_road(v.pos) && !v.driver));
            !(stuck_forever || (disposable && dist > DESPAWN_DIST))
        });
        if self.vehicles.iter().filter(|v| v.is_lane()).count() < LANE_CARS {
            self.spawn_lane_car(true);
        }
        if self.peds.len() > PEDS + 10
            && let Some(k) = self.peds.iter().position(|p| p.pos.distance(cam) > 1000.0)
        {
            self.peds.swap_remove(k);
        }
    }
}

/// Along-axis coordinate of the stop line before cross road `cross`.
fn stop_line(dir: Dir, cross: usize) -> f32 {
    road_c(cross) * dir.sign() - ROAD_HALF - STOP_GAP
}

/// Refresh every junction's N/S/E/W queue counts from vehicles waiting on its approaches.
pub(super) fn count_queues(junctions: &mut [Junction], vehicles: &[Vehicle]) {
    for j in junctions.iter_mut() {
        j.queues = [0; 4];
    }
    for v in vehicles.iter().filter(|v| !v.wrecked) {
        let dir = match v.ctrl {
            Ctrl::Lane(ai) => ai.dir,
            Ctrl::Player | Ctrl::Cop(_) => match Dir::from_angle(v.angle) {
                (d, err) if err <= 0.6 => d,
                _ => continue,
            },
            Ctrl::Idle => continue,
        };
        let lateral = dir.lateral(v.pos);
        if (lateral - nearest_road(lateral).1).abs() > ROAD_HALF {
            continue;
        }
        let along = dir.along(v.pos);
        let Some(cross) = next_junction(dir, along) else {
            continue;
        };
        let dist = stop_line(dir, cross) - (along + v.spec().len * 0.5);
        if dist > -4.0 && dist < QUEUE_RANGE {
            let jid = lane_junction(dir, lateral, cross);
            junctions[jid].queues[dir.approach_slot()] += 1;
        }
    }
}

/// Highest speed from which a car can still stop within `dist`.
fn brake_speed(dist: f32) -> f32 {
    if dist <= 0.5 {
        0.0
    } else {
        (2.0 * BRAKE_DECEL * dist).sqrt()
    }
}

fn choose_turn(rng: &mut impl Rng) -> Turn {
    match rng.random_range(0..10) {
        0..=1 => Turn::Left,
        2..=3 => Turn::Right,
        _ => Turn::Straight,
    }
}

/// Wrap a coordinate that left the map through an edge tunnel back in on the other side.
fn wrap(c: &mut f32) {
    if *c < -30.0 {
        *c += WORLD + 60.0;
    } else if *c > WORLD + 30.0 {
        *c -= WORLD + 60.0;
    }
}

/// One kinematic step for a lane-following civilian: obey signals, keep distance, turn.
fn lane_step(
    v: &mut Vehicle,
    ai: &mut LaneAi,
    me: usize,
    world: &Surroundings,
    dt: f32,
    rng: &mut impl Rng,
) {
    let spec = v.spec();
    let d = ai.dir;
    let along = d.along(v.pos);
    let lateral = d.lateral(v.pos);
    let front = along + spec.len * 0.5;
    let mut allowed = ai.cruise;
    // (turn point along the axis, cross road, junction id)
    let mut turn_point: Option<(f32, usize, usize)> = None;

    if let Some(cross) = next_junction(d, along) {
        let jid = lane_junction(d, lateral, cross);
        if ai.planned != Some(jid) {
            ai.planned = Some(jid);
            ai.turn = if ai.turned_at == Some(jid) {
                Turn::Straight
            } else {
                choose_turn(rng)
            };
        }

        let dist = stop_line(d, cross) - front;
        if dist > -4.0 {
            let must_stop = match world.junctions[jid].signal(d.vertical()) {
                Signal::Red => true,
                Signal::Yellow => dist > 28.0,
                Signal::Green => false,
            };
            if must_stop {
                allowed = allowed.min(brake_speed(dist));
            }
        }

        let center = road_c(cross) * d.sign();
        let tp = match ai.turn {
            Turn::Right => Some(center - LANE),
            Turn::Left => Some(center + LANE),
            Turn::Straight => None,
        };
        if let Some(tp) = tp {
            if tp - along < 70.0 && tp > along - 1.0 {
                let turn_speed = if ai.turn == Turn::Right { 85.0 } else { 105.0 };
                allowed = allowed.min(turn_speed);
            }
            turn_point = Some((tp, cross, jid));
        }
    }

    // Keep distance to whatever is ahead in the lane; honk at the player.
    let dv = d.vec();
    let mut honk = false;
    for o in world.obstacles.iter().filter(|o| o.owner != Some(me)) {
        let rel = o.pos - v.pos;
        let ahead = rel.dot(dv);
        if ahead <= 0.0 || ahead > LOOKAHEAD {
            continue;
        }
        if rel.perp_dot(dv).abs() < spec.wid * 0.5 + o.radius + 3.0 {
            let gap = ahead - spec.len * 0.5 - o.radius;
            allowed = allowed.min(brake_speed(gap - 7.0));
            honk |= o.is_player && gap < 45.0;
        }
    }
    v.honk = if honk { 0.4 } else { (v.honk - dt).max(0.0) };

    ai.speed = if ai.speed < allowed {
        (ai.speed + spec.accel * 0.45 * dt).min(allowed)
    } else {
        (ai.speed - HARD_BRAKE * dt).max(allowed)
    };
    v.brake_light = allowed < ai.cruise * 0.6;

    let new_along = along + ai.speed * dt;
    let mut pos = d.compose(new_along, lateral);
    if let Some((tp, cross, jid)) = turn_point
        && along < tp
        && new_along >= tp
    {
        let nd = if ai.turn == Turn::Right {
            d.right()
        } else {
            d.left()
        };
        let corner = d.compose(tp, lateral);
        pos = nd.compose(
            nd.along(corner) + (new_along - tp),
            nd.lane_lateral(road_c(cross)),
        );
        ai.dir = nd;
        ai.turned_at = Some(jid);
        ai.planned = None;
    }
    wrap(&mut pos.x);
    wrap(&mut pos.y);

    v.pos = pos;
    v.vel = ai.dir.vec() * ai.speed;
    v.angle += angle_diff(ai.dir.angle(), v.angle) * (9.0 * dt).min(1.0);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::city::junction_pos;
    use ::rand::SeedableRng;
    use ::rand::rngs::StdRng;
    use drl_intersection::intersection::Phase;
    use macroquad::prelude::WHITE;

    fn junctions(phase: Phase) -> Vec<Junction> {
        let mut lights = crate::lights::Lights::new();
        for j in &mut lights.junctions {
            j.phase = phase;
            j.yellow = 0.0;
        }
        lights.junctions
    }

    /// A southbound car a little north of junction (3, 3).
    fn southbound(dist_before_stop: f32) -> (Vehicle, LaneAi) {
        let dir = Dir::S;
        let lateral = dir.lane_lateral(road_c(3));
        let stop = stop_line(dir, 3);
        let along = stop - dist_before_stop - Model::Sedan.spec().len * 0.5;
        let mut ai = LaneAi::new(dir, 120.0, 120.0);
        ai.turned_at = Some(crate::city::junction_id(3, 3)); // force straight
        let v = Vehicle::new(
            Model::Sedan,
            dir.compose(along, lateral),
            dir.angle(),
            WHITE,
            Ctrl::Lane(ai),
        );
        (v, ai)
    }

    fn drive(v: &mut Vehicle, ai: &mut LaneAi, junctions: &[Junction], seconds: f32) {
        let mut rng = StdRng::seed_from_u64(1);
        let world = Surroundings {
            junctions,
            obstacles: &[],
        };
        for _ in 0..(seconds * 60.0) as usize {
            lane_step(v, ai, 0, &world, 1.0 / 60.0, &mut rng);
        }
    }

    #[test]
    fn stops_at_red_light() {
        let junctions = junctions(Phase::EwGreen);
        let (mut v, mut ai) = southbound(120.0);
        drive(&mut v, &mut ai, &junctions, 5.0);
        let front = Dir::S.along(v.pos) + v.spec().len * 0.5;
        assert!(ai.speed < 1.0, "stopped, speed {}", ai.speed);
        assert!(
            (stop_line(Dir::S, 3) - front).abs() < 6.0,
            "at the stop line"
        );
    }

    #[test]
    fn drives_through_on_green() {
        let junctions = junctions(Phase::NsGreen);
        let (mut v, mut ai) = southbound(120.0);
        drive(&mut v, &mut ai, &junctions, 3.0);
        assert!(
            v.pos.y > junction_pos(crate::city::junction_id(3, 3)).y,
            "past the junction"
        );
    }

    #[test]
    fn brakes_for_obstacle_ahead() {
        let junctions = junctions(Phase::NsGreen);
        let (mut v, mut ai) = southbound(200.0);
        let blocker = Obstacle {
            pos: v.pos + Dir::S.vec() * 60.0,
            radius: 9.0,
            owner: None,
            is_player: true,
        };
        let world = Surroundings {
            junctions: &junctions,
            obstacles: &[blocker],
        };
        let mut rng = StdRng::seed_from_u64(1);
        for _ in 0..180 {
            lane_step(&mut v, &mut ai, 0, &world, 1.0 / 60.0, &mut rng);
        }
        assert!(v.pos.distance(blocker.pos) > v.spec().len * 0.5 + blocker.radius);
        assert!(v.honk > 0.0, "honks at the player");
    }

    #[test]
    fn queue_counts_waiting_cars() {
        let mut junctions = junctions(Phase::EwGreen);
        let (v, _) = southbound(20.0);
        count_queues(&mut junctions, &[v]);
        let jid = crate::city::junction_id(3, 3);
        assert_eq!(junctions[jid].queues[Dir::S.approach_slot()], 1);
        assert_eq!(junctions[jid].queues.iter().sum::<u32>(), 1);
    }
}
