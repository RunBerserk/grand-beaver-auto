//! City layout: road grid, blocks, buildings, lanes and collision helpers.

use ::rand::Rng;
use macroquad::prelude::*;

/// Distance between parallel road centerlines.
pub const BLOCK: f32 = 380.0;
/// Full road width (two lanes).
pub const ROAD_W: f32 = 72.0;
pub const ROAD_HALF: f32 = ROAD_W * 0.5;
/// Lane center offset from the road centerline.
pub const LANE: f32 = 18.0;
/// Number of roads per axis.
pub const N_ROADS: usize = 7;
pub const WORLD: f32 = BLOCK * N_ROADS as f32;
pub const SIDEWALK: f32 = 16.0;

pub fn road_c(i: usize) -> f32 {
    BLOCK * (i as f32 + 0.5)
}

/// Nearest road index and its centerline for a coordinate.
pub fn nearest_road(v: f32) -> (usize, f32) {
    let i = ((v / BLOCK) - 0.5).round().clamp(0.0, (N_ROADS - 1) as f32) as usize;
    (i, road_c(i))
}

pub fn junction_id(ix: usize, iy: usize) -> usize {
    iy * N_ROADS + ix
}

pub fn junction_pos(id: usize) -> Vec2 {
    vec2(road_c(id % N_ROADS), road_c(id / N_ROADS))
}

pub fn on_road(p: Vec2) -> bool {
    let (_, rx) = nearest_road(p.x);
    let (_, ry) = nearest_road(p.y);
    (p.x - rx).abs() < ROAD_HALF || (p.y - ry).abs() < ROAD_HALF
}

/// Travel direction on the grid (screen space: +y is south).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    N,
    S,
    E,
    W,
}

impl Dir {
    pub const ALL: [Dir; 4] = [Dir::N, Dir::S, Dir::E, Dir::W];

    pub fn vec(self) -> Vec2 {
        match self {
            Dir::N => vec2(0.0, -1.0),
            Dir::S => vec2(0.0, 1.0),
            Dir::E => vec2(1.0, 0.0),
            Dir::W => vec2(-1.0, 0.0),
        }
    }

    pub fn angle(self) -> f32 {
        let v = self.vec();
        v.y.atan2(v.x)
    }

    pub fn vertical(self) -> bool {
        matches!(self, Dir::N | Dir::S)
    }

    /// `+1` when travel increases the coordinate.
    pub fn sign(self) -> f32 {
        match self {
            Dir::S | Dir::E => 1.0,
            Dir::N | Dir::W => -1.0,
        }
    }

    pub fn right(self) -> Dir {
        match self {
            Dir::N => Dir::E,
            Dir::E => Dir::S,
            Dir::S => Dir::W,
            Dir::W => Dir::N,
        }
    }

    pub fn left(self) -> Dir {
        self.right().right().right()
    }

    /// Index into the policy's queue slots: N, S, E, W *approach* (where cars come from).
    pub fn approach_slot(self) -> usize {
        match self {
            Dir::S => 0, // coming from the north
            Dir::N => 1,
            Dir::W => 2, // coming from the east
            Dir::E => 3,
        }
    }

    /// Lateral coordinate of this direction's lane on a road with centerline `road`.
    /// Right-hand traffic.
    pub fn lane_lateral(self, road: f32) -> f32 {
        match self {
            Dir::S => road - LANE,
            Dir::N => road + LANE,
            Dir::E => road + LANE,
            Dir::W => road - LANE,
        }
    }

    /// Coordinate along the travel axis, oriented so it grows while driving.
    pub fn along(self, p: Vec2) -> f32 {
        if self.vertical() {
            p.y * self.sign()
        } else {
            p.x * self.sign()
        }
    }

    pub fn lateral(self, p: Vec2) -> f32 {
        if self.vertical() { p.x } else { p.y }
    }

    pub fn compose(self, along: f32, lateral: f32) -> Vec2 {
        if self.vertical() {
            vec2(lateral, along * self.sign())
        } else {
            vec2(along * self.sign(), lateral)
        }
    }

