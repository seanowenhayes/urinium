//! Paints a dreadnought's hull, as relief lit from the top left.
//!
//! Each strip of the ship is worked out as a height map: plating, then fittings, then walls.
//! From the heights come the slopes that catch the light, the shadows that tall things cast and
//! the darkness in the corners. It all happens on the CPU while the ship's name is on screen, so
//! that flying over it costs no more than drawing a few pictures.

use super::levels::{Decor, Layout, HULL_BOTTOM, HULL_TOP};
use super::sdf::{light_dir, mat, relight, segment2, smoothstep, Mat};
use macroquad::prelude::{vec2, vec3, Color, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

/// How wide the painted strips are, in game units.
pub const STRIP: f32 = 64.0;
/// The band of the screen the hull and its side take up.
pub const TOP: f32 = HULL_TOP - 4.0;
pub const HEIGHT: f32 = HULL_BOTTOM - HULL_TOP + 16.0;

/// Extra painted on each side so that shadows and corners come out right across strips.
const MARGIN: f32 = 24.0;
/// How tall walls are. The Manta flies lower than this, but above everything else.
const WALL: f32 = 13.0;
/// How far the ship's side shows below the edge of the deck.
const SIDE: f32 = 6.0;

/// How much of the sheet's brightness a hull keeps, leaving room above for highlights.
const EXPOSURE: f32 = 0.66;

fn hash(x: i32, y: i32) -> f32 {
    let mut h = (x as u32).wrapping_mul(0x9E37_79B1) ^ (y as u32).wrapping_mul(0x85EB_CA77);
    h = (h ^ (h >> 15)).wrapping_mul(0x2C1B_3C6D);
    h = (h ^ (h >> 12)).wrapping_mul(0x297A_2D39);
    (h ^ (h >> 15)) as f32 / u32::MAX as f32
}

/// Smooth noise from 0 to 1, about one lump per unit.
pub fn noise(x: f32, y: f32) -> f32 {
    let (ix, iy) = (x.floor(), y.floor());
    let (fx, fy) = (x - ix, y - iy);
    let (ux, uy) = (fx * fx * (3.0 - 2.0 * fx), fy * fy * (3.0 - 2.0 * fy));
    let (ix, iy) = (ix as i32, iy as i32);
    let a = hash(ix, iy) + (hash(ix + 1, iy) - hash(ix, iy)) * ux;
    let b = hash(ix, iy + 1) + (hash(ix + 1, iy + 1) - hash(ix, iy + 1)) * ux;
    a + (b - a) * uy
}

pub fn fbm(x: f32, y: f32) -> f32 {
    noise(x, y) * 0.5
        + noise(x * 2.03 + 17.0, y * 2.03) * 0.25
        + noise(x * 4.1, y * 4.1 + 9.0) * 0.15
        + noise(x * 8.3 + 3.0, y * 8.3) * 0.10
}

/// Distance to a rounded box given as x, y, width, height; negative inside.
fn boxed(p: Vec2, r: (f32, f32, f32, f32), round: f32) -> f32 {
    let half = vec2(r.2, r.3) * 0.5;
    let q = (p - vec2(r.0, r.1) - half).abs() - half + Vec2::splat(round);
    q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - round
}

/// 1 inside, 0 outside, with a soft edge one pixel wide.
fn cover(d: f32, px: f32) -> f32 {
    (0.5 - d / px).clamp(0.0, 1.0)
}

/// One pixel of the ship while it is being built up.
#[derive(Clone, Copy)]
struct Cell {
    h: f32,
    m: Mat,
    alpha: f32,
}

/// A finished strip: premultiplied colours, `w` by `h` pixels.
pub struct Strip {
    pub w: usize,
    pub h: usize,
    pub rgba: Vec<u8>,
}

struct Sheet<'a> {
    l: &'a Layout,
    scale: f32,
    /// World position of the first pixel.
    x0: f32,
    y0: f32,
    w: usize,
    h: usize,
    cells: Vec<Cell>,
}

fn rgb(c: Color) -> Vec3 {
    vec3(c.r, c.g, c.b)
}

/// The colour of the plating. Even the darkest ship is a little lighter than space, or neither
/// its shape nor the shadows on it would show.
fn deck(l: &Layout) -> Vec3 {
    let c = rgb(l.theme.hull) * EXPOSURE;
    c + vec3(0.92, 0.98, 1.12) * (0.175 - c.dot(vec3(0.3, 0.55, 0.15))).max(0.0)
}

fn deck_dark(l: &Layout) -> Vec3 {
    let c = rgb(l.theme.hull_dark) * EXPOSURE;
    c + vec3(0.92, 0.98, 1.12) * (0.095 - c.dot(vec3(0.3, 0.55, 0.15))).max(0.0)
}

