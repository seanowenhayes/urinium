//! Everything you hear, made from scratch as it plays: the band, the effects and the mix.
//!
//! The game says how things stand through a [`Mood`] and fires [`Sfx`] as they happen. The band
//! changes gear on the next bar, the tempo and the strings follow the danger from moment to
//! moment, and big events push the music out of the way.

use super::songs::{gear, next_bar, tempo, Bar};
pub use super::songs::{Mood, Tune};
use super::synth::*;

pub const SAMPLE_RATE: u32 = 44_100;

/// Things that make a noise.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sfx {
    Start,
    Fire,
    EnemyFire,
    /// A shot that chips a fitting without breaking it.
    Clink,
    /// A fitting breaks. Each kind adds a noise of its own.
    Break(Fitting),
    EnemyDown,
    EliteDown,
    /// The Manta is hit.
    Hit,
    /// The Manta is hit for the last time.
    Death,
    Roll,
    EdgeOn,
    /// Fighters come screaming in.
    Wave,
    /// An elite hunter has found you.
    Elite,
    Drain,
    /// A drone's pulse. It gets higher as the drone closes in, from 0 to 1.
    Ping(f32),
    /// Only a few targets are left.
    FewLeft,
    LandNow,
    Touchdown,
    /// A fuel rod slides out: the number pulled so far.
    Rod(u32),
    RodMiss,
    /// One of the last seconds, with how many are left.
    Second(u32),
    TakeOff,
    FinalBlast,
    ExtraLife,
    /// The dull thud of something on the ship going up.
    Rumble,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Fitting {
    China,
    Duck,
    Can,
    Plunger,
    Robot,
}

#[derive(Clone, Copy, PartialEq)]
enum Wave {
    Sine,
    Saw,
    Pulse,
    Noise,
}

/// One layer of a sound effect.
#[derive(Clone)]
struct Blip {
    wave: Wave,
    wait: f32,
    age: f32,
    length: f32,
    attack: f32,
    /// How sharply it dies away.
    curve: f32,
    from: f32,
    to: f32,
    /// How fast the pitch gets from one to the other.
    slide: f32,
    cut_from: f32,
    cut_to: f32,
    q: f32,
    /// Take the middle of the filter instead of everything below it.
    band: bool,
    drive: f32,
    level: f32,
    pan: f32,
    /// How much goes to the room.
    wet: f32,
    osc: Osc,
    noise: Noise,
    filter: Svf,
}

impl Blip {
    fn new(wave: Wave, from: f32, to: f32, length: f32, level: f32) -> Self {
        Self {
            wave,
            wait: 0.0,
            age: 0.0,
            length,
            attack: 0.002,
            curve: 4.0,
            from,
            to,
            slide: 4.0,
            cut_from: 18_000.0,
            cut_to: 18_000.0,
            q: 0.7,
            band: false,
            drive: 0.0,
            level,
            pan: 0.0,
            wet: 0.15,
            osc: Osc::default(),
            noise: Noise(1),
            filter: Svf::default(),
        }
    }
    fn wait(mut self, s: f32) -> Self {
        self.wait = s;
        self
    }
    fn attack(mut self, s: f32) -> Self {
        self.attack = s;
        self
    }
    fn curve(mut self, c: f32) -> Self {
        self.curve = c;
        self
    }
    fn slide(mut self, s: f32) -> Self {
        self.slide = s;
        self
    }
    fn cut(mut self, from: f32, to: f32) -> Self {
        (self.cut_from, self.cut_to) = (from, to);
        self
    }
    fn band(mut self, from: f32, to: f32, q: f32) -> Self {
        (self.cut_from, self.cut_to, self.q, self.band) = (from, to, q, true);
        self
    }
    fn drive(mut self, d: f32) -> Self {
        self.drive = d;
        self
    }
    fn wet(mut self, w: f32) -> Self {
        self.wet = w;
        self
    }

    /// The next sample, or nothing once it has finished.
    fn run(&mut self) -> Option<f32> {
        if self.wait > 0.0 {
            self.wait -= DT;
            return Some(0.0);
        }
        let t = self.age / self.length;
        if t >= 1.0 {
            return None;
        }
        let k = 1.0 - (-t * self.slide).exp();
        let k = k / (1.0 - (-self.slide).exp());
        let f = self.from * (self.to / self.from).powf(k);
        let x = match self.wave {
            Wave::Sine => self.osc.sine(f),
            Wave::Saw => self.osc.saw(f),
            Wave::Pulse => self.osc.pulse(f, 0.35),
            Wave::Noise => self.noise.hiss(),
        };
        let cut = self.cut_from * (self.cut_to / self.cut_from).powf(k);
        let b = self.filter.run(x, cut, self.q);
        let mut x = if self.band { b.band } else { b.low };
        if self.drive > 0.0 {
            x = (x * (1.0 + self.drive)).tanh();
        }
        let rise = (self.age / self.attack).min(1.0);
        // Fade the very end so that nothing clicks.
        let fall = (-t * self.curve).exp() * ((1.0 - t) * 12.0).min(1.0);
        self.age += DT;
        Some(x * rise * fall * self.level)
    }
}

