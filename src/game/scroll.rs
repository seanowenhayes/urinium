//! The game: flying over the dreadnoughts, and everything that tries to stop you.
//!
//! Core loop, faithful to the original's structure:
//!
//! * The Manta flies at a fixed altitude over a long dreadnought hull.
//! * `Up`/`Down` move it vertically; `Left`/`Right` are a throttle (the hull
//!   scrolls underneath, in either direction).
//! * Turning round is a half loop and a roll, with brief invulnerability.
//! * `Fire` shoots; `Shift`, or `Fire` + `Up`/`Down`, performs a **90 degree roll**, going
//!   edge-on so the Manta fits through narrow slits.
//! * Fighters attack in waves, elite fighters hunt you down, and flashing drone
//!   ports release **indestructible** homing drones you must outfly.
//!
//! Once every surface target is gone the Manta can land, pull fuel rods against the clock, and
//! then race the length of the ship with the fire right behind it. There are fifteen ships.
//!
//! [`scene`](super::scene) draws all this.

use macroquad::prelude::*;
use std::collections::HashSet;
use std::sync::{Arc, Mutex};

use super::audio::{AudioEngine, Fitting, Mood, Sfx, Tune};
use super::gfx::{Gfx, SCREEN_W};
use super::levels::{self, Layout, Rect2, TargetKind, HULL_BOTTOM, HULL_TOP};
use super::particles::Particles;
use super::rng::{Rng, RngState};
use super::theme;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

const FIXED_DT: f32 = 1.0 / 60.0;
const MAX_FRAME_TIME: f32 = 1.0 / 10.0;
const MID: f32 = (HULL_TOP + HULL_BOTTOM) * 0.5;

// Player tuning (logical pixels per second).
const MAX_SPEED: f32 = 185.0;
const ACCEL: f32 = 540.0;
const CRUISE: f32 = 95.0;
const MIN_REVERSE_SPEED: f32 = 12.0;
const VSPEED: f32 = 130.0;
const PROJ_SPEED: f32 = 320.0;
const FIRE_COOLDOWN: f32 = 0.11;
pub(super) const TURN_TIME: f32 = 0.46;
const WRECK_TIME: f32 = 0.75;
pub(super) const ARRIVAL: f32 = 0.6;

const MANTA_HALF_W: f32 = 8.0;
const MANTA_HALF_H: f32 = 5.0;
const MANTA_EDGE_HALF_H: f32 = 1.5;

const START_LIVES: u32 = 3;
const EXTRA_LIFE_INTERVAL: u32 = 10_000;

/// Where the Manta waits, out in space, for a level to begin.
const START_X: f32 = -130.0;
/// Where the player takes over.
const HANDOVER_X: f32 = 96.0;

pub(super) const LANDING_TIME: f32 = 0.9;
pub(super) const REACTOR_TIME: f32 = 15.0;
/// How many rods the fuel chamber holds.
pub(super) const CHAMBER_RODS: u32 = 16;
const ROD_BONUS: u32 = 500;
/// How long the Manta has before the fire starts after it.
const HEAD_START: f32 = 1.3;
const TRIUMPH_TIME: f32 = 6.2;

// ---------------------------------------------------------------------------
// Geometry helpers
// ---------------------------------------------------------------------------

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

// ---------------------------------------------------------------------------
// Input
// ---------------------------------------------------------------------------

/// What the player is doing, read once per frame.
#[derive(Default)]
pub struct Input {
    pub up: bool,
    pub down: bool,
    pub left: bool,
    pub right: bool,
    pub fire: bool,
    pub roll: bool,
    /// Keys that went down and have not been acted on yet. They are kept until a simulation
    /// step runs, because on a fast display some frames have none.
    pub pressed: HashSet<KeyCode>,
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

/// A moving shot. Used for the Manta's laser and enemy fire.
#[derive(Clone, Copy)]
pub(super) struct Projectile {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub life: f32,
}

impl TargetKind {
    fn health(self) -> u32 {
        match self {
            TargetKind::ToiletBrush | TargetKind::Plunger => 2,
            TargetKind::AirFreshener | TargetKind::ToiletPaper | TargetKind::RubberDuck => 1,
            TargetKind::ScrubberBot => 3,
        }
    }

    fn score(self) -> u32 {
        match self {
            TargetKind::ToiletBrush | TargetKind::Plunger | TargetKind::RubberDuck => 25,
            TargetKind::AirFreshener | TargetKind::ToiletPaper => 10,
            TargetKind::ScrubberBot => 50,
        }
    }

    fn radius(self) -> f32 {
        match self {
            TargetKind::ToiletBrush | TargetKind::Plunger | TargetKind::RubberDuck => 7.0,
            _ => 6.0,
        }
    }

    fn fitting(self) -> Fitting {
        match self {
            TargetKind::RubberDuck => Fitting::Duck,
            TargetKind::AirFreshener => Fitting::Can,
            TargetKind::Plunger => Fitting::Plunger,
            TargetKind::ScrubberBot => Fitting::Robot,
            _ => Fitting::China,
        }
    }

