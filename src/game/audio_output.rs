//! Audio output via CPAL - streams procedural SID audio to the system audio.
//!
//! Desktop only. The web build pushes generated samples to Web Audio from the
//! game loop instead (see `scroll.rs`).

use crate::game::audio::{set_music_phase, AudioEngine, MusicPhase, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SampleRate, StreamConfig};
use std::sync::{Arc, Mutex};

/// Audio output handler - manages the CPAL stream and pulls samples from the
/// [`AudioEngine`].
pub struct AudioOutput {
    stream: Option<cpal::Stream>,
    engine: Arc<Mutex<AudioEngine>>,
}

impl AudioOutput {
    /// Create a new audio output feeding from the given engine.
    pub fn new(engine: Arc<Mutex<AudioEngine>>) -> Result<Self, Box<dyn std::error::Error>> {
        let host = cpal::default_host();
        let device = host
            .default_output_device()
            .ok_or("No default output device available")?;

        let supported = device.default_output_config()?;
        let sample_format = supported.sample_format();
        let channels = supported.channels() as usize;

        let stream_config = StreamConfig {
            channels: supported.channels(),
            sample_rate: SampleRate(SAMPLE_RATE),
            buffer_size: cpal::BufferSize::Default,
        };

        let engine_clone = Arc::clone(&engine);
        let err_fn = move |err| eprintln!("Audio stream error: {}", err);

        let stream = match sample_format {
            SampleFormat::F32 => device.build_output_stream(
                &stream_config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    Self::render(data, &engine_clone, channels, |s| s);
                },
                err_fn,
                None,
            )?,
            SampleFormat::I16 => device.build_output_stream(
                &stream_config,
                move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    Self::render(data, &engine_clone, channels, |s| {
                        (s * i16::MAX as f32) as i16
                    });
                },
                err_fn,
                None,
            )?,
            SampleFormat::U16 => device.build_output_stream(
                &stream_config,
                move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                    Self::render(data, &engine_clone, channels, |s| {
                        ((s + 1.0) * 0.5 * u16::MAX as f32) as u16
                    });
                },
                err_fn,
                None,
            )?,
            other => return Err(format!("Unsupported sample format: {}", other).into()),
        };

        stream.play()?;

        Ok(Self {
            stream: Some(stream),
            engine,
        })
    }

    /// Generate exactly one callback's worth of mono samples, advance the SID
    /// synth, and spread each sample across all output channels.
    fn render<T: Copy>(
        buffer: &mut [T],
        engine: &Arc<Mutex<AudioEngine>>,
        channels: usize,
        convert: impl Fn(f32) -> T,
    ) {
        let channels = channels.max(1);
        let frames = buffer.len() / channels;
        let dt = frames as f32 / SAMPLE_RATE as f32;

        if let Ok(mut eng) = engine.lock() {
            eng.generate_samples(dt);
            let src = eng.get_buffer();
            for frame in 0..frames {
                let s = src.get(frame).copied().unwrap_or(0.0).clamp(-1.0, 1.0);
                let v = convert(s);
                for ch in 0..channels {
                    buffer[frame * channels + ch] = v;
                }
            }
        }
    }

    /// Tell the engine which music phase is active (the stream callback does the
    /// sample generation).
    pub fn update_engine(&self, phase: MusicPhase) {
        if let Ok(mut eng) = self.engine.lock() {
            set_music_phase(&mut eng, phase);
        }
    }
}

impl Drop for AudioOutput {
    fn drop(&mut self) {
        if let Some(stream) = self.stream.take() {
            drop(stream);
        }
    }
}
