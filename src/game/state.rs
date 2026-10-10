//! Game state machine and state definitions

use macroquad::prelude::*;
use crate::game::resources::Resources;
use crate::game::config::{Config, player, scoring, enemy, SurfaceDetail};
use crate::game::input::InputState;
use crate::game::rendering::{DreadnoughtRenderer, Starfield};
use crate::game::audio::{AudioEngine, ScreenEffects, ExplosionParticle, ExplosionType, spawn_explosion};
use macroquad::rand::gen_range;
use crate::game::rng::{Rng, RngState};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GameState {
    Loading,
    Title,
    /// Approach phase - flying toward dreadnought
    Approach { dreadnought_index: usize },
    /// Surface assault - destroying surface details
    Surface { dreadnought_index: usize },
    /// Reactor core assault
    Reactor { dreadnought_index: usize },
    /// Escape phase - fleeing exploding dreadnought
    Escape { dreadnought_index: usize },
    /// Bonus - docking with Mastertron
    Bonus { dreadnought_index: usize },
    GameOver,
    Victory,
}

/// Player ship (Manta fighter) with authentic Uridium physics
#[derive(Debug, Clone)]
pub struct Player {
    /// World position
    pub pos: Vec2,
    /// Velocity vector
    pub vel: Vec2,
    /// Current roll angle (bank) - radians
    pub roll: f32,
    /// Current pitch angle (climb/dive) - radians
    pub pitch: f32,
    /// Fuel remaining (0-1000)
    pub fuel: f32,
    /// Lives remaining
    pub lives: u32,
    /// Score
    pub score: u32,
    /// High score
    pub hi_score: u32,
    /// Barrel roll state
    pub barrel_rolling: bool,
    /// Barrel roll timer (frames)
    pub barrel_roll_timer: u32,
    /// Invincibility frames (from barrel roll)
    pub invincible: bool,
    /// Invincibility timer
    pub invincible_timer: u32,
    /// Afterburner active
    pub afterburner: bool,
    /// Retro/hover active
    pub retro: bool,
    /// Screen shake intensity
    pub screen_shake: f32,
    /// Flag to trigger barrel roll SFX (set by update, consumed by state)
    pub just_barrel_rolled: bool,
}

impl Player {
    pub fn new(config: &Config) -> Self {
        Self {
            pos: Vec2::new(160.0, 100.0), // Center of 320x200
            vel: Vec2::ZERO,
            roll: 0.0,
            pitch: 0.0,
            fuel: player::MAX_FUEL,
            lives: config.player_start_lives,
            score: 0,
            hi_score: 0,
            barrel_rolling: false,
            barrel_roll_timer: 0,
            invincible: false,
            invincible_timer: 0,
            afterburner: false,
            retro: false,
            screen_shake: 0.0,
            just_barrel_rolled: false,
        }
    }

    /// Update player physics (called at fixed 60Hz timestep)
    pub fn update(&mut self, input: &InputState, config: &Config, dt: f32) {
        // Handle barrel roll invincibility
        if self.invincible {
            self.invincible_timer = self.invincible_timer.saturating_sub(1);
            if self.invincible_timer == 0 {
                self.invincible = false;
            }
        }

        // Handle barrel roll animation
        if self.barrel_rolling {
            self.barrel_roll_timer = self.barrel_roll_timer.saturating_sub(1);
            if self.barrel_roll_timer == 0 {
                self.barrel_rolling = false;
                self.roll = 0.0;
            }
        }

        // Screen shake decay
        if self.screen_shake > 0.0 {
            self.screen_shake *= 0.9;
            if self.screen_shake < 0.1 {
                self.screen_shake = 0.0;
            }
        }

        // Idle fuel consumption
        self.fuel = (self.fuel - player::FUEL_IDLE).max(0.0);

        // Check for death (fuel empty)
        if self.fuel <= 0.0 {
            self.fuel = 0.0;
            // TODO: Handle death - lose life, respawn
        }

        // --- MOVEMENT INPUT ---

        // Roll (bank) - Left/Right arrows or A/D
        let mut roll_input = 0.0;
        if input.roll_left { roll_input -= 1.0; }
        if input.roll_right { roll_input += 1.0; }

        // Apply roll with smoothing
        let target_roll = roll_input * player::ROLL_RATE * dt;
        self.roll = self.roll * 0.8 + target_roll * 0.2; // Smooth interpolation
        self.roll = self.roll.clamp(-std::f32::consts::PI / 4.0, std::f32::consts::PI / 4.0); // Max ~45 degrees

        // Pitch (climb/dive) - Up/Down arrows or W/S
        let mut pitch_input = 0.0;
        if input.pitch_up { pitch_input -= 1.0; }
        if input.pitch_down { pitch_input += 1.0; }

        let target_pitch = pitch_input * player::PITCH_RATE * dt;
        self.pitch = self.pitch * 0.8 + target_pitch * 0.2;
        self.pitch = self.pitch.clamp(-std::f32::consts::PI / 6.0, std::f32::consts::PI / 6.0); // Max ~30 degrees

        // --- THRUST ---

        // Afterburner: Fire + Up (double speed, high fuel cost)
        self.afterburner = input.fire && input.pitch_up && !input.pitch_down;

        // Retro/hover: Fire + Down (slow down, medium fuel cost)
        self.retro = input.fire && input.pitch_down && !input.pitch_up;

        // Barrel roll: Fire + Left/Right (invincibility, one-time fuel cost)
        if input.fire && (input.roll_left || input.roll_right) && !self.barrel_rolling && !self.invincible {
            // Note: audio_engine is not available here, will be triggered from state update
            // We'll set a flag and handle it in the state update
            self.trigger_barrel_roll(config);
        }

        // Base acceleration
        let mut accel = Vec2::ZERO;

        // Forward thrust (always on in Uridium - auto-scroll forward)
        let base_speed = player::MAX_SPEED;
        let speed_mult = if self.afterburner { player::AFTERBURNER_MULT } else { 1.0 };
        let retro_mult = if self.retro { player::RETRO_DECEL / player::ACCELERATION } else { 1.0 };

        // Forward direction based on pitch
        let forward = Vec2::new(
            self.pitch.sin(),
            -self.pitch.cos() // Negative Y is up in screen coords
        );

        accel += forward * base_speed * speed_mult * retro_mult * player::ACCELERATION * dt;

        // Strafing from roll (banking turns the ship)
        let strafe = Vec2::new(
            self.roll.cos(),
            self.roll.sin()
        );
        accel += strafe * base_speed * 0.3 * player::ACCELERATION * dt;

        // Apply acceleration
        self.vel += accel;

        // Apply drag
        self.vel *= 1.0 - player::DRAG * dt;

        // Clamp max speed
        let max_speed = player::MAX_SPEED * if self.afterburner { player::AFTERBURNER_MULT } else { 1.0 };
        if self.vel.length() > max_speed {
            self.vel = self.vel.normalize() * max_speed;
        }

        // Update position
        self.pos += self.vel * dt;

        // Screen bounds (320x200 logical)
        self.pos.x = self.pos.x.clamp(16.0, 304.0);
        self.pos.y = self.pos.y.clamp(16.0, 184.0);

        // --- FUEL CONSUMPTION ---
        if self.afterburner {
            self.fuel = (self.fuel - player::FUEL_AFTERBURNER).max(0.0);
        }
        if self.retro {
            self.fuel = (self.fuel - player::FUEL_RETRO).max(0.0);
        }
    }

    fn trigger_barrel_roll(&mut self, _config: &Config) {
        self.barrel_rolling = true;
        self.barrel_roll_timer = player::BARREL_ROLL_FRAMES;
        self.invincible = true;
        self.invincible_timer = player::BARREL_ROLL_IFRAMES;
        self.fuel = (self.fuel - player::FUEL_BARREL_ROLL).max(0.0);
        self.just_barrel_rolled = true;
    }

    /// Fire twin cannons
    pub fn fire(&self) -> Vec<Projectile> {
        // Twin cannons - slightly offset from center
        let offset = 6.0;
        let forward = Vec2::new(self.pitch.sin(), -self.pitch.cos());
        let right = Vec2::new(self.roll.cos(), self.roll.sin());

        vec![
            Projectile {
                pos: self.pos + right * offset + forward * 10.0,
                vel: forward * 12.0,
                lifetime: 60, // 1 second at 60Hz
            },
            Projectile {
                pos: self.pos - right * offset + forward * 10.0,
                vel: forward * 12.0,
                lifetime: 60,
            },
        ]
    }

    pub fn add_fuel(&mut self, amount: f32) {
        self.fuel = (self.fuel + amount).min(player::MAX_FUEL);
    }

    pub fn add_score(&mut self, points: u32) {
        self.score += points;
        if self.score > self.hi_score {
            self.hi_score = self.score;
        }
        // Extra life every 50,000
        if self.score / scoring::EXTRA_LIFE_INTERVAL > (self.score - points) / scoring::EXTRA_LIFE_INTERVAL {
            self.lives += 1;
        }
    }

    pub fn take_damage(&mut self) -> bool {
        if self.invincible { return false; }

        if self.lives > 0 {
            self.lives -= 1;
            self.invincible = true;
            self.invincible_timer = 120; // 2 seconds invincibility after hit
            self.screen_shake = 10.0;
            true
        } else {
            false // Game over
        }
    }
}

/// Player projectile
#[derive(Debug, Clone)]
pub struct Projectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub lifetime: u32,
}

impl Projectile {
    pub fn update(&mut self, dt: f32) -> bool {
        self.pos += self.vel * dt;
        self.lifetime = self.lifetime.saturating_sub(1);
        self.lifetime > 0
    }
}

/// Enemy types
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EnemyType {
    Skimmer,
    Patrol,
    HomingMine,
    SurfaceTurret,
    ReactorMine,
    Mastertron,
}

/// Debris particle type for escape phase
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DebrisType {
    PorcelainShard,
    TPConfetti,
    FlushSwirl,
    SplashDroplet,
    GoldTrim,
}

/// Debris particle for escape phase explosion
#[derive(Debug, Clone)]
pub struct DebrisParticle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub color: Color,
    pub lifetime: u32,
    pub max_lifetime: u32,
    pub size: f32,
    pub rotation: f32,
    pub rotation_speed: f32,
    pub debris_type: DebrisType,
    pub wave_phase: f32, // For swirl/wave animation
}

impl DebrisParticle {
    pub fn new(pos: Vec2, base_color: Color) -> Self {
        // Default: porcelain shard
        Self::new_typed(pos, base_color, DebrisType::PorcelainShard)
    }

