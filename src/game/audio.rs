//! Audio system - SID-style synthesis (3 voices: pulse, sawtooth, noise) + SFX
//! Based on MOS 6581/8580 SID chip emulation

use crate::game::rng::{Rng, RngState};
use macroquad::prelude::*;
use std::sync::{Arc, Mutex};

// ========================================================================
// SID SYNTHESIZER
// ========================================================================

pub const SAMPLE_RATE: u32 = 44100;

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
    pub pulse_width: f32, // 0.0 - 1.0
    pub attack: f32,      // seconds
    pub decay: f32,       // seconds
    pub sustain: f32,     // 0.0 - 1.0
    pub release: f32,     // seconds
    pub volume: f32,      // 0.0 - 1.0
    pub gate: bool,       // key on/off
    pub filter: bool,     // route through filter
    pub ring_mod: bool,   // ring modulation with previous voice
    pub sync: bool,       // sync with previous voice

    // Internal state
    phase: f32,
    prev_phase: f32,
    env_state: EnvelopeState,
    env_level: f32,
    noise_lfsr: u32,
    slide_target: f32,
    slide_rate: f32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum EnvelopeState {
    Idle,
    Attack,
    Decay,
    Sustain,
    Release,
}

impl Default for SidVoice {
    fn default() -> Self {
        Self::new()
    }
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
            slide_target: 440.0,
            slide_rate: 0.0,
        }
    }

    pub fn note_on(&mut self, freq: f32) {
        self.frequency = freq;
        self.gate = true;
        self.env_state = EnvelopeState::Attack;
        self.env_level = 0.0;
        self.phase = 0.0;
        self.slide_target = freq;
        self.slide_rate = 0.0;
    }

    pub fn note_off(&mut self) {
        self.gate = false;
        self.env_state = EnvelopeState::Release;
    }

    /// Portamento: glide the pitch to `target` over `seconds`.
    pub fn glide_to(&mut self, target: f32, seconds: f32) {
        if seconds > 0.0 {
            self.slide_target = target;
            self.slide_rate = (target - self.frequency) / seconds;
        }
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
        // Portamento glide.
        if self.slide_rate != 0.0 {
            self.frequency += self.slide_rate * dt;
            if (self.slide_rate > 0.0 && self.frequency >= self.slide_target)
                || (self.slide_rate < 0.0 && self.frequency <= self.slide_target)
            {
                self.frequency = self.slide_target;
                self.slide_rate = 0.0;
            }
        }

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
                if t < 1.0 {
                    t
                } else {
                    2.0 - t
                }
            }
            Waveform::Sawtooth => self.phase,
            Waveform::Pulse => {
                if self.phase < self.pulse_width {
                    1.0
                } else {
                    -1.0
                }
            }
            Waveform::Noise => {
                // 23-bit LFSR
                self.noise_lfsr = (self.noise_lfsr >> 1)
                    | (((self.noise_lfsr
                        ^ (self.noise_lfsr >> 1)
                        ^ (self.noise_lfsr >> 2)
                        ^ (self.noise_lfsr >> 17))
                        & 1)
                        << 22);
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
    pub cutoff: f32,    // 0.0 - 1.0 (maps to ~30Hz-12kHz)
    pub resonance: f32, // 0.0 - 1.0
    pub mode_lp: bool,
    pub mode_bp: bool,
    pub mode_hp: bool,
    pub voice3_off: bool, // Voice 3 off disconnects oscillator from filter

    // State variable filter state
    low: f32,
    band: f32,
}

impl Default for SidFilter {
    fn default() -> Self {
        Self::new()
    }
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

