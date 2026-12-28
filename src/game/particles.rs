//! Fire, smoke, sparks and flying china.

use super::gfx::{Fx, Gfx, Pose, Sprite};
use super::rng::{Rng, RngState};
use macroquad::prelude::*;
use std::f32::consts::TAU;

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Flash,
    Ring,
    Fire,
    Smoke,
    Spark,
    Shard(usize),
    Drop,
    Mist,
}

struct Bit {
    kind: Kind,
    at: Vec2,
    v: Vec2,
    /// Fraction of its speed lost each second.
    drag: f32,
    age: f32,
    life: f32,
    size: f32,
    grow: f32,
    angle: f32,
    spin: f32,
    puff: usize,
    /// For debris, which colour of [`Sprite::Scrap`] it is, unless it is china.
    scrap: Option<usize>,
    alpha: f32,
}

pub struct Particles {
    bits: Vec<Bit>,
    rng: RngState,
}

const MAX_BITS: usize = 900;

fn mix(a: Vec3, b: Vec3, t: f32) -> Vec3 {
    a.lerp(b, t.clamp(0.0, 1.0))
}

fn tint(c: Vec3, a: f32) -> Color {
    Color::new(c.x.min(1.0), c.y.min(1.0), c.z.min(1.0), a.clamp(0.0, 1.0))
}

impl Particles {
    pub fn new() -> Self {
        Self {
            bits: Vec::new(),
            rng: RngState::seed_from_u64(0xB0B),
        }
    }

    pub fn clear(&mut self) {
        self.bits.clear();
    }

    fn r(&mut self, a: f32, b: f32) -> f32 {
        self.rng.gen_range(a..b)
    }

    fn push(&mut self, kind: Kind, at: Vec2, v: Vec2, life: f32, size: f32) -> &mut Bit {
        if self.bits.len() >= MAX_BITS {
            self.bits.swap_remove(0);
        }
        let angle = self.r(0.0, TAU);
        let spin = self.r(-1.2, 1.2);
        let puff = self.rng.gen_range(0usize..4);
        self.bits.push(Bit {
            kind,
            at,
            v,
            drag: 2.5,
            age: 0.0,
            life,
            size,
            grow: 0.0,
            angle,
            spin,
            puff,
            scrap: None,
            alpha: 1.0,
        });
        let last = self.bits.len() - 1;
        &mut self.bits[last]
    }

    fn fling(&mut self, slow: f32, fast: f32) -> Vec2 {
        let a = self.r(0.0, TAU);
        Vec2::from_angle(a) * self.r(slow, fast)
    }

    /// An explosion about `size` units across, carried along at `drift`.
    pub fn explode(&mut self, x: f32, y: f32, size: f32, drift: Vec2) {
        let at = vec2(x, y);
        self.push(Kind::Flash, at, drift, 0.16, size * 2.6);
        self.push(Kind::Ring, at, drift, 0.38, size * 0.5).grow = size * 4.6;
        for _ in 0..(5.0 + size * 0.5) as usize {
            let v = self.fling(size * 0.3, size * 2.6);
            let life = self.r(0.50, 1.05);
            let s = size * self.r(0.34, 0.62);
            let (tilt, spin) = (self.r(-0.5, 0.5), self.r(-0.35, 0.35));
            let b = self.push(Kind::Smoke, at + v * 0.05, v + drift * 0.5, life, s);
            // Nearly upright, or the light on it would come from the wrong side.
            (b.grow, b.drag, b.angle, b.spin) = (size * 0.55, 3.6, tilt, spin);
        }
        for _ in 0..(6.0 + size * 0.6) as usize {
            let v = self.fling(size * 0.2, size * 3.4);
            let life = self.r(0.24, 0.52);
            let s = size * self.r(0.30, 0.60);
            let b = self.push(Kind::Fire, at + v * 0.03, v + drift, life, s);
            (b.grow, b.drag, b.spin) = (size * 0.5, 5.0, 0.3);
        }
        for _ in 0..(8.0 + size * 0.9) as usize {
            let v = self.fling(size * 3.0, size * 11.0);
            let life = self.r(0.22, 0.62);
            let s = self.r(0.35, 0.75);
            self.push(Kind::Spark, at, v + drift, life, s).drag = 3.4;
        }
    }

