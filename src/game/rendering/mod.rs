//! Rendering module - wireframe, sprites, starfield

pub mod wireframe;
pub mod starfield;

pub use wireframe::{DreadnoughtRenderer, create_dreadnought_geometry};
pub use starfield::Starfield;