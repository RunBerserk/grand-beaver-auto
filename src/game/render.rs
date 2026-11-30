//! World rendering (camera space): dirt roads, boardwalks, log cabins, log cars and beavers.

use std::cell::RefCell;

use macroquad::prelude::*;

use crate::city::{
    BlockKind, Building, Dir, LANE, N_ROADS, ROAD_HALF, ROAD_W, SIDEWALK, WORLD, junction_pos,
    road_c,
};
use crate::lights::Signal;
use crate::palette::{ColorExt, NEON_CYAN, NEON_GREEN, NEON_PINK, NEON_YELLOW};
use crate::peds::{Ped, PedState};
use crate::vehicle::{Ctrl, Model, Vehicle};
use crate::world::{Game, Job};

const BG: Color = Color::new(0.1, 0.15, 0.09, 1.0);
const DIRT: Color = Color::new(0.31, 0.24, 0.16, 1.0);
const RUT: Color = Color::new(0.24, 0.18, 0.12, 1.0);
const SAWDUST: Color = Color::new(0.86, 0.72, 0.46, 0.75);
const PLANK: Color = Color::new(0.5, 0.36, 0.22, 1.0);
const PLANK_GAP: Color = Color::new(0.36, 0.25, 0.15, 1.0);
const CROSS_PLANK: Color = Color::new(0.72, 0.56, 0.36, 0.9);
const GRASS: Color = Color::new(0.2, 0.34, 0.16, 1.0);
const YARD: Color = Color::new(0.24, 0.3, 0.16, 1.0);
const CLEARING: Color = Color::new(0.38, 0.3, 0.2, 1.0);
const WATER: Color = Color::new(0.18, 0.38, 0.52, 1.0);
const END_GRAIN: Color = Color::new(0.86, 0.69, 0.46, 1.0);
const STONE: Color = Color::new(0.52, 0.52, 0.5, 1.0);
const OUTLINE: Color = Color::new(0.12, 0.08, 0.05, 1.0);

const SIG_GREEN: Color = Color::new(0.2, 1.0, 0.45, 1.0);
const SIG_YELLOW: Color = Color::new(1.0, 0.8, 0.15, 1.0);
const SIG_RED: Color = Color::new(1.0, 0.18, 0.2, 1.0);

// Sponsor billboard palette (cream board, near-black type, clay accent).
const BOARD: Color = Color::new(0.89, 0.851, 0.804, 1.0);
const INK: Color = Color::new(0.08, 0.08, 0.07, 1.0);
const CLAY: Color = Color::new(0.8, 0.47, 0.36, 1.0);

thread_local! {
    static SPONSOR_LOGO: RefCell<Option<Texture2D>> = const { RefCell::new(None) };
}

/// Use an official logo image (e.g. `assets/sponsor_logo.png`) on rooftop billboards.
pub fn set_sponsor_logo(texture: Texture2D) {
    texture.set_filter(FilterMode::Linear);
    SPONSOR_LOGO.with(|l| *l.borrow_mut() = Some(texture));
}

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

pub fn signal_color(s: Signal) -> Color {
    match s {
        Signal::Green => SIG_GREEN,
        Signal::Yellow => SIG_YELLOW,
        Signal::Red => SIG_RED,
    }
}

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

pub fn draw_world(game: &Game) {
    clear_background(BG);
    let cam = camera(game);
    set_camera(&cam);
    let view = view(game);

    draw_ground(game, view);
    draw_roads(view);
    for d in &game.fx.decals {
        draw_circle(d.pos.x, d.pos.y, d.radius, d.color);
    }
    for s in &game.fx.skids {
        draw_line(
            s.a.x,
            s.a.y,
            s.b.x,
            s.b.y,
            3.0,
            Color::new(0.12, 0.08, 0.04, 0.5 * s.life),
        );
    }
    draw_signal_glow(game, view);
    draw_markers(game);
    for p in &game.peds {
        if view.contains(p.pos) {
            draw_ped(p);
        }
    }
    for v in &game.vehicles {
        if view.contains(v.pos) {
            draw_headlights(v, game.time);
        }
    }
    for v in &game.vehicles {
        if view.contains(v.pos) {
            draw_vehicle(v, game.time);
        }
    }
    if game.player_vehicle().is_none() {
        draw_player(game);
    }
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
    for tree in game.city.trees.iter().filter(|t| view.contains(t.pos)) {
        draw_pine(tree.pos, tree.radius);
    }
    for b in &game.city.buildings {
        if view.overlaps(&b.rect) {
            draw_building(b, game.cam);
        }
    }
    draw_signal_heads(game, view);
    if game.show_ai {
        draw_ai_overlay(game, view);
    }
}

