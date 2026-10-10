//! Phase 1 vertical slice: authentic Uridium-style scrolling gameplay.
//!
//! This is a self-contained reimplementation of the original's core loop:
//!
//! * The Manta flies at a fixed altitude over a long dreadnought hull.
//! * `Up`/`Down` move it vertically on screen; `Left`/`Right` are a throttle
//!   (the hull scrolls underneath, in either direction).
//! * Holding against the direction of travel past the minimum speed triggers a
//!   **backward roll** (reverse + brief invulnerability).
//! * `Fire` shoots; `Fire` + `Up`/`Down` performs a **90 degree roll**, going
//!   edge-on so the Manta fits through narrow gaps.
//! * The hull is full of walls, destroyable surface fittings and (later) drone
//!   ports, ending in a landing runway.
//!
//! The old 3D arena game is intentionally left untouched in `state.rs` so the
//! two can be compared.

use macroquad::prelude::*;
use crate::game::rng::{Rng, RngState};

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const SCREEN_W: f32 = 320.0;
const SCREEN_H: f32 = 200.0;

const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_FRAME_TIME: f32 = 1.0 / 10.0;

/// Top/bottom of the solid hull band.
const HULL_TOP: f32 = 26.0;
const HULL_BOTTOM: f32 = 174.0;

/// Where the Manta sits on screen while the world scrolls beneath it.
const PLAYER_SCREEN_X: f32 = 140.0;

// Player tuning (units are logical pixels per second).
const MAX_SPEED: f32 = 185.0;
const ACCEL: f32 = 540.0;
const CRUISE: f32 = 95.0;
const MIN_REVERSE_SPEED: f32 = 12.0;
const VSPEED: f32 = 130.0;
const PROJ_SPEED: f32 = 320.0;
const FIRE_COOLDOWN: f32 = 0.11;

const MANTA_HALF_W: f32 = 8.0;
const MANTA_HALF_H: f32 = 5.0;
const MANTA_EDGE_HALF_W: f32 = 8.0;
const MANTA_EDGE_HALF_H: f32 = 2.0;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const SPACE: Color = Color::new(0.02, 0.02, 0.06, 1.0);
const PORCELAIN: Color = Color::new(0.86, 0.87, 0.90, 1.0);
const PORCELAIN_DARK: Color = Color::new(0.68, 0.69, 0.74, 1.0);
const PORCELAIN_SEAM: Color = Color::new(0.76, 0.77, 0.81, 1.0);
const WALL_FILL: Color = Color::new(0.58, 0.59, 0.64, 1.0);
const WALL_EDGE: Color = Color::new(0.36, 0.37, 0.42, 1.0);
const GOLD: Color = Color::new(1.0, 0.84, 0.15, 1.0);
const RUNWAY: Color = Color::new(0.30, 0.32, 0.38, 1.0);

// ---------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------

type Rect2 = (f32, f32, f32, f32);

fn rects_overlap(a: Rect2, b: Rect2) -> bool {
    a.0 < b.0 + b.2 && a.0 + a.2 > b.0 && a.1 < b.1 + b.3 && a.1 + a.3 > b.1
}

fn point_in_rect(x: f32, y: f32, r: Rect2) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

// ---------------------------------------------------------------------------
// Entities
// ---------------------------------------------------------------------------

#[derive(Clone, Copy)]
struct Star {
    x: f32,
    y: f32,
    b: f32,
}

#[derive(Clone, Copy)]
struct Projectile {
    x: f32,
    y: f32,
    vx: f32,
    life: f32,
}

