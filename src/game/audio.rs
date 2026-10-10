//! Audio system - SID-style synthesis (3 voices: pulse, sawtooth, noise) + SFX
//! Based on MOS 6581/8580 SID chip emulation

use macroquad::prelude::*;
use macroquad::rand::gen_range;
use crate::game::rng::{Rng, RngState};
use std::sync::{Arc, Mutex};

// ========================================================================
// SID SYNTHESIZER
// ========================================================================

pub const SAMPLE_RATE: u32 = 44100;
const SID_CLOCK: f32 = 1_000_000.0; // ~1MHz SID clock

/// SID Waveforms
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Waveform {
    Triangle = 0,
    Sawtooth = 1,
    Pulse = 2,
    Noise = 3,
}

/// SID Voice (3 voices per SID)
#[derive(Debug, Clone)]
pub struct SidVoice {
    pub frequency: f32,
    pub waveform: Waveform,
    pub pulse_width: f32,     // 0.0 - 1.0
    pub attack: f32,          // seconds
    pub decay: f32,           // seconds
    pub sustain: f32,         // 0.0 - 1.0
    pub release: f32,         // seconds
    pub volume: f32,          // 0.0 - 1.0
    pub gate: bool,           // key on/off
    pub filter: bool,         // route through filter
    pub ring_mod: bool,       // ring modulation with previous voice
    pub sync: bool,           // sync with previous voice

