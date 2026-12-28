//! The building blocks of the sound: oscillators, filters, and the instruments of the band.

use super::audio::SAMPLE_RATE;
use std::f32::consts::{PI, TAU};

pub const DT: f32 = 1.0 / SAMPLE_RATE as f32;

/// Frequency of a note so many semitones above the guitar's low E.
pub fn note(semitones: f32) -> f32 {
    82.407 * 2f32.powf(semitones / 12.0)
}

/// Cheap, repeatable noise from -1 to 1.
#[derive(Clone)]
pub struct Noise(pub u32);

impl Noise {
    pub fn hiss(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        self.0 as f32 / u32::MAX as f32 * 2.0 - 1.0
    }
}

/// An oscillator whose corners are rounded off, so that high notes do not whistle.
#[derive(Clone, Default)]
pub struct Osc {
    phase: f32,
}

fn blep(t: f32, dt: f32) -> f32 {
    if t < dt {
        let t = t / dt;
        t + t - t * t - 1.0
    } else if t > 1.0 - dt {
        let t = (t - 1.0) / dt;
        t * t + t + t + 1.0
    } else {
        0.0
    }
}

impl Osc {
    pub fn at(phase: f32) -> Self {
        Self { phase }
    }
    fn step(&mut self, freq: f32) -> (f32, f32) {
        let dt = (freq * DT).clamp(0.0, 0.45);
        self.phase = (self.phase + dt).fract();
        (self.phase, dt)
    }
    pub fn saw(&mut self, freq: f32) -> f32 {
        let (p, dt) = self.step(freq);
        2.0 * p - 1.0 - blep(p, dt)
    }
    pub fn pulse(&mut self, freq: f32, width: f32) -> f32 {
        let (p, dt) = self.step(freq);
        let v = if p < width { 1.0 } else { -1.0 };
        v + blep(p, dt) - blep((p + 1.0 - width).fract(), dt)
    }
    pub fn sine(&mut self, freq: f32) -> f32 {
        (self.step(freq).0 * TAU).sin()
    }
}

/// A two-pole filter that can be swept safely.
#[derive(Clone, Default)]
pub struct Svf {
    a: f32,
    b: f32,
}

pub struct Bands {
    pub low: f32,
    pub band: f32,
    pub high: f32,
}

impl Svf {
    pub fn run(&mut self, x: f32, cutoff: f32, q: f32) -> Bands {
        let g = (PI * cutoff.clamp(15.0, 18_000.0) * DT).tan();
        let k = 1.0 / q;
        let h = 1.0 / (1.0 + g * (g + k));
        let v3 = x - self.b;
        let v1 = h * (self.a + g * v3);
        let v2 = self.b + g * v1;
        self.a = 2.0 * v1 - self.a;
        self.b = 2.0 * v2 - self.b;
        Bands {
            low: v2,
            band: v1,
            high: x - k * v1 - v2,
        }
    }
}

/// A gentle one-pole low-pass, also used to smooth controls.
#[derive(Clone, Default)]
pub struct Smooth(pub f32);

impl Smooth {
    pub fn run(&mut self, x: f32, cutoff: f32) -> f32 {
        self.0 += (x - self.0) * (1.0 - (-TAU * cutoff * DT).exp());
        self.0
    }
}

// ---------------------------------------------------------------------------
// The band
// ---------------------------------------------------------------------------

/// A distorted rhythm guitar playing power chords. Two of these, a little apart in tuning and
/// one on each side, make the wall of sound.
#[derive(Clone)]
pub struct Guitar {
    strings: [Osc; 3],
    detune: f32,
    freq: f32,
    /// How hard the strings are still ringing.
    level: f32,
    fall: f32,
    /// How bright the pick attack still is.
    bright: f32,
    muted: bool,
    tone: Svf,
    tight: Svf,
    cab: [Svf; 3],
    pick: f32,
    noise: Noise,
}

impl Guitar {
    pub fn new(detune: f32, seed: u32) -> Self {
        let s = seed as f32;
        Self {
            strings: [0.13, 0.57, 0.81].map(|p: f32| Osc::at((p * s).fract())),
            detune,
            freq: 82.4,
            level: 0.0,
            fall: 8.0,
            bright: 0.0,
            muted: true,
            tone: Svf::default(),
            tight: Svf::default(),
            cab: Default::default(),
            pick: 0.0,
            noise: Noise(seed * 7919 + 1),
        }
    }

    /// Strike a chord. A muted one is a short, dark chug; an open one rings on.
    pub fn strike(&mut self, freq: f32, muted: bool, force: f32) {
        self.freq = freq * self.detune;
        self.muted = muted;
        self.level = force;
        self.fall = if muted { 11.0 } else { 0.55 };
        self.bright = force;
        self.pick = 1.0;
    }

    pub fn stop(&mut self) {
        self.fall = 45.0;
    }

