//! GRAND BEAVER AUTO: a top-down beaver-town sandbox. Every traffic light is driven by the
//! DRL policy trained in this crate (`cargo run --release --bin train`).

mod audio;
mod city;
mod debug;
mod fx;
mod hud;
mod input;
mod lights;
mod palette;
mod peds;
mod render;
mod vehicle;
mod world;

use macroquad::prelude::*;

use audio::Audio;
use debug::Debug;
use input::Controls;
use world::Game;

/// Sounds further than this from the camera are inaudible.
const HEARING_RANGE: f32 = 900.0;
const SIREN_RANGE: f32 = 1000.0;

fn window_conf() -> Conf {
    Conf {
        window_title: "Grand Beaver Auto".to_owned(),
        window_width: 1280,
        window_height: 800,
        high_dpi: true,
        ..Default::default()
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Screen {
    Title,
    Play,
    Pause,
}

#[macroquad::main(window_conf)]
async fn main() {
    let debug = Debug::from_env();
    let new_game = || {
        let mut game = Game::new(debug.seed);
        debug.prepare(&mut game);
        game
    };
    let mut game = new_game();

    // Sponsor logo for the rooftop billboards (falls back to a wordmark when missing).
    if let Ok(tex) = load_texture("assets/sponsor_logo.png").await {
        render::set_sponsor_logo(tex);
    }
    let mut audio = Audio::new().await;
    if debug.headless() || debug.mute {
        audio.toggle_mute();
    }

    let mut screen = if debug.headless() {
        Screen::Play
    } else {
        Screen::Title
    };
    let mut help = debug.help;
    let mut frame: u32 = 0;
    let mut title_time = 0.0_f32;

    loop {
        let dt = get_frame_time().min(1.0 / 30.0);
        frame += 1;

        // Global keys: F1 help (freezes the game; Esc also closes it), M music, N mute.
        let toggle_help = is_key_pressed(KeyCode::F1) || (help && is_key_pressed(KeyCode::Escape));
        if toggle_help {
            help = !help;
        }
        if is_key_pressed(KeyCode::M) {
            audio.toggle_music();
        }
        if is_key_pressed(KeyCode::N) {
            audio.toggle_mute();
        }

        // Skip screen input on the frame help closes, so its Esc doesn't also pause / quit.
        if !help && !toggle_help {
            let view = render::virtual_size() * 0.5;
            match screen {
                Screen::Title => {
                    title_time += dt;
                    game.update(dt, &Controls::default(), view);
                    game.sounds.clear();
                    if is_key_pressed(KeyCode::Enter) || is_key_pressed(KeyCode::Space) {
                        game = new_game();
                        screen = Screen::Play;
                    } else if is_key_pressed(KeyCode::Escape) {
                        break;
                    }
                }
                Screen::Play => {
                    let mut controls = Controls::read();
                    debug.autodrive(&game, frame, &mut controls);
                    game.update(dt, &controls, view);
                    play_sounds(&mut game, &mut audio, &controls);
                    if is_key_pressed(KeyCode::P) || is_key_pressed(KeyCode::Escape) {
                        screen = Screen::Pause;
                    }
                }
                Screen::Pause => {
                    if is_key_pressed(KeyCode::P) {
                        screen = Screen::Play;
                    } else if is_key_pressed(KeyCode::Escape) {
                        break;
                    }
                }
            }
        }
        if help || screen != Screen::Play {
            audio.silence_loops();
        }

        draw(&game, screen, help, title_time, &audio);
        if debug.capture(frame) {
            break;
        }
        next_frame().await;
    }
}

fn draw(game: &Game, screen: Screen, help: bool, title_time: f32, audio: &Audio) {
    render::draw_world(game);
    match screen {
        Screen::Title => hud::draw_title(title_time, game.lights.policy_loaded()),
        Screen::Play => hud::draw_hud(game),
        Screen::Pause => {
            hud::draw_hud(game);
            hud::draw_pause();
        }
    }
    if help {
        hud::draw_help(audio.music_on, audio.muted);
    }
}

/// Play the frame's sound events (fading with distance to the camera) and drive the loops.
fn play_sounds(game: &mut Game, audio: &mut Audio, controls: &Controls) {
    let cam = game.cam;
    let falloff = |pos: Vec2, range: f32| (1.0 - pos.distance(cam) / range).clamp(0.0, 1.0);

    for event in game.sounds.drain(..) {
        audio.play(event.sfx, falloff(event.pos, HEARING_RANGE) * 0.8);
    }
    let car = game.player_car();
    let engine = car.map(|v| {
        let load = match (controls.up, controls.down) {
            (true, false) => 1.0,
            (false, true) => 0.6,
            _ => 0.0,
        };
        (v.speed() / v.spec().max_speed, load)
    });
    let siren = game
        .vehicles
        .iter()
        .filter(|v| v.is_hunting())
        .map(|v| falloff(v.pos, SIREN_RANGE))
        .fold(0.0, f32::max);
    let skid = car
        .filter(|v| v.skidding)
        .map_or(0.0, |v| (v.speed() / 300.0).min(1.0));
    audio.update_loops(engine, siren, skid);
}
