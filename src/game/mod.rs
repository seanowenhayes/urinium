//! Urinium - A faithful Uridium (C64, 1986) remake
//!
//! Core game module with state management, fixed-timestep loop, and rendering

pub mod state;
pub mod config;
pub mod resources;
pub mod input;
pub mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio_output;
pub mod rendering;
pub mod rng;
pub mod scroll;

use macroquad::prelude::*;
use crate::game::config::*;
use crate::game::state::{GameState, GameData};
use crate::game::resources::Resources;
use crate::game::input::InputState;
#[cfg(not(target_arch = "wasm32"))]
use crate::game::audio_output::AudioOutput;
use crate::game::audio::AudioEngine;
use std::sync::{Arc, Mutex};

pub struct Game {
    state: GameState,
    game_data: GameData,
    resources: Resources,
    input: InputState,
    accumulator: f32,
    last_time: f64,
    #[cfg(not(target_arch = "wasm32"))]
    audio_output: Option<AudioOutput>,
    audio_engine: Arc<Mutex<AudioEngine>>,
}

impl Game {
    pub async fn new() -> Self {
        let resources = Resources::load().await;
        let state = GameState::new();
        let game_data = GameData::new(&Config::default());
        let input = InputState::new();

        // Create shared audio engine
        let audio_engine = Arc::new(Mutex::new(AudioEngine::new()));

        // Initialize native audio output (may fail on some platforms).
        // On the web the game currently runs without sample output.
        #[cfg(not(target_arch = "wasm32"))]
        let audio_output = match AudioOutput::new(Arc::clone(&audio_engine)) {
            Ok(out) => Some(out),
            Err(e) => {
                eprintln!("Failed to initialize audio output: {}", e);
                None
            }
        };

        Self {
            state,
            game_data,
            resources,
            input,
            accumulator: 0.0,
            last_time: get_time(),
            #[cfg(not(target_arch = "wasm32"))]
            audio_output,
            audio_engine,
        }
    }

    /// Run the main game loop
    pub async fn run(&mut self) {
        loop {
            // Calculate frame time
            let current_time = get_time();
            let frame_time = (current_time - self.last_time) as f32;
            self.last_time = current_time;

            // Clamp frame time to prevent spiral of death
            let frame_time = frame_time.min(MAX_FRAME_TIME);

            // Fixed timestep accumulation
            self.accumulator += frame_time;

            // Update input
            self.input.update();

            // Process fixed timestep updates
            while self.accumulator >= FIXED_DT {
                self.fixed_update(FIXED_DT);
                self.accumulator -= FIXED_DT;
            }

            // Update audio engine (for music sequencing, SFX queue)
            #[cfg(not(target_arch = "wasm32"))]
            if let Some(audio_out) = &self.audio_output {
                audio_out.update_engine(FIXED_DT, &self.state, &Config::default());
            } else if let Ok(mut eng) = self.audio_engine.lock() {
                crate::game::audio::update_audio(&mut eng, FIXED_DT, &self.state, &Config::default());
            }

            #[cfg(target_arch = "wasm32")]
            if let Ok(mut eng) = self.audio_engine.lock() {
                crate::game::audio::update_audio(&mut eng, FIXED_DT, &self.state, &Config::default());
            }

            // Interpolation factor for smooth rendering
            let alpha = self.accumulator / FIXED_DT;

            // Render with interpolation
            self.render(alpha);

            // Present frame
            next_frame().await;
        }
    }

    /// Fixed timestep update (deterministic physics)
    fn fixed_update(&mut self, dt: f32) {
        // Update game state
        self.state.update(dt, &mut self.resources, &Config::default(), &self.input, &mut self.game_data);
    }

    /// Render with interpolation
    fn render(&self, _alpha: f32) {
        // Clear with background
        clear_background(BLACK);

        // The game is authored in a 320x200 (C64) space; scale it to fill the
        // window. The camera matrix is used directly as the projection, and a
        // positive Y zoom combined with macroquad's screen Y-flip keeps (0,0)
        // at the top-left.
        let camera = Camera2D {
            target: vec2(BASE_WIDTH / 2.0, BASE_HEIGHT / 2.0),
            zoom: vec2(2.0 / BASE_WIDTH, 2.0 / BASE_HEIGHT),
            ..Default::default()
        };
        set_camera(&camera);

        // Draw current state
        self.state.draw(&self.resources, &Config::default(), &self.game_data);

        set_default_camera();
    }
}

// Re-export commonly used types
pub use config::{FIXED_DT, MAX_FRAME_TIME};