fn draw_boardwalk(r: Rect) {
    draw_rectangle(r.x, r.y, r.w, r.h, PLANK);
    let s = SIDEWALK;
    let mut x = r.x + 4.0;
    while x < r.right() {
        draw_line(x, r.y, x, r.y + s, 1.0, PLANK_GAP);
        draw_line(x, r.bottom() - s, x, r.bottom(), 1.0, PLANK_GAP);
        x += 9.0;
    }
    let mut y = r.y + s + 4.0;
    while y < r.bottom() - s {
        draw_line(r.x, y, r.x + s, y, 1.0, PLANK_GAP);
        draw_line(r.right() - s, y, r.right(), y, 1.0, PLANK_GAP);
        y += 9.0;
    }
    draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, PLANK_GAP);
}

fn draw_ground(game: &Game, view: Rect) {
    for b in &game.city.blocks {
        if !view.overlaps(&b.rect) {
            continue;
        }
        let r = b.rect;
        draw_boardwalk(r);
        let inner = Rect::new(
            r.x + SIDEWALK,
            r.y + SIDEWALK,
            r.w - SIDEWALK * 2.0,
            r.h - SIDEWALK * 2.0,
        );
        match b.kind {
            BlockKind::Park => {
                draw_rectangle(inner.x, inner.y, inner.w, inner.h, GRASS);
                let c = inner.center();
                // Dirt trails.
                line(vec2(inner.x, c.y), vec2(inner.right(), c.y), 6.0, CLEARING);
                line(vec2(c.x, inner.y), vec2(c.x, inner.bottom()), 6.0, CLEARING);
                // Pond with a beaver lodge and a little dam.
                draw_ellipse(c.x, c.y, 46.0, 32.0, 0.0, WATER.darken(0.8));
                draw_ellipse(c.x, c.y, 42.0, 28.0, 0.0, WATER);
                draw_ellipse(
                    c.x - 14.0,
                    c.y - 8.0,
                    10.0,
                    3.0,
                    0.0,
                    Color::new(1.0, 1.0, 1.0, 0.15),
                );
                draw_lodge(c + vec2(10.0, 2.0), 15.0);
                for k in 0..7 {
                    let p = vec2(c.x - 30.0 + k as f32 * 9.0, c.y + 29.0);
                    rect_at(
                        p,
                        10.0,
                        4.0,
                        0.2 * (k as f32).sin(),
                        Color::new(0.42, 0.28, 0.16, 1.0),
                    );
                }
            }
            BlockKind::Lot => {
                draw_rectangle(inner.x, inner.y, inner.w, inner.h, CLEARING);
                let cols = ((inner.w - 30.0) / 34.0) as usize;
                for c in 0..=cols {
                    let x = inner.x + 15.0 + c as f32 * 34.0;
                    // Log parking bumpers.
                    draw_rectangle(
                        x - 2.0,
                        inner.y + 6.0,
                        4.0,
                        50.0,
                        Color::new(0.45, 0.3, 0.18, 1.0),
                    );
                    draw_rectangle(
                        x - 2.0,
                        inner.bottom() - 56.0,
                        4.0,
                        50.0,
                        Color::new(0.45, 0.3, 0.18, 1.0),
                    );
                }
            }
            BlockKind::Buildings => {
                draw_rectangle(inner.x, inner.y, inner.w, inner.h, YARD);
            }
        }
    }
}

fn draw_lodge(c: Vec2, r: f32) {
    draw_circle(c.x + 2.0, c.y + 3.0, r, Color::new(0.0, 0.0, 0.0, 0.3));
    draw_circle(c.x, c.y, r, Color::new(0.4, 0.27, 0.15, 1.0));
    for k in 0..14 {
        let a = k as f32 * 0.45;
        let d = vec2(a.cos(), a.sin());
        line(
            c + d * r * 0.2,
            c + d * r,
            1.5,
            Color::new(0.28, 0.18, 0.1, 1.0),
        );
    }
    draw_circle(c.x, c.y, r * 0.35, Color::new(0.5, 0.35, 0.2, 1.0));
}

fn draw_pine(p: Vec2, r: f32) {
    draw_circle(p.x + 4.0, p.y + 5.0, r, Color::new(0.0, 0.0, 0.0, 0.3));
    draw_poly(p.x, p.y, 8, r, 0.0, Color::new(0.08, 0.24, 0.12, 1.0));
    draw_poly(
        p.x,
        p.y,
        8,
        r * 0.72,
        22.0,
        Color::new(0.11, 0.32, 0.16, 1.0),
    );
    draw_poly(p.x, p.y, 8, r * 0.45, 0.0, Color::new(0.15, 0.4, 0.2, 1.0));
    draw_circle(p.x, p.y, r * 0.12, Color::new(0.35, 0.22, 0.12, 1.0));
}