#[derive(Clone, Copy)]
struct Wall {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

impl Wall {
    fn rect(self) -> Rect2 {
        (self.x, self.y, self.w, self.h)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum TargetKind {
    ToiletBrush,
    Plunger,
    AirFreshener,
    ToiletPaper,
    RubberDuck,
    ScrubberBot,
}

impl TargetKind {
    fn health(self) -> u32 {
        match self {
            TargetKind::ToiletBrush => 2,
            TargetKind::Plunger => 2,
            TargetKind::AirFreshener => 1,
            TargetKind::ToiletPaper => 1,
            TargetKind::RubberDuck => 1,
            TargetKind::ScrubberBot => 3,
        }
    }

    fn score(self) -> u32 {
        match self {
            TargetKind::ToiletBrush => 25,
            TargetKind::Plunger => 25,
            TargetKind::AirFreshener => 10,
            TargetKind::ToiletPaper => 10,
            TargetKind::RubberDuck => 25,
            TargetKind::ScrubberBot => 50,
        }
    }

    fn radius(self) -> f32 {
        match self {
            TargetKind::ToiletBrush => 7.0,
            TargetKind::Plunger => 7.0,
            TargetKind::AirFreshener => 6.0,
            TargetKind::ToiletPaper => 6.0,
            TargetKind::RubberDuck => 7.0,
            TargetKind::ScrubberBot => 6.0,
        }
    }
}

struct Target {
    kind: TargetKind,
    x: f32,
    y: f32,
    health: u32,
    max_health: u32,
    destroyed: bool,
    phase: f32,
}

impl Target {
    fn new(kind: TargetKind, x: f32, y: f32, seed: u64) -> Self {
        let health = kind.health();
        let mut rng = RngState::seed_from_u64(seed);
        Self {
            kind,
            x,
            y,
            health,
            max_health: health,
            destroyed: false,
            phase: rng.gen_range(0.0f32..std::f32::consts::TAU),
        }
    }
}

#[derive(Clone, Copy)]
struct DronePort {
    x: f32,
    y: f32,
    phase: f32,
}

struct Level {
    name: &'static str,
    length: f32,
    walls: Vec<Wall>,
    targets: Vec<Target>,
    ports: Vec<DronePort>,
    runway: Rect2,
}

struct Manta {
    x: f32,
    y: f32,
    speed: f32,
    facing: f32,
    bank: f32,
    edge_on: bool,
    backward_roll: f32,
    invuln: f32,
    fire_cd: f32,
    lives: u32,
    engine: f32,
}

impl Manta {
    fn new(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            speed: CRUISE,
            facing: 1.0,
            bank: 0.0,
            edge_on: false,
            backward_roll: 0.0,
            invuln: 0.0,
            fire_cd: 0.0,
            lives: 3,
            engine: 0.0,
        }
    }

    fn hitbox(&self) -> Rect2 {
        let (hw, hh) = if self.edge_on {
            (MANTA_EDGE_HALF_W, MANTA_EDGE_HALF_H)
        } else {
            (MANTA_HALF_W, MANTA_HALF_H)
        };
        (self.x - hw, self.y - hh, hw * 2.0, hh * 2.0)
    }
}

// ---------------------------------------------------------------------------
// Level construction
// ---------------------------------------------------------------------------

fn build_level() -> Level {
    let length = 2400.0;

    let walls = vec![
        // Gate with a central gap.
        Wall { x: 380.0, y: HULL_TOP, w: 16.0, h: 54.0 },
        Wall { x: 380.0, y: 120.0, w: 16.0, h: 54.0 },
        // Central pillar: go over or under.
        Wall { x: 760.0, y: 68.0, w: 16.0, h: 64.0 },
        // Narrow slit: too tight for the wingspan, needs an edge-on roll.
        Wall { x: 1150.0, y: HULL_TOP, w: 16.0, h: 70.0 },
        Wall { x: 1150.0, y: 104.0, w: 16.0, h: 70.0 },
        // Long corridor.
        Wall { x: 1550.0, y: HULL_TOP, w: 200.0, h: 30.0 },
        Wall { x: 1550.0, y: 144.0, w: 200.0, h: 30.0 },
        // Final narrow gate before the runway.
        Wall { x: 2000.0, y: HULL_TOP, w: 16.0, h: 70.0 },
        Wall { x: 2000.0, y: 116.0, w: 16.0, h: 58.0 },
    ];

    let mut targets = Vec::new();
    let mut seed = 0u64;
    let mut add = |kind: TargetKind, x: f32, y: f32, seed: &mut u64| {
        *seed += 1;
        targets.push(Target::new(kind, x, y, *seed));
    };

    add(TargetKind::ToiletPaper, 200.0, 60.0, &mut seed);
    add(TargetKind::RubberDuck, 250.0, 140.0, &mut seed);
    add(TargetKind::Plunger, 445.0, 100.0, &mut seed); // behind gate 1
    add(TargetKind::AirFreshener, 520.0, 50.0, &mut seed);
    add(TargetKind::ToiletBrush, 610.0, 150.0, &mut seed);
    add(TargetKind::ScrubberBot, 700.0, 100.0, &mut seed);
    add(TargetKind::ToiletPaper, 860.0, 44.0, &mut seed);
    add(TargetKind::RubberDuck, 920.0, 156.0, &mut seed);
    add(TargetKind::Plunger, 1010.0, 100.0, &mut seed);
    add(TargetKind::ToiletBrush, 1218.0, 74.0, &mut seed); // top narrow gap
    add(TargetKind::AirFreshener, 1218.0, 126.0, &mut seed); // bottom narrow gap
    add(TargetKind::ScrubberBot, 1400.0, 60.0, &mut seed);
    add(TargetKind::ToiletPaper, 1660.0, 100.0, &mut seed); // in corridor
    add(TargetKind::RubberDuck, 1820.0, 44.0, &mut seed);
    add(TargetKind::Plunger, 1900.0, 158.0, &mut seed);
    add(TargetKind::ToiletBrush, 2080.0, 104.0, &mut seed); // behind final gate

    let ports = vec![
        DronePort { x: 560.0, y: 100.0, phase: 0.0 },
        DronePort { x: 1320.0, y: 44.0, phase: 1.3 },
        DronePort { x: 1760.0, y: 158.0, phase: 2.1 },
    ];

    let runway = (2200.0, 78.0, 170.0, 44.0);

    Level { name: "PORCELAIN THRONE", length, walls, targets, ports, runway }
}

// ---------------------------------------------------------------------------
// Game
// ---------------------------------------------------------------------------

pub struct ScrollGame {
    level: Level,
    manta: Manta,
    projectiles: Vec<Projectile>,
    stars: Vec<Star>,
    camera_x: f32,
    acc: f32,
    last: f64,
    score: u32,
    hi: u32,
    shake: f32,
    time: f32,
    started: bool,
    debug: bool,
    msg: Option<(String, f32)>,
}

impl ScrollGame {
    pub async fn new() -> Self {
        let level = build_level();
        let mut rng = RngState::seed_from_u64(0xC0FFEE);
        let mut stars = Vec::with_capacity(90);
        for _ in 0..90 {
            stars.push(Star {
                x: rng.gen_range(0.0f32..SCREEN_W),
                y: rng.gen_range(0.0f32..SCREEN_H),
                b: rng.gen_range(0.25f32..1.0f32),
            });
        }

        let mut game = Self {
            level,
            manta: Manta::new(40.0, (HULL_TOP + HULL_BOTTOM) * 0.5),
            projectiles: Vec::new(),
            stars,
            camera_x: 0.0,
            acc: 0.0,
            last: get_time(),
            score: 0,
            hi: 0,
            shake: 0.0,
            time: 0.0,
            started: false,
            debug: false,
            msg: Some(("PRESS FIRE TO LAUNCH".to_string(), f32::INFINITY)),
        };
        game.update_camera();
        game
    }