/// How far a theme's plating leans towards glaze or bare metal.
fn finish(index: usize) -> f32 {
    match index {
        2 | 10 => 0.72, // gold and copper
        14 => 0.68,     // obsidian
        _ => 0.42,
    }
}

impl Sheet<'_> {
    /// Visit every pixel of a box, with its position.
    fn each(&mut self, r: (f32, f32, f32, f32), mut f: impl FnMut(Vec2, &mut Cell)) {
        let s = self.scale;
        let lo = |v: f32| ((v * s).floor().max(0.0)) as usize;
        let (xa, xb) = (lo(r.0 - self.x0), lo(r.0 + r.2 - self.x0 + 1.0).min(self.w));
        let (ya, yb) = (lo(r.1 - self.y0), lo(r.1 + r.3 - self.y0 + 1.0).min(self.h));
        for y in ya..yb {
            for x in xa..xb {
                let p = vec2(
                    self.x0 + (x as f32 + 0.5) / s,
                    self.y0 + (y as f32 + 0.5) / s,
                );
                f(p, &mut self.cells[y * self.w + x]);
            }
        }
    }

    fn plating(&mut self) {
        let (l, px) = (self.l, 1.0 / self.scale);
        let hull = deck(l);
        let dark = deck_dark(l);
        // Paint, not light: no colour is ever quite pure.
        let accent = rgb(l.theme.accent);
        let grey = Vec3::splat(accent.dot(vec3(0.3, 0.5, 0.2)).max(0.12));
        let trim = accent.lerp(grey, 0.24) * 0.88;
        let gloss = finish(l.index);
        let all = (self.x0, self.y0, self.w as f32 * px, self.h as f32 * px);
        self.each(all, |p, c| {
            let d = l.plating(p.x, p.y);
            // The gantries hang lower than the deck.
            for g in &l.gantries {
                if p.x < g.0 - 2.0 || p.x > g.1 + 2.0 {
                    continue;
                }
                let e = (p.y - g.2).abs() - g.3;
                let a = cover(e, px);
                if a > c.alpha {
                    let rib = ((p.x - g.0) / 7.0).fract();
                    let edge = smoothstep(0.0, -1.6, e);
                    let step = if rib < 0.16 { -1.2 } else { 0.0 };
                    c.h = -7.0 + edge * 1.5 + step * edge;
                    let rail = e > -2.4;
                    c.m = Mat {
                        color: if rail { dark * 0.8 } else { dark },
                        gloss,
                        glow: 0.0,
                    };
                    c.alpha = a;
                }
            }
            // The ship's side, seen under the edge of the deck.
            let below = l.plating(p.x, p.y - SIDE);
            let side = cover(below, px);
            if d > -px && side > 0.0 && below.min(d) < px {
                let drop = (-below / SIDE).clamp(0.0, 1.0);
                if side >= c.alpha || c.h < -5.0 {
                    c.h = -9.0 - 2.0 * (1.0 - drop);
                    c.m = mat(0.0, 0.0, 0.0, 0.1);
                    let port =
                        ((p.x / 9.0).fract() - 0.5).abs() < 0.10 && (0.35..0.7).contains(&drop);
                    c.m.color = dark * (0.20 + 0.25 * drop) * if port { 0.4 } else { 1.0 };
                    c.alpha = c.alpha.max(side);
                }
            }
            let a = cover(d, px);
            if a <= 0.0 {
                return;
            }
            // Plates, each a slightly different shade, with a groove between them.
            let (pw, ph) = [
                (28.0, 148.0 / 6.0),
                (42.0, 18.5),
                (23.0, 37.0),
                (34.0, 29.6),
            ][l.index % 4];
            let row = ((p.y - HULL_TOP) / ph).floor();
            let shift = if row as i32 % 2 == 0 { 0.0 } else { pw * 0.5 };
            let col = ((p.x + shift) / pw).floor();
            let u = p.x + shift - col * pw;
            let v = p.y - HULL_TOP - row * ph;
            let seam = u.min(pw - u).min(v).min(ph - v);
            let tone = 0.94 + 0.09 * hash(col as i32, row as i32 + 31);
            let mut color = hull * tone;
            let mut h = -0.55 * smoothstep(0.42, 0.18, seam);
            // Rivets in the corners of each plate.
            let (ru, rv) = (u.min(pw - u) - 2.6, v.min(ph - v) - 2.6);
            let rivet = 0.62 - vec2(ru, rv).length();
            if rivet > 0.0 {
                h += (rivet * 1.3).min(0.45);
            }
            // Stains, and streaks running down from the seams.
            let stain = fbm(p.x * 0.045 + 7.0, p.y * 0.045);
            color *= 0.95 + 0.10 * stain;
            let streak = noise(p.x * 0.9, row * 5.0) * smoothstep(12.0, 0.0, v);
            color = color.lerp(dark * 0.82, 0.30 * streak * streak);
            let grain = noise(p.x * 2.6, p.y * 2.6) - 0.5;
            color *= 1.0 + 0.025 * grain;
            // A raised, painted rim round the edge of each section.
            h += 1.1 * smoothstep(-6.6, -3.4, d) - 2.4 * smoothstep(-1.2, 0.2, d);
            let mut gloss = gloss + 0.08 * (stain - 0.5);
            if d > -3.4 {
                color = trim;
                gloss = 0.5;
            } else if d > -7.0 {
                // No glints on the slope up to the rim.
                gloss = 0.05;
            }
            if a >= c.alpha || d < -0.2 {
                c.h = h;
            }
            c.m = Mat {
                color: if a < 1.0 && c.alpha > 0.0 {
                    c.m.color.lerp(color, a)
                } else {
                    color
                },
                gloss,
                glow: 0.0,
            };
            c.alpha = c.alpha.max(a);
        });
    }

    fn lane(&mut self, x0: f32, x1: f32, y: f32) {
        let px = 1.0 / self.scale;
        self.each((x0, y - 13.0, x1 - x0, 26.0), |p, c| {
            let wear = smoothstep(0.30, 0.52, fbm(p.x * 0.21, p.y * 0.21 + 40.0));
            let edge = ((p.y - y).abs() - 11.5).abs() - 0.55;
            let dash = ((p.x - x0) / 5.0).fract() < 0.62;
            // Arrows down the middle, with a line between them.
            let u = (p.x - x0).rem_euclid(34.0) - 24.0;
            let v = (p.y - y).abs();
            let arrow = (v - (4.0 - u) * 0.62).max(-u);
            let line = (v - 0.5).max((u + 12.0).abs() - 7.0);
            let paint = arrow.min(line).min(if dash { edge } else { 1.0 });
            let k = cover(paint, px) * (0.35 + 0.6 * wear);
            c.m.color = c.m.color.lerp(vec3(0.80, 0.80, 0.76), k);
        });
    }

    fn fit(&mut self, d: &Decor) {
        let px = 1.0 / self.scale;
        let hull = deck(self.l);
        let dark = deck_dark(self.l);
        let gloss = finish(self.l.index);
        const CHROME: Mat = mat(0.74, 0.78, 0.84, 1.0);
        const COPPER: Mat = mat(0.80, 0.42, 0.22, 0.95);
        const HOLE: Mat = mat(0.045, 0.05, 0.07, 0.25);
        match *d {
            Decor::Panel(r) => {
                let tone = 0.98 + 0.10 * hash(r.0 as i32, r.1 as i32);
                self.each(grown(r, 0.5), |p, c| {
                    let e = boxed(p, r, 1.2);
                    if e < 0.3 {
                        let up = smoothstep(0.0, -1.5, e);
                        c.h = c.h.max(0.0) * (1.0 - up) + 3.0 * up;
                        // A shallow dish pressed into the top.
                        let dish = smoothstep(-3.6, -4.6, e);
                        c.h -= 0.5 * dish;
                        let k = cover(e, px);
                        let stain = 0.96 + 0.08 * fbm(p.x * 0.09, p.y * 0.09 + 3.0);
                        c.m.color = c.m.color.lerp(hull * tone * stain, k);
                        c.m.gloss = gloss;
                    }
                });
            }
            Decor::Vent(r) => {
                self.each(grown(r, 2.5), |p, c| {
                    let e = boxed(p, r, 2.0);
                    if e > 2.0 {
                        return;
                    }
                    // A raised frame round a hole, crossed by tilted slats.
                    let frame = 1.0 - ((e - 0.6).abs() / 1.4).min(1.0);
                    c.h += 1.6 * smoothstep(0.0, 0.7, frame);
                    if e < -0.4 {
                        let u = ((p.x - r.0) / 3.4).fract();
                        c.h = if u < 0.62 { -1.2 - 2.4 * u } else { -5.0 };
                        c.m = if u < 0.62 {
                            Mat {
                                color: dark * 0.72,
                                gloss: 0.5,
                                glow: 0.0,
                            }
                        } else {
                            HOLE
                        };
                    }
                });
            }
            Decor::Radiator(r) => {
                self.each(grown(r, 1.0), |p, c| {
                    let e = boxed(p, r, 1.0);
                    if e >= 0.0 {
                        return;
                    }
                    let v = (p.y - r.1).min(r.1 + r.3 - p.y);
                    let bar = 2.0 - (v - 2.4).abs();
                    let u = ((p.x - r.0) / (r.2 / 9.0)).fract() - 0.5;
                    // The ribs run into the rails, not through them.
                    let rib = if v > 2.4 { 0.32 - u.abs() } else { -1.0 };
                    let round =
                        |t: f32, r: f32| (1.0 - (1.0 - (t / r).clamp(0.0, 1.0)).powi(2)).sqrt();
                    let tall = (round(bar, 2.0) * 3.4 * f32::from(bar > 0.0))
                        .max(round(rib, 0.32) * 2.8 * f32::from(rib > 0.0));
                    if tall > 0.0 {
                        c.h = tall + 0.4;
                        c.m = CHROME;
                    } else {
                        c.h = -1.0;
                        c.m.color = dark * 0.55;
                    }
                });
            }
            Decor::Pipe {
                from,
                to,
                r,
                copper,
            } => {
                let (a, b) = (vec2(from.0, from.1), vec2(to.0, to.1));
                let along = (b - a).normalize_or_zero();
                let length = (b - a).length();
                let box_ = (
                    a.x.min(b.x) - r - 2.0,
                    a.y.min(b.y) - r - 2.0,
                    (b.x - a.x).abs() + r * 2.0 + 4.0,
                    (b.y - a.y).abs() + r * 2.0 + 4.0,
                );
                self.each(box_, |p, c| {
                    let t = (p - a).dot(along);
                    let e = segment2(p, a, b);
                    // Collars every so often, and at both ends.
                    let near = (t.rem_euclid(33.0) - 16.5)
                        .abs()
                        .min(t.abs())
                        .min((t - length).abs());
                    let r = if near < 1.7 { r + 1.1 } else { r };
                    if e < r {
                        let h = (r * r - e * e).sqrt() * 1.15 + 0.4;
                        if h > c.h {
                            c.h = h;
                            c.m = if copper { COPPER } else { CHROME };
                            if near < 1.7 {
                                c.m = c.m.shade(0.86);
                            }
                            let tarnish = fbm(p.x * 0.16, p.y * 0.16 + 90.0);
                            c.m = c.m.shade(0.78 + 0.34 * tarnish);
                        }
                    }
                });
            }
            Decor::Joint { x, y, r, copper } => {
                self.each(
                    (x - r - 1.0, y - r - 1.0, r * 2.0 + 2.0, r * 2.0 + 2.0),
                    |p, c| {
                        let e = (p - vec2(x, y)).length();
                        if e < r {
                            // A squat drum with a bolt in the middle.
                            let side = (1.0 - (e / r).powi(6)).sqrt();
                            let bolt = 0.9 * smoothstep(1.9, 1.3, e);
                            let groove = 0.5 * smoothstep(0.5, 0.2, (e - r * 0.62).abs());
                            c.h = 0.4 + 5.4 * side + bolt - groove;
                            c.m = if copper { COPPER } else { CHROME }.shade(0.92);
                        }
                    },
                );
            }
            Decor::Dome { x, y, r } => {
                self.each(
                    (x - r - 3.0, y - r - 3.0, r * 2.0 + 6.0, r * 2.0 + 6.0),
                    |p, c| {
                        let q = p - vec2(x, y);
                        let e = q.length();
                        let ring = 1.0 - ((e - r - 0.6).abs() / 1.5).min(1.0);
                        if ring > 0.0 {
                            c.h = c.h.max(1.8 * smoothstep(0.0, 0.7, ring));
                            c.m = CHROME.shade(0.8);
                        }
                        if e < r - 0.3 {
                            c.h = 0.4 + 5.5 * (1.0 - (e / r).powi(2)).sqrt();
                            let gore = (q.y.atan2(q.x) * 6.0 / TAU + 0.5).rem_euclid(1.0) - 0.5;
                            let line = (gore * e).abs() < 0.32 && e > 2.4;
                            c.m = Mat {
                                color: hull * if line { 0.55 } else { 1.05 },
                                gloss: gloss.max(0.62),
                                glow: 0.0,
                            };
                        }
                    },
                );
            }
            Decor::Bowl { x, y, rx, ry } => {
                let seat = 9.0;
                let r = (
                    x - rx - seat,
                    y - ry - seat,
                    (rx + seat) * 2.0,
                    (ry + seat) * 2.0,
                );
                let accent = rgb(self.l.theme.accent) * 0.5 + hull * 0.4;
                self.each(grown(r, 1.0), |p, c| {
                    let e = oval_dist(p - vec2(x, y), rx, ry);
                    if e > seat {
                        return;
                    }
                    if e > 0.0 {
                        // The seat: a fat ring, with a gap at the front like the real thing.
                        let t = (e / seat * 2.0 - 1.0).abs();
                        c.h = 0.3 + 4.2 * (1.0 - t.powf(2.6)).max(0.0).sqrt();
                        c.m = Mat {
                            color: accent,
                            gloss: 0.66,
                            glow: 0.0,
                        };
                        let gap = (p.y - y).abs() - 3.2;
                        if p.x < x && gap < 0.0 {
                            c.h = 0.1;
                            c.m.color = hull * 0.72;
                        }
                    } else {
                        // The basin falls away steeply, then slopes to the drain.
                        let depth = -e;
                        c.h =
                            -7.0 * smoothstep(0.0, 7.0, depth) - 3.0 * smoothstep(6.0, 24.0, depth);
                        c.m = basin(p, depth);
                    }
                });
            }
            Decor::Bath(r) => {
                self.each(grown(r, 4.0), |p, c| {
                    let e = boxed(p, r, 5.0);
                    if e > 4.0 {
                        return;
                    }
                    if e > 0.0 {
                        let t = (e / 2.0 - 1.0).abs();
                        c.h = 2.2 * (1.0 - t * t).max(0.0).sqrt() + 0.2;
                        c.m.color = hull * 1.06;
                        c.m.gloss = 0.62;
                    } else {
                        c.h = -6.5 * smoothstep(0.0, 2.4, -e);
                        c.m = basin(p, -e);
                    }
                });
            }
            Decor::Tap { x, y, r } => {
                self.each((x - r, y - r, r * 2.0, r * 2.0), |p, c| {
                    let q = p - vec2(x, y);
                    // Fold the four spokes into one.
                    let f = vec2(q.x.abs().max(q.y.abs()), q.x.abs().min(q.y.abs()));
                    let spoke = {
                        let t = (f.x / (r - 6.0)).clamp(0.0, 1.0);
                        let half = 5.6 - 2.0 * t + 0.6 * (t * PI).sin();
                        half - (f - vec2(f.x.min(r - 6.0), 0.0)).length()
                    };
                    let knob = 5.8 - (f - vec2(r - 6.4, 0.0)).length();
                    let hub = 10.5 - q.length();
                    let round = |t: f32, r: f32, h: f32| {
                        if t <= 0.0 {
                            0.0
                        } else {
                            h * (1.0 - (1.0 - (t / r).min(1.0)).powi(2)).sqrt()
                        }
                    };
                    let h = round(spoke, 4.5, 3.6)
                        .max(round(knob, 5.8, 4.8))
                        .max(round(hub, 4.0, 5.2));
                    if h <= 0.0 {
                        return;
                    }
                    c.h = h + 0.3;
                    c.m = CHROME;
                    // The enamel button in the middle, marked hot.
                    let e = q.length() - 6.2;
                    if e < 0.0 {
                        c.h = 5.0 + 0.7 * smoothstep(0.0, -1.2, e);
                        let bar = |a: f32| (a.abs() - 0.62).max(q.y.abs() - 3.1);
                        let letter = bar(q.x - 1.8)
                            .min(bar(q.x + 1.8))
                            .min((q.y.abs() - 0.62).max(q.x.abs() - 1.8));
                        let ink = cover(letter, px);
                        c.m = mat(0.78, 0.79, 0.80, 0.62);
                        c.m.color = c.m.color.lerp(vec3(0.72, 0.04, 0.04), ink);
                    }
                });
            }
            Decor::Lane { x0, x1, y } => self.lane(x0, x1, y),
            Decor::Mosaic(r) => {
                self.each(grown(r, 0.5), |p, c| {
                    let e = boxed(p, r, 1.0);
                    if e >= 0.0 {
                        return;
                    }
                    let tile = 4.6;
                    let (i, j) = ((p.x - r.0) / tile, (p.y - r.1) / tile);
                    let (u, v) = (i.fract(), j.fract());
                    let gap = u.min(1.0 - u).min(v).min(1.0 - v) * tile;
                    let (i, j) = (i as i32, j as i32);
                    let k = hash(i + 91, j);
                    let border = -e < tile * 1.02;
                    let checker = (i + j) % 2 == 0;
                    let tint = if border {
                        vec3(0.16, 0.24, 0.38)
                    } else if checker {
                        hull * 1.02
                    } else {
                        dark * 0.86
                    };
                    c.h = -0.3 + 0.55 * smoothstep(0.18, 0.75, gap);
                    c.m.color = if gap < 0.28 {
                        dark * 0.45
                    } else {
                        tint * (0.93 + 0.12 * k)
                    };
                    c.m.gloss = 0.6;
                });
            }
            Decor::Pad { x, y } => {
                self.each((x - 15.0, y - 15.0, 30.0, 30.0), |p, c| {
                    let q = p - vec2(x, y);
                    let e = q.length();
                    let k = cover(e - 13.5, px);
                    if k <= 0.0 {
                        return;
                    }
                    let plate = vec3(0.16, 0.17, 0.20) * (0.9 + 0.2 * fbm(p.x * 0.3, p.y * 0.3));
                    c.h = c.h * (1.0 - k) + 0.9 * smoothstep(0.0, -1.0, e - 13.5);
                    c.m.color = c.m.color.lerp(plate, k);
                    c.m.gloss = 0.35;
                    // Hazard ring.
                    if (e - 11.6).abs() < 1.1 {
                        let a = (q.y.atan2(q.x) * 14.0 / TAU).rem_euclid(1.0);
                        c.m.color = if a < 0.5 {
                            vec3(0.78, 0.55, 0.03)
                        } else {
                            vec3(0.05, 0.05, 0.05)
                        };
                    }
                });
            }
            Decor::Hatch { x, y, r } => {
                self.each((x - r, y - r, r * 2.0, r * 2.0), |p, c| {
                    let q = p - vec2(x, y);
                    let e = q.length() - r;
                    if e >= 0.0 {
                        return;
                    }
                    let base = c.h;
                    c.h = base + 1.4 * smoothstep(0.0, -0.9, e) - 0.9 * smoothstep(-1.8, -2.4, e);
                    c.m = CHROME.shade(0.72);
                    let a = (q.y.atan2(q.x) * 8.0 / TAU + 0.5).rem_euclid(1.0) - 0.5;
                    let bolt = vec2(a * TAU / 8.0 * (r - 1.3), e + 1.3).length();
                    if bolt < 0.55 {
                        c.h += 0.5;
                    }
                    if q.x.abs() < r * 0.5 && q.y.abs() < 0.7 {
                        c.h = base + 2.2;
                    }
                });
            }
        }
    }

    fn port(&mut self, x: f32, y: f32) {
        // A chrome plughole in a dished surround.
        self.each((x - 14.0, y - 14.0, 28.0, 28.0), |p, c| {
            let q = p - vec2(x, y);
            let e = q.length();
            if e > 13.0 {
                return;
            }
            if e > 9.5 {
                c.h -= 1.6 * smoothstep(13.0, 10.0, e);
                return;
            }
            c.m = mat(0.74, 0.78, 0.84, 1.0);
            let ring = 1.0 - ((e - 8.0).abs() / 1.5).min(1.0);
            c.h = -1.6 + 2.0 * (1.0 - (1.0 - ring).powi(2)).sqrt();
            if e < 6.7 {
                // Bars across a black drop.
                let a = (q.y.atan2(q.x) * 6.0 / TAU).rem_euclid(1.0) - 0.5;
                let bar = (a * TAU / 6.0).sin().abs() * e;
                if bar < 0.75 || e < 2.1 {
                    c.h = -1.4 + 0.6 * smoothstep(0.75, 0.0, bar.min(e - 1.2));
                } else {
                    c.h = -9.0;
                    c.m = mat(0.03, 0.03, 0.04, 0.1);
                }
            }
        });
    }

    fn runway(&mut self) {
        let r = self.l.runway;
        let px = 1.0 / self.scale;
        let accent = rgb(self.l.theme.accent) * 0.85;
        self.each(grown(r, 4.0), |p, c| {
            let e = boxed(p, r, 3.0);
            if e > 3.0 {
                return;
            }
            if e > 0.0 {
                c.h = 1.3 * (1.0 - (e / 1.5 - 1.0).powi(2)).max(0.0).sqrt();
                c.m.color = accent;
                return;
            }
            let rough = fbm(p.x * 0.5, p.y * 0.5) + 0.5 * noise(p.x * 3.1, p.y * 3.1);
            let mut color = vec3(0.105, 0.115, 0.14) * (0.72 + 0.5 * rough);
            c.h = -0.4 + 0.12 * noise(p.x * 3.0, p.y * 3.0);
            // Skid marks where others came down.
            let skid = noise(p.x * 0.05, p.y * 1.3) * smoothstep(8.0, 30.0, p.x - r.0);
            color *= 1.0 - 0.35 * smoothstep(0.62, 0.85, skid);
            let (u, v) = (p.x - r.0, p.y - r.1 - r.3 * 0.5);
            let bars = |u: f32| {
                let k = (v.abs() / 6.0).floor() * 6.0 + 3.0;
                ((u - 13.0).abs() - 7.0)
                    .max((v.abs() - k).abs() - 1.7)
                    .max(v.abs() - 17.5)
            };
            let dash = ((u - 32.0).rem_euclid(17.0) - 5.0).abs() - 5.0;
            let middle = dash.max(v.abs() - 0.8).max(28.0 - u).max(u - r.2 + 28.0);
            let mark = {
                let m = (u - 44.0).rem_euclid(38.0) - 7.0;
                (m.abs() - 7.0)
                    .max((v.abs() - 10.0).abs() - 1.6)
                    .max(42.0 - u)
                    .max(u - r.2 + 34.0)
            };
            let paint = bars(u).min(bars(r.2 - u)).min(middle).min(mark);
            let wear = smoothstep(0.28, 0.50, fbm(p.x * 0.3 + 5.0, p.y * 0.3));
            color = color.lerp(
                vec3(0.82, 0.82, 0.78),
                cover(paint, px) * (0.4 + 0.55 * wear),
            );
            c.m = Mat {
                color,
                gloss: 0.12,
                glow: 0.0,
            };
        });
    }

    /// Walls are glazed blue-grey brick on every ship, so that what kills you always looks alike.
    fn wall(&mut self, r: (f32, f32, f32, f32)) {
        self.each(r, |p, c| {
            let e = boxed(p, r, 1.0);
            if e >= 0.0 {
                return;
            }
            let up = smoothstep(0.0, -1.1, e);
            c.h = WALL * up;
            let (tw, th) = (13.0, 6.6);
            let row = ((p.y - r.1) / th).floor();
            let shift = if row as i32 % 2 == 0 { 0.0 } else { 6.5 };
            let u = (p.x - r.0 + shift + 1.6).rem_euclid(tw);
            let v = p.y - r.1 - row * th;
            let gap = u.min(tw - u).min(v).min(th - v);
            let k = hash(
                ((p.x - r.0 + shift) / tw) as i32 + 7 * r.0 as i32,
                row as i32,
            );
            if e < -2.0 {
                c.h += -0.9 + 0.9 * smoothstep(0.25, 0.95, gap);
                let tile = vec3(0.23, 0.29, 0.42) * (0.88 + 0.24 * k);
                c.m = Mat {
                    color: if gap < 0.32 {
                        vec3(0.09, 0.10, 0.13)
                    } else {
                        tile
                    },
                    gloss: 0.62,
                    glow: 0.0,
                };
            } else {
                // A striped kerb round the top.
                let stripe = ((p.x + p.y) / 7.0).rem_euclid(1.0) < 0.5;
                c.m = if stripe {
                    mat(0.80, 0.56, 0.03, 0.45)
                } else {
                    mat(0.045, 0.045, 0.055, 0.45)
                };
            }
        });
    }

    /// Turn heights and materials into a picture, leaving off the margins.
    fn light(&self, left: usize, w: usize) -> Vec<u8> {
        let (sw, sh, s) = (self.w, self.h, self.scale);
        let at = |x: i32, y: i32| {
            let x = x.clamp(0, sw as i32 - 1) as usize;
            let y = y.clamp(0, sh as i32 - 1) as usize;
            y * sw + x
        };
        let l = light_dir();
        // Shadows: carry the height that blocks the light down and to the right, row by row.
        let dx = l.x / l.y;
        let fall = (1.0 + dx * dx).sqrt() / s * (l.z / vec2(l.x, l.y).length());
        let mut lit = vec![1.0f32; sw * sh];
        let mut above = vec![-99.0f32; sw];
        let mut here = vec![-99.0f32; sw];
        for y in 0..sh {
            for x in 0..sw {
                let from = x as f32 - dx;
                let i = from.floor();
                let f = from - i;
                let get = |i: f32| {
                    if i < 0.0 {
                        -99.0
                    } else {
                        above[(i as usize).min(sw - 1)]
                    }
                };
                let edge = get(i) * (1.0 - f) + get(i + 1.0) * f - fall;
                let h = self.cells[y * sw + x].h;
                lit[y * sw + x] = 1.0 - smoothstep(0.02, 0.9, edge - h);
                here[x] = edge.max(h);
            }
            std::mem::swap(&mut above, &mut here);
        }
        // The sun has some size: shadows are not cut with a knife, nor quite black.
        let lit = self.soften(&lit, (0.65 * s).round() as usize);
        // Corners: compare each height with the average around it.
        let near = self.blur((1.4 * s) as usize);
        let wide = self.blur((4.5 * s) as usize);

        let mut out = Vec::with_capacity(w * sh * 4);
        for y in 0..sh {
            for x in left..left + w {
                let c = &self.cells[y * sw + x];
                if c.alpha <= 0.0 {
                    out.extend([0; 4]);
                    continue;
                }
                let (xi, yi) = (x as i32, y as i32);
                let h = |dx: i32, dy: i32| {
                    let o = &self.cells[at(xi + dx, yi + dy)];
                    if o.alpha > 0.0 {
                        o.h
                    } else {
                        c.h - 1.0
                    }
                };
                let slope = vec2(h(1, 0) - h(-1, 0), h(0, 1) - h(0, -1)) * s * 0.5;
                let n = (-slope).clamp_length_max(2.2).extend(1.0).normalize();
                let i = y * sw + x;
                let hollow = (near[i] - c.h).max(0.0) * 0.16 + (wide[i] - c.h).max(0.0) * 0.07;
                let open = 1.0 - hollow.min(0.62);
                let shade = (0.16 + 0.84 * lit[i]) * (0.45 + 0.55 * open);
                let color = relight(&c.m, n, shade) * (0.35 + 0.65 * open);
                let color = color.clamp(Vec3::ZERO, Vec3::ONE) * c.alpha;
                for v in [color.x, color.y, color.z, c.alpha] {
                    out.push((v * 255.0 + 0.5) as u8);
                }
            }
        }
        out
    }

    /// The average height within `r` pixels each way.
    fn blur(&self, r: usize) -> Vec<f32> {
        // Tall walls would otherwise darken everything near them.
        let heights: Vec<f32> = self.cells.iter().map(|c| c.h.clamp(-9.0, 8.0)).collect();
        self.soften(&heights, r)
    }

    /// The average of `values` within `r` pixels each way.
    fn soften(&self, values: &[f32], r: usize) -> Vec<f32> {
        let (w, h) = (self.w, self.h);
        let mut pass = vec![0.0f32; w * h];
        let mut out = vec![0.0f32; w * h];
        let n = (2 * r + 1) as f32;
        for y in 0..h {
            let row = y * w;
            let mut sum: f32 = (0..=2 * r)
                .map(|k| values[row + k.saturating_sub(r).min(w - 1)])
                .sum();
            for x in 0..w {
                pass[row + x] = sum / n;
                sum += values[row + (x + r + 1).min(w - 1)] - values[row + x.saturating_sub(r)];
            }
        }
        for x in 0..w {
            let mut sum: f32 = (0..=2 * r)
                .map(|k| pass[k.saturating_sub(r).min(h - 1) * w + x])
                .sum();
            for y in 0..h {
                out[y * w + x] = sum / n;
                sum += pass[(y + r + 1).min(h - 1) * w + x] - pass[y.saturating_sub(r) * w + x];
            }
        }
        out
    }
}

