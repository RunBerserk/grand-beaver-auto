//! Traffic-light rendering: stop-line glow, lantern posts, hack rings and the AI overlay.

use macroquad::prelude::*;

use super::{OUTLINE, line};
use crate::city::{Dir, LANE, ROAD_HALF, junction_pos};
use crate::lights::{Junction, Signal};
use crate::palette::{ColorExt, NEON_CYAN, NEON_GREEN, NEON_PINK};
use crate::world::Game;

const SIG_GREEN: Color = Color::new(0.2, 1.0, 0.45, 1.0);
const SIG_YELLOW: Color = Color::new(1.0, 0.8, 0.15, 1.0);
const SIG_RED: Color = Color::new(1.0, 0.18, 0.2, 1.0);
const POST: Color = Color::new(0.33, 0.21, 0.12, 1.0);

pub fn signal_color(s: Signal) -> Color {
    match s {
        Signal::Green => SIG_GREEN,
        Signal::Yellow => SIG_YELLOW,
        Signal::Red => SIG_RED,
    }
}

/// Junctions whose centre is inside `view`, paired with that centre.
fn visible_junctions(game: &Game, view: Rect) -> impl Iterator<Item = (Vec2, &Junction)> {
    game.lights
        .junctions
        .iter()
        .enumerate()
        .map(|(id, j)| (junction_pos(id), j))
        .filter(move |(c, _)| view.contains(*c))
}

/// Stop-line midpoint of an approach's inbound lane.
fn approach_lane(center: Vec2, dir: Dir) -> Vec2 {
    let stop_along =
        (if dir.vertical() { center.y } else { center.x }) * dir.sign() - ROAD_HALF - 3.0;
    let road = if dir.vertical() { center.x } else { center.y };
    dir.compose(stop_along, dir.lane_lateral(road))
}

/// Coloured light spilling back from each stop line onto the approach lane.
pub(super) fn draw_signal_glow(game: &Game, view: Rect) {
    for (c, j) in visible_junctions(game, view) {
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

/// Wooden lantern posts on each corner, plus a pulsing ring on hacked junctions.
pub(super) fn draw_signal_heads(game: &Game, view: Rect) {
    let o = ROAD_HALF + 7.0;
    for (c, j) in visible_junctions(game, view) {
        let hacked = j.hack.is_some();
        for (d, off) in [
            (Dir::S, vec2(-o, -o)),
            (Dir::N, vec2(o, o)),
            (Dir::E, vec2(-o, o)),
            (Dir::W, vec2(o, -o)),
        ] {
            let p = c + off;
            let col = signal_color(j.signal(d.vertical()));
            draw_rectangle(p.x - 7.0, p.y - 7.0, 14.0, 14.0, POST);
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

/// Queue-length bars (what the DRL policy observes) drawn over each junction.
pub(super) fn draw_ai_overlay(game: &Game, view: Rect) {
    for (c, j) in visible_junctions(game, view) {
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