    pub async fn run(&mut self) {
        loop {
            let now = get_time();
            let frame = ((now - self.last) as f32).min(MAX_FRAME_TIME);
            self.last = now;
            self.acc += frame;
            while self.acc >= FIXED_DT {
                self.fixed_update(FIXED_DT);
                self.acc -= FIXED_DT;
            }
            self.render();
            next_frame().await;
        }
    }

    fn targets_left(&self) -> usize {
        self.level.targets.iter().filter(|t| !t.destroyed).count()
    }

    fn update_camera(&mut self) {
        let max_cam = (self.level.length - SCREEN_W).max(0.0);
        self.camera_x = (self.manta.x - PLAYER_SCREEN_X).clamp(0.0, max_cam);
    }

    fn fixed_update(&mut self, dt: f32) {
        self.time += dt;

        // ---- input ----
        let up = is_key_down(KeyCode::Up) || is_key_down(KeyCode::W);
        let down = is_key_down(KeyCode::Down) || is_key_down(KeyCode::S);
        let left = is_key_down(KeyCode::Left) || is_key_down(KeyCode::A);
        let right = is_key_down(KeyCode::Right) || is_key_down(KeyCode::D);
        let fire = is_key_down(KeyCode::Space) || is_key_down(KeyCode::LeftControl);
        let fire_pressed = is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::LeftControl);

