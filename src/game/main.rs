//! GRAND BEAVER AUTO: a top-down beaver-town sandbox. Every traffic light is driven by the
//! DRL policy trained in this crate (`cargo run --release --bin train`).

mod audio;
mod city;
mod fx;
mod hud;
mod lights;
mod peds;
mod render;
mod vehicle;
mod world;

use macroquad::prelude::*;

use audio::Audio;
use vehicle::Ctrl;
use world::{Controls, Game};

fn window_conf() -> Conf {
    Conf {
        window_title: "Grand Beaver Auto".to_owned(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        ..Default::default()
    }
}

#[derive(PartialEq, Eq)]
enum Screen {
    Title,
    Play,
    Pause,
}

/// Debug hooks for headless screenshots: `NG_SHOT=out.png NG_SHOT_FRAMES=240 NG_AUTODRIVE=1`.
struct Debug {
    shot: Option<String>,
    frames: u32,
    autodrive: bool,
}

impl Debug {
    fn from_env() -> Self {
        Self {
            shot: std::env::var("NG_SHOT").ok(),
            frames: std::env::var("NG_SHOT_FRAMES")
                .ok()
                .and_then(|s| s.parse().ok())
                .unwrap_or(240),
            autodrive: std::env::var("NG_AUTODRIVE").is_ok(),
        }
    }
}

#[macroquad::main(window_conf)]
async fn main() {
    let debug = Debug::from_env();
    let seed = std::env::var("NG_SEED")
        .ok()
        .and_then(|s| s.parse().ok())
        .unwrap_or(7);
    let mut game = Game::new(seed);
    if let Some(h) = std::env::var("NG_HEAT").ok().and_then(|s| s.parse::<f32>().ok()) {
        game.heat = h;
        game.show_ai = true;
    }
    // Optional official sponsor logo for the rooftop billboards (falls back to a wordmark).
    if let Ok(tex) = load_texture("assets/sponsor_logo.png").await {
        render::set_sponsor_logo(tex);
    }
    let mut audio = Audio::new().await;
    if debug.shot.is_some() || std::env::var("NG_MUTE").is_ok() {
        audio.toggle_mute();
    }
    let mut screen = if debug.shot.is_some() { Screen::Play } else { Screen::Title };
    let mut help = std::env::var("NG_HELP").is_ok();
    let mut frame: u32 = 0;
    let mut title_time = 0.0_f32;

    loop {
        let dt = get_frame_time().min(1.0 / 30.0);
        frame += 1;

        // Global keys: F1 help (freezes the game), M music, N mute everything.
        if is_key_pressed(KeyCode::F1) || (help && is_key_pressed(KeyCode::Escape)) {
            help = !help;
        }
        if is_key_pressed(KeyCode::M) {
            audio.toggle_music();
        }
        if is_key_pressed(KeyCode::N) {
            audio.toggle_mute();
        }

        if help {
            render::draw_world(&game);
            if screen != Screen::Title {
                hud::draw_hud(&game);
            }
            hud::draw_help(audio.music_on, audio.muted);
            audio.silence_loops();
            if let Some(path) = &debug.shot
                && frame == debug.frames
            {
                get_screen_data().export_png(path);
                break;
            }
            next_frame().await;
            continue;
        }

        match screen {
            Screen::Title => {
                title_time += dt;
                game.update(dt, &Controls::default());
                game.sfx.clear();
                audio.silence_loops();
                render::draw_world(&game);
                hud::draw_title(title_time, game.lights.policy_loaded());
                if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                    game = Game::new(seed);
                    screen = Screen::Play;
                }
                if is_key_pressed(KeyCode::Escape) {
                    break;
                }
            }
            Screen::Play => {
                let mut ctl = Controls::read();
                if debug.autodrive {
                    autodrive(&game, frame, &mut ctl);
                }
                game.update(dt, &ctl);
                play_sounds(&mut game, &mut audio, &ctl);
                render::draw_world(&game);
                hud::draw_hud(&game);
                if is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape) {
                    screen = Screen::Pause;
                }
            }
            Screen::Pause => {
                audio.silence_loops();
                render::draw_world(&game);
                hud::draw_hud(&game);
                hud::draw_pause();
                if is_key_pressed(KeyCode::P) {
                    screen = Screen::Play;
                } else if is_key_pressed(KeyCode::Escape) {
                    break;
                }
            }
        }

        if let Some(path) = &debug.shot
            && frame == debug.frames
        {
            get_screen_data().export_png(path);
            break;
        }
        next_frame().await;
    }
}

/// Drain the frame's sound events (attenuated by distance to the camera) and drive the loops.
fn play_sounds(game: &mut Game, audio: &mut Audio, ctl: &Controls) {
    let cam = game.cam;
    for (kind, pos) in game.sfx.drain(..) {
        let dist = (pos - cam).length();
        let volume = (1.0 - dist / 900.0).clamp(0.0, 1.0);
        audio.play(kind, volume * 0.8);
    }
    let engine = game.player_vehicle().map(|i| {
        let v = &game.vehicles[i];
        let throttle = match (ctl.up, ctl.down) {
            (true, false) => 1.0,
            (false, true) => 0.6,
            _ => 0.0,
        };
        (v.speed() / v.model.spec().max_speed, throttle)
    });
    let siren = game
        .vehicles
        .iter()
        .filter(|v| matches!(v.ctrl, Ctrl::Cop(ai) if ai.stunned <= 0.0))
        .map(|v| (1.0 - (v.pos - cam).length() / 1000.0).clamp(0.0, 1.0))
        .fold(0.0_f32, f32::max);
    let skid = game
        .player_vehicle()
        .map(|i| {
            let v = &game.vehicles[i];
            if v.skidding { (v.speed() / 300.0).min(1.0) } else { 0.0 }
        })
        .unwrap_or(0.0);
    audio.update_loops(engine, siren, skid);
}

/// Scripted inputs for screenshot runs: walk to the nearby car, get in, floor it, hack lights.
fn autodrive(game: &Game, frame: u32, ctl: &mut Controls) {
    match frame {
        0..=20 => ctl.down = true,
        21 => ctl.enter = true,
        22..=400 if game.player_vehicle().is_some() => {
            ctl.up = true;
            if frame == 60 {
                ctl.hack = true;
            }
            if (150..175).contains(&frame) {
                ctl.right = true;
                ctl.handbrake = true;
            }
        }
        _ => ctl.toggle_ai = frame == 30,
    }
}
