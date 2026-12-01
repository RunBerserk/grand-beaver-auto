//! Moving things: log cars (with their beaver drivers) and walking beavers.

use macroquad::prelude::*;

use super::{END_GRAIN, SHADOW, STONE, line, rect_at};
use crate::palette::{ColorExt, NEON_PINK, NEON_YELLOW};
use crate::peds::{Ped, PedState};
use crate::vehicle::{Ctrl, Model, Vehicle};
use crate::world::Game;

const CHAR: Color = Color::new(0.1, 0.08, 0.07, 1.0);
const DRIVER_FUR: Color = Color::new(0.5, 0.32, 0.18, 1.0);
const PLAYER_HAT: Color = Color::new(1.0, 0.8, 0.1, 1.0);
const RANGER_HAT: Color = Color::new(0.2, 0.32, 0.22, 1.0);
const PAW: Color = Color::new(0.15, 0.1, 0.08, 1.0);
const SIREN_RED: Color = Color::new(1.0, 0.1, 0.2, 1.0);
const SIREN_BLUE: Color = Color::new(0.2, 0.45, 1.0, 1.0);

/// Police lights alternate red / blue at this rate (rad/s of a sine).
fn siren_blink(time: f32) -> bool {
    (time * 10.0).sin() > 0.0
}