fn draw_roads(view: Rect) {
    for i in 0..N_ROADS {
        let c = road_c(i);
        draw_rectangle(c - ROAD_HALF, 0.0, ROAD_W, WORLD, DIRT);
        draw_rectangle(0.0, c - ROAD_HALF, WORLD, ROAD_W, DIRT);
    }
    for i in 0..N_ROADS {
        let c = road_c(i);
        let mut bounds = vec![0.0];
        for k in 0..N_ROADS {
            bounds.push(road_c(k) - ROAD_HALF);
            bounds.push(road_c(k) + ROAD_HALF);
        }
        bounds.push(WORLD);
        for seg in bounds.chunks_exact(2) {
            let (a, b) = (seg[0], seg[1]);
            if c + ROAD_HALF >= view.x
                && c - ROAD_HALF <= view.right()
                && b >= view.y
                && a <= view.bottom()
            {
                dashed(vec2(c, a + 6.0), vec2(c, b - 6.0), SAWDUST);
                // Wheel ruts in each lane.
                for o in [-LANE, LANE] {
                    for w in [-6.0, 6.0] {
                        draw_line(c + o + w, a, c + o + w, b, 2.0, RUT);
                    }
                }
            }
            if c + ROAD_HALF >= view.y
                && c - ROAD_HALF <= view.bottom()
                && b >= view.x
                && a <= view.right()
            {
                dashed(vec2(a + 6.0, c), vec2(b - 6.0, c), SAWDUST);
                for o in [-LANE, LANE] {
                    for w in [-6.0, 6.0] {
                        draw_line(a, c + o + w, b, c + o + w, 2.0, RUT);
                    }
                }
            }
        }
    }
    // Plank crosswalks.
    for iy in 0..N_ROADS {
        for ix in 0..N_ROADS {
            let p = vec2(road_c(ix), road_c(iy));
            if !view.contains(p) {
                continue;
            }
            for k in 0..7 {
                let o = -ROAD_HALF + 6.0 + k as f32 * 10.0;
                let e = ROAD_HALF + 8.0;
                draw_rectangle(p.x + o, p.y - e - 3.0, 7.0, 10.0, CROSS_PLANK);
                draw_rectangle(p.x + o, p.y + e - 7.0, 7.0, 10.0, CROSS_PLANK);
                draw_rectangle(p.x - e - 3.0, p.y + o, 10.0, 7.0, CROSS_PLANK);
                draw_rectangle(p.x + e - 7.0, p.y + o, 10.0, 7.0, CROSS_PLANK);
            }
        }
    }
    // Hollow-log tunnels where traffic enters and leaves town.
    for i in 0..N_ROADS {
        let c = road_c(i);
        for (x, y, w, h) in [
            (c - ROAD_HALF - 8.0, -24.0, ROAD_W + 16.0, 40.0),
            (c - ROAD_HALF - 8.0, WORLD - 16.0, ROAD_W + 16.0, 40.0),
            (-24.0, c - ROAD_HALF - 8.0, 40.0, ROAD_W + 16.0),
            (WORLD - 16.0, c - ROAD_HALF - 8.0, 40.0, ROAD_W + 16.0),
        ] {
            draw_rectangle(x, y, w, h, Color::new(0.4, 0.26, 0.14, 1.0));
            draw_rectangle(
                x + 6.0,
                y + 6.0,
                w - 12.0,
                h - 12.0,
                Color::new(0.05, 0.03, 0.02, 1.0),
            );
            draw_rectangle_lines(x, y, w, h, 3.0, END_GRAIN);
        }
    }
}

fn dashed(a: Vec2, b: Vec2, color: Color) {
    let len = (b - a).length();
    if len <= 0.0 {
        return;
    }
    let d = (b - a) / len;
    let mut t = 0.0;
    while t < len {
        let e = (t + 14.0).min(len);
        line(a + d * t, a + d * e, 2.0, color);
        t += 26.0;
    }
}

/// Stop-line midpoint of an approach's inbound lane.
fn approach_lane(center: Vec2, dir: Dir) -> Vec2 {
    let stop_along =
        (if dir.vertical() { center.y } else { center.x }) * dir.sign() - ROAD_HALF - 3.0;
    let road = if dir.vertical() { center.x } else { center.y };
    dir.compose(stop_along, dir.lane_lateral(road))
}

fn draw_signal_glow(game: &Game, view: Rect) {
    for (id, j) in game.lights.junctions.iter().enumerate() {
        let c = junction_pos(id);
        if !view.contains(c) {
            continue;
        }
        for d in Dir::ALL {
            let col = signal_color(j.signal(d.vertical()));
            let p = approach_lane(c, d);
            let back = -d.vec();
            let side = vec2(-back.y, back.x) * (LANE - 1.0);
            for k in 0..4 {
                let q = p + back * (k as f32 * 9.0);
                let a = 0.16 - k as f32 * 0.035;
                line(q - side, q + side, 9.0, col.with_alpha(a));
            }
            line(p - side, p + side, 3.5, col.with_alpha(0.9));
        }
    }
}

