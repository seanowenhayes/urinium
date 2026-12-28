//! Every solid thing in the game, as a model for the [ray marcher](super::sdf).
//!
//! Ships lie flat: x is forward, y is to starboard and z is up. Things that stand on the hull
//! have y up and z towards the viewer. Sizes are in units of the 320x200 screen. Nothing here
//! affects play; hitboxes live with the entities in [`scroll`](super::scroll).

use super::sdf::*;
use macroquad::prelude::{vec2, vec3, Vec2, Vec3};
use std::f32::consts::{PI, TAU};

const ENAMEL: Mat = mat(0.90, 0.92, 0.96, 0.55);
const RED: Mat = mat(0.80, 0.07, 0.06, 0.5);
const STEEL: Mat = mat(0.42, 0.46, 0.54, 0.6);
const DARK_STEEL: Mat = mat(0.15, 0.17, 0.22, 0.5);
const CHROME: Mat = mat(0.86, 0.90, 0.96, 1.0);
const NOZZLE: Mat = mat(0.10, 0.10, 0.13, 0.4);
const GLASS: Mat = mat(0.03, 0.16, 0.42, 0.75);
const HOT: Mat = glowing(1.0, 0.62, 0.20, 1.0);

fn turn(v: Vec2, angle: f32) -> Vec2 {
    let (s, c) = angle.sin_cos();
    vec2(v.x * c - v.y * s, v.x * s + v.y * c)
}

/// Turn a standing thing about its upright axis.
fn yaw(p: Vec3, angle: f32) -> Vec3 {
    let q = turn(vec2(p.x, p.z), angle);
    vec3(q.x, p.y, q.y)
}

/// Lean a standing thing over to the right.
fn lean(p: Vec3, angle: f32) -> Vec3 {
    let q = turn(vec2(p.x, p.y), angle);
    vec3(q.x, q.y, p.z)
}

fn mirror(p: Vec3) -> Vec3 {
    vec3(p.x, p.y.abs(), p.z)
}

/// A wing: a flat outline given thickness, thinning towards the tip and curving with `droop`.
fn wing(p: Vec3, outline: &[Vec2], thick: f32, span: f32, droop: f32) -> f32 {
    let t = (p.y / span).clamp(0.0, 1.0);
    let z = p.z + droop * t * t;
    let half = thick * (1.0 - 0.72 * t);
    let flat = polygon(vec2(p.x, p.y), outline) + 0.3;
    let up = z.abs() - half + 0.3;
    (flat.max(0.0).powi(2) + up.max(0.0).powi(2)).sqrt() + flat.max(up).min(0.0) - 0.3
}

// ---------------------------------------------------------------------------
// Ships
// ---------------------------------------------------------------------------

/// The player's ship: a manta ray's wings, two horns that are its guns, and twin engines.
pub struct Manta;

impl Manta {
    const WING: [Vec2; 9] = [
        Vec2::new(8.2, -0.5),
        Vec2::new(8.0, 2.4),
        Vec2::new(5.6, 4.6),
        Vec2::new(1.6, 6.6),
        Vec2::new(-3.2, 9.4),
        Vec2::new(-8.2, 10.4),
        Vec2::new(-6.2, 6.6),
        Vec2::new(-6.6, 3.6),
        Vec2::new(-7.4, -0.5),
    ];

    fn wings(p: Vec3) -> f32 {
        wing(p, &Self::WING, 1.15, 10.4, 1.3)
    }
    fn body(p: Vec3) -> f32 {
        ellipsoid(p, vec3(0.6, 0.0, 0.5), vec3(8.4, 2.5, 1.9))
    }
    fn horn(p: Vec3) -> f32 {
        taper(p, vec3(5.0, 3.2, 0.1), vec3(11.4, 2.7, 0.1), 1.0, 0.72)
    }
    fn muzzle(p: Vec3) -> f32 {
        capsule(p, vec3(10.6, 2.7, 0.1), vec3(12.4, 2.7, 0.1), 0.5)
    }
    fn canopy(p: Vec3) -> f32 {
        ellipsoid(p, vec3(3.4, 0.0, 1.7), vec3(3.3, 1.35, 1.25))
    }
    fn engine(p: Vec3) -> f32 {
        taper(p, vec3(-7.6, 2.4, 0.7), vec3(-1.4, 2.4, 0.6), 1.35, 1.0)
    }
    fn nozzle(p: Vec3) -> f32 {
        let q = p - vec3(-8.6, 2.4, 0.7);
        let r = vec2(q.y, q.z).length();
        ((r - 1.0).abs() - 0.28).max(q.x.abs() - 0.8)
    }
    fn core(p: Vec3) -> f32 {
        sphere(p, vec3(-8.0, 2.4, 0.7), 0.85)
    }
    fn fin(p: Vec3) -> f32 {
        // A small upright tail on each side, leaning out.
        let q = vec2(p.x, p.z);
        let outline = [
            vec2(-3.2, 0.6),
            vec2(-7.2, 3.6),
            vec2(-8.6, 3.6),
            vec2(-7.4, 0.4),
        ];
        let side = (p.y - 4.6 - p.z * 0.25).abs() - 0.24;
        polygon(q, &outline).max(side)
    }
}

