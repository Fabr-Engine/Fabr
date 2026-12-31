//! cpal output device stream fed by the software mixer.

use std::sync::{Arc, Mutex};

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample, Stream, StreamConfig};

use crate::mixer::Mixer;

pub struct AudioOutput {
    pub device_name: String,
    pub sample_rate: u32,
    pub channels: u16,
    _stream: Stream,
}

fn build_stream<T: SizedSample + FromSample<f32>>(
    device: &cpal::Device,
    config: &StreamConfig,
    mixer: Arc<Mutex<Mixer>>,
) -> Result<Stream, cpal::BuildStreamError> {
    let channels = usize::from(config.channels);
    let mut scratch: Vec<f32> = Vec::new();
    device.build_output_stream(
        config,
        move |data: &mut [T], _: &cpal::OutputCallbackInfo| {
            if scratch.len() != data.len() {
                scratch.resize(data.len(), 0.0);
            }
            if let Ok(mut mixer) = mixer.lock() {
                mixer.mix_into(&mut scratch, channels);
            } else {
                scratch.fill(0.0);
            }
            for (out, &sample) in data.iter_mut().zip(scratch.iter()) {
                *out = T::from_sample(sample);
            }
        },
        move |err| eprintln!("fabr audio stream error: {err}"),
        None,
    )
}

/// Opens the default output device and plays the mixer. Fails cleanly when no device exists.
pub fn start(mixer: Arc<Mutex<Mixer>>) -> Result<AudioOutput, String> {
    let host = cpal::default_host();
    let device = host
        .default_output_device()
        .ok_or_else(|| "no audio output device".to_owned())?;
    let device_name = device.name().unwrap_or_else(|_| "unknown".to_owned());
    let supported = device
        .default_output_config()
        .map_err(|e| format!("audio output config: {e}"))?;
    let format = supported.sample_format();
    let config: StreamConfig = supported.into();
    let channels = config.channels;
    if let Ok(mut mixer) = mixer.lock() {
        mixer.sample_rate = config.sample_rate.0;
    }
    let stream = match format {
        SampleFormat::F32 => build_stream::<f32>(&device, &config, mixer),
        SampleFormat::I16 => build_stream::<i16>(&device, &config, mixer),
        SampleFormat::U16 => build_stream::<u16>(&device, &config, mixer),
        SampleFormat::I32 => build_stream::<i32>(&device, &config, mixer),
        other => {
            return Err(format!("unsupported audio output sample format {other:?}"));
        }
    }
    .map_err(|e| format!("audio stream: {e}"))?;
    stream.play().map_err(|e| format!("audio play: {e}"))?;
    Ok(AudioOutput {
        device_name,
        sample_rate: config.sample_rate.0,
        channels,
        _stream: stream,
    })
}
