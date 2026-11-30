//! World rendering (camera space): roads, signals, traffic, buildings, effects.

use macroquad::prelude::*;

use crate::city::{BlockKind, Building, Dir, LANE, N_ROADS, ROAD_HALF, ROAD_W, WORLD, junction_pos, road_c};
use crate::lights::Signal;
use crate::peds::{Ped, PedState};
use crate::vehicle::{Ctrl, Model, Vehicle};
use crate::world::{Game, Job, NEON_CYAN, NEON_GREEN, NEON_PINK, NEON_YELLOW};

const BG: Color = Color::new(0.035, 0.04, 0.06, 1.0);
const ASPHALT: Color = Color::new(0.09, 0.095, 0.12, 1.0);
const SIDEWALK_C: Color = Color::new(0.17, 0.17, 0.21, 1.0);
const CURB: Color = Color::new(0.26, 0.26, 0.31, 1.0);
const MARK: Color = Color::new(0.75, 0.75, 0.8, 0.55);
const CENTER: Color = Color::new(0.95, 0.75, 0.25, 0.7);
const GRASS: Color = Color::new(0.06, 0.16, 0.1, 1.0);
const LOT: Color = Color::new(0.11, 0.115, 0.14, 1.0);

const SIG_GREEN: Color = Color::new(0.2, 1.0, 0.45, 1.0);
const SIG_YELLOW: Color = Color::new(1.0, 0.8, 0.15, 1.0);
const SIG_RED: Color = Color::new(1.0, 0.18, 0.2, 1.0);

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
        zoom: vec2(2.0 * game.zoom / virtual_size().x, 2.0 * game.zoom / virtual_size().y),
        ..Default::default()
    }
}

/// World rect currently visible (with margin).
fn view(game: &Game) -> Rect {
    let half = virtual_size() * 0.5 / game.zoom + vec2(80.0, 80.0);
    Rect::new(game.cam.x - half.x, game.cam.y - half.y, half.x * 2.0, half.y * 2.0)
}

pub fn signal_color(s: Signal) -> Color {
    match s {
        Signal::Green => SIG_GREEN,
        Signal::Yellow => SIG_YELLOW,
        Signal::Red => SIG_RED,
    }
}

fn with_alpha(c: Color, a: f32) -> Color {
    Color::new(c.r, c.g, c.b, a)
}

pub fn draw_world(game: &Game) {
    clear_background(BG);
    let cam = camera(game);
    set_camera(&cam);
    let view = view(game);

    draw_ground(game, view);
    draw_roads(view);
    for (p, r, c) in &game.fx.decals {
        draw_circle(p.x, p.y, *r, *c);
    }
    for s in &game.fx.skids {
        draw_line(s.a.x, s.a.y, s.b.x, s.b.y, 3.0, Color::new(0.0, 0.0, 0.0, 0.45 * s.life));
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
            draw_circle(p.pos.x, p.pos.y, p.size * 2.2, with_alpha(p.color, 0.18 * a));
        }
        draw_circle(p.pos.x, p.pos.y, p.size.max(0.5), with_alpha(p.color, p.color.a * a));
    }
    for (p, r) in &game.city.trees {
        if view.contains(*p) {
            draw_circle(p.x + 4.0, p.y + 5.0, *r, Color::new(0.0, 0.0, 0.0, 0.35));
            draw_circle(p.x, p.y, *r, Color::new(0.08, 0.3, 0.16, 1.0));
            draw_circle(p.x - r * 0.25, p.y - r * 0.25, r * 0.55, Color::new(0.12, 0.42, 0.22, 1.0));
        }
    }
    for b in &game.city.buildings {
        if view.overlaps(&b.rect) {
            draw_building(b, game.cam, game.time);
        }
    }
    draw_signal_heads(game, view);
    if game.show_ai {
        draw_ai_overlay(game, view);
    }
}