/// The inside of a basin: small pale blue tiles, darkening with depth.
fn basin(p: Vec2, depth: f32) -> Mat {
    let tile = 3.4;
    let (u, v) = ((p.x / tile).rem_euclid(1.0), (p.y / tile).rem_euclid(1.0));
    let gap = u.min(1.0 - u).min(v).min(1.0 - v) * tile;
    let k = hash((p.x / tile).floor() as i32, (p.y / tile).floor() as i32);
    let mut m = mat(0.46, 0.60, 0.68, 0.5);
    if depth > 3.0 {
        m = m.shade(if gap < 0.26 { 0.62 } else { 0.90 + 0.16 * k });
    } else {
        m = mat(0.62, 0.65, 0.68, 0.6);
    }
    m
}

/// Roughly how far a point is from the edge of an oval.
fn oval_dist(q: Vec2, rx: f32, ry: f32) -> f32 {
    let k = vec2(q.x / rx, q.y / ry);
    let g = vec2(q.x / (rx * rx), q.y / (ry * ry)).length();
    let len = k.length();
    if g < 1e-5 {
        return -ry;
    }
    (len * (len - 1.0) / g).max(-ry)
}

fn grown(r: (f32, f32, f32, f32), by: f32) -> (f32, f32, f32, f32) {
    (r.0 - by, r.1 - by, r.2 + by * 2.0, r.3 + by * 2.0)
}