    // Internal state
    phase: f32,
    prev_phase: f32,
    env_state: EnvelopeState,
    env_level: f32,
    noise_lfsr: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvelopeState {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

impl SidVoice {
    pub fn new() -> Self {
        Self {
            frequency: 440.0,
            waveform: Waveform::Triangle,
            pulse_width: 0.5,
            attack: 0.01,
            decay: 0.1,
            sustain: 0.5,
            release: 0.5,
            volume: 1.0,
            gate: false,
            filter: false,
            ring_mod: false,
            sync: false,
            phase: 0.0,
            prev_phase: 0.0,
            env_state: EnvelopeState::Idle,
            env_level: 0.0,
            noise_lfsr: 0x7ffff8,
        }
    }

    pub fn note_on(&mut self, freq: f32) {
        self.frequency = freq;
        self.gate = true;
        self.env_state = EnvelopeState::Attack;
        self.env_level = 0.0;
        self.phase = 0.0;
    }

    pub fn note_off(&mut self) {
        self.gate = false;
        self.env_state = EnvelopeState::Release;
    }

    pub fn set_envelope(&mut self, attack: f32, decay: f32, sustain: f32, release: f32) {
        self.attack = attack.max(0.001);
        self.decay = decay.max(0.001);
        self.sustain = sustain.clamp(0.0, 1.0);
        self.release = release.max(0.001);
    }

    pub fn set_waveform(&mut self, wf: Waveform) {
        self.waveform = wf;
    }

    pub fn set_pulse_width(&mut self, pw: f32) {
        self.pulse_width = pw.clamp(0.0, 1.0);
    }

    /// Generate one sample
    pub fn tick(&mut self, dt: f32, filter_output: f32) -> f32 {
        // Update phase
        self.prev_phase = self.phase;
        self.phase += self.frequency * dt;
        self.phase = self.phase.fract();

        // Sync: reset phase when previous voice wraps
        if self.sync && self.prev_phase > self.phase {
            self.phase = 0.0;
        }

        // Generate waveform
        let raw = match self.waveform {
            Waveform::Triangle => {
                let t = self.phase * 2.0;
                if t < 1.0 { t } else { 2.0 - t }
            }
            Waveform::Sawtooth => self.phase,
            Waveform::Pulse => {
                if self.phase < self.pulse_width { 1.0 } else { -1.0 }
            }
            Waveform::Noise => {
                // 23-bit LFSR
                self.noise_lfsr = (self.noise_lfsr >> 1)
                    | (((self.noise_lfsr ^ (self.noise_lfsr >> 1) ^ (self.noise_lfsr >> 2) ^ (self.noise_lfsr >> 17)) & 1) << 22);
                (self.noise_lfsr as f32 / 0x7fffff as f32) * 2.0 - 1.0
            }
        };

        // Ring modulation: multiply with previous voice's triangle output
        let output = if self.ring_mod && filter_output != 0.0 {
            raw * filter_output
        } else {
            raw
        };

        // Envelope
        self.update_envelope(dt);
        output * self.env_level * self.volume
    }

    fn update_envelope(&mut self, dt: f32) {
        match self.env_state {
            EnvelopeState::Attack => {
                self.env_level += dt / self.attack;
                if self.env_level >= 1.0 {
                    self.env_level = 1.0;
                    self.env_state = EnvelopeState::Decay;
                }
            }
            EnvelopeState::Decay => {
                self.env_level -= dt / self.decay * (1.0 - self.sustain);
                if self.env_level <= self.sustain {
                    self.env_level = self.sustain;
                    self.env_state = EnvelopeState::Sustain;
                }
            }
            EnvelopeState::Sustain => {
                if !self.gate {
                    self.env_state = EnvelopeState::Release;
                }
            }
            EnvelopeState::Release => {
                self.env_level -= dt / self.release;
                if self.env_level <= 0.0 {
                    self.env_level = 0.0;
                    self.env_state = EnvelopeState::Idle;
                }
            }
            EnvelopeState::Idle => {}
        }
    }

    pub fn is_active(&self) -> bool {
        self.env_state != EnvelopeState::Idle || self.gate
    }
}

/// SID Filter (state-variable multimode)
#[derive(Debug, Clone)]
pub struct SidFilter {
    pub cutoff: f32,      // 0.0 - 1.0 (maps to ~30Hz-12kHz)
    pub resonance: f32,   // 0.0 - 1.0
    pub mode_lp: bool,
    pub mode_bp: bool,
    pub mode_hp: bool,
    pub voice3_off: bool, // Voice 3 off disconnects oscillator from filter

    // State variable filter state
    low: f32,
    band: f32,
}

impl SidFilter {
    pub fn new() -> Self {
        Self {
            cutoff: 0.5,
            resonance: 0.0,
            mode_lp: true,
            mode_bp: false,
            mode_hp: false,
            voice3_off: false,
            low: 0.0,
            band: 0.0,
        }
    }

    pub fn set_cutoff(&mut self, c: f32) {
        self.cutoff = c.clamp(0.0, 1.0);
    }

    pub fn set_resonance(&mut self, r: f32) {
        self.resonance = r.clamp(0.0, 1.0);
    }

    pub fn set_mode(&mut self, lp: bool, bp: bool, hp: bool) {
        self.mode_lp = lp;
        self.mode_bp = bp;
        self.mode_hp = hp;
    }

    /// Process audio through filter
    pub fn process(&mut self, input: f32) -> f32 {
        // State variable filter (Chamberlin)
        // f = 2 * sin(pi * fc / fs) ≈ 2 * pi * fc / fs for low frequencies
        let f = 2.0 * std::f32::consts::PI * self.cutoff * 0.5; // SID cutoff range
        let q = self.resonance * 2.0; // Q factor

        self.low += f * self.band;
        let high = input - self.low - q * self.band;
        self.band += f * high;

        let mut output = 0.0;
        if self.mode_lp { output += self.low; }
        if self.mode_bp { output += self.band; }
        if self.mode_hp { output += high; }
        if !(self.mode_lp || self.mode_bp || self.mode_hp) { output = input; }

        output
    }
}

/// Complete SID Chip (3 voices + filter)
#[derive(Debug, Clone)]
pub struct SidChip {
    pub voices: [SidVoice; 3],
    pub filter: SidFilter,
    pub master_volume: f32,
}

impl SidChip {
    pub fn new() -> Self {
        Self {
            voices: [SidVoice::new(), SidVoice::new(), SidVoice::new()],
            filter: SidFilter::new(),
            master_volume: 1.0,
        }
    }

    /// Generate one sample frame (stereo: left + right mixed)
    pub fn tick(&mut self, dt: f32) -> f32 {
        // Voice 1
        let v1_out = self.voices[0].tick(dt, 0.0);

        // Voice 2 (can ring modulate with voice 1)
        let v2_out = self.voices[1].tick(dt, if self.voices[1].ring_mod { v1_out } else { 0.0 });

        // Voice 3 (can ring modulate with voice 2)
        let v3_out = self.voices[2].tick(dt, if self.voices[2].ring_mod { v2_out } else { 0.0 });

        // Mix voices (voice 3 goes to filter if not disabled)
        let mut mixed = v1_out + v2_out;
        if !self.filter.voice3_off {
            mixed += v3_out;
        }

        // Filter
        let filtered = self.filter.process(mixed);

        // Add voice 3 direct if filter off for it
        if self.filter.voice3_off {
            mixed = filtered + v3_out;
        } else {
            mixed = filtered;
        }

        mixed * self.master_volume
    }

    pub fn is_active(&self) -> bool {
        self.voices.iter().any(|v| v.is_active())
    }
}

// ========================================================================
// MUSIC SEQUENCER
// ========================================================================

/// Musical note
#[derive(Debug, Clone, Copy)]
pub struct Note {
    pub frequency: f32,
    pub duration: f32,    // beats
    pub voice: usize,     // 0-2
    pub waveform: Waveform,
    pub pulse_width: Option<f32>,
    pub slide_to: Option<f32>, // Portamento target
}

/// Music pattern (16 steps typical)
#[derive(Debug, Clone)]
pub struct Pattern {
    pub steps: Vec<Option<Note>>,
    pub step_len: f32, // beats per step
    pub loop_pattern: bool,
}

impl Pattern {
    pub fn new(steps: usize) -> Self {
        Self {
            steps: vec![None; steps],
            step_len: 0.25, // 16th notes
            loop_pattern: true,
        }
    }

    pub fn set_note(&mut self, step: usize, note: Note) {
        if step < self.steps.len() {
            self.steps[step] = Some(note);
        }
    }
}

/// Arpeggio pattern (for "chords" on single voice)
#[derive(Debug, Clone)]
pub struct Arpeggio {
    pub intervals: Vec<i32>, // Semitone offsets from root
    pub speed: f32,          // Steps per beat
    pub current: usize,
    pub timer: f32,
}

impl Arpeggio {
    pub fn new(intervals: Vec<i32>, speed: f32) -> Self {
        Self { intervals, speed, current: 0, timer: 0.0 }
    }

    pub fn tick(&mut self, dt: f32, bpm: f32) -> i32 {
        self.timer += dt * bpm / 60.0 * self.speed;
        if self.timer >= 1.0 {
            self.timer -= 1.0;
            self.current = (self.current + 1) % self.intervals.len();
        }
        self.intervals[self.current]
    }
}

/// Music track with multiple patterns
#[derive(Debug, Clone)]
pub struct MusicTrack {
    pub patterns: Vec<Pattern>,
    pub pattern_order: Vec<usize>,
    pub bpm: f32,
    pub rows_per_beat: f32,
    pub current_pattern: usize,
    pub current_row: usize,
    pub row_timer: f32,
    pub arpeggios: [Option<Arpeggio>; 3],
}

impl MusicTrack {
    pub fn new(bpm: f32) -> Self {
        Self {
            patterns: Vec::new(),
            pattern_order: Vec::new(),
            bpm,
            rows_per_beat: 4.0,
            current_pattern: 0,
            current_row: 0,
            row_timer: 0.0,
            arpeggios: [None, None, None],
        }
    }

    pub fn add_pattern(&mut self, pattern: Pattern) -> usize {
        let idx = self.patterns.len();
        self.patterns.push(pattern);
        idx
    }

    pub fn set_arpeggio(&mut self, voice: usize, arp: Arpeggio) {
        if voice < 3 {
            self.arpeggios[voice] = Some(arp);
        }
    }

    /// Update sequencer and return voice events (voice_idx, note_freq, gate_on)
    pub fn update(&mut self, dt: f32, sid: &mut SidChip) -> Vec<(usize, f32, bool)> {
        let mut events = Vec::new();
        self.row_timer += dt;

        let row_duration = 60.0 / self.bpm / self.rows_per_beat;
        if self.row_timer >= row_duration {
            self.row_timer -= row_duration;
            self.current_row += 1;

            // Check pattern end
            if let Some(pattern) = self.patterns.get(self.pattern_order.get(self.current_pattern).copied().unwrap_or(0)) {
                if self.current_row >= pattern.steps.len() {
                    if pattern.loop_pattern {
                        self.current_row = 0;
                    } else if self.current_pattern + 1 < self.pattern_order.len() {
                        self.current_pattern += 1;
                        self.current_row = 0;
                    } else if self.pattern_order.len() > 1 {
                        // Loop song
                        self.current_pattern = 0;
                        self.current_row = 0;
                    }
                }
            }
        }

        // Check for new notes at current row
        if let Some(pattern_idx) = self.pattern_order.get(self.current_pattern).copied() {
            if let Some(pattern) = self.patterns.get(pattern_idx) {
                if let Some(note) = pattern.steps.get(self.current_row).and_then(|n| *n) {
                    let voice = &mut sid.voices[note.voice];
                    let freq = if let Some(arp) = &mut self.arpeggios[note.voice] {
                        let offset = arp.tick(dt, self.bpm);
                        note.frequency * 2.0_f32.powf(offset as f32 / 12.0)
                    } else {
                        note.frequency
                    };
                    voice.note_on(freq);
                    if let Some(wf) = Some(note.waveform) {
                        voice.set_waveform(wf);
                    }
                    if let Some(pw) = note.pulse_width {
                        voice.set_pulse_width(pw);
                    }
                    events.push((note.voice, freq, true));
                }
            }
        }

        // Handle note offs (simplified: notes last one row)
        // In a real tracker, you'd have explicit note-offs

        events
    }
}

// ========================================================================
// AUDIO ENGINE (generates samples, plays via macroquad)
// ========================================================================

/// Audio buffer for generated sound
#[derive(Debug)]
pub struct AudioBuffer {
    samples: Vec<f32>,
    sample_rate: u32,
}

impl AudioBuffer {
    pub fn new(duration_sec: f32, sample_rate: u32) -> Self {
        let len = (duration_sec * sample_rate as f32) as usize;
        Self {
            samples: vec![0.0; len],
            sample_rate,
        }
    }

    pub fn len(&self) -> usize {
        self.samples.len()
    }

    pub fn as_slice(&self) -> &[f32] {
        &self.samples
    }

    pub fn as_mut_slice(&mut self) -> &mut [f32] {
        &mut self.samples
    }
}

/// Audio engine - generates SID audio and plays via macroquad
#[derive(Debug)]
pub struct AudioEngine {
    sid: Arc<Mutex<SidChip>>,
    music: Option<MusicTrack>,
    music_playing: bool,
    sfx_sid: SidChip, // Separate SID for SFX (voice stealing)
    sfx_queue: Vec<SfxEvent>,
    buffer: Vec<f32>,
    buffer_pos: usize,
}

#[derive(Debug, Clone)]
struct SfxEvent {
    voice: usize,
    frequency: f32,
    waveform: Waveform,
    duration: f32,
    envelope: (f32, f32, f32, f32), // A, D, S, R
    start_time: f32,
}

impl AudioEngine {
    pub fn new() -> Self {
        Self {
            sid: Arc::new(Mutex::new(SidChip::new())),
            music: None,
            music_playing: false,
            sfx_sid: SidChip::new(),
            sfx_queue: Vec::new(),
            buffer: vec![0.0; 4096],
            buffer_pos: 0,
        }
    }

    pub fn play_music(&mut self, track: MusicTrack) {
        self.music = Some(track);
        self.music_playing = true;
    }

    pub fn stop_music(&mut self) {
        self.music_playing = false;
        if let Ok(mut sid) = self.sid.lock() {
            for v in &mut sid.voices {
                v.note_off();
            }
        }
    }

    pub fn play_sfx(&mut self, sfx_type: SfxType) {
        // Simple SFX using voice stealing on sfx_sid
        let (voice, freq, wf, dur, env) = match sfx_type {
            SfxType::Fire => (0, 880.0, Waveform::Pulse, 0.1, (0.001, 0.05, 0.0, 0.02)),
            SfxType::ExplosionSmall => (1, 200.0, Waveform::Noise, 0.3, (0.001, 0.1, 0.0, 0.2)),
            SfxType::ExplosionMedium => (0, 150.0, Waveform::Noise, 0.5, (0.001, 0.15, 0.05, 0.3)),
            SfxType::ExplosionLarge => (0, 100.0, Waveform::Noise, 0.8, (0.001, 0.2, 0.1, 0.5)),
            SfxType::PickupFuel => (2, 660.0, Waveform::Sawtooth, 0.2, (0.005, 0.1, 0.3, 0.1)),
            SfxType::PickupBonus => (2, 1320.0, Waveform::Triangle, 0.3, (0.005, 0.1, 0.5, 0.2)),
            SfxType::BarrelRoll => (1, 440.0, Waveform::Sawtooth, 0.15, (0.001, 0.05, 0.0, 0.1)),
            SfxType::Hit => (0, 300.0, Waveform::Noise, 0.15, (0.001, 0.05, 0.0, 0.1)),
            SfxType::TurretFire => (1, 550.0, Waveform::Pulse, 0.08, (0.001, 0.03, 0.0, 0.02)),
            SfxType::MineWarning => (2, 220.0, Waveform::Sawtooth, 0.5, (0.05, 0.2, 0.5, 0.3)),
            SfxType::DockMastertron => (0, 880.0, Waveform::Triangle, 0.5, (0.02, 0.2, 0.8, 0.4)),
            SfxType::PhaseTransition => (1, 440.0, Waveform::Sawtooth, 0.4, (0.01, 0.15, 0.3, 0.3)),
        };

        self.sfx_queue.push(SfxEvent {
            voice,
            frequency: freq,
            waveform: wf,
            duration: dur,
            envelope: env,
            start_time: 0.0,
        });
    }

    /// Generate audio samples (called from game loop)
    pub fn generate_samples(&mut self, dt: f32) {
        let samples_needed = (dt * SAMPLE_RATE as f32) as usize;
        let mut output = vec![0.0; samples_needed];

        // Tick music SID
        if self.music_playing {
            if let (Some(music), Ok(mut sid)) = (&mut self.music, self.sid.lock()) {
                music.update(dt, &mut sid);
                for i in 0..samples_needed {
                    let sample_dt = 1.0 / SAMPLE_RATE as f32;
                    output[i] += sid.tick(sample_dt);
                }
            }
        } else if let Ok(mut sid) = self.sid.lock() {
            for i in 0..samples_needed {
                let sample_dt = 1.0 / SAMPLE_RATE as f32;
                output[i] += sid.tick(sample_dt);
            }
        }

        // Tick SFX SID
        let sample_dt = 1.0 / SAMPLE_RATE as f32;
        for i in 0..samples_needed {
            let mut sfx_sample = self.sfx_sid.tick(sample_dt);
            output[i] += sfx_sample * 0.5; // SFX at half volume
        }

        // Update SFX queue
        self.update_sfx(dt);

        // Store for macroquad playback
        self.buffer = output;
        self.buffer_pos = 0;
    }

    pub fn update_sfx(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.sfx_queue.len() {
            let event = &mut self.sfx_queue[i];
            event.start_time += dt;

            if event.start_time == dt {
                // Just started
                let voice = &mut self.sfx_sid.voices[event.voice];
                voice.note_on(event.frequency);
                voice.set_waveform(event.waveform);
                voice.set_envelope(event.envelope.0, event.envelope.1, event.envelope.2, event.envelope.3);
            }

            if event.start_time >= event.duration {
                let voice = &mut self.sfx_sid.voices[event.voice];
                voice.note_off();
                self.sfx_queue.remove(i);
            } else {
                i += 1;
            }
        }
    }

    /// Get buffer for macroquad playback (mono, convert to stereo)
    pub fn get_buffer(&self) -> &[f32] {
        &self.buffer
    }

    /// Shared SID reference for direct manipulation
    pub fn sid(&self) -> Arc<Mutex<SidChip>> {
        self.sid.clone()
    }
}

/// SFX types
#[derive(Debug, Clone, Copy)]
pub enum SfxType {
    Fire,
    ExplosionSmall,
    ExplosionMedium,
    ExplosionLarge,
    PickupFuel,
    PickupBonus,
    BarrelRoll,
    Hit,
    TurretFire,
    MineWarning,
    DockMastertron,
    PhaseTransition,
}

// ========================================================================
// PREDEFINED MUSIC TRACKS (Rob Hubbard style)
// ========================================================================

/// Note frequencies (NTSC C64)
pub mod notes {
    pub const C1: f32 = 32.70;
    pub const CS1: f32 = 34.65;
    pub const D1: f32 = 36.71;
    pub const DS1: f32 = 38.89;
    pub const E1: f32 = 41.20;
    pub const F1: f32 = 43.65;
    pub const FS1: f32 = 46.25;
    pub const G1: f32 = 49.00;
    pub const GS1: f32 = 51.91;
    pub const A1: f32 = 55.00;
    pub const AS1: f32 = 58.27;
    pub const B1: f32 = 61.74;

    pub const C2: f32 = 65.41;
    pub const CS2: f32 = 69.30;
    pub const D2: f32 = 73.42;
    pub const DS2: f32 = 77.78;
    pub const E2: f32 = 82.41;
    pub const F2: f32 = 87.31;
    pub const FS2: f32 = 92.50;
    pub const G2: f32 = 98.00;
    pub const GS2: f32 = 103.83;
    pub const A2: f32 = 110.00;
    pub const AS2: f32 = 116.54;
    pub const B2: f32 = 123.47;

    pub const C3: f32 = 130.81;
    pub const CS3: f32 = 138.59;
    pub const D3: f32 = 146.83;
    pub const DS3: f32 = 155.56;
    pub const E3: f32 = 164.81;
    pub const F3: f32 = 174.61;
    pub const FS3: f32 = 185.00;
    pub const G3: f32 = 196.00;
    pub const GS3: f32 = 207.65;
    pub const A3: f32 = 220.00;
    pub const AS3: f32 = 233.08;
    pub const B3: f32 = 246.94;

    pub const C4: f32 = 261.63;
    pub const CS4: f32 = 277.18;
    pub const D4: f32 = 293.66;
    pub const DS4: f32 = 311.13;
    pub const E4: f32 = 329.63;
    pub const F4: f32 = 349.23;
    pub const FS4: f32 = 369.99;
    pub const G4: f32 = 392.00;
    pub const GS4: f32 = 415.30;
    pub const A4: f32 = 440.00;
    pub const AS4: f32 = 466.16;
    pub const B4: f32 = 493.88;

    pub const C5: f32 = 523.25;
    pub const CS5: f32 = 554.37;
    pub const D5: f32 = 587.33;
    pub const DS5: f32 = 622.25;
    pub const E5: f32 = 659.25;
    pub const F5: f32 = 698.46;
    pub const FS5: f32 = 739.99;
    pub const G5: f32 = 783.99;
    pub const GS5: f32 = 830.61;
    pub const A5: f32 = 880.00;
    pub const AS5: f32 = 932.33;
    pub const B5: f32 = 987.77;

    pub const C6: f32 = 1046.50;
}

/// Create title music (upbeat Hubbard-style)
pub fn create_title_music() -> MusicTrack {
    let mut track = MusicTrack::new(140.0);

    // Pattern 0: Main theme (16 steps)
    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.25;
    // Voice 0: Lead (pulse, arpeggio)
    pat0.set_note(0, Note { frequency: notes::C4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(2, Note { frequency: notes::E4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(4, Note { frequency: notes::G4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(6, Note { frequency: notes::C5, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(8, Note { frequency: notes::B4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(10, Note { frequency: notes::G4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(12, Note { frequency: notes::E4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    pat0.set_note(14, Note { frequency: notes::D4, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
    // Voice 1: Bass (sawtooth)
    pat0.set_note(0, Note { frequency: notes::C2, duration: 1.0, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    pat0.set_note(4, Note { frequency: notes::F2, duration: 1.0, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    pat0.set_note(8, Note { frequency: notes::G2, duration: 1.0, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    pat0.set_note(12, Note { frequency: notes::C3, duration: 1.0, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    // Voice 2: Drums (noise)
    pat0.set_note(0, Note { frequency: 100.0, duration: 0.25, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
    pat0.set_note(4, Note { frequency: 100.0, duration: 0.25, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
    pat0.set_note(8, Note { frequency: 100.0, duration: 0.25, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
    pat0.set_note(12, Note { frequency: 100.0, duration: 0.25, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
    track.add_pattern(pat0);

    track.pattern_order = vec![0, 0, 0, 0]; // Loop 4x
    track.set_arpeggio(0, Arpeggio::new(vec![0, 4, 7, 12], 4.0)); // Major chord arp

    track
}

/// Create approach music (tension building)
pub fn create_approach_music() -> MusicTrack {
    let mut track = MusicTrack::new(120.0);

    let mut pat0 = Pattern::new(32);
    pat0.step_len = 0.25;
    // Voice 0: Slow pulse melody
    for i in 0..32 {
        let note_idx = i % 8;
        let freq = match note_idx {
            0 => notes::C3, 1 => notes::D3, 2 => notes::DS3, 3 => notes::F3,
            4 => notes::G3, 5 => notes::GS3, 6 => notes::AS3, _ => notes::C4,
        };
        if i % 4 == 0 {
            pat0.set_note(i, Note { frequency: freq, duration: 0.5, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.3), slide_to: None });
        }
    }
    // Voice 1: Sub-bass drone
    pat0.set_note(0, Note { frequency: notes::C1, duration: 4.0, voice: 1, waveform: Waveform::Triangle, pulse_width: None, slide_to: None });
    // Voice 2: Hi-hat pattern
    for i in 0..32 {
        if i % 2 == 0 {
            pat0.set_note(i, Note { frequency: 2000.0, duration: 0.1, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
        }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0];
    track
}

/// Create surface assault music (fast, aggressive)
pub fn create_surface_music() -> MusicTrack {
    let mut track = MusicTrack::new(160.0);

    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.25;
    // Voice 0: Fast arpeggio lead
    let lead_notes = [notes::C5, notes::E5, notes::G5, notes::C6, notes::B5, notes::G5, notes::E5, notes::D5,
                      notes::C5, notes::DS5, notes::F5, notes::A5, notes::GS5, notes::F5, notes::DS5, notes::C5];
    for (i, &freq) in lead_notes.iter().enumerate() {
        pat0.set_note(i, Note { frequency: freq, duration: 0.25, voice: 0, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    }
    // Voice 1: Driving bass
    let bass_notes = [notes::C2, notes::C2, notes::G1, notes::G1, notes::F1, notes::F1, notes::G1, notes::G1,
                      notes::C2, notes::C2, notes::G1, notes::G1, notes::F1, notes::F1, notes::G1, notes::G1];
    for (i, &freq) in bass_notes.iter().enumerate() {
        pat0.set_note(i, Note { frequency: freq, duration: 0.5, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    }
    // Voice 2: Drum pattern (kick/snare/hihat)
    for i in 0..16 {
        if i % 4 == 0 {
            pat0.set_note(i, Note { frequency: 60.0, duration: 0.2, voice: 2, waveform: Waveform::Triangle, pulse_width: None, slide_to: None }); // Kick
        }
        if i % 4 == 2 {
            pat0.set_note(i, Note { frequency: 200.0, duration: 0.15, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None }); // Snare
        }
        if i % 2 == 0 {
            pat0.set_note(i, Note { frequency: 4000.0, duration: 0.05, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None }); // Hihat
        }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0, 0, 0, 0];
    track.set_arpeggio(0, Arpeggio::new(vec![0, 3, 7, 10, 12], 8.0)); // Minor 7 arp fast
    track
}

/// Create reactor music (dark, descending)
pub fn create_reactor_music() -> MusicTrack {
    let mut track = MusicTrack::new(90.0);

    let mut pat0 = Pattern::new(32);
    pat0.step_len = 0.25;
    // Voice 0: Descending melody with filter sweep
    for i in 0..32 {
        let octave = (i / 8) as f32;
        let note_idx = i % 8;
        let base = match note_idx {
            0 => notes::C4, 1 => notes::AS3, 2 => notes::G3, 3 => notes::F3,
            4 => notes::DS3, 5 => notes::C3, 6 => notes::AS2, _ => notes::G2,
        };
        let freq = base / 2.0_f32.powf(octave);
        if i % 2 == 0 {
            pat0.set_note(i, Note { frequency: freq, duration: 0.5, voice: 0, waveform: Waveform::Triangle, pulse_width: None, slide_to: None });
        }
    }
    // Voice 1: Low drone with pulse width modulation
    pat0.set_note(0, Note { frequency: notes::C1, duration: 8.0, voice: 1, waveform: Waveform::Pulse, pulse_width: Some(0.1), slide_to: None });
    // Voice 2: Bubbling noise
    for i in 0..32 {
        if gen_range(0.0, 1.0) < 0.3 {
            pat0.set_note(i, Note { frequency: gen_range(50.0, 300.0), duration: 0.2, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
        }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0, 0];
    track
}

/// Create escape music (frantic, rising)
pub fn create_escape_music() -> MusicTrack {
    let mut track = MusicTrack::new(180.0);

    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.25;
    // Voice 0: Rising panic arpeggio
    for i in 0..16 {
        let octave = (i / 4) as f32;
        let base = match i % 4 { 0 => notes::C5, 1 => notes::E5, 2 => notes::G5, _ => notes::C6 };
        pat0.set_note(i, Note { frequency: base * 2.0_f32.powf(octave), duration: 0.25, voice: 0, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    }
    // Voice 1: Fast bass ostinato
    for i in 0..16 {
        pat0.set_note(i, Note { frequency: notes::C2, duration: 0.25, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    }
    // Voice 2: Frantic drums
    for i in 0..16 {
        pat0.set_note(i, Note { frequency: 80.0, duration: 0.1, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None });
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0, 0, 0];
    track.set_arpeggio(0, Arpeggio::new(vec![0, 4, 7, 12, 16], 16.0));
    track
}

/// Create bonus music (happy, major)
pub fn create_bonus_music() -> MusicTrack {
    let mut track = MusicTrack::new(130.0);

    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.25;
    // Voice 0: Happy major melody
    let melody = [notes::C5, notes::E5, notes::G5, notes::C6, notes::A5, notes::G5, notes::E5, notes::C5,
                  notes::F4, notes::A4, notes::C5, notes::F5, notes::E5, notes::D5, notes::C5, 0.0];
    for (i, &freq) in melody.iter().enumerate() {
        if freq > 0.0 {
            pat0.set_note(i, Note { frequency: freq, duration: 0.5, voice: 0, waveform: Waveform::Triangle, pulse_width: None, slide_to: None });
        }
    }
    // Voice 1: Walking bass
    let bass = [notes::C3, notes::E3, notes::G3, notes::C4, notes::A3, notes::F3, notes::D3, notes::G3,
                notes::F3, notes::A3, notes::C4, notes::F4, notes::E3, notes::D3, notes::C3, notes::G3];
    for (i, &freq) in bass.iter().enumerate() {
        pat0.set_note(i, Note { frequency: freq, duration: 0.5, voice: 1, waveform: Waveform::Sawtooth, pulse_width: None, slide_to: None });
    }
    // Voice 2: Light percussion
    for i in 0..16 {
        if i % 4 == 0 { pat0.set_note(i, Note { frequency: 80.0, duration: 0.1, voice: 2, waveform: Waveform::Triangle, pulse_width: None, slide_to: None }); }
        if i % 4 == 2 { pat0.set_note(i, Note { frequency: 500.0, duration: 0.05, voice: 2, waveform: Waveform::Noise, pulse_width: None, slide_to: None }); }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0, 0];
    track
}

/// Create game over music (sad)
pub fn create_gameover_music() -> MusicTrack {
    let mut track = MusicTrack::new(70.0);

    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.5;
    // Voice 0: Slow descending minor
    let melody = [notes::C4, notes::AS3, notes::G3, notes::F3, notes::DS3, notes::C3, 0.0, 0.0];
    for (i, &freq) in melody.iter().enumerate() {
        if freq > 0.0 {
            pat0.set_note(i * 2, Note { frequency: freq, duration: 1.0, voice: 0, waveform: Waveform::Triangle, pulse_width: None, slide_to: None });
        }
    }
    // Voice 1: Low drone
    pat0.set_note(0, Note { frequency: notes::C1, duration: 8.0, voice: 1, waveform: Waveform::Triangle, pulse_width: None, slide_to: None });
    track.add_pattern(pat0);
    track.pattern_order = vec![0];
    track
}

/// Create victory music (triumphant)
pub fn create_victory_music() -> MusicTrack {
    let mut track = MusicTrack::new(150.0);

    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.25;
    // Fanfare
    let fanfare = [notes::C4, notes::E4, notes::G4, notes::C5, notes::E5, notes::G5, notes::C6, 0.0,
                   notes::G4, notes::C5, notes::E5, notes::G5, notes::C6, notes::C6, notes::G5, notes::C6];
    for (i, &freq) in fanfare.iter().enumerate() {
        if freq > 0.0 {
            pat0.set_note(i, Note { frequency: freq, duration: 0.25, voice: 0, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
            pat0.set_note(i, Note { frequency: freq / 2.0, duration: 0.25, voice: 1, waveform: Waveform::Pulse, pulse_width: Some(0.5), slide_to: None });
        }
    }
    // Drums
    for i in 0..16 {
        if i % 4 == 0 { pat0.set_note(i, Note { frequency: 60.0, duration: 0.2, voice: 2, waveform: Waveform::Triangle, pulse_width: None, slide_to: None }); }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0, 0];
    track
}

// ========================================================================
// PARTICLE EXPLOSIONS WITH COLOR CYCLING
// ========================================================================

/// Color cycling explosion particle
#[derive(Debug, Clone)]
pub struct ExplosionParticle {
    pub pos: Vec2,
    pub vel: Vec2,
    pub lifetime: f32,
    pub max_lifetime: f32,
    pub size: f32,
    pub color_cycle: f32, // 0-1 for palette cycling
    pub particle_type: ExplosionType,
}

#[derive(Debug, Clone, Copy)]
pub enum ExplosionType {
    Small,     // Surface detail destroyed
    Medium,    // Enemy killed
    Large,     // Reactor pod / major
    Massive,   // Dreadnought explosion
    Flush,     // Toilet theme special
}

impl ExplosionParticle {
    pub fn new(pos: Vec2, etype: ExplosionType) -> Self {
        let mut rng = RngState::new();
        let (count, speed_range, size_range, lifetime_range) = match etype {
            ExplosionType::Small => (8, (30.0, 80.0), (2.0, 5.0), (0.3, 0.6)),
            ExplosionType::Medium => (16, (50.0, 150.0), (3.0, 8.0), (0.5, 1.0)),
            ExplosionType::Large => (32, (80.0, 250.0), (4.0, 12.0), (0.8, 1.5)),
            ExplosionType::Massive => (64, (100.0, 400.0), (6.0, 20.0), (1.5, 3.0)),
            ExplosionType::Flush => (48, (50.0, 200.0), (4.0, 10.0), (1.0, 2.0)),
        };

        // We'll create multiple particles from the spawn function
        let angle = rng.gen_range(0.0..std::f32::consts::TAU);
        let speed = rng.gen_range(speed_range.0..speed_range.1);
        let lifetime = rng.gen_range(lifetime_range.0..lifetime_range.1);

        Self {
            pos,
            vel: Vec2::new(angle.cos() * speed, angle.sin() * speed),
            lifetime,
            max_lifetime: lifetime,
            size: rng.gen_range(size_range.0..size_range.1),
            color_cycle: rng.gen_range(0.0..1.0),
            particle_type: etype,
        }
    }

    pub fn update(&mut self, dt: f32) -> bool {
        self.pos += self.vel * dt;
        self.vel *= 0.95; // Drag
        self.vel.y += 50.0 * dt; // Gravity
        self.lifetime -= dt;
        self.color_cycle = (self.color_cycle + dt * 3.0) % 1.0; // Cycle 3x per second
        self.lifetime > 0.0
    }

    pub fn draw(&self, shake_offset: Vec2) {
        let alpha = (self.lifetime / self.max_lifetime).clamp(0.0, 1.0);
        let size = self.size * alpha;

        // Color cycling based on type
        let color = match self.particle_type {
            ExplosionType::Small => {
                // Orange -> Yellow -> Red cycle
                let h = (self.color_cycle * 60.0) % 60.0;
                hsv_to_rgb(h, 1.0, 1.0)
            }
            ExplosionType::Medium => {
                // Red -> Yellow -> White
                let h = (self.color_cycle * 60.0) % 60.0;
                let v = 0.5 + 0.5 * alpha;
                hsv_to_rgb(h, 1.0, v)
            }
            ExplosionType::Large => {
                // Full spectrum cycle
                let h = self.color_cycle * 360.0;
                hsv_to_rgb(h, 1.0, alpha)
            }
            ExplosionType::Massive => {
                // Intense white-hot to color
                let h = (self.color_cycle * 180.0) % 360.0;
                let v = 0.5 + 0.5 * alpha;
                hsv_to_rgb(h, 0.8, v)
            }
            ExplosionType::Flush => {
                // Blue -> Cyan -> White (water flush)
                let h = 180.0 + (self.color_cycle * 60.0) % 60.0;
                hsv_to_rgb(h, 0.8, alpha)
            }
        };

        let x = self.pos.x + shake_offset.x;
        let y = self.pos.y + shake_offset.y;
        draw_circle(x, y, size, color);

        // Add sparkle
        if alpha > 0.5 {
            draw_circle(x, y, size * 0.4, Color::new(1.0, 1.0, 1.0, alpha * 0.5));
        }
    }
}

/// Spawn explosion particles
pub fn spawn_explosion(pos: Vec2, etype: ExplosionType) -> Vec<ExplosionParticle> {
    let mut particles = Vec::new();
    let count = match etype {
        ExplosionType::Small => 8,
        ExplosionType::Medium => 16,
        ExplosionType::Large => 32,
        ExplosionType::Massive => 64,
        ExplosionType::Flush => 48,
    };
    for _ in 0..count {
        particles.push(ExplosionParticle::new(pos, etype));
    }
    particles
}

fn hsv_to_rgb(h: f32, s: f32, v: f32) -> Color {
    let c = v * s;
    let x = c * (1.0 - ((h / 60.0) % 2.0 - 1.0).abs());
    let m = v - c;

    let (r, g, b) = if h < 60.0 {
        (c, x, 0.0)
    } else if h < 120.0 {
        (x, c, 0.0)
    } else if h < 180.0 {
        (0.0, c, x)
    } else if h < 240.0 {
        (0.0, x, c)
    } else if h < 300.0 {
        (x, 0.0, c)
    } else {
        (c, 0.0, x)
    };

    Color::new(r + m, g + m, b + m, 1.0)
}

// ========================================================================
// SCREEN FLASH / SHAKE EFFECTS
// ========================================================================

#[derive(Debug, Clone)]
pub struct ScreenEffects {
    pub flash_intensity: f32,
    pub flash_color: Color,
    pub flash_duration: f32,
    pub shake_intensity: f32,
    pub shake_duration: f32,
}

impl ScreenEffects {
    pub fn new() -> Self {
        Self {
            flash_intensity: 0.0,
            flash_color: WHITE,
            flash_duration: 0.0,
            shake_intensity: 0.0,
            shake_duration: 0.0,
        }
    }

    pub fn update(&mut self, dt: f32) {
        if self.flash_duration > 0.0 {
            self.flash_duration -= dt;
            self.flash_intensity = (self.flash_duration / 0.15).clamp(0.0, 1.0);
        }

        if self.shake_duration > 0.0 {
            self.shake_duration -= dt;
            self.shake_intensity *= 0.9;
        }
    }

    pub fn flash(&mut self, color: Color, duration: f32) {
        self.flash_intensity = 1.0;
        self.flash_color = color;
        self.flash_duration = duration;
    }

    pub fn shake(&mut self, intensity: f32, duration: f32) {
        self.shake_intensity = intensity.max(self.shake_intensity);
        self.shake_duration = duration.max(self.shake_duration);
    }

    pub fn get_shake_offset(&self) -> Vec2 {
        if self.shake_intensity > 0.0 {
            let mut rng = RngState::new();
            Vec2::new(
                (rng.gen_range(-1.0..1.0)) * self.shake_intensity,
                (rng.gen_range(-1.0..1.0)) * self.shake_intensity,
            )
        } else {
            Vec2::ZERO
        }
    }

    pub fn draw_flash(&self) {
        if self.flash_intensity > 0.0 {
            let color = Color::new(
                self.flash_color.r,
                self.flash_color.g,
                self.flash_color.b,
                self.flash_intensity * 0.6
            );
            draw_rectangle(0.0, 0.0, 320.0, 200.0, color);
        }
    }
}

// ========================================================================
// RASTER-SPLIT HUD (emulated)
// ========================================================================

/// Raster-split HUD - draws HUD on separate "raster line" for authentic C64 feel
pub fn draw_raster_hud(game_data: &crate::game::state::GameData, config: &crate::game::config::Config, screen_effects: &ScreenEffects) {
    let shake = screen_effects.get_shake_offset();

    // Raster line 0-15: Top border (blank)
    draw_rectangle(0.0, 0.0, 320.0, 16.0, BLACK);

    // Raster line 16-31: Score/Hi-score (character row 1)
    let y = 18.0 + shake.y;
    draw_text(&format!("SCORE:{:06}", game_data.player.score), 2.0 + shake.x, y, 14.0, WHITE);
    draw_text(&format!("HI:{:06}", game_data.player.hi_score), 130.0 + shake.x, y, 14.0, YELLOW);

    // Raster line 32-47: Lives/Fuel (character row 2)
    let y = 34.0 + shake.y;
    // Lives as ship icons
    for i in 0..game_data.player.lives.min(5) {
        let x = 2.0 + i as f32 * 14.0 + shake.x;
        draw_triangle(
            Vec2::new(x + 6.0, y - 4.0),
            Vec2::new(x, y + 4.0),
            Vec2::new(x + 12.0, y + 4.0),
            WHITE
        );
    }
    // Fuel bar
    let fuel_pct = game_data.player.fuel / crate::game::config::player::MAX_FUEL;
    let bar_x = 180.0 + shake.x;
    draw_rectangle(bar_x, y - 2.0, 100.0 * fuel_pct, 8.0, if fuel_pct > 0.25 { GREEN } else { RED });
    draw_rectangle_lines(bar_x, y - 2.0, 100.0, 8.0, 1.0, WHITE);
    draw_text("FUEL", bar_x, y - 4.0, 8.0, GRAY);

    // Raster line 48-63: Dreadnought indicator (character row 3)
    let y = 50.0 + shake.y;
    draw_text(&format!("DREAD:{:02}/15", game_data.current_dreadnought + 1), 2.0 + shake.x, y, 14.0, WHITE);

    // Phase indicator at bottom
    let y = 186.0 + shake.y;
    let phase_text = match &game_data.current_phase {
        GameState::Approach { .. } => "APPROACH",
        GameState::Surface { .. } => "SURFACE",
        GameState::Reactor { .. } => "REACTOR",
        GameState::Escape { .. } => "ESCAPE!",
        GameState::Bonus { .. } => "BONUS",
        _ => "",
    };
    if !phase_text.is_empty() {
        draw_text(phase_text, 2.0 + shake.x, y, 14.0, YELLOW);
    }

    // Draw screen flash overlay
    screen_effects.draw_flash();
}

// Need to add current_state to GameData - will do in state.rs integration

// ========================================================================
// INTEGRATION HELPERS
// ========================================================================

use crate::game::config::Config;
use crate::game::state::GameState;

/// Initialize audio engine with music for current phase
pub fn init_audio_for_phase(engine: &mut AudioEngine, phase: &GameState, config: &Config) {
    let track = match phase {
        GameState::Title => create_title_music(),
        GameState::Approach { .. } => create_approach_music(),
        GameState::Surface { .. } => create_surface_music(),
        GameState::Reactor { .. } => create_reactor_music(),
        GameState::Escape { .. } => create_escape_music(),
        GameState::Bonus { .. } => create_bonus_music(),
        GameState::GameOver => create_gameover_music(),
        GameState::Victory => create_victory_music(),
        _ => create_title_music(),
    };
    engine.play_music(track);
}

/// Update audio engine (call each frame) - generates SID samples and processes SFX queue
/// Note: Actual audio output requires a streaming backend (rodio/cpal). For now, samples are generated
/// and queued SFX are processed internally. Integrate with a proper audio backend for playback.
pub fn update_audio(engine: &mut AudioEngine, dt: f32, phase: &GameState, config: &Config) {
    // Check for phase change
    static mut LAST_PHASE: Option<GameState> = None;
    let phase_changed = unsafe {
        let changed = LAST_PHASE.as_ref() != Some(phase);
        LAST_PHASE = Some(*phase);
        changed
    };

    if phase_changed {
        init_audio_for_phase(engine, phase, config);
    }

    // Generate samples for music and procedural SFX
    engine.generate_samples(dt);

    // Process queued SFX (triggered via engine.play_sfx)
    // The SFX are handled internally by the AudioEngine's sfx_sid
    engine.update_sfx(dt);
}