fn draw_ground(game: &Game, view: Rect) {
    for b in &game.city.blocks {
        if !view.overlaps(&b.rect) {
            continue;
        }
        let r = b.rect;
        draw_rectangle(r.x, r.y, r.w, r.h, SIDEWALK_C);
        draw_rectangle_lines(r.x, r.y, r.w, r.h, 2.0, CURB);
        let inner = Rect::new(r.x + 16.0, r.y + 16.0, r.w - 32.0, r.h - 32.0);
        match b.kind {
            BlockKind::Park => {
                draw_rectangle(inner.x, inner.y, inner.w, inner.h, GRASS);
                let c = inner.center();
                draw_line(inner.x, c.y, inner.right(), c.y, 6.0, Color::new(0.2, 0.2, 0.22, 1.0));
                draw_line(c.x, inner.y, c.x, inner.bottom(), 6.0, Color::new(0.2, 0.2, 0.22, 1.0));
                draw_circle(c.x, c.y, 22.0, Color::new(0.08, 0.25, 0.4, 1.0));
                draw_circle_lines(c.x, c.y, 22.0, 2.0, NEON_CYAN);
            }
            BlockKind::Lot => {
                draw_rectangle(inner.x, inner.y, inner.w, inner.h, LOT);
                let cols = ((inner.w - 30.0) / 34.0) as usize;
                for c in 0..=cols {
                    let x = inner.x + 15.0 + c as f32 * 34.0;
                    draw_line(x, inner.y + 6.0, x, inner.y + 60.0, 1.5, MARK);
                    draw_line(x, inner.bottom() - 60.0, x, inner.bottom() - 6.0, 1.5, MARK);
                }
            }
            BlockKind::Buildings => {
                draw_rectangle(inner.x, inner.y, inner.w, inner.h, Color::new(0.06, 0.06, 0.08, 1.0));
            }
        }
    }
}

