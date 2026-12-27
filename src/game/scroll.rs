//! Uridium-style scrolling gameplay (Urinium).
//!
//! Core loop, faithful to the original's structure:
//!
//! * The Manta flies at a fixed altitude over a long dreadnought hull.
//! * `Up`/`Down` move it vertically; `Left`/`Right` are a throttle (the hull
//!   scrolls underneath, in either direction).
//! * Holding against travel past the minimum speed triggers a **backward roll**
//!   (reverse + brief invulnerability).
//! * `Fire` shoots; `Fire` + `Up`/`Down` performs a **90 degree roll**, going
//!   edge-on so the Manta fits through narrow slits.
//! * Fighters attack in waves, elite fighters hunt you down, and flashing drone
//!   ports release **indestructible** homing drones you must outfly.
//!
//! Once every surface target is gone the Manta can land, pull fuel rods against the
//! clock and escape to the next of fifteen dreadnoughts.

use macroquad::prelude::*;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use crate::game::audio::{set_music_phase, AudioEngine, MusicPhase, SfxType};
use crate::game::rng::{Rng, RngState};
use crate::game::theme;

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

// Player tuning (logical pixels per second).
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
const MANTA_EDGE_HALF_H: f32 = 1.5;

const START_LIVES: u32 = 3;
const EXTRA_LIFE_INTERVAL: u32 = 10_000;

// ---------------------------------------------------------------------------
// Palette
// ---------------------------------------------------------------------------

const PORCELAIN_DARK: Color = Color::new(0.68, 0.69, 0.74, 1.0);
const WALL_FILL: Color = Color::new(0.58, 0.59, 0.64, 1.0);
const WALL_EDGE: Color = Color::new(0.36, 0.37, 0.42, 1.0);
const GOLD: Color = Color::new(1.0, 0.84, 0.15, 1.0);
const RUNWAY: Color = Color::new(0.30, 0.32, 0.38, 1.0);

// Shots get a dark outline so they read against light hulls too.
const SHOT_OUTLINE: Color = Color::new(0.03, 0.03, 0.08, 0.95);
const PLAYER_SHOT: Color = Color::new(0.65, 1.0, 1.0, 1.0);
const ENEMY_SHOT: Color = Color::new(1.0, 0.45, 0.1, 1.0);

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

fn circle_hits_rect(cx: f32, cy: f32, cr: f32, r: Rect2) -> bool {
    let nx = cx.clamp(r.0, r.0 + r.2);
    let ny = cy.clamp(r.1, r.1 + r.3);
    let dx = cx - nx;
    let dy = cy - ny;
    dx * dx + dy * dy <= cr * cr
}

fn mix(a: Color, b: Color, t: f32) -> Color {
    Color::new(
        a.r + (b.r - a.r) * t,
        a.g + (b.g - a.g) * t,
        a.b + (b.b - a.b) * t,
        a.a + (b.a - a.a) * t,
    )
}

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

/// What the player is doing, read once per frame.
#[derive(Default)]
struct Input {
    up: bool,
    down: bool,
    left: bool,
    right: bool,
    fire: bool,
    roll: bool,
    /// Keys that went down and have not been acted on yet. They are kept until a simulation
    /// step runs, because on a fast display some frames have none.
    pressed: HashSet<KeyCode>,
}

impl Input {
    fn read(&mut self) {
        let down = |keys: [KeyCode; 2]| keys.into_iter().any(is_key_down);
        self.up = down([KeyCode::Up, KeyCode::W]);
        self.down = down([KeyCode::Down, KeyCode::S]);
        self.left = down([KeyCode::Left, KeyCode::A]);
        self.right = down([KeyCode::Right, KeyCode::D]);
        self.fire = down([KeyCode::Space, KeyCode::LeftControl]);
        self.roll = down([KeyCode::LeftShift, KeyCode::RightShift]);
        self.pressed.extend(get_keys_pressed());
    }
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

/// A moving shot. Used for the Manta's laser and enemy fire.
#[derive(Clone, Copy)]
struct Projectile {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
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
    /// Static fighters sitting on the hull.
    parked: Vec<(f32, f32)>,
    /// Narrow gaps `(x, centre_y)` that need an edge-on roll; used for hints.
    narrow: Vec<(f32, f32)>,
    // Theme colours.
    hull: Color,
    hull_dark: Color,
    seam: Color,
    accent: Color,
    space: Color,
}

// --- enemies ---------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum EnemyKind {
    /// Fast fighter, attacks in waves.
    Fighter,
    /// Tougher lone hunter worth big points.
    Elite,
    /// Parked on the hull, shoots as you pass.
    Parked,
}

impl EnemyKind {
    fn score(self) -> u32 {
        match self {
            EnemyKind::Fighter => 100,
            EnemyKind::Elite => 500,
            EnemyKind::Parked => 100,
        }
    }

    fn health(self) -> u32 {
        match self {
            EnemyKind::Elite => 2,
            _ => 1,
        }
    }

    fn radius(self) -> f32 {
        match self {
            EnemyKind::Elite => 8.0,
            _ => 7.0,
        }
    }
}

struct Enemy {
    kind: EnemyKind,
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    health: u32,
    fire_cd: f32,
    phase: f32,
    age: f32,
    active: bool,
}

impl Enemy {
    fn new(kind: EnemyKind, x: f32, y: f32, vx: f32, vy: f32, fire_cd: f32, phase: f32) -> Self {
        Self {
            kind,
            x,
            y,
            vx,
            vy,
            health: kind.health(),
            fire_cd,
            phase,
            age: 0.0,
            active: true,
        }
    }
}

/// An indestructible homing drone released by a defence port.
struct Drone {
    x: f32,
    y: f32,
    vx: f32,
    vy: f32,
    life: f32,
    spin: f32,
}

/// A short-lived explosion ring for visual feedback.
struct Burst {
    x: f32,
    y: f32,
    life: f32,
    max: f32,
    big: bool,
}

// --- audio -----------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    /// Provided by `web/index.html`: push generated mono samples to Web Audio.
    fn js_audio_push(ptr: *const f32, len: usize);
}

/// Audio facade. On desktop the SID synth is streamed through CPAL; on the web
/// the game loop generates samples and hands them to Web Audio.
struct Audio {
    engine: Arc<Mutex<AudioEngine>>,
    #[cfg(not(target_arch = "wasm32"))]
    output: Option<crate::game::audio_output::AudioOutput>,
}

impl Audio {
    fn new() -> Self {
        let engine = Arc::new(Mutex::new(AudioEngine::new()));
        #[cfg(not(target_arch = "wasm32"))]
        {
            let output = crate::game::audio_output::AudioOutput::new(Arc::clone(&engine)).ok();
            Self { engine, output }
        }
        #[cfg(target_arch = "wasm32")]
        {
            Self { engine }
        }
    }

