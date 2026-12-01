//! Screen-space HUD: cash, heat stars, health, jobs, abilities, minimap and overlays.

use drl_intersection::intersection::Phase;
use macroquad::prelude::*;

use crate::city::{N_ROADS, WORLD, junction_pos, road_c};
use crate::lights::Signal;
use crate::palette::{ColorExt, NEON_CYAN, NEON_GREEN, NEON_PINK, NEON_YELLOW};
use crate::render::{camera, hud_camera, signal_color, virtual_size};
use crate::vehicle::Ctrl;
use crate::world::{Downed, EMP_COOLDOWN, Game, HACK_COOLDOWN, Job};

const PANEL: Color = Color::new(0.02, 0.02, 0.05, 0.72);
const DIM: Color = Color::new(0.7, 0.72, 0.8, 1.0);

fn shadow_text(text: &str, x: f32, y: f32, size: f32, color: Color) {
    draw_text(text, x + 2.0, y + 2.0, size, Color::new(0.0, 0.0, 0.0, 0.8));
    draw_text(text, x, y, size, color);
}

fn centered(text: &str, y: f32, size: f32, color: Color) {
    let m = measure_text(text, None, size as u16, 1.0);
    shadow_text(text, (virtual_size().x - m.width) * 0.5, y, size, color);
}

fn star(c: Vec2, r: f32, color: Color) {
    let mut pts = [Vec2::ZERO; 10];
    for (k, p) in pts.iter_mut().enumerate() {
        let a = -std::f32::consts::FRAC_PI_2 + k as f32 * std::f32::consts::PI / 5.0;
        let rr = if k % 2 == 0 { r } else { r * 0.45 };
        *p = c + vec2(a.cos(), a.sin()) * rr;
    }
    for k in 0..10 {
        draw_triangle(c, pts[k], pts[(k + 1) % 10], color);
    }
}

fn bar(x: f32, y: f32, w: f32, h: f32, frac: f32, color: Color) {
    draw_rectangle(x, y, w, h, Color::new(0.0, 0.0, 0.0, 0.6));
    draw_rectangle(
        x + 2.0,
        y + 2.0,
        (w - 4.0) * frac.clamp(0.0, 1.0),
        h - 4.0,
        color,
    );
}

pub fn draw_hud(game: &Game) {
    set_camera(&hud_camera());
    let screen = virtual_size();
    let cam = camera(game);

    draw_floating_texts(game, &cam);
    if game.show_ai {
        draw_ai_labels(game, &cam, screen);
    }
    if game.fx.flash > 0.0 {
        draw_rectangle(
            0.0,
            0.0,
            screen.x,
            screen.y,
            Color::new(1.0, 0.8, 0.5, game.fx.flash * 0.35),
        );
    }
    draw_cash_and_heat(game, screen.x);
    draw_status_panel(game);
    draw_job(game, screen.x);
    if game.style.combo > 1 {
        centered(
            &format!("GREEN WAVE x{}", game.style.combo),
            90.0,
            30.0,
            NEON_GREEN,
        );
    }
    draw_objective_arrow(game, &cam, screen);
    draw_abilities(game);
    draw_minimap(game);
    draw_ai_status(game, screen.y);
    draw_controls_hint(game);
    draw_alerts(game, screen);
}

/// Floating world texts, projected to screen for crisp glyphs.
fn draw_floating_texts(game: &Game, cam: &Camera2D) {
    for t in &game.fx.texts {
        let p = to_virtual(cam, t.pos);
        let a = (t.life / 0.4).min(1.0);
        let m = measure_text(&t.text, None, 22, 1.0);
        draw_text(
            &t.text,
            p.x - m.width * 0.5 + 2.0,
            p.y + 2.0,
            22.0,
            Color::new(0.0, 0.0, 0.0, 0.8 * a),
        );
        draw_text(
            &t.text,
            p.x - m.width * 0.5,
            p.y,
            22.0,
            t.color.with_alpha(a),
        );
    }
}