        // F1 toggles the debug readout.
        if is_key_pressed(KeyCode::F1) {
            self.debug = !self.debug;
        }

        // Wait for launch (like the original, which starts on the fire button).
        if !self.started {
            if fire_pressed {
                self.started = true;
                self.msg = None;
                self.time = 0.0;
            }
            return;
        }

        // Age timed messages; infinite ones (e.g. LAND NOW!) persist.
        let mut clear_msg = false;
        if let Some((_, t)) = self.msg.as_mut() {
            if t.is_finite() {
                *t -= dt;
                if *t <= 0.0 {
                    clear_msg = true;
                }
            }
        }
        if clear_msg {
            self.msg = None;
        }

        // ---- timers ----
        if self.manta.invuln > 0.0 { self.manta.invuln -= dt; }
        if self.manta.backward_roll > 0.0 { self.manta.backward_roll -= dt; }
        if self.manta.fire_cd > 0.0 { self.manta.fire_cd -= dt; }
        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 18.0).max(0.0);
        }

        // ---- 90 degree roll (edge-on) ----
        // Fire + Up/Down goes edge-on; can't shoot while edge-on.
        self.manta.edge_on = fire && (up || down);

        // ---- throttle ----
        let input_dir = (right as i32 - left as i32) as f32;
        let prev_speed = self.manta.speed;
        if input_dir != 0.0 {
            self.manta.speed += input_dir * ACCEL * dt;
        } else {
            // Relax toward the cruise speed in the current direction.
            let cruise = if self.manta.speed >= 0.0 { CRUISE } else { -CRUISE };
            self.manta.speed += (cruise - self.manta.speed) * (3.0 * dt).min(1.0);
        }
        self.manta.speed = self.manta.speed.clamp(-MAX_SPEED, MAX_SPEED);

        // Reverse detection -> backward roll (+ brief invulnerability / altitude pop)
        if prev_speed * self.manta.speed < 0.0
            && self.manta.backward_roll <= 0.0
            && prev_speed.abs() > MIN_REVERSE_SPEED
        {
            self.manta.backward_roll = 0.42;
            self.manta.invuln = self.manta.invuln.max(0.55);
        }
        if self.manta.speed.abs() > 1.0 {
            self.manta.facing = if self.manta.speed >= 0.0 { 1.0 } else { -1.0 };
        }

        // ---- vertical ----
        let vy = (down as i32 - up as i32) as f32;
        self.manta.y += vy * VSPEED * dt;
        self.manta.y = self.manta.y.clamp(HULL_TOP + 6.0, HULL_BOTTOM - 6.0);

        // Bank visual eases toward the vertical input.
        let target_bank = vy * 14.0;
        self.manta.bank += (target_bank - self.manta.bank) * (8.0 * dt).min(1.0);

        // ---- move ----
        self.manta.x = (self.manta.x + self.manta.speed * dt).clamp(8.0, self.level.length - 8.0);
        self.manta.engine += dt * (6.0 + self.manta.speed.abs() * 0.05);

        // ---- fire ----
        if fire && !self.manta.edge_on && self.manta.fire_cd <= 0.0 {
            self.manta.fire_cd = FIRE_COOLDOWN;
            let f = self.manta.facing;
            let mx = self.manta.x;
            let my = self.manta.y;
            self.projectiles.push(Projectile { x: mx + f * 10.0, y: my - 3.0, vx: f * PROJ_SPEED, life: 0.9 });
            self.projectiles.push(Projectile { x: mx + f * 10.0, y: my + 3.0, vx: f * PROJ_SPEED, life: 0.9 });
        }

        // ---- projectiles ----
        for p in self.projectiles.iter_mut() {
            p.x += p.vx * dt;
            p.life -= dt;
        }