    /// The colour of its broken pieces, as in [`Sprite::Scrap`](super::gfx::Sprite::Scrap).
    fn scrap(self) -> Option<usize> {
        match self {
            TargetKind::RubberDuck => Some(0),
            TargetKind::Plunger => Some(1),
            TargetKind::ToiletBrush => Some(2),
            TargetKind::AirFreshener => Some(3),
            _ => None,
        }
    }
}

pub(super) struct Target {
    pub kind: TargetKind,
    pub x: f32,
    pub y: f32,
    pub health: u32,
    pub destroyed: bool,
    pub phase: f32,
    /// 1 just after a hit, fading to 0.
    pub flash: f32,
    /// The pool it floats in.
    pub pool: Option<usize>,
}

/// A burnt patch where a fitting used to be.
pub(super) struct Scorch {
    pub x: f32,
    pub y: f32,
    pub size: f32,
    pub angle: f32,
    pub age: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum EnemyKind {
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
            EnemyKind::Fighter | EnemyKind::Parked => 100,
            EnemyKind::Elite => 500,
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

pub(super) struct Enemy {
    pub kind: EnemyKind,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    health: u32,
    fire_cd: f32,
    phase: f32,
    age: f32,
    /// How far it weaves, and its sideways speed right now.
    weave: f32,
    pub climb: f32,
    pub flash: f32,
    active: bool,
}

impl Enemy {
    fn new(kind: EnemyKind, x: f32, y: f32, vx: f32, fire_cd: f32) -> Self {
        Self {
            kind,
            x,
            y,
            vx,
            vy: 0.0,
            health: kind.health(),
            fire_cd,
            phase: 0.0,
            age: 0.0,
            weave: 26.0,
            climb: 0.0,
            flash: 0.0,
            active: true,
        }
    }
}

/// An indestructible homing drone released by a defence port.
pub(super) struct Drone {
    pub x: f32,
    pub y: f32,
    vx: f32,
    vy: f32,
    pub life: f32,
    pub spin: f32,
}

pub(super) struct DronePort {
    pub x: f32,
    pub y: f32,
    /// Counts down from 1 while it gets ready to release a drone.
    pub charge: f32,
}

pub(super) struct Manta {
    pub x: f32,
    pub y: f32,
    pub speed: f32,
    pub facing: f32,
    pub edge_on: bool,
    /// Time left of a half loop and roll, to go back the other way.
    pub turning: f32,
    /// After a crash: time until the next Manta is in place. It is on its way for the last
    /// [`ARRIVAL`] of it.
    pub away: f32,
    pub invuln: f32,
    fire_cd: f32,
    pub lives: u32,
    /// The angle it is seen at, rolled about its length. For show only.
    pub roll: f32,
    /// 1 in flight, 0 on the runway.
    pub altitude: f32,
}

impl Manta {
    fn new(x: f32, y: f32) -> Self {
        Self {
            x,
            y,
            speed: CRUISE,
            facing: 1.0,
            edge_on: false,
            turning: 0.0,
            away: 0.0,
            invuln: 0.0,
            fire_cd: 0.0,
            lives: START_LIVES,
            roll: 0.0,
            altitude: 1.0,
        }
    }

    fn hitbox(&self) -> Rect2 {
        let hh = if self.edge_on {
            MANTA_EDGE_HALF_H
        } else {
            MANTA_HALF_H
        };
        (
            self.x - MANTA_HALF_W,
            self.y - hh,
            MANTA_HALF_W * 2.0,
            hh * 2.0,
        )
    }

    fn radius(&self) -> f32 {
        if self.edge_on {
            3.0
        } else {
            7.0
        }
    }

    /// How far behind its place a new Manta still is, or nothing if there is none yet.
    pub fn trailing(&self) -> Option<f32> {
        let k = (self.away / ARRIVAL).max(0.0);
        (k <= 1.0).then_some(-self.facing * 190.0 * k * k)
    }
}

/// What is left of a ship in play: its plan, and the state of what stands on it.
pub(super) struct Level {
    pub plan: Arc<Layout>,
    pub targets: Vec<Target>,
    pub ports: Vec<DronePort>,
}

impl Level {
    fn new(index: usize) -> Self {
        let plan = levels::build(index);
        let targets = plan
            .targets
            .iter()
            .map(|&(kind, x, y)| Target {
                kind,
                x,
                y,
                health: kind.health(),
                destroyed: false,
                phase: x * 0.37 + y,
                flash: 0.0,
                pool: plan.pools.iter().position(|p| p.x == x && p.y == y),
            })
            .collect();
        let ports = plan
            .ports
            .iter()
            .map(|&(x, y)| DronePort { x, y, charge: 0.0 })
            .collect();
        Self {
            plan: Arc::new(plan),
            targets,
            ports,
        }
    }
}

// ---------------------------------------------------------------------------
// Sound
// ---------------------------------------------------------------------------

#[cfg(target_arch = "wasm32")]
#[link(wasm_import_module = "env")]
extern "C" {
    // Both are provided by `web/index.html`.
    /// Play these samples (left and right in turn) after those already waiting.
    fn js_audio_push(ptr: *const f32, len: usize);
    /// How many seconds of sound are waiting to be played.
    fn js_audio_ahead() -> f32;
}

/// The synth and where its sound goes: through CPAL on the desktop, or handed to the page a
/// little at a time on the web.
struct Audio {
    engine: Arc<Mutex<AudioEngine>>,
    muted: bool,
    #[cfg(not(target_arch = "wasm32"))]
    _output: Option<super::audio_output::AudioOutput>,
}

impl Audio {
    fn new() -> Self {
        let engine = Arc::new(Mutex::new(AudioEngine::new()));
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            _output: super::audio_output::AudioOutput::new(Arc::clone(&engine)).ok(),
            engine,
            muted: false,
        }
    }

    fn play(&self, sfx: Sfx, pan: f32) {
        if self.muted {
            return;
        }
        if let Ok(mut engine) = self.engine.lock() {
            engine.play(sfx, pan);
        }
    }

    fn set_mood(&self, mood: Mood) {
        let mood = if self.muted { Mood::default() } else { mood };
        if let Ok(mut engine) = self.engine.lock() {
            engine.set_mood(mood);
        }
    }

    /// Keep the page supplied with sound. `ahead` is how much to have in hand.
    #[cfg(target_arch = "wasm32")]
    fn feed(&self, ahead: f32) {
        use super::audio::SAMPLE_RATE;
        let need = ahead - unsafe { js_audio_ahead() };
        if need <= 0.0 {
            return;
        }
        let mut samples = vec![0.0; (need.min(0.5) * SAMPLE_RATE as f32) as usize * 2];
        if let Ok(mut engine) = self.engine.lock() {
            engine.render(&mut samples);
        }
        unsafe { js_audio_push(samples.as_ptr(), samples.len()) };
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn feed(&self, _ahead: f32) {}
}

// ---------------------------------------------------------------------------
// Game modes
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Mode {
    /// Waiting for a player.
    Title,
    /// Flying in while the ship's name is on screen.
    Approach,
    /// Over the hull, destroying the defences.
    Surface,
    /// Inside the dreadnought, pulling fuel rods before the countdown ends.
    Interior,
    /// Racing back to the stern with the ship burning up behind.
    Escape,
    /// Clear, with the ship gone and the bonuses adding up.
    Triumph,
    /// Out of Mantas.
    GameOver,
    /// All fifteen done.
    Victory,
}

/// The fuel chamber.
pub(super) struct Interior {
    pub time_left: f32,
    pub cursor: f32,
    dir: f32,
    speed: f32,
    pub zone: f32,
    pub zone_half: f32,
    pub rods: u32,
    /// Time since the last press, and whether it was a good one.
    pub since: f32,
    pub good: bool,
    warned: u32,
}

impl Interior {
    fn new() -> Self {
        Self {
            time_left: REACTOR_TIME,
            cursor: 0.0,
            dir: 1.0,
            speed: 1.1,
            zone: 0.5,
            zone_half: 0.16,
            rods: 0,
            since: 9.0,
            good: false,
            warned: 6,
        }
    }
}

/// A line of text over the action.
pub(super) struct Message {
    pub text: &'static str,
    pub age: f32,
    pub life: f32,
}

pub struct ScrollGame {
    pub(super) level: Level,
    pub(super) mode: Mode,
    /// How long this mode has lasted.
    pub(super) mode_time: f32,
    pub(super) interior: Option<Interior>,
    pub(super) landing_progress: f32,
    /// Where the fire has got to.
    pub(super) front: f32,
    pub(super) rods_pulled: u32,
    pub(super) manta: Manta,
    pub(super) projectiles: Vec<Projectile>,
    pub(super) enemy_shots: Vec<Projectile>,
    pub(super) enemies: Vec<Enemy>,
    pub(super) drones: Vec<Drone>,
    pub(super) scorches: Vec<Scorch>,
    pub(super) particles: Particles,
    /// How disturbed each pool is.
    pub(super) ripples: Vec<f32>,
    audio: Audio,
    input: Input,
    rng: RngState,
    pub(super) camera_x: f32,
    /// Where on screen the camera holds the Manta. It looks ahead.
    anchor: f32,
    acc: f32,
    last: f64,
    pub(super) score: u32,
    pub(super) hi: u32,
    pub(super) shake: f32,
    /// The world holds still for this long after a heavy blow.
    freeze: f32,
    pub(super) time: f32,
    pub(super) paused: bool,
    pub(super) debug: bool,
    pub(super) message: Option<Message>,
    /// Whole-screen fades: black after a cut, white when the ship goes.
    pub(super) black: f32,
    pub(super) white: f32,
    wave_timer: f32,
    elite_timer: f32,
    drone_timer: f32,
    ping_timer: f32,
    burst_timer: f32,
    /// How recently the player was hurt.
    alarm: f32,
    pub(super) tension: f32,
    /// Whether the pictures for this level have been made.
    ready: bool,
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
        let mut game = Self {
            level: Level::new(0),
            mode: Mode::Title,
            mode_time: 0.0,
            interior: None,
            landing_progress: 0.0,
            front: 0.0,
            rods_pulled: 0,
            manta: Manta::new(START_X, MID),
            projectiles: Vec::new(),
            enemy_shots: Vec::new(),
            enemies: Vec::new(),
            drones: Vec::new(),
            scorches: Vec::new(),
            particles: Particles::new(),
            ripples: Vec::new(),
            audio,
            input: Input::default(),
            rng: RngState::seed_from_u64((now * 1_000_000.0) as u64),
            camera_x: 0.0,
            anchor: 125.0,
            acc: 0.0,
            last: now,
            score: 0,
            hi: 0,
            shake: 0.0,
            freeze: 0.0,
            time: 0.0,
            paused: false,
            debug: false,
            message: None,
            black: 1.0,
            white: 0.0,
            wave_timer: 0.0,
            elite_timer: 0.0,
            drone_timer: 0.0,
            ping_timer: 0.0,
            burst_timer: 0.0,
            alarm: 0.0,
            tension: 0.0,
            ready: true,
        };
        game.start_level(0);
        game.set_mode(Mode::Title);
        game
    }

    pub async fn run(&mut self) {
        let mut gfx = Gfx::new();
        loop {
            self.input.read();
            self.frame(&mut gfx, get_time());
            next_frame().await;
        }
    }

    /// Bring the game up to the time `now` and draw it.
    fn frame(&mut self, gfx: &mut Gfx, now: f64) {
        gfx.poll();
        if !gfx.sprites_ready() || !gfx.room_ready() {
            self.last = now;
            self.input.pressed.clear();
            super::scene::loading(gfx, now as f32);
            return;
        }
        gfx.prepare(&self.level.plan);
        self.ready = gfx.ship_ready();
        self.advance(now);
        self.audio.feed(if self.ready { 0.075 } else { 0.25 });
        self.render(gfx);
    }

    /// Play from a script instead of the keyboard, for making pictures and recordings.
    pub fn scripted(
        &mut self,
        gfx: &mut Gfx,
        now: f64,
        input: impl FnOnce(&Self, &mut Input),
    ) -> bool {
        let mut held = std::mem::take(&mut self.input);
        input(self, &mut held);
        self.input = held;
        self.frame(gfx, now);
        self.ready && gfx.sprites_ready() && gfx.room_ready()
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

    pub(super) fn targets_left(&self) -> usize {
        self.level.targets.iter().filter(|t| !t.destroyed).count()
    }

    pub(super) fn can_land(&self) -> bool {
        self.mode == Mode::Surface && self.targets_left() == 0
    }

    /// Where a place in the world is heard from.
    fn pan(&self, x: f32) -> f32 {
        ((x - self.camera_x) / SCREEN_W * 2.0 - 1.0).clamp(-1.0, 1.0) * 0.8
    }

    fn sfx(&self, sfx: Sfx, x: f32) {
        self.audio.play(sfx, self.pan(x));
    }

    fn say(&mut self, text: &'static str, life: f32) {
        self.message = Some(Message {
            text,
            age: 0.0,
            life,
        });
    }

    fn set_mode(&mut self, mode: Mode) {
        self.mode = mode;
        self.mode_time = 0.0;
        self.message = None;
    }

    fn update_camera(&mut self, dt: f32) {
        let plan = &self.level.plan;
        let end = plan.length - SCREEN_W;
        let left = match self.mode {
            Mode::Approach | Mode::Escape | Mode::Triumph => -260.0,
            _ => 0.0,
        };
        let look = 160.0 - self.manta.facing * 34.0;
        self.anchor += (look - self.anchor) * (2.6 * dt).min(1.0);
        let want = (self.manta.x - self.anchor).clamp(left, end);
        if self.mode == Mode::Triumph {
            // Hold still and watch it go.
            let rest = plan.stern() - 200.0;
            self.camera_x += (rest - self.camera_x) * (1.6 * dt).min(1.0);
        } else if self.mode == Mode::Surface && self.camera_x < 0.0 {
            // Drift out of the approach without a jump.
            self.camera_x = want.max((self.camera_x + 150.0 * dt).min(0.0));
        } else {
            self.camera_x = want;
        }
    }

    fn add_score(&mut self, points: u32) {
        let before = self.score / EXTRA_LIFE_INTERVAL;
        self.score += points;
        self.hi = self.hi.max(self.score);
        if self.score / EXTRA_LIFE_INTERVAL > before {
            self.manta.lives += 1;
            self.say("BONUS MANTA!", 1.6);
            self.audio.play(Sfx::ExtraLife, 0.0);
        }
    }

    fn damage_player(&mut self) {
        if self.manta.invuln > 0.0 || self.mode == Mode::GameOver {
            return;
        }
        let m = &mut self.manta;
        m.lives = m.lives.saturating_sub(1);
        self.alarm = 1.0;
        let (x, y, drift) = (m.x, m.y, vec2(m.speed * 0.5, 0.0));
        if m.lives == 0 {
            self.shake = 14.0;
            self.freeze = 0.09;
            for (dx, dy, size) in [(0.0, 0.0, 15.0), (-6.0, 5.0, 11.0), (7.0, -4.0, 11.0)] {
                self.particles.explode(x + dx, y + dy, size, drift);
            }
            self.particles.shards(x, y, 16, None);
            self.audio.play(Sfx::Death, 0.0);
            self.set_mode(Mode::GameOver);
            return;
        }
        // Everything stays on the wreck for a moment, and then the next one flies in.
        m.away = WRECK_TIME + ARRIVAL;
        m.invuln = m.away + 1.5;
        m.speed = m.facing * CRUISE;
        (m.edge_on, m.turning) = (false, 0.0);
        self.shake = 10.0;
        self.freeze = 0.07;
        self.particles.explode(x, y, 14.0, drift * 0.4);
        self.particles.explode(x - 5.0, y + 4.0, 9.0, drift * 0.4);
        self.particles.shards(x, y, 9, None);
        self.particles.shards(x, y, 6, Some(1));
        self.enemy_shots
            .retain(|s| (s.x - x).abs() > 70.0 || (s.y - y).abs() > 70.0);
        self.audio.play(Sfx::Hit, 0.0);
        if m.lives == 1 {
            self.say("LAST MANTA!", 1.6);
        }
    }

    // -----------------------------------------------------------------------
    // Update
    // -----------------------------------------------------------------------

    fn fixed_update(&mut self, dt: f32) {
        // Taking the presses means each one counts once, however many steps this frame has.
        let pressed = std::mem::take(&mut self.input.pressed);
        let fire_pressed =
            pressed.contains(&KeyCode::Space) || pressed.contains(&KeyCode::LeftControl);
        if pressed.contains(&KeyCode::M) {
            self.audio.muted = !self.audio.muted;
        }
        if pressed.contains(&KeyCode::F1) {
            self.debug = !self.debug;
        }
        if pressed.contains(&KeyCode::P) || pressed.contains(&KeyCode::Escape) {
            self.paused = !self.paused && self.mode != Mode::Title;
        }
        if self.paused {
            self.audio.set_mood(Mood::default());
            return;
        }

        self.time += dt;
        self.black = (self.black - dt * 2.4).max(0.0);
        self.white = (self.white - dt * 0.9).max(0.0);
        self.shake = (self.shake - dt * 17.0).max(0.0);
        if self.freeze > 0.0 {
            self.freeze -= dt;
            return;
        }
        // The last moments of a Manta pass slowly.
        let slow = self.mode == Mode::GameOver && self.mode_time < 0.5;
        let dt = if slow { dt * 0.35 } else { dt };

        self.mode_time += dt;
        self.alarm = (self.alarm - dt * 0.28).max(0.0);
        self.manta.invuln = (self.manta.invuln - dt).max(0.0);
        self.manta.fire_cd = (self.manta.fire_cd - dt).max(0.0);
        if let Some(m) = &mut self.message {
            m.age += dt;
            if m.age > m.life {
                self.message = None;
            }
        }
        for s in &mut self.scorches {
            s.age += dt;
        }
        for r in &mut self.ripples {
            *r += (0.45 - *r) * (0.8 * dt).min(1.0);
        }
        for t in &mut self.level.targets {
            t.flash = (t.flash - dt * 7.0).max(0.0);
        }
        self.particles.update(dt);
        if self.debug && self.debug_keys(&pressed) {
            return;
        }

        match self.mode {
            Mode::Title => {
                let room = (self.level.plan.length - SCREEN_W).max(1.0);
                // Up and down the ship, slowing at each end.
                self.camera_x = room * (0.5 - 0.5 * (self.mode_time * 0.045).cos());
                if fire_pressed && self.mode_time > 0.3 {
                    self.new_game();
                }
            }
            Mode::Approach => self.update_approach(dt),
            Mode::Surface => {
                self.fly(dt);
                self.update_shots(dt);
                self.update_enemies(dt);
                self.update_drones(dt);
                self.spawn(dt);
                self.resolve_collisions();
                self.update_landing(dt);
            }
            Mode::Interior => self.update_interior(dt, fire_pressed),
            Mode::Escape => self.update_escape(dt),
            Mode::Triumph => self.update_triumph(dt, fire_pressed),
            Mode::GameOver => {
                self.update_shots(dt);
                self.update_enemies(dt);
                self.update_drones(dt);
                if fire_pressed && self.mode_time > 1.2 {
                    self.new_game();
                }
            }
            Mode::Victory => {
                if fire_pressed && self.mode_time > 1.0 {
                    self.start_level(0);
                    self.set_mode(Mode::Title);
                }
            }
        }
        if !matches!(self.mode, Mode::Title | Mode::GameOver) {
            self.pose_manta(dt);
            self.update_camera(dt);
        }
        self.update_mood(dt);
    }

    /// Skips for testing, enabled with F1. True if the game has moved somewhere else.
    fn debug_keys(&mut self, pressed: &HashSet<KeyCode>) -> bool {
        let plan = Arc::clone(&self.level.plan);
        if pressed.contains(&KeyCode::T) {
            self.clear_hull();
        }
        if pressed.contains(&KeyCode::K) {
            self.enemies.clear();
            self.drones.clear();
            self.enemy_shots.clear();
        }
        if pressed.contains(&KeyCode::L) {
            let r = plan.runway;
            (self.manta.x, self.manta.y) = (r.0 + 10.0, r.1 + r.3 * 0.5);
        }
        if pressed.contains(&KeyCode::N) {
            if let Some(&(x, y)) = plan.narrow.first() {
                (self.manta.x, self.manta.y) = (x - 130.0, y);
                self.manta.speed = 0.0;
            }
        }
        if pressed.contains(&KeyCode::I) {
            self.enter_interior();
            return true;
        }
        if pressed.contains(&KeyCode::O) {
            self.enter_escape();
            return true;
        }
        if pressed.contains(&KeyCode::J) {
            self.next_level();
            return true;
        }
        if pressed.contains(&KeyCode::V) {
            self.set_mode(Mode::Victory);
            return true;
        }
        false
    }

    /// Destroy every target at once.
    pub fn clear_hull(&mut self) {
        for t in &mut self.level.targets {
            (t.destroyed, t.health) = (true, 0);
        }
    }

    /// Jump to a mode on a given ship, for pictures and recordings.
    pub fn jump(&mut self, index: usize, mode: Mode) {
        self.start_level(index);
        match mode {
            Mode::Interior => self.enter_interior(),
            Mode::Escape => self.enter_escape(),
            Mode::Surface => {
                self.set_mode(Mode::Surface);
                self.manta.x = HANDOVER_X;
            }
            other => self.set_mode(other),
        }
    }

    pub fn mode(&self) -> Mode {
        self.mode
    }

    /// Where the Manta is, for scripts.
    pub fn position(&self) -> (f32, f32) {
        (self.manta.x, self.manta.y)
    }

    pub fn place(&mut self, x: f32, y: f32) {
        (self.manta.x, self.manta.y) = (x, y);
    }

    pub fn plan(&self) -> &Layout {
        &self.level.plan
    }

    /// The nearest target still standing ahead of `x`, for scripts.
    pub fn target_after(&self, x: f32) -> Option<(f32, f32)> {
        let left = self
            .level
            .targets
            .iter()
            .filter(|t| !t.destroyed && t.x > x);
        let near = left.min_by(|a, b| a.x.total_cmp(&b.x));
        near.map(|t| (t.x, t.y))
    }

    pub fn tension(&self) -> f32 {
        self.tension
    }

    pub fn lives(&self) -> u32 {
        self.manta.lives
    }

    /// The marker and the middle of the green zone, for scripts.
    pub fn reactor_marks(&self) -> Option<(f32, f32)> {
        self.interior.as_ref().map(|i| (i.cursor, i.zone))
    }

    /// Hear the synth without a sound device.
    pub fn listen(&self, out: &mut [f32]) {
        if let Ok(mut engine) = self.audio.engine.lock() {
            engine.render(out);
        }
    }

    /// A game that makes no sound of its own; use [`listen`](Self::listen).
    pub fn silent() -> Self {
        let audio = Audio {
            engine: Arc::new(Mutex::new(AudioEngine::new())),
            muted: false,
            #[cfg(not(target_arch = "wasm32"))]
            _output: None,
        };
        Self::with_audio(audio, 0.0)
    }

    fn new_game(&mut self) {
        self.score = 0;
        self.manta.lives = START_LIVES;
        self.start_level(0);
        self.audio.play(Sfx::Start, 0.0);
    }

    /// Seconds until the player takes over.
    pub(super) fn handover(&self) -> f32 {
        (HANDOVER_X - self.manta.x) / CRUISE
    }

    fn update_approach(&mut self, dt: f32) {
        // Wait in open space until there is something to fly over.
        if self.ready || self.manta.x < START_X + 40.0 {
            self.manta.x += CRUISE * dt;
        }
        self.manta.speed = CRUISE;
        if self.manta.x >= HANDOVER_X {
            self.set_mode(Mode::Surface);
        }
    }

    /// Read the stick: throttle, altitude, turning, rolling and firing.
    fn fly(&mut self, dt: f32) {
        let Input {
            up,
            down,
            left,
            right,
            fire,
            roll,
            ..
        } = self.input;
        let m = &mut self.manta;
        m.turning = (m.turning - dt).max(0.0);
        if m.away > 0.0 {
            m.away -= dt;
            return;
        }

        // Hold Shift to go edge-on. Fire + Up/Down, the original combo, works too, but only on the
        // way to a slit: anywhere else it would stop you dodging while you shoot.
        let was_edge_on = m.edge_on;
        let slit_ahead = self.level.plan.narrow.iter().any(|&(x, y)| {
            let away = (x + 8.0 - m.x) * m.facing;
            (-20.0..80.0).contains(&away) && (y - m.y).abs() < 9.0
        });
        m.edge_on = roll || (fire && (up || down) && slit_ahead);
        let mut sounds = Vec::new();
        if m.edge_on && !was_edge_on {
            sounds.push(Sfx::EdgeOn);
        }

        // ---- throttle ----
        let push = (right as i32 - left as i32) as f32;
        let before = m.speed;
        if push != 0.0 {
            m.speed += push * ACCEL * dt;
        } else {
            let cruise = if m.speed >= 0.0 { CRUISE } else { -CRUISE };
            m.speed += (cruise - m.speed) * (3.0 * dt).min(1.0);
        }
        m.speed = m.speed.clamp(-MAX_SPEED, MAX_SPEED);
        let facing = if m.speed >= 0.0 { 1.0 } else { -1.0 };
        if facing != m.facing && m.speed.abs() > 1.0 {
            m.facing = facing;
            if m.turning <= 0.0 {
                m.turning = TURN_TIME;
                m.invuln = m.invuln.max(0.55);
                if before.abs() > MIN_REVERSE_SPEED || push != 0.0 {
                    sounds.push(Sfx::Roll);
                }
            }
        }

        // ---- vertical (locked while edge-on so the roll stays on course) ----
        let vy = if m.edge_on {
            0.0
        } else {
            (down as i32 - up as i32) as f32
        };
        m.y = (m.y + vy * VSPEED * dt).clamp(HULL_TOP + 6.0, HULL_BOTTOM - 6.0);
        // Edge-on and nearly in line with a slit: slide the last little bit.
        if m.edge_on {
            let slit = self.level.plan.narrow.iter().find(|&&(x, y)| {
                let away = (x + 8.0 - m.x) * m.facing;
                (0.0..90.0).contains(&away) && (y - m.y).abs() < 9.0
            });
            if let Some(&(_, y)) = slit {
                m.y += (y - m.y).clamp(-34.0 * dt, 34.0 * dt);
            }
        }

        // ---- move ----
        let (lo, hi) = if self.mode == Mode::Escape {
            (-400.0, self.level.plan.length - 8.0)
        } else {
            (8.0, self.level.plan.length - 8.0)
        };
        m.x = (m.x + m.speed * dt).clamp(lo, hi);
        // Turn back at the ends rather than hanging there.
        if (m.x <= lo && m.speed < 0.0) || (m.x >= hi && m.speed > 0.0) {
            m.speed = -m.speed * 0.5;
        }

        // ---- fire ----
        if fire && !m.edge_on && m.fire_cd <= 0.0 {
            m.fire_cd = FIRE_COOLDOWN;
            for side in [-2.7, 2.7] {
                self.projectiles.push(Projectile {
                    x: m.x + m.facing * 12.0,
                    y: m.y + side,
                    vx: m.facing * PROJ_SPEED,
                    vy: 0.0,
                    life: 0.9,
                });
            }
            sounds.push(Sfx::Fire);
        }
        let x = m.x;
        for s in sounds {
            self.sfx(s, x);
        }
    }

    /// Ease the Manta towards the angle it should be seen at.
    fn pose_manta(&mut self, dt: f32) {
        use std::f32::consts::{FRAC_PI_2, TAU};
        let flying = matches!(self.mode, Mode::Surface | Mode::Escape);
        let lean = (self.input.down as i32 - self.input.up as i32) as f32;
        let m = &mut self.manta;
        let (want, rate) = if !flying {
            (0.0, 6.0)
        } else if m.edge_on {
            (FRAC_PI_2, 22.0)
        } else {
            (-lean * 0.52, 11.0)
        };
        m.roll += (want - m.roll) * (rate * dt).min(1.0);
        m.roll = m.roll.clamp(-TAU, TAU);
        let grounded = self.landing_progress / LANDING_TIME;
        let height = match self.mode {
            Mode::Surface => 1.0 - grounded.clamp(0.0, 1.0),
            Mode::Escape => (self.mode_time * 1.4).min(1.0),
            _ => 1.0,
        };
        m.altitude += (height - m.altitude) * (9.0 * dt).min(1.0);
    }

    fn update_shots(&mut self, dt: f32) {
        for p in self.projectiles.iter_mut().chain(&mut self.enemy_shots) {
            p.x += p.vx * dt;
            p.y += p.vy * dt;
            p.life -= dt;
        }
        // Shots stop at walls.
        let walls = &self.level.plan.walls;
        let particles = &mut self.particles;
        for shots in [&mut self.projectiles, &mut self.enemy_shots] {
            shots.retain(|p| {
                if walls.iter().any(|&w| point_in_rect(p.x, p.y, w)) {
                    particles.sparks(p.x, p.y, 4, vec2(-p.vx * 0.15, 0.0));
                    return false;
                }
                p.life > 0.0
            });
        }
    }

    fn update_enemies(&mut self, dt: f32) {
        let (px, py) = (self.manta.x, self.manta.y);
        let (cam_l, cam_r) = (self.camera_x - 90.0, self.camera_x + SCREEN_W + 90.0);
        let hold_fire = self.mode != Mode::Surface;
        let hard = self.hardness();
        let mut shots: Vec<Projectile> = Vec::new();

        for e in &mut self.enemies {
            e.age += dt;
            e.fire_cd = (e.fire_cd - dt).max(0.0);
            e.flash = (e.flash - dt * 7.0).max(0.0);
            let aim = vec2(px - e.x, py - e.y);
            let mut shoot = |e: &mut Enemy, speed: f32, wait: f32| {
                if !hold_fire && e.fire_cd <= 0.0 {
                    let v = aim.normalize_or_zero() * speed * (0.9 + 0.3 * hard);
                    shots.push(Projectile {
                        x: e.x,
                        y: e.y,
                        vx: v.x,
                        vy: v.y,
                        life: 2.5,
                    });
                    e.fire_cd = wait * (1.2 - 0.4 * hard);
                }
            };
            match e.kind {
                EnemyKind::Fighter => {
                    e.climb = e.vy + (e.age * 3.0 + e.phase).sin() * e.weave;
                    e.x += e.vx * dt;
                    e.y += e.climb * dt;
                    if e.y < HULL_TOP + 8.0 {
                        e.y = HULL_TOP + 8.0;
                        e.vy = e.vy.abs();
                    }
                    if e.y > HULL_BOTTOM - 8.0 {
                        e.y = HULL_BOTTOM - 8.0;
                        e.vy = -e.vy.abs();
                    }
                    // Only shoot forwards.
                    if aim.x * e.vx > 0.0 && aim.x.abs() < 150.0 {
                        shoot(e, 125.0, 1.4);
                    }
                }
                EnemyKind::Elite => {
                    let v = vec2(e.vx, e.vy);
                    let v = v + (aim.normalize_or_zero() * 100.0 - v) * (1.8 * dt);
                    let v = v.clamp_length_max(112.0 + 16.0 * hard);
                    (e.vx, e.vy) = (v.x, v.y);
                    e.x += v.x * dt;
                    e.y = (e.y + v.y * dt).clamp(HULL_TOP + 6.0, HULL_BOTTOM - 6.0);
                    shoot(e, 150.0, 0.95);
                }
                EnemyKind::Parked => {
                    if aim.x.abs() < 130.0 && aim.y.abs() < 80.0 {
                        shoot(e, 112.0, 1.7);
                    }
                }
            }
            if e.kind != EnemyKind::Parked && (e.x < cam_l || e.x > cam_r) {
                e.active = false;
            }
        }
        if let Some(s) = shots.first() {
            self.sfx(Sfx::EnemyFire, s.x);
        }
        self.enemy_shots.extend(shots);
        self.enemies.retain(|e| e.active);
    }

    /// 0 on the first ship, 1 on the last.
    fn hardness(&self) -> f32 {
        self.level.plan.index as f32 / (theme::THEMES.len() - 1) as f32
    }

    fn update_drones(&mut self, dt: f32) {
        let player = vec2(self.manta.x, self.manta.y);
        let mut nearest = f32::MAX;
        let mut from = 0.0;
        for d in &mut self.drones {
            d.life -= dt;
            d.spin += dt * 3.0;
            let to = player - vec2(d.x, d.y);
            let v = vec2(d.vx, d.vy);
            let v = v + (to.normalize_or_zero() * 84.0 - v) * (1.3 * dt);
            (d.vx, d.vy) = (v.x, v.y);
            d.x += v.x * dt;
            d.y = (d.y + v.y * dt).clamp(HULL_TOP + 4.0, HULL_BOTTOM - 4.0);
            if to.length() < nearest {
                (nearest, from) = (to.length(), d.x);
            }
        }
        // They blow themselves up in the end.
        for i in (0..self.drones.len()).rev() {
            if self.drones[i].life <= 0.0 {
                let d = self.drones.swap_remove(i);
                self.particles.explode(d.x, d.y, 6.0, Vec2::ZERO);
                self.sfx(Sfx::EnemyDown, d.x);
            }
        }
        // A pulse that quickens as the nearest one closes in.
        self.ping_timer -= dt;
        if self.mode == Mode::Surface && nearest < 260.0 && self.ping_timer <= 0.0 {
            let near = 1.0 - (nearest / 200.0).min(1.0);
            self.ping_timer = 0.72 - 0.60 * near;
            self.sfx(Sfx::Ping(near), from);
        }
    }

    fn spawn(&mut self, dt: f32) {
        if self.can_land() {
            // The last defenders have gone; only the drains are still running.
            self.wave_timer = self.wave_timer.max(2.0);
            self.elite_timer = self.elite_timer.max(4.0);
        }
        let hard = self.hardness();
        let ahead = self.manta.facing;
        let edge = if ahead > 0.0 {
            self.camera_x + SCREEN_W + 16.0
        } else {
            self.camera_x - 16.0
        };

        self.wave_timer -= dt;
        if self.wave_timer <= 0.0 {
            self.wave_timer = 7.4 - 2.0 * hard;
            let count = (3 + (self.score / 6000).min(2) + (hard * 1.99) as u32) as usize;
            let shape = self.rng.gen_range(0usize..3);
            let middle = MID + self.rng.gen_range(-26.0f32..26.0);
            for i in 0..count {
                let k = i as f32 - (count - 1) as f32 * 0.5;
                let (back, y, weave, phase) = match shape {
                    // Abreast, weaving together.
                    0 => (k.abs() * 4.0, MID + k * 26.0, 24.0, 0.0),
                    // An arrowhead.
                    1 => (k.abs() * 17.0, middle + k * 15.0, 8.0, 0.0),
                    // A snake.
                    _ => (i as f32 * 21.0, middle, 72.0, -(i as f32) * 0.75),
                };
                let mut e = Enemy::new(
                    EnemyKind::Fighter,
                    edge + back * ahead,
                    y,
                    -ahead * (72.0 + 20.0 * hard),
                    0.7 + i as f32 * 0.22,
                );
                (e.weave, e.phase) = (weave, phase);
                self.enemies.push(e);
            }
            self.sfx(Sfx::Wave, edge);
        }

        self.elite_timer -= dt;
        if self.elite_timer <= 0.0 {
            self.elite_timer = 17.0 - 4.0 * hard;
            let e = Enemy::new(EnemyKind::Elite, edge, self.manta.y, -ahead * 60.0, 1.1);
            self.enemies.push(e);
            self.sfx(Sfx::Elite, edge);
            if self.message.is_none() {
                self.say("HUNTER!", 1.1);
            }
        }

        // Defence ports glow for a while, then let a drone go, when the Manta is near.
        self.drone_timer -= dt;
        for i in 0..self.level.ports.len() {
            let (x, y, charge) = {
                let p = &self.level.ports[i];
                (p.x, p.y, p.charge)
            };
            if charge > 0.0 {
                let charge = charge - dt / 0.8;
                self.level.ports[i].charge = charge.max(0.0);
                if charge <= 0.0 {
                    self.drones.push(Drone {
                        x,
                        y,
                        vx: 0.0,
                        vy: 0.0,
                        life: 7.0,
                        spin: 0.0,
                    });
                }
            } else if self.drone_timer <= 0.0
                && (x - self.manta.x).abs() < 210.0
                && self.drones.len() < 5
            {
                self.level.ports[i].charge = 1.0;
                self.sfx(Sfx::Drain, x);
            }
        }
        if self.drone_timer <= 0.0 {
            self.drone_timer = 4.6 - 1.2 * hard;
        }
    }

    fn resolve_collisions(&mut self) {
        let before = self.targets_left();
        let mut gained = 0;
        for i in 0..self.projectiles.len() {
            let p = self.projectiles[i];
            let near = |x: f32, y: f32, r: f32| (p.x - x).powi(2) + (p.y - y).powi(2) <= r * r;
            let enemy = self
                .enemies
                .iter()
                .position(|e| e.active && near(e.x, e.y, e.kind.radius() + 2.0));
            if let Some(e) = enemy.map(|i| &mut self.enemies[i]) {
                self.projectiles[i].life = 0.0;
                e.health = e.health.saturating_sub(1);
                e.flash = 1.0;
                let (x, y, kind, dead) = (e.x, e.y, e.kind, e.health == 0);
                let drift = vec2(e.vx, e.vy) * 0.5;
                if dead {
                    e.active = false;
                    gained += kind.score();
                    self.enemy_dies(x, y, kind, drift);
                } else {
                    self.particles.sparks(p.x, p.y, 8, Vec2::ZERO);
                    self.sfx(Sfx::Clink, x);
                }
                continue;
            }
            let target = self
                .level
                .targets
                .iter()
                .position(|t| !t.destroyed && near(t.x, t.y, t.kind.radius() + 3.0));
            if let Some(t) = target.map(|i| &mut self.level.targets[i]) {
                self.projectiles[i].life = 0.0;
                t.health = t.health.saturating_sub(1);
                t.flash = 1.0;
                let (x, y, kind, pool) = (t.x, t.y, t.kind, t.pool);
                if t.health == 0 {
                    t.destroyed = true;
                    gained += kind.score();
                    self.target_dies(x, y, kind, pool);
                } else {
                    self.particles.sparks(p.x, p.y, 7, Vec2::ZERO);
                    self.sfx(Sfx::Clink, x);
                }
            }
        }
        self.projectiles.retain(|p| p.life > 0.0);
        self.enemies.retain(|e| e.active);
        if gained > 0 {
            self.add_score(gained);
        }
        match (before, self.targets_left()) {
            (a, 0) if a > 0 => {
                self.say("LAND NOW!", f32::INFINITY);
                self.audio.play(Sfx::LandNow, 0.0);
            }
            (a, b @ 1..=3) if a > 3 || (a > b && b == 1) => {
                self.audio.play(Sfx::FewLeft, 0.0);
                self.say(if b == 1 { "ONE LEFT!" } else { "THREE LEFT" }, 1.4);
            }
            _ => {}
        }

        // Everything that can hurt the Manta.
        let hitbox = self.manta.hitbox();
        let reach = self.manta.radius();
        let (mx, my) = (self.manta.x, self.manta.y);
        let safe = self.manta.invuln > 0.0;
        let touching = |x: f32, y: f32, r: f32| {
            !safe && (x - mx).powi(2) + (y - my).powi(2) <= (r + reach).powi(2)
        };
        let mut hit = false;
        self.enemy_shots.retain(|s| {
            let struck = !safe && circle_hits_rect(s.x, s.y, 2.0, hitbox);
            hit |= struck;
            !struck
        });
        let mut rammed = Vec::new();
        self.enemies.retain(|e| {
            let struck = touching(e.x, e.y, e.kind.radius());
            if struck {
                rammed.push((e.x, e.y, e.kind));
            }
            !struck
        });
        self.drones.retain(|d| {
            let struck = touching(d.x, d.y, 6.0);
            hit |= struck;
            !struck
        });
        for (x, y, kind) in rammed {
            hit = true;
            self.enemy_dies(x, y, kind, Vec2::ZERO);
        }
        if hit
            || self
                .level
                .plan
                .walls
                .iter()
                .any(|&w| rects_overlap(hitbox, w))
        {
            self.damage_player();
        }
    }

    fn enemy_dies(&mut self, x: f32, y: f32, kind: EnemyKind, drift: Vec2) {
        if kind == EnemyKind::Elite {
            self.particles.explode(x, y, 14.0, drift);
            self.particles.shards(x, y, 10, Some(4));
            self.shake = self.shake.max(5.0);
            self.freeze = 0.05;
            self.sfx(Sfx::EliteDown, x);
        } else {
            self.particles.explode(x, y, 8.5, drift);
            self.particles.shards(x, y, 5, Some(1));
            self.sfx(Sfx::EnemyDown, x);
            if kind == EnemyKind::Parked {
                self.scorch(x, y, 13.0);
            }
        }
    }

    fn target_dies(&mut self, x: f32, y: f32, kind: TargetKind, pool: Option<usize>) {
        self.particles.explode(x, y, 9.0, Vec2::ZERO);
        self.particles.shards(x, y, 9, kind.scrap());
        self.shake = self.shake.max(2.2);
        self.sfx(Sfx::Break(kind.fitting()), x);
        match pool {
            Some(i) => {
                self.particles.splash(x, y);
                self.ripples[i] = 3.0;
            }
            None => self.scorch(x, y + 3.0, 15.0),
        }
    }

    fn scorch(&mut self, x: f32, y: f32, size: f32) {
        let angle = self.rng.gen_range(0.0f32..std::f32::consts::TAU);
        self.scorches.push(Scorch {
            x,
            y,
            size,
            angle,
            age: 0.0,
        });
    }

    fn smoulder(&mut self, dt: f32) {
        self.burst_timer -= dt;
        if self.burst_timer <= 0.0 {
            self.burst_timer = 0.16;
            for s in self.scorches.iter().filter(|s| s.age < 9.0) {
                if (s.x - self.camera_x - 160.0).abs() < 190.0 {
                    self.particles.smoulder(s.x, s.y);
                }
            }
            for t in &self.level.targets {
                // Air fresheners give a puff now and then.
                let puffs = (self.time * 0.7 + t.phase).fract() < 0.35;
                if !t.destroyed && t.kind == TargetKind::AirFreshener && puffs {
                    self.particles.mist(t.x - 2.0, t.y - 5.6, vec2(-15.0, -5.0));
                }
            }
        }
    }

    // -----------------------------------------------------------------------
    // Landing, the reactor and the way out
    // -----------------------------------------------------------------------

    /// Set up ship number `index`, keeping score and lives.
    fn start_level(&mut self, index: usize) {
        let lives = self.manta.lives.max(1);
        self.level = Level::new(index);
        self.ripples = vec![0.45; self.level.plan.pools.len()];
        self.manta = Manta::new(START_X, MID);
        self.manta.lives = lives;
        self.projectiles.clear();
        self.enemy_shots.clear();
        self.drones.clear();
        self.scorches.clear();
        self.particles.clear();
        self.interior = None;
        self.landing_progress = 0.0;
        self.wave_timer = 4.0;
        self.elite_timer = 15.0;
        self.drone_timer = 3.0;
        self.alarm = 0.0;
        self.tension = 0.0;
        self.anchor = 126.0;
        self.black = 1.0;
        let parked = self.level.plan.parked.iter();
        self.enemies = parked
            .map(|&(x, y)| Enemy::new(EnemyKind::Parked, x, y, 0.0, 1.0))
            .collect();
        self.set_mode(Mode::Approach);
        self.update_camera(0.0);
    }

    fn next_level(&mut self) {
        let next = self.level.plan.index + 1;
        if next < theme::THEMES.len() {
            self.start_level(next);
        } else {
            self.add_score(5000);
            self.set_mode(Mode::Victory);
        }
    }

    fn update_landing(&mut self, dt: f32) {
        self.smoulder(dt);
        if !self.can_land() {
            return;
        }
        if self.message.is_none() {
            self.say("LAND NOW!", f32::INFINITY);
        }
        let r = self.level.plan.runway;
        let pad = (r.0, r.1 - 4.0, r.2, r.3 + 8.0);
        if point_in_rect(self.manta.x, self.manta.y, pad) {
            self.landing_progress += dt;
            // Ground effect: the runway takes the speed off.
            self.manta.speed *= 1.0 - 0.9 * dt;
            if self.landing_progress >= LANDING_TIME {
                self.enter_interior();
            }
        } else {
            self.landing_progress = (self.landing_progress - dt * 2.0).max(0.0);
        }
    }

    fn enter_interior(&mut self) {
        self.set_mode(Mode::Interior);
        self.interior = Some(Interior::new());
        self.projectiles.clear();
        self.enemy_shots.clear();
        self.enemies.clear();
        self.drones.clear();
        self.particles.clear();
        self.black = 1.0;
        self.audio.play(Sfx::Touchdown, 0.0);
    }

    fn update_interior(&mut self, dt: f32, fire_pressed: bool) {
        let Some(it) = self.interior.as_mut() else {
            return;
        };
        let mut sounds = Vec::new();
        it.time_left -= dt;
        it.since += dt;
        it.cursor += it.dir * it.speed * dt;
        if it.cursor > 1.0 {
            (it.cursor, it.dir) = (1.0, -1.0);
        }
        if it.cursor < 0.0 {
            (it.cursor, it.dir) = (0.0, 1.0);
        }
        // Count the last seconds aloud.
        let left = it.time_left.max(0.0).ceil() as u32;
        if left < it.warned {
            it.warned = left;
            sounds.push(Sfx::Second(left));
        }
        if fire_pressed && it.time_left > 0.0 && it.rods < CHAMBER_RODS {
            it.since = 0.0;
            it.good = (it.cursor - it.zone).abs() <= it.zone_half;
            if it.good {
                it.rods += 1;
                it.zone_half = (it.zone_half * 0.88).max(0.045);
                it.speed = (it.speed * 1.08).min(2.6);
                it.zone = self.rng.gen_range(0.15f32..0.85f32);
                self.shake = 3.0;
                sounds.push(Sfx::Rod(it.rods));
            } else {
                self.shake = 1.5;
                sounds.push(Sfx::RodMiss);
            }
        }
        let rods = it.rods;
        // Leave a moment to see the last rod go.
        let emptied = rods >= CHAMBER_RODS && it.since > 0.5;
        let finished = it.time_left <= 0.0 || emptied;
        for s in sounds {
            self.audio.play(s, 0.0);
        }
        if finished {
            self.rods_pulled = rods;
            self.add_score(rods * ROD_BONUS);
            self.enter_escape();
        }
    }

    /// Off the runway, facing back the way we came.
    fn enter_escape(&mut self) {
        self.set_mode(Mode::Escape);
        self.interior = None;
        self.enemies.clear();
        self.drones.clear();
        self.enemy_shots.clear();
        self.clear_hull();
        self.landing_progress = 0.0;
        let r = self.level.plan.runway;
        let m = &mut self.manta;
        (m.x, m.y) = (r.0 + r.2 * 0.72, MID);
        (m.facing, m.speed) = (-1.0, -30.0);
        (m.altitude, m.roll, m.turning) = (0.0, 0.0, 0.0);
        m.invuln = 1.2;
        self.anchor = 194.0;
        self.front = self.level.plan.bow() + 30.0;
        self.black = 1.0;
        self.shake = 8.0;
        self.burst_timer = 0.0;
        self.say("GET OUT!", 1.8);
        self.audio.play(Sfx::TakeOff, 0.0);
    }

    /// How far the fire is behind the Manta.
    fn lead(&self) -> f32 {
        self.front - self.manta.x
    }

    fn update_escape(&mut self, dt: f32) {
        self.fly(dt);
        self.update_shots(dt);
        self.projectiles.retain(|p| p.life > 0.0);
        let hitbox = self.manta.hitbox();
        if self
            .level
            .plan
            .walls
            .iter()
            .any(|&w| rects_overlap(hitbox, w))
        {
            self.damage_player();
            if self.mode != Mode::Escape {
                return;
            }
        }
        if self.mode_time > HEAD_START && self.manta.away <= 0.0 {
            // Never so far behind that it is out of sight.
            let base = 112.0 + 26.0 * self.hardness();
            let hurry = (self.lead() - 78.0).max(0.0) * 2.4;
            self.front -= (base + hurry) * dt;
        }
        // Bits of the ship go up ahead of the fire, and all along it.
        self.burst_timer -= dt;
        if self.burst_timer <= 0.0 {
            self.burst_timer = 0.10;
            let along = self.rng.gen_range(0.0f32..1.0);
            let y = HULL_TOP + (HULL_BOTTOM - HULL_TOP) * self.rng.gen_range(0.0f32..1.0);
            let edge = self.front + self.rng.gen_range(-6.0f32..26.0);
            if self.level.plan.solid(edge - 12.0, y) {
                let size = self.rng.gen_range(6.0f32..13.0);
                self.particles.explode(edge, y, size, vec2(-20.0, 0.0));
                self.particles.shards(edge, y, 3, None);
            }
            if along < 0.16 {
                let x = self.camera_x + SCREEN_W * self.rng.gen_range(0.05f32..0.9);
                if x < self.front && self.level.plan.solid(x, y) {
                    self.particles.explode(x, y, 9.0, Vec2::ZERO);
                    self.scorch(x, y, 14.0);
                    self.shake = self.shake.max(3.5);
                    self.sfx(Sfx::Rumble, x);
                }
            }
        }
        let danger = 1.0 - (self.lead() / 170.0).clamp(0.0, 1.0);
        self.shake = self.shake.max(1.0 + 2.6 * danger);
        if self.lead() < 8.0 {
            self.manta.invuln = 0.0;
            self.damage_player();
            if self.mode != Mode::Escape {
                return;
            }
            // Thrown clear by the blast, still pointing the right way.
            self.front = self.manta.x + 150.0;
            (self.manta.facing, self.manta.speed) = (-1.0, -MAX_SPEED);
        }
        if self.manta.x < self.level.plan.stern() - 26.0 {
            self.set_mode(Mode::Triumph);
            self.burst_timer = 0.68;
            self.audio.play(Sfx::FinalBlast, 0.0);
        }
    }

    fn update_triumph(&mut self, dt: f32, fire_pressed: bool) {
        let m = &mut self.manta;
        m.edge_on = false;
        m.speed += (-150.0 - m.speed) * (2.0 * dt).min(1.0);
        m.x += m.speed * dt;
        m.y += (MID - 30.0 - m.y) * (1.2 * dt).min(1.0);
        let stern = self.level.plan.stern();
        if self.burst_timer > 0.0 {
            // Everything holds its breath.
            self.burst_timer -= dt;
            if self.burst_timer <= 0.0 {
                self.white = 1.0;
                self.front = self.front.min(stern + 210.0);
                self.shake = 20.0;
                for i in 0..13 {
                    let x = stern + 14.0 + (i % 5) as f32 * 24.0;
                    let y = MID - 58.0 + (i * 47 % 118) as f32;
                    self.particles
                        .explode(x, y, 13.0 + (i % 4) as f32 * 4.0, Vec2::ZERO);
                }
                for _ in 0..5 {
                    self.particles.shards(stern + 60.0, MID, 14, None);
                }
                self.add_score(2000);
            }
        } else {
            self.front -= 330.0 * dt;
            let near = self.mode_time < 2.4;
            if near && self.rng.gen_range(0.0f32..1.0) < 9.0 * dt {
                let x = stern + self.rng.gen_range(0.0f32..130.0);
                let y = MID + self.rng.gen_range(-66.0f32..66.0);
                self.particles.explode(x, y, 11.0, Vec2::ZERO);
            }
        }
        if self.mode_time > TRIUMPH_TIME || (fire_pressed && self.mode_time > 2.6) {
            self.next_level();
        }
    }

    // -----------------------------------------------------------------------
    // Tension
    // -----------------------------------------------------------------------

    /// How much trouble the player is in, from 0 to 1.
    fn danger(&self) -> f32 {
        if self.mode == Mode::Escape {
            return 1.0 - (self.lead() / 170.0).clamp(0.0, 1.0);
        }
        if self.mode != Mode::Surface {
            return 0.0;
        }
        let near = |x: f32, y: f32, reach: f32| {
            let d = vec2(x - self.manta.x, y - self.manta.y).length();
            (1.0 - d / reach).clamp(0.0, 1.0)
        };
        let mut sum = 0.10;
        let fighters: f32 = self
            .enemies
            .iter()
            .map(|e| match e.kind {
                EnemyKind::Fighter => 0.07 + 0.10 * near(e.x, e.y, 170.0),
                EnemyKind::Elite => 0.24 + 0.16 * near(e.x, e.y, 200.0),
                EnemyKind::Parked => 0.10 * near(e.x, e.y, 130.0),
            })
            .sum();
        sum += fighters.min(0.55);
        let drones: f32 = self
            .drones
            .iter()
            .map(|d| 0.08 + 0.20 * near(d.x, d.y, 150.0))
            .sum();
        sum += drones.min(0.36);
        let shots = self.enemy_shots.iter().map(|s| near(s.x, s.y, 60.0));
        sum += shots.sum::<f32>().min(1.0) * 0.12;
        sum += match self.manta.lives {
            1 => 0.24,
            2 => 0.07,
            _ => 0.0,
        };
        if self.targets_left() <= 3 {
            sum += 0.14;
        }
        let slit =
            |&(x, _): &(f32, f32)| (0.0..170.0).contains(&((x - self.manta.x) * self.manta.facing));
        if self.level.plan.narrow.iter().any(slit) {
            sum += 0.12;
        }
        (sum + self.alarm * 0.22).min(1.0)
    }

    fn update_mood(&mut self, dt: f32) {
        // Quick to rise, slow to settle.
        let danger = self.danger();
        let rate = if danger > self.tension { 2.2 } else { 0.22 };
        self.tension += (danger - self.tension) * (rate * dt).min(1.0);

        let playing = matches!(self.mode, Mode::Surface | Mode::Escape);
        let runway = self.level.plan.runway;
        let (tune, clock) = match self.mode {
            Mode::Title => (Tune::Title, 0.0),
            Mode::Approach => (Tune::Approach, 0.0),
            Mode::Surface if self.can_land() => {
                let away = (self.manta.x - runway.0 - runway.2 * 0.5).abs() - runway.2 * 0.5;
                let near = 1.0 - (away / 900.0).clamp(0.0, 1.0);
                (
                    Tune::LandNow,
                    near * 0.8 + 0.2 * self.landing_progress / LANDING_TIME,
                )
            }
            Mode::Surface => (Tune::Surface, 0.0),
            Mode::Interior => {
                let left = self.interior.as_ref().map_or(0.0, |i| i.time_left);
                (Tune::Reactor, 1.0 - left / REACTOR_TIME)
            }
            Mode::Escape => {
                let from = runway.0 + runway.2 * 0.72;
                let done = (from - self.manta.x) / (from - self.level.plan.stern());
                (Tune::Escape, done)
            }
            // Silence after the blast, before anyone dares to cheer.
            Mode::Triumph if self.mode_time < 2.1 => (Tune::Silence, 0.0),
            Mode::Triumph => (Tune::Triumph, 0.0),
            Mode::GameOver if self.mode_time < 1.3 => (Tune::Silence, 0.0),
            Mode::GameOver => (Tune::GameOver, 0.0),
            Mode::Victory => (Tune::Victory, 0.0),
        };
        let danger = if self.mode == Mode::Escape {
            self.tension
        } else {
            0.0
        };
        self.audio.set_mood(Mood {
            tune,
            tension: self.tension,
            clock: clock.clamp(0.0, 1.0),
            heart: if playing && self.manta.lives == 1 {
                1.0
            } else {
                0.0
            },
            throttle: match self.mode {
                Mode::Surface | Mode::Escape => self.manta.speed.abs() / MAX_SPEED,
                Mode::Approach => 0.5,
                _ => 0.0,
            },
            rumble: match self.mode {
                Mode::Escape => 0.35 + 0.65 * danger,
                Mode::Interior => 0.45 * clock * clock,
                _ => 0.0,
            },
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn press(game: &mut ScrollGame) {
        game.input.pressed.insert(KeyCode::Space);
        game.fixed_update(FIXED_DT);
    }

    /// A game that runs without a window or a sound device.
    fn launched() -> ScrollGame {
        let mut game = ScrollGame::silent();
        step(&mut game, 0.5);
        press(&mut game);
        assert_eq!(game.mode, Mode::Approach);
        game
    }

    fn step(game: &mut ScrollGame, seconds: f32) {
        for _ in 0..(seconds / FIXED_DT) as usize {
            game.fixed_update(FIXED_DT);
        }
    }

    #[test]
    fn a_press_is_kept_through_frames_with_no_simulation_step() {
        let mut game = ScrollGame::silent();
        step(&mut game, 0.5);
        game.input.pressed.insert(KeyCode::Space);
        game.advance(0.004); // a 240 Hz frame, shorter than one step
        assert_eq!(game.mode, Mode::Title);
        game.advance(0.022);
        assert_eq!(game.mode, Mode::Approach, "the press was lost");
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
        game.jump(3, Mode::Surface);
        game.level.targets[0].destroyed = true;
        game.add_score(500);
        for _ in 0..START_LIVES {
            game.manta.invuln = 0.0;
            game.damage_player();
        }
        assert_eq!(game.mode, Mode::GameOver);
        step(&mut game, 3.0);
        assert_eq!(game.score, 500, "the final score is still shown");

        press(&mut game);
        assert_eq!((game.score, game.hi), (0, 500));
        assert_eq!((game.mode, game.level.plan.index), (Mode::Approach, 0));
        assert_eq!(game.manta.lives, START_LIVES);
        assert_eq!(game.targets_left(), game.level.targets.len());
    }

    /// Fly back to the stern flat out, dodging walls as they come up.
    fn flee(game: &mut ScrollGame) {
        for _ in 0..60 * 40 {
            if game.mode != Mode::Escape {
                break;
            }
            steer(game, -1.0);
            game.fixed_update(FIXED_DT);
        }
        game.input = Input::default();
    }

    /// Head along the hull, through the gaps in whatever is in the way.
    fn steer(game: &mut ScrollGame, way: f32) {
        let m = &game.manta;
        let ahead = |w: &&Rect2| {
            let near = if way > 0.0 {
                w.0 - m.x
            } else {
                m.x - w.0 - w.2
            };
            (-w.2 - 12.0..125.0).contains(&near)
        };
        let walls: Vec<Rect2> = game
            .level
            .plan
            .walls
            .iter()
            .filter(ahead)
            .copied()
            .collect();
        let nearest = walls
            .iter()
            .map(|w| if way > 0.0 { w.0 } else { -w.0 })
            .fold(f32::MAX, f32::min);
        let row = walls
            .iter()
            .filter(|w| ((if way > 0.0 { w.0 } else { -w.0 }) - nearest).abs() < 2.0);
        // Of all the heights that fit, the closest to where we are.
        let row: Vec<&Rect2> = row.collect();
        let fits = |y: f32, half: f32| row.iter().all(|w| y + half < w.1 || y - half > w.1 + w.3);
        let best = |half: f32| {
            (0..141)
                .map(|i| HULL_TOP + 6.0 + i as f32 * 0.96)
                .filter(|&y| fits(y, half))
                .min_by(|a, b| (a - m.y).abs().total_cmp(&(b - m.y).abs()))
        };
        let (want, slit) = match best(8.0) {
            Some(y) => (y, false),
            None => (best(3.0).expect("no way through"), true),
        };
        let off = want - m.y;
        let i = &mut game.input;
        (i.up, i.down) = (off < -1.2, off > 1.2);
        i.roll = slit && off.abs() <= 1.3;
        // Brake for a gap that is too far off line.
        let hurry = off.abs() < 26.0;
        (i.left, i.right) = (way < 0.0 && hurry, way > 0.0 && hurry);
    }

    #[test]
    fn every_ship_can_be_crossed_both_ways() {
        for index in 0..theme::THEMES.len() {
            let mut game = launched();
            game.jump(index, Mode::Surface);
            game.enemies.clear();
            for _ in 0..60 * 60 {
                if game.manta.x > game.level.plan.runway.0 {
                    break;
                }
                steer(&mut game, 1.0);
                game.fly(FIXED_DT);
                let hit = |w: &&Rect2| rects_overlap(game.manta.hitbox(), **w);
                let wall = game.level.plan.walls.iter().find(hit);
                let at = game.position();
                assert!(wall.is_none(), "ship {index}: hit {wall:?} at {at:?}");
            }
            assert!(
                game.manta.x > game.level.plan.runway.0,
                "ship {index}: stuck"
            );
            // And back again with the fire behind us.
            game.enter_escape();
            flee(&mut game);
            assert_eq!(game.mode, Mode::Triumph, "ship {index}: caught");
        }
    }

    #[test]
    fn clearing_the_hull_and_landing_leads_to_the_next_dreadnought() {
        let mut game = launched();
        step(&mut game, 4.0);
        assert_eq!(game.mode, Mode::Surface);
        game.clear_hull();
        let (x, y, _, h) = game.level.plan.runway;
        (game.manta.x, game.manta.y) = (x + 10.0, y + h / 2.0);
        game.manta.invuln = 5.0;
        step(&mut game, 1.2);
        assert_eq!(game.mode, Mode::Interior);
        step(&mut game, REACTOR_TIME + 0.2);
        assert_eq!(game.mode, Mode::Escape);
        flee(&mut game);
        assert_eq!(game.mode, Mode::Triumph);
        step(&mut game, TRIUMPH_TIME + 0.2);
        assert_eq!((game.mode, game.level.plan.index), (Mode::Approach, 1));
    }

    #[test]
    fn dawdling_on_a_burning_ship_costs_a_life() {
        let mut game = launched();
        game.enter_escape();
        // Nobody at the controls: the Manta cruises slower than the fire.
        for w in &mut Arc::get_mut(&mut game.level.plan).unwrap().walls {
            w.3 = 0.0;
        }
        let lives = game.manta.lives;
        step(&mut game, 14.0);
        assert!(game.manta.lives < lives);
    }

    #[test]
    fn danger_follows_what_is_happening() {
        let mut game = launched();
        step(&mut game, 4.0);
        game.enemies.clear();
        game.wave_timer = 99.0;
        let calm = game.danger();
        let (x, y) = (game.manta.x, game.manta.y);
        for i in 0..3 {
            let e = Enemy::new(
                EnemyKind::Fighter,
                x + 60.0 + i as f32 * 20.0,
                y,
                -70.0,
                1.0,
            );
            game.enemies.push(e);
        }
        let busy = game.danger();
        game.manta.lives = 1;
        let desperate = game.danger();
        assert!(
            calm < 0.22 && busy > calm + 0.2 && desperate > busy,
            "{calm} {busy} {desperate}"
        );
    }

    #[test]
    fn narrow_gaps_fit_only_an_edge_on_manta() {
        for index in 0..theme::THEMES.len() {
            let plan = levels::build(index);
            for &(x, y) in &plan.narrow {
                let mut manta = Manta::new(x + 8.0, y);
                let blocked = |m: &Manta| plan.walls.iter().any(|&w| rects_overlap(m.hitbox(), w));
                assert!(blocked(&manta));
                manta.edge_on = true;
                assert!(!blocked(&manta));
            }
        }
    }
}