/// Per-junction queue counts and the phase the policy wants (AI vision mode).
fn draw_ai_labels(game: &Game, cam: &Camera2D, screen: Vec2) {
    for (id, j) in game.lights.junctions.iter().enumerate() {
        let p = to_virtual(cam, junction_pos(id));
        if p.x < -50.0 || p.y < -50.0 || p.x > screen.x + 50.0 || p.y > screen.y + 50.0 {
            continue;
        }
        let q = j.queues;
        let want = match j.wants {
            Phase::NsGreen => "NS",
            Phase::EwGreen => "EW",
        };
        let label = format!("N{} S{} E{} W{} > {}", q[0], q[1], q[2], q[3], want);
        let m = measure_text(&label, None, 16, 1.0);
        draw_rectangle(
            p.x - m.width * 0.5 - 4.0,
            p.y - 58.0,
            m.width + 8.0,
            20.0,
            PANEL,
        );
        draw_text(&label, p.x - m.width * 0.5, p.y - 43.0, 16.0, NEON_CYAN);
    }
}

/// Cash, wanted stars and progress to the next star (top right).
fn draw_cash_and_heat(game: &Game, sw: f32) {
    let cash = format!("${}", group(game.cash));
    let m = measure_text(&cash, None, 44, 1.0);
    shadow_text(&cash, sw - m.width - 24.0, 52.0, 44.0, NEON_GREEN);
    let stars = game.stars();
    let flash = game.heat.seen && (game.time * 6.0).sin() > 0.0;
    for k in 0..5 {
        let c = vec2(sw - 32.0 - (4 - k) as f32 * 30.0, 78.0);
        let col = match (k < stars, flash) {
            (true, true) => NEON_PINK,
            (true, false) => NEON_YELLOW,
            (false, _) => Color::new(0.25, 0.25, 0.3, 0.8),
        };
        star(c + vec2(1.5, 1.5), 12.0, Color::new(0.0, 0.0, 0.0, 0.7));
        star(c, 12.0, col);
    }
    if stars < 5 && game.heat.level > 0.0 {
        bar(
            sw - 172.0,
            96.0,
            150.0,
            6.0,
            game.heat.level.fract(),
            NEON_YELLOW.with_alpha(0.6),
        );
    }
}

/// Vehicle name, speed, car damage and player health (top left).
fn draw_status_panel(game: &Game) {
    draw_rectangle(14.0, 14.0, 270.0, 90.0, PANEL);
    let hp_col = Color::new(1.0, 0.3, 0.4, 1.0);
    let hp = game.player.health / 100.0;
    let Some(i) = game.player_vehicle() else {
        shadow_text("ON FOOT", 26.0, 40.0, 26.0, NEON_PINK);
        draw_text("HP", 26.0, 64.0, 16.0, DIM);
        bar(64.0, 52.0, 208.0, 14.0, hp, hp_col);
        draw_text("F: enter / steal a car", 26.0, 92.0, 16.0, DIM);
        return;
    };
    let v = &game.vehicles[i];
    let s = v.model.spec();
    shadow_text(s.name, 26.0, 40.0, 26.0, NEON_CYAN);
    let kmh = (v.speed() * 0.36) as i32;
    shadow_text(&format!("{kmh} km/h"), 170.0, 40.0, 24.0, DIM);
    let car = v.health.max(0.0) / s.health;
    let col = if car > 0.5 {
        NEON_GREEN
    } else if car > 0.25 {
        NEON_YELLOW
    } else {
        NEON_PINK
    };
    draw_text("CAR", 26.0, 64.0, 16.0, DIM);
    bar(64.0, 52.0, 208.0, 14.0, car, col);
    draw_text("HP", 26.0, 88.0, 16.0, DIM);
    bar(64.0, 78.0, 208.0, 12.0, hp, hp_col);
}

