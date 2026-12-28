//! Urinium - A faithful Uridium (C64, 1986) remake
//!
//! Core game module. The scrolling gameplay lives in [`scroll`], the SID-style
//! synth in [`audio`], the pictures in [`art`], and the per-dreadnought colour schemes in
//! [`theme`].

pub mod art;
pub mod audio;
#[cfg(not(target_arch = "wasm32"))]
pub mod audio_output;
pub mod rng;
pub mod scroll;
pub mod theme;
