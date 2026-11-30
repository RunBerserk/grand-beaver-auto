//! Courier jobs and cash pickups.

use ::rand::Rng;
use macroquad::prelude::*;

use super::Game;
use crate::audio::Sfx;
use crate::city::City;
use crate::palette::{ALERT_RED, NEON_GREEN, NEON_YELLOW};

const PICKUP_RADIUS: f32 = 26.0;
const OFFER_RADIUS: f32 = 34.0;
const DROP_RADIUS: f32 = 38.0;

/// Cash lying on a curb.
#[derive(Clone, Copy, Debug)]
pub struct Pickup {
    pub pos: Vec2,
    pub value: i64,
}

impl Pickup {
    pub fn random(city: &City, rng: &mut impl Rng) -> Self {
        Self {
            pos: city.random_curb(rng),
            value: rng.random_range(2..8) * 25,
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Job {
    /// A job waiting at a marker.
    Offer { at: Vec2 },
    /// Deliver to `to` before `remaining` runs out.
    Active {
        to: Vec2,
        remaining: f32,
        total: f32,
        reward: i64,
    },
}

impl Job {
    /// Where the player should head next.
    pub fn target(&self) -> Vec2 {
        match *self {
            Job::Offer { at } => at,
            Job::Active { to, .. } => to,
        }
    }
}

impl Game {
    pub fn objective(&self) -> Vec2 {
        self.job.target()
    }

    /// Random curb point whose distance from `from` lies in `range`.
    fn curb_within(&mut self, from: Vec2, range: std::ops::Range<f32>) -> Vec2 {
        loop {
            let p = self.city.random_curb(&mut self.rng);
            if range.contains(&p.distance(from)) {
                return p;
            }
        }
    }

    pub(super) fn new_offer(&mut self) {
        let at = self.curb_within(self.player_pos(), 250.0..1100.0);
        self.job = Job::Offer { at };
    }

    pub(super) fn update_jobs(&mut self, dt: f32) {
        self.collect_pickups();
        self.advance_job(dt);
    }

    fn collect_pickups(&mut self) {
        let pos = self.player_pos();
        for k in 0..self.pickups.len() {
            let Pickup { pos: p, value } = self.pickups[k];
            if p.distance(pos) >= PICKUP_RADIUS {
                continue;
            }
            self.cash += value;
            self.fx.text(p, format!("+${value}"), NEON_GREEN);
            self.fx.sparks(&mut self.rng, p, 12);
            self.sound(Sfx::Pickup, p);
            self.pickups[k] = Pickup::random(&self.city, &mut self.rng);
        }
    }

    fn advance_job(&mut self, dt: f32) {
        let pos = self.player_pos();
        match self.job {
            Job::Offer { at } if at.distance(pos) < OFFER_RADIUS => self.start_job(at),
            Job::Offer { .. } => {}
            Job::Active {
                to,
                remaining,
                total,
                reward,
            } => {
                let remaining = remaining - dt;
                if to.distance(pos) < DROP_RADIUS {
                    let bonus = (remaining * 8.0) as i64;
                    self.cash += reward + bonus;
                    self.job_level += 1;
                    self.fx.ring(to, NEON_YELLOW);
                    self.sound(Sfx::Cash, to);
                    let msg = format!("DELIVERED!  +${reward}  time bonus +${bonus}");
                    self.announce(msg, NEON_GREEN, 3.0);
                    self.new_offer();
                } else if remaining <= 0.0 {
                    self.announce("JOB FAILED - too slow", ALERT_RED, 3.0);
                    self.sound(Sfx::JobFail, pos);
                    self.new_offer();
                } else {
                    self.job = Job::Active {
                        to,
                        remaining,
                        total,
                        reward,
                    };
                }
            }
        }
    }

    /// Accept the job at `at`: pick a drop-off, set the clock and the pay.
    fn start_job(&mut self, at: Vec2) {
        let to = self.curb_within(at, 800.0..1900.0);
        let dist = to.distance(at);
        let level = self.job_level as f32;
        let time = (dist / 190.0 + 14.0 - level * 0.8).max(dist / 300.0 + 6.0);
        let reward = 150 + 50 * i64::from(self.job_level) + (dist / 6.0) as i64;
        self.job = Job::Active {
            to,
            remaining: time,
            total: time,
            reward,
        };
        let msg = format!("COURIER JOB: deliver in {time:.0}s for ${reward}");
        self.announce(msg, NEON_YELLOW, 3.0);
        self.sound(Sfx::JobStart, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaching_offer_starts_job_and_drop_pays() {
        let mut game = Game::new(7);
        let at = game.objective();
        game.player.pos = at;
        game.advance_job(0.016);
        let Job::Active { to, reward, .. } = game.job else {
            panic!("job should have started");
        };
        game.player.pos = to;
        game.advance_job(0.016);
        assert!(game.cash >= reward);
        assert!(matches!(game.job, Job::Offer { .. }), "next offer posted");
    }

    /// Somewhere away from the drop-off: the spot the job was accepted.
    fn at_offer(game: &Game) -> Vec2 {
        game.player.pos
    }

    #[test]
    fn job_fails_when_time_runs_out() {
        let mut game = Game::new(7);
        game.player.pos = game.objective();
        game.advance_job(0.016);
        game.player.pos = at_offer(&game);
        game.advance_job(1000.0);
        assert!(matches!(game.job, Job::Offer { .. }));
        assert_eq!(game.cash, 0);
    }
}