    /// Process audio through filter.
    ///
    /// Chamberlin state-variable filter. The frequency coefficient uses the exact
    /// `2*sin(pi*fc/fs)` form and is clamped for stability; `q` is the damping
    /// factor (small = resonant), not the Q factor.
    pub fn process(&mut self, input: f32) -> f32 {
        let fc = (self.cutoff * 0.25).clamp(0.0, 0.24);
        let f = 2.0 * (std::f32::consts::PI * fc).sin();
        let q = (1.0 - self.resonance * 0.9).clamp(0.05, 1.0);

        self.low += f * self.band;
        let high = input - self.low - q * self.band;
        self.band += f * high;

        let mut output = 0.0;
        if self.mode_lp {
            output += self.low;
        }
        if self.mode_bp {
            output += self.band;
        }
        if self.mode_hp {
            output += high;
        }
        if !(self.mode_lp || self.mode_bp || self.mode_hp) {
            output = input;
        }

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

impl Default for SidChip {
    fn default() -> Self {
        Self::new()
    }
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
    pub duration: f32, // beats
    pub voice: usize,  // 0-2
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
        Self {
            intervals,
            speed,
            current: 0,
            timer: 0.0,
        }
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
    /// Rows remaining before each voice is released.
    gate_rows: [f32; 3],
    gate_active: [bool; 3],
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
            gate_rows: [0.0; 3],
            gate_active: [false; 3],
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

    /// Update the sequencer. Notes are triggered only when the row advances
    /// (previously they were retriggered every call, machine-gunning the
    /// envelope), and each note is released after its duration.
    pub fn update(&mut self, dt: f32, sid: &mut SidChip) -> Vec<(usize, f32, bool)> {
        let mut events = Vec::new();
        self.row_timer += dt;

        let row_duration = 60.0 / self.bpm / self.rows_per_beat;
        if row_duration <= 0.0 {
            return events;
        }

        // Cap catch-up so a long stall can't spin through the whole song.
        let mut steps = 0;
        while self.row_timer >= row_duration && steps < 16 {
            self.row_timer -= row_duration;
            steps += 1;

            // Release voices whose gate has expired.
            for v in 0..3 {
                if self.gate_active[v] {
                    self.gate_rows[v] -= 1.0;
                    if self.gate_rows[v] <= 0.0 {
                        sid.voices[v].note_off();
                        self.gate_active[v] = false;
                    }
                }
            }

            self.current_row += 1;

            // Check pattern end
            if let Some(pattern) = self.patterns.get(
                self.pattern_order
                    .get(self.current_pattern)
                    .copied()
                    .unwrap_or(0),
            ) {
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
                    } else {
                        self.current_row = 0;
                    }
                }
            }

            // Trigger notes at the new row
            if let Some(pattern_idx) = self.pattern_order.get(self.current_pattern).copied() {
                if let Some(pattern) = self.patterns.get(pattern_idx) {
                    if let Some(note) = pattern.steps.get(self.current_row).and_then(|n| *n) {
                        let voice = &mut sid.voices[note.voice];
                        let freq = if let Some(arp) = &mut self.arpeggios[note.voice] {
                            let offset = arp.tick(row_duration, self.bpm);
                            note.frequency * 2.0_f32.powf(offset as f32 / 12.0)
                        } else {
                            note.frequency
                        };
                        voice.note_on(freq);
                        voice.set_waveform(note.waveform);
                        if let Some(pw) = note.pulse_width {
                            voice.set_pulse_width(pw);
                        }
                        // Per-voice envelope: plucked guitar/bass, not a drone.
                        let env = match note.voice {
                            1 => (0.005, 0.10, 0.45, 0.10), // bass
                            2 => (0.003, 0.12, 0.12, 0.07), // rhythm guitar (palm muted)
                            _ => (0.005, 0.18, 0.28, 0.14), // lead guitar
                        };
                        voice.set_envelope(env.0, env.1, env.2, env.3);
                        if let Some(target) = note.slide_to {
                            let beat_seconds = row_duration * self.rows_per_beat;
                            voice.glide_to(target, note.duration * beat_seconds);
                        }
                        self.gate_rows[note.voice] = (note.duration * self.rows_per_beat).max(1.0);
                        self.gate_active[note.voice] = true;
                        events.push((note.voice, freq, true));
                    }
                }
            }
        }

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
}

impl AudioBuffer {
    pub fn new(duration_sec: f32, sample_rate: u32) -> Self {
        let len = (duration_sec * sample_rate as f32) as usize;
        Self {
            samples: vec![0.0; len],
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
    /// Optional pitch target to slide toward over the duration.
    slide_to: Option<f32>,
}

impl Default for AudioEngine {
    fn default() -> Self {
        Self::new()
    }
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
        // Simple SFX using voice stealing on sfx_sid.
        // (voice, frequency, waveform, duration, envelope, slide target)
        let (voice, freq, wf, dur, env, slide) = match sfx_type {
            // Descending zap: the classic "pew".
            SfxType::Fire => (
                0,
                1700.0,
                Waveform::Pulse,
                0.09,
                (0.001, 0.02, 0.0, 0.03),
                Some(210.0),
            ),
            SfxType::ExplosionSmall => {
                (1, 320.0, Waveform::Noise, 0.3, (0.001, 0.1, 0.0, 0.2), None)
            }
            SfxType::ExplosionMedium => (
                0,
                200.0,
                Waveform::Noise,
                0.5,
                (0.001, 0.15, 0.05, 0.3),
                None,
            ),
            SfxType::ExplosionLarge => {
                (0, 120.0, Waveform::Noise, 0.8, (0.001, 0.2, 0.1, 0.5), None)
            }
            SfxType::PickupFuel => (
                2,
                520.0,
                Waveform::Sawtooth,
                0.2,
                (0.005, 0.1, 0.3, 0.1),
                Some(1040.0),
            ),
            SfxType::PickupBonus => (
                2,
                660.0,
                Waveform::Triangle,
                0.35,
                (0.005, 0.1, 0.5, 0.2),
                Some(1760.0),
            ),
            SfxType::BarrelRoll => (
                1,
                300.0,
                Waveform::Sawtooth,
                0.18,
                (0.001, 0.05, 0.0, 0.1),
                Some(900.0),
            ),
            SfxType::Hit => (
                0,
                400.0,
                Waveform::Noise,
                0.15,
                (0.001, 0.05, 0.0, 0.1),
                None,
            ),
            SfxType::TurretFire => (
                1,
                900.0,
                Waveform::Pulse,
                0.08,
                (0.001, 0.03, 0.0, 0.02),
                Some(260.0),
            ),
            SfxType::MineWarning => (
                2,
                300.0,
                Waveform::Sawtooth,
                0.5,
                (0.05, 0.2, 0.5, 0.3),
                None,
            ),
            SfxType::DockMastertron => (
                0,
                660.0,
                Waveform::Triangle,
                0.5,
                (0.02, 0.2, 0.8, 0.4),
                Some(1320.0),
            ),
            SfxType::PhaseTransition => (
                1,
                220.0,
                Waveform::Sawtooth,
                0.4,
                (0.01, 0.15, 0.3, 0.3),
                Some(880.0),
            ),
        };

        self.sfx_queue.push(SfxEvent {
            voice,
            frequency: freq,
            waveform: wf,
            duration: dur,
            envelope: env,
            start_time: 0.0,
            slide_to: slide,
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
            let sfx_sample = self.sfx_sid.tick(sample_dt);
            output[i] += sfx_sample * 0.6; // SFX at a clear level
        }

        // Update SFX queue
        self.update_sfx(dt);

        // Master gain + clamp so the mix sits in [-1, 1] for playback.
        for s in output.iter_mut() {
            *s = (*s * 0.4).clamp(-1.0, 1.0);
        }

        // Store for playback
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
                voice.set_envelope(
                    event.envelope.0,
                    event.envelope.1,
                    event.envelope.2,
                    event.envelope.3,
                );
            }

            // Pitch slide toward the target over the note's lifetime.
            if let Some(target) = event.slide_to {
                let t = (event.start_time / event.duration).clamp(0.0, 1.0);
                self.sfx_sid.voices[event.voice].frequency =
                    event.frequency + (target - event.frequency) * t;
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

// --- chiptune rock helpers -------------------------------------------------

/// Bass voice (1).
fn bass(freq: f32, beats: f32) -> Note {
    Note {
        frequency: freq,
        duration: beats,
        voice: 1,
        waveform: Waveform::Sawtooth,
        pulse_width: None,
        slide_to: None,
    }
}

/// Rhythm "guitar" voice (2): palm-muted power-chord chug.
fn rhythm(freq: f32, beats: f32) -> Note {
    Note {
        frequency: freq,
        duration: beats,
        voice: 2,
        waveform: Waveform::Sawtooth,
        pulse_width: None,
        slide_to: None,
    }
}

/// One bar of a heavy three-piece groove: a lead line (voice 0, with optional
/// string bends), eighth-note bass (voice 1) and palm-muted power-chord chugs
/// (voice 2) on the given 16th-note steps. No drums — the guitars carry the
/// rhythm. Lead entries are `(step, frequency, bend_target)`.
fn heavy_bar(
    lead_line: &[(usize, f32, Option<f32>)],
    lead_beats: f32,
    bass_root: f32,
    chugs: &[usize],
) -> Pattern {
    let mut p = Pattern::new(16);
    p.step_len = 0.25;
    p.loop_pattern = false;
    // Lead guitar, with optional bends.
    for &(step, freq, bend) in lead_line {
        if freq > 0.0 {
            p.set_note(
                step,
                Note {
                    frequency: freq,
                    duration: lead_beats,
                    voice: 0,
                    waveform: Waveform::Sawtooth,
                    pulse_width: None,
                    slide_to: bend,
                },
            );
        }
    }
    // Bass: eighth notes, octave up on beat 3.
    for i in (0..16).step_by(2) {
        let f = if i == 8 { bass_root * 2.0 } else { bass_root };
        p.set_note(i, bass(f, 0.4));
    }
    // Rhythm guitar: tight palm-muted chugs.
    for &s in chugs {
        if s < 16 {
            p.set_note(s, rhythm(bass_root * 2.0, 0.18));
        }
    }
    p
}

/// A solo bar: lead entries are `(step, frequency, bend_target, beats)`, played
/// over a sparse power-chord backing so the lead stands out.
fn solo_bar(
    lead_line: &[(usize, f32, Option<f32>, f32)],
    bass_root: f32,
    chugs: &[usize],
) -> Pattern {
    let mut p = Pattern::new(16);
    p.step_len = 0.25;
    p.loop_pattern = false;
    for &(step, freq, bend, beats) in lead_line {
        if freq > 0.0 && step < 16 {
            p.set_note(
                step,
                Note {
                    frequency: freq,
                    duration: beats,
                    voice: 0,
                    waveform: Waveform::Sawtooth,
                    pulse_width: None,
                    slide_to: bend,
                },
            );
        }
    }
    for i in (0..16).step_by(2) {
        let f = if i == 8 { bass_root * 2.0 } else { bass_root };
        p.set_note(i, bass(f, 0.4));
    }
    for &s in chugs {
        if s < 16 {
            p.set_note(s, rhythm(bass_root * 2.0, 0.18));
        }
    }
    p
}

/// Create title music (slow heavy anthem)
pub fn create_title_music() -> MusicTrack {
    // Original heavy anthem in E minor, 92 BPM.
    let mut track = MusicTrack::new(92.0);
    track.rows_per_beat = 4.0;

    let em = heavy_bar(
        &[
            (0, notes::E4, None),
            (4, notes::G4, None),
            (8, notes::B4, Some(notes::A4)),
            (12, notes::E4, None),
        ],
        1.6,
        notes::E2,
        &[0, 4, 8, 12],
    );
    let c = heavy_bar(
        &[
            (0, notes::C5, None),
            (4, notes::B4, None),
            (8, notes::G4, None),
            (12, notes::E4, None),
        ],
        1.6,
        notes::C2,
        &[0, 4, 8, 12],
    );
    let g = heavy_bar(
        &[
            (0, notes::G4, None),
            (4, notes::D5, None),
            (8, notes::B4, None),
            (12, notes::G4, None),
        ],
        1.6,
        notes::G2,
        &[0, 4, 8, 12],
    );
    let d = heavy_bar(
        &[
            (0, notes::D5, None),
            (4, notes::A4, None),
            (8, notes::FS4, Some(notes::A4)),
            (12, notes::D5, None),
        ],
        1.6,
        notes::D2,
        &[0, 4, 8, 12],
    );

    track.add_pattern(em); // 0
    track.add_pattern(c); // 1
    track.add_pattern(g); // 2
    track.add_pattern(d); // 3
    track.pattern_order = vec![0, 1, 2, 3, 0, 1, 3, 3];
    track.set_arpeggio(2, Arpeggio::new(vec![0, 7], 4.0)); // power chord: root + fifth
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
            0 => notes::C3,
            1 => notes::D3,
            2 => notes::DS3,
            3 => notes::F3,
            4 => notes::G3,
            5 => notes::GS3,
            6 => notes::AS3,
            _ => notes::C4,
        };
        if i % 4 == 0 {
            pat0.set_note(
                i,
                Note {
                    frequency: freq,
                    duration: 0.5,
                    voice: 0,
                    waveform: Waveform::Pulse,
                    pulse_width: Some(0.3),
                    slide_to: None,
                },
            );
        }
    }
    // Voice 1: Sub-bass drone
    pat0.set_note(
        0,
        Note {
            frequency: notes::C1,
            duration: 4.0,
            voice: 1,
            waveform: Waveform::Triangle,
            pulse_width: None,
            slide_to: None,
        },
    );
    // Voice 2: Hi-hat pattern
    for i in 0..32 {
        if i % 2 == 0 {
            pat0.set_note(
                i,
                Note {
                    frequency: 2000.0,
                    duration: 0.1,
                    voice: 2,
                    waveform: Waveform::Noise,
                    pulse_width: None,
                    slide_to: None,
                },
            );
        }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0];
    track
}

/// Create surface assault music (heavy, palm-muted rock)
pub fn create_surface_music() -> MusicTrack {
    // Original heavy riff in E minor over i - VI - III - VII, 104 BPM.
    let mut track = MusicTrack::new(104.0);
    track.rows_per_beat = 4.0;

    // Em: low pedal chug under a lead hook.
    let em = heavy_bar(
        &[
            (0, notes::E4, None),
            (8, notes::G4, Some(notes::A4)),
            (12, notes::E4, None),
        ],
        1.2,
        notes::E2,
        &[0, 1, 2, 3, 4, 6, 8, 9, 10, 11, 12, 14],
    );
    // Em variation.
    let em2 = heavy_bar(
        &[
            (0, notes::B4, None),
            (6, notes::A4, None),
            (8, notes::G4, None),
            (14, notes::E4, None),
        ],
        1.2,
        notes::E2,
        &[0, 2, 3, 6, 8, 10, 11, 14],
    );
    // C.
    let c = heavy_bar(
        &[
            (0, notes::C5, Some(notes::D5)),
            (8, notes::B4, None),
            (12, notes::G4, None),
        ],
        1.2,
        notes::C2,
        &[0, 1, 2, 4, 6, 8, 10, 12, 14],
    );
    // D.
    let d = heavy_bar(
        &[
            (0, notes::D5, None),
            (6, notes::A4, None),
            (8, notes::FS4, None),
            (12, notes::D5, None),
        ],
        1.2,
        notes::D2,
        &[0, 2, 3, 6, 8, 9, 11, 14],
    );
    // Breakdown: half-time, one big bend.
    let brk = heavy_bar(&[(0, notes::E4, Some(notes::E5))], 3.0, notes::E2, &[0, 8]);
    // Build back in.
    let build = heavy_bar(
        &[(12, notes::B4, None)],
        1.0,
        notes::E2,
        &[0, 4, 8, 10, 12, 13, 14, 15],
    );

    // Lead solo: ascending phrase, high bend, descending shred, climax.
    let solo1 = solo_bar(
        &[
            (0, notes::E4, None, 0.5),
            (2, notes::G4, None, 0.5),
            (3, notes::A4, None, 0.5),
            (4, notes::B4, Some(notes::D5), 1.0),
            (6, notes::A4, None, 0.5),
            (7, notes::G4, None, 0.5),
            (8, notes::E4, None, 0.5),
            (10, notes::G4, None, 0.5),
            (11, notes::A4, None, 0.5),
            (12, notes::B4, None, 0.5),
            (13, notes::D5, None, 0.5),
            (14, notes::B4, Some(notes::D5), 1.0),
        ],
        notes::E2,
        &[0, 8],
    );
    let solo2 = solo_bar(
        &[
            (0, notes::G5, None, 0.5),
            (2, notes::E5, None, 0.5),
            (4, notes::D5, Some(notes::E5), 2.0),
            (8, notes::B4, None, 0.5),
            (9, notes::A4, None, 0.5),
            (10, notes::G4, None, 0.5),
            (12, notes::A4, Some(notes::B4), 1.5),
        ],
        notes::C2,
        &[0, 4, 8, 12],
    );
    let solo3 = solo_bar(
        &[
            (0, notes::E5, None, 0.25),
            (1, notes::D5, None, 0.25),
            (2, notes::B4, None, 0.25),
            (3, notes::A4, None, 0.25),
            (4, notes::G4, None, 0.25),
            (5, notes::E4, None, 0.25),
            (6, notes::D4, None, 0.25),
            (7, notes::E4, None, 0.25),
            (8, notes::G4, None, 0.5),
            (10, notes::A4, None, 0.5),
            (12, notes::B4, None, 0.5),
            (14, notes::D5, None, 0.5),
        ],
        notes::D2,
        &[0, 8],
    );
    let solo4 = solo_bar(
        &[
            (0, notes::E5, Some(notes::G5), 2.5),
            (6, notes::D5, None, 0.5),
            (8, notes::B4, None, 0.5),
            (10, notes::E5, None, 0.5),
            (12, notes::G5, Some(notes::A5), 2.0),
        ],
        notes::E2,
        &[0, 4, 8, 12],
    );

    track.add_pattern(em); // 0
    track.add_pattern(em2); // 1
    track.add_pattern(c); // 2
    track.add_pattern(d); // 3
    track.add_pattern(brk); // 4
    track.add_pattern(build); // 5
    track.add_pattern(solo1); // 6
    track.add_pattern(solo2); // 7
    track.add_pattern(solo3); // 8
    track.add_pattern(solo4); // 9
                              // verse, chorus, verse, chorus, breakdown+build, SOLO, final chorus
    track.pattern_order = vec![0, 1, 2, 3, 0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 2, 3, 3, 3];
    track.set_arpeggio(2, Arpeggio::new(vec![0, 7], 4.0)); // power chord: root + fifth
    track
}

/// Create reactor music (dark, slow, menacing)
pub fn create_reactor_music() -> MusicTrack {
    let mut track = MusicTrack::new(80.0);
    track.rows_per_beat = 4.0;

    let em = heavy_bar(
        &[
            (0, notes::E4, None),
            (6, notes::FS4, Some(notes::G4)),
            (12, notes::E4, None),
        ],
        2.0,
        notes::E2,
        &[0, 3, 8, 11],
    );
    let c = heavy_bar(
        &[
            (0, notes::C4, None),
            (6, notes::D4, None),
            (12, notes::C4, None),
        ],
        2.0,
        notes::C2,
        &[0, 3, 8, 11],
    );
    let d = heavy_bar(
        &[
            (0, notes::D4, None),
            (6, notes::E4, Some(notes::FS4)),
            (12, notes::D4, None),
        ],
        2.0,
        notes::D2,
        &[0, 3, 8, 11],
    );

    track.add_pattern(em); // 0
    track.add_pattern(c); // 1
    track.add_pattern(d); // 2
    track.pattern_order = vec![0, 0, 1, 2, 0, 0, 1, 2];
    track.set_arpeggio(2, Arpeggio::new(vec![0, 7], 4.0));
    track
}

/// Create escape music (frantic, driving)
pub fn create_escape_music() -> MusicTrack {
    let mut track = MusicTrack::new(168.0);
    track.rows_per_beat = 4.0;

    let em = heavy_bar(
        &[
            (0, notes::E5, None),
            (2, notes::G5, None),
            (4, notes::E5, None),
            (6, notes::B4, None),
            (8, notes::G5, None),
            (10, notes::E5, None),
            (12, notes::B4, None),
            (14, notes::E5, None),
        ],
        0.3,
        notes::E2,
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    );
    let c = heavy_bar(
        &[
            (0, notes::C5, None),
            (2, notes::E5, None),
            (4, notes::G5, None),
            (6, notes::C5, None),
            (8, notes::G4, None),
            (10, notes::E4, None),
            (12, notes::G4, None),
            (14, notes::C5, None),
        ],
        0.3,
        notes::C2,
        &[0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    );
    let d = heavy_bar(
        &[
            (0, notes::D5, None),
            (2, notes::FS5, None),
            (4, notes::A5, None),
            (6, notes::D5, None),
            (8, notes::A4, None),
            (10, notes::FS4, None),
            (12, notes::A4, None),
            (14, notes::D5, None),
        ],
        0.3,
        notes::D2,
        &[0, 2, 4, 6, 8, 10, 12, 14],
    );

    track.add_pattern(em); // 0
    track.add_pattern(c); // 1
    track.add_pattern(d); // 2
    track.pattern_order = vec![0, 1, 2, 0, 1, 2, 2, 2];
    track.set_arpeggio(2, Arpeggio::new(vec![0, 7], 4.0));
    track
}

/// Create bonus music (happy, major)
pub fn create_bonus_music() -> MusicTrack {
    let mut track = MusicTrack::new(130.0);

    let mut pat0 = Pattern::new(16);
    pat0.step_len = 0.25;
    // Voice 0: Happy major melody
    let melody = [
        notes::C5,
        notes::E5,
        notes::G5,
        notes::C6,
        notes::A5,
        notes::G5,
        notes::E5,
        notes::C5,
        notes::F4,
        notes::A4,
        notes::C5,
        notes::F5,
        notes::E5,
        notes::D5,
        notes::C5,
        0.0,
    ];
    for (i, &freq) in melody.iter().enumerate() {
        if freq > 0.0 {
            pat0.set_note(
                i,
                Note {
                    frequency: freq,
                    duration: 0.5,
                    voice: 0,
                    waveform: Waveform::Triangle,
                    pulse_width: None,
                    slide_to: None,
                },
            );
        }
    }
    // Voice 1: Walking bass
    let bass = [
        notes::C3,
        notes::E3,
        notes::G3,
        notes::C4,
        notes::A3,
        notes::F3,
        notes::D3,
        notes::G3,
        notes::F3,
        notes::A3,
        notes::C4,
        notes::F4,
        notes::E3,
        notes::D3,
        notes::C3,
        notes::G3,
    ];
    for (i, &freq) in bass.iter().enumerate() {
        pat0.set_note(
            i,
            Note {
                frequency: freq,
                duration: 0.5,
                voice: 1,
                waveform: Waveform::Sawtooth,
                pulse_width: None,
                slide_to: None,
            },
        );
    }
    // Voice 2: Light percussion
    for i in 0..16 {
        if i % 4 == 0 {
            pat0.set_note(
                i,
                Note {
                    frequency: 80.0,
                    duration: 0.1,
                    voice: 2,
                    waveform: Waveform::Triangle,
                    pulse_width: None,
                    slide_to: None,
                },
            );
        }
        if i % 4 == 2 {
            pat0.set_note(
                i,
                Note {
                    frequency: 500.0,
                    duration: 0.05,
                    voice: 2,
                    waveform: Waveform::Noise,
                    pulse_width: None,
                    slide_to: None,
                },
            );
        }
    }
    track.add_pattern(pat0);
    track.pattern_order = vec![0, 0];
    track
}

/// Create game over music (slow, heavy, sad)
pub fn create_gameover_music() -> MusicTrack {
    let mut track = MusicTrack::new(72.0);
    track.rows_per_beat = 4.0;

    // A slow descending minor cadence: Em - C - B - Em.
    let e1 = solo_bar(
        &[
            (0, notes::E4, None, 2.0),
            (6, notes::G4, Some(notes::FS4), 2.0),
        ],
        notes::E2,
        &[0, 8],
    );
    let c1 = solo_bar(
        &[(0, notes::E4, None, 2.0), (6, notes::D4, None, 2.0)],
        notes::C2,
        &[0, 8],
    );
    let b1 = solo_bar(
        &[(0, notes::D4, None, 2.0), (6, notes::B3, None, 2.0)],
        notes::B2,
        &[0, 8],
    );
    let e2 = solo_bar(
        &[(0, notes::A3, None, 2.0), (6, notes::E3, None, 3.0)],
        notes::E2,
        &[0, 8],
    );

    track.add_pattern(e1); // 0
    track.add_pattern(c1); // 1
    track.add_pattern(b1); // 2
    track.add_pattern(e2); // 3
    track.pattern_order = vec![0, 1, 2, 3];
    track.set_arpeggio(2, Arpeggio::new(vec![0, 7], 4.0));
    track
}

/// Create victory music (triumphant)
pub fn create_victory_music() -> MusicTrack {
    let mut track = MusicTrack::new(140.0);
    track.rows_per_beat = 4.0;

    // E - A - B - E power-chord fanfare with a rising lead.
    let e1 = heavy_bar(
        &[
            (0, notes::E4, None),
            (4, notes::GS4, None),
            (8, notes::B4, None),
            (12, notes::E5, None),
        ],
        0.8,
        notes::E2,
        &[0, 4, 8, 12],
    );
    let a1 = heavy_bar(
        &[
            (0, notes::A4, None),
            (4, notes::CS5, None),
            (8, notes::E5, None),
            (12, notes::A5, None),
        ],
        0.8,
        notes::A2,
        &[0, 4, 8, 12],
    );
    let b1 = heavy_bar(
        &[
            (0, notes::B4, None),
            (4, notes::DS5, None),
            (8, notes::FS5, None),
            (12, notes::B5, None),
        ],
        0.8,
        notes::B2,
        &[0, 4, 8, 12],
    );
    let e2 = solo_bar(
        &[
            (0, notes::E5, None, 1.0),
            (4, notes::GS5, None, 1.0),
            (8, notes::B5, Some(notes::E5), 2.0),
        ],
        notes::E2,
        &[0, 4, 8, 12],
    );

    track.add_pattern(e1); // 0
    track.add_pattern(a1); // 1
    track.add_pattern(b1); // 2
    track.add_pattern(e2); // 3
    track.pattern_order = vec![0, 1, 2, 3, 3];
    track.set_arpeggio(2, Arpeggio::new(vec![0, 7], 4.0));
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
    Small,   // Surface detail destroyed
    Medium,  // Enemy killed
    Large,   // Reactor pod / major
    Massive, // Dreadnought explosion
    Flush,   // Toilet theme special
}

impl ExplosionParticle {
    pub fn new(pos: Vec2, etype: ExplosionType) -> Self {
        let mut rng = RngState::new();
        let (_count, speed_range, size_range, lifetime_range) = match etype {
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

impl Default for ScreenEffects {
    fn default() -> Self {
        Self::new()
    }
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
                self.flash_intensity * 0.6,
            );
            draw_rectangle(0.0, 0.0, 320.0, 200.0, color);
        }
    }
}

// ========================================================================
// MUSIC PHASES
// ========================================================================

/// High-level phase used to select background music.
///
/// Decoupled from the old arena `GameState` so the scrolling game can drive the
/// audio engine directly.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MusicPhase {
    Ready,
    Approach,
    Surface,
    Reactor,
    Escape,
    Bonus,
    GameOver,
    Victory,
}

/// Initialize the audio engine with the music for a phase.
pub fn init_audio_for_phase(engine: &mut AudioEngine, phase: MusicPhase) {
    let track = match phase {
        MusicPhase::Ready => create_title_music(),
        MusicPhase::Approach => create_approach_music(),
        MusicPhase::Surface => create_surface_music(),
        MusicPhase::Reactor => create_reactor_music(),
        MusicPhase::Escape => create_escape_music(),
        MusicPhase::Bonus => create_bonus_music(),
        MusicPhase::GameOver => create_gameover_music(),
        MusicPhase::Victory => create_victory_music(),
    };
    engine.play_music(track);
}

/// Switch background music if the phase changed since the last call.
///
/// Sample generation is driven by the platform: the CPAL callback on desktop,
/// or the game loop on the web.
pub fn set_music_phase(engine: &mut AudioEngine, phase: MusicPhase) {
    use std::sync::atomic::{AtomicU8, Ordering};
    static LAST_PHASE: AtomicU8 = AtomicU8::new(255);

    let code = match phase {
        MusicPhase::Ready => 0,
        MusicPhase::Approach => 1,
        MusicPhase::Surface => 2,
        MusicPhase::Reactor => 3,
        MusicPhase::Escape => 4,
        MusicPhase::Bonus => 5,
        MusicPhase::GameOver => 6,
        MusicPhase::Victory => 7,
    };

    if LAST_PHASE.swap(code, Ordering::Relaxed) != code {
        init_audio_for_phase(engine, phase);
    }
}