/// Courier job banner with its countdown bar (top center).
fn draw_job(game: &Game, sw: f32) {
    let (text, color) = match &game.job {
        Job::Offer { .. } => (
            "COURIER JOB AVAILABLE - reach the yellow marker".to_string(),
            NEON_YELLOW,
        ),
        Job::Active {
            remaining, reward, ..
        } => (
            format!("DELIVER THE PACKAGE   {remaining:.0}s   ${reward}"),
            if *remaining < 8.0 && (game.time * 6.0).sin() > 0.0 {
                NEON_PINK
            } else {
                NEON_YELLOW
            },
        ),
    };
    let m = measure_text(&text, None, 22, 1.0);
    let x = (sw - m.width) * 0.5;
    draw_rectangle(x - 12.0, 14.0, m.width + 24.0, 32.0, PANEL);
    shadow_text(&text, x, 37.0, 22.0, color);
    if let Job::Active {
        remaining, total, ..
    } = &game.job
    {
        bar(
            x - 12.0,
            46.0,
            m.width + 24.0,
            6.0,
            remaining / total,
            NEON_PINK,
        );
    }
}

/// Arrow pinned to the screen edge pointing at an off-screen objective, with distance.
fn draw_objective_arrow(game: &Game, cam: &Camera2D, screen: Vec2) {
    const MARGIN: f32 = 40.0;
    let obj = to_virtual(cam, game.objective());
    let on_screen = obj.x >= MARGIN
        && obj.y >= MARGIN
        && obj.x <= screen.x - MARGIN
        && obj.y <= screen.y - MARGIN;
    if on_screen {
        return;
    }
    let c = screen * 0.5;
    let d = (obj - c).normalize_or(Vec2::X);
    let scale = ((c.x - MARGIN) / d.x.abs().max(1e-3)).min((c.y - MARGIN) / d.y.abs().max(1e-3));
    let p = c + d * scale;
    let col = if matches!(game.job, Job::Offer { .. }) {
        NEON_YELLOW
    } else {
        NEON_PINK
    };
    let a = d.y.atan2(d.x);
    let tip = p + d * 16.0;
    let l = p + vec2((a + 2.5).cos(), (a + 2.5).sin()) * 14.0;
    let r = p + vec2((a - 2.5).cos(), (a - 2.5).sin()) * 14.0;
    draw_triangle(tip, l, r, col);
    let dist = ((game.objective() - game.player_pos()).length() / 10.0) as i32;
    draw_text(format!("{dist}m"), p.x - 14.0, p.y - 16.0, 18.0, col);
}

/// Which controller runs the traffic lights (bottom).
fn draw_ai_status(game: &Game, sh: f32) {
    let ai = if game.lights.policy_loaded() {
        format!(
            "TRAFFIC AI: DRL policy (Burn REINFORCE) controls {} junctions   [Tab] AI vision",
            N_ROADS * N_ROADS
        )
    } else {
        "TRAFFIC AI: max-pressure fallback (run `cargo run --release --bin train`)".to_string()
    };
    draw_text(&ai, 214.0, sh - 14.0, 16.0, NEON_CYAN.with_alpha(0.8));
}

/// Persistent controls hint under the health panel; pulses for the first seconds.
fn draw_controls_hint(game: &Game) {
    let pulse = if game.time < 10.0 {
        (game.time * 4.0).sin() * 0.25 + 0.75
    } else {
        0.55
    };
    draw_rectangle(14.0, 110.0, 150.0, 26.0, PANEL);
    draw_text(
        "F1  controls",
        24.0,
        129.0,
        20.0,
        NEON_YELLOW.with_alpha(pulse),
    );
}

