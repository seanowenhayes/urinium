//! A small ray marcher that turns solid models into sprites when the game loads.
//!
//! Models are signed distance functions. Each one is rendered once from straight above (or, for
//! things standing on the hull, from a tilt) into two images: its colours, and the direction its
//! surface faces. [`gfx`](super::gfx) lights them as they are drawn, so a sprite can be turned or
//! mirrored and the light still comes from the top left.

use macroquad::prelude::{vec2, vec3, Vec2, Vec3};

/// What a surface is made of.
#[derive(Clone, Copy, Debug)]
pub struct Mat {
    pub color: Vec3,
    /// 0 is matt, about 0.5 is glazed, above 0.8 is polished metal.
    pub gloss: f32,
    /// How much it glows by itself.
    pub glow: f32,
}

pub const fn mat(r: f32, g: f32, b: f32, gloss: f32) -> Mat {
    Mat {
        color: Vec3::new(r, g, b),
        gloss,
        glow: 0.0,
    }
}

pub const fn glowing(r: f32, g: f32, b: f32, glow: f32) -> Mat {
    Mat {
        color: Vec3::new(r, g, b),
        gloss: 0.1,
        glow,
    }
}

impl Mat {
    pub fn shade(self, k: f32) -> Self {
        Self {
            color: self.color * k,
            ..self
        }
    }
}

/// A solid thing: how far a point is from its surface, and what the surface there is made of.
pub trait Model {
    fn dist(&self, p: Vec3) -> f32;
    fn paint(&self, p: Vec3) -> Mat;
}

// ---------------------------------------------------------------------------
// Shapes
// ---------------------------------------------------------------------------

pub fn sphere(p: Vec3, c: Vec3, r: f32) -> f32 {
    (p - c).length() - r
}

pub fn ellipsoid(p: Vec3, c: Vec3, r: Vec3) -> f32 {
    let q = p - c;
    let k0 = (q / r).length();
    let k1 = (q / (r * r)).length();
    if k1 < 1e-6 {
        return -r.min_element();
    }
    k0 * (k0 - 1.0) / k1
}

/// A box with rounded edges, given by its centre and half its size.
pub fn rbox(p: Vec3, c: Vec3, half: Vec3, round: f32) -> f32 {
    let q = (p - c).abs() - half + Vec3::splat(round);
    q.max(Vec3::ZERO).length() + q.max_element().min(0.0) - round
}

pub fn capsule(p: Vec3, a: Vec3, b: Vec3, r: f32) -> f32 {
    taper(p, a, b, r, r)
}

/// A capsule whose radius changes from one end to the other.
pub fn taper(p: Vec3, a: Vec3, b: Vec3, ra: f32, rb: f32) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.length_squared()).clamp(0.0, 1.0);
    (pa - ba * h).length() - (ra + (rb - ra) * h)
}

/// A cylinder standing on `y`, from `lo` to `hi`, with rounded rims.
pub fn drum(p: Vec3, lo: f32, hi: f32, r: f32, round: f32) -> f32 {
    let q = vec2(
        vec2(p.x, p.z).length() - r + round,
        (p.y - (lo + hi) * 0.5).abs() - (hi - lo) * 0.5 + round,
    );
    q.max(Vec2::ZERO).length() + q.max_element().min(0.0) - round
}

/// A cone frustum standing on `y`.
pub fn frustum(p: Vec3, lo: f32, hi: f32, r_lo: f32, r_hi: f32) -> f32 {
    let t = ((p.y - lo) / (hi - lo)).clamp(0.0, 1.0);
    let r = r_lo + (r_hi - r_lo) * t;
    let slope = (r_hi - r_lo) / (hi - lo);
    let side = (vec2(p.x, p.z).length() - r) / (1.0 + slope * slope).sqrt();
    let cap = (p.y - (lo + hi) * 0.5).abs() - (hi - lo) * 0.5;
    side.max(cap)
}

pub fn segment2(p: Vec2, a: Vec2, b: Vec2) -> f32 {
    let (pa, ba) = (p - a, b - a);
    let h = (pa.dot(ba) / ba.length_squared().max(1e-9)).clamp(0.0, 1.0);
    (pa - ba * h).length()
}