/// Slow changes that follow the game without stepping.
#[derive(Default)]
struct Controls {
    tension: Smooth,
    strings: Smooth,
    heart: Smooth,
    throttle: Smooth,
    rumble: Smooth,
    gain: Smooth,
    muffle: Smooth,
}

pub struct AudioEngine {
    mood: Mood,
    // The sequencer.
    playing: Tune,
    gear: usize,
    bar_number: usize,
    bar: Option<&'static Bar>,
    step: usize,
    until_step: f32,
    root: f32,
    // The band.
    guitars: [Guitar; 2],
    bass: Bass,
    lead: Lead,
    lead_level: f32,
    strings: Strings,
    drums: Drums,
    echo: Echo,
    // Effects.
    blips: Vec<Blip>,
    room: Room,
    engine: [Osc; 2],
    engine_filter: Svf,
    rumble_filter: Svf,
    noise: Noise,
    heart_phase: f32,
    heart: Osc,
    // The mix.
    now: Controls,
    duck: f32,
    /// Left after a blow: hearing comes back slowly.
    daze: f32,
    master_low: [Svf; 2],
    seed: u32,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
}

const MAX_BLIPS: usize = 64;

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            mood: Mood::default(),
            playing: Tune::Silence,
            gear: 0,
            bar_number: 0,
            bar: None,
            step: 0,
            until_step: 0.0,
            root: 0.0,
            guitars: [Guitar::new(1.0025, 3), Guitar::new(0.9972, 11)],
            bass: Bass::default(),
            lead: Lead::default(),
            lead_level: 1.0,
            strings: Strings::new(),
            drums: Drums::new(),
            echo: Echo::new(),
            blips: Vec::with_capacity(MAX_BLIPS),
            room: Room::new(),
            engine: Default::default(),
            engine_filter: Svf::default(),
            rumble_filter: Svf::default(),
            noise: Noise(0x9E37_79B9),
            heart_phase: 0.0,
            heart: Osc::default(),
            now: Controls::default(),
            duck: 0.0,
            daze: 0.0,
            master_low: Default::default(),
            seed: 1,
        }
    }

    pub fn set_mood(&mut self, mood: Mood) {
        self.mood = mood;
    }

    // --- the band ------------------------------------------------------------

    /// Move on by a sixteenth of a bar.
    fn advance(&mut self) {
        let mood = self.mood;
        let new_tune = mood.tune != self.playing;
        // A new tune waits for the beat, unless it is one that should cut in.
        let cuts_in = !matches!(mood.tune, Tune::LandNow | Tune::Surface);
        if new_tune && (cuts_in || self.step.is_multiple_of(4)) {
            self.playing = mood.tune;
            self.gear = gear(&mood);
            (self.bar_number, self.step, self.bar) = (0, 0, None);
            self.lead.stop();
        }
        if self.playing != mood.tune {
            // Still finishing the old tune's beat.
        } else if self.step == 0 {
            let g = gear(&mood);
            if g != self.gear {
                // Change up at once, but only drop back at the end of a phrase.
                if g > self.gear || self.bar_number.is_multiple_of(4) {
                    (self.gear, self.bar_number) = (g, 0);
                }
            }
            self.bar = next_bar(&mood, self.gear, self.bar_number);
            self.bar_number += 1;
        }
        let step_seconds = 60.0 / tempo(&mood) / 4.0;
        self.until_step += step_seconds;
        let i = self.step;
        self.step = (self.step + 1) % 16;
        let Some(bar) = self.bar else {
            for g in &mut self.guitars {
                g.stop();
            }
            self.bass.stop();
            return;
        };
        let at = |s: &str| s.as_bytes()[i];
        self.root = (at(bar.pitch) as char).to_digit(16).unwrap_or(0) as f32;
        let freq = note(self.root);
        let accent = if i.is_multiple_of(4) { 1.0 } else { 0.78 };
        match at(bar.chugs) {
            b'x' => self
                .guitars
                .iter_mut()
                .for_each(|g| g.strike(freq, true, accent)),
            b'X' => self
                .guitars
                .iter_mut()
                .for_each(|g| g.strike(freq, false, 1.0)),
            b'.' => self.guitars.iter_mut().for_each(|g| g.stop()),
            _ => {}
        }
        match at(bar.bass) {
            b'x' => self.bass.strike(freq * 0.5),
            b'.' => self.bass.stop(),
            _ => {}
        }
        self.drums.hit(at(bar.drums));
        for &(step, len, from, to) in bar.lead {
            if step as usize == i {
                let up = |n: i8| note(n as f32 + 24.0);
                let seconds = len as f32 * step_seconds;
                self.lead.play(up(from), up(to), seconds * 0.96);
            }
        }
    }

    // --- effects -------------------------------------------------------------

    fn add(&mut self, mut b: Blip, pan: f32) {
        if self.blips.len() >= MAX_BLIPS {
            // Drop whatever is nearest its end.
            let oldest = (0..self.blips.len()).max_by(|&a, &b| {
                let done = |i: usize| self.blips[i].age / self.blips[i].length;
                done(a).total_cmp(&done(b))
            });
            if let Some(i) = oldest {
                self.blips.swap_remove(i);
            }
        }
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223)
            | 1;
        b.noise = Noise(self.seed);
        b.pan = (b.pan + pan).clamp(-0.85, 0.85);
        self.blips.push(b);
    }

    /// From -1 to 1, different every time.
    fn vary(&mut self) -> f32 {
        self.noise.hiss()
    }

    /// A blast: a crack, a body of falling noise, and a thump you feel more than hear.
    fn boom(&mut self, size: f32, pan: f32) {
        use Wave::*;
        let v = 1.0 + 0.12 * self.vary();
        let long = 0.35 + 1.5 * size;
        self.add(
            Blip::new(Noise, 1.0, 1.0, 0.05, 0.40).cut(9000.0, 3000.0),
            pan,
        );
        self.add(
            Blip::new(Noise, 1.0, 1.0, long, 0.55 + 0.35 * size)
                .cut(3200.0 * v, 130.0)
                .curve(3.6)
                .slide(3.2)
                .drive(1.5 + 2.0 * size)
                .wet(0.3),
            pan,
        );
        self.add(
            Blip::new(Sine, 150.0 * v, 34.0, 0.25 + 0.7 * size, 0.55 + 0.4 * size)
                .curve(3.0)
                .slide(6.0)
                .drive(1.0),
            pan * 0.4,
        );
        self.duck = self.duck.max(0.18 + 0.6 * size);
    }

    /// China breaking: a spray of short, bright, unrelated tones.
    fn shatter(&mut self, pieces: usize, pan: f32) {
        for i in 0..pieces {
            let f = 2300.0 + 2600.0 * (0.5 + 0.5 * self.vary());
            let wait = i as f32 * 0.021 + 0.012 * self.vary().abs();
            let level = 0.13 * (1.0 - i as f32 / (pieces as f32 * 1.4));
            let side = pan + 0.4 * self.vary();
            self.add(
                Blip::new(Wave::Sine, f, f * 0.985, 0.13, level)
                    .wait(wait)
                    .curve(6.0)
                    .wet(0.5),
                side,
            );
        }
        self.add(
            Blip::new(Wave::Noise, 1.0, 1.0, 0.22, 0.28)
                .band(6200.0, 3800.0, 1.4)
                .wet(0.4),
            pan,
        );
    }

    /// Make a noise. `pan` is where it comes from, -1 left to 1 right.
    pub fn play(&mut self, sfx: Sfx, pan: f32) {
        use Wave::*;
        let v = 1.0 + 0.05 * self.vary();
        match sfx {
            Sfx::Start => {
                for (i, n) in [0.0, 7.0, 12.0].into_iter().enumerate() {
                    let f = note(n + 12.0);
                    let b = Blip::new(Saw, f, f, 1.1, 0.24)
                        .cut(5200.0, 700.0)
                        .drive(4.0);
                    self.add(b.wait(i as f32 * 0.012).wet(0.4), pan);
                }
                self.boom(0.5, 0.0);
            }
            Sfx::Fire => {
                self.add(
                    Blip::new(Pulse, 1750.0 * v, 240.0, 0.12, 0.17)
                        .curve(3.4)
                        .slide(4.5)
                        .cut(7000.0, 1800.0),
                    pan,
                );
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.028, 0.10).band(5200.0, 2400.0, 0.9),
                    pan,
                );
                self.add(Blip::new(Sine, 420.0, 90.0, 0.06, 0.16), pan);
            }
            Sfx::EnemyFire => {
                self.add(
                    Blip::new(Saw, 760.0 * v, 170.0, 0.20, 0.17)
                        .cut(3200.0, 700.0)
                        .curve(3.0),
                    pan,
                );
                self.add(Blip::new(Pulse, 770.0 * v, 150.0, 0.16, 0.07), pan);
            }
            Sfx::Clink => {
                for f in [2130.0, 3370.0, 5230.0] {
                    self.add(
                        Blip::new(Sine, f * v, f * v, 0.16, 0.12)
                            .curve(6.0)
                            .wet(0.4),
                        pan,
                    );
                }
            }
            Sfx::Break(kind) => {
                self.boom(0.22, pan);
                match kind {
                    Fitting::China => self.shatter(9, pan),
                    Fitting::Duck => {
                        // One last indignant squeak.
                        self.add(
                            Blip::new(Pulse, 620.0, 1650.0, 0.11, 0.24)
                                .attack(0.01)
                                .cut(4200.0, 4200.0)
                                .curve(0.8)
                                .slide(2.0),
                            pan,
                        );
                        self.add(
                            Blip::new(Pulse, 1500.0, 700.0, 0.20, 0.20)
                                .wait(0.12)
                                .attack(0.01)
                                .cut(3800.0, 2200.0)
                                .curve(2.0)
                                .slide(1.5),
                            pan,
                        );
                    }
                    Fitting::Can => {
                        // The propellant goes.
                        self.add(
                            Blip::new(Noise, 1.0, 1.0, 0.65, 0.34)
                                .band(7600.0, 2600.0, 1.2)
                                .curve(2.6)
                                .wet(0.3),
                            pan,
                        );
                        self.add(
                            Blip::new(Sine, 1240.0, 1180.0, 0.35, 0.10)
                                .curve(5.0)
                                .wet(0.5),
                            pan,
                        );
                    }
                    Fitting::Plunger => {
                        self.add(
                            Blip::new(Sine, 130.0, 720.0, 0.10, 0.55)
                                .attack(0.004)
                                .curve(1.2)
                                .slide(-2.0),
                            pan,
                        );
                        self.add(
                            Blip::new(Sine, 210.0, 900.0, 0.07, 0.30)
                                .wait(0.13)
                                .curve(1.5)
                                .slide(-2.0),
                            pan,
                        );
                    }
                    Fitting::Robot => {
                        for i in 0..6 {
                            let f = 380.0 + 900.0 * self.vary().abs();
                            self.add(
                                Blip::new(Pulse, f, f * 0.8, 0.055, 0.14)
                                    .wait(i as f32 * 0.06)
                                    .curve(1.0),
                                pan,
                            );
                        }
                        self.add(
                            Blip::new(Saw, 520.0, 50.0, 0.55, 0.20)
                                .cut(2600.0, 300.0)
                                .slide(2.0),
                            pan,
                        );
                    }
                }
            }
            Sfx::EnemyDown => self.boom(0.30, pan),
            Sfx::EliteDown => {
                self.boom(0.62, pan);
                self.add(
                    Blip::new(Saw, 880.0, 62.0, 0.9, 0.24)
                        .cut(4200.0, 300.0)
                        .slide(2.0)
                        .drive(2.0)
                        .wet(0.5),
                    pan,
                );
            }
            Sfx::Hit => {
                self.boom(0.55, 0.0);
                self.shatter(5, 0.0);
                self.add(
                    Blip::new(Pulse, 330.0, 82.0, 0.5, 0.20)
                        .cut(2400.0, 300.0)
                        .drive(2.0),
                    0.0,
                );
                self.daze = 1.0;
                self.duck = 0.9;
            }
            Sfx::Death => {
                self.boom(1.0, 0.0);
                self.boom(0.8, 0.3);
                self.add(
                    Blip::new(Saw, 660.0, 30.0, 2.0, 0.34)
                        .cut(5000.0, 120.0)
                        .slide(2.5)
                        .curve(2.0)
                        .drive(3.0)
                        .wet(0.6),
                    0.0,
                );
                self.daze = 1.6;
                self.duck = 1.0;
            }
            Sfx::Roll => {
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.42, 0.42)
                        .attack(0.12)
                        .band(420.0, 2900.0, 1.6)
                        .curve(1.6)
                        .slide(-1.5),
                    pan,
                );
                self.add(
                    Blip::new(Saw, 90.0, 260.0, 0.40, 0.14)
                        .attack(0.08)
                        .cut(500.0, 1500.0)
                        .curve(1.4)
                        .slide(1.0),
                    pan,
                );
            }
            Sfx::EdgeOn => {
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.16, 0.24)
                        .attack(0.03)
                        .band(1500.0, 5200.0, 2.2)
                        .curve(2.0)
                        .slide(1.0),
                    pan,
                );
                self.add(Blip::new(Sine, 1900.0, 2600.0, 0.13, 0.05).curve(3.0), pan);
            }
            Sfx::Wave => {
                for i in 0..3 {
                    let k = i as f32;
                    self.add(
                        Blip::new(Saw, 520.0 + 70.0 * k, 190.0 + 20.0 * k, 0.85, 0.10)
                            .wait(k * 0.10)
                            .attack(0.35)
                            .cut(900.0, 3400.0)
                            .curve(1.2)
                            .slide(-1.5)
                            .wet(0.4),
                        pan * 0.8,
                    );
                }
            }
            Sfx::Elite => {
                // A growl, and a chord with nothing friendly in it.
                for (i, n) in [12.0, 13.0, 18.0, 23.0, 24.0].into_iter().enumerate() {
                    let f = note(n);
                    self.add(
                        Blip::new(Saw, f * 1.06, f, 1.5, 0.12)
                            .wait(i as f32 * 0.035)
                            .attack(0.02)
                            .cut(4800.0, 500.0)
                            .curve(2.4)
                            .drive(1.5)
                            .wet(0.6),
                        pan * 0.5,
                    );
                }
                self.add(
                    Blip::new(Pulse, 46.0, 38.0, 1.3, 0.40)
                        .attack(0.05)
                        .cut(700.0, 180.0)
                        .curve(1.8)
                        .drive(3.0),
                    pan * 0.5,
                );
                self.duck = self.duck.max(0.5);
            }
            Sfx::Drain => {
                // A gulp from the pipes, then the alarm.
                for i in 0..5 {
                    let f = 120.0 + 60.0 * self.vary().abs();
                    self.add(
                        Blip::new(Sine, f, f * 3.2, 0.075, 0.34)
                            .wait(i as f32 * 0.075)
                            .attack(0.01)
                            .curve(1.2)
                            .slide(-1.5),
                        pan,
                    );
                }
                for i in 0..2 {
                    let b = Blip::new(Pulse, 740.0, 523.0, 0.24, 0.13)
                        .cut(2800.0, 1800.0)
                        .curve(1.2)
                        .slide(9.0);
                    self.add(b.wait(0.10 + i as f32 * 0.26).wet(0.4), pan);
                }
            }
            Sfx::Ping(near) => {
                let f = 620.0 * 2f32.powf(near * 1.2);
                self.add(
                    Blip::new(Sine, f, f, 0.075, 0.10 + 0.16 * near)
                        .curve(3.0)
                        .wet(0.3),
                    pan,
                );
                self.add(
                    Blip::new(Pulse, f * 2.0, f * 2.0, 0.03, 0.03 + 0.05 * near),
                    pan,
                );
            }
            Sfx::FewLeft => {
                for (i, n) in [24.0, 27.0, 31.0, 36.0].into_iter().enumerate() {
                    self.add(
                        Blip::new(Pulse, note(n), note(n), 0.30, 0.13)
                            .wait(i as f32 * 0.085)
                            .cut(4200.0, 1500.0)
                            .wet(0.5),
                        0.0,
                    );
                }
                self.duck = self.duck.max(0.3);
            }
            Sfx::LandNow => {
                for i in 0..3 {
                    let wait = i as f32 * 0.34;
                    self.add(
                        Blip::new(Saw, 392.0, 587.0, 0.30, 0.20)
                            .wait(wait)
                            .attack(0.02)
                            .cut(2600.0, 3200.0)
                            .curve(0.6)
                            .slide(1.0)
                            .drive(1.5)
                            .wet(0.5),
                        -0.3,
                    );
                    self.add(
                        Blip::new(Saw, 394.0, 591.0, 0.30, 0.20)
                            .wait(wait)
                            .attack(0.02)
                            .cut(2600.0, 3200.0)
                            .curve(0.6)
                            .slide(1.0)
                            .drive(1.5)
                            .wet(0.5),
                        0.3,
                    );
                }
                self.duck = self.duck.max(0.6);
            }
            Sfx::Touchdown => {
                self.boom(0.25, 0.0);
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.5, 0.26)
                        .band(3100.0, 1300.0, 5.0)
                        .curve(2.0)
                        .wet(0.4),
                    0.0,
                );
                for i in 0..2 {
                    self.add(
                        Blip::new(Pulse, 96.0, 61.0, 0.16, 0.42)
                            .wait(0.42 + i as f32 * 0.17)
                            .cut(1100.0, 300.0)
                            .drive(2.0)
                            .wet(0.6),
                        0.0,
                    );
                }
                self.duck = 1.0;
            }
            Sfx::Rod(n) => {
                // Up a minor scale with every rod, so a good run climbs.
                const SCALE: [f32; 5] = [0.0, 3.0, 5.0, 7.0, 10.0];
                let n = n.saturating_sub(1) as usize;
                let semis = SCALE[n % 5] + 12.0 * (n / 5) as f32 + 24.0;
                for (i, k) in [0.0, 12.0].into_iter().enumerate() {
                    let f = note(semis + k);
                    self.add(
                        Blip::new(Pulse, f, f, 0.34, 0.20 - 0.08 * i as f32)
                            .wait(i as f32 * 0.06)
                            .cut(6500.0, 1700.0)
                            .curve(3.5)
                            .wet(0.5),
                        0.0,
                    );
                }
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.24, 0.26)
                        .band(700.0, 3600.0, 3.0)
                        .curve(1.5)
                        .slide(1.0),
                    0.0,
                );
                self.add(Blip::new(Sine, 120.0, 52.0, 0.2, 0.42), 0.0);
            }
            Sfx::RodMiss => {
                for f in [92.0, 97.5] {
                    self.add(
                        Blip::new(Pulse, f, f * 0.94, 0.32, 0.27)
                            .cut(1700.0, 900.0)
                            .curve(1.0)
                            .drive(2.5),
                        0.0,
                    );
                }
            }
            Sfx::Second(left) => {
                let f = if left == 0 { 1760.0 } else { 880.0 };
                let long = if left == 0 { 0.5 } else { 0.11 };
                for pan in [-0.4, 0.4] {
                    self.add(
                        Blip::new(Pulse, f, f, long, 0.17)
                            .cut(5200.0, 3000.0)
                            .curve(1.2)
                            .wet(0.4),
                        pan,
                    );
                }
                self.add(Blip::new(Sine, 95.0, 40.0, 0.3, 0.5), 0.0);
            }
            Sfx::TakeOff => {
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 1.4, 0.55)
                        .attack(0.25)
                        .cut(300.0, 5200.0)
                        .curve(1.3)
                        .slide(1.0)
                        .drive(1.0)
                        .wet(0.4),
                    0.0,
                );
                self.add(
                    Blip::new(Saw, 55.0, 330.0, 1.2, 0.24)
                        .attack(0.15)
                        .cut(600.0, 2600.0)
                        .curve(1.4)
                        .slide(1.0)
                        .drive(2.0),
                    0.0,
                );
                self.boom(0.6, 0.0);
            }
            Sfx::FinalBlast => {
                // Everything is sucked in first, then let go.
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.55, 0.50)
                        .attack(0.52)
                        .cut(300.0, 9000.0)
                        .curve(0.1)
                        .slide(-3.0)
                        .wet(0.5),
                    0.0,
                );
                self.add(
                    Blip::new(Saw, 60.0, 520.0, 0.55, 0.22)
                        .attack(0.5)
                        .cut(400.0, 5000.0)
                        .curve(0.1)
                        .slide(-2.5)
                        .drive(2.0),
                    0.0,
                );
                let w = 0.68;
                self.add(
                    Blip::new(Noise, 1.0, 1.0, 0.09, 0.75)
                        .wait(w)
                        .cut(12_000.0, 5000.0),
                    0.0,
                );
                for (pan, cut) in [(-0.6, 4200.0), (0.6, 3600.0), (0.0, 1500.0)] {
                    self.add(
                        Blip::new(Noise, 1.0, 1.0, 4.2, 0.62)
                            .wait(w)
                            .cut(cut, 70.0)
                            .curve(3.0)
                            .slide(2.6)
                            .drive(4.0)
                            .wet(0.6),
                        pan,
                    );
                }
                self.add(
                    Blip::new(Sine, 120.0, 24.0, 3.0, 1.0)
                        .wait(w)
                        .curve(2.4)
                        .slide(4.0)
                        .drive(2.5),
                    0.0,
                );
                self.add(
                    Blip::new(Sine, 62.0, 31.0, 2.4, 0.5)
                        .wait(w + 0.35)
                        .curve(2.2)
                        .slide(2.0)
                        .drive(1.0),
                    0.0,
                );
                for i in 0..10 {
                    let f = 900.0 + 2600.0 * self.vary().abs();
                    let side = self.vary() * 0.8;
                    self.add(
                        Blip::new(Sine, f, f * 0.96, 0.4, 0.07)
                            .wait(w + 0.5 + i as f32 * 0.13)
                            .curve(4.0)
                            .wet(0.9),
                        side,
                    );
                }
                self.duck = 1.0;
            }
            Sfx::ExtraLife => {
                for (i, n) in [24.0, 28.0, 31.0, 36.0, 40.0, 43.0].into_iter().enumerate() {
                    self.add(
                        Blip::new(Pulse, note(n), note(n), 0.22, 0.16)
                            .wait(i as f32 * 0.07)
                            .cut(6000.0, 2500.0)
                            .wet(0.5),
                        0.0,
                    );
                }
            }
            Sfx::Rumble => {
                let size = 0.25 + 0.3 * self.vary().abs();
                self.boom(size, pan);
            }
        }
    }

    // --- the mix -------------------------------------------------------------

    fn sample(&mut self) -> (f32, f32) {
        if self.until_step <= 0.0 {
            self.advance();
        }
        self.until_step -= DT;

        let m = self.mood;
        let tense = self.now.tension.run(m.tension, 1.2);
        let over_hull = self.playing == Tune::Surface;
        let gain = match self.playing {
            Tune::Title | Tune::Victory | Tune::Triumph => 0.6,
            Tune::Surface => 0.30 + 0.7 * tense,
            Tune::Reactor => 0.35 + 0.6 * m.clock,
            Tune::GameOver => 0.45,
            Tune::LandNow => 0.38 + 0.5 * m.clock,
            Tune::Escape => 0.45 + 0.45 * m.clock.max(tense),
            _ => 0.85,
        };
        let gain = self.now.gain.run(gain, 3.0);

        // The band.
        let left = self.guitars[0].run(gain);
        let right = self.guitars[1].run(gain);
        let bass = self.bass.run(tense);
        let lead = self.lead.run() * self.lead_level;
        let (el, er) = self.echo.run(lead, 60.0 / tempo(&m) * 0.75);
        let drums = self.drums.run();
        let strings = match self.playing {
            Tune::Surface => ((tense - 0.42) * 1.7).clamp(0.0, 1.0),
            Tune::LandNow => 0.35 + 0.5 * m.clock,
            Tune::Approach => 0.45,
            Tune::Reactor => 0.12 + 0.9 * m.clock * m.clock,
            Tune::Escape => ((tense - 0.3) * 1.4).max(m.clock * 0.8).clamp(0.0, 1.0),
            _ => 0.0,
        };
        let strings = self.now.strings.run(strings, 0.9);
        let (sl, sr) = if strings > 0.002 {
            // In the reactor they climb without ever arriving.
            let lift = if self.playing == Tune::Reactor {
                m.clock * 7.0
            } else {
                0.0
            };
            self.strings.run(
                if over_hull { 0.0 } else { self.root.min(4.0) } + lift,
                strings,
            )
        } else {
            (0.0, 0.0)
        };
        let rhythm = 0.50 + 0.16 * gain;
        let mid = bass * 0.50 + lead * 0.30 + drums * 0.62;
        let mut l = left * rhythm + right * rhythm * 0.22 + mid + el * 0.12 + sl * strings * 0.9;
        let mut r = right * rhythm + left * rhythm * 0.22 + mid + er * 0.12 + sr * strings * 0.9;

        // Make way for the big moments, and come back gradually.
        self.duck *= 1.0 - 1.9 * DT;
        self.daze = (self.daze - 0.75 * DT).max(0.0);
        let quiet = 1.0 - 0.72 * self.duck.min(1.0);
        // On the last life, and after a blow, the band sounds as if from another room.
        let heart = self.now.heart.run(m.heart, 1.5);
        let dull = (self.daze.min(1.0) * 0.96).max(heart * 0.42);
        let cut = 17_000.0 * 0.026f32.powf(self.now.muffle.run(dull, 9.0));
        l = self.master_low[0].run(l * quiet, cut, 0.7).low;
        r = self.master_low[1].run(r * quiet, cut, 0.7).low;

        // The heartbeat: two thumps, quicker as things get worse.
        if heart > 0.003 {
            self.heart_phase = (self.heart_phase + DT * (1.15 + 1.1 * tense)).fract();
            let beat = |at: f32| {
                let t = self.heart_phase - at;
                if t > 0.0 {
                    (-t * 17.0).exp() * (t * 90.0).min(1.0)
                } else {
                    0.0
                }
            };
            let thump = beat(0.0) + 0.7 * beat(0.24);
            let x = (self.heart.sine(47.0) * thump * 2.0).tanh() * heart * 0.55;
            l += x;
            r += x;
        }

        // The Manta's engines, well underneath.
        let throttle = self.now.throttle.run(m.throttle, 4.0);
        if throttle > 0.002 {
            let f = 44.0 + 58.0 * throttle;
            let x = self.engine[0].saw(f)
                + self.engine[1].saw(f * 1.506) * 0.6
                + self.noise.hiss() * 0.7;
            let x = self.engine_filter.run(x, 130.0 + 620.0 * throttle, 1.2).low;
            l += x * 0.075 * (0.4 + throttle);
            r += x * 0.075 * (0.4 + throttle);
        }
        // The ship tearing itself apart.
        let rumble = self.now.rumble.run(m.rumble, 3.0);
        if rumble > 0.002 {
            let x = self.noise.hiss();
            let x = self
                .rumble_filter
                .run(x, 70.0 + 260.0 * rumble * rumble, 0.9)
                .low;
            let x = (x * 5.0 * rumble).tanh() * 0.42 * rumble;
            l += x;
            r += x;
        }

        // Effects, and the room they ring in.
        let (mut fl, mut fr, mut wet) = (0.0, 0.0, lead * 0.05);
        self.blips.retain_mut(|b| match b.run() {
            Some(x) => {
                fl += x * (1.0 - b.pan).min(1.0);
                fr += x * (1.0 + b.pan).min(1.0);
                wet += x * b.wet;
                true
            }
            None => false,
        });
        let (wl, wr) = self.room.run(wet);
        l = l * 0.62 + (fl + wl) * 0.80;
        r = r * 0.62 + (fr + wr) * 0.80;
        // A soft ceiling: loud moments lean into it rather than crackling.
        let limit = |x: f32| (x * 1.05).tanh() * 0.96;
        (limit(l), limit(r))
    }

    /// Fill `out` with left and right samples in turn.
    pub fn render(&mut self, out: &mut [f32]) {
        for pair in out.as_chunks_mut::<2>().0 {
            let (l, r) = self.sample();
            pair[0] = l;
            pair[1] = r;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn play(engine: &mut AudioEngine, mood: Mood, seconds: f32) -> Vec<f32> {
        engine.set_mood(mood);
        let mut out = vec![0.0; (seconds * SAMPLE_RATE as f32) as usize * 2];
        engine.render(&mut out);
        assert!(out.iter().all(|s| s.is_finite() && s.abs() <= 1.0));
        out
    }

    fn loudness(s: &[f32]) -> f32 {
        (s.iter().map(|v| v * v).sum::<f32>() / s.len() as f32).sqrt()
    }

    #[test]
    fn every_tune_can_be_heard_and_silence_is_silent() {
        use Tune::*;
        for tune in [
            Title, Approach, Surface, LandNow, Reactor, Escape, Triumph, GameOver, Victory,
        ] {
            let mood = Mood {
                tune,
                ..Default::default()
            };
            let out = play(&mut AudioEngine::new(), mood, 3.0);
            assert!(loudness(&out) > 0.02, "{tune:?} is silent");
        }
        let out = play(&mut AudioEngine::new(), Mood::default(), 0.5);
        assert!(loudness(&out) < 1e-4);
    }

    #[test]
    fn danger_makes_the_music_harder() {
        let at = |tension: f32| {
            let mood = Mood {
                tune: Tune::Surface,
                tension,
                ..Default::default()
            };
            let mut engine = AudioEngine::new();
            play(&mut engine, mood, 1.0);
            loudness(&play(&mut engine, mood, 5.0))
        };
        let (calm, steady, hot) = (at(0.0), at(0.35), at(0.95));
        assert!(calm < steady && steady < hot, "{calm} {steady} {hot}");
        assert!(hot > calm * 1.3, "{calm} {hot}");
    }

    #[test]
    fn effects_end_and_never_pile_up() {
        let mut engine = AudioEngine::new();
        for i in 0..200 {
            engine.play(Sfx::Fire, 0.0);
            engine.play(Sfx::Break(Fitting::China), (i as f32 * 0.7).sin());
        }
        assert!(engine.blips.len() <= MAX_BLIPS);
        engine.play(Sfx::FinalBlast, 0.0);
        play(&mut engine, Mood::default(), 6.0);
        assert!(engine.blips.is_empty());
    }
}