    /// Pieces of a broken fitting.
    pub fn shards(&mut self, x: f32, y: f32, n: usize, scrap: Option<usize>) {
        for i in 0..n {
            let v = self.fling(25.0, 105.0);
            let life = self.r(0.5, 1.0);
            let size = self.r(0.55, 1.15);
            let spin = self.r(-14.0, 14.0);
            let b = self.push(Kind::Shard(i), vec2(x, y), v, life, size);
            (b.spin, b.scrap, b.drag) = (spin, scrap, 1.8);
        }
    }

    pub fn splash(&mut self, x: f32, y: f32) {
        for _ in 0..26 {
            let v = self.fling(14.0, 74.0);
            let life = self.r(0.25, 0.6);
            let size = self.r(0.5, 1.3);
            self.push(Kind::Drop, vec2(x, y), v, life, size);
        }
        for _ in 0..5 {
            let v = self.fling(4.0, 16.0);
            self.push(Kind::Mist, vec2(x, y), v, 0.7, 7.0).grow = 9.0;
        }
    }

    pub fn sparks(&mut self, x: f32, y: f32, n: usize, along: Vec2) {
        for _ in 0..n {
            let v = self.fling(20.0, 90.0) + along;
            let life = self.r(0.10, 0.28);
            self.push(Kind::Spark, vec2(x, y), v, life, 0.5);
        }
    }

    /// A wisp from something still burning.
    pub fn smoulder(&mut self, x: f32, y: f32) {
        let v = vec2(self.r(-2.0, 5.0), self.r(-13.0, -7.0));
        let life = self.r(0.9, 1.6);
        let b = self.push(Kind::Smoke, vec2(x, y), v, life, 2.2);
        (b.grow, b.drag, b.alpha) = (4.5, 0.3, 0.5);
    }

    pub fn mist(&mut self, x: f32, y: f32, v: Vec2) {
        let b = self.push(Kind::Mist, vec2(x, y), v, 0.8, 1.0);
        b.grow = 5.5;
        b.drag = 1.2;
    }

    pub fn update(&mut self, dt: f32) {
        for b in &mut self.bits {
            b.age += dt;
            b.at += b.v * dt;
            b.v *= 1.0 - (b.drag * dt).min(1.0);
            b.angle += b.spin * dt;
        }
        self.bits.retain(|b| b.age < b.life);
    }

    /// Light from explosions, falling on the hull.
    pub fn draw_on_hull(&self, g: &Gfx, camera_x: f32) {
        for b in &self.bits {
            if let Kind::Shard(_) = b.kind {
                // Its shadow, closing in as it falls.
                let t = b.age / b.life;
                let off = 5.0 * (1.0 - t);
                let c = Color::new(0.0, 0.0, 0.0, 0.42 * ((1.0 - t) * 4.0).min(1.0));
                let half = Vec2::splat(1.9 * b.size);
                g.shade_hull(b.at.x - camera_x + off, b.at.y + off * 1.2, half, c);
            }
        }
        for b in self.bits.iter().filter(|b| b.kind == Kind::Flash) {
            let k = 1.0 - b.age / b.life;
            let c = Color::new(1.0, 0.62, 0.25, 0.85 * k);
            g.light_hull(b.at.x - camera_x, b.at.y, b.size * 1.8, c);
        }
    }

    pub fn draw(&self, g: &Gfx, camera_x: f32) {
        // Smoke lies under fire, and sparks are over everything.
        for layer in 0..3 {
            for b in &self.bits {
                let mine = match b.kind {
                    Kind::Smoke | Kind::Mist => 0,
                    Kind::Fire | Kind::Shard(_) | Kind::Drop => 1,
                    Kind::Flash | Kind::Ring | Kind::Spark => 2,
                };
                let x = b.at.x - camera_x;
                if mine == layer && (-70.0..=390.0).contains(&x) {
                    b.draw(g, x);
                }
            }
        }
    }
}

