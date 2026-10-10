//! Parallax starfield background

use macroquad::prelude::*;
use crate::game::rng::{Rng, RngState};

/// Single star with layer (parallax depth)
#[derive(Debug, Clone, Copy)]
pub struct Star {
    pub x: f32,
    pub y: f32,
    pub layer: u8,      // 0 = far (slow), 1 = mid, 2 = near (fast)
    pub brightness: f32, // 0.3 - 1.0
    pub size: f32,       // 1.0 - 3.0
}

/// Multi-layer parallax starfield
#[derive(Debug, Clone)]
pub struct Starfield {
    stars: Vec<Star>,
    /// Scroll offset for each layer
    scroll_x: [f32; 3],
    scroll_y: [f32; 3],
    /// Screen dimensions
    width: f32,
    height: f32,
}

impl Starfield {
    /// Create new starfield with deterministic seed
    pub fn new(seed: u64, width: f32, height: f32) -> Self {
        let mut rng = RngState::seed_from_u64(seed);
        let mut stars = Vec::with_capacity(300);

        // Layer 0: Far stars (many, small, dim, slow)
        for _ in 0..120 {
            stars.push(Star {
                x: rng.gen_range(0.0..width),
                y: rng.gen_range(0.0..height),
                layer: 0,
                brightness: rng.gen_range(0.3..0.6),
                size: 1.0,
            });
        }

        // Layer 1: Mid stars (medium)
        for _ in 0..100 {
            stars.push(Star {
                x: rng.gen_range(0.0..width),
                y: rng.gen_range(0.0..height),
                layer: 1,
                brightness: rng.gen_range(0.5..0.8),
                size: rng.gen_range(1.0..2.0),
            });
        }

        // Layer 2: Near stars (few, bright, large, fast)
        for _ in 0..60 {
            stars.push(Star {
                x: rng.gen_range(0.0..width),
                y: rng.gen_range(0.0..height),
                layer: 2,
                brightness: rng.gen_range(0.7..1.0),
                size: rng.gen_range(1.5..3.0),
            });
        }

        Self {
            stars,
            scroll_x: [0.0; 3],
            scroll_y: [0.0; 3],
            width,
            height,
        }
    }

    /// Update starfield scroll (call each frame)
    pub fn update(&mut self, dt: f32, camera_vel_x: f32, camera_vel_y: f32) {
        // Parallax speeds per layer (pixels per second)
        let speeds = [15.0, 40.0, 100.0];

        for layer in 0..3 {
            self.scroll_x[layer] += camera_vel_x * speeds[layer] * dt;
            self.scroll_y[layer] += camera_vel_y * speeds[layer] * dt;

            // Wrap scroll
            self.scroll_x[layer] %= self.width;
            self.scroll_y[layer] %= self.height;
        }
    }

    /// Draw starfield
    pub fn draw(&self) {
        for star in &self.stars {
            let layer = star.layer as usize;
            let sx = (star.x + self.scroll_x[layer]) % self.width;
            let sy = (star.y + self.scroll_y[layer]) % self.height;

            let wrapped_x = if sx < 0.0 { sx + self.width } else { sx };
            let wrapped_y = if sy < 0.0 { sy + self.height } else { sy };

            let color = Color::new(
                star.brightness,
                star.brightness,
                star.brightness * 0.9, // Slight blue tint
                1.0,
            );

            draw_circle(wrapped_x, wrapped_y, star.size, color);
        }
    }

    /// Reset to new seed (for new dreadnought)
    pub fn reseed(&mut self, seed: u64) {
        let mut rng = RngState::seed_from_u64(seed);
        for star in &mut self.stars {
            star.x = rng.gen_range(0.0..self.width);
            star.y = rng.gen_range(0.0..self.height);
            star.brightness = match star.layer {
                0 => rng.gen_range(0.3..0.6),
                1 => rng.gen_range(0.5..0.8),
                _ => rng.gen_range(0.7..1.0),
            };
        }
        self.scroll_x = [0.0; 3];
        self.scroll_y = [0.0; 3];
    }
}