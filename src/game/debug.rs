//! Environment-variable hooks for headless screenshots and quick testing.
//!
//! `NG_SHOT=out.png NG_SHOT_FRAMES=240 NG_AUTODRIVE=1 NG_HEAT=3 NG_SEED=7 NG_MUTE=1 NG_HELP=1`

use std::env;
use std::str::FromStr;

use macroquad::prelude::get_screen_data;

use crate::input::Controls;
use crate::world::Game;

pub struct Debug {
    /// Save a screenshot here at frame `shot_frame`, then quit.
    shot: Option<String>,
    shot_frame: u32,
    /// Replace keyboard input with a scripted drive.
    autodrive: bool,
    pub seed: u64,
    /// Start with this much heat (and the AI overlay on).
    pub heat: Option<f32>,
    pub mute: bool,
    pub help: bool,
}

fn parsed<T: FromStr>(key: &str) -> Option<T> {
    env::var(key).ok()?.parse().ok()
}

fn flag(key: &str) -> bool {
    env::var_os(key).is_some()
}

impl Debug {
    pub fn from_env() -> Self {
        Self {
            shot: env::var("NG_SHOT").ok(),
            shot_frame: parsed("NG_SHOT_FRAMES").unwrap_or(240),
            autodrive: flag("NG_AUTODRIVE"),
            seed: parsed("NG_SEED").unwrap_or(7),
            heat: parsed("NG_HEAT"),
            mute: flag("NG_MUTE"),
            help: flag("NG_HELP"),
        }
    }

    /// Screenshot runs skip the title screen and stay silent.
    pub fn headless(&self) -> bool {
        self.shot.is_some()
    }

    /// Apply start-up overrides to a fresh game.
    pub fn prepare(&self, game: &mut Game) {
        if let Some(level) = self.heat {
            game.heat.level = level;
            game.show_ai = true;
        }
    }

    /// Save the screenshot if this is the frame; returns `true` when the run should end.
    pub fn capture(&self, frame: u32) -> bool {
        match &self.shot {
            Some(path) if frame == self.shot_frame => {
                get_screen_data().export_png(path);
                true
            }
            _ => false,
        }
    }

    /// Scripted inputs: walk to the nearby car, get in, floor it, hack the lights, drift.
    pub fn autodrive(&self, game: &Game, frame: u32, controls: &mut Controls) {
        if !self.autodrive {
            return;
        }
        match frame {
            0..=20 => controls.down = true,
            21 => controls.enter = true,
            22..=400 if game.player_vehicle().is_some() => {
                controls.up = true;
                controls.hack = frame == 60;
                if (150..175).contains(&frame) {
                    controls.right = true;
                    controls.handbrake = true;
                }
            }
            _ => controls.toggle_ai = frame == 30,
        }
    }
}