    /// `gain` is how far the amplifier is turned up, from 0 to 1.
    pub fn run(&mut self, gain: f32) -> f32 {
        if self.level < 0.0004 {
            return 0.0;
        }
        self.level *= 1.0 - self.fall * DT;
        self.bright *= 1.0 - if self.muted { 26.0 } else { 2.2 } * DT;
        self.pick *= 1.0 - 260.0 * DT;
        // Struck strings start a touch sharp.
        let f = self.freq * (1.0 + 0.006 * self.pick);
        let [a, b, c] = &mut self.strings;
        let chord = a.saw(f) + b.saw(f * 1.4983) * 0.85 + c.saw(f * 2.003) * 0.6;
        let chord = chord * 0.4 + self.noise.hiss() * self.pick * 0.35;
        let open = if self.muted { 380.0 } else { 900.0 };
        let cut = open + 3600.0 * self.bright.min(1.0);
        let x = self.tone.run(chord * self.level, cut, 0.8).low;
        // Take out the boom before the distortion and it stays tight.
        let x = self.tight.run(x, 150.0, 0.7).high;
        let drive = 5.0 + 22.0 * gain;
        let x = (x * drive + 0.12).tanh() - 0.119;
        // The loudspeaker cabinet.
        let x = self.cab[0].run(x, 85.0, 0.8).high;
        let peak = self.cab[1].run(x, 2300.0, 1.1).band;
        self.cab[2].run(x + peak * 0.55, 4300.0, 0.75).low * (0.42 + 0.2 * self.level.min(1.0))
    }
}

#[derive(Clone, Default)]
pub struct Bass {
    saw: Osc,
    sub: Osc,
    filter: Svf,
    freq: f32,
    level: f32,
    held: bool,
}

impl Bass {
    pub fn strike(&mut self, freq: f32) {
        self.freq = freq;
        self.level = 1.0;
        self.held = true;
    }
    pub fn stop(&mut self) {
        self.held = false;
    }
    pub fn run(&mut self, bright: f32) -> f32 {
        if self.level < 0.0004 {
            return 0.0;
        }
        self.level *= 1.0 - if self.held { 3.0 } else { 40.0 } * DT;
        let x = self.saw.saw(self.freq) * 0.6 + self.sub.sine(self.freq) * 0.9;
        let cut = 160.0 + (500.0 + 900.0 * bright) * self.level;
        (self.filter.run(x, cut, 1.1).low * 1.7 * self.level).tanh() * 0.8
    }
}

/// The lead guitar: sings, bends, and shakes on long notes.
#[derive(Clone, Default)]
pub struct Lead {
    a: Osc,
    b: Osc,
    lfo: Osc,
    freq: f32,
    target: f32,
    glide: f32,
    age: f32,
    length: f32,
    level: f32,
    filter: Svf,
    body: Svf,
}

impl Lead {
    pub fn play(&mut self, freq: f32, bend_to: f32, seconds: f32) {
        self.freq = freq;
        self.target = bend_to;
        self.glide = (bend_to / freq).ln() / (seconds * 0.45).max(0.02);
        self.age = 0.0;
        self.length = seconds;
    }
    pub fn stop(&mut self) {
        self.length = 0.0;
    }
    pub fn run(&mut self) -> f32 {
        self.age += DT;
        let on = self.age < self.length;
        let want = if on {
            1.0 - 0.35 * (self.age / self.length)
        } else {
            0.0
        };
        let speed = if on { 260.0 } else { 16.0 };
        self.level += (want - self.level) * speed * DT;
        if self.level < 0.0005 {
            return 0.0;
        }
        // Hold the note a moment before bending it.
        if self.age > self.length * 0.12 && self.glide != 0.0 {
            self.freq *= (self.glide * DT).exp();
            if (self.glide > 0.0) == (self.freq >= self.target) {
                self.freq = self.target;
                self.glide = 0.0;
            }
        }
        let shake = ((self.age - 0.22) * 3.5).clamp(0.0, 1.0);
        let f = self.freq * (1.0 + 0.0085 * shake * self.lfo.sine(5.6));
        let x = self.a.saw(f) * 0.6 + self.b.pulse(f * 1.003, 0.42) * 0.35;
        let x = (x * self.level * 5.0).tanh();
        let x = self.body.run(x, 1500.0, 0.9);
        self.filter
            .run(x.low * 0.55 + x.band * 1.1, 4600.0, 0.7)
            .low
            * self.level.min(1.0)
    }
}

/// Nervous strings: two clashing clusters, played trembling.
#[derive(Clone)]
pub struct Strings {
    osc: [Osc; 6],
    lfo: Osc,
    left: Svf,
    right: Svf,
}

impl Default for Strings {
    fn default() -> Self {
        Self::new()
    }
}

