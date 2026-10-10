//! Input handling - keyboard, gamepad, virtual joystick

use macroquad::prelude::*;

#[derive(Debug, Clone, Copy, Default)]
pub struct InputState {
    /// Pitch up (climb)
    pub pitch_up: bool,
    /// Pitch down (dive)
    pub pitch_down: bool,
    /// Roll left
    pub roll_left: bool,
    /// Roll right
    pub roll_right: bool,
    /// Fire button
    pub fire: bool,
    /// Afterburner (fire + up)
    pub afterburner: bool,
    /// Retro rockets (fire + down)
    pub retro: bool,
    /// Barrel roll left (fire + left)
    pub barrel_roll_left: bool,
    /// Barrel roll right (fire + right)
    pub barrel_roll_right: bool,
    /// Pause/menu
    pub pause: bool,
}

impl InputState {
    pub fn new() -> Self {
        Self::default()
    }

    /// Update from keyboard/gamepad
    pub fn update(&mut self) {
        // Reset
        *self = Self::default();

        // Keyboard mapping (C64 joystick layout)
        // Arrow keys = joystick directions
        // Space/Left Ctrl = fire

        self.pitch_up = is_key_down(KeyCode::Up) || is_key_down(KeyCode::W);
        self.pitch_down = is_key_down(KeyCode::Down) || is_key_down(KeyCode::S);
        self.roll_left = is_key_down(KeyCode::Left) || is_key_down(KeyCode::A);
        self.roll_right = is_key_down(KeyCode::Right) || is_key_down(KeyCode::D);
        self.fire = is_key_down(KeyCode::Space) || is_key_down(KeyCode::LeftControl);

        // Fire combinations
        if self.fire {
            if self.pitch_up {
                self.afterburner = true;
            }
            if self.pitch_down {
                self.retro = true;
            }
            if self.roll_left {
                self.barrel_roll_left = true;
            }
            if self.roll_right {
                self.barrel_roll_right = true;
            }
        }

        self.pause = is_key_pressed(KeyCode::Escape) || is_key_pressed(KeyCode::P);

        // Gamepad support (future)
        // self.update_gamepad();
    }

    /// Get roll input as -1.0 to 1.0
    pub fn roll_axis(&self) -> f32 {
        let mut v = 0.0;
        if self.roll_left { v -= 1.0; }
        if self.roll_right { v += 1.0; }
        v
    }

    /// Get pitch input as -1.0 to 1.0
    pub fn pitch_axis(&self) -> f32 {
        let mut v = 0.0;
        if self.pitch_up { v -= 1.0; } // Up = negative pitch (climb)
        if self.pitch_down { v += 1.0; } // Down = positive pitch (dive)
        v
    }

    /// Check if any movement input
    pub fn has_movement(&self) -> bool {
        self.pitch_up || self.pitch_down || self.roll_left || self.roll_right
    }

    /// Check if any fire combo active
    pub fn has_fire_combo(&self) -> bool {
        self.afterburner || self.retro || self.barrel_roll_left || self.barrel_roll_right
    }
}

/// Virtual joystick for touch/mobile (future)
#[derive(Debug, Clone, Copy)]
pub struct VirtualJoystick {
    pub active: bool,
    pub center: Vec2,
    pub current: Vec2,
    pub radius: f32,
    pub deadzone: f32,
}

impl VirtualJoystick {
    pub fn new() -> Self {
        Self {
            active: false,
            center: Vec2::ZERO,
            current: Vec2::ZERO,
            radius: 80.0,
            deadzone: 0.15,
        }
    }

    pub fn update_touch(&mut self, touch_pos: Option<Vec2>) {
        if let Some(pos) = touch_pos {
            if !self.active {
                self.active = true;
                self.center = pos;
                self.current = pos;
            } else {
                self.current = pos;
            }
        } else {
            self.active = false;
        }
    }

    pub fn get_axis(&self) -> (f32, f32) {
        if !self.active {
            return (0.0, 0.0);
        }

        let delta = self.current - self.center;
        let dist = delta.length();

        if dist < self.deadzone * self.radius {
            return (0.0, 0.0);
        }

        let clamped = delta.clamp_length_max(self.radius);
        (clamped.x / self.radius, clamped.y / self.radius)
    }

    pub fn draw(&self) {
        if !self.active { return; }

        // Base ring
        draw_circle_lines(self.center.x, self.center.y, self.radius, 2.0, Color::new(1.0, 1.0, 1.0, 0.5));
        // Stick
        draw_circle(self.current.x, self.current.y, self.radius * 0.4, Color::new(1.0, 1.0, 1.0, 0.8));
    }
}