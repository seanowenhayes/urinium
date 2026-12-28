//! Urinium - a remake of Uridium (C64, 1986)
//!
//! The game itself is in [`scroll`], and [`scene`] draws it. [`levels`] lays out the fifteen
//! dreadnoughts and [`hull`] paints them; [`models`] holds the ships and fittings as solids,
//! which [`sdf`] turns into sprites. [`gfx`] owns the textures and shaders. [`songs`] is the
//! music, played by [`audio`] on the instruments in [`synth`].

pub mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio_output;
pub mod font;
pub mod gfx;
pub mod hull;
pub mod levels;
pub mod models;
pub mod particles;
pub mod rng;
pub mod scene;
pub mod scroll;
pub mod sdf;
pub mod songs;
pub mod synth;
pub mod theme;