fn draw_signal_heads(game: &Game, view: Rect) {
    let o = ROAD_HALF + 7.0;
    for (id, j) in game.lights.junctions.iter().enumerate() {
        let c = junction_pos(id);
        if !view.contains(c) {
            continue;
        }
        let hacked = j.hack.is_some();
        for (d, off) in [
            (Dir::S, vec2(-o, -o)),
            (Dir::N, vec2(o, o)),
            (Dir::E, vec2(-o, o)),
            (Dir::W, vec2(o, -o)),
        ] {
            let p = c + off;
            let col = signal_color(j.signal(d.vertical()));
            // Wooden post with a lantern.
            draw_rectangle(
                p.x - 7.0,
                p.y - 7.0,
                14.0,
                14.0,
                Color::new(0.33, 0.21, 0.12, 1.0),
            );
            draw_rectangle_lines(p.x - 7.0, p.y - 7.0, 14.0, 14.0, 1.5, OUTLINE);
            draw_circle(p.x, p.y, 12.0, col.with_alpha(0.2));
            draw_circle(p.x, p.y, 4.5, col);
            if hacked {
                draw_rectangle_lines(p.x - 8.0, p.y - 8.0, 16.0, 16.0, 1.5, NEON_GREEN);
            }
        }
        if hacked {
            let pulse = (game.time * 8.0).sin() * 0.5 + 0.5;
            draw_circle_lines(
                c.x,
                c.y,
                ROAD_HALF + 14.0 + pulse * 6.0,
                2.0,
                NEON_GREEN.with_alpha(0.7),
            );
        }
    }
}

fn draw_ai_overlay(game: &Game, view: Rect) {
    for (id, j) in game.lights.junctions.iter().enumerate() {
        let c = junction_pos(id);
        if !view.contains(c) {
            continue;
        }
        let h_ns = (j.queues[0] + j.queues[1]) as f32 * 9.0;
        let h_ew = (j.queues[2] + j.queues[3]) as f32 * 9.0;
        draw_rectangle(
            c.x - 4.0,
            c.y - h_ns * 0.5,
            8.0,
            h_ns,
            NEON_CYAN.with_alpha(0.7),
        );
        draw_rectangle(
            c.x - h_ew * 0.5,
            c.y - 4.0,
            h_ew,
            8.0,
            NEON_PINK.with_alpha(0.7),
        );
        draw_circle_lines(c.x, c.y, ROAD_HALF - 4.0, 1.5, NEON_CYAN.with_alpha(0.5));
    }
}

fn draw_markers(game: &Game) {
    let t = game.time;
    for p in game.pickups.iter().map(|p| p.pos) {
        let bob = (t * 4.0 + p.x).sin() * 2.0;
        draw_circle(p.x, p.y, 14.0, NEON_YELLOW.with_alpha(0.15));
        draw_circle(p.x, p.y + bob, 7.5, Color::new(0.75, 0.55, 0.1, 1.0));
        draw_circle(p.x, p.y + bob, 6.0, Color::new(1.0, 0.8, 0.2, 1.0));
        draw_text(
            "$",
            p.x - 4.0,
            p.y + bob + 5.0,
            18.0,
            Color::new(0.45, 0.28, 0.02, 1.0),
        );
    }
    let (pos, col) = match game.job {
        Job::Offer { at } => (at, NEON_YELLOW),
        Job::Active { to, .. } => (to, NEON_PINK),
    };
    let pulse = (t * 5.0).sin() * 0.5 + 0.5;
    draw_circle(pos.x, pos.y, 34.0, col.with_alpha(0.12 + pulse * 0.08));
    draw_circle_lines(pos.x, pos.y, 26.0 + pulse * 8.0, 3.0, col);
    draw_poly(pos.x, pos.y - 46.0 - pulse * 6.0, 3, 9.0, 90.0, col);
}

fn draw_headlights(v: &Vehicle, time: f32) {
    if v.wrecked || matches!(v.ctrl, Ctrl::Idle) {
        return;
    }
    let s = v.model.spec();
    let f = v.forward();
    let r = v.right();
    let front = v.pos + f * s.len * 0.5;
    let len = if matches!(v.ctrl, Ctrl::Player) {
        140.0
    } else {
        75.0
    };
    for side in [-1.0, 1.0] {
        let base = front + r * side * s.wid * 0.25;
        let tip = base + f * len;
        let spread = r * len * 0.32;
        draw_triangle(
            base,
            tip + spread,
            tip - spread,
            Color::new(1.0, 0.85, 0.5, 0.04),
        );
    }
    if v.is_cop() && matches!(v.ctrl, Ctrl::Cop(_)) {
        let blink = (time * 10.0).sin() > 0.0;
        let col = if blink {
            Color::new(1.0, 0.1, 0.2, 0.12)
        } else {
            Color::new(0.2, 0.4, 1.0, 0.12)
        };
        draw_circle(v.pos.x, v.pos.y, 70.0, col);
    }
}