        // projectiles vs targets
        let mut gained = 0u32;
        for p in self.projectiles.iter_mut() {
            if p.life <= 0.0 { continue; }
            for t in self.level.targets.iter_mut() {
                if t.destroyed { continue; }
                let dx = p.x - t.x;
                let dy = p.y - t.y;
                let r = t.kind.radius() + 3.0;
                if dx * dx + dy * dy <= r * r {
                    t.health = t.health.saturating_sub(1);
                    if t.health == 0 {
                        t.destroyed = true;
                        gained += t.kind.score();
                    }
                    p.life = 0.0;
                    break;
                }
            }
        }
        // projectiles vs walls
        for p in self.projectiles.iter_mut() {
            if p.life <= 0.0 { continue; }
            for w in &self.level.walls {
                if point_in_rect(p.x, p.y, w.rect()) {
                    p.life = 0.0;
                    break;
                }
            }
        }
        self.projectiles.retain(|p| p.life > 0.0);

        if gained > 0 {
            self.score += gained;
            self.hi = self.hi.max(self.score);
        }

        // ---- manta vs walls ----
        let hb = self.manta.hitbox();
        let mut crashed = false;
        for w in &self.level.walls {
            if rects_overlap(hb, w.rect()) {
                crashed = true;
                break;
            }
        }
        if crashed && self.manta.invuln <= 0.0 {
            self.manta.lives = self.manta.lives.saturating_sub(1);
            self.manta.invuln = 2.0;
            self.shake = 7.0;
            self.manta.speed = -self.manta.facing * 55.0;
            self.manta.backward_roll = self.manta.backward_roll.max(0.42);
            self.manta.x = (self.manta.x - self.manta.facing * 26.0).clamp(8.0, self.level.length - 8.0);
            if self.manta.lives == 0 {
                self.started = false;
                self.msg = Some(("GAME OVER - PRESS FIRE".to_string(), f32::INFINITY));
                self.manta = Manta::new(40.0, (HULL_TOP + HULL_BOTTOM) * 0.5);
                self.projectiles.clear();
                self.time = 0.0;
            }
        }

        // ---- objectives ----
        if self.targets_left() == 0 {
            self.msg = Some(("LAND NOW!".to_string(), f32::INFINITY));
        }