    pub fn new_typed(pos: Vec2, base_color: Color, debris_type: DebrisType) -> Self {
        let mut rng = RngState::new();
        let angle = rng.gen_range(0.0..std::f32::consts::TAU);

        let (speed, lifetime, size, rotation_speed) = match debris_type {
            DebrisType::PorcelainShard => (rng.gen_range(50.0..200.0), rng.gen_range(60..180), rng.gen_range(2.0..6.0), rng.gen_range(-0.2..0.2)),
            DebrisType::TPConfetti => (rng.gen_range(20.0..80.0), rng.gen_range(90..240), rng.gen_range(3.0..7.0), rng.gen_range(-0.3..0.3)),
            DebrisType::FlushSwirl => (rng.gen_range(30.0..100.0), rng.gen_range(120..300), rng.gen_range(4.0..10.0), rng.gen_range(-0.15..0.15)),
            DebrisType::SplashDroplet => (rng.gen_range(80.0..250.0), rng.gen_range(40..100), rng.gen_range(1.5..4.0), rng.gen_range(-0.1..0.1)),
            DebrisType::GoldTrim => (rng.gen_range(60.0..150.0), rng.gen_range(80..200), rng.gen_range(2.0..5.0), rng.gen_range(-0.25..0.25)),
        };

        Self {
            pos,
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed),
            color: base_color,
            lifetime,
            max_lifetime: lifetime,
            size,
            rotation: rng.gen_range(0.0..std::f32::consts::TAU),
            rotation_speed,
            debris_type,
            wave_phase: rng.gen_range(0.0..std::f32::consts::TAU),
        }
    }

    pub fn update(&mut self, dt: f32) -> bool {
        self.pos += self.vel * dt;
        self.vel *= 0.98; // Air resistance
        self.vel.y += 30.0 * dt; // Gravity

        // Type-specific behavior
        match self.debris_type {
            DebrisType::TPConfetti => {
                // Float more, less gravity
                self.vel.y += 10.0 * dt;
                self.vel *= 0.99;
                // Flutter
                self.wave_phase += dt * 5.0;
                self.vel.x += self.wave_phase.sin() * 20.0 * dt;
            }
            DebrisType::FlushSwirl => {
                // Swirl around center
                self.wave_phase += dt * 3.0;
                let to_center = Vec2::new(160.0 - self.pos.x, 100.0 - self.pos.y);
                let dist = to_center.length().max(1.0);
                let swirl_dir = Vec2::new(-to_center.y, to_center.x).normalize_or_zero();
                self.vel += swirl_dir * (100.0 / dist) * dt;
            }
            DebrisType::SplashDroplet => {
                // Normal gravity, but splash on "ground"
                // (handled by lifetime)
            }
            _ => {}
        }

        self.rotation += self.rotation_speed;
        self.lifetime = self.lifetime.saturating_sub(1);
        self.lifetime > 0
    }

    pub fn draw(&self, shake_offset: Vec2) {
        let alpha = (self.lifetime as f32 / self.max_lifetime as f32).clamp(0.0, 1.0);
        let color = Color::new(self.color.r, self.color.g, self.color.b, alpha);
        let x = self.pos.x + shake_offset.x;
        let y = self.pos.y + shake_offset.y;

        match self.debris_type {
            DebrisType::PorcelainShard => {
                // Rotating angular shard
                let s = self.size * alpha;
                let cos_r = self.rotation.cos();
                let sin_r = self.rotation.sin();
                let hw = s * 0.5;

                let corners = [
                    Vec2::new(-hw, -hw * 1.5),
                    Vec2::new(hw * 1.2, -hw * 0.5),
                    Vec2::new(hw * 0.5, hw * 1.5),
                    Vec2::new(-hw * 1.2, hw * 0.5),
                ];

                for i in 0..4 {
                    let p1 = corners[i];
                    let p2 = corners[(i + 1) % 4];
                    let rp1 = Vec2::new(p1.x * cos_r - p1.y * sin_r, p1.x * sin_r + p1.y * cos_r);
                    let rp2 = Vec2::new(p2.x * cos_r - p2.y * sin_r, p2.x * sin_r + p2.y * cos_r);
                    draw_line(x + rp1.x, y + rp1.y, x + rp2.x, y + rp2.y, 2.0, color);
                }
            }
            DebrisType::TPConfetti => {
                // Flat rotating rectangle (toilet paper square)
                let s = self.size * alpha;
                let cos_r = self.rotation.cos();
                let sin_r = self.rotation.sin();
                let hw = s * 0.5;
                let hh = s * 0.7; // Rectangular

                // Flutter wave
                let wave = self.wave_phase.sin() * 0.3;

                let corners = [
                    Vec2::new(-hw + wave, -hh),
                    Vec2::new(hw + wave, -hh),
                    Vec2::new(hw - wave, hh),
                    Vec2::new(-hw - wave, hh),
                ];

                for i in 0..4 {
                    let p1 = corners[i];
                    let p2 = corners[(i + 1) % 4];
                    let rp1 = Vec2::new(p1.x * cos_r - p1.y * sin_r, p1.x * sin_r + p1.y * cos_r);
                    let rp2 = Vec2::new(p2.x * cos_r - p2.y * sin_r, p2.x * sin_r + p2.y * cos_r);
                    draw_line(x + rp1.x, y + rp1.y, x + rp2.x, y + rp2.y, 2.0, color);
                }

                // Perforation line
                let mid_y = (-hh * cos_r + hh * sin_r) * 0.0; // Simplified
                draw_line(x - hw * cos_r, y - hw * sin_r, x + hw * cos_r, y + hw * sin_r, 1.0,
                    Color::new(color.r * 0.7, color.g * 0.7, color.b * 0.7, alpha));
            }
            DebrisType::FlushSwirl => {
                // Spiraling water streak
                let s = self.size * alpha;
                let cos_r = self.rotation.cos();
                let sin_r = self.rotation.sin();

                // Draw as curved streak
                let len = s * 3.0;
                let x1 = x - cos_r * len * 0.5;
                let y1 = y - sin_r * len * 0.5;
                let x2 = x + cos_r * len * 0.5;
                let y2 = y + sin_r * len * 0.5;
                draw_line(x1, y1, x2, y2, (s * 0.8).max(1.0), color);

                // Inner highlight
                draw_line(x1, y1, x2, y2, (s * 0.3).max(0.5),
                    Color::new((color.r + 1.0) * 0.5, (color.g + 1.0) * 0.5, (color.b + 1.0) * 0.5, alpha * 0.6));
            }
            DebrisType::SplashDroplet => {
                // Teardrop shape
                let s = self.size * alpha;
                let cos_r = self.rotation.cos();
                let sin_r = self.rotation.sin();

                // Main droplet
                draw_triangle(
                    Vec2::new(x, y - s * cos_r),
                    Vec2::new(x - s * 0.6 * sin_r, y + s * 0.6 * cos_r),
                    Vec2::new(x + s * 0.6 * sin_r, y + s * 0.6 * cos_r),
                    color
                );
                // Highlight
                draw_triangle(
                    Vec2::new(x, y - s * 0.7 * cos_r),
                    Vec2::new(x - s * 0.3 * sin_r, y + s * 0.3 * cos_r),
                    Vec2::new(x + s * 0.3 * sin_r, y + s * 0.3 * cos_r),
                    Color::new((color.r + 1.0) * 0.5, (color.g + 1.0) * 0.5, (color.b + 1.0) * 0.5, alpha * 0.7)
                );
            }
            DebrisType::GoldTrim => {
                // Thin rotating gold strip
                let s = self.size * alpha;
                let cos_r = self.rotation.cos();
                let sin_r = self.rotation.sin();
                let len = s * 3.0;
                let wid = s * 0.4;

                let corners = [
                    Vec2::new(-cos_r * len * 0.5 - sin_r * wid * 0.5, -sin_r * len * 0.5 + cos_r * wid * 0.5),
                    Vec2::new(cos_r * len * 0.5 - sin_r * wid * 0.5, sin_r * len * 0.5 + cos_r * wid * 0.5),
                    Vec2::new(cos_r * len * 0.5 + sin_r * wid * 0.5, sin_r * len * 0.5 - cos_r * wid * 0.5),
                    Vec2::new(-cos_r * len * 0.5 + sin_r * wid * 0.5, -sin_r * len * 0.5 - cos_r * wid * 0.5),
                ];

                for i in 0..4 {
                    let p1 = corners[i];
                    let p2 = corners[(i + 1) % 4];
                    draw_line(x + p1.x, y + p1.y, x + p2.x, y + p2.y, 2.0, color);
                }
            }
        }
    }
}
#[derive(Debug, Clone)]
pub struct ReactorPod {
    pub pos: Vec2,
    pub health: u32,
    pub max_health: u32,
    pub destroyed: bool,
    pub depth: f32, // Distance down the shaft
    pub angle: f32, // Angular position around shaft
    pub pulse_timer: u32,
    pub pod_type: ReactorPodType,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ReactorPodType {
    DrainValve,       // Main drain valve
    PressureGauge,    // Pressure sensor
    FlushMechanism,   // Flush trigger
    TrapSeal,         // Water trap seal
}

impl ReactorPod {
    pub fn new(depth: f32, angle: f32, index: usize) -> Self {
        // Radius of shaft (narrows as you go deeper)
        let shaft_radius = 80.0 - depth * 0.15;
        let radius = shaft_radius * 0.7; // Pods on walls

        // Vary pod types based on depth
        let pod_type = match index % 4 {
            0 => ReactorPodType::DrainValve,
            1 => ReactorPodType::PressureGauge,
            2 => ReactorPodType::FlushMechanism,
            _ => ReactorPodType::TrapSeal,
        };

        let (health, max_health) = match pod_type {
            ReactorPodType::DrainValve => (4, 4),
            ReactorPodType::PressureGauge => (2, 2),
            ReactorPodType::FlushMechanism => (3, 3),
            ReactorPodType::TrapSeal => (3, 3),
        };

        Self {
            pos: Vec2::new(
                160.0 + angle.cos() * radius,
                100.0 + angle.sin() * radius,
            ),
            health,
            max_health,
            destroyed: false,
            depth,
            angle,
            pulse_timer: index as u32 * 10, // Staggered pulsing
            pod_type,
        }
    }

    pub fn update(&mut self, dt: f32, camera_depth: f32, shaft_radius: f32) {
        self.pulse_timer = self.pulse_timer.saturating_add(1);

        // Update position based on camera depth (pods move up relative to camera)
        let relative_depth = self.depth - camera_depth;
        let radius = shaft_radius * 0.7;
        self.pos = Vec2::new(
            160.0 + self.angle.cos() * radius,
            100.0 + self.angle.sin() * radius,
        );
    }

    pub fn draw(&self, shake_offset: Vec2) {
        if self.destroyed { return; }

        let x = self.pos.x + shake_offset.x;
        let y = self.pos.y + shake_offset.y;

        // Pulsing effect
        let pulse = (self.pulse_timer as f32 * 0.2).sin() * 2.0 + 12.0;

        match self.pod_type {
            ReactorPodType::DrainValve => {
                // Large drain valve - metallic with wheel handle
                let valve_color = Color::new(0.5, 0.5, 0.55, 1.0); // Steel
                let wheel_color = Color::new(0.3, 0.3, 0.35, 1.0);
                let rust_color = Color::new(0.5, 0.25, 0.1, 1.0);

                // Valve body
                draw_circle(x, y, pulse, valve_color);
                draw_circle(x, y, pulse * 0.7, Color::new(0.4, 0.4, 0.45, 1.0));
                draw_circle(x, y, pulse * 0.4, Color::new(0.3, 0.3, 0.35, 1.0));

                // Wheel handle
                let wheel_r = pulse * 0.9;
                for i in 0..4 {
                    let a = (i as f32 / 4.0) * std::f32::consts::TAU + self.pulse_timer as f32 * 0.05;
                    draw_line(x, y,
                        x + a.cos() * wheel_r, y + a.sin() * wheel_r, 2.0, wheel_color);
                }
                draw_circle(x, y, pulse * 0.2, wheel_color);

                // Rust stains
                for i in 0..3 {
                    let a = self.pulse_timer as f32 * 0.1 + i as f32 * 2.1;
                    let r = pulse * 0.5 + a.sin() * 3.0;
                    draw_circle(x + a.cos() * r, y + a.sin() * r, 2.0, rust_color);
                }
            }
            ReactorPodType::PressureGauge => {
                // Pressure gauge - circular with needle
                let gauge_color = Color::new(0.2, 0.2, 0.25, 1.0);
                let glass_color = Color::new(0.8, 0.9, 1.0, 0.6);
                let needle_color = RED;

                // Gauge casing
                draw_circle(x, y, pulse, gauge_color);
                draw_circle(x, y, pulse * 0.9, Color::new(0.15, 0.15, 0.2, 1.0));

                // Glass face
                draw_circle(x, y, pulse * 0.8, glass_color);

                // Gauge markings
                for i in 0..8 {
                    let a = -std::f32::consts::PI * 0.75 + i as f32 * std::f32::consts::PI * 1.5 / 8.0;
                    let r1 = pulse * 0.6;
                    let r2 = pulse * 0.75;
                    draw_line(x + a.cos() * r1, y + a.sin() * r1,
                              x + a.cos() * r2, y + a.sin() * r2, 1.0, WHITE);
                }

                // Needle (moves with pressure)
                let needle_angle = -std::f32::consts::PI * 0.75 +
                    (self.pulse_timer as f32 * 0.1).sin() * std::f32::consts::PI * 0.7;
                draw_line(x, y,
                    x + needle_angle.cos() * pulse * 0.65,
                    y + needle_angle.sin() * pulse * 0.65, 2.0, needle_color);

                // Center hub
                draw_circle(x, y, 4.0, Color::new(0.4, 0.4, 0.4, 1.0));

                // "PSI" label
                draw_text("PSI", x - 8.0, y + pulse + 14.0, 10.0, GRAY);
            }
            ReactorPodType::FlushMechanism => {
                // Flush mechanism - lever/chain assembly
                let lever_color = Color::new(0.6, 0.5, 0.2, 1.0); // Brass
                let chain_color = Color::new(0.4, 0.4, 0.45, 1.0);
                let flapper_color = Color::new(0.3, 0.3, 0.35, 1.0);

                // Base mount
                draw_rectangle(x - pulse * 0.6, y - pulse * 0.3, pulse * 1.2, pulse * 0.6, Color::new(0.25, 0.25, 0.3, 1.0));

                // Flush lever (animated)
                let lever_angle = -std::f32::consts::PI / 2.0 + (self.pulse_timer as f32 * 0.05).sin() * 0.3;
                let lever_len = pulse * 1.5;
                draw_line(x, y,
                    x + lever_angle.cos() * lever_len, y + lever_angle.sin() * lever_len, 3.0, lever_color);

                // Lever handle
                let handle_x = x + lever_angle.cos() * lever_len;
                let handle_y = y + lever_angle.sin() * lever_len;
                draw_circle(handle_x, handle_y, 4.0, Color::new(0.7, 0.6, 0.3, 1.0));

                // Chain from lever to flapper
                let chain_len = pulse * 1.2;
                let chain_x = x + lever_angle.cos() * lever_len * 0.8;
                let chain_y = y + lever_angle.sin() * lever_len * 0.8;
                draw_line(chain_x, chain_y, chain_x, chain_y + chain_len, 2.0, chain_color);

                // Flapper valve
                let flapper_y = chain_y + chain_len;
                draw_rectangle(chain_x - pulse * 0.5, flapper_y - 3.0, pulse, 6.0, flapper_color);
                draw_rectangle(chain_x - pulse * 0.4, flapper_y - 2.0, pulse * 0.8, 4.0, Color::new(0.25, 0.25, 0.3, 1.0));

                // Water swirl below flapper
                for i in 0..3 {
                    let a = get_time() as f32 * 5.0 + i as f32 * 2.1;
                    let r = pulse * 0.4;
                    draw_circle(chain_x + a.cos() * r, flapper_y + 8.0 + a.sin() * r * 0.5,
                        2.0, Color::new(0.3, 0.5, 0.8, 0.5));
                }
            }
            ReactorPodType::TrapSeal => {
                // Water trap seal - U-bend with water
                let pipe_color = Color::new(0.85, 0.85, 0.9, 1.0); // Porcelain
                let water_color = Color::new(0.3, 0.5, 0.85, 0.8);
                let grime_color = Color::new(0.4, 0.35, 0.3, 1.0);

                // U-bend pipe
                let bend_r = pulse * 0.8;
                // Left vertical
                draw_rectangle(x - bend_r - 4.0, y - pulse, 8.0, pulse * 1.5, pipe_color);
                draw_rectangle(x - bend_r - 2.0, y - pulse, 4.0, pulse * 1.5, Color::new(0.75, 0.75, 0.8, 1.0));
                // Right vertical
                draw_rectangle(x + bend_r - 4.0, y - pulse, 8.0, pulse * 1.5, pipe_color);
                draw_rectangle(x + bend_r - 2.0, y - pulse, 4.0, pulse * 1.5, Color::new(0.75, 0.75, 0.8, 1.0));
                // Bottom curve (approximated)
                for i in 0..8 {
                    let a = std::f32::consts::PI + i as f32 * std::f32::consts::PI / 8.0;
                    let px = x + a.cos() * bend_r;
                    let py = y + a.sin() * bend_r * 0.5;
                    draw_rectangle(px - 3.0, py - 3.0, 6.0, 6.0, pipe_color);
                }

                // Water in trap (animated)
                let water_level = y + (self.pulse_timer as f32 * 0.15).sin() * 4.0;
                draw_rectangle(x - bend_r - 2.0, water_level, bend_r * 2.0 + 4.0,
                    y + pulse * 0.5 - water_level, water_color);
                // Water highlight
                draw_rectangle(x - bend_r - 2.0, water_level, bend_r * 2.0 + 4.0, 3.0,
                    Color::new(0.5, 0.7, 1.0, 0.5));

                // Grime ring at water line
                draw_rectangle(x - bend_r - 2.0, water_level - 1.0, bend_r * 2.0 + 4.0, 2.0, grime_color);

                // Bubbles
                for i in 0..3 {
                    let bx = x + (i as f32 - 1.0) * bend_r * 0.5 + (get_time() as f32 * 2.0 + i as f32).sin() * 3.0;
                    let by = water_level - 5.0 - (get_time() as f32 * 1.5 + i as f32 * 1.3).sin() * 8.0;
                    draw_circle(bx, by, 2.0, Color::new(0.5, 0.7, 1.0, 0.6));
                }
            }
        }

        // Health segments
        for i in 0..self.max_health {
            let segment_angle = (i as f32 / self.max_health as f32) * std::f32::consts::TAU;
            let seg_color = if i < self.health { GREEN } else { DARKGRAY };
            draw_line(
                x + segment_angle.cos() * (pulse + 4.0),
                y + segment_angle.sin() * (pulse + 4.0),
                x + segment_angle.cos() * (pulse + 10.0),
                y + segment_angle.sin() * (pulse + 10.0),
                2.0,
                seg_color,
            );
        }
    }