/// One log lying along the car's heading: bark body, bark grooves, end-grain caps.
fn draw_log(center: Vec2, len: f32, thick: f32, angle: f32, bark: Color, birch: bool) {
    let f = vec2(angle.cos(), angle.sin());
    let r = vec2(-f.y, f.x);
    rect_at(center, len - thick * 0.3, thick, angle, bark);
    let deg = angle.to_degrees();
    let groove = if birch {
        Color::new(0.1, 0.1, 0.1, 0.85)
    } else {
        bark.darken(0.68)
    };
    if birch {
        for k in 0..5 {
            let along = -0.35 + k as f32 * 0.17;
            let lat = if k % 2 == 0 { -0.18 } else { 0.2 };
            rect_at(
                center + f * len * along + r * thick * lat,
                len * 0.08,
                thick * 0.22,
                angle,
                groove,
            );
        }
    } else {
        for lat in [-0.28, 0.0, 0.28] {
            let o = r * thick * lat;
            line(
                center - f * len * 0.38 + o,
                center + f * len * 0.38 + o,
                1.2,
                groove,
            );
        }
    }
    for end in [-1.0, 1.0] {
        let c = center + f * end * (len * 0.5 - thick * 0.12);
        draw_ellipse(c.x, c.y, thick * 0.22, thick * 0.5, deg, bark.darken(0.6));
        draw_ellipse(c.x, c.y, thick * 0.17, thick * 0.42, deg, END_GRAIN);
        draw_ellipse(
            c.x,
            c.y,
            thick * 0.08,
            thick * 0.2,
            deg,
            END_GRAIN.darken(0.8),
        );
    }
}

fn draw_beaver_head(c: Vec2, angle: f32, fur: Color, scale: f32, hat: Option<Color>) {
    let f = vec2(angle.cos(), angle.sin());
    let r = vec2(-f.y, f.x);
    for side in [-1.0, 1.0] {
        let ear = c - f * 1.2 * scale + r * side * 2.8 * scale;
        draw_circle(ear.x, ear.y, 1.3 * scale, fur.darken(0.6));
    }
    draw_circle(c.x, c.y, 3.4 * scale, fur);
    let snout = c + f * 2.6 * scale;
    draw_circle(snout.x, snout.y, 1.8 * scale, fur.darken(1.25));
    let nose = c + f * 3.6 * scale;
    draw_circle(
        nose.x,
        nose.y,
        0.9 * scale,
        Color::new(0.08, 0.05, 0.04, 1.0),
    );
    rect_at(
        c + f * 4.3 * scale,
        1.4 * scale,
        2.2 * scale,
        angle,
        Color::new(1.0, 0.98, 0.9, 1.0),
    );
    if let Some(h) = hat {
        draw_circle(c.x, c.y, 3.6 * scale, h.darken(0.8));
        draw_circle(c.x - f.x * 0.4, c.y - f.y * 0.4, 2.9 * scale, h);
    }
}