impl Strings {
    pub fn new() -> Self {
        Self {
            osc: [0.0, 0.21, 0.43, 0.62, 0.77, 0.9].map(Osc::at),
            lfo: Osc::default(),
            left: Svf::default(),
            right: Svf::default(),
        }
    }
    /// `root` is in semitones above low E. `tense` brightens it and speeds up the bowing.
    pub fn run(&mut self, root: f32, tense: f32) -> (f32, f32) {
        // Root, minor second, tritone: nothing in here agrees with anything else.
        const NOTES: [f32; 6] = [24.0, 24.08, 25.0, 30.0, 30.07, 36.0];
        let bow = 0.55 + 0.45 * self.lfo.sine(7.0 + 6.0 * tense);
        let mut side = [0.0f32; 2];
        for (i, o) in self.osc.iter_mut().enumerate() {
            side[i % 2] += o.saw(note(root + NOTES[i]));
        }
        let cut = 500.0 + 2600.0 * tense * tense;
        let k = bow * 0.22;
        (
            self.left.run(side[0], cut, 0.8).low * k,
            self.right.run(side[1], cut, 0.8).low * k,
        )
    }
}

/// Drums, used as accents: a kick, two toms, a snare and the tick of a clock.
#[derive(Clone)]
pub struct Drums {
    osc: Osc,
    from: f32,
    to: f32,
    skin: f32,
    fall: f32,
    rattle: f32,
    tick: f32,
    tick_osc: Osc,
    noise: Noise,
    snare: Svf,
    age: f32,
}

impl Default for Drums {
    fn default() -> Self {
        Self::new()
    }
}

impl Drums {
    pub fn new() -> Self {
        Self {
            osc: Osc::default(),
            from: 0.0,
            to: 50.0,
            skin: 0.0,
            fall: 9.0,
            rattle: 0.0,
            tick: 0.0,
            tick_osc: Osc::default(),
            noise: Noise(0x1234_5677),
            snare: Svf::default(),
            age: 0.0,
        }
    }
    pub fn hit(&mut self, kind: u8) {
        let (from, to, fall, skin, rattle) = match kind {
            b'k' => (170.0, 46.0, 9.0, 1.0, 0.10),
            b't' => (150.0, 78.0, 6.5, 0.9, 0.12),
            b'T' => (210.0, 112.0, 7.5, 0.85, 0.12),
            b's' => (240.0, 170.0, 16.0, 0.55, 0.85),
            b'h' => {
                self.tick = 1.0;
                return;
            }
            b'H' => {
                self.tick = 1.6;
                return;
            }
            _ => return,
        };
        self.osc = Osc::default();
        (self.from, self.to, self.fall) = (from, to, fall);
        (self.skin, self.rattle, self.age) = (skin, rattle, 0.0);
    }
    pub fn run(&mut self) -> f32 {
        self.age += DT;
        let mut out = 0.0;
        if self.skin > 0.0005 {
            self.skin *= 1.0 - self.fall * DT;
            let f = self.to + (self.from - self.to) * (-self.age * 26.0).exp();
            out += (self.osc.sine(f) * self.skin * 1.5).tanh() * 0.9;
        }
        if self.rattle > 0.0005 {
            self.rattle *= 1.0 - 17.0 * DT;
            out += self.snare.run(self.noise.hiss(), 2300.0, 0.7).band * self.rattle * 0.8;
        }
        if self.tick > 0.0005 {
            // A dry wooden knock.
            self.tick *= 1.0 - 95.0 * DT;
            out += self.tick_osc.sine(1850.0) * self.tick * 0.28;
        }
        out
    }
}

/// A small tiled room.
pub struct Room {
    lines: [(Vec<f32>, usize, f32); 6],
}

impl Default for Room {
    fn default() -> Self {
        Self::new()
    }
}

impl Room {
    pub fn new() -> Self {
        let line = |n: usize| (vec![0.0; n], 0, 0.0);
        Self {
            lines: [1557, 1617, 1491, 1422, 1277, 1356].map(line),
        }
    }
    pub fn run(&mut self, x: f32) -> (f32, f32) {
        let mut out = [0.0f32; 2];
        for (i, (buf, at, damp)) in self.lines.iter_mut().enumerate() {
            let y = buf[*at];
            *damp += (y - *damp) * 0.42;
            buf[*at] = x + *damp * 0.83;
            *at = (*at + 1) % buf.len();
            out[i % 2] += y;
        }
        (out[0] * 0.16, out[1] * 0.16)
    }
}

/// A repeating echo that crosses from side to side.
pub struct Echo {
    buf: Vec<(f32, f32)>,
    at: usize,
}

impl Default for Echo {
    fn default() -> Self {
        Self::new()
    }
}

impl Echo {
    pub fn new() -> Self {
        Self {
            buf: vec![(0.0, 0.0); SAMPLE_RATE as usize],
            at: 0,
        }
    }
    pub fn run(&mut self, x: f32, seconds: f32) -> (f32, f32) {
        let n = self.buf.len();
        let back = ((seconds / DT) as usize).clamp(1, n - 1);
        let (l, r) = self.buf[(self.at + n - back) % n];
        self.buf[self.at] = (x + r * 0.38, l * 0.80);
        self.at = (self.at + 1) % n;
        (l, r)
    }
}