fn draw_roads(view: Rect) {
    for i in 0..N_ROADS {
        let c = road_c(i);
        draw_rectangle(c - ROAD_HALF, 0.0, ROAD_W, WORLD, ASPHALT);
        draw_rectangle(0.0, c - ROAD_HALF, WORLD, ROAD_W, ASPHALT);
    }
    for i in 0..N_ROADS {
        let c = road_c(i);
        // Segments between junctions.
        let mut bounds = vec![0.0];
        for k in 0..N_ROADS {
            bounds.push(road_c(k) - ROAD_HALF);
            bounds.push(road_c(k) + ROAD_HALF);
        }
        bounds.push(WORLD);
        for seg in bounds.chunks_exact(2) {
            let (a, b) = (seg[0], seg[1]);
            if c + ROAD_HALF >= view.x && c - ROAD_HALF <= view.right() && b >= view.y && a <= view.bottom() {
                dashed(vec2(c, a + 6.0), vec2(c, b - 6.0), CENTER);
                draw_line(c - ROAD_HALF + 2.0, a, c - ROAD_HALF + 2.0, b, 1.5, MARK);
                draw_line(c + ROAD_HALF - 2.0, a, c + ROAD_HALF - 2.0, b, 1.5, MARK);
            }
            if c + ROAD_HALF >= view.y && c - ROAD_HALF <= view.bottom() && b >= view.x && a <= view.right() {
                dashed(vec2(a + 6.0, c), vec2(b - 6.0, c), CENTER);
                draw_line(a, c - ROAD_HALF + 2.0, b, c - ROAD_HALF + 2.0, 1.5, MARK);
                draw_line(a, c + ROAD_HALF - 2.0, b, c + ROAD_HALF - 2.0, 1.5, MARK);
            }
        }
    }
    // Crosswalks and stop lines.
    for iy in 0..N_ROADS {
        for ix in 0..N_ROADS {
            let p = vec2(road_c(ix), road_c(iy));
            if !view.contains(p) {
                continue;
            }
            for k in 0..7 {
                let o = -ROAD_HALF + 6.0 + k as f32 * 10.0;
                let e = ROAD_HALF + 8.0;
                draw_rectangle(p.x + o, p.y - e - 3.0, 6.0, 10.0, MARK);
                draw_rectangle(p.x + o, p.y + e - 7.0, 6.0, 10.0, MARK);
                draw_rectangle(p.x - e - 3.0, p.y + o, 10.0, 6.0, MARK);
                draw_rectangle(p.x + e - 7.0, p.y + o, 10.0, 6.0, MARK);
            }
        }
    }
    // Tunnels at the city edge where traffic enters and leaves.
    for i in 0..N_ROADS {
        let c = road_c(i);
        for (x, y, w, h) in [
            (c - ROAD_HALF - 6.0, -20.0, ROAD_W + 12.0, 34.0),
            (c - ROAD_HALF - 6.0, WORLD - 14.0, ROAD_W + 12.0, 34.0),
            (-20.0, c - ROAD_HALF - 6.0, 34.0, ROAD_W + 12.0),
            (WORLD - 14.0, c - ROAD_HALF - 6.0, 34.0, ROAD_W + 12.0),
        ] {
            draw_rectangle(x, y, w, h, Color::new(0.0, 0.0, 0.0, 0.9));
            draw_rectangle_lines(x, y, w, h, 2.0, with_alpha(NEON_PINK, 0.6));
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
        let p = a + d * t;
        let q = a + d * e;
        draw_line(p.x, p.y, q.x, q.y, 2.0, color);
        t += 26.0;
    }
}

/// Inbound lane of an approach: (stop-line midpoint, direction of travel).
fn approach_lane(center: Vec2, dir: Dir) -> Vec2 {
    let stop_along = (if dir.vertical() { center.y } else { center.x }) * dir.sign() - ROAD_HALF - 3.0;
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
            // Soft glow on the asphalt behind the stop line.
            for k in 0..4 {
                let t = k as f32 * 9.0;
                let q = p + back * t;
                let a = 0.16 - k as f32 * 0.035;
                let (s0, s1) = (q - side, q + side);
                draw_line(s0.x, s0.y, s1.x, s1.y, 9.0, with_alpha(col, a));
            }
            let (s0, s1) = (p - side, p + side);
            draw_line(s0.x, s0.y, s1.x, s1.y, 3.5, with_alpha(col, 0.9));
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
            draw_rectangle(p.x - 6.0, p.y - 6.0, 12.0, 12.0, Color::new(0.02, 0.02, 0.03, 1.0));
            draw_circle(p.x, p.y, 11.0, with_alpha(col, 0.18));
            draw_circle(p.x, p.y, 4.0, col);
            if hacked {
                draw_rectangle_lines(p.x - 7.0, p.y - 7.0, 14.0, 14.0, 1.5, NEON_GREEN);
            }
        }
        if hacked {
            let pulse = (game.time * 8.0).sin() * 0.5 + 0.5;
            draw_circle_lines(c.x, c.y, ROAD_HALF + 14.0 + pulse * 6.0, 2.0, with_alpha(NEON_GREEN, 0.7));
        }
    }
}

fn draw_ai_overlay(game: &Game, view: Rect) {
    for (id, j) in game.lights.junctions.iter().enumerate() {
        let c = junction_pos(id);
        if !view.contains(c) {
            continue;
        }
        let ns = j.queues[0] + j.queues[1];
        let ew = j.queues[2] + j.queues[3];
        // Bars proportional to the queue pressure each axis reports to the policy.
        let h_ns = ns as f32 * 9.0;
        let h_ew = ew as f32 * 9.0;
        draw_rectangle(c.x - 4.0, c.y - h_ns * 0.5, 8.0, h_ns, with_alpha(NEON_CYAN, 0.7));
        draw_rectangle(c.x - h_ew * 0.5, c.y - 4.0, h_ew, 8.0, with_alpha(NEON_PINK, 0.7));
        draw_circle_lines(c.x, c.y, ROAD_HALF - 4.0, 1.5, with_alpha(NEON_CYAN, 0.5));
    }
}