fn draw_vehicle(v: &Vehicle, time: f32) {
    let s = v.model.spec();
    let f = v.forward();
    let r = v.right();
    let a = v.angle;
    let (len, wid) = (s.len, s.wid);
    let char_ = Color::new(0.1, 0.08, 0.07, 1.0);

    // Shadow.
    rect_at(
        v.pos + vec2(3.0, 4.0),
        len,
        wid + 4.0,
        a,
        Color::new(0.0, 0.0, 0.0, 0.35),
    );

    // Stone wheels poking out on both sides.
    for along in [-0.32, 0.32] {
        for side in [-1.0, 1.0] {
            let w = v.pos + f * len * along + r * side * wid * 0.5;
            draw_circle(w.x, w.y, wid * 0.3, STONE.darken(0.6));
            draw_circle(w.x, w.y, wid * 0.25, if v.wrecked { char_ } else { STONE });
            draw_circle(
                w.x - 1.0,
                w.y - 1.0,
                wid * 0.09,
                Color::new(0.75, 0.75, 0.72, 1.0),
            );
        }
    }

    let bark = if v.wrecked { char_ } else { v.color };
    match v.model {
        Model::Van => {
            // Three-log raft lashed with rope.
            for lat in [-0.34, 0.0, 0.34] {
                draw_log(v.pos + r * wid * lat, len, wid * 0.36, a, bark, false);
            }
            for along in [-0.28, 0.25] {
                let p = v.pos + f * len * along;
                line(
                    p - r * wid * 0.52,
                    p + r * wid * 0.52,
                    2.0,
                    Color::new(0.85, 0.78, 0.55, 1.0),
                );
            }
        }
        Model::Sports if !v.wrecked => {
            draw_log(
                v.pos,
                len,
                wid * 0.82,
                a,
                Color::new(0.93, 0.91, 0.86, 1.0),
                true,
            );
            rect_at(v.pos, len * 0.8, 2.5, a, v.color);
            // Leaf spoiler.
            let back = v.pos - f * len * 0.5;
            draw_triangle(
                back + r * wid * 0.45,
                back - r * wid * 0.45,
                back - f * 6.0,
                Color::new(0.3, 0.7, 0.25, 1.0),
            );
        }
        _ => draw_log(v.pos, len, wid * 0.82, a, bark, false),
    }

    if !v.wrecked {
        match v.model {
            Model::Taxi => {
                rect_at(v.pos + f * len * 0.18, 5.0, wid * 0.84, a, v.color);
                let sign = v.pos - f * len * 0.3;
                rect_at(sign, 5.0, 9.0, a, Color::new(1.0, 0.95, 0.75, 1.0));
                rect_at(sign, 2.0, 9.0, a, Color::new(0.1, 0.1, 0.1, 1.0));
            }
            Model::Police => {
                rect_at(
                    v.pos + f * len * 0.25,
                    4.0,
                    wid * 0.84,
                    a,
                    Color::new(0.95, 0.95, 0.92, 1.0),
                );
                let active = matches!(v.ctrl, Ctrl::Cop(_));
                let blink = (time * 10.0).sin() > 0.0;
                let (lc, rc) = if active && blink {
                    (
                        Color::new(1.0, 0.1, 0.2, 1.0),
                        Color::new(0.15, 0.2, 0.5, 1.0),
                    )
                } else if active {
                    (
                        Color::new(0.5, 0.1, 0.15, 1.0),
                        Color::new(0.2, 0.45, 1.0, 1.0),
                    )
                } else {
                    (
                        Color::new(0.4, 0.1, 0.1, 1.0),
                        Color::new(0.1, 0.15, 0.4, 1.0),
                    )
                };
                let bar = v.pos - f * len * 0.32;
                rect_at(bar - r * 4.0, 4.0, 7.0, a, lc);
                rect_at(bar + r * 4.0, 4.0, 7.0, a, rc);
                if active {
                    let g = if blink { bar - r * 4.0 } else { bar + r * 4.0 };
                    let gc = if blink {
                        Color::new(1.0, 0.1, 0.2, 0.3)
                    } else {
                        Color::new(0.2, 0.45, 1.0, 0.3)
                    };
                    draw_circle(g.x, g.y, 16.0, gc);
                }
            }
            _ => {}
        }

        // Carved-out seat with a beaver at the wheel (or empty when parked / abandoned).
        let seat = v.pos - f * len * 0.04;
        let occupied = v.driver || matches!(v.ctrl, Ctrl::Player | Ctrl::Lane(_) | Ctrl::Cop(_));
        let hollow = if occupied { 0.16 } else { 0.11 };
        draw_ellipse(
            seat.x,
            seat.y,
            len * hollow,
            wid * 0.24,
            a.to_degrees(),
            bark.darken(0.55),
        );
        if occupied {
            let hat = match v.ctrl {
                Ctrl::Player => Some(Color::new(1.0, 0.8, 0.1, 1.0)),
                Ctrl::Cop(_) => Some(Color::new(0.2, 0.32, 0.22, 1.0)),
                _ if v.is_cop() => Some(Color::new(0.2, 0.32, 0.22, 1.0)),
                _ => None,
            };
            draw_beaver_head(seat, a, Color::new(0.5, 0.32, 0.18, 1.0), 1.0, hat);
        }

        // Lanterns and brake lights on the end grain.
        let front = v.pos + f * (len * 0.5 - 2.0);
        let back = v.pos - f * (len * 0.5 - 2.0);
        for side in [-1.0, 1.0] {
            let h = front + r * side * wid * 0.22;
            draw_circle(h.x, h.y, 2.0, Color::new(1.0, 0.92, 0.6, 1.0));
            let t = back + r * side * wid * 0.22;
            let braking = v.brake_light && occupied;
            let tail = if braking { 1.0 } else { 0.5 };
            draw_circle(t.x, t.y, 1.8, Color::new(tail, 0.08, 0.05, 1.0));
            if braking {
                draw_circle(t.x, t.y, 5.5, Color::new(1.0, 0.1, 0.05, 0.25));
            }
        }
    }
    if matches!(v.ctrl, Ctrl::Player) {
        let pulse = (time * 4.0).sin() * 0.3 + 0.6;
        draw_circle_lines(
            v.pos.x,
            v.pos.y,
            len * 0.66,
            1.5,
            NEON_YELLOW.with_alpha(pulse * 0.5),
        );
    }
    if v.honk > 0.0 {
        draw_text("!", v.pos.x - 3.0, v.pos.y - len * 0.6, 22.0, NEON_YELLOW);
    }
}

// ------------------------------------------------------------------ beavers

struct BeaverLook {
    fur: Color,
    vest: Color,
    hat: Option<Color>,
}

/// Size multiplier for walking beavers (they read better a bit larger than life).
const BEAVER_SCALE: f32 = 1.35;

