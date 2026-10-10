//! Audio output via CPAL - streams procedural SID audio to system audio

use crate::game::audio::{AudioEngine, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{SampleFormat, SampleRate, StreamConfig};
use std::sync::{Arc, Mutex};

/// Audio output handler - manages CPAL stream and pulls samples from AudioEngine
pub struct AudioOutput {
    stream: Option<cpal::Stream>,
    engine: Arc<Mutex<AudioEngine>>,
}

impl AudioOutput {
    /// Create new audio output with the given audio engine
    pub fn new(engine: Arc<Mutex<AudioEngine>>) -> Result<Self, Box<dyn std::error::Error>> {
        let host = cpal::default_host();
        let device = host.default_output_device()
            .ok_or("No default output device available")?;

        let config = device.default_output_config()?;

        // Check if format is supported
        let sample_format = config.sample_format();
        let config: StreamConfig = config.into();

        // We need to match the sample rate our engine uses
        // Resample if necessary, or request specific rate
        let engine_sample_rate = SAMPLE_RATE as u32;
        let stream_config = StreamConfig {
            channels: config.channels,
            sample_rate: SampleRate(engine_sample_rate),
            buffer_size: cpal::BufferSize::Default,
        };

        let engine_clone = Arc::clone(&engine);
        let err_fn = move |err| eprintln!("Audio stream error: {}", err);

        let stream = match sample_format {
            SampleFormat::F32 => device.build_output_stream(&stream_config,
                move |data: &mut [f32], _: &cpal::OutputCallbackInfo| {
                    Self::fill_buffer_f32(data, &engine_clone);
                }, err_fn, None)?,
            SampleFormat::I16 => device.build_output_stream(&stream_config,
                move |data: &mut [i16], _: &cpal::OutputCallbackInfo| {
                    Self::fill_buffer_i16(data, &engine_clone);
                }, err_fn, None)?,
            SampleFormat::U16 => device.build_output_stream(&stream_config,
                move |data: &mut [u16], _: &cpal::OutputCallbackInfo| {
                    Self::fill_buffer_u16(data, &engine_clone);
                }, err_fn, None)?,
            sample_format => return Err(format!("Unsupported sample format: {}", sample_format).into()),
        };

        stream.play()?;

        Ok(Self {
            stream: Some(stream),
            engine,
        })
    }

    /// Fill f32 buffer with audio samples
    fn fill_buffer_f32(buffer: &mut [f32], engine: &Arc<Mutex<AudioEngine>>) {
        // Generate samples in chunks matching our engine's buffer
        // For simplicity, we'll generate fresh samples each callback
        // In practice, you'd want a ring buffer for smoother playback
        let dt = buffer.len() as f32 / SAMPLE_RATE as f32;

        if let Ok(mut eng) = engine.lock() {
            eng.generate_samples(dt);
            let src = eng.get_buffer();

            // Copy to output buffer (handle channel count)
            for (i, sample) in buffer.iter_mut().enumerate() {
                // For mono output, just copy; for stereo, duplicate to both channels
                let src_idx = i.min(src.len().saturating_sub(1));
                *sample = src[src_idx].clamp(-1.0, 1.0);
            }
        }
    }

    /// Fill i16 buffer with audio samples
    fn fill_buffer_i16(buffer: &mut [i16], engine: &Arc<Mutex<AudioEngine>>) {
        let dt = buffer.len() as f32 / SAMPLE_RATE as f32;

        if let Ok(mut eng) = engine.lock() {
            eng.generate_samples(dt);
            let src = eng.get_buffer();

            for (i, sample) in buffer.iter_mut().enumerate() {
                let src_idx = i.min(src.len().saturating_sub(1));
                let f = src[src_idx].clamp(-1.0, 1.0);
                *sample = (f * i16::MAX as f32) as i16;
            }
        }
    }

    /// Fill u16 buffer with audio samples
    fn fill_buffer_u16(buffer: &mut [u16], engine: &Arc<Mutex<AudioEngine>>) {
        let dt = buffer.len() as f32 / SAMPLE_RATE as f32;

        if let Ok(mut eng) = engine.lock() {
            eng.generate_samples(dt);
            let src = eng.get_buffer();

            for (i, sample) in buffer.iter_mut().enumerate() {
                let src_idx = i.min(src.len().saturating_sub(1));
                let f = src[src_idx].clamp(-1.0, 1.0);
                *sample = ((f + 1.0) * 0.5 * u16::MAX as f32) as u16;
            }
        }
    }

    /// Update the audio engine (call from game loop for music/SFX sequencing)
    /// Note: Actual sample generation happens in the CPAL callback
    pub fn update_engine(&self, dt: f32, phase: &crate::game::state::GameState, config: &crate::game::config::Config) {
        if let Ok(mut eng) = self.engine.lock() {
            crate::game::audio::update_audio(&mut eng, dt, phase, config);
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