    /// Closest grid direction to a heading, plus the angular error.
    pub fn from_angle(angle: f32) -> (Dir, f32) {
        let mut best = (Dir::E, f32::MAX);
        for d in Dir::ALL {
            let err = angle_diff(angle, d.angle()).abs();
            if err < best.1 {
                best = (d, err);
            }
        }
        best
    }
}

pub fn angle_diff(a: f32, b: f32) -> f32 {
    let mut d = (a - b) % std::f32::consts::TAU;
    if d > std::f32::consts::PI {
        d -= std::f32::consts::TAU;
    } else if d < -std::f32::consts::PI {
        d += std::f32::consts::TAU;
    }
    d
}

/// The next junction (road index along the travel axis) whose box the point has not cleared.
pub fn next_junction(dir: Dir, along: f32) -> Option<usize> {
    let mut best: Option<(usize, f32)> = None;
    for i in 0..N_ROADS {
        let c = road_c(i) * dir.sign();
        if c + ROAD_HALF > along {
            match best {
                Some((_, bc)) if bc <= c => {}
                _ => best = Some((i, c)),
            }
        }
    }
    best.map(|(i, _)| i)
}

/// Junction id for a car on lane `dir` (lateral coordinate `lateral`) reaching cross road `cross`.
pub fn lane_junction(dir: Dir, lateral: f32, cross: usize) -> usize {
    let (own, _) = nearest_road(lateral);
    if dir.vertical() {
        junction_id(own, cross)
    } else {
        junction_id(cross, own)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlockKind {
    Buildings,
    Park,
    Lot,
}

#[derive(Clone, Debug)]
pub struct Building {
    pub rect: Rect,
    pub height: f32,
    /// Shingle / plank roof color.
    pub roof: Color,
    /// Log wall color.
    pub wall: Color,
    /// Stone chimney (relative to rect origin), if any.
    pub details: Vec<Rect>,
    /// Painted shop sign on the roof.
    pub sign: bool,
    /// Carries a sponsor billboard on its roof.
    pub sponsor: bool,
}

#[derive(Clone, Debug)]
pub struct Block {
    pub rect: Rect,
    pub kind: BlockKind,
}

#[derive(Clone, Copy, Debug)]
pub struct Tree {
    pub pos: Vec2,
    pub radius: f32,
}

/// A parking space in a clearing, with the heading a parked car faces.
#[derive(Clone, Copy, Debug)]
pub struct ParkingSpot {
    pub pos: Vec2,
    pub angle: f32,
}

pub struct City {
    pub blocks: Vec<Block>,
    pub buildings: Vec<Building>,
    pub trees: Vec<Tree>,
    pub parking: Vec<ParkingSpot>,
}

const ROOFS: [Color; 6] = [
    Color::new(0.45, 0.24, 0.14, 1.0), // cedar shingles
    Color::new(0.36, 0.27, 0.2, 1.0),  // weathered planks
    Color::new(0.55, 0.33, 0.17, 1.0), // fresh pine
    Color::new(0.3, 0.33, 0.22, 1.0),  // mossy
    Color::new(0.5, 0.2, 0.14, 1.0),   // red-stained
    Color::new(0.28, 0.2, 0.15, 1.0),  // dark walnut
];

const WALLS: [Color; 4] = [
    Color::new(0.5, 0.33, 0.19, 1.0),
    Color::new(0.42, 0.27, 0.16, 1.0),
    Color::new(0.58, 0.42, 0.26, 1.0),
    Color::new(0.36, 0.24, 0.15, 1.0),
];

/// Mark the biggest, well-spread buildings as sponsor billboard roofs.
fn pick_sponsors(buildings: &mut [Building]) {
    let mut order: Vec<usize> = (0..buildings.len()).collect();
    order.sort_by(|&a, &b| {
        let area = |i: usize| buildings[i].rect.w * buildings[i].rect.h;
        area(b).total_cmp(&area(a))
    });
    let mut chosen: Vec<Vec2> = Vec::new();
    for i in order {
        let c = buildings[i].rect.center();
        if buildings[i].rect.w < 110.0 || buildings[i].rect.h < 70.0 {
            continue;
        }
        if chosen.iter().all(|p| (*p - c).length() > 650.0) {
            buildings[i].sponsor = true;
            buildings[i].sign = false;
            chosen.push(c);
        }
        if chosen.len() >= 10 {
            break;
        }
    }
}

impl City {
    pub fn generate(rng: &mut impl Rng) -> Self {
        let mut blocks = Vec::new();
        let mut buildings = Vec::new();
        let mut trees = Vec::new();
        let mut parking = Vec::new();

        let mut edges = vec![0.0];
        for i in 0..N_ROADS {
            edges.push(road_c(i) - ROAD_HALF);
            edges.push(road_c(i) + ROAD_HALF);
        }
        edges.push(WORLD);

        let spans: Vec<(f32, f32)> = edges.chunks_exact(2).map(|c| (c[0], c[1])).collect();
        for &(y0, y1) in &spans {
            for &(x0, x1) in &spans {
                let rect = Rect::new(x0, y0, x1 - x0, y1 - y0);
                let roll: f32 = rng.random();
                let interior = x0 > 1.0 && y0 > 1.0 && x1 < WORLD - 1.0 && y1 < WORLD - 1.0;
                let kind = if interior && roll < 0.1 {
                    BlockKind::Park
                } else if interior && roll < 0.2 {
                    BlockKind::Lot
                } else {
                    BlockKind::Buildings
                };
                let inner = Rect::new(
                    rect.x + SIDEWALK,
                    rect.y + SIDEWALK,
                    rect.w - SIDEWALK * 2.0,
                    rect.h - SIDEWALK * 2.0,
                );
                match kind {
                    BlockKind::Buildings => split_buildings(inner, rng, &mut buildings, 0),
                    BlockKind::Park => {
                        for _ in 0..14 {
                            let p = vec2(
                                rng.random_range(inner.x + 16.0..inner.right() - 16.0),
                                rng.random_range(inner.y + 16.0..inner.bottom() - 16.0),
                            );
                            // Keep the pond in the middle clear.
                            let d = p - inner.center();
                            if (d.x / 70.0).powi(2) + (d.y / 55.0).powi(2) < 1.0 {
                                continue;
                            }
                            trees.push(Tree {
                                pos: p,
                                radius: rng.random_range(10.0..20.0),
                            });
                        }
                    }
                    BlockKind::Lot => {
                        let cols = ((inner.w - 30.0) / 34.0) as usize;
                        for row in [inner.y + 34.0, inner.bottom() - 34.0] {
                            for c in 0..cols {
                                let angle = if row < inner.center().y {
                                    std::f32::consts::FRAC_PI_2
                                } else {
                                    -std::f32::consts::FRAC_PI_2
                                };
                                parking.push(ParkingSpot {
                                    pos: vec2(inner.x + 32.0 + c as f32 * 34.0, row),
                                    angle,
                                });
                            }
                        }
                    }
                }
                blocks.push(Block { rect, kind });
            }
        }

        pick_sponsors(&mut buildings);
        Self {
            blocks,
            buildings,
            trees,
            parking,
        }
    }

    /// Push a circle out of buildings and world bounds. Returns the collision normal if hit.
    pub fn collide_circle(&self, p: &mut Vec2, r: f32) -> Option<Vec2> {
        let mut hit: Option<Vec2> = None;
        for b in &self.buildings {
            let rect = b.rect;
            if p.x + r < rect.x
                || p.x - r > rect.right()
                || p.y + r < rect.y
                || p.y - r > rect.bottom()
            {
                continue;
            }
            let q = vec2(
                p.x.clamp(rect.x, rect.right()),
                p.y.clamp(rect.y, rect.bottom()),
            );
            let d = *p - q;
            let len = d.length();
            if len < r {
                let n = if len > 1e-4 {
                    d / len
                } else {
                    (*p - rect.center()).normalize_or(vec2(1.0, 0.0))
                };
                *p = q + n * r;
                hit = Some(n);
            }
        }
        let margin = r + 2.0;
        if p.x < margin {
            p.x = margin;
            hit = Some(vec2(1.0, 0.0));
        }
        if p.x > WORLD - margin {
            p.x = WORLD - margin;
            hit = Some(vec2(-1.0, 0.0));
        }
        if p.y < margin {
            p.y = margin;
            hit = Some(vec2(0.0, 1.0));
        }
        if p.y > WORLD - margin {
            p.y = WORLD - margin;
            hit = Some(vec2(0.0, -1.0));
        }
        hit
    }

    pub fn point_blocked(&self, p: Vec2) -> bool {
        self.buildings.iter().any(|b| b.rect.contains(p))
            || p.x < 0.0
            || p.y < 0.0
            || p.x > WORLD
            || p.y > WORLD
    }

    /// True when the straight segment does not pass through a building.
    pub fn line_of_sight(&self, a: Vec2, b: Vec2) -> bool {
        let steps = ((b - a).length() / 24.0).ceil().max(1.0) as usize;
        (0..=steps).all(|k| {
            let t = k as f32 / steps as f32;
            !self.point_blocked(a.lerp(b, t))
        })
    }

    /// A random point on a sidewalk next to a road (for pickups and job markers).
    pub fn random_curb(&self, rng: &mut impl Rng) -> Vec2 {
        let i = rng.random_range(0..N_ROADS);
        let side = if rng.random_bool(0.5) { 1.0 } else { -1.0 };
        let along = loop {
            let a = rng.random_range(120.0..WORLD - 120.0);
            let (_, r) = nearest_road(a);
            if (a - r).abs() > ROAD_HALF + 40.0 {
                break a;
            }
        };
        let lat = road_c(i) + side * (ROAD_HALF + SIDEWALK * 0.5);
        if rng.random_bool(0.5) {
            vec2(lat, along)
        } else {
            vec2(along, lat)
        }
    }
}

fn split_buildings(rect: Rect, rng: &mut impl Rng, out: &mut Vec<Building>, depth: u32) {
    const GAP: f32 = 10.0;
    let can_split = depth < 2 && rect.w.max(rect.h) > 140.0;
    if can_split && rng.random_bool(0.75) {
        let t = rng.random_range(0.35..0.65);
        if rect.w >= rect.h {
            let w1 = rect.w * t - GAP * 0.5;
            split_buildings(Rect::new(rect.x, rect.y, w1, rect.h), rng, out, depth + 1);
            split_buildings(
                Rect::new(rect.x + w1 + GAP, rect.y, rect.w - w1 - GAP, rect.h),
                rng,
                out,
                depth + 1,
            );
        } else {
            let h1 = rect.h * t - GAP * 0.5;
            split_buildings(Rect::new(rect.x, rect.y, rect.w, h1), rng, out, depth + 1);
            split_buildings(
                Rect::new(rect.x, rect.y + h1 + GAP, rect.w, rect.h - h1 - GAP),
                rng,
                out,
                depth + 1,
            );
        }
        return;
    }
    let mut details = Vec::new();
    if rng.random_bool(0.6) && rect.w > 40.0 && rect.h > 40.0 {
        let c = rng.random_range(9.0..14.0_f32);
        details.push(Rect::new(
            rng.random_range(8.0..(rect.w - c - 8.0).max(8.5)),
            rng.random_range(8.0..(rect.h - c - 8.0).max(8.5)),
            c,
            c,
        ));
    }
    out.push(Building {
        rect,
        height: rng.random_range(0.35..1.1),
        roof: ROOFS[rng.random_range(0..ROOFS.len())],
        wall: WALLS[rng.random_range(0..WALLS.len())],
        details,
        sign: rng.random_bool(0.3),
        sponsor: false,
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lanes_are_right_hand() {
        // Southbound (facing screen-down) keeps to screen-left = west of centerline.
        assert!(Dir::S.lane_lateral(100.0) < 100.0);
        assert!(Dir::E.lane_lateral(100.0) > 100.0);
    }

    #[test]
    fn next_junction_ahead() {
        let a = Dir::S.along(vec2(road_c(1), road_c(2) - 100.0));
        assert_eq!(next_junction(Dir::S, a), Some(2));
        let a = Dir::N.along(vec2(road_c(1), road_c(2) - 100.0));
        assert_eq!(next_junction(Dir::N, a), Some(1));
    }

    #[test]
    fn compose_roundtrip() {
        for d in Dir::ALL {
            let p = vec2(123.0, 456.0);
            let q = d.compose(d.along(p), d.lateral(p));
            assert!((p - q).length() < 1e-3);
        }
    }
}