fn draw_beaver(pos: Vec2, angle: f32, look: &BeaverLook, step: f32, down: bool) {
    let k = BEAVER_SCALE;
    let f = vec2(angle.cos(), angle.sin());
    let r = vec2(-f.y, f.x);
    draw_ellipse(
        pos.x + 2.0,
        pos.y + 3.0,
        7.0 * k,
        6.0 * k,
        angle.to_degrees(),
        Color::new(0.0, 0.0, 0.0, 0.3),
    );

    // Flat paddle tail with a little wag.
    let wag = if down { 0.0 } else { step.sin() * 0.25 };
    let ta = angle + wag;
    let tf = vec2(ta.cos(), ta.sin());
    let tail = pos - tf * 9.0 * k;
    rect_at(tail, 7.5 * k, 6.5 * k, ta, Color::new(0.2, 0.15, 0.12, 1.0));
    let tr = vec2(-tf.y, tf.x);
    line(
        tail - tr * 3.0 * k,
        tail + tr * 3.0 * k,
        0.8,
        Color::new(0.35, 0.28, 0.22, 1.0),
    );
    line(
        tail - tf * 3.0 * k,
        tail + tf * 3.0 * k,
        0.8,
        Color::new(0.35, 0.28, 0.22, 1.0),
    );

    if !down {
        let swing = step.sin() * 2.5 * k;
        for (side, sw) in [(-1.0, swing), (1.0, -swing)] {
            let foot = pos + r * side * 4.0 * k + f * sw;
            draw_circle(foot.x, foot.y, 1.8 * k, Color::new(0.15, 0.1, 0.08, 1.0));
        }
    }
    let deg = angle.to_degrees();
    draw_ellipse(pos.x, pos.y, 6.5 * k, 5.0 * k, deg, look.fur);
    draw_ellipse(pos.x, pos.y, 3.0 * k, 5.0 * k, deg, look.vest);
    let belly = look.fur.darken(1.25);
    if down {
        // Belly up, little feet in the air.
        draw_ellipse(pos.x, pos.y, 4.0 * k, 3.0 * k, deg, belly);
        for side in [-1.0, 1.0] {
            let foot = pos + r * side * 4.5 * k + f * 2.0 * k;
            draw_circle(foot.x, foot.y, 1.6 * k, Color::new(0.15, 0.1, 0.08, 1.0));
        }
    }
    draw_beaver_head(pos + f * 6.0 * k, angle, look.fur, k, look.hat);
}

fn draw_ped(p: &Ped) {
    let look = BeaverLook {
        fur: p.fur,
        vest: p.shirt,
        hat: None,
    };
    draw_beaver(
        p.pos,
        p.angle,
        &look,
        p.step,
        matches!(p.state, PedState::Down(_)),
    );
}

fn draw_player(game: &Game) {
    let p = game.player.pos;
    draw_circle(p.x, p.y, 16.0, NEON_YELLOW.with_alpha(0.16));
    let look = BeaverLook {
        fur: Color::new(0.52, 0.33, 0.18, 1.0),
        vest: NEON_PINK,
        hat: Some(Color::new(1.0, 0.8, 0.1, 1.0)),
    };
    draw_beaver(
        p,
        game.player.angle,
        &look,
        game.player.step,
        game.downed.is_some(),
    );
    let pulse = (game.time * 5.0).sin() * 2.0;
    draw_poly(p.x, p.y - 22.0 - pulse, 3, 5.0, 90.0, NEON_YELLOW);
}

