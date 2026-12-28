//! Everything between the game and the graphics card: textures made at load time, the shaders
//! that light them, and simple calls to draw sprites, glows, water and text.
//!
//! The hull and all that stands on it go into a layer of their own first. Shadows darken that
//! layer without adding to it, so a ship's shadow slides over the deck and vanishes over open
//! space. When the ship blows up, the layer is eaten away by a shader.

use super::font;
use super::hull::{self, Strip};
use super::levels::{Layout, Pool};
use super::models::{self, AirFreshener, RubberDuck, ScrubberBot, ToiletBrush, ToiletPaper};
use super::sdf::{bake, light_dir, mat, relight, smoothstep, Baked, Mat, View};
use super::theme::Theme;
use macroquad::miniquad::{
    BlendFactor, BlendState, BlendValue, Equation, PipelineParams, UniformDesc, UniformType,
};
use macroquad::prelude::*;
use std::collections::VecDeque;
use std::f32::consts::{PI, TAU};
use std::sync::Arc;

pub const SCREEN_W: f32 = 320.0;
pub const SCREEN_H: f32 = 200.0;

/// Pictures of the Manta from level flight (0) to upside down (the last).
pub const MANTA_FRAMES: usize = 25;
const FIGHTER_FRAMES: usize = 6;
const SHARDS: usize = 4;
/// The colours that debris comes in: yellow, red, blue, green and purple.
const SCRAPS: [Mat; 5] = [
    mat(0.95, 0.62, 0.03, 0.5),
    mat(0.68, 0.05, 0.04, 0.5),
    mat(0.06, 0.20, 0.70, 0.5),
    mat(0.07, 0.46, 0.20, 0.5),
    mat(0.42, 0.06, 0.44, 0.5),
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sprite {
    Manta(usize),
    Fighter(usize),
    Parked,
    Elite,
    Drone,
    Shard(usize),
    Rod,
    Paper,
    Duck,
    Can,
    Plunger,
    Brush,
    Bot,
    SpinBrush,
    Life,
    /// A shape and a colour.
    Scrap(usize, usize),
}

impl Sprite {
    fn all() -> Vec<Sprite> {
        use Sprite::*;
        let mut v: Vec<Sprite> = (0..MANTA_FRAMES).map(Manta).collect();
        v.extend((0..FIGHTER_FRAMES).map(Fighter));
        v.extend((0..SHARDS).map(Shard));
        v.extend([
            Parked, Elite, Drone, Rod, Paper, Duck, Can, Plunger, Brush, Bot, SpinBrush, Life,
        ]);
        v.extend((0..SHARDS * SCRAPS.len()).map(|i| Scrap(i % SHARDS, i / SHARDS)));
        v
    }

    fn slot(self) -> usize {
        use Sprite::*;
        let base = MANTA_FRAMES + FIGHTER_FRAMES + SHARDS;
        match self {
            Manta(i) => i.min(MANTA_FRAMES - 1),
            Fighter(i) => MANTA_FRAMES + i.min(FIGHTER_FRAMES - 1),
            Shard(i) => MANTA_FRAMES + FIGHTER_FRAMES + i % SHARDS,
            Parked => base,
            Elite => base + 1,
            Drone => base + 2,
            Rod => base + 3,
            Paper => base + 4,
            Duck => base + 5,
            Can => base + 6,
            Plunger => base + 7,
            Brush => base + 8,
            Bot => base + 9,
            SpinBrush => base + 10,
            Life => base + 11,
            Scrap(i, color) => base + 12 + color % SCRAPS.len() * SHARDS + i % SHARDS,
        }
    }

    fn render(self, scale: f32) -> Baked {
        const BONE: Mat = mat(0.88, 0.86, 0.80, 0.4);
        let flat = View::Above { roll: 0.0 };
        let stand = View::Standing;
        let o = 0.42;
        match self {
            Sprite::Manta(i) => {
                let roll = i as f32 * PI / (MANTA_FRAMES - 1) as f32;
                bake(
                    &models::Manta,
                    View::Above { roll },
                    vec2(14.0, 11.8),
                    scale,
                    o,
                )
            }
            Sprite::Fighter(i) => {
                let m = models::Fighter {
                    paint: mat(0.70, 0.045, 0.05, 0.5),
                    trim: BONE,
                };
                let roll = i as f32 * 0.16;
                bake(&m, View::Above { roll }, vec2(10.5, 11.0), scale, o)
            }
            Sprite::Parked => {
                let m = models::Fighter {
                    paint: mat(0.86, 0.30, 0.03, 0.5),
                    trim: mat(0.08, 0.08, 0.10, 0.4),
                };
                bake(&m, flat, vec2(10.5, 11.0), scale, o)
            }
            Sprite::Elite => bake(&models::Elite, flat, vec2(12.5, 12.0), scale, o),
            Sprite::Drone => bake(&models::Drone, flat, vec2(9.5, 9.5), scale, o),
            Sprite::Shard(i) => bake(&models::Shard(i as u32), flat, vec2(4.0, 4.0), scale, 0.25),
            Sprite::Scrap(i, color) => {
                let m = models::Scrap(i as u32, SCRAPS[color]);
                bake(&m, flat, vec2(4.0, 4.0), scale, 0.25)
            }
            Sprite::Rod => bake(&models::Rod, flat, vec2(4.0, 21.0), scale, 0.3),
            Sprite::Paper => bake(&ToiletPaper, stand, vec2(19.0, 19.0), scale, o),
            Sprite::Duck => bake(&RubberDuck, stand, vec2(19.0, 18.0), scale, o),
            Sprite::Can => bake(&AirFreshener, stand, vec2(18.0, 18.0), scale, o),
            Sprite::Plunger => bake(&models::Plunger, stand, vec2(20.0, 19.0), scale, o),
            Sprite::Brush => bake(&ToiletBrush, stand, vec2(21.0, 19.0), scale, o),
            Sprite::Bot => bake(&ScrubberBot, stand, vec2(19.0, 18.0), scale, o),
            Sprite::SpinBrush => bake(&models::SpinBrush, flat, vec2(5.0, 5.0), scale, 0.3),
            Sprite::Life => bake(&models::Manta, flat, vec2(14.0, 11.8), scale * 0.5, 0.7),
        }
    }
}

/// How a sprite is placed.
#[derive(Clone, Copy)]
pub struct Pose {
    pub angle: f32,
    pub flip_x: bool,
    pub flip_y: bool,
    pub scale: f32,
    /// Extra squash along its length, for a ship pitching towards us.
    pub stretch: f32,
    pub alpha: f32,
    /// 1 turns the sprite white, for something that has just been hit.
    pub flash: f32,
}

impl Default for Pose {
    fn default() -> Self {
        Self {
            angle: 0.0,
            flip_x: false,
            flip_y: false,
            scale: 1.0,
            stretch: 1.0,
            alpha: 1.0,
            flash: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// Work done while loading
// ---------------------------------------------------------------------------

enum Job {
    Sprite(usize, Sprite, f32),
    Hull(Arc<Layout>, usize, f32),
    Space(Theme, usize, usize),
}

enum Done {
    Sprite(usize, Baked),
    Hull(usize, usize, Strip),
    Space(usize, usize, Vec<u8>),
}

impl Job {
    fn run(self) -> Done {
        match self {
            Job::Sprite(i, s, scale) => Done::Sprite(i, s.render(scale)),
            Job::Hull(l, i, scale) => Done::Hull(l.index, i, hull::paint(&l, i, scale)),
            Job::Space(t, index, band) => Done::Space(index, band, space_band(&t, index, band)),
        }
    }
}

/// Runs jobs on spare cores: threads on the desktop, web workers in the browser.
struct Workshop {
    #[cfg(target_arch = "wasm32")]
    queue: VecDeque<Job>,
    #[cfg(not(target_arch = "wasm32"))]
    queue: Arc<(std::sync::Mutex<VecDeque<Job>>, std::sync::Condvar)>,
    #[cfg(not(target_arch = "wasm32"))]
    done: std::sync::mpsc::Receiver<Done>,
}

/// Each worker in the browser runs a copy of the game that never starts, and only paints. Jobs
/// are sent as four numbers and come back as bytes.
#[cfg(target_arch = "wasm32")]
mod remote {
    use super::*;
    use std::cell::RefCell;

    // Provided by `web/index.html`.
    #[link(wasm_import_module = "env")]
    extern "C" {
        /// How many workers are free, or a negative number if there will never be any.
        pub fn js_work_slots() -> i32;
        pub fn js_work_send(kind: f32, a: f32, b: f32, scale: f32);
        /// The size of the next finished piece, or 0.
        pub fn js_work_size() -> usize;
        pub fn js_work_take(to: *mut u8);
    }

    const HEAD: usize = 7;

    impl Job {
        pub fn numbers(&self) -> [f32; 4] {
            match self {
                Job::Sprite(i, _, scale) => [0.0, *i as f32, 0.0, *scale],
                Job::Hull(l, i, scale) => [1.0, l.index as f32, *i as f32, *scale],
                Job::Space(_, index, band) => [2.0, *index as f32, *band as f32, 0.0],
            }
        }

        fn from_numbers([kind, a, b, scale]: [f32; 4]) -> Self {
            thread_local! {
                /// Neighbouring strips are of the same ship, so keep its plan.
                static PLAN: RefCell<Option<Arc<Layout>>> = const { RefCell::new(None) };
            }
            let (a, b) = (a as usize, b as usize);
            match kind as i32 {
                0 => Job::Sprite(a, Sprite::all()[a], scale),
                1 => PLAN.with_borrow_mut(|plan| {
                    if plan.as_ref().is_none_or(|p| p.index != a) {
                        let l = if a == ROOM {
                            super::super::levels::reactor(ROOM)
                        } else {
                            super::super::levels::build(a)
                        };
                        *plan = Some(Arc::new(l));
                    }
                    Job::Hull(Arc::clone(plan.as_ref().unwrap()), b, scale)
                }),
                _ => Job::Space(super::super::theme::theme_for(a), a, b),
            }
        }
    }

    impl Done {
        fn to_bytes(&self) -> Vec<u8> {
            let (head, body): ([usize; 5], Vec<u8>) = match self {
                Done::Sprite(i, b) => {
                    let all = b.color.iter().chain(&b.normal).flatten();
                    let bytes = all.map(|v| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
                    ([0, *i, 0, b.w, b.h], bytes.collect())
                }
                Done::Hull(index, i, s) => ([1, *index, *i, s.w, s.h], s.rgba.clone()),
                Done::Space(index, band, bytes) => ([2, *index, *band, 0, 0], bytes.clone()),
            };
            let origin = match self {
                Done::Sprite(_, b) => b.origin,
                _ => Vec2::ZERO,
            };
            let head = head.map(|v| v as f32);
            let mut out = Vec::with_capacity(HEAD * 4 + body.len());
            for v in head.iter().chain(&[origin.x, origin.y]) {
                out.extend(v.to_le_bytes());
            }
            out.extend(body);
            out
        }

        pub fn from_bytes(bytes: &[u8]) -> Self {
            let (head, body) = bytes.split_at(HEAD * 4);
            let v = |i: usize| f32::from_le_bytes([0, 1, 2, 3].map(|k| head[i * 4 + k]));
            let n = |i: usize| v(i) as usize;
            match n(0) {
                0 => {
                    let texels = |b: &[u8]| -> Vec<[f32; 4]> {
                        let four = b.as_chunks::<4>().0.iter();
                        four.map(|c| [0, 1, 2, 3].map(|k| f32::from(c[k]) / 255.0))
                            .collect()
                    };
                    let (color, normal) = body.split_at(body.len() / 2);
                    let baked = Baked {
                        w: n(3),
                        h: n(4),
                        origin: vec2(v(5), v(6)),
                        color: texels(color),
                        normal: texels(normal),
                    };
                    Done::Sprite(n(1), baked)
                }
                1 => {
                    let strip = Strip {
                        w: n(3),
                        h: n(4),
                        rgba: body.to_vec(),
                    };
                    Done::Hull(n(1), n(2), strip)
                }
                _ => Done::Space(n(1), n(2), body.to_vec()),
            }
        }
    }

    thread_local! {
        static RESULT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    }

    /// Called in a worker: do one job and say where the result is.
    #[no_mangle]
    pub extern "C" fn urinium_work(kind: f32, a: f32, b: f32, scale: f32) -> *const u8 {
        let done = Job::from_numbers([kind, a, b, scale]).run();
        RESULT.with_borrow_mut(|r| {
            *r = done.to_bytes();
            r.as_ptr()
        })
    }

    #[no_mangle]
    pub extern "C" fn urinium_work_size() -> usize {
        RESULT.with_borrow(Vec::len)
    }
}

#[cfg(target_arch = "wasm32")]
impl Workshop {
    fn new() -> Self {
        Self {
            queue: VecDeque::new(),
        }
    }
    fn add(&mut self, job: Job) {
        self.queue.push_back(job);
    }
    fn collect(&mut self) -> Vec<Done> {
        use remote::*;
        let mut out = Vec::new();
        let slots = unsafe { js_work_slots() };
        if slots < 0 {
            // No workers here, so do a little ourselves every frame.
            out.extend(self.queue.pop_front().map(Job::run));
            return out;
        }
        for job in self.queue.drain(..(slots as usize).min(self.queue.len())) {
            let [kind, a, b, scale] = job.numbers();
            unsafe { js_work_send(kind, a, b, scale) };
        }
        // Handing pictures to the graphics card takes time too: a few at once is plenty.
        while out.len() < 4 {
            let size = unsafe { js_work_size() };
            if size == 0 {
                break;
            }
            let mut bytes = vec![0; size];
            unsafe { js_work_take(bytes.as_mut_ptr()) };
            out.push(Done::from_bytes(&bytes));
        }
        out
    }
}

#[cfg(not(target_arch = "wasm32"))]
impl Workshop {
    fn new() -> Self {
        let queue: Arc<(std::sync::Mutex<VecDeque<Job>>, std::sync::Condvar)> = Arc::default();
        let (send, done) = std::sync::mpsc::channel();
        let cores = std::thread::available_parallelism().map_or(2, |n| n.get());
        for _ in 0..cores.saturating_sub(2).clamp(1, 6) {
            let (queue, send) = (Arc::clone(&queue), send.clone());
            std::thread::spawn(move || loop {
                let job = {
                    let Ok(mut jobs) = queue.0.lock() else { return };
                    loop {
                        if let Some(job) = jobs.pop_front() {
                            break job;
                        }
                        let Ok(woken) = queue.1.wait(jobs) else {
                            return;
                        };
                        jobs = woken;
                    }
                };
                if send.send(job.run()).is_err() {
                    return;
                }
            });
        }
        Self { queue, done }
    }
    fn add(&mut self, job: Job) {
        if let Ok(mut jobs) = self.queue.0.lock() {
            jobs.push_back(job);
        }
        self.queue.1.notify_one();
    }
    fn collect(&mut self) -> Vec<Done> {
        self.done.try_iter().collect()
    }
}

// ---------------------------------------------------------------------------
// Space
// ---------------------------------------------------------------------------

const SPACE_W: usize = 1380;
const SPACE_H: usize = 600;
const SPACE_BANDS: usize = 12;
/// Pixels per unit of the backdrop.
const SPACE_SCALE: f32 = 3.0;

/// Stars, most of them faint. None show through the planet.
fn stars(p: Vec2, index: usize) -> Vec3 {
    let mut sum = Vec3::ZERO;
    for (size, chance, bright) in [(5.0, 0.30, 0.35), (13.0, 0.34, 0.8), (41.0, 0.30, 1.5)] {
        let cell = (p / size).floor();
        let seed = |k: f32| {
            let v = (cell.x * 127.1 + cell.y * 311.7 + k * 74.7 + index as f32 * 19.3 + size).sin();
            (v * 43_758.547).fract().abs()
        };
        if seed(0.0) > chance {
            continue;
        }
        let at = (cell + vec2(0.15 + 0.7 * seed(1.0), 0.15 + 0.7 * seed(2.0))) * size;
        let r = (p - at).length();
        let glow = (-r * r * 9.0).exp() + (-r * r * 1.1).exp() * 0.10 * bright;
        let hue = vec3(0.75, 0.85, 1.0).lerp(vec3(1.0, 0.85, 0.66), seed(3.0));
        sum += hue * glow * bright * (0.25 + 0.75 * seed(4.0));
    }
    sum
}

/// A slice of the backdrop: gas clouds, and the planet this dreadnought orbits.
fn space_band(t: &Theme, index: usize, band: usize) -> Vec<u8> {
    let rows = SPACE_H / SPACE_BANDS;
    let k = index as f32;
    let base = vec3(t.space.r, t.space.g, t.space.b);
    let tint = vec3(t.hull.r, t.hull.g, t.hull.b);
    // Clouds in the opposite colour, so that the ship stands out against them.
    let cloud = vec3(0.10, 0.13, 0.26).lerp(vec3(1.0, 1.0, 1.0) - tint, 0.25);
    let planet = vec2(
        250.0 + 90.0 * (k * 2.1).sin(),
        150.0 - 110.0 * ((index % 3) as f32 * 0.5),
    );
    let radius = 96.0 + 26.0 * (k * 1.7).cos();
    let ground = vec3(0.35, 0.42, 0.55).lerp(tint, 0.30 + 0.2 * (k * 3.0).sin());
    let l = light_dir();
    let mut out = Vec::with_capacity(SPACE_W * rows * 4);
    for y in band * rows..(band + 1) * rows {
        for x in 0..SPACE_W {
            let p = vec2(x as f32, y as f32) / SPACE_SCALE;
            let q = p * 0.011 + vec2(k * 13.0, k * 5.0);
            let warp = hull::fbm(q.x * 2.0 + 5.0, q.y * 2.0);
            let gas = hull::fbm(q.x + warp * 1.6, q.y * 1.7 + warp);
            let wisp = smoothstep(0.42, 0.85, gas);
            let mut c = base * 0.55 + cloud * wisp * 0.32;
            let d = p - planet;
            let r = d.length() / radius;
            if r < 1.0 {
                let n = vec3(d.x, d.y, 0.0) / radius + Vec3::Z * (1.0 - r * r).sqrt();
                // Bands of weather, bent by the curve of the globe.
                let lat = n.y * 0.92 + n.x * 0.30;
                let lon = (n.x * 0.92 - n.y * 0.30) / (n.z + 0.35);
                let swirl = hull::fbm(lon * 2.2 + k, lat * 7.0);
                let belts = hull::fbm(lon * 0.5 + 3.0, lat * 9.0 + swirl * 1.8);
                let surface = ground * (0.50 + 0.75 * belts) + Vec3::splat(0.12) * (swirl - 0.4);
                let day = smoothstep(-0.12, 0.75, n.dot(l));
                let air = (1.0 - n.z).powi(3) * 0.7;
                let globe = surface * (0.02 + 0.52 * day) + vec3(0.35, 0.6, 1.0) * air * day * 0.8;
                let edge = ((1.0 - r) * radius * SPACE_SCALE).clamp(0.0, 1.0);
                c = c.lerp(globe, edge);
            } else {
                let halo = (-(r - 1.0) * 16.0).exp()
                    * smoothstep(-0.5, 0.8, d.dot(vec2(l.x, l.y)) / d.length());
                c += vec3(0.20, 0.36, 0.62) * halo * 0.4 + stars(p, index);
            }
            // A little grain, to stop smooth gradients showing steps.
            let grain = (hull::noise(x as f32 * 1.7 + 0.5, y as f32 * 1.7 + 0.5) - 0.5) * 0.008;
            for v in [c.x + grain, c.y + grain, c.z + grain] {
                out.push((v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8);
            }
            out.push(255);
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Shaders
// ---------------------------------------------------------------------------

const VERTEX: &str = r#"#version 100
attribute vec3 position;
attribute vec2 texcoord;
attribute vec4 color0;
varying highp vec2 uv;
varying lowp vec4 color;
uniform mat4 Model;
uniform mat4 Projection;
void main() {
    gl_Position = Projection * Model * vec4(position, 1);
    color = color0 / 255.0;
    uv = texcoord;
}"#;

/// Lights a sprite. The same sum as [`relight`].
const SPRITE: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
float room(vec3 n) {
    float up = -n.y * 0.8 - n.x * 0.35;
    float window = smoothstep(0.25, 0.5, up) * (1.0 - 0.45 * smoothstep(0.72, 0.9, up));
    float floor_ = (1.0 - smoothstep(-0.35, 0.05, up)) * 0.35 + (1.0 - smoothstep(-0.95, -0.55, up)) * 0.35;
    return 0.30 + window * 0.95 + floor_ + 0.25 * n.z * n.z;
}
void main() {
    vec4 a = texture2D(Texture, uv);
    if (a.a < 0.004) discard;
    vec4 g = texture2D(Texture, uv + vec2(0.0, 0.5)) / a.a;
    vec3 base = a.rgb / a.a;
    // The vertex colour carries the turn, a mirror flag, a white flash and the opacity.
    vec2 turn = color.rg * 2.0 - 1.0;
    float mirrored = step(0.5, color.b);
    float flash = clamp((color.b - mirrored * 0.5020) * 2.05, 0.0, 1.0);
    vec2 f = g.xy * 2.0 - 1.0;
    f.x *= 1.0 - 2.0 * mirrored;
    f = vec2(f.x * turn.x - f.y * turn.y, f.x * turn.y + f.y * turn.x);
    vec3 n = vec3(f, sqrt(max(0.0, 1.0 - dot(f, f))));
    float glow = g.b;
    float gloss = g.a;
    vec3 l = vec3(-0.52, -0.56, 0.645);
    float diffuse = max(dot(n, l), 0.0);
    float sky = 0.5 - 0.5 * n.y;
    vec3 ambient = vec3(0.30, 0.33, 0.42) * (0.55 + 0.45 * sky) * (0.7 + 0.3 * n.z);
    float s = max(dot(n, normalize(l + vec3(0.0, 0.0, 1.0))), 0.0);
    float shine = pow(s, 12.0 + 90.0 * gloss) * 0.9 * gloss + pow(s, 8.0) * 0.12 * gloss;
    float rim = pow(max(1.0 - n.z, 0.0), 3.0) * 0.35 * gloss;
    float bounce = max(dot(n, vec3(0.25, 0.66, 0.71)), 0.0);
    vec3 c = base * (ambient + vec3(1.0, 0.96, 0.89) * diffuse + vec3(0.34, 0.33, 0.33) * bounce);
    float metal = smoothstep(0.75, 0.9, gloss);
    c = mix(c, base * room(n), metal * 0.85);
    c += vec3(1.0, 0.98, 0.94) * shine + vec3(0.55, 0.7, 1.0) * rim;
    c = mix(c, base * 1.25, min(glow, 1.0));
    c = mix(c, vec3(1.0), flash);
    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0) * a.a * color.a;
}"#;

/// A sprite's outline as a soft dark shape. It dims what is there and adds nothing.
const SHADOW: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    // The colour carries how far to spread the edge, in texture terms.
    vec2 r = color.rg * 0.02;
    float a = 0.0;
    float sum = 0.0;
    vec2 dir = vec2(1.0, 0.0);
    for (int i = 0; i < 24; i++) {
        // A sunflower: evenly spread, with no rows or columns to show up as steps.
        float k = sqrt((float(i) + 0.5) / 24.0);
        float w = 1.0 - 0.75 * k * k;
        a += texture2D(Texture, uv + dir * r * k).a * w;
        sum += w;
        dir = vec2(dir.x * -0.73737 - dir.y * 0.67549, dir.x * 0.67549 + dir.y * -0.73737);
    }
    a /= sum;
    gl_FragColor = vec4(0.0, 0.0, 0.0, a * color.a);
}"#;

/// Plain textures with premultiplied colour. An alpha of 0 adds light instead of covering.
const PLAIN: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
void main() {
    gl_FragColor = texture2D(Texture, uv) * color;
}"#;

/// Water in a basin: the tiled floor seen through ripples, light gathered into moving lines on
/// it, the rim's shadow, and the bright room reflected off the top.
const WATER: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform float Time;
uniform vec4 Ring;
vec2 radii() { return color.rg * 128.0; }
float edge(vec2 p) {
    vec2 r = radii();
    float k = length(p / r);
    float g = length(p / (r * r));
    return g < 0.0001 ? -r.y : max(k * (k - 1.0) / g, -r.y);
}
// Height of the surface.
float wave(vec2 p) {
    float t = Time;
    float h = sin(p.x * 0.31 + t * 1.3 + sin(p.y * 0.23 - t * 0.7) * 1.3);
    h += sin(p.y * 0.42 - t * 1.7 + sin(p.x * 0.19 + t * 0.9) * 1.6) * 0.8;
    h += sin((p.x + p.y) * 0.67 + t * 2.3) * 0.35;
    h += sin((p.x * 0.8 - p.y) * 0.93 - t * 2.9) * 0.22;
    // Rings spreading from whatever is floating or has just landed in it.
    float d = length((p - Ring.xy) * vec2(1.0, 1.25));
    h += sin(d * 0.95 - t * 5.0) * Ring.z * exp(-d * 0.075) * smoothstep(3.0, 8.0, d) * 1.7;
    return h;
}
float caustic(vec2 p) {
    float t = Time * 0.55 + 23.0;
    vec2 q = mod(p * 0.105, 6.2831) - 250.0;
    vec2 i = q;
    float c = 1.0;
    for (int n = 0; n < 4; n++) {
        float s = t * (1.0 - 3.5 / float(n + 1));
        i = q + vec2(cos(s - i.x) + sin(s + i.y), sin(s - i.y) + cos(s + i.x));
        c += 1.0 / length(vec2(q.x / (sin(i.x + s) / 0.005), q.y / (cos(i.y + s) / 0.005)));
    }
    c = 1.17 - pow(c / 4.0, 1.4);
    return clamp(pow(abs(c), 8.0), 0.0, 1.0);
}
void main() {
    vec2 p = uv;
    float e = edge(p) + 3.0;
    float cover = clamp(0.5 - e * color.b * 16.0, 0.0, 1.0);
    if (cover <= 0.0) discard;
    float s = 0.6;
    float h = wave(p);
    vec2 slope = vec2(wave(p + vec2(s, 0.0)) - h, wave(p + vec2(0.0, s)) - h) / s;
    float depth = smoothstep(0.0, 16.0, -e);
    vec2 q = p + slope * (0.6 + 1.7 * depth);
    // The floor.
    vec2 cell = fract(q / 5.2);
    vec2 id = floor(q / 5.2);
    float gap = min(min(cell.x, 1.0 - cell.x), min(cell.y, 1.0 - cell.y)) * 5.2;
    float tone = fract(sin(dot(id, vec2(12.99, 78.23))) * 43758.5);
    vec3 tile = mix(vec3(0.50, 0.80, 0.86), vec3(0.34, 0.68, 0.80), tone);
    tile *= mix(0.72, 1.0, smoothstep(0.12, 0.42, gap));
    // A drain in the middle.
    vec2 o = p + slope * 0.7;
    float drain = length(o);
    float turn = mod(atan(o.y, o.x), 1.0472) - 0.5236;
    vec2 spoke = drain * vec2(cos(turn), sin(turn));
    float holes = min(length(spoke - vec2(3.0, 0.0)) - 0.95, drain - 0.9);
    vec3 plate = vec3(0.66, 0.72, 0.76) * (0.82 + 0.18 * smoothstep(5.0, 4.2, drain));
    tile = mix(tile, vec3(0.10, 0.24, 0.28), smoothstep(5.9, 5.3, drain));
    tile = mix(tile, plate, smoothstep(5.2, 4.9, drain));
    tile = mix(tile, vec3(0.02, 0.06, 0.08), smoothstep(0.2, -0.2, holes));
    float net = caustic(q);
    vec3 light = tile * (0.62 + 1.15 * net);
    // Deeper water swallows red first.
    vec3 deep = vec3(0.02, 0.30, 0.44);
    vec3 c = mix(light * vec3(0.86, 0.98, 1.0), deep, depth * 0.50);
    // The rim blocks the light from the top left.
    float shade = smoothstep(-5.5, 1.5, edge(p + vec2(-5.5, -6.0)) + 3.0 + slope.x * 1.5);
    c *= 1.0 - 0.50 * shade;
    // The surface: a sheen that slides with the slope, and glints.
    vec3 n = normalize(vec3(-slope * 0.62, 1.0));
    float up = -n.y * 0.8 - n.x * 0.6;
    c += vec3(0.75, 0.90, 1.0) * smoothstep(0.10, 0.62, up) * 0.34;
    float glint = max(dot(n, normalize(vec3(-0.44, -0.47, 1.45))), 0.0);
    c += vec3(1.0, 0.98, 0.92) * pow(glint, 240.0) * 0.85 * (1.0 - shade);
    // Where it meets the china: a dark line, then a bright one.
    c *= 1.0 - 0.35 * smoothstep(-1.5, -0.2, e);
    c += vec3(0.45, 0.6, 0.66) * smoothstep(1.0, 0.0, abs(e + 1.9 + slope.y * 0.8)) * 0.45;
    gl_FragColor = vec4(clamp(c, 0.0, 1.0), 1.0) * cover;
}"#;

/// Puts the hull layer on screen, eating it away beyond `Front` with a ragged, burning edge.
const HULL: &str = r#"#version 100
precision highp float;
varying highp vec2 uv;
varying lowp vec4 color;
uniform sampler2D Texture;
uniform vec4 Front;
uniform vec4 Heat;
float hash(vec2 p) { return fract(sin(dot(p, vec2(41.3, 289.1))) * 43758.5453); }
float noise(vec2 p) {
    vec2 i = floor(p);
    vec2 f = fract(p);
    f = f * f * (3.0 - 2.0 * f);
    return mix(mix(hash(i), hash(i + vec2(1.0, 0.0)), f.x),
               mix(hash(i + vec2(0.0, 1.0)), hash(i + vec2(1.0, 1.0)), f.x), f.y);
}
void main() {
    vec4 a = texture2D(Texture, uv);
    if (Front.z > 0.5) {
        // World position: Front.x is the camera, Front.y where the ship ends.
        vec2 p = vec2(uv.x * 320.0 + Front.x, uv.y * 200.0);
        float rag = noise(p * 0.055) * 26.0 + noise(p * 0.19 + 7.0) * 11.0 + noise(p * 0.7) * 4.0;
        float d = p.x + rag - 20.0 - Front.y;
        // Holes open up ahead of the edge and join it.
        float hole = noise(p * 0.085 + 31.0) * 0.7 + noise(p * 0.24 + 3.0) * 0.3;
        d += smoothstep(0.50, 0.86, hole) * 40.0 * smoothstep(-44.0, 0.0, d);
        float keep = 1.0 - smoothstep(-0.6, 0.6, d);
        float t = Front.w;
        float flick = 0.75 + 0.25 * sin(t * 23.0 + p.y * 0.4 + noise(p * 0.2 + t * 3.0) * 6.0);
        float burn = exp(min(d, 0.0) * 0.16);
        float core = exp(min(d, 0.0) * 0.75);
        // Cracks glowing through the plates before they go.
        float crack = 1.0 - smoothstep(0.0, 0.10, abs(noise(p * 0.11 + 20.0) - 0.5));
        crack *= exp(min(d, 0.0) * 0.028);
        vec3 char_ = a.rgb * mix(1.0, 0.18, smoothstep(-42.0, -6.0, d));
        vec3 fire = vec3(1.0, 0.36, 0.05) * burn + vec3(1.0, 0.85, 0.45) * core;
        fire += vec3(1.0, 0.42, 0.08) * crack * 0.85;
        a = vec4(char_ + fire * flick * a.a, a.a) * keep;
    }
    // Everything shudders red as the core goes.
    a.rgb *= mix(vec3(1.0), Heat.rgb, Heat.a);
    gl_FragColor = a * color.a;
}"#;

fn load(fragment: &str, params: PipelineParams, uniforms: Vec<UniformDesc>) -> Material {
    load_material(
        ShaderSource::Glsl {
            vertex: VERTEX,
            fragment,
        },
        MaterialParams {
            pipeline_params: params,
            uniforms,
            ..Default::default()
        },
    )
    .expect("a built-in shader does not compile")
}

fn blend(src: BlendFactor, dst: BlendFactor) -> Option<BlendState> {
    Some(BlendState::new(Equation::Add, src, dst))
}

// ---------------------------------------------------------------------------
// The picture maker
// ---------------------------------------------------------------------------

/// Soft white shapes that effects are built from.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Fx {
    /// Light falling off smoothly.
    Glow,
    /// A filled circle.
    Disc,
    /// A thin ring.
    Ring,
    /// A streak, bright in the middle.
    Streak,
    /// A tongue of flame pointing left, its root on the right.
    Flame,
    /// Billowing smoke, one of four.
    Puff(usize),
    /// A burnt patch.
    Scorch,
    /// A filled square.
    Solid,
}

const FX_CELL: usize = 128;

/// How much larger than a ship the reactor room is drawn, so that it fills the screen.
const ROOM_SCALE: f32 = 1.25;

struct Frame {
    uv: Rect,
    /// Size and origin in game units.
    size: Vec2,
    origin: Vec2,
}

/// The number the reactor room goes by among the painted ships.
const ROOM: usize = 1000;

struct Ship {
    index: usize,
    strips: Vec<Option<Texture2D>>,
}

pub struct Gfx {
    shop: Workshop,
    expected: usize,
    received: usize,
    baked: Vec<Option<Baked>>,
    scale: f32,
    atlas: Option<Texture2D>,
    frames: Vec<Frame>,
    fx: Texture2D,
    letters: [Texture2D; 2],
    logo: Texture2D,
    space: Texture2D,
    space_index: usize,
    space_left: usize,
    ship: Ship,
    room: Ship,
    layer: RenderTarget,
    pub lit: Material,
    shadow: Material,
    plain: Material,
    hull_glow: Material,
    water: Material,
    hull: Material,
    /// The part of the window the game fills, in pixels.
    view: (i32, i32, i32, i32),
}

/// The largest 16:10 box that fits the window.
fn viewport() -> (i32, i32, i32, i32) {
    let dpi = screen_dpi_scale();
    let (w, h) = (screen_width() * dpi, screen_height() * dpi);
    let k = (w / SCREEN_W).min(h / SCREEN_H).max(0.5);
    let (vw, vh) = ((SCREEN_W * k).round(), (SCREEN_H * k).round());
    (
        ((w - vw) * 0.5) as i32,
        ((h - vh) * 0.5) as i32,
        vw as i32,
        vh as i32,
    )
}

fn texture(w: usize, h: usize, bytes: &[u8]) -> Texture2D {
    let t = Texture2D::from_rgba8(w as u16, h as u16, bytes);
    t.set_filter(FilterMode::Linear);
    t
}

impl Gfx {
    pub fn new() -> Self {
        let view = viewport();
        // Paint at the size it will be seen, within reason.
        let scale = (view.2 as f32 / SCREEN_W).clamp(3.0, 7.0);
        let mut shop = Workshop::new();
        let sprites = Sprite::all();
        for (i, &s) in sprites.iter().enumerate() {
            shop.add(Job::Sprite(i, s, scale));
        }
        let reactor = Arc::new(super::levels::reactor(ROOM));
        let room = Ship {
            index: ROOM,
            strips: (0..hull::strips(&reactor)).map(|_| None).collect(),
        };
        for i in 0..room.strips.len() {
            shop.add(Job::Hull(
                Arc::clone(&reactor),
                i,
                scale.min(5.0) * ROOM_SCALE,
            ));
        }
        let over = blend(
            BlendFactor::One,
            BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
        );
        let cover = PipelineParams {
            color_blend: over,
            alpha_blend: over,
            ..Default::default()
        };
        // Keep the layer's own coverage as it is.
        let keep = blend(BlendFactor::Zero, BlendFactor::One);
        let dim = PipelineParams {
            color_blend: blend(
                BlendFactor::Zero,
                BlendFactor::OneMinusValue(BlendValue::SourceAlpha),
            ),
            alpha_blend: keep,
            ..Default::default()
        };
        let shine = PipelineParams {
            color_blend: blend(
                BlendFactor::Value(BlendValue::DestinationAlpha),
                BlendFactor::One,
            ),
            alpha_blend: keep,
            ..Default::default()
        };
        let four = |name: &str| UniformDesc::new(name, UniformType::Float4);
        let black = vec![0u8; SPACE_W * SPACE_H * 4];
        Self {
            shop,
            expected: sprites.len(),
            received: 0,
            baked: sprites.iter().map(|_| None).collect(),
            scale,
            atlas: None,
            frames: Vec::new(),
            fx: fx_sheet(),
            letters: [letter_sheet(3.6), letter_sheet(9.0)],
            logo: logo(),
            space: texture(SPACE_W, SPACE_H, &black),
            space_index: usize::MAX,
            space_left: 0,
            ship: Ship {
                index: usize::MAX,
                strips: Vec::new(),
            },
            room,
            layer: Self::make_layer(view),
            lit: load(SPRITE, cover, vec![]),
            shadow: load(SHADOW, dim, vec![]),
            plain: load(PLAIN, cover, vec![]),
            hull_glow: load(PLAIN, shine, vec![]),
            water: load(
                WATER,
                cover,
                vec![UniformDesc::new("Time", UniformType::Float1), four("Ring")],
            ),
            hull: load(HULL, cover, vec![four("Front"), four("Heat")]),
            view,
        }
    }

    fn make_layer(view: (i32, i32, i32, i32)) -> RenderTarget {
        let t = render_target(view.2.max(16) as u32, view.3.max(16) as u32);
        t.texture.set_filter(FilterMode::Linear);
        t
    }

    /// Ask for a ship and its backdrop. They arrive over the next frames.
    pub fn prepare(&mut self, l: &Arc<Layout>) {
        if self.space_index != l.index {
            self.space_index = l.index;
            self.space_left = SPACE_BANDS;
            for band in 0..SPACE_BANDS {
                self.shop.add(Job::Space(l.theme, l.index, band));
            }
        }
        if self.ship.index != l.index {
            let n = hull::strips(l);
            self.ship = Ship {
                index: l.index,
                strips: (0..n).map(|_| None).collect(),
            };
            let scale = (self.view.2 as f32 / SCREEN_W).clamp(2.0, 5.0);
            for i in 0..n {
                self.shop.add(Job::Hull(Arc::clone(l), i, scale));
            }
        }
    }

    /// Take in finished work. Call once a frame.
    pub fn poll(&mut self) {
        let view = viewport();
        if view != self.view {
            self.view = view;
            self.layer = Self::make_layer(view);
        }
        for done in self.shop.collect() {
            match done {
                Done::Sprite(i, b) => {
                    self.baked[i] = Some(b);
                    self.received += 1;
                }
                Done::Hull(index, i, s) => {
                    let ship = if index == ROOM {
                        &mut self.room
                    } else {
                        &mut self.ship
                    };
                    if index == ship.index {
                        ship.strips[i] = Some(texture(s.w, s.h, &s.rgba));
                    }
                }
                Done::Space(index, band, bytes) => {
                    if index == self.space_index {
                        let rows = SPACE_H / SPACE_BANDS;
                        let image = Image {
                            bytes,
                            width: SPACE_W as u16,
                            height: rows as u16,
                        };
                        let y = (band * rows) as i32;
                        self.space
                            .update_part(&image, 0, y, SPACE_W as i32, rows as i32);
                        self.space_left -= 1;
                    }
                }
            }
        }
        if self.atlas.is_none() && self.received == self.expected {
            self.pack();
        }
    }

    /// How much of the sprite set has been made, from 0 to 1.
    pub fn progress(&self) -> f32 {
        self.received as f32 / self.expected as f32
    }

    pub fn sprites_ready(&self) -> bool {
        self.atlas.is_some()
    }

    pub fn ship_ready(&self) -> bool {
        self.space_left == 0 && self.ship.strips.iter().all(|s| s.is_some())
    }

    /// Lay all the sprites out in one texture: colours above, directions below.
    fn pack(&mut self) {
        let baked: Vec<Baked> = self.baked.drain(..).flatten().collect();
        let w = 2048usize;
        let mut order: Vec<usize> = (0..baked.len()).collect();
        order.sort_by_key(|&i| std::cmp::Reverse(baked[i].h));
        let mut spots = vec![(0, 0); baked.len()];
        let (mut x, mut y, mut row) = (1, 1, 0);
        for i in order {
            let b = &baked[i];
            if x + b.w + 1 > w {
                (x, y, row) = (1, y + row + 1, 0);
            }
            spots[i] = (x, y);
            x += b.w + 1;
            row = row.max(b.h);
        }
        let h = y + row + 1;
        let mut bytes = vec![0u8; w * h * 2 * 4];
        let byte = |v: f32| (v.clamp(0.0, 1.0) * 255.0 + 0.5) as u8;
        for (b, &(ox, oy)) in baked.iter().zip(&spots) {
            for y in 0..b.h {
                for x in 0..b.w {
                    let from = y * b.w + x;
                    let to = ((oy + y) * w + ox + x) * 4;
                    let low = to + h * w * 4;
                    for k in 0..4 {
                        bytes[to + k] = byte(b.color[from][k]);
                        bytes[low + k] = byte(b.normal[from][k]);
                    }
                }
            }
        }
        let life = Sprite::Life.slot();
        self.frames = baked
            .iter()
            .zip(&spots)
            .enumerate()
            .map(|(i, (b, &(x, y)))| {
                let s = if i == life {
                    self.scale * 0.5
                } else {
                    self.scale
                };
                Frame {
                    uv: Rect::new(
                        x as f32 / w as f32,
                        y as f32 / (h * 2) as f32,
                        b.w as f32 / w as f32,
                        b.h as f32 / (h * 2) as f32,
                    ),
                    size: vec2(b.w as f32, b.h as f32) / s,
                    origin: b.origin / s,
                }
            })
            .collect();
        self.atlas = Some(texture(w, h * 2, &bytes));
    }

    // --- layers ------------------------------------------------------------

    /// Draw to the window from here on, shifted by `shake`.
    pub fn to_screen(&self, shake: Vec2) {
        let (x, y, w, h) = self.view;
        set_camera(&Camera2D {
            target: vec2(SCREEN_W / 2.0, SCREEN_H / 2.0) - shake,
            zoom: vec2(2.0 / SCREEN_W, 2.0 / SCREEN_H),
            viewport: Some((x, y, w, h)),
            ..Default::default()
        });
        gl_use_material(&self.plain);
    }

    /// Draw to the hull layer from here on.
    /// It shakes with the screen, so that there is always hull right up to the edge.
    pub fn to_layer(&self, shake: Vec2) {
        set_camera(&Camera2D {
            target: vec2(SCREEN_W / 2.0, SCREEN_H / 2.0) - shake,
            zoom: vec2(2.0 / SCREEN_W, 2.0 / SCREEN_H),
            render_target: Some(self.layer.clone()),
            ..Default::default()
        });
        clear_background(Color::new(0.0, 0.0, 0.0, 0.0));
        gl_use_material(&self.plain);
    }

    /// Put the hull layer on screen. `front` is where in the world the burning edge is, if the
    /// ship is going up. `heat` tints everything.
    pub fn show_layer(
        &self,
        camera_x: f32,
        front: Option<f32>,
        time: f32,
        heat: Color,
        shake: Vec2,
    ) {
        let f = front.unwrap_or(0.0);
        let on: f32 = if front.is_some() { 1.0 } else { 0.0 };
        self.hull
            .set_uniform("Front", (camera_x - shake.x, f, on, time.rem_euclid(100.0)));
        self.hull
            .set_uniform("Heat", (heat.r, heat.g, heat.b, heat.a));
        gl_use_material(&self.hull);
        quad(
            &self.layer.texture,
            [
                vec2(0.0, 0.0) - shake,
                vec2(SCREEN_W, 0.0) - shake,
                vec2(SCREEN_W, SCREEN_H) - shake,
                vec2(0.0, SCREEN_H) - shake,
            ],
            Rect::new(0.0, 0.0, 1.0, 1.0),
            WHITE,
        );
        gl_use_material(&self.plain);
    }

    /// Move a camera position to the nearest whole pixel, or fine lines would blur and sharpen
    /// in turn as they scroll.
    pub fn snap(&self, x: f32) -> f32 {
        let k = self.view.2 as f32 / SCREEN_W;
        (x * k).round() / k
    }

    // --- scenery -----------------------------------------------------------

    /// The backdrop, which hardly moves.
    pub fn draw_space(&self, camera_x: f32) {
        let x = (camera_x * 0.035).clamp(0.0, SPACE_W as f32 / SPACE_SCALE - SCREEN_W);
        let (w, h) = (SPACE_W as f32 / SPACE_SCALE, SPACE_H as f32 / SPACE_SCALE);
        // Drawn a little past the edges, so that a shake does not show them.
        let m = 6.0;
        let uv = Rect::new((x - m) / w, 0.0, (SCREEN_W + m * 2.0) / w, 1.0);
        gl_use_material(&self.plain);
        quad(
            &self.space,
            [
                vec2(-m, -m),
                vec2(SCREEN_W + m, -m),
                vec2(SCREEN_W + m, h + m),
                vec2(-m, h + m),
            ],
            uv,
            WHITE,
        );
    }

    pub fn draw_hull(&self, camera_x: f32) {
        gl_use_material(&self.plain);
        for (i, strip) in self.ship.strips.iter().enumerate() {
            let x = i as f32 * hull::STRIP - camera_x;
            // A little over, for when the screen shakes.
            if x > SCREEN_W + 16.0 || x + hull::STRIP < -16.0 {
                continue;
            }
            if let Some(t) = strip {
                let (a, b) = (
                    vec2(x, hull::TOP),
                    vec2(x + hull::STRIP, hull::TOP + hull::HEIGHT),
                );
                quad(
                    t,
                    [a, vec2(b.x, a.y), b, vec2(a.x, b.y)],
                    Rect::new(0.0, 0.0, 1.0, 1.0),
                    WHITE,
                );
            }
        }
    }

    pub fn room_ready(&self) -> bool {
        self.room.strips.iter().all(|s| s.is_some())
    }

    pub fn draw_room(&self) {
        gl_use_material(&self.plain);
        for (i, strip) in self.room.strips.iter().enumerate() {
            let Some(t) = strip else { continue };
            let w = hull::STRIP * ROOM_SCALE;
            let x = i as f32 * w;
            let h = hull::HEIGHT * ROOM_SCALE;
            let y = (SCREEN_H - h) * 0.5;
            let at = [
                vec2(x, y),
                vec2(x + w, y),
                vec2(x + w, y + h),
                vec2(x, y + h),
            ];
            quad(t, at, Rect::new(0.0, 0.0, 1.0, 1.0), WHITE);
        }
    }

    /// Water, with rings spreading from `source` (relative to the pool) at the given strength.
    pub fn draw_pool(&self, pool: &Pool, camera_x: f32, time: f32, source: Vec2, strength: f32) {
        let x = pool.x - camera_x;
        if x + pool.rx < 0.0 || x - pool.rx > SCREEN_W {
            return;
        }
        // Long enough before it repeats that nobody will see it.
        self.water.set_uniform("Time", time.rem_euclid(3600.0));
        self.water
            .set_uniform("Ring", (source.x, source.y, strength, 0.0f32));
        gl_use_material(&self.water);
        let px = self.view.2 as f32 / SCREEN_W;
        let r = vec2(pool.rx, pool.ry);
        let c = vec2(x, pool.y);
        let color = Color::new(r.x / 128.0, r.y / 128.0, px / 16.0, 1.0);
        quad(
            &self.fx,
            [c - r, c + vec2(r.x, -r.y), c + r, c + vec2(-r.x, r.y)],
            Rect::new(-r.x, -r.y, r.x * 2.0, r.y * 2.0),
            color,
        );
        gl_use_material(&self.plain);
    }

    // --- sprites -----------------------------------------------------------

    fn corners(&self, s: Sprite, x: f32, y: f32, pose: &Pose) -> Option<([Vec2; 4], Rect)> {
        let f = self.frames.get(s.slot())?;
        let turn = Vec2::from_angle(pose.angle);
        let fx = if pose.flip_x { -1.0 } else { 1.0 };
        let fy = if pose.flip_y { -1.0 } else { 1.0 };
        let place = |u: f32, v: f32| {
            let p = (vec2(u, v) * f.size - f.origin) * vec2(fx * pose.stretch, fy) * pose.scale;
            vec2(x, y) + turn.rotate(p)
        };
        Some((
            [
                place(0.0, 0.0),
                place(1.0, 0.0),
                place(1.0, 1.0),
                place(0.0, 1.0),
            ],
            f.uv,
        ))
    }

    pub fn sprite(&self, s: Sprite, x: f32, y: f32, pose: Pose) {
        let (Some(atlas), Some((at, uv))) = (&self.atlas, self.corners(s, x, y, &pose)) else {
            return;
        };
        // Flipping top to bottom is the same as mirroring and turning half way round.
        let angle = if pose.flip_y {
            pose.angle + PI
        } else {
            pose.angle
        };
        let mirrored = pose.flip_x != pose.flip_y;
        let (sin, cos) = angle.sin_cos();
        let color = Color::new(
            cos * 0.5 + 0.5,
            sin * 0.5 + 0.5,
            if mirrored { 0.5020 } else { 0.0 } + pose.flash.clamp(0.0, 1.0) * 0.485,
            pose.alpha,
        );
        gl_use_material(&self.lit);
        quad(atlas, at, uv, color);
        gl_use_material(&self.plain);
    }

    /// A shadow on the hull layer. `soft` widens its edge, for things flying high.
    pub fn shadow(&self, s: Sprite, x: f32, y: f32, pose: Pose, strength: f32, soft: f32) {
        let (Some(atlas), Some((at, uv))) = (&self.atlas, self.corners(s, x, y, &pose)) else {
            return;
        };
        let f = &self.frames[s.slot()];
        let spread = vec2(uv.w / f.size.x, uv.h / f.size.y) * soft / 0.02;
        let color = Color::new(
            spread.x.min(1.0),
            spread.y.min(1.0),
            0.0,
            strength * pose.alpha,
        );
        gl_use_material(&self.shadow);
        quad(atlas, at, uv, color);
        gl_use_material(&self.plain);
    }

    // --- effects -----------------------------------------------------------

    fn fx_uv(fx: Fx) -> Rect {
        let i = match fx {
            Fx::Glow => 0,
            Fx::Disc => 1,
            Fx::Ring => 2,
            Fx::Streak => 3,
            Fx::Puff(i) => 4 + i % 4,
            Fx::Flame => 8,
            Fx::Scorch => 9,
            Fx::Solid => 10,
        };
        let k = 1.0 / 4.0;
        // Keep clear of the neighbouring cells.
        let m = 0.5 / (FX_CELL * 4) as f32;
        Rect::new(
            (i % 4) as f32 * k + m,
            (i / 4) as f32 * k + m,
            k - m * 2.0,
            k - m * 2.0,
        )
    }

    fn fx_quad(&self, fx: Fx, at: [Vec2; 4], color: Color, alpha: f32) {
        let uv = Self::fx_uv(fx);
        let c = Color::new(
            color.r * color.a,
            color.g * color.a,
            color.b * color.a,
            alpha,
        );
        quad(&self.fx, at, uv, c);
    }

    fn fx_box(x: f32, y: f32, half: Vec2, angle: f32) -> [Vec2; 4] {
        let turn = Vec2::from_angle(angle);
        [
            vec2(-half.x, -half.y),
            vec2(half.x, -half.y),
            vec2(half.x, half.y),
            vec2(-half.x, half.y),
        ]
        .map(|p| vec2(x, y) + turn.rotate(p))
    }

    /// Paint an effect over what is there.
    pub fn paint(&self, fx: Fx, x: f32, y: f32, half: Vec2, angle: f32, color: Color) {
        self.fx_quad(fx, Self::fx_box(x, y, half, angle), color, color.a);
    }

    /// Add an effect's light to what is there.
    pub fn light(&self, fx: Fx, x: f32, y: f32, half: Vec2, angle: f32, color: Color) {
        self.fx_quad(fx, Self::fx_box(x, y, half, angle), color, 0.0);
    }

    /// Darken the hull, and nothing beyond it.
    pub fn shade_hull(&self, x: f32, y: f32, half: Vec2, color: Color) {
        gl_use_material(&self.shadow);
        quad(
            &self.fx,
            Self::fx_box(x, y, half, 0.0),
            Self::fx_uv(Fx::Glow),
            Color::new(0.0, 0.0, 0.0, color.a),
        );
        gl_use_material(&self.plain);
    }

    /// Light that falls on the hull and nowhere else. Only for the hull layer.
    pub fn light_hull(&self, x: f32, y: f32, radius: f32, color: Color) {
        gl_use_material(&self.hull_glow);
        let at = Self::fx_box(x, y, Vec2::splat(radius), 0.0);
        self.fx_quad(Fx::Glow, at, color, 0.0);
        gl_use_material(&self.plain);
    }

    pub fn rect(&self, x: f32, y: f32, w: f32, h: f32, color: Color) {
        let at = [
            vec2(x, y),
            vec2(x + w, y),
            vec2(x + w, y + h),
            vec2(x, y + h),
        ];
        self.fx_quad(Fx::Solid, at, color, color.a);
    }

    // --- text --------------------------------------------------------------

    /// Write `text` with its capitals `size` units tall and their top at `y`. `align` is 0 to
    /// start at `x`, 0.5 to centre on it and 1 to end there.
    pub fn text(&self, text: &str, x: f32, y: f32, size: f32, align: f32, color: Color) {
        let unit = size / font::CAPITAL;
        let width = text_width(text, size);
        let px = unit * self.view.2 as f32 / SCREEN_W;
        let (sheet, scale) = if px < 4.6 {
            (&self.letters[0], 3.6)
        } else {
            (&self.letters[1], 9.0)
        };
        let (cw, ch) = font::cell(scale);
        let (tw, th) = (sheet.width(), sheet.height());
        let mut pen = x - width * align;
        let c = Color::new(
            color.r * color.a,
            color.g * color.a,
            color.b * color.a,
            color.a,
        );
        for ch_ in text.chars() {
            let i = (ch_ as usize).wrapping_sub(font::FIRST as usize);
            if i > 0 && i < font::COUNT {
                let uv = Rect::new(
                    ((i % 16) * cw) as f32 / tw,
                    ((i / 16) * ch) as f32 / th,
                    cw as f32 / tw,
                    ch as f32 / th,
                );
                let a = vec2(pen - font::PAD * unit, y - font::PAD * unit);
                let b = a + vec2(cw as f32, ch as f32) / scale * unit;
                quad(sheet, [a, vec2(b.x, a.y), b, vec2(a.x, b.y)], uv, c);
            }
            pen += font::ADVANCE * unit;
        }
    }

    /// Text with a dark plate behind it, readable over anything.
    pub fn label(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        let w = text_width(text, size);
        let ink = Color::new(0.02, 0.02, 0.05, 0.78 * color.a);
        self.rect(
            x - w * 0.5 - size * 0.7,
            y - size * 0.55,
            w + size * 1.4,
            size * 2.1,
            ink,
        );
        self.text(text, x, y, size, 0.5, color);
    }

    /// Large text with a dark edge.
    pub fn banner(&self, text: &str, x: f32, y: f32, size: f32, color: Color) {
        let ink = Color::new(0.02, 0.02, 0.05, 0.55 * color.a);
        let r = size * 0.07;
        for i in 0..8 {
            let d = Vec2::from_angle(i as f32 * TAU / 8.0) * r;
            self.text(text, x + d.x, y + d.y, size, 0.5, ink);
        }
        self.text(text, x, y, size, 0.5, color);
    }

    /// The game's name, `w` units wide.
    pub fn draw_logo(&self, x: f32, y: f32, w: f32, alpha: f32) {
        let h = w * self.logo.height() / self.logo.width();
        let half = vec2(w, h) * 0.5;
        let at = Self::fx_box(x, y, half, 0.0);
        let c = Color::new(alpha, alpha, alpha, alpha);
        quad(&self.logo, at, Rect::new(0.0, 0.0, 1.0, 1.0), c);
    }
}

impl Default for Gfx {
    fn default() -> Self {
        Self::new()
    }
}

pub fn text_width(text: &str, size: f32) -> f32 {
    let n = text.chars().count() as f32;
    (n * font::ADVANCE - (font::ADVANCE - 4.0)).max(0.0) * size / font::CAPITAL
}

/// Four corners, clockwise from the top left, and the part of the texture they show.
fn quad(t: &Texture2D, at: [Vec2; 4], uv: Rect, color: Color) {
    let uvs = [
        vec2(uv.x, uv.y),
        vec2(uv.x + uv.w, uv.y),
        vec2(uv.x + uv.w, uv.y + uv.h),
        vec2(uv.x, uv.y + uv.h),
    ];
    let vertices = at
        .iter()
        .zip(uvs)
        .map(|(p, uv)| Vertex::new(p.x, p.y, 0.0, uv.x, uv.y, color))
        .collect();
    draw_mesh(&Mesh {
        vertices,
        indices: vec![0, 1, 2, 0, 2, 3],
        texture: Some(t.weak_clone()),
    });
}

fn fx_sheet() -> Texture2D {
    let n = FX_CELL * 4;
    let mut bytes = vec![0u8; n * n * 4];
    for y in 0..n {
        for x in 0..n {
            let cell = (y / FX_CELL) * 4 + x / FX_CELL;
            let p = vec2((x % FX_CELL) as f32 + 0.5, (y % FX_CELL) as f32 + 0.5)
                / (FX_CELL as f32 * 0.5)
                - Vec2::ONE;
            let r = p.length();
            let px = 2.0 / FX_CELL as f32;
            let soft = |d: f32| (0.5 - d / px).clamp(0.0, 1.0);
            let (v, a) = match cell {
                0 => {
                    let k = (1.0 - r).max(0.0);
                    let g = k * k * (0.35 + 0.65 * k * k);
                    (1.0, g)
                }
                1 => (1.0, soft(r - 0.96)),
                2 => {
                    let k = 1.0 - ((r - 0.86).abs() / 0.10).min(1.0);
                    (1.0, k * k)
                }
                3 => {
                    let k = (1.0 - p.x.abs()).max(0.0) * (1.0 - p.y.abs()).max(0.0).powi(2);
                    (1.0, k)
                }
                4..=7 => {
                    // A cloud of round billows, lit from the top left like everything else.
                    let seed = |i: i32, k: i32| {
                        let v = ((i * 37 + k * 101 + cell as i32 * 313) as f32 * 12.9898).sin();
                        (v * 43_758.547).fract().abs()
                    };
                    let ruffle = hull::fbm(p.x * 4.2 + cell as f32 * 7.3, p.y * 4.2) - 0.5;
                    let (mut top, mut n, mut a) = (-1.0f32, Vec3::Z, 0.0f32);
                    for i in 0..11 {
                        let turn = i as f32 * 2.4 + seed(i, 1);
                        let out = 0.50 * (i as f32 / 10.0).sqrt();
                        let radius = 0.40 - 0.18 * seed(i, 2) - 0.10 * out;
                        let q = p - Vec2::from_angle(turn) * out;
                        let k = 1.0 - (q.length() / radius + ruffle * 0.5).powi(2);
                        a = a.max(smoothstep(0.0, 0.55, k));
                        let z = k.max(0.0).sqrt() * radius + 0.25 * seed(i, 3) - out * 0.4;
                        if k > 0.0 && z > top {
                            top = z;
                            n = (q / radius).extend(k.sqrt() + 0.35).normalize();
                        }
                    }
                    let v = 0.40 + 0.62 * n.dot(light_dir()).max(0.0) + ruffle * 0.25;
                    (v.clamp(0.2, 1.0), a)
                }
                8 => {
                    // Root at the right, tip at the left.
                    let u = (p.x + 1.0) * 0.5;
                    let half = 0.80 * u.powf(0.65) * (1.0 - smoothstep(0.86, 1.0, u) * 0.6);
                    let k = (1.0 - (p.y / half.max(0.01)).powi(2)).max(0.0);
                    (
                        1.0,
                        k * k * smoothstep(0.0, 0.35, u) * smoothstep(1.0, 0.9, u),
                    )
                }
                9 => {
                    let n1 = hull::fbm(p.x * 3.0 + 40.0, p.y * 3.0);
                    let ray = hull::noise(p.y.atan2(p.x) * 3.2 + 30.0, 2.0);
                    let d = r + (n1 - 0.5) * 0.7 - ray * 0.28;
                    (1.0, smoothstep(0.75, 0.10, d) * smoothstep(1.0, 0.8, r))
                }
                10 => (1.0, 1.0),
                _ => (0.0, 0.0),
            };
            let i = (y * n + x) * 4;
            for k in 0..3 {
                bytes[i + k] = (v * a * 255.0 + 0.5) as u8;
            }
            bytes[i + 3] = (a * 255.0 + 0.5) as u8;
        }
    }
    texture(n, n, &bytes)
}

fn letter_sheet(scale: f32) -> Texture2D {
    let (w, h, cover) = font::sheet(scale);
    let bytes: Vec<u8> = cover
        .iter()
        .flat_map(|a| [(a * 255.0 + 0.5) as u8; 4])
        .collect();
    texture(w, h, &bytes)
}

/// The name in raised, polished gold with a porcelain edge.
fn logo() -> Texture2D {
    const NAME: &str = "URINIUM";
    let s = 20.0;
    let pad = 2.2;
    // The same gap between every pair, whatever the width of the letters.
    let mut lines: Vec<(Vec2, Vec2)> = Vec::new();
    let mut right = 0.0;
    for c in NAME.chars() {
        let letter = font::lines(c);
        let xs = || letter.iter().flat_map(|(a, b)| [a.x, b.x]);
        let (lo, hi) = (xs().fold(f32::MAX, f32::min), xs().fold(f32::MIN, f32::max));
        let start = if right > 0.0 { right + 2.85 } else { 0.0 };
        let o = vec2(start - lo, 0.0);
        right = start + hi - lo;
        lines.extend(letter.iter().map(|&(a, b)| (a + o, b + o)));
    }
    let (gw, gh) = (right + pad * 2.0, 6.0 + pad * 2.0);
    let (w, h) = ((gw * s) as usize, (gh * s) as usize);
    let d: Vec<f32> = (0..w * h)
        .map(|i| {
            let p = vec2((i % w) as f32 + 0.5, (i / w) as f32 + 0.5) / s - Vec2::splat(pad);
            font::distance(&lines, p)
        })
        .collect();
    // A rounded gold letter standing on a wider white plate.
    let height = |d: f32| {
        let gold = 1.0 - (d / 0.80).min(1.0).powi(2);
        let plate = smoothstep(1.32, 1.10, d) * 0.25;
        gold.max(0.0).sqrt() * 0.75 + plate
    };
    let at = |x: i32, y: i32| {
        let x = x.clamp(0, w as i32 - 1) as usize;
        let y = y.clamp(0, h as i32 - 1) as usize;
        d[y * w + x]
    };
    let mut bytes = Vec::with_capacity(w * h * 4);
    for y in 0..h as i32 {
        for x in 0..w as i32 {
            let e = at(x, y);
            let slope = vec2(
                height(at(x + 1, y)) - height(at(x - 1, y)),
                height(at(x, y + 1)) - height(at(x, y - 1)),
            ) * s
                * 0.5;
            let n = (-slope).clamp_length_max(1.8).extend(1.0).normalize();
            let v = y as f32 / h as f32;
            let m = if e < 0.80 {
                let hot =
                    vec3(1.0, 0.86, 0.22).lerp(vec3(0.95, 0.45, 0.03), smoothstep(0.25, 0.75, v));
                Mat {
                    color: hot,
                    gloss: 0.86,
                    glow: 0.0,
                }
            } else {
                mat(0.80, 0.83, 0.90, 0.55)
            };
            let c = relight(&m, n, 1.0).clamp(Vec3::ZERO, Vec3::ONE);
            let a = (0.5 - (e - 1.30) * s).clamp(0.0, 1.0);
            // A dark edge and a soft drop shadow under it all.
            let ink = (0.5 - (e - 1.55) * s).clamp(0.0, 1.0);
            let drop = smoothstep(2.1, 0.9, at(x - 9, y - 11)) * 0.6;
            let under = ink.max(drop);
            let alpha = a + (1.0 - a) * under;
            for k in [c.x, c.y, c.z] {
                bytes.push((k * a * 255.0 + 0.5) as u8);
            }
            bytes.push((alpha * 255.0 + 0.5) as u8);
        }
    }
    texture(w, h, &bytes)
}