/// Distance to the edge of a flat polygon, negative inside.
pub fn polygon(p: Vec2, pts: &[Vec2]) -> f32 {
    let mut d = f32::MAX;
    let mut inside = false;
    let mut b = pts[pts.len() - 1];
    for &a in pts {
        d = d.min(segment2(p, a, b));
        if (a.y > p.y) != (b.y > p.y) && p.x < (b.x - a.x) * (p.y - a.y) / (b.y - a.y) + a.x {
            inside = !inside;
        }
        b = a;
    }
    if inside {
        -d
    } else {
        d
    }
}

/// Join two shapes with a fillet of about `k` between them.
pub fn smin(a: f32, b: f32, k: f32) -> f32 {
    let h = (k - (a - b).abs()).max(0.0) / k;
    a.min(b) - h * h * k * 0.25
}

pub fn smoothstep(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

// ---------------------------------------------------------------------------
// Light
// ---------------------------------------------------------------------------

/// Where the light is, on screen: up, to the left and in front.
pub fn light_dir() -> Vec3 {
    vec3(-0.52, -0.56, 0.645)
}

/// What a polished surface facing `n` reflects: a bright room with a dark floor.
fn room(n: Vec3) -> f32 {
    let up = -n.y * 0.8 - n.x * 0.35;
    let window = smoothstep(0.25, 0.5, up) * (1.0 - 0.45 * smoothstep(0.72, 0.9, up));
    let floor = smoothstep(0.05, -0.35, up) * 0.35 + smoothstep(-0.55, -0.95, up) * 0.35;
    0.30 + window * 0.95 + floor + 0.25 * n.z * n.z
}

/// Light a surface facing `n` (x right, y down, z to the viewer). `lit` is how much of the
/// direct light reaches it. The sprite shader in `gfx.rs` does the same sum.
pub fn relight(m: &Mat, n: Vec3, lit: f32) -> Vec3 {
    let l = light_dir();
    let diffuse = n.dot(l).max(0.0) * lit;
    let sky = 0.5 - 0.5 * n.y;
    let ambient = vec3(0.30, 0.33, 0.42) * (0.55 + 0.45 * sky) * (0.7 + 0.3 * n.z);
    let half = (l + Vec3::Z).normalize();
    let s = n.dot(half).max(0.0);
    let shine = (s.powf(12.0 + 90.0 * m.gloss) * 0.9 * m.gloss + s.powf(8.0) * 0.12 * m.gloss)
        * (0.15 + 0.85 * lit);
    let rim = (1.0 - n.z).max(0.0).powi(3) * 0.35 * m.gloss;
    // Light thrown back by the hull reaches the side facing away.
    let bounce = n.dot(vec3(0.25, 0.66, 0.71)).max(0.0);
    let mut c =
        m.color * (ambient + vec3(1.0, 0.96, 0.89) * diffuse + vec3(0.34, 0.33, 0.33) * bounce);
    let metal = smoothstep(0.75, 0.9, m.gloss);
    let mirror = m.color * room(n) * (0.45 + 0.55 * lit);
    c = c.lerp(mirror, metal * 0.85);
    c += vec3(1.0, 0.98, 0.94) * shine + vec3(0.55, 0.7, 1.0) * rim;
    c.lerp(m.color * 1.25, m.glow.min(1.0))
}

// ---------------------------------------------------------------------------
// Rendering
// ---------------------------------------------------------------------------

/// Which way we look at a model.
#[derive(Clone, Copy)]
pub enum View {
    /// Straight down on something lying flat: x right, y down the screen, z up. The model is
    /// first rolled about its x axis by this angle.
    Above { roll: f32 },
    /// From the front and above, at something standing on the hull: x right, y up, z towards us.
    Standing,
}

/// How far above the horizon we look down from at things that stand on the hull.
const ELEVATION: f32 = 0.80;

/// How far below a sprite's middle a standing thing's foot is.
const FOOT: f32 = 5.0;

/// A rendered model. Both images are multiplied by their coverage, so they filter cleanly.
pub struct Baked {
    pub w: usize,
    pub h: usize,
    /// Where the model's origin is, in pixels.
    pub origin: Vec2,
    /// Red, green, blue, coverage.
    pub color: Vec<[f32; 4]>,
    /// Direction faced in x and y (halfway is flat), glow, gloss.
    pub normal: Vec<[f32; 4]>,
}

#[derive(Clone, Copy)]
struct Sample {
    color: Vec3,
    alpha: f32,
    normal: Vec3,
    glow: f32,
    gloss: f32,
    solid: bool,
}

const EMPTY: Sample = Sample {
    color: Vec3::ZERO,
    alpha: 0.0,
    normal: Vec3::Z,
    glow: 0.0,
    gloss: 0.0,
    solid: false,
};

struct Eye {
    right: Vec3,
    down: Vec3,
    toward: Vec3,
    /// The light, in the model's own space.
    light: Vec3,
    ground: bool,
}

impl Eye {
    fn new(view: View) -> Self {
        let l = light_dir();
        match view {
            View::Above { roll } => {
                let (s, c) = roll.sin_cos();
                let down = vec3(0.0, c, s);
                let toward = vec3(0.0, -s, c);
                Self {
                    right: Vec3::X,
                    down,
                    toward,
                    light: Vec3::X * l.x + down * l.y + toward * l.z,
                    ground: false,
                }
            }
            View::Standing => {
                let (s, c) = ELEVATION.sin_cos();
                Self {
                    right: Vec3::X,
                    down: vec3(0.0, -c, s),
                    toward: vec3(0.0, s, c),
                    // The deck is what the light falls on, so shadows match the hull's.
                    light: vec3(l.x, 1.05, l.y).normalize(),
                    ground: true,
                }
            }
        }
    }

    fn look<M: Model>(&self, model: &M, at: Vec2) -> Sample {
        let (far, near) = if self.ground {
            (26.0, 26.0)
        } else {
            (13.0, 13.0)
        };
        let start = self.right * at.x + self.down * at.y + self.toward * far;
        let mut t = 0.0;
        let mut p = start;
        let mut hit = false;
        for _ in 0..72 {
            p = start - self.toward * t;
            let d = model.dist(p);
            if d < 0.012 {
                hit = true;
                break;
            }
            t += d * 0.85;
            if t > far + near || (self.ground && p.y < -0.5) {
                break;
            }
        }
        if !hit {
            return if self.ground {
                self.shadow_on_deck(model, at)
            } else {
                EMPTY
            };
        }
        let e = 0.02;
        let d0 = model.dist(p);
        let n = vec3(
            model.dist(p + Vec3::X * e) - d0,
            model.dist(p + Vec3::Y * e) - d0,
            model.dist(p + Vec3::Z * e) - d0,
        )
        .normalize_or_zero();
        // Corners hold less light.
        let mut dark = 0.0;
        for (step, weight) in [(0.35, 0.9), (0.9, 0.5), (2.0, 0.22)] {
            dark += (step - model.dist(p + n * step)).max(0.0) * weight;
        }
        let mut open = (1.0 - dark * 0.6).clamp(0.4, 1.0);
        if self.ground {
            // The deck bounces light back, but blocks the sky low down.
            open *= 0.72 + 0.28 * smoothstep(0.0, 3.0, p.y);
        }
        let floor = if self.ground { 0.80 } else { 0.62 };
        let shadow = floor + (1.0 - floor) * march_shadow(model, p + n * 0.1, self.light, 14.0);
        let m = model.paint(p);
        let k = if m.glow > 0.5 { 1.0 } else { open * shadow };
        Sample {
            color: m.color * k,
            alpha: 1.0,
            normal: vec3(n.dot(self.right), n.dot(self.down), n.dot(self.toward)),
            glow: m.glow,
            gloss: m.gloss * (0.4 + 0.6 * open),
            solid: true,
        }
    }

    fn shadow_on_deck<M: Model>(&self, model: &M, at: Vec2) -> Sample {
        // Where this line of sight meets the deck.
        let p = vec3(at.x, 0.0, at.y / self.toward.y);
        let near = model.dist(p);
        if near > 26.0 {
            return EMPTY;
        }
        let blocked = 1.0 - march_shadow(model, p + Vec3::Y * 0.05, self.light, 6.0);
        let contact = (1.0 - near / 2.2).clamp(0.0, 1.0);
        let alpha = 1.0 - (1.0 - blocked * 0.42) * (1.0 - contact * contact * 0.45);
        Sample { alpha, ..EMPTY }
    }
}

/// How much light reaches a point: 1 in the open, 0 in full shadow. `sharp` sets how crisp the
/// shadow's edge is.
fn march_shadow<M: Model>(model: &M, from: Vec3, light: Vec3, sharp: f32) -> f32 {
    let mut t = 0.25;
    let mut lit: f32 = 1.0;
    for _ in 0..22 {
        let d = model.dist(from + light * t);
        if d < 0.02 {
            return 0.0;
        }
        lit = lit.min(sharp * d / t);
        t += d.clamp(0.2, 3.0);
        if t > 24.0 {
            break;
        }
    }
    lit.clamp(0.0, 1.0)
}

/// Dark edge drawn round every model so that it stands out on any hull.
const INK: Vec3 = Vec3::new(0.035, 0.035, 0.075);

/// Render a model that fits within `half` units each side of its origin.
pub fn bake<M: Model>(model: &M, view: View, half: Vec2, scale: f32, outline: f32) -> Baked {
    let eye = Eye::new(view);
    let w = (half.x * 2.0 * scale).ceil() as usize;
    let h = (half.y * 2.0 * scale).ceil() as usize;
    let origin = vec2(w as f32 * 0.5, h as f32 * 0.5);
    let foot = match view {
        View::Above { .. } => 0.0,
        View::Standing => FOOT,
    };
    let at = |x: f32, y: f32| (vec2(x, y) - origin) / scale - vec2(0.0, foot);

    let mut rough = vec![EMPTY; w * h];
    for y in 0..h {
        for x in 0..w {
            rough[y * w + x] = eye.look(model, at(x as f32 + 0.5, y as f32 + 0.5));
        }
    }

    // Look again, more closely, wherever neighbouring pixels disagree.
    let mut color = vec![[0.0f32; 4]; w * h];
    let mut normal = vec![[0.0f32; 4]; w * h];
    let mut cover = vec![0.0f32; w * h];
    for y in 0..h {
        for x in 0..w {
            let s = rough[y * w + x];
            let differs = |dx: i32, dy: i32| {
                let (nx, ny) = (x as i32 + dx, y as i32 + dy);
                if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                    return false;
                }
                let o = rough[ny as usize * w + nx as usize];
                o.solid != s.solid
                    || (s.solid
                        && (o.normal.dot(s.normal) < 0.9 || o.color.distance(s.color) > 0.08))
            };
            let edge = differs(-1, 0) || differs(1, 0) || differs(0, -1) || differs(0, 1);
            let mut add = |s: Sample, k: f32| {
                let i = y * w + x;
                let a = s.alpha * k;
                for (c, v) in color[i]
                    .iter_mut()
                    .zip([s.color.x, s.color.y, s.color.z, 1.0])
                {
                    *c += v * a;
                }
                let flat = [
                    s.normal.x * 0.5 + 0.5,
                    s.normal.y * 0.5 + 0.5,
                    s.glow,
                    s.gloss,
                ];
                for (c, v) in normal[i].iter_mut().zip(flat) {
                    *c += v * a;
                }
                if s.solid {
                    cover[i] += k;
                }
            };
            if edge {
                for (dx, dy) in [
                    (0.375, 0.125),
                    (0.875, 0.375),
                    (0.125, 0.625),
                    (0.625, 0.875),
                ] {
                    add(eye.look(model, at(x as f32 + dx, y as f32 + dy)), 0.25);
                }
            } else {
                add(s, 1.0);
            }
        }
    }

    // The outline goes underneath, spreading out from the solid part.
    if outline > 0.0 {
        let r = outline * scale;
        let reach = r.ceil() as i32 + 1;
        for y in 0..h as i32 {
            for x in 0..w as i32 {
                let i = y as usize * w + x as usize;
                if cover[i] >= 1.0 {
                    continue;
                }
                let mut ink: f32 = 0.0;
                for dy in -reach..=reach {
                    for dx in -reach..=reach {
                        let (nx, ny) = (x + dx, y + dy);
                        if nx < 0 || ny < 0 || nx >= w as i32 || ny >= h as i32 {
                            continue;
                        }
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        let k = (r + 0.5 - d).clamp(0.0, 1.0);
                        ink = ink.max(k * cover[ny as usize * w + nx as usize]);
                    }
                }
                let under = ink * 0.85 * (1.0 - color[i][3]);
                for (c, v) in color[i].iter_mut().zip([INK.x, INK.y, INK.z, 1.0]) {
                    *c += v * under;
                }
                for (c, v) in normal[i].iter_mut().zip([0.5, 0.5, 0.0, 0.0]) {
                    *c += v * under;
                }
            }
        }
    }
    Baked {
        w,
        h,
        origin,
        color,
        normal,
    }
}