/// Arrest progress, the event banner and the downed screen.
fn draw_alerts(game: &Game, screen: Vec2) {
    let (sw, sh) = (screen.x, screen.y);
    let ap = game.arrest_progress();
    if ap > 0.05 && game.downed.is_none() {
        centered("GETTING CUFFED - MOVE!", sh * 0.5 + 80.0, 26.0, NEON_PINK);
        bar(
            sw * 0.5 - 120.0,
            sh * 0.5 + 90.0,
            240.0,
            10.0,
            ap,
            NEON_PINK,
        );
    }

    if let Some(banner) = &game.banner {
        let a = (banner.remaining / 0.5).min(1.0);
        centered(&banner.text, sh * 0.28, 34.0, banner.color.with_alpha(a));
    }

    if let Some(downed) = game.downed {
        let a = (downed.elapsed() / 0.8).min(1.0);
        draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.05, 0.0, 0.05, 0.55 * a));
        let (text, col) = match downed.kind {
            Downed::Cuffed => ("CUFFED", Color::new(0.3, 0.55, 1.0, a)),
            Downed::Flatlined => ("FLATLINED", Color::new(1.0, 0.25, 0.35, a)),
        };
        centered(text, sh * 0.5, 96.0, col);
    }
}

fn group(n: i64) -> String {
    let s = n.abs().to_string();
    let mut out = String::new();
    for (k, ch) in s.chars().enumerate() {
        if k > 0 && (s.len() - k).is_multiple_of(3) {
            out.push(',');
        }
        out.push(ch);
    }
    if n < 0 { format!("-{out}") } else { out }
}

fn draw_abilities(game: &Game) {
    let sw = virtual_size().x;
    let sh = virtual_size().y;
    let items = [
        (
            "Q  GREEN WAVE",
            game.cooldowns.hack,
            HACK_COOLDOWN,
            NEON_GREEN,
        ),
        ("E  EMP", game.cooldowns.emp, EMP_COOLDOWN, NEON_CYAN),
    ];
    for (k, (name, cd, max, col)) in items.iter().enumerate() {
        let x = sw - 210.0;
        let y = sh - 80.0 + k as f32 * 34.0;
        draw_rectangle(x, y, 190.0, 28.0, PANEL);
        let ready = *cd <= 0.0;
        let c = if ready { *col } else { col.with_alpha(0.4) };
        draw_text(name, x + 10.0, y + 19.0, 18.0, c);
        if ready {
            draw_text("READY", x + 132.0, y + 19.0, 16.0, *col);
        } else {
            bar(
                x + 120.0,
                y + 9.0,
                62.0,
                10.0,
                1.0 - cd / max,
                col.with_alpha(0.6),
            );
        }
    }
}