pub fn strips(l: &Layout) -> usize {
    (l.length / STRIP).ceil() as usize
}

/// Paint strip number `i` at `scale` pixels per unit.
pub fn paint(l: &Layout, i: usize, scale: f32) -> Strip {
    let x0 = i as f32 * STRIP;
    let w = (STRIP * scale).round() as usize;
    let left = (MARGIN * scale).round() as usize;
    let h = (HEIGHT * scale).round() as usize;
    let mut sheet = Sheet {
        l,
        scale,
        x0: x0 - left as f32 / scale,
        y0: TOP,
        w: w + left * 2,
        h,
        cells: Vec::new(),
    };
    // Most ships have gaps, and there is nothing to do there.
    let (from, to) = (x0 - 1.0, x0 + STRIP + 1.0);
    let used = l.sections.iter().any(|s| s.x1 > from && s.x0 < to)
        || l.gantries.iter().any(|g| g.1 > from && g.0 < to);
    if !used {
        return Strip {
            w,
            h,
            rgba: vec![0; w * h * 4],
        };
    }
    let empty = Cell {
        h: -30.0,
        m: mat(0.0, 0.0, 0.0, 0.0),
        alpha: 0.0,
    };
    sheet.cells = vec![empty; sheet.w * h];
    sheet.plating();
    for d in &l.decor {
        sheet.fit(d);
    }
    for &(x, y) in &l.ports {
        sheet.port(x, y);
    }
    sheet.runway();
    for &r in &l.walls {
        sheet.wall(r);
    }
    Strip {
        w,
        h,
        rgba: sheet.light(left, w),
    }
}