    fn sfx(&self, sfx: SfxType) {
        if let Ok(mut engine) = self.engine.lock() {
            engine.play_sfx(sfx);
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn update(&self, _dt: f32, phase: MusicPhase) {
        if let Some(output) = &self.output {
            output.update_engine(phase);
        } else if let Ok(mut engine) = self.engine.lock() {
            set_music_phase(&mut engine, phase);
        }
    }

    #[cfg(target_arch = "wasm32")]
    fn update(&self, dt: f32, phase: MusicPhase) {
        if let Ok(mut engine) = self.engine.lock() {
            set_music_phase(&mut engine, phase);
            engine.generate_samples(dt);
            let samples = engine.get_buffer();
            if !samples.is_empty() {
                unsafe {
                    js_audio_push(samples.as_ptr(), samples.len());
                }
            }
        }
    }
}

// --- the Manta -------------------------------------------------------------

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
            lives: START_LIVES,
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

    fn radius(&self) -> f32 {
        if self.edge_on {
            3.0
        } else {
            7.0
        }
    }
}

// ---------------------------------------------------------------------------
// Level construction
// ---------------------------------------------------------------------------

fn build_level(index: usize) -> Level {
    let length = 2400.0;

    let walls = vec![
        // Gate with a central gap.
        Wall {
            x: 380.0,
            y: HULL_TOP,
            w: 16.0,
            h: 54.0,
        },
        Wall {
            x: 380.0,
            y: 120.0,
            w: 16.0,
            h: 54.0,
        },
        // Central pillar: go over or under.
        Wall {
            x: 760.0,
            y: 68.0,
            w: 16.0,
            h: 64.0,
        },
        // Narrow slit: only fits when rolled edge-on.
        Wall {
            x: 1150.0,
            y: HULL_TOP,
            w: 16.0,
            h: 66.5,
        },
        Wall {
            x: 1150.0,
            y: 101.5,
            w: 16.0,
            h: 72.5,
        },
        // Long corridor.
        Wall {
            x: 1550.0,
            y: HULL_TOP,
            w: 200.0,
            h: 30.0,
        },
        Wall {
            x: 1550.0,
            y: 144.0,
            w: 200.0,
            h: 30.0,
        },
        // Final gate before the runway.
        Wall {
            x: 2000.0,
            y: HULL_TOP,
            w: 16.0,
            h: 70.0,
        },
        Wall {
            x: 2000.0,
            y: 116.0,
            w: 16.0,
            h: 58.0,
        },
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
    add(TargetKind::ToiletBrush, 1218.0, 74.0, &mut seed); // top of the slit
    add(TargetKind::AirFreshener, 1218.0, 126.0, &mut seed); // bottom of the slit
    add(TargetKind::ScrubberBot, 1400.0, 60.0, &mut seed);
    add(TargetKind::ToiletPaper, 1660.0, 100.0, &mut seed); // in corridor
    add(TargetKind::RubberDuck, 1820.0, 44.0, &mut seed);
    add(TargetKind::Plunger, 1900.0, 158.0, &mut seed);
    add(TargetKind::ToiletBrush, 2080.0, 104.0, &mut seed); // behind final gate

    let ports = vec![
        DronePort {
            x: 560.0,
            y: 100.0,
            phase: 0.0,
        },
        DronePort {
            x: 1320.0,
            y: 44.0,
            phase: 1.3,
        },
        DronePort {
            x: 1760.0,
            y: 158.0,
            phase: 2.1,
        },
    ];

    let runway = (2200.0, 78.0, 170.0, 44.0);

    // Parked fighters on the hull (worth points, shoot back).
    let parked = vec![
        (560.0, 138.0),
        (980.0, 60.0),
        (1218.0, 100.0),
        (1660.0, 150.0),
        (1880.0, 90.0),
    ];

    Level {
        name: theme::theme_for(index).name,
        length,
        walls,
        targets,
        ports,
        runway,
        parked,
        narrow: vec![(1150.0, 97.0)],
        hull: theme::theme_for(index).hull,
        hull_dark: theme::theme_for(index).hull_dark,
        seam: mix(
            theme::theme_for(index).hull,
            theme::theme_for(index).hull_dark,
            0.5,
        ),
        accent: theme::theme_for(index).accent,
        space: theme::theme_for(index).space,
    }
}

// ---------------------------------------------------------------------------
// Game modes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    /// Flying over the hull, destroying the defences.
    Surface,
    /// Inside the dreadnought, pulling fuel rods before the countdown ends.
    Interior,
    /// Final overflight as the dreadnought self-destructs.
    Escape,
    /// All levels cleared.
    Victory,
}

/// The fuel-element chamber mini-game.
struct Interior {
    time_left: f32,
    cursor: f32,
    dir: f32,
    speed: f32,
    zone: f32,
    zone_half: f32,
    rods: u32,
    flash: f32,
    flash_ok: bool,
}

impl Interior {
    fn new() -> Self {
        Self {
            time_left: 15.0,
            cursor: 0.0,
            dir: 1.0,
            speed: 1.1,
            zone: 0.5,
            zone_half: 0.16,
            rods: 0,
            flash: 0.0,
            flash_ok: false,
        }
    }
}

// ---------------------------------------------------------------------------
// Game
// ---------------------------------------------------------------------------

pub struct ScrollGame {
    level: Level,
    level_index: usize,
    mode: Mode,
    interior: Option<Interior>,
    can_land: bool,
    landing_progress: f32,
    escape_timer: f32,
    escape_burst_timer: f32,
    manta: Manta,
    projectiles: Vec<Projectile>,
    enemy_shots: Vec<Projectile>,
    enemies: Vec<Enemy>,
    drones: Vec<Drone>,
    bursts: Vec<Burst>,
    stars: Vec<Star>,
    audio: Audio,
    input: Input,
    rng: RngState,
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
    wave_timer: f32,
    elite_timer: f32,
    drone_timer: f32,
}

impl Default for ScrollGame {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollGame {
    pub fn new() -> Self {
        Self::with_audio(Audio::new(), get_time())
    }

    fn with_audio(audio: Audio, now: f64) -> Self {
        let level = build_level(0);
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
            level_index: 0,
            mode: Mode::Surface,
            interior: None,
            can_land: false,
            landing_progress: 0.0,
            escape_timer: 0.0,
            escape_burst_timer: 0.0,
            manta: Manta::new(40.0, (HULL_TOP + HULL_BOTTOM) * 0.5),
            projectiles: Vec::new(),
            enemy_shots: Vec::new(),
            enemies: Vec::new(),
            drones: Vec::new(),
            bursts: Vec::new(),
            stars,
            audio,
            input: Input::default(),
            rng: RngState::seed_from_u64((now * 1_000_000.0) as u64),
            camera_x: 0.0,
            acc: 0.0,
            last: now,
            score: 0,
            hi: 0,
            shake: 0.0,
            time: 0.0,
            started: false,
            debug: false,
            msg: Some(("PRESS FIRE TO LAUNCH".to_string(), f32::INFINITY)),
            wave_timer: 4.0,
            elite_timer: 14.0,
            drone_timer: 3.0,
        };
        game.spawn_parked();
        game.update_camera();
        game
    }

    pub async fn run(&mut self) {
        loop {
            self.input.read();
            self.advance(get_time());
            self.render();
            next_frame().await;
        }
    }

    /// Run as many fixed steps as fit in the time since the last frame, possibly none.
    fn advance(&mut self, now: f64) {
        let frame = ((now - self.last) as f32).min(MAX_FRAME_TIME);
        self.last = now;
        self.acc += frame;
        while self.acc >= FIXED_DT {
            self.fixed_update(FIXED_DT);
            self.acc -= FIXED_DT;
        }
    }

    fn targets_left(&self) -> usize {
        self.level.targets.iter().filter(|t| !t.destroyed).count()
    }

    fn update_camera(&mut self) {
        let max_cam = (self.level.length - SCREEN_W).max(0.0);
        self.camera_x = (self.manta.x - PLAYER_SCREEN_X).clamp(0.0, max_cam);
    }

    fn spawn_parked(&mut self) {
        for &(x, y) in &self.level.parked {
            self.enemies
                .push(Enemy::new(EnemyKind::Parked, x, y, 0.0, 0.0, 1.0, x * 0.01));
        }
    }