impl Default for Particles {
    fn default() -> Self {
        Self::new()
    }
}

impl Bit {
    fn draw(&self, g: &Gfx, x: f32) {
        let y = self.at.y;
        let t = self.age / self.life;
        let ease = 1.0 - (1.0 - t) * (1.0 - t);
        let half = Vec2::splat(self.size + self.grow * ease);
        let puff = Fx::Puff(self.puff);
        match self.kind {
            Kind::Flash => {
                let k = (1.0 - t) * (1.0 - t);
                g.light(Fx::Glow, x, y, half, 0.0, tint(vec3(1.0, 0.72, 0.38), k));
                g.light(
                    Fx::Glow,
                    x,
                    y,
                    half * 0.45,
                    0.0,
                    tint(vec3(1.0, 0.95, 0.8), k),
                );
            }
            Kind::Ring => {
                let k = (1.0 - t).powi(2) * 0.55;
                g.light(Fx::Ring, x, y, half, 0.0, tint(vec3(1.0, 0.82, 0.6), k));
            }
            Kind::Fire => {
                // White hot, then yellow, orange and a sooty red.
                let hot = mix(vec3(1.0, 0.93, 0.70), vec3(1.0, 0.55, 0.10), t * 2.6);
                let c = mix(hot, vec3(0.34, 0.10, 0.05), (t - 0.38) * 1.8);
                let a = (1.0 - t).powf(0.7);
                g.paint(puff, x, y, half, self.angle, tint(c, a));
                g.light(puff, x, y, half * 0.8, self.angle, tint(c, a * 0.35));
            }
            Kind::Smoke => {
                let glow = mix(vec3(0.95, 0.42, 0.10), vec3(0.24, 0.22, 0.22), t * 4.5);
                let c = mix(glow, vec3(0.46, 0.46, 0.49), t);
                let a = (t * 9.0).min(1.0) * (1.0 - t).powf(1.3) * 0.72 * self.alpha;
                g.paint(puff, x, y, half, self.angle, tint(c, a));
            }
            Kind::Spark => {
                let v = self.v.length();
                let c = mix(vec3(1.0, 0.92, 0.65), vec3(1.0, 0.35, 0.05), t);
                let long = vec2(self.size * 1.4 + v * 0.028, self.size);
                g.light(
                    Fx::Streak,
                    x,
                    y,
                    long,
                    self.v.y.atan2(self.v.x),
                    tint(c, 1.0 - t * t),
                );
            }
            Kind::Shard(i) => {
                let pose = Pose {
                    angle: self.angle,
                    scale: self.size * (1.0 - t * 0.35),
                    alpha: ((1.0 - t) * 4.0).min(1.0),
                    ..Default::default()
                };
                let sprite = match self.scrap {
                    Some(color) => Sprite::Scrap(i, color),
                    None => Sprite::Shard(i),
                };
                g.sprite(sprite, x, y, pose);
            }
            Kind::Drop => {
                let s = Vec2::splat(self.size * (1.0 - t * 0.5));
                g.paint(
                    Fx::Disc,
                    x,
                    y,
                    s,
                    0.0,
                    tint(vec3(0.55, 0.82, 0.92), 0.8 * (1.0 - t)),
                );
                g.light(
                    Fx::Disc,
                    x - s.x * 0.3,
                    y - s.y * 0.3,
                    s * 0.4,
                    0.0,
                    tint(Vec3::ONE, 1.0 - t),
                );
            }
            Kind::Mist => {
                let a = (t * 6.0).min(1.0) * (1.0 - t) * 0.42;
                g.paint(puff, x, y, half, self.angle, tint(vec3(0.90, 0.96, 1.0), a));
            }
        }
    }
}
