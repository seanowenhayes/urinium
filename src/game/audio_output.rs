//! Desktop sound output through CPAL. The web build hands its samples to Web Audio from the
//! game loop instead (see `scroll.rs`).

use crate::game::audio::{AudioEngine, SAMPLE_RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SampleRate, SizedSample, StreamConfig};
use std::sync::{Arc, Mutex};

/// Keeps the sound playing for as long as it lives.
pub struct AudioOutput {
    _stream: cpal::Stream,
}

type Failure = Box<dyn std::error::Error>;

impl AudioOutput {
    /// Play what the engine makes on the default output device.
    pub fn new(engine: Arc<Mutex<AudioEngine>>) -> Result<Self, Failure> {
        let device = cpal::default_host()
            .default_output_device()
            .ok_or("no output device")?;
        let supported = device.default_output_config()?;
        let config = StreamConfig {
            channels: supported.channels(),
            sample_rate: SampleRate(SAMPLE_RATE),
            buffer_size: cpal::BufferSize::Default,
        };
        let stream = match supported.sample_format() {
            SampleFormat::F32 => Self::stream::<f32>(&device, &config, engine)?,
            SampleFormat::I16 => Self::stream::<i16>(&device, &config, engine)?,
            SampleFormat::U16 => Self::stream::<u16>(&device, &config, engine)?,
            other => return Err(format!("unsupported sample format: {other}").into()),
        };
        stream.play()?;
        Ok(Self { _stream: stream })
    }

    fn stream<T: SizedSample + FromSample<f32>>(
        device: &cpal::Device,
        config: &StreamConfig,
        engine: Arc<Mutex<AudioEngine>>,
    ) -> Result<cpal::Stream, Failure> {
        let channels = config.channels.max(1) as usize;
        let mut pairs = Vec::new();
        let stream = device.build_output_stream(
            config,
            move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
                pairs.resize(data.len() / channels * 2, 0.0);
                if let Ok(mut engine) = engine.lock() {
                    engine.render(&mut pairs);
                }
                for (frame, pair) in data.chunks_mut(channels).zip(pairs.chunks(2)) {
                    let mono = (pair[0] + pair[1]) * 0.5;
                    for (i, out) in frame.iter_mut().enumerate() {
                        let v = match (channels, i) {
                            (1, _) => mono,
                            (_, 0 | 1) => pair[i],
                            _ => 0.0,
                        };
                        *out = T::from_sample(v);
                    }
                }
            },
            |e| eprintln!("sound output: {e}"),
            None,
        )?;
        Ok(stream)
    }
}