fn draw_minimap(game: &Game) {
    let size = 190.0;
    let x0 = 14.0;
    let y0 = virtual_size().y - size - 30.0;
    let k = size / WORLD;
    let map = |p: Vec2| vec2(x0 + p.x * k, y0 + p.y * k);
    draw_rectangle(x0 - 4.0, y0 - 4.0, size + 8.0, size + 8.0, PANEL);
    draw_rectangle_lines(
        x0 - 4.0,
        y0 - 4.0,
        size + 8.0,
        size + 8.0,
        1.5,
        NEON_CYAN.with_alpha(0.5),
    );
    for i in 0..N_ROADS {
        let c = road_c(i) * k;
        draw_line(
            x0 + c,
            y0,
            x0 + c,
            y0 + size,
            4.0,
            Color::new(0.22, 0.23, 0.3, 1.0),
        );
        draw_line(
            x0,
            y0 + c,
            x0 + size,
            y0 + c,
            4.0,
            Color::new(0.22, 0.23, 0.3, 1.0),
        );
    }
    // Each junction shows which axis the policy has green right now.
    for (id, j) in game.lights.junctions.iter().enumerate() {
        let p = map(junction_pos(id));
        let ns = signal_color(j.signal(true));
        let ew = signal_color(j.signal(false));
        let (col, vertical) = if j.signal(true) == Signal::Red {
            (ew, false)
        } else {
            (ns, true)
        };
        if vertical {
            draw_line(p.x, p.y - 4.0, p.x, p.y + 4.0, 2.5, col);
        } else {
            draw_line(p.x - 4.0, p.y, p.x + 4.0, p.y, 2.5, col);
        }
    }
    for p in game.pickups.iter().map(|p| p.pos) {
        let q = map(p);
        draw_circle(q.x, q.y, 1.6, NEON_GREEN);
    }
    let blink = (game.time * 8.0).sin() > 0.0;
    for v in &game.vehicles {
        if let Ctrl::Cop(_) = v.ctrl {
            let q = map(v.pos);
            draw_circle(
                q.x,
                q.y,
                3.0,
                if blink {
                    Color::new(1.0, 0.2, 0.3, 1.0)
                } else {
                    Color::new(0.3, 0.5, 1.0, 1.0)
                },
            );
        }
    }
    let o = map(game.objective());
    let col = if matches!(game.job, Job::Offer { .. }) {
        NEON_YELLOW
    } else {
        NEON_PINK
    };
    draw_circle(o.x, o.y, 4.5 + if blink { 1.5 } else { 0.0 }, col);
    let p = map(game.player_pos());
    let a = match game.player_vehicle() {
        Some(i) => game.vehicles[i].angle,
        None => game.player.angle,
    };
    let f = vec2(a.cos(), a.sin());
    let r = vec2(-f.y, f.x);
    draw_triangle(
        p + f * 7.0,
        p - f * 4.0 + r * 4.5,
        p - f * 4.0 - r * 4.5,
        Color::new(1.0, 1.0, 1.0, 1.0),
    );
}

pub fn draw_title(time: f32, policy: bool) {
    set_camera(&hud_camera());
    let sw = virtual_size().x;
    let sh = virtual_size().y;
    draw_rectangle(0.0, 0.0, sw, sh, Color::new(0.02, 0.02, 0.05, 0.78));
    let glow = (time * 2.0).sin() * 0.15 + 0.85;
    centered(
        "GRAND BEAVER AUTO",
        sh * 0.27,
        96.0,
        Color::new(0.95, 0.7, 0.35, 1.0).with_alpha(glow),
    );
    centered(
        "Lodgeville, where every traffic light is run by a neural net",
        sh * 0.27 + 42.0,
        24.0,
        NEON_CYAN,
    );
    centered(
        "MINIHACKATHON EDITION  -  sponsored by Anthropic",
        sh * 0.27 + 72.0,
        20.0,
        Color::new(0.8, 0.47, 0.36, 1.0),
    );
    let lines = [
        "WASD / arrows   drive or walk",
        "SPACE   handbrake (drift!)        SHIFT   sprint",
        "F / ENTER   enter, exit or steal a car",
        "Q   green-wave hack: force the next 3 lights green",
        "E   EMP pulse: stall nearby police",
        "Tab   AI vision: see what the policy sees",
        "",
        "Run deliveries, grab cash, chain green lights.",
        "Run reds, jack cars or ram cops and the heat comes.",
    ];
    for (k, l) in lines.iter().enumerate() {
        centered(l, sh * 0.45 + k as f32 * 28.0, 22.0, DIM);
    }
    let blink = (time * 3.0).sin() > -0.3;
    if blink {
        centered("PRESS ENTER", sh * 0.86, 36.0, NEON_YELLOW);
    }
    centered(
        "F1 all controls    M music    N mute",
        sh * 0.86 + 34.0,
        20.0,
        DIM,
    );
    let ai = if policy {
        "traffic AI: trained DRL policy loaded"
    } else {
        "traffic AI: no policy found - using fallback (cargo run --release --bin train)"
    };
    centered(ai, sh - 24.0, 18.0, NEON_GREEN.with_alpha(0.8));
}