        self.update_camera();
    }

    // -----------------------------------------------------------------------
    // Rendering
    // -----------------------------------------------------------------------

    fn render(&self) {
        clear_background(SPACE);

        // Everything (world, stars and HUD) is drawn in the 320x200 camera space
        // so it all scales to the window together.
        let camera = Camera2D {
            target: vec2(SCREEN_W / 2.0, SCREEN_H / 2.0),
            zoom: vec2(2.0 / SCREEN_W, 2.0 / SCREEN_H),
            ..Default::default()
        };
        set_camera(&camera);

        // Stars live in screen space and stay put while the hull scrolls,
        // recreating the original's fake-parallax illusion.
        for s in &self.stars {
            let c = Color::new(s.b, s.b, s.b * 0.95, 1.0);
            draw_rectangle(s.x, s.y, 1.0, 1.0, c);
        }

        let shake = if self.shake > 0.0 {
            let a = self.time * 60.0;
            vec2(a.sin() * self.shake * 0.4, (a * 1.7).cos() * self.shake * 0.4)
        } else {
            Vec2::ZERO
        };
        let ox = self.camera_x + shake.x;
        let oy = shake.y;

        self.draw_hull(ox, oy);
        self.draw_runway(ox, oy);
        for w in &self.level.walls {
            self.draw_wall(w, ox, oy);
        }
        for p in &self.level.ports {
            self.draw_port(p, ox, oy);
        }
        for t in &self.level.targets {
            if !t.destroyed {
                self.draw_target(t, ox, oy);
            }
        }
        for p in &self.projectiles {
            draw_rectangle(p.x - ox - 1.0, p.y - oy - 1.0, 4.0, 2.0, YELLOW);
        }
        self.draw_manta(ox, oy);

        self.draw_hud();
        set_default_camera();
    }

    fn draw_hull(&self, ox: f32, oy: f32) {
        // Main hull band (draw enough to cover the screen plus shake).
        draw_rectangle(0.0, HULL_TOP + oy, SCREEN_W, HULL_BOTTOM - HULL_TOP, PORCELAIN);

        // Panel seams every 24 world units.
        let start = (ox / 24.0).floor() as i32 * 24;
        let mut sx = start as f32;
        while sx - ox < SCREEN_W + 24.0 {
            let x = sx - ox;
            draw_rectangle(x, HULL_TOP + oy, 1.0, HULL_BOTTOM - HULL_TOP, PORCELAIN_SEAM);
            sx += 24.0;
        }
        // Long horizontal accent line.
        draw_rectangle(0.0, HULL_TOP + 3.0 + oy, SCREEN_W, 1.0, PORCELAIN_DARK);
        draw_rectangle(0.0, HULL_BOTTOM - 4.0 + oy, SCREEN_W, 1.0, PORCELAIN_DARK);

        // Gold trim stripes at the hull edges.
        draw_rectangle(0.0, HULL_TOP + oy, SCREEN_W, 2.0, GOLD);
        draw_rectangle(0.0, HULL_BOTTOM - 2.0 + oy, SCREEN_W, 2.0, GOLD);
    }

    fn draw_runway(&self, ox: f32, oy: f32) {
        let r = self.level.runway;
        let x = r.0 - ox;
        let y = r.1 + oy;
        draw_rectangle(x, y, r.2, r.3, RUNWAY);
        draw_rectangle_lines(x, y, r.2, r.3, 1.5, GOLD);
        // Dashed centre line + chevrons.
        let mut cx = x + 6.0;
        while cx < x + r.2 - 6.0 {
            draw_rectangle(cx, y + r.3 * 0.5 - 1.0, 8.0, 2.0, Color::new(0.9, 0.9, 0.9, 0.8));
            cx += 16.0;
        }
        for i in 0..4 {
            let bx = x + 12.0 + i as f32 * 40.0;
            draw_triangle(
                Vec2::new(bx, y + 8.0),
                Vec2::new(bx, y + r.3 - 8.0),
                Vec2::new(bx + 10.0, y + r.3 * 0.5),
                Color::new(0.85, 0.7, 0.1, 0.9),
            );
        }
    }

    fn draw_wall(&self, w: &Wall, ox: f32, oy: f32) {
        let x = w.x - ox;
        let y = w.y + oy;
        if x > SCREEN_W || x + w.w < 0.0 {
            return;
        }
        draw_rectangle(x, y, w.w, w.h, WALL_FILL);
        draw_rectangle(x, y, w.w, 3.0, Color::new(0.72, 0.73, 0.78, 1.0));
        draw_rectangle(x, y + w.h - 3.0, w.w, 3.0, WALL_EDGE);
        draw_rectangle_lines(x, y, w.w, w.h, 1.0, WALL_EDGE);
        // Hazard stripes on the face.
        let mut sy = y + 6.0;
        while sy < y + w.h - 6.0 {
            draw_rectangle(x + 2.0, sy, w.w - 4.0, 2.0, Color::new(0.5, 0.5, 0.55, 0.7));
            sy += 8.0;
        }
    }

    fn draw_port(&self, p: &DronePort, ox: f32, oy: f32) {
        let x = p.x - ox;
        let y = p.y + oy;
        if x < -12.0 || x > SCREEN_W + 12.0 {
            return;
        }
        draw_circle(x, y, 8.0, Color::new(0.25, 0.26, 0.30, 1.0));
        draw_circle_lines(x, y, 8.0, 1.5, WALL_EDGE);
        let blink = 0.5 + 0.5 * (self.time * 4.0 + p.phase).sin();
        draw_circle(x, y, 3.0, Color::new(1.0, blink * 0.8, 0.1, 1.0));
    }

    fn draw_target(&self, t: &Target, ox: f32, oy: f32) {
        let x = t.x - ox;
        let y = t.y + oy;
        if x < -14.0 || x > SCREEN_W + 14.0 {
            return;
        }
        let bob = (self.time * 2.0 + t.phase).sin() * 1.0;
        let y = y + bob;
        // Flash white briefly when hit.
        let hit = t.health < t.max_health && t.health > 0;

        match t.kind {
            TargetKind::ToiletPaper => {
                draw_circle(x, y, 6.0, WHITE);
                draw_circle(x, y, 2.0, PORCELAIN_DARK);
                draw_rectangle(x - 6.0, y - 1.0, 12.0, 2.0, Color::new(0.8, 0.8, 0.85, 1.0));
            }
            TargetKind::RubberDuck => {
                draw_circle(x, y, 6.0, Color::new(1.0, 0.85, 0.1, 1.0));
                draw_circle(x - 3.0, y - 5.0, 3.5, Color::new(1.0, 0.9, 0.2, 1.0));
                draw_triangle(
                    Vec2::new(x + 5.0, y - 1.0),
                    Vec2::new(x + 5.0, y + 2.0),
                    Vec2::new(x + 10.0, y + 0.5),
                    Color::new(1.0, 0.5, 0.05, 1.0),
                );
                draw_circle(x - 3.5, y - 6.0, 0.8, BLACK);
            }
            TargetKind::AirFreshener => {
                draw_rectangle(x - 4.0, y - 6.0, 8.0, 12.0, Color::new(0.2, 0.85, 0.4, 1.0));
                draw_rectangle(x - 2.0, y - 9.0, 4.0, 3.0, Color::new(0.1, 0.5, 0.2, 1.0));
                draw_rectangle_lines(x - 4.0, y - 6.0, 8.0, 12.0, 1.0, Color::new(0.1, 0.5, 0.2, 1.0));
            }
            TargetKind::Plunger => {
                draw_rectangle(x - 1.0, y - 8.0, 2.0, 10.0, Color::new(0.65, 0.45, 0.2, 1.0));
                draw_circle(x, y + 4.0, 5.0, Color::new(0.75, 0.35, 0.15, 1.0));
                draw_rectangle(x - 5.0, y + 4.0, 10.0, 3.0, Color::new(0.55, 0.25, 0.1, 1.0));
            }
            TargetKind::ToiletBrush => {
                draw_rectangle(x - 1.0, y - 9.0, 2.0, 8.0, Color::new(0.9, 0.9, 0.95, 1.0));
                draw_circle(x, y - 3.0, 4.0, Color::new(0.85, 0.9, 0.95, 1.0));
                draw_rectangle(x - 4.0, y - 3.0, 8.0, 8.0, Color::new(0.7, 0.8, 0.9, 1.0));
            }
            TargetKind::ScrubberBot => {
                draw_rectangle(x - 5.0, y - 5.0, 10.0, 10.0, Color::new(0.4, 0.45, 0.55, 1.0));
                draw_rectangle_lines(x - 5.0, y - 5.0, 10.0, 10.0, 1.0, Color::new(0.2, 0.25, 0.35, 1.0));
                draw_circle(x, y, 2.0, Color::new(1.0, 0.3, 0.2, 1.0));
                draw_rectangle(x - 6.0, y + 5.0, 12.0, 2.0, Color::new(0.9, 0.9, 0.5, 1.0));
            }
        }

        if hit {
            draw_circle_lines(x, y, t.kind.radius() + 2.0, 1.0, WHITE);
        }
    }

    fn draw_manta(&self, ox: f32, oy: f32) {
        // Invulnerability blink.
        if self.manta.invuln > 0.0 && (self.time * 12.0) as i32 % 2 == 0 {
            return;
        }
        let x = self.manta.x - ox;
        let y = self.manta.y + oy;
        let f = self.manta.facing;

        if self.manta.edge_on {
            // Wings rolled vertical: from above the Manta is a thin horizontal
            // sliver, small enough to slip through a narrow slit.
            let ex = x - 9.0 * f;
            draw_rectangle(x - 8.0, y - 1.5, 17.0, 3.0, Color::new(0.9, 0.93, 1.0, 1.0));
            draw_triangle(
                Vec2::new(x + 9.0 * f, y - 2.0),
                Vec2::new(x + 9.0 * f, y + 2.0),
                Vec2::new(x + 13.0 * f, y),
                Color::new(0.6, 0.75, 1.0, 1.0),
            );
            draw_triangle(
                Vec2::new(ex, y - 1.5),
                Vec2::new(ex, y + 1.5),
                Vec2::new(ex - 5.0 * f, y),
                Color::new(1.0, 0.6, 0.1, 0.9),
            );
            return;
        }

        // Engine flame.
        let ex = x - 9.0 * f;
        let flick = 4.0 + (self.manta.engine * 3.0).sin() * 2.0;
        draw_triangle(
            Vec2::new(ex, y - 3.0),
            Vec2::new(ex, y + 3.0),
            Vec2::new(ex - flick * f, y),
            Color::new(1.0, 0.65, 0.1, 0.9),
        );
        draw_triangle(
            Vec2::new(ex, y - 1.6),
            Vec2::new(ex, y + 1.6),
            Vec2::new(ex - flick * 0.6 * f, y),
            Color::new(1.0, 0.95, 0.6, 0.95),
        );

        // Body: a diamond arrow, banked by vertical input and squashed during a
        // backward roll to read as a barrel roll.
        let pts = [(11.0, 0.0), (-2.0, -7.0), (-8.0, 0.0), (-2.0, 7.0)];
        let squash = if self.manta.backward_roll > 0.0 {
            let p = (1.0 - self.manta.backward_roll / 0.42).clamp(0.0, 1.0);
            (p * std::f32::consts::TAU).cos().abs().max(0.18)
        } else {
            1.0
        };
        let rot = self.manta.bank.to_radians();
        let (s, c) = rot.sin_cos();
        let tp: Vec<Vec2> = pts
            .iter()
            .map(|&(px, py)| {
                let px = px * f;
                let py = py * squash;
                Vec2::new(x + px * c - py * s, y + px * s + py * c)
            })
            .collect();
        draw_triangle(tp[0], tp[1], tp[3], Color::new(0.92, 0.95, 1.0, 1.0));
        draw_triangle(tp[1], tp[2], tp[3], Color::new(0.72, 0.78, 0.9, 1.0));
        draw_circle(x + 2.0 * f, y, 2.2, Color::new(0.25, 0.65, 1.0, 1.0));
    }

    fn draw_hud(&self) {
        // Score / hi-score.
        draw_text(&format!("{:06}", self.score), 6.0, 12.0, 14.0, WHITE);
        let hi = format!("HI {:06}", self.hi);
        let d = measure_text(&hi, None, 14, 1.0);
        draw_text(&hi, SCREEN_W - d.width - 6.0, 12.0, 14.0, YELLOW);

        // Lives as little Mantas.
        for i in 0..self.manta.lives.min(6) {
            let bx = 8.0 + i as f32 * 11.0;
            let by = 22.0;
            draw_triangle(
                Vec2::new(bx + 4.0, by),
                Vec2::new(bx, by + 6.0),
                Vec2::new(bx + 8.0, by + 6.0),
                Color::new(0.9, 0.95, 1.0, 1.0),
            );
        }

        // Remaining targets.
        let left = self.targets_left();
        draw_text(&format!("TARGETS {:02}", left), 6.0, 196.0, 12.0, Color::new(0.8, 0.85, 0.9, 1.0));

        // Debug readout (toggle with F1): position, speed, altitude, lives, invuln.
        if self.debug {
            draw_text(
                &format!("X{:4.0} V{:4.0} Y{:3.0} L{} I{:.1}", self.manta.x, self.manta.speed, self.manta.y, self.manta.lives, self.manta.invuln.max(0.0)),
                6.0,
                186.0,
                12.0,
                Color::new(0.3, 1.0, 0.4, 1.0),
            );
        }

        // Dreadnought name.
        let name = self.level.name;
        let d = measure_text(name, None, 12, 1.0);
        draw_text(name, (SCREEN_W - d.width) / 2.0, 12.0, 12.0, Color::new(0.7, 0.7, 0.8, 1.0));

        // Centre message.
        if let Some((m, _)) = &self.msg {
            let flash = m == "LAND NOW!" && (self.time * 4.0) as i32 % 2 == 0;
            if !flash {
                let d = measure_text(m, None, 20, 1.0);
                draw_text(m, (SCREEN_W - d.width) / 2.0, 100.0, 20.0, GOLD);
            }
        }
    }
}