impl Model for Manta {
    fn dist(&self, p: Vec3) -> f32 {
        let p = mirror(p);
        let hull = smin(Self::wings(p), Self::body(p), 1.6);
        let hull = smin(hull, Self::engine(p), 0.8);
        let hull = smin(hull, Self::horn(p), 0.7);
        hull.min(Self::muzzle(p))
            .min(Self::canopy(p))
            .min(Self::nozzle(p))
            .min(Self::core(p))
            .min(Self::fin(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let raw = p;
        let p = mirror(p);
        let e = 0.05;
        if Self::canopy(p) < e {
            // A frame across the glass.
            let frame = (p.x - 2.4).abs() < 0.16 || (p.x - 4.7).abs() < 0.14;
            return if frame { STEEL } else { GLASS };
        }
        if Self::core(p) < e {
            return HOT;
        }
        if Self::nozzle(p) < e {
            return NOZZLE;
        }
        if Self::muzzle(p) < e {
            return DARK_STEEL;
        }
        if Self::fin(p) < e {
            return if p.z > 2.7 { RED } else { ENAMEL };
        }
        // Red wingtips, edged with a thin white line and a dark one.
        let out = p.y + p.x * 0.18;
        if out > 7.6 {
            return RED;
        }
        if out > 7.3 {
            return DARK_STEEL;
        }
        if p.z < -0.35 {
            // The belly is plain grey plate.
            let seam = (p.x * 0.5 + 40.0).fract() < 0.10 || (p.y - 3.4).abs() < 0.12;
            return if seam { DARK_STEEL } else { STEEL };
        }
        let seam = 0.11;
        let panel = (p.y - 4.1).abs() < seam && p.x < 4.0
            || (p.x + 0.8 + (p.y - 3.0) * 0.35).abs() < seam && p.y > 1.9
            || (p.x + 4.6).abs() < seam && p.y > 3.6
            || (p.x - 6.6).abs() < seam;
        if panel {
            return ENAMEL.shade(0.42);
        }
        // Flaps and a badge, on one side only so that a roll reads as a roll.
        if p.x < -4.9 && p.y > 4.4 && p.y < 7.0 {
            return ENAMEL.shade(0.74);
        }
        if raw.y > 0.0 && (vec2(p.x + 2.6, p.y - 5.4)).length() < 0.75 {
            return mat(0.95, 0.72, 0.08, 0.5);
        }
        if p.y < 0.35 && p.x < -0.6 {
            return RED;
        }
        ENAMEL
    }
}

/// An enemy fighter with swept, cranked wings.
pub struct Fighter {
    pub paint: Mat,
    pub trim: Mat,
}

impl Fighter {
    const WING: [Vec2; 7] = [
        Vec2::new(4.6, -0.5),
        Vec2::new(2.8, 2.0),
        Vec2::new(-1.8, 5.6),
        Vec2::new(-3.6, 9.0),
        Vec2::new(-8.8, 9.6),
        Vec2::new(-5.8, 4.4),
        Vec2::new(-5.8, -0.5),
    ];
    fn wings(p: Vec3) -> f32 {
        wing(p, &Self::WING, 0.85, 9.6, -0.8)
    }
    fn body(p: Vec3) -> f32 {
        taper(p, vec3(-5.4, 0.0, 0.3), vec3(8.6, 0.0, 0.0), 2.1, 0.55)
    }
    fn canopy(p: Vec3) -> f32 {
        ellipsoid(p, vec3(2.2, 0.0, 1.5), vec3(2.5, 0.95, 1.0))
    }
    fn intake(p: Vec3) -> f32 {
        rbox(p, vec3(-0.6, 2.2, 0.4), vec3(2.4, 0.7, 0.9), 0.35)
    }
    fn core(p: Vec3) -> f32 {
        sphere(p, vec3(-7.0, 0.0, 0.3), 1.15)
    }
    fn nozzle(p: Vec3) -> f32 {
        let q = p - vec3(-7.2, 0.0, 0.3);
        ((vec2(q.y, q.z).length() - 1.5).abs() - 0.3).max(q.x.abs() - 0.9)
    }
    fn gun(p: Vec3) -> f32 {
        capsule(p, vec3(-3.0, 6.9, 0.5), vec3(1.6, 6.9, 0.5), 0.42)
    }
}

impl Model for Fighter {
    fn dist(&self, p: Vec3) -> f32 {
        let p = mirror(p);
        let hull = smin(Self::wings(p), Self::body(p), 1.2);
        smin(hull, Self::intake(p), 0.4)
            .min(Self::canopy(p))
            .min(Self::nozzle(p))
            .min(Self::core(p))
            .min(Self::gun(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let p = mirror(p);
        let e = 0.05;
        if Self::canopy(p) < e {
            return mat(0.55, 0.36, 0.03, 0.75);
        }
        if Self::core(p) < e {
            return HOT;
        }
        if Self::nozzle(p) < e || Self::gun(p) < e {
            return NOZZLE;
        }
        if Self::intake(p) < e && p.x > 1.2 {
            return NOZZLE;
        }
        if p.y > 4.9 && p.y < 5.9 {
            return self.trim;
        }
        let seam = (p.y - 3.2).abs() < 0.1 || (p.x + 3.6).abs() < 0.1 && p.y > 1.4;
        if seam {
            return self.paint.shade(0.4);
        }
        if p.x > 6.6 && p.y < 2.0 {
            return self.trim;
        }
        self.paint
    }
}

/// The elite hunter: a horned crescent around a single eye, looking forward.
pub struct Elite;

impl Elite {
    fn claw(p: Vec3) -> f32 {
        // An arc, tapering towards its point.
        let at = |i: usize| {
            let a = 0.5 + i as f32 * 0.31;
            let r = 0.28 + 1.75 * smoothstep(0.5, 1.7, a);
            (vec3(1.0 + a.cos() * 9.4, a.sin() * 8.2, 0.0), r)
        };
        let mut d = f32::MAX;
        for i in 0..7 {
            let ((a, ra), (b, rb)) = (at(i), at(i + 1));
            d = d.min(taper(p, a, b, ra, rb));
        }
        d
    }
    fn body(p: Vec3) -> f32 {
        ellipsoid(p, vec3(-1.4, 0.0, 0.2), vec3(6.0, 5.2, 2.6))
    }
    fn socket(p: Vec3) -> f32 {
        let q = p - vec3(1.6, 0.0, 2.3);
        let r = vec2(q.x, q.y).length();
        vec2(r - 2.95, q.z).length() - 0.7
    }
    fn eye(p: Vec3) -> f32 {
        sphere(p, vec3(1.6, 0.0, 1.5), 2.6)
    }
    fn rib(p: Vec3) -> f32 {
        // Three vents across the back.
        let i = ((p.x + 4.4) / 1.3).round().clamp(-1.0, 1.0);
        let q = vec2(
            p.x + 4.4 - i * 1.3,
            p.z - 2.15 + i * -0.18 + p.y * p.y * 0.05,
        );
        (q.length() - 0.36).max(p.y - 2.2)
    }
}

impl Model for Elite {
    fn dist(&self, p: Vec3) -> f32 {
        let p = mirror(p);
        smin(Self::claw(p), Self::body(p), 1.8)
            .min(Self::socket(p))
            .min(Self::eye(p))
            .min(Self::rib(p))
            .min(sphere(p, vec3(-7.0, 1.7, 0.3), 1.0))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let raw = p;
        let p = mirror(p);
        let e = 0.05;
        if Self::socket(p) < e {
            return CHROME;
        }
        if Self::eye(p) < e {
            let q = vec2((raw.x - 2.5) / 0.75, raw.y / 1.35);
            return if q.length() < 0.8 {
                mat(0.05, 0.0, 0.02, 0.7)
            } else if q.length() < 1.15 {
                glowing(1.0, 0.25, 0.05, 0.9)
            } else {
                glowing(0.95, 0.95, 0.30, 0.8)
            };
        }
        if sphere(p, vec3(-7.0, 1.7, 0.3), 1.0) < e {
            return HOT;
        }
        if Self::rib(p) < e {
            return DARK_STEEL;
        }
        const SHELL: Mat = mat(0.50, 0.05, 0.50, 0.62);
        if p.x > 5.4 {
            return mat(0.92, 0.88, 0.75, 0.5); // bone-white points
        }
        if (p.y - 5.6).abs() < 0.13 {
            return SHELL.shade(0.35);
        }
        SHELL
    }
}

/// A homing drone: a spiked steel mine around a hot core.
pub struct Drone;

impl Drone {
    fn spike(p: Vec3) -> f32 {
        let a = p.y.atan2(p.x);
        let step = TAU / 8.0;
        let q = turn(vec2(p.x, p.y), -((a / step).round() * step));
        taper(
            vec3(q.x, q.y, p.z),
            vec3(3.6, 0.0, 0.0),
            vec3(8.0, 0.0, 0.0),
            1.15,
            0.12,
        )
    }
    fn band(p: Vec3) -> f32 {
        vec2(vec2(p.x, p.y).length() - 4.4, p.z).length() - 0.85
    }
    fn lens(p: Vec3) -> f32 {
        ellipsoid(p, vec3(0.0, 0.0, 3.4), vec3(2.1, 2.1, 1.3))
    }
}

impl Model for Drone {
    fn dist(&self, p: Vec3) -> f32 {
        smin(sphere(p, Vec3::ZERO, 4.2), Self::spike(p), 0.5)
            .min(Self::band(p))
            .min(Self::lens(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let r = vec2(p.x, p.y).length();
        if Self::lens(p) < 0.05 {
            return if r < 1.0 {
                glowing(1.0, 0.92, 0.55, 1.0)
            } else {
                glowing(1.0, 0.32, 0.04, 0.95)
            };
        }
        if Self::band(p) < 0.05 {
            return CHROME;
        }
        if r > 6.4 {
            return RED;
        }
        mat(0.30, 0.33, 0.40, 0.7)
    }
}

/// A broken piece of glazed china, thrown out by explosions.
pub struct Shard(pub u32);

impl Model for Shard {
    fn dist(&self, p: Vec3) -> f32 {
        let k = self.0 as f32;
        let mut d = p.z.abs() - 0.7;
        for i in 0..5 {
            let a = i as f32 * TAU / 5.0 + (k * 2.3 + i as f32 * 1.7).sin() * 0.45;
            let r = 1.7 + (k * 1.1 + i as f32 * 2.9).sin() * 0.8;
            d = d.max(p.x * a.cos() + p.y * a.sin() - r + p.z * 0.25);
        }
        d * 0.9
    }

    fn paint(&self, p: Vec3) -> Mat {
        if p.z > 0.55 {
            mat(0.9, 0.9, 0.9, 0.6)
        } else {
            mat(0.55, 0.52, 0.50, 0.05)
        }
    }
}

/// A fuel rod, standing on end.
pub struct Rod;

impl Model for Rod {
    fn dist(&self, p: Vec3) -> f32 {
        // Lying along y on screen: this one is drawn from above.
        let q = vec3(p.x, p.y, p.z);
        drum(q, -13.0, 13.0, 1.7, 0.4)
            .min(drum(q, -16.0, -12.6, 2.6, 0.5))
            .min(drum(q, 12.6, 14.4, 2.3, 0.4))
            .min({
                let r = vec2(vec2(p.x, p.y + 17.2).length() - 1.6, p.z).length();
                r - 0.45
            })
    }

    fn paint(&self, p: Vec3) -> Mat {
        if p.y < -12.6 || p.y > 12.6 {
            return CHROME;
        }
        if ((p.y + 13.0) / 4.3).fract() < 0.13 {
            return STEEL;
        }
        let k = 1.0 - (p.x / 1.8).powi(2) * 0.5;
        glowing(0.25 * k, 1.0 * k, 0.42 * k, 0.9)
    }
}

// ---------------------------------------------------------------------------
// Bathroom fittings
// ---------------------------------------------------------------------------

/// A roll standing on end, with a loose sheet hanging off it.
pub struct ToiletPaper;

impl ToiletPaper {
    fn roll(p: Vec3) -> f32 {
        let hole = 2.0 - vec2(p.x, p.z).length();
        smax(drum(p, 0.0, 10.4, 6.3, 0.55), hole, 0.3)
    }
    fn tube(p: Vec3) -> f32 {
        let r = vec2(p.x, p.z).length();
        ((r - 1.95).abs() - 0.16).max((p.y - 5.2).abs() - 5.1)
    }
    /// The loose sheet: straight down from the edge of the roll, then curling along the deck.
    fn sheet(p: Vec3) -> f32 {
        let wave = (p.y * 0.55).sin() * 0.25;
        let hang = rbox(p, vec3(6.5 + wave, 5.4, 2.6), vec3(0.16, 4.8, 3.6), 0.12);
        let q = vec2(p.x - 8.2, p.y - 1.9);
        let bend = (q.length() - 1.75)
            .abs()
            .max(q.x)
            .max(q.y)
            .max((p.z - 2.6).abs() - 3.6)
            - 0.14;
        let ripple = 0.22 + (p.x * 0.9).sin() * 0.12;
        let floor = rbox(p, vec3(10.6, ripple, 2.6), vec3(2.6, 0.14, 3.6), 0.1);
        hang.min(bend).min(floor) * 0.85
    }
}

fn smax(a: f32, b: f32, k: f32) -> f32 {
    -smin(-a, -b, k)
}

impl Model for ToiletPaper {
    fn dist(&self, p: Vec3) -> f32 {
        let q = yaw(p, -0.55);
        Self::roll(p).min(Self::tube(p)).min(Self::sheet(q))
    }

    fn paint(&self, p: Vec3) -> Mat {
        const PAPER: Mat = mat(0.93, 0.93, 0.95, 0.06);
        let r = vec2(p.x, p.z).length();
        if r < 2.2 {
            return mat(0.50, 0.34, 0.19, 0.05);
        }
        let q = yaw(p, -0.55);
        if Self::sheet(q) < 0.05 {
            // Perforations, and quilting.
            let tear = (q.y - 5.6).abs() < 0.13 && (q.z * 1.3).fract().abs() < 0.6;
            let quilt = ((q.y + q.z) * 1.1)
                .sin()
                .abs()
                .min(((q.y - q.z) * 1.1).sin().abs());
            return PAPER.shade(if tear {
                0.55
            } else {
                0.90 + 0.10 * smoothstep(0.0, 0.3, quilt)
            });
        }
        if p.y > 10.1 {
            // The wound layers.
            let a = p.z.atan2(p.x) / TAU;
            let layer = ((r * 1.7 + a).fract() - 0.5).abs();
            return PAPER.shade(0.80 + 0.40 * layer);
        }
        let a = p.z.atan2(p.x) * 6.3;
        let quilt = ((p.y + a) * 1.1)
            .sin()
            .abs()
            .min(((p.y - a) * 1.1).sin().abs());
        PAPER.shade(0.86 + 0.14 * smoothstep(0.0, 0.3, quilt))
    }
}

pub struct RubberDuck;

impl RubberDuck {
    fn pose(p: Vec3) -> Vec3 {
        // Turned so that it faces left and a little towards us.
        yaw(p, PI + 0.55)
    }
    fn beak(p: Vec3) -> f32 {
        let top = ellipsoid(p, vec3(7.2, 10.0, 0.0), vec3(2.6, 0.75, 1.9));
        let low = ellipsoid(p, vec3(6.6, 9.2, 0.0), vec3(1.9, 0.55, 1.5));
        smin(top, low, 0.2)
    }
    fn wing(p: Vec3) -> f32 {
        let q = vec3(p.x, p.y, p.z.abs());
        let a = ellipsoid(q, vec3(-1.6, 4.4, 4.9), vec3(3.9, 2.4, 1.3));
        smin(a, sphere(q, vec3(-5.0, 5.8, 4.6), 0.9), 1.6)
    }
    fn body(p: Vec3) -> f32 {
        let hull = ellipsoid(p, vec3(-0.6, 3.6, 0.0), vec3(6.9, 4.2, 5.3));
        let tail = taper(p, vec3(-4.6, 4.8, 0.0), vec3(-8.2, 8.0, 0.0), 2.4, 0.5);
        let neck = sphere(p, vec3(2.8, 7.0, 0.0), 2.8);
        let head = sphere(p, vec3(3.6, 10.4, 0.0), 3.9);
        let d = smin(hull, tail, 2.2);
        smin(smin(d, neck, 1.8), head, 0.7).max(-p.y)
    }
    fn eye(p: Vec3) -> f32 {
        sphere(vec3(p.x, p.y, p.z.abs()), vec3(6.0, 11.6, 2.25), 0.95)
    }
}

impl Model for RubberDuck {
    fn dist(&self, p: Vec3) -> f32 {
        let p = Self::pose(p);
        smin(Self::body(p), Self::wing(p), 0.5)
            .min(Self::beak(p))
            .min(Self::eye(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let p = Self::pose(p);
        if Self::eye(p) < 0.04 {
            return mat(0.02, 0.02, 0.03, 0.7);
        }
        if Self::beak(p) < 0.04 {
            return mat(0.95, 0.30, 0.02, 0.5);
        }
        // Light glows through the thin rubber a little.
        Mat {
            glow: 0.12,
            ..mat(1.0, 0.74, 0.03, 0.5)
        }
    }
}

/// An aerosol can.
pub struct AirFreshener;

impl AirFreshener {
    fn can(p: Vec3) -> f32 {
        drum(p, 0.4, 11.0, 4.0, 0.3)
    }
    fn dome(p: Vec3) -> f32 {
        let q = vec2(vec2(p.x, p.z).length(), p.y - 10.8);
        (q * vec2(1.0, 1.7)).length() / 1.4 - 3.75 / 1.4
    }
    fn rims(p: Vec3) -> f32 {
        let r = vec2(p.x, p.z).length();
        let low = vec2(r - 4.0, p.y - 0.5).length() - 0.42;
        let top = vec2(r - 3.9, p.y - 11.0).length() - 0.4;
        low.min(top)
    }
    fn cap(p: Vec3) -> f32 {
        let button = drum(p, 12.8, 15.4, 1.55, 0.45);
        let stem = drum(p, 12.0, 13.4, 2.1, 0.2);
        button.min(stem)
    }
    fn hole(p: Vec3) -> f32 {
        let q = yaw(p, 0.75);
        sphere(q, vec3(-1.5, 14.5, 0.0), 0.42)
    }
}

impl Model for AirFreshener {
    fn dist(&self, p: Vec3) -> f32 {
        Self::can(p)
            .min(Self::dome(p))
            .min(Self::rims(p))
            .min(Self::cap(p))
            .min(Self::hole(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        if Self::rims(p) < 0.04 || Self::dome(p) < 0.04 && p.y > 11.0 {
            return CHROME;
        }
        if Self::hole(p) < 0.04 {
            return mat(0.03, 0.03, 0.04, 0.2);
        }
        if Self::cap(p) < 0.04 {
            return ENAMEL;
        }
        // The label, wrapped round the can.
        let a = p.x.atan2(p.z) * 4.0;
        let flower = vec2(a, p.y - 5.4);
        let petal = 2.05 + 0.65 * (flower.y.atan2(flower.x) * 5.0).cos();
        if flower.length() < 0.95 {
            return mat(1.0, 0.76, 0.05, 0.5);
        }
        if flower.length() < petal {
            return mat(0.92, 0.18, 0.48, 0.5);
        }
        if (p.y - 5.4).abs() < 3.3 {
            return mat(0.92, 0.97, 0.93, 0.5);
        }
        if (p.y - 5.4).abs() < 3.8 {
            return mat(0.95, 0.80, 0.15, 0.6);
        }
        mat(0.03, 0.50, 0.24, 0.6)
    }
}

pub struct Plunger;

impl Plunger {
    fn pose(p: Vec3) -> Vec3 {
        lean(p, 0.13)
    }
    fn cup(p: Vec3) -> f32 {
        // A bell: a wide lip, a waist and a shoulder up to the handle.
        let r = vec2(p.x, p.z).length();
        let q = vec2(r, p.y);
        let bell = {
            let e = vec2(r / 5.6, (p.y - 1.0) / 5.4);
            ((e.length() - 1.0) * 5.2).max(0.6 - p.y)
        };
        let lip = (q - vec2(5.7, 0.75)).length() - 0.8;
        let step = (q - vec2(3.6, 5.0)).length() - 0.55;
        let neck = drum(p, 5.0, 8.4, 1.75, 0.4);
        smin(smin(smin(bell, lip, 0.6), step, 0.4), neck, 1.2)
    }
    fn handle(p: Vec3) -> f32 {
        taper(p, vec3(0.0, 7.0, 0.0), vec3(0.0, 21.0, 0.0), 1.05, 0.95).min(sphere(
            p,
            vec3(0.0, 21.2, 0.0),
            1.35,
        ))
    }
}

impl Model for Plunger {
    fn dist(&self, p: Vec3) -> f32 {
        let p = Self::pose(p);
        Self::cup(p).min(Self::handle(p)) * 0.95
    }

    fn paint(&self, p: Vec3) -> Mat {
        let p = Self::pose(p);
        if Self::handle(p) < Self::cup(p) {
            if p.y > 19.6 {
                return RED;
            }
            let grain = (p.x * 9.0 + (p.y * 0.8).sin() * 1.4).sin() * 0.10
                + (p.x * 23.0 + p.y * 0.6).sin() * 0.05;
            return mat(0.68, 0.42, 0.17, 0.35).shade(0.95 + grain);
        }
        mat(0.62, 0.07, 0.04, 0.45)
    }
}

/// A brush standing on its bristles, leaning over.
pub struct ToiletBrush;

impl ToiletBrush {
    fn pose(p: Vec3) -> Vec3 {
        lean(p, 0.30)
    }
    fn bristles(p: Vec3) -> f32 {
        let core = ellipsoid(p, vec3(0.0, 4.2, 0.0), vec3(4.7, 4.6, 4.7));
        let a = p.z.atan2(p.x);
        let tuft = (a * 11.0 + (p.y * 1.9).floor() * 1.7).sin() * (p.y * 1.9 * PI).sin().abs();
        core * 0.7 - tuft * 0.24
    }
    fn stem(p: Vec3) -> f32 {
        taper(p, vec3(0.0, 8.6, 0.0), vec3(0.0, 15.0, 0.0), 0.85, 0.7)
    }
    fn collar(p: Vec3) -> f32 {
        frustum(p, 8.6, 10.8, 2.5, 1.2) - 0.35
    }
    fn grip(p: Vec3) -> f32 {
        let g = taper(p, vec3(0.0, 15.4, 0.0), vec3(0.0, 20.8, 0.0), 1.05, 1.55);
        // A hole to hang it up by.
        let q = vec2(p.x, p.y - 21.0);
        smax(g, 0.6 - q.length(), 0.25)
    }
}

impl Model for ToiletBrush {
    fn dist(&self, p: Vec3) -> f32 {
        let p = Self::pose(p);
        Self::bristles(p)
            .min(Self::stem(p))
            .min(Self::collar(p))
            .min(Self::grip(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let p = Self::pose(p);
        if Self::bristles(p) < 0.04 {
            let a = p.z.atan2(p.x);
            let hair = (a * 47.0 + p.y * 3.0).sin() * 0.10;
            // Paler towards the tips, dark in the gaps between tufts.
            let r = vec3(p.x, p.y - 4.4, p.z).length();
            let k = smoothstep(3.6, 5.0, r);
            return mat(0.86, 0.90, 0.95, 0.15).shade(0.45 + 0.55 * k + hair);
        }
        mat(0.04, 0.22, 0.68, 0.6)
    }
}

/// A domed cleaning robot.
pub struct ScrubberBot;

impl ScrubberBot {
    fn dome(p: Vec3) -> f32 {
        let d = ellipsoid(p, vec3(0.0, 3.0, 0.0), vec3(7.0, 7.4, 7.0));
        smax(d, 2.6 - p.y, 0.4)
    }
    fn skirt(p: Vec3) -> f32 {
        drum(p, 1.2, 3.4, 7.7, 0.6)
    }
    fn visor(p: Vec3) -> f32 {
        let shell = ellipsoid(p, vec3(0.0, 3.0, 0.0), vec3(7.35, 7.7, 7.35));
        let band = rbox(p, vec3(0.0, 6.0, 6.0), vec3(5.0, 1.4, 6.0), 0.9);
        smax(shell, band, 0.3)
    }
    fn mast(p: Vec3) -> f32 {
        capsule(p, vec3(2.8, 8.6, -1.5), vec3(4.4, 13.2, -1.5), 0.32)
    }
    fn lamp(p: Vec3) -> f32 {
        sphere(p, vec3(4.5, 13.6, -1.5), 1.05)
    }
}

impl Model for ScrubberBot {
    fn dist(&self, p: Vec3) -> f32 {
        Self::dome(p)
            .min(Self::skirt(p))
            .min(Self::visor(p))
            .min(Self::mast(p))
            .min(Self::lamp(p))
    }

    fn paint(&self, p: Vec3) -> Mat {
        if Self::visor(p) < 0.04 {
            return mat(0.02, 0.02, 0.04, 0.72);
        }
        if Self::lamp(p) < 0.04 {
            return mat(0.45, 0.03, 0.03, 0.7);
        }
        if Self::mast(p) < 0.04 {
            return CHROME;
        }
        if Self::skirt(p) < 0.04 {
            // Hazard stripes round the bumper.
            let a = p.x.atan2(p.z) * 7.7;
            let stripe = ((a + p.y * 1.2) / 2.6).rem_euclid(1.0) < 0.5;
            return if stripe {
                mat(0.90, 0.62, 0.02, 0.5)
            } else {
                mat(0.05, 0.05, 0.06, 0.4)
            };
        }
        if (p.x.abs() - 3.4).abs() < 0.12 {
            return mat(0.25, 0.32, 0.38, 0.5);
        }
        mat(0.62, 0.74, 0.80, 0.62)
    }
}

/// A shard of something other than china.
pub struct Scrap(pub u32, pub Mat);

impl Model for Scrap {
    fn dist(&self, p: Vec3) -> f32 {
        Shard(self.0).dist(p)
    }

    fn paint(&self, _: Vec3) -> Mat {
        self.1
    }
}

/// One of the robot's spinning brushes, seen from above.
pub struct SpinBrush;

impl Model for SpinBrush {
    fn dist(&self, p: Vec3) -> f32 {
        let r = vec2(p.x, p.y).length();
        let a = p.y.atan2(p.x);
        let edge = 3.1 + 0.75 * (a * 9.0).sin();
        ((r - edge) * 0.5)
            .max(p.z.abs() - 0.6)
            .min(sphere(p, Vec3::ZERO, 1.2))
    }

    fn paint(&self, p: Vec3) -> Mat {
        let r = vec2(p.x, p.y).length();
        if r < 1.25 {
            STEEL
        } else {
            mat(0.05, 0.45, 0.62, 0.15).shade(0.5 + 0.2 * r)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_drawn<M: Model>(name: &str, model: &M, view: View) {
        let b = bake(model, view, vec2(21.0, 21.0), 2.0, 0.4);
        let solid = b.color.iter().filter(|c| c[3] > 0.9).count();
        assert!(solid > 20, "{name} is empty");
        let all = b.color.iter().chain(&b.normal).flatten();
        assert!(all.clone().all(|v| v.is_finite()), "{name} has bad pixels");
        // Nothing may touch the edge of its picture, or it would look cut off.
        let rim = (0..b.w).flat_map(|i| [i, (b.h - 1) * b.w + i]);
        let rim = rim.chain((0..b.h).flat_map(|j| [j * b.w, j * b.w + b.w - 1]));
        assert!(
            rim.into_iter().all(|i| b.color[i][3] < 0.02),
            "{name} is cut off"
        );
    }

    #[test]
    fn every_model_is_drawn_whole() {
        let above = View::Above { roll: 0.0 };
        is_drawn("manta", &Manta, above);
        let paint = RED;
        is_drawn(
            "fighter",
            &Fighter {
                paint,
                trim: ENAMEL,
            },
            above,
        );
        is_drawn("elite", &Elite, above);
        is_drawn("drone", &Drone, above);
        is_drawn("shard", &Shard(1), above);
        is_drawn("rod", &Rod, above);
        is_drawn("spin brush", &SpinBrush, above);
        is_drawn("paper", &ToiletPaper, View::Standing);
        is_drawn("duck", &RubberDuck, View::Standing);
        is_drawn("can", &AirFreshener, View::Standing);
        is_drawn("plunger", &Plunger, View::Standing);
        is_drawn("brush", &ToiletBrush, View::Standing);
        is_drawn("bot", &ScrubberBot, View::Standing);
    }
}