fn draw_markers(game: &Game) {
    let t = game.time;
    for (p, _) in &game.pickups {
        let bob = (t * 4.0 + p.x).sin() * 2.0;
        draw_circle(p.x, p.y, 14.0, with_alpha(NEON_GREEN, 0.15));
        draw_circle(p.x, p.y + bob, 7.0, NEON_GREEN);
        draw_text("$", p.x - 4.0, p.y + bob + 5.0, 18.0, Color::new(0.0, 0.2, 0.05, 1.0));
    }
    let (pos, col) = match game.job {
        Job::Offer { at } => (at, NEON_YELLOW),
        Job::Active { to, .. } => (to, NEON_PINK),
    };
    let pulse = (t * 5.0).sin() * 0.5 + 0.5;
    draw_circle(pos.x, pos.y, 34.0, with_alpha(col, 0.12 + pulse * 0.08));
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
    let len = if matches!(v.ctrl, Ctrl::Player) { 150.0 } else { 80.0 };
    for side in [-1.0, 1.0] {
        let base = front + r * side * s.wid * 0.3;
        let tip = base + f * len;
        let spread = r * len * 0.32;
        draw_triangle(base, tip + spread, tip - spread, Color::new(1.0, 0.9, 0.6, 0.035));
        draw_triangle(base, tip * 0.5 + base * 0.5 + spread * 0.5, tip * 0.5 + base * 0.5 - spread * 0.5, Color::new(1.0, 0.9, 0.6, 0.045));
    }
    if v.is_cop() && matches!(v.ctrl, Ctrl::Cop(_)) {
        let blink = (time * 10.0).sin() > 0.0;
        let col = if blink { Color::new(1.0, 0.1, 0.2, 0.12) } else { Color::new(0.2, 0.4, 1.0, 0.12) };
        draw_circle(v.pos.x, v.pos.y, 70.0, col);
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

fn darken(c: Color, k: f32) -> Color {
    Color::new(c.r * k, c.g * k, c.b * k, c.a)
}

fn draw_vehicle(v: &Vehicle, time: f32) {
    let s = v.model.spec();
    let f = v.forward();
    let r = v.right();
    let a = v.angle;
    let body = if v.wrecked { Color::new(0.08, 0.07, 0.07, 1.0) } else { v.color };

    rect_at(v.pos + vec2(3.0, 4.0), s.len, s.wid, a, Color::new(0.0, 0.0, 0.0, 0.45));
    rect_at(v.pos, s.len, s.wid, a, darken(body, 0.65));
    rect_at(v.pos, s.len - 3.0, s.wid - 3.0, a, body);

    if !v.wrecked {
        // Windows and roof.
        let glass = Color::new(0.08, 0.12, 0.18, 1.0);
        rect_at(v.pos + f * s.len * 0.14, s.len * 0.16, s.wid * 0.78, a, glass);
        rect_at(v.pos - f * s.len * 0.26, s.len * 0.12, s.wid * 0.74, a, glass);
        rect_at(v.pos - f * s.len * 0.06, s.len * 0.26, s.wid * 0.72, a, darken(body, 1.12));
        if v.model == Model::Van {
            rect_at(v.pos - f * s.len * 0.12, s.len * 0.5, s.wid * 0.8, a, darken(body, 0.9));
        }
        if v.model == Model::Sports {
            let stripe = Color::new(1.0, 1.0, 1.0, 0.55);
            rect_at(v.pos, s.len * 0.95, 2.5, a, stripe);
        }
        if v.model == Model::Taxi {
            rect_at(v.pos - f * s.len * 0.06, 5.0, 9.0, a, Color::new(1.0, 1.0, 0.85, 1.0));
        }
        // Lights.
        let front = v.pos + f * (s.len * 0.5 - 1.5);
        let back = v.pos - f * (s.len * 0.5 - 1.5);
        for side in [-1.0, 1.0] {
            let h = front + r * side * s.wid * 0.32;
            draw_circle(h.x, h.y, 2.2, Color::new(1.0, 0.97, 0.8, 1.0));
            let t = back + r * side * s.wid * 0.32;
            let tail = if v.brake_light { 1.0 } else { 0.55 };
            draw_circle(t.x, t.y, 2.0, Color::new(tail, 0.05, 0.1, 1.0));
            if v.brake_light {
                draw_circle(t.x, t.y, 6.0, Color::new(1.0, 0.0, 0.1, 0.25));
            }
        }
        if v.is_cop() {
            rect_at(v.pos - f * s.len * 0.25, s.len * 0.2, s.wid - 3.0, a, Color::new(0.92, 0.92, 0.95, 1.0));
            rect_at(v.pos + f * s.len * 0.36, s.len * 0.14, s.wid - 3.0, a, Color::new(0.92, 0.92, 0.95, 1.0));
            let active = matches!(v.ctrl, Ctrl::Cop(_));
            let blink = (time * 10.0).sin() > 0.0;
            let (lc, rc) = if active && blink {
                (Color::new(1.0, 0.1, 0.2, 1.0), Color::new(0.15, 0.2, 0.5, 1.0))
            } else if active {
                (Color::new(0.5, 0.1, 0.15, 1.0), Color::new(0.2, 0.45, 1.0, 1.0))
            } else {
                (Color::new(0.4, 0.1, 0.1, 1.0), Color::new(0.1, 0.15, 0.4, 1.0))
            };
            let bar = v.pos - f * s.len * 0.04;
            rect_at(bar - r * 4.0, 4.0, 7.0, a, lc);
            rect_at(bar + r * 4.0, 4.0, 7.0, a, rc);
            if active {
                let g = if blink { bar - r * 4.0 } else { bar + r * 4.0 };
                let gc = if blink { Color::new(1.0, 0.1, 0.2, 0.3) } else { Color::new(0.2, 0.45, 1.0, 0.3) };
                draw_circle(g.x, g.y, 16.0, gc);
            }
        }
    }
    if matches!(v.ctrl, Ctrl::Player) {
        let pulse = (time * 4.0).sin() * 0.3 + 0.6;
        draw_circle_lines(v.pos.x, v.pos.y, s.len * 0.62, 1.5, with_alpha(NEON_CYAN, pulse * 0.5));
    }
    if v.honk > 0.0 {
        draw_text("!", v.pos.x - 3.0, v.pos.y - s.len * 0.6, 22.0, NEON_YELLOW);
    }
}

fn draw_person(pos: Vec2, angle: f32, shirt: Color, step: f32, down: bool) {
    draw_circle(pos.x + 2.0, pos.y + 3.0, 6.0, Color::new(0.0, 0.0, 0.0, 0.35));
    if down {
        rect_at(pos, 14.0, 7.0, angle, shirt);
        draw_circle(pos.x + angle.cos() * 8.0, pos.y + angle.sin() * 8.0, 3.2, Color::new(0.85, 0.65, 0.5, 1.0));
        return;
    }
    let f = vec2(angle.cos(), angle.sin());
    let r = vec2(-f.y, f.x);
    let swing = step.sin() * 4.0;
    for (side, sw) in [(-1.0, swing), (1.0, -swing)] {
        let foot = pos + r * side * 2.5 + f * sw;
        draw_circle(foot.x, foot.y, 2.0, Color::new(0.12, 0.12, 0.15, 1.0));
    }
    rect_at(pos, 6.0, 12.0, angle, shirt);
    draw_circle(pos.x, pos.y, 3.6, Color::new(0.85, 0.65, 0.5, 1.0));
    draw_circle(pos.x - f.x * 0.8, pos.y - f.y * 0.8, 3.0, Color::new(0.15, 0.1, 0.08, 1.0));
}

fn draw_ped(p: &Ped) {
    draw_person(p.pos, p.angle, p.shirt, p.step, matches!(p.state, PedState::Down(_)));
}

fn draw_player(game: &Game) {
    let p = game.player.pos;
    draw_circle(p.x, p.y, 16.0, with_alpha(NEON_PINK, 0.18));
    draw_person(p, game.player.angle, NEON_PINK, game.player.step, game.downed.is_some());
    let pulse = (game.time * 5.0).sin() * 2.0;
    draw_poly(p.x, p.y - 22.0 - pulse, 3, 5.0, 90.0, NEON_PINK);
}

fn draw_building(b: &Building, cam: Vec2, time: f32) {
    let r = b.rect;
    let off = (r.center() - cam) * 0.09 * b.height;
    let base = [
        vec2(r.x, r.y),
        vec2(r.right(), r.y),
        vec2(r.right(), r.bottom()),
        vec2(r.x, r.bottom()),
    ];
    let roof: Vec<Vec2> = base.iter().map(|p| *p + off).collect();
    let wall = darken(b.roof, 0.55);
    for k in 0..4 {
        let (a, bb) = (base[k], base[(k + 1) % 4]);
        let (ra, rb) = (roof[k], roof[(k + 1) % 4]);
        // Only walls facing the camera are visible (outward normal of a clockwise edge).
        let edge = bb - a;
        let normal = vec2(edge.y, -edge.x);
        if normal.dot(-off) <= 0.0 {
            continue;
        }
        let shade = if k % 2 == 0 { 0.8 } else { 1.0 };
        let c = darken(wall, shade);
        draw_triangle(a, bb, rb, c);
        draw_triangle(a, rb, ra, c);
        // Lit windows along each face.
        let n = ((bb - a).length() / 18.0) as usize;
        for w in 1..n {
            let t = w as f32 / n as f32;
            let lower = a.lerp(bb, t).lerp(ra.lerp(rb, t), 0.35);
            let upper = a.lerp(bb, t).lerp(ra.lerp(rb, t), 0.7);
            let lit = ((w * 7 + k * 13 + r.x as usize) % 5) < 2;
            if lit {
                draw_line(lower.x, lower.y, upper.x, upper.y, 2.0, Color::new(1.0, 0.85, 0.5, 0.35));
            }
        }
    }
    let rr = Rect::new(r.x + off.x, r.y + off.y, r.w, r.h);
    draw_rectangle(rr.x, rr.y, rr.w, rr.h, b.roof);
    draw_rectangle_lines(rr.x + 3.0, rr.y + 3.0, rr.w - 6.0, rr.h - 6.0, 2.0, darken(b.roof, 1.6));
    for d in &b.details {
        draw_rectangle(rr.x + d.x + 2.0, rr.y + d.y + 3.0, d.w, d.h, Color::new(0.0, 0.0, 0.0, 0.3));
        draw_rectangle(rr.x + d.x, rr.y + d.y, d.w, d.h, darken(b.roof, 1.45));
    }
    let flicker = if b.sign && ((time * 3.0 + r.x * 0.01).sin() > -0.95) { 1.0 } else { 0.55 };
    draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 2.0, with_alpha(b.neon, 0.75 * flicker));
    if b.sign {
        let w = (rr.w * 0.5).min(70.0);
        let x = rr.x + (rr.w - w) * 0.5;
        draw_rectangle(x, rr.y + rr.h * 0.5 - 5.0, w, 10.0, with_alpha(b.neon, 0.25 * flicker));
        draw_rectangle_lines(x, rr.y + rr.h * 0.5 - 5.0, w, 10.0, 2.0, with_alpha(b.neon, flicker));
    }
}
