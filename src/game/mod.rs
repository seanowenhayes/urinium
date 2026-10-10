//! Urinium - A faithful Uridium (C64, 1986) remake
//!
//! Core game module. The scrolling gameplay lives in [`scroll`], the SID-style
//! synth in [`audio`], and the per-dreadnought colour schemes in [`theme`].

pub mod rng;
pub mod theme;
pub mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio_output;
pub mod scroll;
