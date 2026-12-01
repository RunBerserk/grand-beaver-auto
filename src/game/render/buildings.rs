//! Log cabins drawn in fake 3D (walls lean away from the camera), plus rooftop details.

use std::cell::RefCell;

use macroquad::prelude::*;

use super::{OUTLINE, SHADOW, STONE, line};
use crate::city::Building;
use crate::palette::ColorExt;

// Sponsor billboard palette (cream board, near-black type, clay accent).
const BOARD: Color = Color::new(0.89, 0.851, 0.804, 1.0);
const INK: Color = Color::new(0.08, 0.08, 0.07, 1.0);
const CLAY: Color = Color::new(0.8, 0.47, 0.36, 1.0);

/// How far a roof shifts away from the camera per unit of building height.
const PARALLAX: f32 = 0.09;
/// Roof overhang past the walls.
const EAVE: f32 = 3.0;

thread_local! {
    static SPONSOR_LOGO: RefCell<Option<Texture2D>> = const { RefCell::new(None) };
}

/// Use an official logo image (e.g. `assets/sponsor_logo.png`) on rooftop billboards.
pub fn set_sponsor_logo(texture: Texture2D) {
    texture.set_filter(FilterMode::Linear);
    SPONSOR_LOGO.with(|l| *l.borrow_mut() = Some(texture));
}

pub(super) fn draw_building(b: &Building, cam: Vec2) {
    let r = b.rect;
    let off = (r.center() - cam) * PARALLAX * b.height;
    draw_walls(b, off);
    let roof = Rect::new(
        r.x + off.x - EAVE,
        r.y + off.y - EAVE,
        r.w + EAVE * 2.0,
        r.h + EAVE * 2.0,
    );
    draw_roof(roof, b.roof);
    draw_chimneys(b, r.point() + off);
    if b.sign {
        draw_shop_sign(roof);
    }
    if b.sponsor {
        draw_sponsor_board(roof.center(), roof.w);
    }
}

/// Stacked-log walls with warm windows; only the walls facing the camera are drawn.
fn draw_walls(b: &Building, off: Vec2) {
    let r = b.rect;
    let base = [
        vec2(r.x, r.y),
        vec2(r.right(), r.y),
        vec2(r.right(), r.bottom()),
        vec2(r.x, r.bottom()),
    ];
    for k in 0..4 {
        let (a, bb) = (base[k], base[(k + 1) % 4]);
        let (ra, rb) = (a + off, bb + off);
        // Outward normal of a clockwise edge must face the camera.
        let edge = bb - a;
        let normal = vec2(edge.y, -edge.x);
        if normal.dot(-off) <= 0.0 {
            continue;
        }
        let shade = if k % 2 == 0 { 0.82 } else { 1.0 };
        let c = b.wall.darken(shade);
        draw_triangle(a, bb, rb, c);
        draw_triangle(a, rb, ra, c);
        for t in [0.2, 0.4, 0.6, 0.8] {
            line(a.lerp(ra, t), bb.lerp(rb, t), 1.2, c.darken(0.65));
        }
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
}

/// Gabled shingle roof; the ridge runs along the longer side.
fn draw_roof(rr: Rect, color: Color) {
    let dark = color.darken(0.75);
    let shingle = color.darken(0.6);
    let ridge = color.darken(0.5);
    if rr.w >= rr.h {
        let mid = rr.y + rr.h * 0.5;
        draw_rectangle(rr.x, rr.y, rr.w, rr.h * 0.5, color);
        draw_rectangle(rr.x, mid, rr.w, rr.h * 0.5, dark);
        let mut y = rr.y + 6.0;
        while y < rr.bottom() - 2.0 {
            draw_line(rr.x + 1.0, y, rr.right() - 1.0, y, 1.0, shingle);
            y += 7.0;
        }
        draw_line(rr.x, mid, rr.right(), mid, 3.5, ridge);
    } else {
        let mid = rr.x + rr.w * 0.5;
        draw_rectangle(rr.x, rr.y, rr.w * 0.5, rr.h, color);
        draw_rectangle(mid, rr.y, rr.w * 0.5, rr.h, dark);
        let mut x = rr.x + 6.0;
        while x < rr.right() - 2.0 {
            draw_line(x, rr.y + 1.0, x, rr.bottom() - 1.0, 1.0, shingle);
            x += 7.0;
        }
        draw_line(mid, rr.y, mid, rr.bottom(), 3.5, ridge);
    }
    draw_rectangle_lines(rr.x, rr.y, rr.w, rr.h, 2.0, OUTLINE);
}

/// Stone chimneys; `origin` is the roof's top-left corner (without eaves).
fn draw_chimneys(b: &Building, origin: Vec2) {
    for d in &b.details {
        let x = origin.x + d.x;
        let y = origin.y + d.y;
        draw_rectangle(x + 2.0, y + 3.0, d.w, d.h, SHADOW);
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
}

/// Carved wooden shop sign across the ridge.
fn draw_shop_sign(roof: Rect) {
    let c = roof.center();
    let w = (roof.w * 0.4).min(56.0);
    let (x, y) = (c.x - w * 0.5, c.y - 6.0);
    draw_rectangle(x + 2.0, y + 2.0, w, 12.0, SHADOW);
    draw_rectangle(x, y, w, 12.0, Color::new(0.78, 0.62, 0.4, 1.0));
    draw_rectangle_lines(x, y, w, 12.0, 1.5, OUTLINE);
    draw_circle(c.x, c.y, 3.0, Color::new(0.45, 0.28, 0.12, 1.0));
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

    if !draw_sponsor_logo(c, w, h) {
        draw_sponsor_wordmark(c, w, h);
    }
}

/// Draws the logo texture fitted into a `w` x `h` board; false if no logo is loaded.
fn draw_sponsor_logo(c: Vec2, w: f32, h: f32) -> bool {
    SPONSOR_LOGO.with(|l| {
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
    })
}

fn draw_sponsor_wordmark(c: Vec2, w: f32, h: f32) {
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
