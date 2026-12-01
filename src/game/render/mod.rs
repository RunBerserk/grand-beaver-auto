//! World rendering (camera space): dirt roads, boardwalks, log cabins, log cars and beavers.
//!
//! - [`ground`]: blocks, dirt roads, trees and pickup / job markers
//! - [`signals`]: traffic-light glow, lantern posts and the AI overlay
//! - [`actors`]: log cars and walking beavers
//! - [`buildings`]: log cabins, chimneys, shop signs and the sponsor billboard

mod actors;
mod buildings;
mod ground;
mod signals;

use macroquad::prelude::*;

use crate::palette::ColorExt;
use crate::world::Game;

pub use buildings::set_sponsor_logo;
pub use signals::signal_color;

const BG: Color = Color::new(0.1, 0.15, 0.09, 1.0);
const END_GRAIN: Color = Color::new(0.86, 0.69, 0.46, 1.0);
const STONE: Color = Color::new(0.52, 0.52, 0.5, 1.0);
const OUTLINE: Color = Color::new(0.12, 0.08, 0.05, 1.0);
const SHADOW: Color = Color::new(0.0, 0.0, 0.0, 0.3);

/// Virtual canvas size: always 800 units tall, so layout is identical on any DPI / window.
pub fn virtual_size() -> Vec2 {
    const H: f32 = 800.0;
    vec2(H * screen_width() / screen_height().max(1.0), H)
}

/// Screen-space camera over the virtual canvas (y down).
pub fn hud_camera() -> Camera2D {
    let v = virtual_size();
    Camera2D {
        target: v * 0.5,
        zoom: vec2(2.0 / v.x, 2.0 / v.y),
        ..Default::default()
    }
}

pub fn camera(game: &Game) -> Camera2D {
    let shake = if game.fx.shake > 0.0 {
        let t = game.time * 60.0;
        vec2((t * 1.7).sin(), (t * 2.3).cos()) * game.fx.shake
    } else {
        Vec2::ZERO
    };
    Camera2D {
        target: game.cam + shake,
        zoom: vec2(
            2.0 * game.zoom / virtual_size().x,
            2.0 * game.zoom / virtual_size().y,
        ),
        ..Default::default()
    }
}

/// World rect currently visible (with margin).
fn view(game: &Game) -> Rect {
    let half = virtual_size() * 0.5 / game.zoom + vec2(80.0, 80.0);
    Rect::new(
        game.cam.x - half.x,
        game.cam.y - half.y,
        half.x * 2.0,
        half.y * 2.0,
    )
}

/// Rectangle centred on `center`, rotated by `angle` radians.
fn rect_at(center: Vec2, w: f32, h: f32, angle: f32, color: Color) {
    draw_rectangle_ex(
        center.x,
        center.y,
        w,
        h,
        DrawRectangleParams {
            offset: vec2(0.5, 0.5),
            rotation: angle,
            color,
        },
    );
}

fn line(a: Vec2, b: Vec2, thickness: f32, color: Color) {
    draw_line(a.x, a.y, b.x, b.y, thickness, color);
}

/// Draws the whole world back to front; leaves the world camera active.
pub fn draw_world(game: &Game) {
    clear_background(BG);
    let cam = camera(game);
    set_camera(&cam);
    let view = view(game);

    ground::draw_ground(game, view);
    ground::draw_roads(view);
    draw_ground_fx(game);
    signals::draw_signal_glow(game, view);
    ground::draw_markers(game);
    for p in game.peds.iter().filter(|p| view.contains(p.pos)) {
        actors::draw_ped(p);
    }
    let visible = || game.vehicles.iter().filter(|v| view.contains(v.pos));
    for v in visible() {
        actors::draw_headlights(v, game.time);
    }
    for v in visible() {
        actors::draw_vehicle(v, game.time);
    }
    if game.player_vehicle().is_none() {
        actors::draw_player(game);
    }
    draw_particles(game);
    for tree in game.city.trees.iter().filter(|t| view.contains(t.pos)) {
        ground::draw_pine(tree.pos, tree.radius);
    }
    for b in game
        .city
        .buildings
        .iter()
        .filter(|b| view.overlaps(&b.rect))
    {
        buildings::draw_building(b, game.cam);
    }
    signals::draw_signal_heads(game, view);
    if game.show_ai {
        signals::draw_ai_overlay(game, view);
    }
}

/// Blood / oil decals and skid marks lying on the road surface.
fn draw_ground_fx(game: &Game) {
    for d in &game.fx.decals {
        draw_circle(d.pos.x, d.pos.y, d.radius, d.color);
    }
    for s in &game.fx.skids {
        line(s.a, s.b, 3.0, Color::new(0.12, 0.08, 0.04, 0.5 * s.life));
    }
}

fn draw_particles(game: &Game) {
    for p in &game.fx.particles {
        let a = (p.life / p.max_life).clamp(0.0, 1.0);
        if p.glow {
            draw_circle(p.pos.x, p.pos.y, p.size * 2.2, p.color.with_alpha(0.18 * a));
        }
        draw_circle(
            p.pos.x,
            p.pos.y,
            p.size.max(0.5),
            p.color.with_alpha(p.color.a * a),
        );
    }
}
