//! Ground layer: boardwalk blocks, parks, lots, dirt roads, pines and markers.

use macroquad::prelude::*;

use super::{END_GRAIN, SHADOW, line, rect_at};
use crate::city::{BlockKind, LANE, N_ROADS, ROAD_HALF, ROAD_W, SIDEWALK, WORLD, road_c};
use crate::palette::{ColorExt, NEON_PINK, NEON_YELLOW};
use crate::world::{Game, Job};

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
const BUMPER_LOG: Color = Color::new(0.45, 0.3, 0.18, 1.0);

pub(super) fn draw_ground(game: &Game, view: Rect) {
    for b in game.city.blocks.iter().filter(|b| view.overlaps(&b.rect)) {
        let r = b.rect;
        draw_boardwalk(r);
        let inner = Rect::new(
            r.x + SIDEWALK,
            r.y + SIDEWALK,
            r.w - SIDEWALK * 2.0,
            r.h - SIDEWALK * 2.0,
        );
        match b.kind {
            BlockKind::Park => draw_park(inner),
            BlockKind::Lot => draw_lot(inner),
            BlockKind::Buildings => draw_rectangle(inner.x, inner.y, inner.w, inner.h, YARD),
        }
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

/// Grass with crossing dirt trails and a pond holding a beaver lodge and a little dam.
fn draw_park(inner: Rect) {
    draw_rectangle(inner.x, inner.y, inner.w, inner.h, GRASS);
    let c = inner.center();
    line(vec2(inner.x, c.y), vec2(inner.right(), c.y), 6.0, CLEARING);
    line(vec2(c.x, inner.y), vec2(c.x, inner.bottom()), 6.0, CLEARING);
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

/// Dirt parking clearing with rows of log bumpers.
fn draw_lot(inner: Rect) {
    draw_rectangle(inner.x, inner.y, inner.w, inner.h, CLEARING);
    let cols = ((inner.w - 30.0) / 34.0) as usize;
    for c in 0..=cols {
        let x = inner.x + 15.0 + c as f32 * 34.0;
        draw_rectangle(x - 2.0, inner.y + 6.0, 4.0, 50.0, BUMPER_LOG);
        draw_rectangle(x - 2.0, inner.bottom() - 56.0, 4.0, 50.0, BUMPER_LOG);
    }
}

fn draw_lodge(c: Vec2, r: f32) {
    draw_circle(c.x + 2.0, c.y + 3.0, r, SHADOW);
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

pub(super) fn draw_pine(p: Vec2, r: f32) {
    draw_circle(p.x + 4.0, p.y + 5.0, r, SHADOW);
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

pub(super) fn draw_roads(view: Rect) {
    for i in 0..N_ROADS {
        let c = road_c(i);
        draw_rectangle(c - ROAD_HALF, 0.0, ROAD_W, WORLD, DIRT);
        draw_rectangle(0.0, c - ROAD_HALF, WORLD, ROAD_W, DIRT);
    }
    draw_road_markings(view);
    draw_crosswalks(view);
    draw_tunnels();
}

/// Centre dashes and wheel ruts on every road segment between junctions.
fn draw_road_markings(view: Rect) {
    // Segment bounds along a road: world edge, each junction's edges, world edge.
    let mut bounds = vec![0.0];
    for k in 0..N_ROADS {
        bounds.push(road_c(k) - ROAD_HALF);
        bounds.push(road_c(k) + ROAD_HALF);
    }
    bounds.push(WORLD);

    for i in 0..N_ROADS {
        let c = road_c(i);
        let (segments, _) = bounds.as_chunks::<2>();
        for &[a, b] in segments {
            // Vertical road at x = c.
            if c + ROAD_HALF >= view.x
                && c - ROAD_HALF <= view.right()
                && b >= view.y
                && a <= view.bottom()
            {
                dashed(vec2(c, a + 6.0), vec2(c, b - 6.0), SAWDUST);
                for o in [-LANE, LANE] {
                    for w in [-6.0, 6.0] {
                        draw_line(c + o + w, a, c + o + w, b, 2.0, RUT);
                    }
                }
            }
            // Horizontal road at y = c.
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
}

/// Plank crosswalks on all four sides of each visible junction.
fn draw_crosswalks(view: Rect) {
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
}

/// Hollow-log tunnels where traffic enters and leaves town.
fn draw_tunnels() {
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

/// Bobbing coin pickups and the pulsing job target.
pub(super) fn draw_markers(game: &Game) {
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