    pub fn take_damage(&mut self) -> bool {
        self.health = self.health.saturating_sub(1);
        if self.health == 0 {
            self.destroyed = true;
            true
        } else {
            false
        }
    }
}

/// Reactor shaft renderer - toilet drain pipe with swirl effect
#[derive(Debug, Clone)]
pub struct ReactorShaft {
    pub depth: f32,
    pub speed: f32,
    pub segments: Vec<ShaftSegment>,
}

#[derive(Debug, Clone)]
pub struct ShaftSegment {
    pub depth: f32,
    pub radius: f32,
    pub color: Color,
    pub rotation: f32,
    pub swirl_phase: f32,
}

impl ReactorShaft {
    pub fn new(config: &Config, dreadnought_index: usize) -> Self {
        let d = &config.dreadnoughts[dreadnought_index];
        let mut segments = Vec::new();

        // Create shaft segments
        let shaft_length = 3000.0;
        let segment_count = 60;
        let base_radius = d.reactor_shaft_width / 2.0;

        for i in 0..segment_count {
            let t = i as f32 / segment_count as f32;
            let depth = t * shaft_length;
            // Pipe narrows toward drain
            let radius = base_radius * (1.0 - t * 0.6);

            // Porcelain pipe colors - white/ceramic with grime variation
            let grime = (dreadnought_index as f32 * 0.1 + t * 0.3) % 1.0;
            let color = if grime < 0.5 {
                Color::new(0.9 - grime * 0.2, 0.88 - grime * 0.2, 0.85 - grime * 0.15, 1.0) // Porcelain
            } else {
                Color::new(0.5 - (grime - 0.5) * 0.4, 0.45 - (grime - 0.5) * 0.3, 0.4 - (grime - 0.5) * 0.2, 1.0) // Grime
            };

            segments.push(ShaftSegment {
                depth,
                radius,
                color,
                rotation: t * 2.0,
                swirl_phase: t * std::f32::consts::TAU * 3.0,
            });
        }

        Self {
            depth: 0.0,
            speed: 200.0, // pixels per second
            segments,
        }
    }

    pub fn update(&mut self, dt: f32) {
        self.depth += self.speed * dt;
        self.speed += 10.0 * dt; // Accelerate

        // Rotate segments and update swirl
        for seg in &mut self.segments {
            seg.rotation += dt * 0.3;
            seg.swirl_phase += dt * 2.0; // Swirl animation
        }
    }

    pub fn draw(&self, shake_offset: Vec2) {
        // Draw pipe segments (closest first for painter's algorithm)
        for seg in self.segments.iter().rev() {
            let relative_z = seg.depth - self.depth;

            // Only draw segments near camera
            if relative_z > -100.0 && relative_z < 2000.0 {
                let scale = 256.0 / (relative_z + 256.0).max(1.0);
                let radius = seg.radius * scale;
                let cx = 160.0 + shake_offset.x;
                let cy = 100.0 + shake_offset.y;

                if radius > 2.0 && radius < 300.0 {
                    // Draw pipe ring (porcelain ceramic look)
                    let ring_segments = 24;
                    for i in 0..ring_segments {
                        let a1 = (i as f32 / ring_segments as f32) * std::f32::consts::TAU + seg.rotation;
                        let a2 = ((i + 1) as f32 / ring_segments as f32) * std::f32::consts::TAU + seg.rotation;

                        let x1 = cx + a1.cos() * radius;
                        let y1 = cy + a1.sin() * radius;
                        let x2 = cx + a2.cos() * radius;
                        let y2 = cy + a2.sin() * radius;

                        // Alternate porcelain/grime for tile effect
                        let ring_color = if i % 2 == 0 { seg.color } else {
                            Color::new(seg.color.r * 0.85, seg.color.g * 0.85, seg.color.b * 0.8, 1.0)
                        };
                        draw_line(x1, y1, x2, y2, 2.0, ring_color);
                    }

                    // Draw inner pipe wall (darker)
                    let inner_radius = radius * 0.85;
                    for i in 0..ring_segments {
                        let a1 = (i as f32 / ring_segments as f32) * std::f32::consts::TAU + seg.rotation + 0.1;
                        let a2 = ((i + 1) as f32 / ring_segments as f32) * std::f32::consts::TAU + seg.rotation + 0.1;

                        let x1 = cx + a1.cos() * inner_radius;
                        let y1 = cy + a1.sin() * inner_radius;
                        let x2 = cx + a2.cos() * inner_radius;
                        let y2 = cy + a2.sin() * inner_radius;

                        draw_line(x1, y1, x2, y2, 1.0, Color::new(0.3, 0.28, 0.25, 0.7));
                    }

                    // Swirl effect - water draining
                    let swirl_intensity = 1.0 - (relative_z / 2000.0).clamp(0.0, 1.0);
                    for arm in 0..3 {
                        let swirl_a = seg.swirl_phase + arm as f32 * std::f32::consts::TAU / 3.0;
                        let swirl_r = radius * 0.6 * swirl_intensity;
                        let swirl_x = cx + swirl_a.cos() * swirl_r;
                        let swirl_y = cy + swirl_a.sin() * swirl_r;
                        let swirl_size = radius * 0.15 * swirl_intensity;

                        // Draw swirl particle
                        draw_circle(swirl_x, swirl_y, swirl_size.max(1.0),
                            Color::new(0.4, 0.6, 0.9, 0.6 * swirl_intensity));
                        draw_circle(swirl_x, swirl_y, swirl_size.max(1.0) * 0.5,
                            Color::new(0.6, 0.8, 1.0, 0.8 * swirl_intensity));
                    }

                    // Pipe joint bolts every few segments
                    if (seg.depth as i32 % 200) < 50 {
                        for i in 0..4 {
                            let a = (i as f32 / 4.0) * std::f32::consts::TAU + seg.rotation;
                            let bx = cx + a.cos() * radius;
                            let by = cy + a.sin() * radius;
                            draw_circle(bx, by, 3.0, Color::new(0.4, 0.4, 0.45, 1.0));
                        }
                    }
                }
            }
        }

        // Drain hole at end of pipe
        let core_z = self.segments.last().map(|s| s.depth).unwrap_or(3000.0) - self.depth;
        if core_z > -100.0 && core_z < 1000.0 {
            let scale = 256.0 / (core_z + 256.0).max(1.0);
            let radius = 25.0 * scale;
            let cx = 160.0 + shake_offset.x;
            let cy = 100.0 + shake_offset.y;

            if radius > 5.0 {
                // Drain vortex
                let vortex_time = get_time() as f32 * 6.0;
                for ring in 0..5 {
                    let ring_r = radius * (1.0 - ring as f32 * 0.18);
                    let ring_alpha = 0.4 - ring as f32 * 0.07;
                    for arm in 0..6 {
                        let a = vortex_time * (1.0 + ring as f32 * 0.3) + arm as f32 * std::f32::consts::TAU / 6.0;
                        let px = cx + a.cos() * ring_r;
                        let py = cy + a.sin() * ring_r;
                        draw_circle(px, py, (radius * 0.1).max(1.5),
                            Color::new(0.2, 0.4, 0.7, ring_alpha));
                    }
                }

                // Center drain hole
                draw_circle(cx, cy, radius * 0.25, Color::new(0.05, 0.05, 0.1, 1.0));
                draw_circle(cx, cy, radius * 0.15, Color::new(0.0, 0.0, 0.0, 1.0));

                // Glow from deep in the drain
                let pulse = (get_time() as f32 * 4.0).sin() * 0.5 + 0.5;
                draw_circle(cx, cy, radius * 0.35, Color::new(0.0, 0.3 * pulse, 0.6 * pulse, 0.4));
            }
        }
    }
}

/// Convert HSV to RGB
fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;

    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    Color::new(r + m, g + m, b + m, 1.0)
}

/// Enemy entity
#[derive(Debug, Clone)]
pub struct Enemy {
    pub enemy_type: EnemyType,
    pub pos: Vec2,
    pub vel: Vec2,
    pub health: u32,
    pub max_health: u32,
    pub fire_timer: u32,
    pub behavior_timer: u32,
    pub target_pos: Option<Vec2>,
    pub formation_index: usize, // For formation flying
    pub active: bool,
}

impl Enemy {
    pub fn new(enemy_type: EnemyType, pos: Vec2, config: &Config) -> Self {
        let (health, speed) = match enemy_type {
            EnemyType::Skimmer => (1, enemy::SKIMMER_SPEED),
            EnemyType::Patrol => (2, enemy::PATROL_SPEED),
            EnemyType::HomingMine => (1, enemy::MINE_SPEED),
            EnemyType::SurfaceTurret => (3, 0.0), // Stationary
            EnemyType::ReactorMine => (1, enemy::REACTOR_MINE_SPEED),
            EnemyType::Mastertron => (1, 2.0),
        };

        Self {
            enemy_type,
            pos,
            vel: Vec2::ZERO,
            health,
            max_health: health,
            fire_timer: 0,
            behavior_timer: 0,
            target_pos: None,
            formation_index: 0,
            active: true,
        }
    }

    /// Update enemy AI (called at fixed timestep)
    pub fn update(&mut self, dt: f32, player_pos: Vec2, config: &Config, rng: &mut impl Rng) -> Option<EnemyProjectile> {
        if !self.active { return None; }

        self.behavior_timer = self.behavior_timer.saturating_add(1);
        if self.fire_timer > 0 { self.fire_timer -= 1; }

        match self.enemy_type {
            EnemyType::Skimmer => self.update_skimmer(dt, player_pos, config, rng),
            EnemyType::Patrol => self.update_patrol(dt, player_pos, config, rng),
            EnemyType::HomingMine => self.update_homing_mine(dt, player_pos, config),
            EnemyType::SurfaceTurret => self.update_surface_turret(dt, player_pos, config, rng),
            EnemyType::ReactorMine => self.update_reactor_mine(dt, player_pos, config),
            EnemyType::Mastertron => self.update_mastertron(dt, player_pos, config),
        }
    }