pub fn draw_pause() {
    set_camera(&hud_camera());
    draw_rectangle(
        0.0,
        0.0,
        virtual_size().x,
        virtual_size().y,
        Color::new(0.0, 0.0, 0.0, 0.5),
    );
    centered("PAUSED", virtual_size().y * 0.45, 72.0, NEON_CYAN);
    centered(
        "P resume    Esc quit",
        virtual_size().y * 0.45 + 50.0,
        24.0,
        DIM,
    );
}

/// Project a world point into virtual HUD coordinates.
fn to_virtual(cam: &Camera2D, p: Vec2) -> Vec2 {
    cam.world_to_screen(p) * (virtual_size().y / screen_height().max(1.0))
}

type HelpSection = (&'static str, Color, &'static [(&'static str, &'static str)]);

/// Full controls reference (F1). The game is frozen while it is open.
pub fn draw_help(music_on: bool, muted: bool) {
    set_camera(&hud_camera());
    let v = virtual_size();
    draw_rectangle(0.0, 0.0, v.x, v.y, Color::new(0.0, 0.0, 0.02, 0.72));
    let w = 760.0;
    let h = 660.0;
    let x = (v.x - w) * 0.5;
    let y = (v.y - h) * 0.5;
    draw_rectangle(x, y, w, h, Color::new(0.03, 0.03, 0.08, 0.95));
    draw_rectangle_lines(x, y, w, h, 2.0, NEON_PINK);
    draw_rectangle_lines(
        x + 5.0,
        y + 5.0,
        w - 10.0,
        h - 10.0,
        1.0,
        NEON_CYAN.with_alpha(0.4),
    );
    centered("CONTROLS", y + 52.0, 48.0, NEON_PINK);

    let sections: [HelpSection; 4] = [
        (
            "DRIVING",
            NEON_CYAN,
            &[
                ("W / Up", "accelerate"),
                ("S / Down", "brake / reverse"),
                ("A D / Left Right", "steer"),
                ("Space", "handbrake - drift for cash"),
            ],
        ),
        (
            "ON FOOT",
            NEON_PINK,
            &[
                ("W A S D", "walk"),
                ("Shift", "sprint"),
                ("F / Enter", "enter, exit or steal a car"),
            ],
        ),
        (
            "POWERS",
            NEON_GREEN,
            &[
                ("Q", "green-wave hack: next 3 lights go green"),
                ("E", "EMP pulse: stall nearby police"),
                ("Tab", "AI vision: what the traffic net sees"),
            ],
        ),
        (
            "GAME",
            NEON_YELLOW,
            &[
                ("F1", "show / hide this screen"),
                ("M", "music on / off"),
                ("N", "mute all sound"),
                ("P / Esc", "pause  (Esc again quits)"),
            ],
        ),
    ];
    let mut cy = y + 100.0;
    for (title, col, rows) in sections {
        draw_text(title, x + 40.0, cy, 24.0, col);
        draw_line(
            x + 40.0,
            cy + 6.0,
            x + w - 40.0,
            cy + 6.0,
            1.0,
            col.with_alpha(0.35),
        );
        cy += 28.0;
        for (key, what) in rows {
            let m = measure_text(key, None, 20, 1.0);
            draw_rectangle(
                x + 60.0,
                cy - 17.0,
                m.width + 16.0,
                23.0,
                col.with_alpha(0.15),
            );
            draw_rectangle_lines(
                x + 60.0,
                cy - 17.0,
                m.width + 16.0,
                23.0,
                1.0,
                col.with_alpha(0.7),
            );
            draw_text(key, x + 68.0, cy, 20.0, Color::new(1.0, 1.0, 1.0, 0.95));
            draw_text(what, x + 260.0, cy, 20.0, DIM);
            cy += 27.0;
        }
        cy += 8.0;
    }
    let status = format!(
        "music: {}    sound: {}",
        if music_on { "on" } else { "off" },
        if muted { "muted" } else { "on" }
    );
    centered(&status, y + h - 22.0, 18.0, DIM.with_alpha(0.8));
}