pub(super) fn draw_headlights(v: &Vehicle, time: f32) {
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
        let col = if siren_blink(time) {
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
    if birch {
        let groove = Color::new(0.1, 0.1, 0.1, 0.85);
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
        let groove = bark.darken(0.68);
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

// ------------------------------------------------------------------ log cars

pub(super) fn draw_vehicle(v: &Vehicle, time: f32) {
    let len = v.model.spec().len;
    rect_at(
        v.pos + vec2(3.0, 4.0),
        len,
        v.model.spec().wid + 4.0,
        v.angle,
        Color::new(0.0, 0.0, 0.0, 0.35),
    );
    draw_wheels(v);
    let bark = if v.wrecked { CHAR } else { v.color };
    draw_body(v, bark);
    if !v.wrecked {
        draw_model_trim(v, time);
        let occupied = draw_driver(v, bark);
        draw_lamps(v, occupied);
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

/// Stone wheels poking out on both sides.
fn draw_wheels(v: &Vehicle) {
    let s = v.model.spec();
    let (f, r) = (v.forward(), v.right());
    for along in [-0.32, 0.32] {
        for side in [-1.0, 1.0] {
            let w = v.pos + f * s.len * along + r * side * s.wid * 0.5;
            draw_circle(w.x, w.y, s.wid * 0.3, STONE.darken(0.6));
            draw_circle(w.x, w.y, s.wid * 0.25, if v.wrecked { CHAR } else { STONE });
            draw_circle(
                w.x - 1.0,
                w.y - 1.0,
                s.wid * 0.09,
                Color::new(0.75, 0.75, 0.72, 1.0),
            );
        }
    }
}

/// The log(s) the car is made of.
fn draw_body(v: &Vehicle, bark: Color) {
    let s = v.model.spec();
    let (f, r, a) = (v.forward(), v.right(), v.angle);
    let (len, wid) = (s.len, s.wid);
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
            let birch = Color::new(0.93, 0.91, 0.86, 1.0);
            draw_log(v.pos, len, wid * 0.82, a, birch, true);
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
}

/// Taxi roof sign and police light bar.
fn draw_model_trim(v: &Vehicle, time: f32) {
    let s = v.model.spec();
    let (f, r, a) = (v.forward(), v.right(), v.angle);
    let (len, wid) = (s.len, s.wid);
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
            let blink = siren_blink(time);
            let (lc, rc) = light_bar_colors(active, blink);
            let bar = v.pos - f * len * 0.32;
            rect_at(bar - r * 4.0, 4.0, 7.0, a, lc);
            rect_at(bar + r * 4.0, 4.0, 7.0, a, rc);
            if active {
                let (g, gc) = if blink {
                    (bar - r * 4.0, SIREN_RED)
                } else {
                    (bar + r * 4.0, SIREN_BLUE)
                };
                draw_circle(g.x, g.y, 16.0, gc.with_alpha(0.3));
            }
        }
        _ => {}
    }
}

/// (left, right) light-bar colours: flashing when chasing, dim when off duty.
fn light_bar_colors(active: bool, blink: bool) -> (Color, Color) {
    match (active, blink) {
        (true, true) => (SIREN_RED, Color::new(0.15, 0.2, 0.5, 1.0)),
        (true, false) => (Color::new(0.5, 0.1, 0.15, 1.0), SIREN_BLUE),
        (false, _) => (
            Color::new(0.4, 0.1, 0.1, 1.0),
            Color::new(0.1, 0.15, 0.4, 1.0),
        ),
    }
}

/// Carved-out seat with a beaver at the wheel (or empty when parked / abandoned).
/// Returns whether the seat is occupied.
fn draw_driver(v: &Vehicle, bark: Color) -> bool {
    let s = v.model.spec();
    let seat = v.pos - v.forward() * s.len * 0.04;
    let occupied = v.driver || matches!(v.ctrl, Ctrl::Player | Ctrl::Lane(_) | Ctrl::Cop(_));
    let hollow = if occupied { 0.16 } else { 0.11 };
    draw_ellipse(
        seat.x,
        seat.y,
        s.len * hollow,
        s.wid * 0.24,
        v.angle.to_degrees(),
        bark.darken(0.55),
    );
    if occupied {
        let hat = match v.ctrl {
            Ctrl::Player => Some(PLAYER_HAT),
            Ctrl::Cop(_) => Some(RANGER_HAT),
            _ if v.is_cop() => Some(RANGER_HAT),
            _ => None,
        };
        draw_beaver_head(seat, v.angle, DRIVER_FUR, 1.0, hat);
    }
    occupied
}

/// Lanterns and brake lights on the end grain.
fn draw_lamps(v: &Vehicle, occupied: bool) {
    let s = v.model.spec();
    let (f, r) = (v.forward(), v.right());
    let front = v.pos + f * (s.len * 0.5 - 2.0);
    let back = v.pos - f * (s.len * 0.5 - 2.0);
    let braking = v.brake_light && occupied;
    for side in [-1.0, 1.0] {
        let h = front + r * side * s.wid * 0.22;
        draw_circle(h.x, h.y, 2.0, Color::new(1.0, 0.92, 0.6, 1.0));
        let t = back + r * side * s.wid * 0.22;
        let tail = if braking { 1.0 } else { 0.5 };
        draw_circle(t.x, t.y, 1.8, Color::new(tail, 0.08, 0.05, 1.0));
        if braking {
            draw_circle(t.x, t.y, 5.5, Color::new(1.0, 0.1, 0.05, 0.25));
        }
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
    let deg = angle.to_degrees();
    draw_ellipse(pos.x + 2.0, pos.y + 3.0, 7.0 * k, 6.0 * k, deg, SHADOW);

    // Flat paddle tail with a little wag.
    let wag = if down { 0.0 } else { step.sin() * 0.25 };
    let ta = angle + wag;
    let tf = vec2(ta.cos(), ta.sin());
    let tr = vec2(-tf.y, tf.x);
    let tail = pos - tf * 9.0 * k;
    let scale_mark = Color::new(0.35, 0.28, 0.22, 1.0);
    rect_at(tail, 7.5 * k, 6.5 * k, ta, Color::new(0.2, 0.15, 0.12, 1.0));
    line(tail - tr * 3.0 * k, tail + tr * 3.0 * k, 0.8, scale_mark);
    line(tail - tf * 3.0 * k, tail + tf * 3.0 * k, 0.8, scale_mark);

    if !down {
        let swing = step.sin() * 2.5 * k;
        for (side, sw) in [(-1.0, swing), (1.0, -swing)] {
            let foot = pos + r * side * 4.0 * k + f * sw;
            draw_circle(foot.x, foot.y, 1.8 * k, PAW);
        }
    }
    draw_ellipse(pos.x, pos.y, 6.5 * k, 5.0 * k, deg, look.fur);
    draw_ellipse(pos.x, pos.y, 3.0 * k, 5.0 * k, deg, look.vest);
    if down {
        // Belly up, little feet in the air.
        draw_ellipse(pos.x, pos.y, 4.0 * k, 3.0 * k, deg, look.fur.darken(1.25));
        for side in [-1.0, 1.0] {
            let foot = pos + r * side * 4.5 * k + f * 2.0 * k;
            draw_circle(foot.x, foot.y, 1.6 * k, PAW);
        }
    }
    draw_beaver_head(pos + f * 6.0 * k, angle, look.fur, k, look.hat);
}

pub(super) fn draw_ped(p: &Ped) {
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

pub(super) fn draw_player(game: &Game) {
    let p = game.player.pos;
    draw_circle(p.x, p.y, 16.0, NEON_YELLOW.with_alpha(0.16));
    let look = BeaverLook {
        fur: Color::new(0.52, 0.33, 0.18, 1.0),
        vest: NEON_PINK,
        hat: Some(PLAYER_HAT),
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