    fn update_skimmer(&mut self, dt: f32, player_pos: Vec2, config: &Config, rng: &mut impl Rng) -> Option<EnemyProjectile> {
        // Skimmer: Strafe across screen, occasionally peel off to attack
        let speed = enemy::SKIMMER_SPEED;

        // Horizontal strafing with sine wave
        self.pos.x += (self.behavior_timer as f32 * 0.1).sin() * speed * dt * 60.0;

        // Slowly move down toward player
        if self.pos.y < 180.0 {
            self.pos.y += speed * 0.3 * dt * 60.0;
        }

        // Fire at player periodically
        if self.fire_timer == 0 && rng.gen_range(0..60) == 0 {
            self.fire_timer = enemy::SKIMMER_FIRE_RATE;
            let dir = (player_pos - self.pos).normalize_or_zero();
            return Some(EnemyProjectile {
                pos: self.pos,
                vel: dir * 8.0,
                lifetime: 120,
            });
        }

        // Peel off attack: dive at player
        if self.behavior_timer % 300 == 0 && rng.gen_range(0..3) == 0 {
            self.target_pos = Some(player_pos);
        }

        if let Some(target) = self.target_pos {
            let dir = (target - self.pos).normalize_or_zero();
            self.vel += dir * speed * 2.0 * dt * 60.0;
            self.vel = self.vel.clamp_length_max(speed * 2.0);
            self.pos += self.vel * dt * 60.0;

            // Reset target if close
            if (self.pos - target).length() < 20.0 {
                self.target_pos = None;
                self.vel = Vec2::ZERO;
            }
        }

        None
    }

    fn update_patrol(&mut self, dt: f32, player_pos: Vec2, _config: &Config, rng: &mut impl Rng) -> Option<EnemyProjectile> {
        // Patrol: Formation flight, break formation to attack
        let speed = enemy::PATROL_SPEED;

        // Fly in formation (horizontal line)
        let formation_y = 60.0;
        let formation_spacing = 40.0;
        let target_x = 160.0 + (self.formation_index as f32 - 2.0) * formation_spacing;

        // Move toward formation position
        let to_formation = Vec2::new(target_x, formation_y) - self.pos;
        if to_formation.length() > 10.0 {
            self.vel = to_formation.normalize_or_zero() * speed;
        } else {
            self.vel = Vec2::ZERO;
        }
        self.pos += self.vel * dt * 60.0;

        // Break formation to attack
        if self.behavior_timer % 400 == 0 && rng.gen_range(0..4) == 0 {
            self.target_pos = Some(player_pos);
        }

        if let Some(target) = self.target_pos {
            let dir = (target - self.pos).normalize_or_zero();
            self.vel += dir * speed * 1.5 * dt * 60.0;
            self.vel = self.vel.clamp_length_max(speed * 1.5);
            self.pos += self.vel * dt * 60.0;

            // Fire during attack
            if self.fire_timer == 0 && rng.gen_range(0..45) == 0 {
                self.fire_timer = 90;
                let fire_dir = (player_pos - self.pos).normalize_or_zero();
                return Some(EnemyProjectile {
                    pos: self.pos,
                    vel: fire_dir * 6.0,
                    lifetime: 120,
                });
            }

            // Return to formation
            if (self.pos - target).length() < 30.0 {
                self.target_pos = None;
            }
        }

        None
    }

    fn update_homing_mine(&mut self, dt: f32, player_pos: Vec2, _config: &Config) -> Option<EnemyProjectile> {
        // Homing mine: Proportional navigation toward player
        let speed = enemy::MINE_SPEED;
        let turn_rate = enemy::MINE_TURN_RATE;

        let to_player = player_pos - self.pos;
        let distance = to_player.length();

        if distance > 0.0 {
            let desired_vel = to_player.normalize() * speed;
            // Proportional navigation - steer toward predicted intercept
            let steer = (desired_vel - self.vel).normalize_or_zero() * turn_rate * dt * 60.0;
            self.vel += steer;
            self.vel = self.vel.clamp_length_max(speed);
        }

        self.pos += self.vel * dt * 60.0;
        None
    }

    fn update_surface_turret(&mut self, dt: f32, player_pos: Vec2, _config: &Config, rng: &mut impl Rng) -> Option<EnemyProjectile> {
        // Surface turret: Mounted on dreadnought, rotates to track player
        let _rotate_speed = enemy::TURRET_ROTATE_SPEED;

        // Find closest surface detail of type Turret to use as position reference
        // For now, turret stays at its spawn position and rotates

        let to_player = player_pos - self.pos;
        let _angle = to_player.y.atan2(to_player.x);

        // Fire at player when aligned
        if self.fire_timer == 0 && to_player.length() < 200.0 {
            if rng.gen_range(0..enemy::TURRET_FIRE_RATE) == 0 {
                self.fire_timer = enemy::TURRET_FIRE_RATE;
                let dir = to_player.normalize_or_zero();
                return Some(EnemyProjectile {
                    pos: self.pos,
                    vel: dir * 10.0,
                    lifetime: 90,
                });
            }
        }

        None
    }

    fn update_reactor_mine(&mut self, dt: f32, player_pos: Vec2, _config: &Config) -> Option<EnemyProjectile> {
        // Reactor mine: Faster homing, spawns in waves in shaft
        let speed = enemy::REACTOR_MINE_SPEED;
        let turn_rate = enemy::REACTOR_MINE_TURN_RATE;

        let to_player = player_pos - self.pos;
        let distance = to_player.length();

        if distance > 0.0 {
            let desired_vel = to_player.normalize() * speed;
            let steer = (desired_vel - self.vel).normalize_or_zero() * turn_rate * dt * 60.0;
            self.vel += steer;
            self.vel = self.vel.clamp_length_max(speed);
        }

        self.pos += self.vel * dt * 60.0;
        None
    }

    fn update_mastertron(&mut self, _dt: f32, _player_pos: Vec2, _config: &Config) -> Option<EnemyProjectile> {
        // Mastertron: Bonus ship, flies in pattern, can be docked with
        let speed = 2.0;

        // Fly in figure-8 pattern
        let t = self.behavior_timer as f32 * 0.02;
        self.pos.x = 160.0 + (t * 2.0).sin() * 100.0;
        self.pos.y = 100.0 + t.sin() * 50.0;

        None
    }

    /// Check collision with player
    pub fn collides_with_player(&self, player_pos: Vec2) -> bool {
        let radius = match self.enemy_type {
            EnemyType::Skimmer => 16.0,
            EnemyType::Patrol => 20.0,
            EnemyType::HomingMine => 12.0,
            EnemyType::SurfaceTurret => 16.0,
            EnemyType::ReactorMine => 12.0,
            EnemyType::Mastertron => 24.0,
        };
        (self.pos - player_pos).length() < radius
    }

    /// Check collision with projectile
    pub fn collides_with_projectile(&self, proj_pos: Vec2) -> bool {
        let radius = match self.enemy_type {
            EnemyType::Skimmer => 14.0,
            EnemyType::Patrol => 18.0,
            EnemyType::HomingMine => 10.0,
            EnemyType::SurfaceTurret => 14.0,
            EnemyType::ReactorMine => 10.0,
            EnemyType::Mastertron => 20.0,
        };
        (self.pos - proj_pos).length() < radius
    }

    pub fn take_damage(&mut self) -> bool {
        self.health = self.health.saturating_sub(1);
        self.health == 0
    }
}

/// Enemy projectile (different from player projectile)
#[derive(Debug, Clone)]
pub struct EnemyProjectile {
    pub pos: Vec2,
    pub vel: Vec2,
    pub lifetime: u32,
}

impl EnemyProjectile {
    pub fn update(&mut self, dt: f32) -> bool {
        self.pos += self.vel * dt;
        self.lifetime = self.lifetime.saturating_sub(1);
        self.lifetime > 0
    }
}

/// Game state data that persists across phases
#[derive(Debug)]
pub struct GameData {
    pub player: Player,
    pub projectiles: Vec<Projectile>,
    pub enemy_projectiles: Vec<EnemyProjectile>,
    pub enemies: Vec<Enemy>,
    pub score: u32,
    pub hi_score: u32,
    pub lives: u32,
    pub current_dreadnought: usize,
    pub screen_shake: f32,
    // Phase-specific data
    pub dreadnought_renderer: Option<DreadnoughtRenderer>,
    pub starfield: Option<Starfield>,
    pub surface_details: Vec<SurfaceDetail>,
    pub approach_timer: f32,
    pub enemy_spawn_timer: u32,
    pub reactor_mine_spawn_timer: u32,
    // Reactor phase data
    pub reactor_shaft: Option<ReactorShaft>,
    pub reactor_pods: Vec<ReactorPod>,
    pub reactor_pods_destroyed: u32,
    // Escape phase data
    pub escape_timer: f32,
    pub escape_debris: Vec<DebrisParticle>,
    pub dreadnought_exploding: bool,
    // Audio & effects
    pub audio_engine: AudioEngine,
    pub screen_effects: ScreenEffects,
    pub explosion_particles: Vec<ExplosionParticle>,
    // Current phase for HUD
    pub current_phase: GameState,
}

impl GameData {
    pub fn new(config: &Config) -> Self {
        let player = Player::new(config);
        Self {
            player,
            projectiles: Vec::new(),
            enemy_projectiles: Vec::new(),
            enemies: Vec::new(),
            score: 0,
            hi_score: Self::load_high_score(),
            lives: config.player_start_lives,
            current_dreadnought: 0,
            screen_shake: 0.0,
            dreadnought_renderer: None,
            starfield: None,
            surface_details: Vec::new(),
            approach_timer: 0.0,
            enemy_spawn_timer: 0,
            reactor_mine_spawn_timer: 0,
            reactor_shaft: None,
            reactor_pods: Vec::new(),
            reactor_pods_destroyed: 0,
            escape_timer: 0.0,
            escape_debris: Vec::new(),
            dreadnought_exploding: false,
            audio_engine: AudioEngine::new(),
            screen_effects: ScreenEffects::new(),
            explosion_particles: Vec::new(),
            current_phase: GameState::Loading,
        }
    }

    /// Initialize for a new dreadnought
    pub fn init_dreadnought(&mut self, config: &Config, index: usize) {
        let d = &config.dreadnoughts[index];

        // Create dreadnought renderer
        self.dreadnought_renderer = Some(DreadnoughtRenderer::new(
            d.geometry.clone(),
            d.palette.clone(),
        ));

        // Create starfield with dreadnought-specific seed
        self.starfield = Some(Starfield::new(index as u64 + 12345, 320.0, 200.0));

        // Create surface details
        self.surface_details.clear();
        for def in &d.surface_layout {
            self.surface_details.push(SurfaceDetail::from_def(def, &d.geometry, index));
        }

        // Clear enemies for new dreadnought
        self.enemies.clear();
        self.enemy_projectiles.clear();
        self.enemy_spawn_timer = 0;
        self.reactor_mine_spawn_timer = 0;

        // Reactor phase data (initialized when entering Reactor phase)
        self.reactor_shaft = None;
        self.reactor_pods.clear();
        self.reactor_pods_destroyed = 0;

        // Escape phase data
        self.escape_timer = 0.0;
        self.escape_debris.clear();
        self.dreadnought_exploding = false;

        // Reset effects
        self.explosion_particles.clear();
        self.screen_effects = ScreenEffects::new();

        self.approach_timer = 0.0;
        self.current_dreadnought = index;
    }

    /// Load high score from file
    fn load_high_score() -> u32 {
        if let Ok(content) = std::fs::read_to_string("urinium_highscore.txt") {
            content.trim().parse().unwrap_or(0)
        } else {
            0
        }
    }

    /// Save high score to file
    pub fn save_high_score(&self) {
        let _ = std::fs::write("urinium_highscore.txt", self.hi_score.to_string());
    }
}

impl GameState {
    pub fn new() -> Self {
        GameState::Loading
    }

