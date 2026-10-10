//! Tiny deterministic RNG used instead of the `rand` crate.
//!
//! The `rand` crate needs `getrandom`, which on `wasm32-unknown-unknown` pulls in
//! `wasm-bindgen`. The standard macroquad web loader (`mq_js_bundle.js`) does not
//! provide wasm-bindgen imports, so the web build must stay free of it.
//!
//! This module mirrors the small slice of the `rand::Rng` API the game uses
//! (`gen_range` over `Range<i32>`, `Range<u32>`, `Range<usize>` and `Range<f32>`),
//! implemented with a fast xorshift64* generator.

use std::ops::Range;
use std::sync::atomic::{AtomicU64, Ordering};

static SEED_COUNTER: AtomicU64 = AtomicU64::new(0);

/// A seedable pseudo-random number generator.
#[derive(Debug, Clone)]
pub struct RngState {
    state: u64,
}

impl RngState {
    /// Create a new generator seeded from the current time and a counter.
    pub fn new() -> Self {
        let time = (macroquad::time::get_time() * 1_000_000.0) as u64;
        let counter = SEED_COUNTER.fetch_add(1, Ordering::Relaxed);
        Self::seed_from_u64(time ^ counter.wrapping_mul(0x9E37_79B9_7F4A_7C15))
    }

    /// Create a generator from a fixed seed (deterministic).
    pub fn seed_from_u64(seed: u64) -> Self {
        // Any non-zero state works for xorshift64*; scramble the seed first.
        let s = seed
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        Self { state: s | 1 }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Uniform float in `[0, 1)` with 24 bits of precision.
    #[inline]
    fn next_f32(&mut self) -> f32 {
        ((self.next_u64() >> 40) as u32) as f32 / (1u32 << 24) as f32
    }

    /// Uniform integer in `[0, span)`, or 0 when span is 0.
    #[inline]
    fn next_below(&mut self, span: u64) -> u64 {
        if span == 0 {
            0
        } else {
            self.next_u64() % span
        }
    }
}

impl Default for RngState {
    fn default() -> Self {
        Self::new()
    }
}

/// The subset of `rand::Rng` the game relies on.
pub trait Rng {
    fn gen_range<T, R: SampleRange<T>>(&mut self, range: R) -> T;
}

impl Rng for RngState {
    #[inline]
    fn gen_range<T, R: SampleRange<T>>(&mut self, range: R) -> T {
        range.sample(self)
    }
}

/// A range that can produce a value from an [`RngState`].
pub trait SampleRange<T> {
    fn sample(self, rng: &mut RngState) -> T;
}

impl SampleRange<f32> for Range<f32> {
    fn sample(self, rng: &mut RngState) -> f32 {
        self.start + rng.next_f32() * (self.end - self.start)
    }
}

impl SampleRange<i32> for Range<i32> {
    fn sample(self, rng: &mut RngState) -> i32 {
        let span = (self.end as i64 - self.start as i64) as u64;
        (self.start as i64 + rng.next_below(span) as i64) as i32
    }
}

impl SampleRange<u32> for Range<u32> {
    fn sample(self, rng: &mut RngState) -> u32 {
        let span = self.end.saturating_sub(self.start) as u64;
        self.start + rng.next_below(span) as u32
    }
}

impl SampleRange<usize> for Range<usize> {
    fn sample(self, rng: &mut RngState) -> usize {
        let span = self.end.saturating_sub(self.start) as u64;
        self.start + rng.next_below(span) as usize
    }
}