fn draw_building(b: &Building, cam: Vec2) {
    let r = b.rect;
    let off = (r.center() - cam) * 0.09 * b.height;
    let base = [
        vec2(r.x, r.y),
        vec2(r.right(), r.y),
        vec2(r.right(), r.bottom()),
        vec2(r.x, r.bottom()),
    ];
    let roof: Vec<Vec2> = base.iter().map(|p| *p + off).collect();
    for k in 0..4 {
        let (a, bb) = (base[k], base[(k + 1) % 4]);
        let (ra, rb) = (roof[k], roof[(k + 1) % 4]);
        // Only walls facing the camera are visible (outward normal of a clockwise edge).
        let edge = bb - a;
        let normal = vec2(edge.y, -edge.x);
        if normal.dot(-off) <= 0.0 {
            continue;
        }
        let shade = if k % 2 == 0 { 0.82 } else { 1.0 };
        let c = b.wall.darken(shade);
        draw_triangle(a, bb, rb, c);
        draw_triangle(a, rb, ra, c);
        // Stacked logs.
        for t in [0.2, 0.4, 0.6, 0.8] {
            line(a.lerp(ra, t), bb.lerp(rb, t), 1.2, c.darken(0.65));
        }
        // Warm windows.
        let n = ((bb - a).length() / 26.0) as usize;
        for w in 1..n {
            let t = w as f32 / n as f32;
            let lit = !(w * 7 + k * 13 + r.x as usize).is_multiple_of(3);
            if lit {
                let lo = a.lerp(bb, t).lerp(ra.lerp(rb, t), 0.35);
                let hi = a.lerp(bb, t).lerp(ra.lerp(rb, t), 0.65);
                line(lo, hi, 3.0, Color::new(1.0, 0.8, 0.45, 0.6));
            }
        }
    }

    // Gabled shingle roof with eaves overhang.
    let eave = 3.0;
    let rr = Rect::new(
        r.x + off.x - eave,
        r.y + off.y - eave,
        r.w + eave * 2.0,
        r.h + eave * 2.0,
    );
    let horizontal = rr.w >= rr.h;
    let lit = b.roof;
    let dark = b.roof.darken(0.75);
    if horizontal {
        let mid = rr.y + rr.h * 0.5;
        draw_rectangle(rr.x, rr.y, rr.w, rr.h * 0.5, lit);
        draw_rectangle(rr.x, mid, rr.w, rr.h * 0.5, dark);
        let mut y = rr.y + 6.0;
        while y < rr.bottom() - 2.0 {
            draw_line(rr.x + 1.0, y, rr.right() - 1.0, y, 1.0, b.roof.darken(0.6));
            y += 7.0;
        }
        draw_line(rr.x, mid, rr.right(), mid, 3.5, b.roof.darken(0.5));
    } else {
        let mid = rr.x + rr.w * 0.5;
        draw_rectangle(rr.x, rr.y, rr.w * 0.5, rr.h, lit);
        draw_rectangle(mid, rr.y, rr.w * 0.5, rr.h, dark);
        let mut x = rr.x + 6.0;
        while x < rr.right() - 2.0 {
            draw_line(x, rr.y + 1.0, x, rr.bottom() - 1.0, 1.0, b.roof.darken(0.6));
            x += 7.0;
        }
        draw_line(mid, rr.y, mid, rr.bottom(), 3.5, b.roof.darken(0.5));
    }
    draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 2.0, OUTLINE);

    // Stone chimney.
    for d in &b.details {
        let x = r.x + off.x + d.x;
        let y = r.y + off.y + d.y;
        draw_rectangle(x + 2.0, y + 3.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 0.3));
        draw_rectangle(x, y, d.w, d.h, STONE);
        draw_rectangle_lines(x, y, d.w, d.h, 1.5, STONE.darken(0.6));
        draw_rectangle(
            x + d.w * 0.25,
            y + d.h * 0.25,
            d.w * 0.5,
            d.h * 0.5,
            Color::new(0.08, 0.07, 0.06, 1.0),
        );
    }

    let c = rr.center();
    if b.sign {
        // Carved wooden shop sign across the ridge.
        let w = (rr.w * 0.4).min(56.0);
        draw_rectangle(
            c.x - w * 0.5 + 2.0,
            c.y - 6.0 + 2.0,
            w,
            12.0,
            Color::new(0.0, 0.0, 0.0, 0.3),
        );
        draw_rectangle(
            c.x - w * 0.5,
            c.y - 6.0,
            w,
            12.0,
            Color::new(0.78, 0.62, 0.4, 1.0),
        );
        draw_rectangle_lines(c.x - w * 0.5, c.y - 6.0, w, 12.0, 1.5, OUTLINE);
        draw_circle(c.x, c.y, 3.0, Color::new(0.45, 0.28, 0.12, 1.0));
    }
    if b.sponsor {
        draw_sponsor_board(c, rr.w);
    }
}

/// Rooftop billboard for the event sponsor. Uses `assets/sponsor_logo.png` when present,
/// otherwise a plain wordmark.
fn draw_sponsor_board(c: Vec2, roof_w: f32) {
    let w = (roof_w * 0.82).min(170.0);
    let h = (w * 0.24).max(24.0);
    let x = c.x - w * 0.5;
    let y = c.y - h * 0.5;
    // Legs + drop shadow.
    for lx in [x + w * 0.2, x + w * 0.8] {
        draw_rectangle(
            lx - 2.0,
            y + h - 2.0,
            4.0,
            8.0,
            Color::new(0.25, 0.16, 0.09, 1.0),
        );
    }
    draw_rectangle(x + 4.0, y + 5.0, w, h, Color::new(0.0, 0.0, 0.0, 0.35));
    draw_rectangle(
        x - 2.0,
        y - 2.0,
        w + 4.0,
        h + 4.0,
        Color::new(0.3, 0.2, 0.11, 1.0),
    );
    draw_rectangle(x, y, w, h, BOARD);
    draw_rectangle(x, y, w, 3.0, CLAY);

    let drawn = SPONSOR_LOGO.with(|l| {
        let logo = l.borrow();
        let Some(tex) = logo.as_ref() else {
            return false;
        };
        let (tw, th) = (tex.width(), tex.height());
        let scale = ((w - 12.0) / tw).min((h - 10.0) / th);
        let size = vec2(tw, th) * scale;
        draw_texture_ex(
            tex,
            c.x - size.x * 0.5,
            c.y - size.y * 0.5 + 1.5,
            WHITE,
            DrawTextureParams {
                dest_size: Some(size),
                ..Default::default()
            },
        );
        true
    });
    if !drawn {
        let text = "ANTHROPIC";
        let base = 64u16;
        let m = measure_text(text, None, base, 1.0);
        let scale = ((w - 16.0) / m.width).min((h - 10.0) / m.height.max(1.0));
        let tw = m.width * scale;
        draw_text_ex(
            text,
            c.x - tw * 0.5,
            c.y + m.offset_y * scale * 0.5 + 1.5,
            TextParams {
                font_size: base,
                font_scale: scale,
                color: INK,
                ..Default::default()
            },
        );
    }
}