    fn add_score(&mut self, points: u32) {
        let before = self.score / EXTRA_LIFE_INTERVAL;
        self.score += points;
        self.hi = self.hi.max(self.score);
        if self.score / EXTRA_LIFE_INTERVAL > before {
            self.manta.lives += 1;
            self.msg = Some(("BONUS MANTA!".to_string(), 1.6));
            self.audio.sfx(SfxType::PickupBonus);
        }
    }

    fn burst(&mut self, x: f32, y: f32, big: bool) {
        self.bursts.push(Burst {
            x,
            y,
            life: 0.45,
            max: 0.45,
            big,
        });
    }

    fn damage_player(&mut self) {
        if self.manta.invuln > 0.0 {
            return;
        }
        self.manta.lives = self.manta.lives.saturating_sub(1);
        self.manta.invuln = 2.0;
        self.shake = 7.0;
        self.manta.speed = -self.manta.facing * 55.0;
        self.manta.backward_roll = self.manta.backward_roll.max(0.42);
        self.manta.x =
            (self.manta.x - self.manta.facing * 26.0).clamp(8.0, self.level.length - 8.0);
        self.burst(self.manta.x, self.manta.y, true);
        self.audio.sfx(SfxType::ExplosionMedium);

        if self.manta.lives == 0 {
            // The final score stays on screen until the next launch.
            self.start_level(0);
            self.manta.lives = START_LIVES;
            self.started = false;
            self.msg = Some(("GAME OVER - PRESS FIRE".to_string(), f32::INFINITY));
        }
    }

    // -----------------------------------------------------------------------
    // Update
    // -----------------------------------------------------------------------