    pub fn update(&mut self, dt: f32, resources: &mut Resources, config: &Config, input: &InputState, game_data: &mut GameData) {
        // Update current phase for HUD
        game_data.current_phase = *self;

        // Update screen effects
        game_data.screen_effects.update(dt);

        // Update explosion particles
        game_data.explosion_particles.retain_mut(|p| p.update(dt));

        // Store previous phase for transition detection
        let prev_phase = game_data.current_phase;

        // Update player
        game_data.player.update(input, config, dt);

        // Check for barrel roll trigger
        if game_data.player.just_barrel_rolled {
            game_data.player.just_barrel_rolled = false;
            game_data.audio_engine.play_sfx(crate::game::audio::SfxType::BarrelRoll);
        }

        // Update projectiles
        game_data.projectiles.retain_mut(|p| p.update(dt));

        // Update enemy projectiles
        game_data.enemy_projectiles.retain_mut(|p| p.update(dt));

        // Update enemies
        let mut rng = RngState::new();
        let player_pos = game_data.player.pos;
        for enemy in &mut game_data.enemies {
            if let Some(proj) = enemy.update(dt, player_pos, config, &mut rng) {
                game_data.enemy_projectiles.push(proj);
            }
        }

        // Remove dead enemies
        game_data.enemies.retain(|e| e.active && e.health > 0);

        // Fire
        let did_fire = input.fire && !input.pitch_up && !input.pitch_down && !input.roll_left && !input.roll_right;
        if did_fire {
            // Only fire if not doing a combo
            let new_projectiles = game_data.player.fire();
            game_data.projectiles.extend(new_projectiles);
            // Play fire SFX
            game_data.audio_engine.play_sfx(crate::game::audio::SfxType::Fire);
        }

        // Update starfield (parallax follows player movement)
        if let Some(starfield) = &mut game_data.starfield {
            starfield.update(dt, game_data.player.vel.x * 0.1, game_data.player.vel.y * 0.1);
        }

        let state_clone = *self;

        match state_clone {
            GameState::Loading => {
                if resources.is_loaded() {
                    *self = GameState::Title;
                }
            }
            GameState::Title => {
                if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                    *self = GameState::Approach { dreadnought_index: 0 };
                    game_data.init_dreadnought(config, 0);
                    game_data.audio_engine.play_sfx(crate::game::audio::SfxType::PhaseTransition);
                }
            }
            GameState::Approach { dreadnought_index } => {
                self.update_approach(dt, config, game_data, dreadnought_index);
            }
            GameState::Surface { dreadnought_index } => {
                self.update_surface(dt, config, game_data, dreadnought_index);
            }
            GameState::Reactor { dreadnought_index } => {
                self.update_reactor(dt, config, game_data, dreadnought_index);
            }
            GameState::Escape { dreadnought_index } => {
                self.update_escape(dt, config, game_data, dreadnought_index);
            }
            GameState::Bonus { dreadnought_index } => {
                // Bonus phase: Mastertron docking
                // Spawn Mastertron if not present
                if !game_data.enemies.iter().any(|e| e.enemy_type == EnemyType::Mastertron && e.active) {
                    game_data.enemies.push(Enemy::new(EnemyType::Mastertron, Vec2::new(160.0, 100.0), config));
                }

                // Check Mastertron docking
                if self.check_mastertron_dock(game_data) {
                    game_data.player.add_score(scoring::MASTERTRON_DOCK);
                    game_data.player.add_fuel(player::FUEL_MASTERTRON_REFILL);
                    game_data.player.screen_shake = 5.0;
                    game_data.audio_engine.play_sfx(crate::game::audio::SfxType::DockMastertron);

                    let next = dreadnought_index + 1;
                    if next >= config.dreadnoughts.len() {
                        *self = GameState::Victory;
                        game_data.save_high_score();
                    } else {
                        *self = GameState::Approach { dreadnought_index: next };
                        game_data.init_dreadnought(config, next);
                        game_data.audio_engine.play_sfx(crate::game::audio::SfxType::PhaseTransition);
                    }
                }
            }
            GameState::GameOver => {
                if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                    *self = GameState::Title;
                }
                // Save high score on game over
                game_data.save_high_score();
            }
            GameState::Victory => {
                if is_key_pressed(KeyCode::Space) || is_key_pressed(KeyCode::Enter) {
                    *self = GameState::Title;
                }
                // Save high score on victory
                game_data.save_high_score();
            }
        }

        // Check for phase transitions and play transition SFX
        if prev_phase != *self {
            // Don't play for Loading->Title or GameOver/Victory->Title (already handled)
            let is_loading_to_title = matches!(prev_phase, GameState::Loading) && matches!(self, GameState::Title);
            let is_gameover_to_title = matches!(prev_phase, GameState::GameOver) && matches!(self, GameState::Title);
            let is_victory_to_title = matches!(prev_phase, GameState::Victory) && matches!(self, GameState::Title);

            if !is_loading_to_title && !is_gameover_to_title && !is_victory_to_title {
                game_data.audio_engine.play_sfx(crate::game::audio::SfxType::PhaseTransition);
            }
        }

        // Sync screen shake
        game_data.screen_shake = game_data.player.screen_shake;
    }

    /// Approach phase: dreadnought flies toward camera, auto-transition when close
    fn update_approach(&mut self, dt: f32, config: &Config, game_data: &mut GameData, dreadnought_index: usize) {
        game_data.approach_timer += dt;

        // Spawn skimmers during approach
        game_data.enemy_spawn_timer += 1;
        if game_data.enemy_spawn_timer >= 120 { // Every 2 seconds at 60Hz
            game_data.enemy_spawn_timer = 0;
            // Spawn 1-2 skimmers at top of screen
            for i in 0..2 {
                let x = 40.0 + i as f32 * 240.0 + gen_range(-20.0, 20.0);
                game_data.enemies.push(Enemy::new(EnemyType::Skimmer, Vec2::new(x, -20.0), config));
            }
        }

        // Update dreadnought renderer (moves toward camera)
        if let Some(renderer) = &mut game_data.dreadnought_renderer {
            renderer.update(dt);

            // Auto-transition to Surface when dreadnought is close enough
            if renderer.is_at_surface() {
                *self = GameState::Surface { dreadnought_index };
                return;
            }
        }

        // Also allow manual skip with S key
        if is_key_pressed(KeyCode::S) {
            *self = GameState::Surface { dreadnought_index };
        }
    }

    /// Surface phase: destroy all surface details
    fn update_surface(&mut self, dt: f32, config: &Config, game_data: &mut GameData, dreadnought_index: usize) {
        // Update dreadnought renderer (slow rotation continues)
        if let Some(renderer) = &mut game_data.dreadnought_renderer {
            renderer.update(dt);
        }

        // Spawn enemies during surface phase
        game_data.enemy_spawn_timer += 1;
        if game_data.enemy_spawn_timer >= 180 { // Every 3 seconds
            game_data.enemy_spawn_timer = 0;
            // Spawn patrol formation
            for i in 0..4 {
                let mut patrol = Enemy::new(EnemyType::Patrol, Vec2::new(-40.0, 40.0 + i as f32 * 30.0), config);
                patrol.formation_index = i;
                game_data.enemies.push(patrol);
            }
        }

        // Spawn homing mines occasionally
        if gen_range(0, 300) == 0 {
            let x = gen_range(50.0, 270.0);
            game_data.enemies.push(Enemy::new(EnemyType::HomingMine, Vec2::new(x, -20.0), config));
        }

        // Update surface details - project to screen space for collision
        if let Some(renderer) = &game_data.dreadnought_renderer {
            self.project_surface_details(renderer, &mut game_data.surface_details);
        }

        // Check projectile collisions with surface details
        self.check_surface_collisions(game_data);

        // Check projectile collisions with enemies
        self.check_enemy_collisions(game_data);

        // Check enemy collisions with player
        self.check_player_enemy_collisions(game_data);

        // Check if all surface details destroyed
        let remaining = game_data.surface_details.iter().filter(|d| !d.destroyed).count();
        if remaining == 0 {
            *self = GameState::Reactor { dreadnought_index };
            return;
        }

        // Manual skip with R key
        if is_key_pressed(KeyCode::R) {
            *self = GameState::Reactor { dreadnought_index };
        }
    }

    /// Reactor phase: descending shaft, destroy reactor pods, avoid mines
    fn update_reactor(&mut self, dt: f32, config: &Config, game_data: &mut GameData, dreadnought_index: usize) {
        let d = &config.dreadnoughts[dreadnought_index];

        // Initialize reactor shaft and pods on first entry
        if game_data.reactor_shaft.is_none() {
            game_data.reactor_shaft = Some(ReactorShaft::new(config, dreadnought_index));
            // Create reactor pods at different depths around the shaft
            let pod_count = d.reactor_pods;
            for i in 0..pod_count {
                let depth = (i as f32 + 1.0) / (pod_count as f32 + 1.0) * 3000.0;
                // Distribute pods around the shaft
                let angle = (i as f32 * 2.5) % std::f32::consts::TAU; // Staggered angles
                game_data.reactor_pods.push(ReactorPod::new(depth, angle, i as usize));
            }
            game_data.reactor_pods_destroyed = 0;
        }

        // Update reactor shaft (descending camera)
        if let Some(shaft) = &mut game_data.reactor_shaft {
            shaft.update(dt);
        }

        // Update reactor pods
        if let Some(shaft) = &game_data.reactor_shaft {
            let shaft_radius = d.reactor_shaft_width / 2.0 * (1.0 - (shaft.depth / 3000.0) * 0.5);
            for pod in &mut game_data.reactor_pods {
                pod.update(dt, shaft.depth, shaft_radius);
            }
        }

        // Spawn reactor mines in waves (increasing frequency as you descend)
        game_data.reactor_mine_spawn_timer += 1;
        let base_spawn_rate = (1.0 / d.reactor_mine_spawn_rate * 60.0) as u32;
        // Spawn rate increases as shaft deepens
        let shaft_depth_factor = if let Some(shaft) = &game_data.reactor_shaft {
            1.0 + (shaft.depth / 3000.0) * 2.0 // Up to 3x rate at bottom
        } else { 1.0 };
        let spawn_rate = ((base_spawn_rate as f32 / shaft_depth_factor) as u32).max(15);

        if game_data.reactor_mine_spawn_timer >= spawn_rate {
            game_data.reactor_mine_spawn_timer = 0;
            // Spawn mines from top and bottom of screen, with varying X positions
            let mine_count = 2 + (game_data.reactor_shaft.as_ref().map(|s| (s.depth / 3000.0 * 2.0) as u32).unwrap_or(0));
            for i in 0..mine_count {
                let x = gen_range(60.0, 260.0);
                let y = if i % 2 == 0 { -20.0 } else { 220.0 };
                // Add some horizontal velocity toward center
                game_data.enemies.push(Enemy::new(EnemyType::ReactorMine, Vec2::new(x, y), config));
            }
        }

        // Update enemies (reactor mines)
        let mut rng = RngState::new();
        let player_pos = game_data.player.pos;
        for enemy in &mut game_data.enemies {
            if let Some(proj) = enemy.update(dt, player_pos, config, &mut rng) {
                game_data.enemy_projectiles.push(proj);
            }
        }
        game_data.enemies.retain(|e| e.active && e.health > 0);

        // Check projectile collisions with reactor pods
        self.check_reactor_pod_collisions(game_data);

        // Check enemy collisions with player
        self.check_player_enemy_collisions(game_data);

        // Check if all reactor pods destroyed
        let remaining = game_data.reactor_pods.iter().filter(|p| !p.destroyed).count();
        if remaining == 0 && game_data.reactor_pods_destroyed > 0 {
            *self = GameState::Escape { dreadnought_index };
            return;
        }

        // Manual skip with E key (for testing)
        if is_key_pressed(KeyCode::E) {
            *self = GameState::Escape { dreadnought_index };
        }
    }

    /// Check projectile collisions with reactor pods
    fn check_reactor_pod_collisions(&self, game_data: &mut GameData) {
        for proj in &game_data.projectiles {
            for pod in &mut game_data.reactor_pods {
                if pod.destroyed { continue; }

                let dx = proj.pos.x - pod.pos.x;
                let dy = proj.pos.y - pod.pos.y;
                let dist_sq = dx * dx + dy * dy;

                let radius = 16.0; // Pod collision radius
                if dist_sq < radius * radius {
                    if pod.take_damage() {
                        game_data.reactor_pods_destroyed += 1;
                        game_data.player.add_score(500); // Pod destruction bonus
                        game_data.player.screen_shake = 8.0;
                    } else {
                        game_data.player.add_score(20); // Hit points
                        game_data.player.screen_shake = 2.0;
                    }
                }
            }
        }
    }

    /// Escape phase: dreadnought retreats, debris explosion, auto-transition to Bonus
    fn update_escape(&mut self, dt: f32, config: &Config, game_data: &mut GameData, dreadnought_index: usize) {
        game_data.escape_timer += dt;

        // Helper to convert palette RGB to Color
        fn palette_to_color(rgb: [u8; 3]) -> Color {
            Color::new(rgb[0] as f32 / 255.0, rgb[1] as f32 / 255.0, rgb[2] as f32 / 255.0, 1.0)
        }

        if !game_data.dreadnought_exploding {
            game_data.dreadnought_exploding = true;
            game_data.player.screen_shake = 20.0;
            game_data.screen_effects.shake(20.0, 1.0);
            game_data.screen_effects.flash(WHITE, 0.2);
            game_data.audio_engine.play_sfx(crate::game::audio::SfxType::ExplosionLarge);

            // Spawn initial burst of toilet-themed debris
            if let Some(_renderer) = &game_data.dreadnought_renderer {
                let d = &config.dreadnoughts[dreadnought_index];

                // Porcelain shards
                for _ in 0..20 {
                    let angle = gen_range(0.0, std::f32::consts::TAU);
                    let dist = gen_range(0.0, 80.0);
                    let pos = Vec2::new(
                        160.0 + angle.cos() * dist,
                        100.0 + angle.sin() * dist,
                    );
                    game_data.escape_debris.push(DebrisParticle::new_typed(
                        pos,
                        palette_to_color(d.palette.hull_primary),
                        DebrisType::PorcelainShard
                    ));
                }

                // Gold trim pieces
                for _ in 0..10 {
                    let angle = gen_range(0.0, std::f32::consts::TAU);
                    let dist = gen_range(0.0, 80.0);
                    let pos = Vec2::new(
                        160.0 + angle.cos() * dist,
                        100.0 + angle.sin() * dist,
                    );
                    game_data.escape_debris.push(DebrisParticle::new_typed(
                        pos,
                        palette_to_color(d.palette.accent),
                        DebrisType::GoldTrim
                    ));
                }

                // Toilet paper confetti
                for _ in 0..30 {
                    let angle = gen_range(0.0, std::f32::consts::TAU);
                    let dist = gen_range(0.0, 100.0);
                    let pos = Vec2::new(
                        160.0 + angle.cos() * dist,
                        100.0 + angle.sin() * dist,
                    );
                    game_data.escape_debris.push(DebrisParticle::new_typed(
                        pos,
                        Color::new(0.95, 0.95, 0.9, 1.0),
                        DebrisType::TPConfetti
                    ));
                }

                // Flush swirl particles
                for _ in 0..15 {
                    let angle = gen_range(0.0, std::f32::consts::TAU);
                    let dist = gen_range(0.0, 60.0);
                    let pos = Vec2::new(
                        160.0 + angle.cos() * dist,
                        100.0 + angle.sin() * dist,
                    );
                    game_data.escape_debris.push(DebrisParticle::new_typed(
                        pos,
                        Color::new(0.4, 0.6, 0.9, 0.8),
                        DebrisType::FlushSwirl
                    ));
                }

                // Splash droplets
                for _ in 0..15 {
                    let angle = gen_range(0.0, std::f32::consts::TAU);
                    let dist = gen_range(0.0, 50.0);
                    let pos = Vec2::new(
                        160.0 + angle.cos() * dist,
                        100.0 + angle.sin() * dist,
                    );
                    game_data.escape_debris.push(DebrisParticle::new_typed(
                        pos,
                        Color::new(0.5, 0.7, 1.0, 0.9),
                        DebrisType::SplashDroplet
                    ));
                }
            }
        }

        // Update dreadnought renderer (move away from camera)
        if let Some(renderer) = &mut game_data.dreadnought_renderer {
            // Move away faster than approach
            renderer.position.z += 40.0 * dt * 60.0;
            renderer.rotation_y += 0.5 * dt; // Faster rotation
            renderer.scale *= 1.0 - dt * 0.3; // Shrink
            renderer.project_faces();

            // Spawn continuous debris from dreadnought
            if game_data.escape_timer < 3.0 && gen_range(0, 3) == 0 {
                let d = &config.dreadnoughts[dreadnought_index];
                let angle = gen_range(0.0, std::f32::consts::TAU);
                let dist = gen_range(0.0, renderer.scale * 60.0);
                let pos = Vec2::new(
                    160.0 + angle.cos() * dist,
                    100.0 + angle.sin() * dist,
                );

                let debris_type = match gen_range(0, 5) {
                    0 => DebrisType::PorcelainShard,
                    1 => DebrisType::TPConfetti,
                    2 => DebrisType::FlushSwirl,
                    3 => DebrisType::SplashDroplet,
                    _ => DebrisType::GoldTrim,
                };

                let color = match debris_type {
                    DebrisType::PorcelainShard => palette_to_color(d.palette.hull_primary),
                    DebrisType::GoldTrim => palette_to_color(d.palette.accent),
                    DebrisType::TPConfetti => Color::new(0.95, 0.95, 0.9, 1.0),
                    DebrisType::FlushSwirl => Color::new(0.4, 0.6, 0.9, 0.8),
                    DebrisType::SplashDroplet => Color::new(0.5, 0.7, 1.0, 0.9),
                };

                game_data.escape_debris.push(DebrisParticle::new_typed(pos, color, debris_type));
            }
        }

        // Update debris particles
        game_data.escape_debris.retain_mut(|p| p.update(dt));

        // Update starfield (parallax follows player movement)
        if let Some(starfield) = &mut game_data.starfield {
            starfield.update(dt, game_data.player.vel.x * 0.1, game_data.player.vel.y * 0.1);
        }

        // Spawn homing mines (clog mines) chasing player during escape
        game_data.enemy_spawn_timer += 1;
        if game_data.enemy_spawn_timer >= 60 { // Every second
            game_data.enemy_spawn_timer = 0;
            let x = gen_range(50.0, 270.0);
            let y = if gen_range(0, 2) == 0 { -20.0 } else { 220.0 };
            game_data.enemies.push(Enemy::new(EnemyType::HomingMine, Vec2::new(x, y), config));
        }

        // Update enemies
        let mut rng = RngState::new();
        let player_pos = game_data.player.pos;
        for enemy in &mut game_data.enemies {
            if let Some(proj) = enemy.update(dt, player_pos, config, &mut rng) {
                game_data.enemy_projectiles.push(proj);
            }
        }
        game_data.enemies.retain(|e| e.active && e.health > 0);

        // Check enemy collisions with player
        self.check_player_enemy_collisions(game_data);

        // Auto-transition to Bonus after 4 seconds
        if game_data.escape_timer >= 4.0 {
            *self = GameState::Bonus { dreadnought_index };
            return;
        }

        // Manual skip with B key
        if is_key_pressed(KeyCode::B) {
            *self = GameState::Bonus { dreadnought_index };
        }
    }

    /// Project surface detail world positions to screen space
    fn project_surface_details(&self, renderer: &DreadnoughtRenderer, details: &mut [SurfaceDetail]) {
        let cx = 160.0;
        let cy = 100.0;
        let fov = 256.0;

        for detail in details {
            if detail.destroyed { continue; }

            // Transform detail position same as dreadnought vertices
            let mut pos = detail.world_pos;
            pos = pos.scale(renderer.scale);
            pos = pos.rotate_y(renderer.rotation_y);
            pos = pos.translate(renderer.position.x, renderer.position.y, renderer.position.z);

            if pos.z > 1.0 {
                detail.screen_pos = (
                    pos.x * fov / pos.z + cx,
                    -pos.y * fov / pos.z + cy,
                );
            } else {
                detail.screen_pos = (-100.0, -100.0); // Off-screen
            }
        }
    }

    /// Check projectile collisions with surface details
    fn check_surface_collisions(&self, game_data: &mut GameData) {
        for proj in &game_data.projectiles {
            for detail in &mut game_data.surface_details {
                if detail.destroyed { continue; }

                let dx = proj.pos.x - detail.screen_pos.0;
                let dy = proj.pos.y - detail.screen_pos.1;
                let dist_sq = dx * dx + dy * dy;

                // Collision radius based on detail type
                let radius = match detail.detail_type {
                    crate::game::config::SurfaceDetailType::ToiletBrush => 14.0,
                    crate::game::config::SurfaceDetailType::Plunger => 16.0,
                    crate::game::config::SurfaceDetailType::AirFreshener => 12.0,
                    crate::game::config::SurfaceDetailType::ToiletPaperRoll => 12.0,
                    crate::game::config::SurfaceDetailType::RubberDuck => 14.0,
                    crate::game::config::SurfaceDetailType::ScrubberBot => 18.0,
                };

                if dist_sq < radius * radius {
                    detail.health = detail.health.saturating_sub(1);
                    game_data.player.add_score(10); // Hit points

                    if detail.health == 0 {
                        detail.destroyed = true;
                        game_data.player.add_score(detail.score_value);
                        game_data.player.screen_shake = 5.0;
                        game_data.screen_effects.shake(8.0, 0.3);
                        game_data.screen_effects.flash(YELLOW, 0.1);
                        game_data.audio_engine.play_sfx(crate::game::audio::SfxType::ExplosionSmall);
                        // Spawn explosion particles
                        let pos = Vec2::new(detail.screen_pos.0, detail.screen_pos.1);
                        game_data.explosion_particles.extend(spawn_explosion(pos, ExplosionType::Small));

                        // Air freshener gives fuel (replaces fuel pod)
                        if detail.detail_type == crate::game::config::SurfaceDetailType::AirFreshener {
                            game_data.player.add_fuel(player::FUEL_POD_REFILL);
                            game_data.audio_engine.play_sfx(crate::game::audio::SfxType::PickupFuel);
                        }
                        // Rubber duck gives bonus points
                        if detail.detail_type == crate::game::config::SurfaceDetailType::RubberDuck {
                            game_data.player.add_score(100);
                            game_data.audio_engine.play_sfx(crate::game::audio::SfxType::PickupBonus);
                        }
                    } else {
                        game_data.audio_engine.play_sfx(crate::game::audio::SfxType::Hit);
                    }
                }
            }
        }
    }

    /// Check projectile collisions with enemies
    fn check_enemy_collisions(&self, game_data: &mut GameData) {
        let mut projectiles_to_remove = Vec::new();

        for (proj_idx, proj) in game_data.projectiles.iter().enumerate() {
            for enemy in &mut game_data.enemies {
                if !enemy.active { continue; }
                if enemy.collides_with_projectile(proj.pos) {
                    let enemy_pos = enemy.pos;
                    let enemy_type = enemy.enemy_type;
                    if enemy.take_damage() {
                        enemy.active = false;
                        game_data.player.add_score(match enemy.enemy_type {
                            EnemyType::Skimmer => scoring::SKIMMER_KILL,
                            EnemyType::Patrol => scoring::PATROL_KILL,
                            EnemyType::HomingMine => 50,
                            EnemyType::SurfaceTurret => scoring::TURRET_KILL,
                            EnemyType::ReactorMine => scoring::REACTOR_MINE_KILL,
                            EnemyType::Mastertron => scoring::MASTERTRON_DOCK,
                        });
                        game_data.player.screen_shake = 3.0;
                        game_data.screen_effects.shake(5.0, 0.2);
                        game_data.screen_effects.flash(ORANGE, 0.08);
                        game_data.audio_engine.play_sfx(crate::game::audio::SfxType::ExplosionMedium);
                        // Spawn explosion particles
                        game_data.explosion_particles.extend(spawn_explosion(enemy_pos, ExplosionType::Medium));
                    } else {
                        game_data.audio_engine.play_sfx(crate::game::audio::SfxType::Hit);
                        game_data.screen_effects.flash(RED, 0.05);
                    }
                    projectiles_to_remove.push(proj_idx);
                    break;
                }
            }
        }

        // Remove projectiles that hit (in reverse order to maintain indices)
        for &idx in projectiles_to_remove.iter().rev() {
            if idx < game_data.projectiles.len() {
                game_data.projectiles.remove(idx);
            }
        }
    }

    /// Check enemy collisions with player
    fn check_player_enemy_collisions(&self, game_data: &mut GameData) {
        for enemy in &game_data.enemies {
            if !enemy.active { continue; }
            if enemy.collides_with_player(game_data.player.pos) {
                if game_data.player.take_damage() {
                    // Enemy also destroyed on collision
                    // (handled by enemy being marked inactive elsewhere)
                }
                game_data.player.screen_shake = 10.0;
                game_data.screen_effects.shake(15.0, 0.5);
                game_data.screen_effects.flash(RED, 0.2);
                game_data.audio_engine.play_sfx(crate::game::audio::SfxType::Hit);
            }
        }

        // Check enemy projectile collisions with player
        let mut proj_to_remove = Vec::new();
        for (idx, proj) in game_data.enemy_projectiles.iter().enumerate() {
            let dx = proj.pos.x - game_data.player.pos.x;
            let dy = proj.pos.y - game_data.player.pos.y;
            if dx * dx + dy * dy < 144.0 { // 12 pixel radius
                if game_data.player.take_damage() {
                    proj_to_remove.push(idx);
                }
                game_data.player.screen_shake = 8.0;
                game_data.screen_effects.shake(12.0, 0.4);
                game_data.screen_effects.flash(RED, 0.15);
                game_data.audio_engine.play_sfx(crate::game::audio::SfxType::Hit);
            }
        }
        for &idx in proj_to_remove.iter().rev() {
            if idx < game_data.enemy_projectiles.len() {
                game_data.enemy_projectiles.remove(idx);
            }
        }
    }

    /// Check Mastertron docking
    fn check_mastertron_dock(&self, game_data: &mut GameData) -> bool {
        for enemy in &game_data.enemies {
            if enemy.enemy_type == EnemyType::Mastertron && enemy.active {
                let dx = enemy.pos.x - game_data.player.pos.x;
                let dy = enemy.pos.y - game_data.player.pos.y;
                if dx * dx + dy * dy < 400.0 { // 20 pixel docking radius
                    return true;
                }
            }
        }
        false
    }

    pub fn draw(&self, resources: &Resources, config: &Config, game_data: &GameData) {
        // Apply screen shake from screen effects
        let shake_offset = game_data.screen_effects.get_shake_offset();

        // Draw starfield first (background)
        if let Some(starfield) = &game_data.starfield {
            starfield.draw();
        }

        // Draw dreadnought (if in approach/surface/reactor/escape/bonus)
        if let Some(renderer) = &game_data.dreadnought_renderer {
            renderer.draw(shake_offset);
        }

        // Draw raster-split HUD (emulated C64 style)
        crate::game::audio::draw_raster_hud(game_data, config, &game_data.screen_effects);

        match self {
            GameState::Loading => {
                draw_text("LOADING...", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 32.0, WHITE);
            }
            GameState::Title => {
                draw_text("URINIUM", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 48.0, YELLOW);
                draw_text("Press SPACE to start", 20.0 + shake_offset.x, 160.0 + shake_offset.y, 24.0, WHITE);
                draw_text("A toilet-themed C64 parody", 20.0 + shake_offset.x, 200.0 + shake_offset.y, 16.0, GRAY);
            }
            GameState::Approach { dreadnought_index } => {
                let d = &config.dreadnoughts[*dreadnought_index];
                draw_text(&format!("DREADNOUGHT {}: {}", dreadnought_index + 1, d.name), 20.0 + shake_offset.x, 50.0 + shake_offset.y, 24.0, YELLOW);
                draw_text("APPROACH PHASE", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 32.0, WHITE);
                let dist = game_data.dreadnought_renderer.as_ref().map(|r| r.distance()).unwrap_or(0.0);
                draw_text(&format!("Distance: {:.0}", dist), 20.0 + shake_offset.x, 150.0 + shake_offset.y, 20.0, GRAY);
                self.draw_player(resources, game_data, shake_offset);
            }
            GameState::Surface { dreadnought_index } => {
                let d = &config.dreadnoughts[*dreadnought_index];
                let remaining = game_data.surface_details.iter().filter(|d| !d.destroyed).count();
                draw_text(&format!("DREADNOUGHT {}: {}", dreadnought_index + 1, d.name), 20.0 + shake_offset.x, 50.0 + shake_offset.y, 24.0, YELLOW);
                draw_text("SURFACE ASSAULT", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 32.0, WHITE);
                draw_text(&format!("Destroy surface details: {}", remaining), 20.0 + shake_offset.x, 150.0 + shake_offset.y, 20.0, GRAY);
                self.draw_surface_details(game_data, shake_offset);
                self.draw_player(resources, game_data, shake_offset);
            }
            GameState::Reactor { dreadnought_index } => {
                let d = &config.dreadnoughts[*dreadnought_index];
                let remaining = game_data.reactor_pods.iter().filter(|p| !p.destroyed).count();
                draw_text(&format!("DREADNOUGHT {}: {}", dreadnought_index + 1, d.name), 20.0 + shake_offset.x, 50.0 + shake_offset.y, 24.0, YELLOW);
                draw_text("REACTOR CORE", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 32.0, WHITE);
                draw_text(&format!("Destroy reactor pods: {}", remaining), 20.0 + shake_offset.x, 150.0 + shake_offset.y, 20.0, GRAY);

                // Draw reactor shaft (wireframe tunnel)
                if let Some(shaft) = &game_data.reactor_shaft {
                    shaft.draw(shake_offset);
                }

                // Draw reactor pods
                for pod in &game_data.reactor_pods {
                    pod.draw(shake_offset);
                }

                self.draw_player(resources, game_data, shake_offset);
            }
            GameState::Escape { dreadnought_index } => {
                let d = &config.dreadnoughts[*dreadnought_index];
                draw_text(&format!("DREADNOUGHT {}: {}", dreadnought_index + 1, d.name), 20.0 + shake_offset.x, 50.0 + shake_offset.y, 24.0, YELLOW);
                draw_text("ESCAPE!", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 32.0, RED);
                draw_text(&format!("Time: {:.1}s", 4.0 - game_data.escape_timer.max(0.0)), 20.0 + shake_offset.x, 150.0 + shake_offset.y, 20.0, GRAY);

                // Draw debris particles
                for debris in &game_data.escape_debris {
                    debris.draw(shake_offset);
                }

                self.draw_player(resources, game_data, shake_offset);
            }
            GameState::Bonus { dreadnought_index: _ } => {
                draw_text("MASTERTRON BONUS", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 32.0, YELLOW);
                draw_text("Dock for 5000 pts + fuel", 20.0 + shake_offset.x, 150.0 + shake_offset.y, 20.0, GRAY);
                self.draw_player(resources, game_data, shake_offset);
            }
            GameState::GameOver => {
                draw_text("GAME OVER", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 48.0, RED);
                draw_text("Press SPACE to restart", 20.0 + shake_offset.x, 160.0 + shake_offset.y, 24.0, WHITE);
            }
            GameState::Victory => {
                draw_text("VICTORY!", 20.0 + shake_offset.x, 100.0 + shake_offset.y, 48.0, GREEN);
                draw_text("All 15 Dreadnoughts destroyed", 20.0 + shake_offset.x, 160.0 + shake_offset.y, 24.0, WHITE);
                draw_text("Press SPACE to play again", 20.0 + shake_offset.x, 200.0 + shake_offset.y, 20.0, GRAY);
            }
        }

        // Draw projectiles
        for proj in &game_data.projectiles {
            draw_circle(proj.pos.x + shake_offset.x, proj.pos.y + shake_offset.y, 3.0, YELLOW);
        }

        // Draw enemy projectiles
        for proj in &game_data.enemy_projectiles {
            draw_circle(proj.pos.x + shake_offset.x, proj.pos.y + shake_offset.y, 3.0, RED);
        }

        // Draw enemies
        for enemy in &game_data.enemies {
            if !enemy.active { continue; }
            self.draw_enemy(enemy, shake_offset);
        }

        // Draw explosion particles
        for particle in &game_data.explosion_particles {
            particle.draw(shake_offset);
        }
    }

    fn draw_enemy(&self, enemy: &Enemy, shake_offset: Vec2) {
        let x = enemy.pos.x + shake_offset.x;
        let y = enemy.pos.y + shake_offset.y;

        match enemy.enemy_type {
            EnemyType::Skimmer => {
                // Flying Plunger - wooden handle with rubber cup
                let handle_color = Color::new(0.6, 0.4, 0.2, 1.0); // Wood
                let cup_color = Color::new(0.15, 0.15, 0.15, 1.0); // Dark rubber
                // Handle (vertical)
                draw_rectangle(x - 2.0, y - 16.0, 4.0, 24.0, handle_color);
                // Rubber cup at bottom
                draw_circle(x, y + 4.0, 10.0, cup_color);
                draw_circle(x, y + 4.0, 6.0, Color::new(0.05, 0.05, 0.05, 1.0));
                draw_circle_lines(x, y + 4.0, 10.0, 1.0, Color::new(0.4, 0.4, 0.4, 1.0));
                // Little wings on handle
                draw_triangle(Vec2::new(x - 2.0, y - 4.0), Vec2::new(x - 10.0, y - 2.0), Vec2::new(x - 2.0, y + 4.0), handle_color);
                draw_triangle(Vec2::new(x + 2.0, y - 4.0), Vec2::new(x + 10.0, y - 2.0), Vec2::new(x + 2.0, y + 4.0), handle_color);
            }
            EnemyType::Patrol => {
                // Toilet Paper Drone - roll with propeller
                let roll_color = Color::new(0.95, 0.95, 0.9, 1.0); // Off-white
                let core_color = BROWN;
                let prop_color = Color::new(0.7, 0.7, 0.8, 1.0);
                // Main roll body
                draw_rectangle(x - 10.0, y - 10.0, 20.0, 20.0, roll_color);
                draw_rectangle(x - 4.0, y - 8.0, 8.0, 16.0, core_color);
                // Paper texture lines
                for i in 0..5 {
                    draw_line(x - 9.0, y - 8.0 + i as f32 * 4.0, x + 9.0, y - 8.0 + i as f32 * 4.0, 1.0, Color::new(0.8, 0.8, 0.7, 1.0));
                }
                // Propeller on top (spinning)
                let prop_angle = get_time() as f32 * 20.0;
                for i in 0..3 {
                    let a = prop_angle + i as f32 * std::f32::consts::TAU / 3.0;
                    draw_line(x, y - 10.0, x + a.cos() * 14.0, y - 10.0 + a.sin() * 8.0, 2.0, prop_color);
                }
                // Center hub
                draw_circle(x, y - 10.0, 3.0, DARKGRAY);
                // Small paper trail
                draw_line(x - 8.0, y + 10.0, x - 15.0, y + 15.0, 2.0, Color::new(0.8, 0.8, 0.7, 0.7));
            }
            EnemyType::HomingMine => {
                // Clog Mine - spiky dark sphere
                let mine_color = Color::new(0.2, 0.1, 0.05, 1.0); // Dark brown
                let spike_color = Color::new(0.4, 0.2, 0.1, 1.0);
                // Main body
                draw_circle(x, y, 12.0, mine_color);
                draw_circle(x, y, 8.0, Color::new(0.1, 0.05, 0.02, 1.0));
                // Spikes
                for i in 0..8 {
                    let angle = i as f32 * std::f32::consts::TAU / 8.0;
                    let inner = 10.0;
                    let outer = 18.0 + (enemy.behavior_timer as f32 * 0.5).sin() * 3.0;
                    draw_line(x + angle.cos() * inner, y + angle.sin() * inner,
                              x + angle.cos() * outer, y + angle.sin() * outer, 2.0, spike_color);
                }
                // Glowing warning light
                let pulse = ((get_time() as f32 * 8.0).sin() + 1.0) * 0.5;
                draw_circle(x, y, 4.0, Color::new(1.0, 0.2, 0.0, pulse));
            }
            EnemyType::SurfaceTurret => {
                // Scrubber Turret - automated cleaner
                let base_color = Color::new(0.4, 0.4, 0.5, 1.0);
                let barrel_color = Color::new(0.3, 0.3, 0.3, 1.0);
                let brush_color = Color::new(0.2, 0.2, 0.2, 1.0);
                // Base
                draw_rectangle(x - 12.0, y - 4.0, 24.0, 8.0, base_color);
                draw_rectangle(x - 10.0, y - 2.0, 20.0, 4.0, Color::new(0.3, 0.3, 0.4, 1.0));
                // Rotating brush barrel
                let brush_angle = get_time() as f32 * 5.0;
                for i in 0..4 {
                    let a = brush_angle + i as f32 * std::f32::consts::TAU / 4.0;
                    draw_line(x, y, x + a.cos() * 14.0, y + a.sin() * 14.0, 3.0, brush_color);
                }
                draw_circle(x, y, 5.0, Color::new(0.25, 0.25, 0.25, 1.0));
                // Sensor light
                let pulse = ((get_time() as f32 * 3.0).sin() + 1.0) * 0.5;
                draw_circle(x + 10.0, y - 2.0, 3.0, Color::new(1.0, pulse * 0.5, 0.0, 1.0));
            }
            EnemyType::ReactorMine => {
                // Drain Grate Mine - metallic grate with swirling center
                let grate_color = Color::new(0.5, 0.5, 0.55, 1.0);
                let center_color = Color::new(0.0, 0.3, 0.5, 1.0);
                // Grate frame
                draw_rectangle(x - 14.0, y - 14.0, 28.0, 28.0, grate_color);
                // Grate bars
                for i in 0..4 {
                    draw_line(x - 12.0, y - 10.0 + i as f32 * 6.0, x + 12.0, y - 10.0 + i as f32 * 6.0, 2.0, Color::new(0.3, 0.3, 0.35, 1.0));
                    draw_line(x - 10.0 + i as f32 * 6.0, y - 12.0, x - 10.0 + i as f32 * 6.0, y + 12.0, 2.0, Color::new(0.3, 0.3, 0.35, 1.0));
                }
                // Swirling center
                let swirl = get_time() as f32 * 3.0;
                for i in 0..3 {
                    let a = swirl + i as f32 * std::f32::consts::TAU / 3.0;
                    let r = 8.0 + (get_time() as f32 * 2.0).sin() * 2.0;
                    draw_circle(x + a.cos() * r * 0.3, y + a.sin() * r * 0.3, 3.0, Color::new(0.0, 0.5, 0.8, 0.8));
                }
                // Pulsing glow
                let pulse = ((get_time() as f32 * 4.0).sin() + 1.0) * 0.5;
                draw_circle(x, y, 10.0 * pulse, Color::new(0.0, 0.6, 1.0, 0.3 * pulse));
            }
            EnemyType::Mastertron => {
                // Golden Plunger Mastertron - shiny golden plunger
                let gold_color = Color::new(1.0, 0.85, 0.0, 1.0);
                let dark_gold = Color::new(0.8, 0.6, 0.0, 1.0);
                let handle_color = Color::new(0.5, 0.35, 0.15, 1.0);
                // Golden handle
                draw_rectangle(x - 4.0, y - 20.0, 8.0, 32.0, handle_color);
                draw_rectangle(x - 3.0, y - 18.0, 6.0, 28.0, Color::new(0.6, 0.4, 0.2, 1.0));
                // Golden cup
                draw_circle(x, y + 2.0, 14.0, gold_color);
                draw_circle(x, y + 2.0, 10.0, Color::new(1.0, 0.9, 0.3, 1.0));
                draw_circle(x, y + 2.0, 6.0, dark_gold);
                // Sparkle effect
                let sparkle = get_time() as f32 * 6.0;
                for i in 0..4 {
                    let a = sparkle + i as f32 * std::f32::consts::TAU / 4.0;
                    let r = 16.0 + (get_time() as f32 * 2.0).sin() * 4.0;
                    draw_circle(x + a.cos() * r, y + 2.0 + a.sin() * r, 2.0, Color::new(1.0, 1.0, 0.5, 0.8));
                }
                // Glowing aura
                draw_circle(x, y + 2.0, 24.0, Color::new(1.0, 0.9, 0.0, 0.15));
            }
        }

        // Health bar for multi-health enemies
        if enemy.max_health > 1 {
            let pct = enemy.health as f32 / enemy.max_health as f32;
            draw_rectangle(x - 16.0, y - 22.0, 32.0 * pct, 3.0, GREEN);
            draw_rectangle_lines(x - 16.0, y - 22.0, 32.0, 3.0, 1.0, WHITE);
        }
    }

    fn draw_surface_details(&self, game_data: &GameData, shake_offset: Vec2) {
        for detail in &game_data.surface_details {
            if detail.destroyed { continue; }

            let x = detail.screen_pos.0 + shake_offset.x;
            let y = detail.screen_pos.1 + shake_offset.y;

            match detail.detail_type {
                crate::game::config::SurfaceDetailType::ToiletBrush => {
                    // Toilet brush - handle with bristles
                    let brush_color = BROWN;
                    let handle_color = DARKGRAY;
                    // Handle
                    draw_rectangle(x - 2.0, y - 12.0, 4.0, 16.0, handle_color);
                    // Bristles (splayed)
                    for i in 0..5 {
                        let angle = -std::f32::consts::PI / 2.0 + (i as f32 - 2.0) * 0.3;
                        draw_line(x, y - 10.0, x + angle.cos() * 10.0, y - 10.0 + angle.sin() * 10.0, 2.0, brush_color);
                    }
                    // Bristle base
                    draw_circle(x, y - 10.0, 4.0, brush_color);
                }
                crate::game::config::SurfaceDetailType::Plunger => {
                    // Plunger - wooden handle + rubber cup
                    let handle_color = Color::new(0.6, 0.4, 0.2, 1.0); // Wood brown
                    let cup_color = Color::new(0.2, 0.2, 0.2, 1.0); // Dark rubber
                    // Handle
                    draw_rectangle(x - 2.0, y - 14.0, 4.0, 20.0, handle_color);
                    // Rubber cup
                    draw_circle(x, y - 6.0, 10.0, cup_color);
                    draw_circle(x, y - 6.0, 6.0, Color::new(0.1, 0.1, 0.1, 1.0));
                    // Cup rim highlight
                    draw_circle_lines(x, y - 6.0, 10.0, 1.0, Color::new(0.4, 0.4, 0.4, 1.0));
                }
                crate::game::config::SurfaceDetailType::AirFreshener => {
                    // Air freshener - spray can with tree shape
                    let can_color = Color::new(0.3, 0.7, 0.3, 1.0); // Green
                    let cap_color = Color::new(0.9, 0.9, 0.9, 1.0); // White
                    // Can body
                    draw_rectangle(x - 6.0, y - 10.0, 12.0, 18.0, can_color);
                    // Cap
                    draw_rectangle(x - 7.0, y - 14.0, 14.0, 4.0, cap_color);
                    // Spray nozzle
                    draw_rectangle(x - 1.0, y - 16.0, 2.0, 3.0, DARKGRAY);
                    // Tree decoration on can
                    draw_triangle(Vec2::new(x, y - 5.0), Vec2::new(x - 5.0, y + 2.0), Vec2::new(x + 5.0, y + 2.0), Color::new(0.0, 0.5, 0.0, 1.0));
                    draw_triangle(Vec2::new(x, y - 1.0), Vec2::new(x - 4.0, y + 5.0), Vec2::new(x + 4.0, y + 5.0), Color::new(0.0, 0.4, 0.0, 1.0));
                    draw_rectangle(x - 1.0, y + 5.0, 2.0, 3.0, BROWN);
                }
                crate::game::config::SurfaceDetailType::ToiletPaperRoll => {
                    // Toilet paper roll - cylinder with paper
                    let roll_color = Color::new(0.95, 0.95, 0.9, 1.0); // Off-white
                    let core_color = BROWN;
                    // Roll body
                    draw_rectangle(x - 8.0, y - 8.0, 16.0, 16.0, roll_color);
                    // Inner core (darker)
                    draw_rectangle(x - 3.0, y - 6.0, 6.0, 12.0, core_color);
                    // Paper sheets (lines)
                    for i in 0..4 {
                        draw_line(x - 7.0, y - 6.0 + i as f32 * 4.0, x + 7.0, y - 6.0 + i as f32 * 4.0, 1.0, Color::new(0.8, 0.8, 0.7, 1.0));
                    }
                    // Paper hanging down (torn)
                    draw_rectangle(x - 6.0, y + 8.0, 12.0, 10.0, roll_color);
                    draw_line(x - 6.0, y + 18.0, x + 6.0, y + 18.0, 2.0, Color::new(0.7, 0.7, 0.6, 1.0));
                }
                crate::game::config::SurfaceDetailType::RubberDuck => {
                    // Rubber duck - classic bath toy
                    let duck_color = Color::new(1.0, 0.9, 0.0, 1.0); // Bright yellow
                    let beak_color = Color::new(1.0, 0.6, 0.0, 1.0); // Orange
                    // Body
                    draw_circle(x, y + 4.0, 12.0, duck_color);
                    // Head
                    draw_circle(x + 10.0, y - 6.0, 10.0, duck_color);
                    // Beak
                    draw_triangle(Vec2::new(x + 18.0, y - 6.0), Vec2::new(x + 14.0, y - 9.0), Vec2::new(x + 14.0, y - 3.0), beak_color);
                    // Eye
                    draw_circle(x + 13.0, y - 9.0, 2.0, BLACK);
                    // Wing detail
                    draw_line(x - 2.0, y + 2.0, x + 6.0, y - 2.0, 2.0, Color::new(0.9, 0.8, 0.0, 1.0));
                }
                crate::game::config::SurfaceDetailType::ScrubberBot => {
                    // Scrubber bot - robotic cleaner
                    let body_color = Color::new(0.5, 0.5, 0.6, 1.0); // Metallic blue-gray
                    let brush_color = Color::new(0.3, 0.3, 0.3, 1.0); // Dark brush
                    let light_color = Color::new(0.0, 1.0, 1.0, 1.0); // Cyan light
                    // Body (rounded rectangle)
                    draw_rectangle(x - 10.0, y - 8.0, 20.0, 16.0, body_color);
                    draw_rectangle(x - 8.0, y - 6.0, 16.0, 12.0, Color::new(0.4, 0.4, 0.5, 1.0));
                    // Brushes (rotating)
                    let brush_angle = (get_time() as f32 * 10.0).sin() * std::f32::consts::TAU;
                    for i in 0..3 {
                        let a = brush_angle + i as f32 * std::f32::consts::TAU / 3.0;
                        draw_line(x, y, x + a.cos() * 14.0, y + a.sin() * 14.0, 3.0, brush_color);
                    }
                    // Center hub
                    draw_circle(x, y, 5.0, Color::new(0.3, 0.3, 0.4, 1.0));
                    // Status light
                    let pulse = ((get_time() as f32 * 5.0).sin() + 1.0) * 0.5;
                    draw_circle(x + 12.0, y - 10.0, 3.0, Color::new(0.0, pulse, pulse, 1.0));
                }
            }

            // Health bar for multi-hit details
            if detail.max_health > 1 {
                let pct = detail.health as f32 / detail.max_health as f32;
                draw_rectangle(x - 10.0, y + 15.0, 20.0 * pct, 2.0, GREEN);
                draw_rectangle_lines(x - 10.0, y + 15.0, 20.0, 2.0, 1.0, WHITE);
            }
        }
    }

    fn draw_hud(&self, game_data: &GameData, _config: &Config, shake_offset: Vec2) {
        // Top HUD (raster-split style)
        draw_text(&format!("SCORE: {:06}", game_data.player.score), 10.0 + shake_offset.x, 16.0 + shake_offset.y, 14.0, WHITE);
        draw_text(&format!("HI-SCORE: {:06}", game_data.player.hi_score), 120.0 + shake_offset.x, 16.0 + shake_offset.y, 14.0, YELLOW);

        // Lives
        for i in 0..game_data.player.lives {
            draw_triangle(
                Vec2::new(250.0 + i as f32 * 12.0 + shake_offset.x, 20.0 + shake_offset.y),
                Vec2::new(256.0 + i as f32 * 12.0 + shake_offset.x, 12.0 + shake_offset.y),
                Vec2::new(262.0 + i as f32 * 12.0 + shake_offset.x, 20.0 + shake_offset.y),
                WHITE
            );
        }

        // Fuel bar
        let fuel_pct = game_data.player.fuel / player::MAX_FUEL;
        draw_rectangle(200.0 + shake_offset.x, 10.0 + shake_offset.y, 100.0 * fuel_pct, 8.0, if fuel_pct > 0.25 { GREEN } else { RED });
        draw_rectangle_lines(200.0 + shake_offset.x, 10.0 + shake_offset.y, 100.0, 8.0, 1.0, WHITE);
        draw_text("FUEL", 200.0 + shake_offset.x, 8.0 + shake_offset.y, 10.0, GRAY);

        // Dreadnought indicator
        draw_text(&format!("DREAD: {}", game_data.current_dreadnought + 1), 10.0 + shake_offset.x, 190.0 + shake_offset.y, 14.0, WHITE);
    }

    fn draw_player(&self, resources: &Resources, game_data: &GameData, shake_offset: Vec2) {
        let player = &game_data.player;

        // Flash if invincible
        let color = if player.invincible && (player.invincible_timer / 4) % 2 == 0 {
            Color::new(1.0, 1.0, 1.0, 0.5)
        } else {
            WHITE
        };

        if let Some(sprite) = &resources.player_sprite {
            // Draw with rotation for roll
            draw_texture_ex(
                sprite,
                player.pos.x - 16.0 + shake_offset.x,
                player.pos.y - 16.0 + shake_offset.y,
                color,
                DrawTextureParams {
                    rotation: player.roll,
                    ..Default::default()
                }
            );
        } else {
            // Fallback: draw plunger ship
            let center = player.pos + shake_offset;
            let forward = Vec2::new(player.pitch.sin(), -player.pitch.cos());
            let right = Vec2::new(player.roll.cos(), player.roll.sin());

            // Plunger handle (wooden)
            let handle_color = Color::new(0.6, 0.4, 0.2, 1.0);
            let cup_color = Color::new(0.15, 0.15, 0.15, 1.0);

            // Handle extends backward from center
            let handle_length = 20.0;
            let handle_start = center + forward * 8.0;
            let handle_end = handle_start - forward * handle_length;

            // Draw handle as thick line
            draw_line(handle_start.x, handle_start.y, handle_end.x, handle_end.y, 6.0, handle_color);

            // Rubber cup at front (direction of travel)
            let cup_center = center + forward * 12.0;
            draw_circle(cup_center.x, cup_center.y, 14.0, cup_color);
            draw_circle(cup_center.x, cup_center.y, 9.0, Color::new(0.05, 0.05, 0.05, 1.0));
            draw_circle_lines(cup_center.x, cup_center.y, 14.0, 1.5, Color::new(0.4, 0.4, 0.4, 1.0));

            // Winglets on handle (stabilizers)
            let wing_pos = handle_start - forward * 6.0;
            draw_triangle(
                wing_pos - right * 4.0 - forward * 2.0,
                wing_pos - right * 12.0 + forward * 2.0,
                wing_pos - right * 4.0 + forward * 6.0,
                handle_color
            );
            draw_triangle(
                wing_pos + right * 4.0 - forward * 2.0,
                wing_pos + right * 12.0 + forward * 2.0,
                wing_pos + right * 4.0 + forward * 6.0,
                handle_color
            );

            // Engine glow / afterburner
            if player.afterburner {
                let flame_pos = handle_end - forward * 4.0;
                for i in 0..3 {
                    let flicker = gen_range(-3.0, 3.0);
                    let size = 8.0 + flicker;
                    draw_triangle(
                        flame_pos - right * 3.0,
                        flame_pos - forward * size - right * 1.0,
                        flame_pos - forward * size + right * 1.0,
                        Color::new(1.0, gen_range(0.3, 0.8), 0.0, 1.0)
                    );
                }
            } else if player.retro {
                // Retro thrust - blue flames at front
                let flame_pos = cup_center + forward * 16.0;
                for i in 0..2 {
                    draw_triangle(
                        flame_pos + right * 3.0,
                        flame_pos + forward * 10.0 + right * 1.0,
                        flame_pos + forward * 10.0 - right * 1.0,
                        Color::new(0.0, 0.5, 1.0, 0.8)
                    );
                }
            }

            // Barrel roll visual effect
            if player.barrel_rolling {
                let roll_progress = 1.0 - (player.barrel_roll_timer as f32 / player::BARREL_ROLL_FRAMES as f32);
                let roll_angle = roll_progress * std::f32::consts::TAU * 2.0;
                for i in 0..4 {
                    let a = roll_angle + i as f32 * std::f32::consts::TAU / 4.0;
                    let r = 20.0 * (1.0 - roll_progress);
                    draw_circle_lines(center.x + a.cos() * r, center.y + a.sin() * r, 4.0, 2.0, Color::new(1.0, 1.0, 1.0, 0.5 * (1.0 - roll_progress)));
                }
            }
        }
    }
}