    fn fixed_update(&mut self, dt: f32) {
        self.time += dt;

        // ---- input ----
        let Input {
            up,
            down,
            left,
            right,
            fire,
            roll,
            ..
        } = self.input;
        // Taking the presses means each one counts once, however many steps this frame has.
        let pressed = std::mem::take(&mut self.input.pressed);
        let fire_pressed =
            pressed.contains(&KeyCode::Space) || pressed.contains(&KeyCode::LeftControl);

        if pressed.contains(&KeyCode::F1) {
            self.debug = !self.debug;
        }

        // Wait for launch.
        if !self.started {
            if fire_pressed {
                self.started = true;
                self.score = 0;
                self.msg = None;
                self.time = 0.0;
            }
            self.audio.update(dt, MusicPhase::Ready);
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

        // Debug skips (enabled with F1).
        if self.debug {
            if pressed.contains(&KeyCode::T) {
                for t in self.level.targets.iter_mut() {
                    t.destroyed = true;
                    t.health = 0;
                }
            }
            if pressed.contains(&KeyCode::I) {
                self.enter_interior();
                return;
            }
            if pressed.contains(&KeyCode::O) {
                self.enter_escape();
                return;
            }
            if pressed.contains(&KeyCode::L) {
                let r = self.level.runway;
                self.manta.x = r.0 + 10.0;
                self.manta.y = r.1 + r.3 * 0.5;
                self.update_camera();
            }
            if pressed.contains(&KeyCode::N) {
                if let Some(&(nx, ny)) = self.level.narrow.first() {
                    self.manta.x = nx - 130.0;
                    self.manta.y = ny;
                    self.manta.speed = 0.0;
                    self.update_camera();
                }
            }
            if pressed.contains(&KeyCode::K) {
                self.enemies.clear();
                self.drones.clear();
                self.enemy_shots.clear();
            }
            if pressed.contains(&KeyCode::V) {
                self.mode = Mode::Victory;
                return;
            }
        }

        // Mode dispatch. Surface continues below; the others are self-contained.
        match self.mode {
            Mode::Surface => {}
            Mode::Interior => {
                self.update_interior(dt, fire_pressed);
                self.update_camera();
                self.audio.update(dt, MusicPhase::Reactor);
                return;
            }
            Mode::Escape => {
                self.update_escape(dt);
                self.update_camera();
                self.audio.update(dt, MusicPhase::Escape);
                return;
            }
            Mode::Victory => {
                if fire_pressed {
                    self.restart_game();
                }
                self.audio.update(dt, MusicPhase::Victory);
                return;
            }
        }

        // ---- timers ----
        if self.manta.invuln > 0.0 {
            self.manta.invuln -= dt;
        }
        if self.manta.backward_roll > 0.0 {
            self.manta.backward_roll -= dt;
        }
        if self.manta.fire_cd > 0.0 {
            self.manta.fire_cd -= dt;
        }
        if self.shake > 0.0 {
            self.shake = (self.shake - dt * 18.0).max(0.0);
        }

        // ---- 90 degree roll (edge-on) ----
        // Hold Shift to go edge-on, or Fire + Up/Down (the original combo).
        self.manta.edge_on = roll || (fire && (up || down));

        // ---- throttle ----
        let input_dir = (right as i32 - left as i32) as f32;
        let prev_speed = self.manta.speed;
        if input_dir != 0.0 {
            self.manta.speed += input_dir * ACCEL * dt;
        } else {
            let cruise = if self.manta.speed >= 0.0 {
                CRUISE
            } else {
                -CRUISE
            };
            self.manta.speed += (cruise - self.manta.speed) * (3.0 * dt).min(1.0);
        }
        self.manta.speed = self.manta.speed.clamp(-MAX_SPEED, MAX_SPEED);

        if prev_speed * self.manta.speed < 0.0
            && self.manta.backward_roll <= 0.0
            && prev_speed.abs() > MIN_REVERSE_SPEED
        {
            self.manta.backward_roll = 0.42;
            self.manta.invuln = self.manta.invuln.max(0.55);
            self.audio.sfx(SfxType::BarrelRoll);
        }
        if self.manta.speed.abs() > 1.0 {
            self.manta.facing = if self.manta.speed >= 0.0 { 1.0 } else { -1.0 };
        }

        // ---- vertical (locked while edge-on so the roll stays on course) ----
        let vy = if self.manta.edge_on {
            0.0
        } else {
            (down as i32 - up as i32) as f32
        };
        self.manta.y += vy * VSPEED * dt;
        self.manta.y = self.manta.y.clamp(HULL_TOP + 6.0, HULL_BOTTOM - 6.0);
        self.manta.bank += (vy * 14.0 - self.manta.bank) * (8.0 * dt).min(1.0);

        // ---- move ----
        self.manta.x = (self.manta.x + self.manta.speed * dt).clamp(8.0, self.level.length - 8.0);
        self.manta.engine += dt * (6.0 + self.manta.speed.abs() * 0.05);

        // ---- fire ----
        if fire && !self.manta.edge_on && self.manta.fire_cd <= 0.0 {
            self.manta.fire_cd = FIRE_COOLDOWN;
            let f = self.manta.facing;
            let mx = self.manta.x;
            let my = self.manta.y;
            self.projectiles.push(Projectile {
                x: mx + f * 10.0,
                y: my - 3.0,
                vx: f * PROJ_SPEED,
                vy: 0.0,
                life: 0.9,
            });
            self.projectiles.push(Projectile {
                x: mx + f * 10.0,
                y: my + 3.0,
                vx: f * PROJ_SPEED,
                vy: 0.0,
                life: 0.9,
            });
            self.audio.sfx(SfxType::Fire);
        }

        self.update_projectiles(dt);
        self.update_enemies(dt);
        self.update_drones(dt);
        self.spawn_waves(dt);
        self.resolve_collisions();
        self.update_bursts(dt);

        if self.targets_left() == 0 {
            self.msg = Some(("LAND NOW!".to_string(), f32::INFINITY));
            self.can_land = true;
            let r = self.level.runway;
            let over = self.manta.x >= r.0
                && self.manta.x <= r.0 + r.2
                && self.manta.y >= r.1 - 8.0
                && self.manta.y <= r.1 + r.3 + 8.0;
            if over {
                self.landing_progress += dt;
                if self.landing_progress >= 0.9 {
                    self.enter_interior();
                    return;
                }
            } else {
                self.landing_progress = 0.0;
            }
        }

        self.update_camera();
        self.audio.update(dt, MusicPhase::Surface);
    }

    fn update_projectiles(&mut self, dt: f32) {
        for p in self.projectiles.iter_mut() {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt;
        }
        for p in self.enemy_shots.iter_mut() {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt;
        }
        // Shots stop at walls.
        let walls = &self.level.walls;
        self.projectiles
            .retain(|p| p.life > 0.0 && !walls.iter().any(|w| point_in_rect(p.x, p.y, w.rect())));
        self.enemy_shots
            .retain(|p| p.life > 0.0 && !walls.iter().any(|w| point_in_rect(p.x, p.y, w.rect())));
    }

    fn update_enemies(&mut self, dt: f32) {
        let px = self.manta.x;
        let py = self.manta.y;
        let cam_l = self.camera_x - 60.0;
        let cam_r = self.camera_x + SCREEN_W + 60.0;
        let mut shots: Vec<(f32, f32, f32, f32)> = Vec::new();

        for e in self.enemies.iter_mut() {
            if !e.active {
                continue;
            }
            e.age += dt;
            if e.fire_cd > 0.0 {
                e.fire_cd -= dt;
            }

            match e.kind {
                EnemyKind::Fighter => {
                    e.x += e.vx * dt;
                    e.y += (e.vy + (e.age * 3.0 + e.phase).sin() * 26.0) * dt;
                    if e.y < HULL_TOP + 8.0 {
                        e.y = HULL_TOP + 8.0;
                        e.vy = e.vy.abs();
                    }
                    if e.y > HULL_BOTTOM - 8.0 {
                        e.y = HULL_BOTTOM - 8.0;
                        e.vy = -e.vy.abs();
                    }
                    if e.fire_cd <= 0.0 && (px - e.x).abs() < 150.0 {
                        let d = (Vec2::new(px - e.x, py - e.y)).normalize_or_zero();
                        shots.push((e.x, e.y, d.x * 125.0, d.y * 125.0));
                        e.fire_cd = 1.3;
                    }
                }
                EnemyKind::Elite => {
                    let desired = Vec2::new(px - e.x, py - e.y).normalize_or_zero() * 100.0;
                    let steer = (desired - Vec2::new(e.vx, e.vy)) * (1.8 * dt);
                    e.vx += steer.x;
                    e.vy += steer.y;
                    let sp = Vec2::new(e.vx, e.vy).length();
                    if sp > 120.0 {
                        e.vx *= 120.0 / sp;
                        e.vy *= 120.0 / sp;
                    }
                    e.x += e.vx * dt;
                    e.y += e.vy * dt;
                    e.y = e.y.clamp(HULL_TOP + 6.0, HULL_BOTTOM - 6.0);
                    if e.fire_cd <= 0.0 {
                        let d = (Vec2::new(px - e.x, py - e.y)).normalize_or_zero();
                        shots.push((e.x, e.y, d.x * 155.0, d.y * 155.0));
                        e.fire_cd = 0.85;
                    }
                }
                EnemyKind::Parked => {
                    if e.fire_cd <= 0.0 && (px - e.x).abs() < 130.0 && (py - e.y).abs() < 80.0 {
                        let d = (Vec2::new(px - e.x, py - e.y)).normalize_or_zero();
                        shots.push((e.x, e.y, d.x * 115.0, d.y * 115.0));
                        e.fire_cd = 1.6;
                    }
                }
            }

            if e.kind != EnemyKind::Parked && (e.x < cam_l || e.x > cam_r) {
                e.active = false;
            }
        }

        for (x, y, vx, vy) in shots {
            self.enemy_shots.push(Projectile {
                x,
                y,
                vx,
                vy,
                life: 2.5,
            });
        }
        self.enemies.retain(|e| e.active);
    }

    fn update_drones(&mut self, dt: f32) {
        let px = self.manta.x;
        let py = self.manta.y;
        for d in self.drones.iter_mut() {
            d.life -= dt;
            d.spin += dt * 9.0;
            let desired = Vec2::new(px - d.x, py - d.y).normalize_or_zero() * 82.0;
            let steer = (desired - Vec2::new(d.vx, d.vy)) * (1.3 * dt);
            d.vx += steer.x;
            d.vy += steer.y;
            d.x += d.vx * dt;
            d.y += d.vy * dt;
            d.y = d.y.clamp(HULL_TOP + 4.0, HULL_BOTTOM - 4.0);
        }
        // Self-destruct with a small puff when they time out.
        let expired: Vec<(f32, f32)> = self
            .drones
            .iter()
            .filter(|d| d.life <= 0.0)
            .map(|d| (d.x, d.y))
            .collect();
        for (x, y) in expired {
            self.burst(x, y, false);
        }
        self.drones.retain(|d| d.life > 0.0);
    }

    fn spawn_waves(&mut self, dt: f32) {
        self.wave_timer -= dt;
        if self.wave_timer <= 0.0 {
            self.wave_timer = 7.0;
            let ahead = if self.manta.facing >= 0.0 { 1.0 } else { -1.0 };
            let base_x = if ahead > 0.0 {
                self.camera_x + SCREEN_W + 16.0
            } else {
                self.camera_x - 16.0
            };
            let count = (3 + (self.score / 6000).min(3)) as usize;
            for i in 0..count {
                let y = HULL_TOP + 22.0 + i as f32 * 26.0;
                self.enemies.push(Enemy::new(
                    EnemyKind::Fighter,
                    base_x + i as f32 * 16.0 * ahead,
                    y,
                    -ahead * 72.0,
                    0.0,
                    0.6 + i as f32 * 0.15,
                    i as f32 * 0.7,
                ));
            }
        }

        self.elite_timer -= dt;
        if self.elite_timer <= 0.0 {
            self.elite_timer = 15.0;
            let ahead = if self.manta.facing >= 0.0 { 1.0 } else { -1.0 };
            let x = if ahead > 0.0 {
                self.camera_x + SCREEN_W + 20.0
            } else {
                self.camera_x - 20.0
            };
            self.enemies.push(Enemy::new(
                EnemyKind::Elite,
                x,
                self.manta.y,
                -ahead * 60.0,
                0.0,
                0.8,
                0.0,
            ));
        }

        // Defence ports release homing drones when the Manta is near.
        self.drone_timer -= dt;
        if self.drone_timer <= 0.0 {
            self.drone_timer = 3.5;
            let mut released = false;
            for p in &self.level.ports {
                if (p.x - self.manta.x).abs() < 230.0 && self.drones.len() < 6 {
                    self.drones.push(Drone {
                        x: p.x,
                        y: p.y,
                        vx: 0.0,
                        vy: 0.0,
                        life: 7.0,
                        spin: 0.0,
                    });
                    released = true;
                }
            }
            if released {
                self.audio.sfx(SfxType::MineWarning);
            }
        }
    }

    fn resolve_collisions(&mut self) {
        let mut gained = 0u32;
        let mut kills: Vec<(f32, f32, bool)> = Vec::new();

        // Laser vs enemies and surface targets.
        for p in self.projectiles.iter_mut() {
            if p.life <= 0.0 {
                continue;
            }
            for e in self.enemies.iter_mut() {
                if !e.active {
                    continue;
                }
                let dx = p.x - e.x;
                let dy = p.y - e.y;
                let r = e.kind.radius() + 2.0;
                if dx * dx + dy * dy <= r * r {
                    e.health = e.health.saturating_sub(1);
                    p.life = 0.0;
                    if e.health == 0 {
                        e.active = false;
                        gained += e.kind.score();
                        kills.push((e.x, e.y, e.kind == EnemyKind::Elite));
                    }
                    break;
                }
            }
            if p.life <= 0.0 {
                continue;
            }
            for t in self.level.targets.iter_mut() {
                if t.destroyed {
                    continue;
                }
                let dx = p.x - t.x;
                let dy = p.y - t.y;
                let r = t.kind.radius() + 3.0;
                if dx * dx + dy * dy <= r * r {
                    t.health = t.health.saturating_sub(1);
                    p.life = 0.0;
                    if t.health == 0 {
                        t.destroyed = true;
                        gained += t.kind.score();
                        kills.push((t.x, t.y, false));
                    }
                    break;
                }
            }
        }

        // Enemy fire vs the Manta.
        let mut player_hit = false;
        for shot in self.enemy_shots.iter_mut() {
            if shot.life <= 0.0 {
                continue;
            }
            if circle_hits_rect(shot.x, shot.y, 2.0, self.manta.hitbox()) {
                shot.life = 0.0;
                player_hit = true;
            }
        }
        self.enemy_shots.retain(|s| s.life > 0.0);

        // Enemy fighters vs the Manta.
        for e in self.enemies.iter_mut() {
            if !e.active {
                continue;
            }
            let dx = e.x - self.manta.x;
            let dy = e.y - self.manta.y;
            let r = e.kind.radius() + self.manta.radius();
            if dx * dx + dy * dy <= r * r {
                e.active = false;
                kills.push((e.x, e.y, false));
                player_hit = true;
            }
        }

        // Drones vs the Manta (they explode on contact).
        for d in self.drones.iter_mut() {
            let dx = d.x - self.manta.x;
            let dy = d.y - self.manta.y;
            let r = 6.0 + self.manta.radius();
            if dx * dx + dy * dy <= r * r {
                d.life = 0.0;
                player_hit = true;
            }
        }
        self.drones.retain(|d| d.life > 0.0);

        // Manta vs walls.
        let hb = self.manta.hitbox();
        if self.level.walls.iter().any(|w| rects_overlap(hb, w.rect())) {
            player_hit = true;
        }

        if !kills.is_empty() {
            for (x, y, big) in kills {
                self.burst(x, y, big);
            }
            self.audio.sfx(SfxType::ExplosionSmall);
        }
        if gained > 0 {
            self.add_score(gained);
        }
        if player_hit {
            self.damage_player();
        }
    }

    fn update_bursts(&mut self, dt: f32) {
        for b in self.bursts.iter_mut() {
            b.life -= dt;
        }
        self.bursts.retain(|b| b.life > 0.0);
    }

    // -----------------------------------------------------------------------
    // Phase 3: ground attack -> landing -> interior -> escape
    // -----------------------------------------------------------------------

    /// Rebuild the level for `index`, keeping score, hi-score and lives.
    fn start_level(&mut self, index: usize) {
        let lives = self.manta.lives.max(1);
        self.level_index = index;
        self.level = build_level(index);
        self.manta = Manta::new(40.0, (HULL_TOP + HULL_BOTTOM) * 0.5);
        self.manta.lives = lives;
        self.projectiles.clear();
        self.enemy_shots.clear();
        self.enemies.clear();
        self.drones.clear();
        self.bursts.clear();
        self.interior = None;
        self.mode = Mode::Surface;
        self.can_land = false;
        self.landing_progress = 0.0;
        self.escape_timer = 0.0;
        self.wave_timer = 4.0;
        self.elite_timer = 14.0;
        self.drone_timer = 3.0;
        self.msg = None;
        self.spawn_parked();
        self.update_camera();
    }

    fn restart_game(&mut self) {
        self.score = 0;
        self.start_level(0);
        self.manta.lives = START_LIVES;
        self.started = false;
        self.msg = Some(("PRESS FIRE TO LAUNCH".to_string(), f32::INFINITY));
    }

    fn enter_interior(&mut self) {
        self.mode = Mode::Interior;
        self.msg = None;
        self.interior = Some(Interior::new());
        self.projectiles.clear();
        self.enemy_shots.clear();
        self.enemies.clear();
        self.drones.clear();
        self.audio.sfx(SfxType::PhaseTransition);
    }

    fn update_interior(&mut self, dt: f32, fire_pressed: bool) {
        let mut finished = false;
        let mut bonus = 0u32;
        let mut sfx: Option<SfxType> = None;
        {
            let Some(it) = self.interior.as_mut() else {
                return;
            };
            it.time_left -= dt;
            it.cursor += it.dir * it.speed * dt;
            if it.cursor > 1.0 {
                it.cursor = 1.0;
                it.dir = -1.0;
            }
            if it.cursor < 0.0 {
                it.cursor = 0.0;
                it.dir = 1.0;
            }
            if it.flash > 0.0 {
                it.flash -= dt;
            }

            if fire_pressed && it.time_left > 0.0 {
                let hit = (it.cursor - it.zone).abs() <= it.zone_half;
                if hit {
                    it.rods += 1;
                    it.zone_half = (it.zone_half * 0.88).max(0.045);
                    it.speed = (it.speed * 1.08).min(2.6);
                    it.zone = self.rng.gen_range(0.15f32..0.85f32);
                    it.flash = 0.22;
                    it.flash_ok = true;
                    sfx = Some(SfxType::PickupFuel);
                } else {
                    it.flash = 0.22;
                    it.flash_ok = false;
                    sfx = Some(SfxType::Hit);
                }
            }

            if it.time_left <= 0.0 {
                bonus = it.rods * 500;
                finished = true;
            }
        }
        if let Some(s) = sfx {
            self.audio.sfx(s);
        }
        if finished {
            self.add_score(bonus);
            self.enter_escape();
        }
    }

    fn enter_escape(&mut self) {
        self.mode = Mode::Escape;
        self.msg = None;
        self.interior = None;
        self.escape_timer = 3.5;
        self.escape_burst_timer = 0.0;
        self.enemy_shots.clear();
        self.enemies.clear();
        self.drones.clear();
        self.audio.sfx(SfxType::ExplosionLarge);
    }

    fn update_escape(&mut self, dt: f32) {
        self.escape_timer -= dt;
        self.escape_burst_timer -= dt;
        if self.escape_burst_timer <= 0.0 {
            self.escape_burst_timer = 0.12;
            let x = self.camera_x + self.rng.gen_range(0.0f32..SCREEN_W);
            let y = HULL_TOP + self.rng.gen_range(0.0f32..(HULL_BOTTOM - HULL_TOP));
            let big = self.rng.gen_range(0.0f32..1.0) < 0.3;
            self.burst(x, y, big);
            if self.rng.gen_range(0.0f32..1.0) < 0.25 {
                self.audio.sfx(SfxType::ExplosionSmall);
            }
        }

        // Drift forward and recentre.
        self.manta.x = (self.manta.x + 70.0 * dt).min(self.level.length - 20.0);
        self.manta.engine += dt * 6.0;
        let mid = (HULL_TOP + HULL_BOTTOM) * 0.5;
        self.manta.y =
            (self.manta.y + (mid - self.manta.y) * dt).clamp(HULL_TOP + 8.0, HULL_BOTTOM - 8.0);

        if self.escape_timer <= 0.0 {
            let next = self.level_index + 1;
            if next >= theme::THEMES.len() {
                self.mode = Mode::Victory;
                self.add_score(5000);
                self.audio.sfx(SfxType::PickupBonus);
            } else {
                self.add_score(2000);
                self.start_level(next);
            }
        }
    }

    // -----------------------------------------------------------------------
    // Rendering
    // -----------------------------------------------------------------------

    fn render(&self) {
        if self.mode == Mode::Interior {
            self.render_interior();
            return;
        }
        if self.mode == Mode::Victory {
            self.render_victory();
            return;
        }

        clear_background(self.level.space);

        // Everything (world, stars and HUD) is drawn in the 320x200 camera space
        // so it all scales to the window together.
        let camera = Camera2D {
            target: vec2(SCREEN_W / 2.0, SCREEN_H / 2.0),
            zoom: vec2(2.0 / SCREEN_W, 2.0 / SCREEN_H),
            ..Default::default()
        };
        set_camera(&camera);

        // Stars stay put while the hull scrolls (the original's fake parallax).
        for s in &self.stars {
            let c = Color::new(s.b, s.b, s.b * 0.95, 1.0);
            draw_rectangle(s.x, s.y, 1.0, 1.0, c);
        }

        let shake = if self.shake > 0.0 {
            let a = self.time * 60.0;
            vec2(
                a.sin() * self.shake * 0.4,
                (a * 1.7).cos() * self.shake * 0.4,
            )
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

        // Mark narrow gaps that need an edge-on roll.
        for &(nx, ny) in &self.level.narrow {
            let x = nx - ox;
            let y = ny + oy;
            if !(-24.0..=SCREEN_W + 24.0).contains(&x) {
                continue;
            }
            let blink = 0.5 + 0.5 * (self.time * 6.0).sin();
            let c = Color::new(1.0, 0.85, 0.1, 0.55 + 0.45 * blink);
            // Dashed centre line through the gap.
            let mut dx = -12.0;
            while dx < 12.0 {
                draw_rectangle(x + dx, y - 1.0, 6.0, 2.0, c);
                dx += 10.0;
            }
            // Arrows pointing in on both sides.
            draw_triangle(
                Vec2::new(x - 20.0, y - 5.0),
                Vec2::new(x - 20.0, y + 5.0),
                Vec2::new(x - 11.0, y),
                c,
            );
            draw_triangle(
                Vec2::new(x + 20.0, y - 5.0),
                Vec2::new(x + 20.0, y + 5.0),
                Vec2::new(x + 11.0, y),
                c,
            );
        }
        for p in &self.level.ports {
            self.draw_port(p, ox, oy);
        }
        for t in &self.level.targets {
            if !t.destroyed {
                self.draw_target(t, ox, oy);
            }
        }
        for e in &self.enemies {
            self.draw_enemy(e, ox, oy);
        }
        for d in &self.drones {
            self.draw_drone(d, ox, oy);
        }
        for p in &self.projectiles {
            let (x, y) = (p.x - ox, p.y - oy);
            draw_rectangle(x - 4.0, y - 2.0, 8.0, 4.0, SHOT_OUTLINE);
            draw_rectangle(x - 3.0, y - 1.0, 6.0, 2.0, PLAYER_SHOT);
        }
        for p in &self.enemy_shots {
            let (x, y) = (p.x - ox, p.y - oy);
            draw_circle(x, y, 3.4, SHOT_OUTLINE);
            draw_circle(x, y, 2.0, ENEMY_SHOT);
        }
        for b in &self.bursts {
            let t = 1.0 - b.life / b.max;
            let r = t * if b.big { 16.0 } else { 9.0 };
            let a = 1.0 - t;
            draw_circle_lines(
                b.x - ox,
                b.y - oy,
                r,
                2.0,
                Color::new(1.0, 0.8 * a + 0.2, 0.1, a),
            );
        }
        self.draw_manta(ox, oy);

        self.draw_hud();
        set_default_camera();
    }

    fn draw_hull(&self, ox: f32, oy: f32) {
        let l = &self.level;
        draw_rectangle(0.0, HULL_TOP + oy, SCREEN_W, HULL_BOTTOM - HULL_TOP, l.hull);

        let start = (ox / 24.0).floor() as i32 * 24;
        let mut sx = start as f32;
        while sx - ox < SCREEN_W + 24.0 {
            draw_rectangle(sx - ox, HULL_TOP + oy, 1.0, HULL_BOTTOM - HULL_TOP, l.seam);
            sx += 24.0;
        }
        draw_rectangle(0.0, HULL_TOP + 3.0 + oy, SCREEN_W, 1.0, l.hull_dark);
        draw_rectangle(0.0, HULL_BOTTOM - 4.0 + oy, SCREEN_W, 1.0, l.hull_dark);
        draw_rectangle(0.0, HULL_TOP + oy, SCREEN_W, 2.0, l.accent);
        draw_rectangle(0.0, HULL_BOTTOM - 2.0 + oy, SCREEN_W, 2.0, l.accent);
    }

    fn draw_runway(&self, ox: f32, oy: f32) {
        let r = self.level.runway;
        let x = r.0 - ox;
        let y = r.1 + oy;
        if x > SCREEN_W || x + r.2 < 0.0 {
            return;
        }
        draw_rectangle(x, y, r.2, r.3, RUNWAY);
        draw_rectangle_lines(x, y, r.2, r.3, 1.5, self.level.accent);
        let mut cx = x + 6.0;
        while cx < x + r.2 - 6.0 {
            draw_rectangle(
                cx,
                y + r.3 * 0.5 - 1.0,
                8.0,
                2.0,
                Color::new(0.9, 0.9, 0.9, 0.8),
            );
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
        let mut sy = y + 6.0;
        while sy < y + w.h - 6.0 {
            draw_rectangle(x + 2.0, sy, w.w - 4.0, 2.0, Color::new(0.5, 0.5, 0.55, 0.7));
            sy += 8.0;
        }
    }

    fn draw_port(&self, p: &DronePort, ox: f32, oy: f32) {
        let x = p.x - ox;
        let y = p.y + oy;
        if !(-12.0..=SCREEN_W + 12.0).contains(&x) {
            return;
        }
        draw_circle(x, y, 8.0, Color::new(0.25, 0.26, 0.30, 1.0));
        draw_circle_lines(x, y, 8.0, 1.5, WALL_EDGE);
        let blink = 0.5 + 0.5 * (self.time * 4.0 + p.phase).sin();
        draw_circle(x, y, 3.0, Color::new(1.0, blink * 0.8, 0.1, 1.0));
    }

    fn draw_enemy(&self, e: &Enemy, ox: f32, oy: f32) {
        if !e.active {
            return;
        }
        let x = e.x - ox;
        let y = e.y + oy;
        if !(-16.0..=SCREEN_W + 16.0).contains(&x) {
            return;
        }
        match e.kind {
            EnemyKind::Fighter => {
                draw_triangle(
                    Vec2::new(x - 7.0, y - 6.0),
                    Vec2::new(x - 7.0, y + 6.0),
                    Vec2::new(x + 8.0, y),
                    Color::new(0.85, 0.2, 0.2, 1.0),
                );
                draw_circle(x, y, 1.5, Color::new(1.0, 0.8, 0.4, 1.0));
            }
            EnemyKind::Elite => {
                draw_poly(
                    x,
                    y,
                    4,
                    8.0,
                    self.time * 2.0,
                    Color::new(0.9, 0.15, 0.7, 1.0),
                );
                draw_circle(x, y, 2.5, WHITE);
            }
            EnemyKind::Parked => {
                draw_rectangle(x - 6.0, y - 4.0, 12.0, 8.0, Color::new(0.8, 0.3, 0.2, 1.0));
                draw_circle(x, y, 2.0, Color::new(1.0, 0.85, 0.3, 1.0));
                draw_rectangle_lines(
                    x - 6.0,
                    y - 4.0,
                    12.0,
                    8.0,
                    1.0,
                    Color::new(0.4, 0.1, 0.1, 1.0),
                );
            }
        }
    }

    fn draw_drone(&self, d: &Drone, ox: f32, oy: f32) {
        let x = d.x - ox;
        let y = d.y + oy;
        if !(-12.0..=SCREEN_W + 12.0).contains(&x) {
            return;
        }
        // Warning flash as it nears the end of its life.
        let warn = d.life < 2.0 && (self.time * 8.0) as i32 % 2 == 0;
        let c = if warn {
            Color::new(1.0, 0.3, 0.2, 1.0)
        } else {
            Color::new(0.9, 0.9, 0.95, 1.0)
        };
        draw_poly(x, y, 6, 5.0, d.spin, c);
        draw_circle(x, y, 2.0, Color::new(1.0, 0.6, 0.1, 1.0));
    }

    fn draw_target(&self, t: &Target, ox: f32, oy: f32) {
        let x = t.x - ox;
        let y = t.y + oy;
        if !(-14.0..=SCREEN_W + 14.0).contains(&x) {
            return;
        }
        let y = y + (self.time * 2.0 + t.phase).sin();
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
                draw_rectangle_lines(
                    x - 4.0,
                    y - 6.0,
                    8.0,
                    12.0,
                    1.0,
                    Color::new(0.1, 0.5, 0.2, 1.0),
                );
            }
            TargetKind::Plunger => {
                draw_rectangle(
                    x - 1.0,
                    y - 8.0,
                    2.0,
                    10.0,
                    Color::new(0.65, 0.45, 0.2, 1.0),
                );
                draw_circle(x, y + 4.0, 5.0, Color::new(0.75, 0.35, 0.15, 1.0));
                draw_rectangle(
                    x - 5.0,
                    y + 4.0,
                    10.0,
                    3.0,
                    Color::new(0.55, 0.25, 0.1, 1.0),
                );
            }
            TargetKind::ToiletBrush => {
                draw_rectangle(x - 1.0, y - 9.0, 2.0, 8.0, Color::new(0.9, 0.9, 0.95, 1.0));
                draw_circle(x, y - 3.0, 4.0, Color::new(0.85, 0.9, 0.95, 1.0));
                draw_rectangle(x - 4.0, y - 3.0, 8.0, 8.0, Color::new(0.7, 0.8, 0.9, 1.0));
            }
            TargetKind::ScrubberBot => {
                draw_rectangle(
                    x - 5.0,
                    y - 5.0,
                    10.0,
                    10.0,
                    Color::new(0.4, 0.45, 0.55, 1.0),
                );
                draw_rectangle_lines(
                    x - 5.0,
                    y - 5.0,
                    10.0,
                    10.0,
                    1.0,
                    Color::new(0.2, 0.25, 0.35, 1.0),
                );
                draw_circle(x, y, 2.0, Color::new(1.0, 0.3, 0.2, 1.0));
                draw_rectangle(x - 6.0, y + 5.0, 12.0, 2.0, Color::new(0.9, 0.9, 0.5, 1.0));
            }
        }

        if hit {
            draw_circle_lines(x, y, t.kind.radius() + 2.0, 1.0, WHITE);
        }
    }

    fn draw_manta(&self, ox: f32, oy: f32) {
        if self.manta.invuln > 0.0 && (self.time * 12.0) as i32 % 2 == 0 {
            return;
        }
        let x = self.manta.x - ox;
        let y = self.manta.y + oy;
        let f = self.manta.facing;

        if self.manta.edge_on {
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
        draw_text(format!("{:06}", self.score), 6.0, 12.0, 14.0, WHITE);
        let hi = format!("HI {:06}", self.hi);
        let d = measure_text(&hi, None, 14, 1.0);
        draw_text(&hi, SCREEN_W - d.width - 6.0, 12.0, 14.0, YELLOW);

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

        let left = self.targets_left();
        draw_text(
            format!("TARGETS {:02}", left),
            6.0,
            196.0,
            12.0,
            Color::new(0.8, 0.85, 0.9, 1.0),
        );
        let enemies = self.enemies.iter().filter(|e| e.active).count();
        draw_text(
            format!("HOSTILES {:02}", enemies),
            SCREEN_W - 80.0,
            196.0,
            12.0,
            Color::new(1.0, 0.6, 0.6, 1.0),
        );

        let name = self.level.name;
        let d = measure_text(name, None, 12, 1.0);
        draw_text(
            name,
            (SCREEN_W - d.width) / 2.0,
            12.0,
            12.0,
            Color::new(0.7, 0.7, 0.8, 1.0),
        );

        if self.debug {
            draw_text(
                format!(
                    "X{:4.0} V{:4.0} Y{:3.0} L{} I{:.1} E{} D{} R{}",
                    self.manta.x,
                    self.manta.speed,
                    self.manta.y,
                    self.manta.lives,
                    self.manta.invuln.max(0.0),
                    enemies,
                    self.drones.len(),
                    self.manta.edge_on as u8
                ),
                6.0,
                186.0,
                12.0,
                Color::new(0.3, 1.0, 0.4, 1.0),
            );
        }

        // Narrow-gap warning + roll hint.
        if self.mode == Mode::Surface {
            for &(nx, _) in &self.level.narrow {
                if nx > self.manta.x - 26.0 && nx < self.manta.x + 200.0 {
                    let txt = "NARROW GAP - HOLD SHIFT TO ROLL EDGE-ON";
                    let d = measure_text(txt, None, 10, 1.0);
                    let blink = (self.time * 5.0) as i32 % 2 == 0;
                    let c = if blink {
                        Color::new(1.0, 0.85, 0.15, 1.0)
                    } else {
                        Color::new(1.0, 1.0, 1.0, 1.0)
                    };
                    draw_text(txt, (SCREEN_W - d.width) / 2.0, 78.0, 10.0, c);
                    break;
                }
            }
        }

        // Opening tip.
        if !self.started {
            let txt = "TIP: HOLD SHIFT TO ROLL EDGE-ON FOR NARROW GAPS";
            let d = measure_text(txt, None, 10, 1.0);
            draw_text(
                txt,
                (SCREEN_W - d.width) / 2.0,
                126.0,
                10.0,
                Color::new(0.7, 0.9, 1.0, 1.0),
            );
        }

        // Landing progress.
        if self.can_land && self.landing_progress > 0.0 {
            let frac = (self.landing_progress / 0.9).clamp(0.0, 1.0);
            draw_text("LANDING", 140.0, 148.0, 10.0, WHITE);
            draw_rectangle(100.0, 152.0, 120.0, 6.0, Color::new(0.2, 0.2, 0.3, 1.0));
            draw_rectangle(100.0, 152.0, 120.0 * frac, 6.0, GREEN);
        }

        // Escape banner.
        if self.mode == Mode::Escape {
            let d = measure_text("ESCAPE!", None, 22, 1.0);
            draw_text("ESCAPE!", (SCREEN_W - d.width) / 2.0, 56.0, 22.0, GOLD);
        }

        if let Some((m, _)) = &self.msg {
            let flash = m == "LAND NOW!" && (self.time * 4.0) as i32 % 2 == 0;
            if !flash {
                let d = measure_text(m, None, 20, 1.0);
                draw_text(m, (SCREEN_W - d.width) / 2.0, 100.0, 20.0, GOLD);
            }
        }
    }

    /// Interior mini-game screen: pull fuel rods before the countdown ends.
    fn render_interior(&self) {
        clear_background(Color::new(0.03, 0.05, 0.04, 1.0));
        let camera = Camera2D {
            target: vec2(SCREEN_W / 2.0, SCREEN_H / 2.0),
            zoom: vec2(2.0 / SCREEN_W, 2.0 / SCREEN_H),
            ..Default::default()
        };
        set_camera(&camera);

        draw_text("FUEL ELEMENT CHAMBER", 44.0, 34.0, 18.0, GOLD);

        if let Some(it) = &self.interior {
            // Countdown bar.
            let frac = (it.time_left / 15.0).clamp(0.0, 1.0);
            draw_rectangle(40.0, 46.0, 240.0, 8.0, Color::new(0.15, 0.15, 0.2, 1.0));
            draw_rectangle(
                40.0,
                46.0,
                240.0 * frac,
                8.0,
                if frac > 0.3 { GREEN } else { RED },
            );
            draw_rectangle_lines(40.0, 46.0, 240.0, 8.0, 1.0, WHITE);

            // Timing track.
            let tx = 40.0;
            let tw = 240.0;
            let ty = 112.0;
            draw_rectangle(tx, ty - 6.0, tw, 12.0, Color::new(0.1, 0.1, 0.14, 1.0));
            draw_rectangle(
                tx + (it.zone - it.zone_half) * tw,
                ty - 9.0,
                it.zone_half * 2.0 * tw,
                18.0,
                Color::new(0.2, 0.9, 0.3, 0.7),
            );
            draw_rectangle(tx + it.cursor * tw - 1.0, ty - 13.0, 2.0, 26.0, WHITE);

            if it.flash > 0.0 {
                let (txt, c) = if it.flash_ok {
                    ("PULL!", GREEN)
                } else {
                    ("MISS", RED)
                };
                let d = measure_text(txt, None, 18, 1.0);
                draw_text(txt, (SCREEN_W - d.width) / 2.0, 156.0, 18.0, c);
            }

            draw_text(format!("FUEL RODS: {}", it.rods), 40.0, 176.0, 14.0, WHITE);
            draw_text(
                format!("TIME: {:.1}", it.time_left.max(0.0)),
                210.0,
                176.0,
                14.0,
                WHITE,
            );
            draw_text(
                "PRESS FIRE WHEN THE MARKER IS IN THE GREEN",
                24.0,
                192.0,
                10.0,
                Color::new(0.7, 0.7, 0.8, 1.0),
            );
        }

        set_default_camera();
    }

    /// End-of-game screen.
    fn render_victory(&self) {
        clear_background(Color::new(0.02, 0.02, 0.06, 1.0));
        let camera = Camera2D {
            target: vec2(SCREEN_W / 2.0, SCREEN_H / 2.0),
            zoom: vec2(2.0 / SCREEN_W, 2.0 / SCREEN_H),
            ..Default::default()
        };
        set_camera(&camera);

        draw_text("VICTORY!", 104.0, 66.0, 32.0, GREEN);
        draw_text(
            "ALL FIFTEEN DREADNOUGHTS DESTROYED",
            24.0,
            104.0,
            12.0,
            WHITE,
        );
        draw_text(
            format!("FINAL SCORE: {}", self.score),
            96.0,
            134.0,
            16.0,
            YELLOW,
        );
        draw_text(
            "PRESS FIRE TO PLAY AGAIN",
            76.0,
            176.0,
            12.0,
            Color::new(0.8, 0.8, 0.9, 1.0),
        );

        set_default_camera();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A game that runs without a window or a sound device.
    fn game() -> ScrollGame {
        let audio = Audio {
            engine: Arc::new(Mutex::new(AudioEngine::new())),
            output: None,
        };
        ScrollGame::with_audio(audio, 0.0)
    }

    fn launched() -> ScrollGame {
        let mut game = game();
        game.input.pressed.insert(KeyCode::Space);
        game.fixed_update(FIXED_DT);
        assert!(game.started);
        game
    }

    fn step(game: &mut ScrollGame, seconds: f32) {
        for _ in 0..(seconds / FIXED_DT) as usize {
            game.fixed_update(FIXED_DT);
        }
    }

    #[test]
    fn a_press_is_kept_through_frames_with_no_simulation_step() {
        let mut game = game();
        game.input.pressed.insert(KeyCode::Space);
        game.advance(0.004); // a 240 Hz frame, shorter than one step
        assert!(!game.started);
        game.advance(0.020);
        assert!(game.started, "the press was lost");
    }

    #[test]
    fn a_press_counts_once_in_a_slow_frame() {
        let mut game = launched();
        game.enter_interior();
        let interior = game.interior.as_mut().unwrap();
        (interior.zone, interior.zone_half) = (0.5, 1.0); // anywhere is a hit
        game.input.pressed.insert(KeyCode::Space);
        game.advance(0.09); // five steps
        assert_eq!(game.interior.unwrap().rods, 1);
    }

    #[test]
    fn game_over_starts_again_from_scratch() {
        let mut game = launched();
        game.start_level(3);
        game.level.targets[0].destroyed = true;
        game.add_score(500);
        for _ in 0..START_LIVES {
            game.manta.invuln = 0.0;
            game.damage_player();
        }
        assert!(!game.started);
        assert_eq!(game.score, 500, "the final score is still shown");

        game.input.pressed.insert(KeyCode::Space);
        game.fixed_update(FIXED_DT);
        assert_eq!((game.score, game.hi), (0, 500));
        assert_eq!(game.level_index, 0);
        assert_eq!(game.manta.lives, START_LIVES);
        assert_eq!(game.targets_left(), game.level.targets.len());
    }

    #[test]
    fn clearing_the_hull_and_landing_leads_to_the_next_dreadnought() {
        let mut game = launched();
        for target in &mut game.level.targets {
            target.destroyed = true;
        }
        let (x, y, _, h) = game.level.runway;
        (game.manta.x, game.manta.y) = (x + 10.0, y + h / 2.0);
        game.manta.invuln = 5.0;
        step(&mut game, 1.0);
        assert!(game.mode == Mode::Interior);
        step(&mut game, 15.5);
        assert!(game.mode == Mode::Escape);
        step(&mut game, 4.0);
        assert!(game.mode == Mode::Surface);
        assert_eq!(game.level_index, 1);
    }

    #[test]
    fn narrow_gaps_fit_only_an_edge_on_manta() {
        let level = build_level(0);
        for (x, y) in level.narrow {
            let mut manta = Manta::new(x + 8.0, y);
            let blocked = |m: &Manta| {
                level
                    .walls
                    .iter()
                    .any(|w| rects_overlap(m.hitbox(), w.rect()))
            };
            assert!(blocked(&manta));
            manta.edge_on = true;
            assert!(!blocked(&manta));
        }
    }

    #[test]
    fn every_target_can_be_reached() {
        let level = build_level(0);
        for target in &level.targets {
            let inside = |w: &Wall| point_in_rect(target.x, target.y, w.rect());
            assert!(!level.walls.iter().any(inside));
            assert!(target.y > HULL_TOP && target.y < HULL_BOTTOM);
        }
    }
}
