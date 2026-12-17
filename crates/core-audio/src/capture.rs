use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use allophone_protocol::{AudioDeviceInfo, TARGET_SAMPLE_RATE};
use anyhow::{anyhow, Context, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::SampleFormat;

/// Enumerate available audio input devices on the host (WASAPI on Windows).
pub fn list_input_devices() -> Result<Vec<AudioDeviceInfo>> {
    let host = cpal::default_host();
    let default_name = host
        .default_input_device()
        .and_then(|d| d.name().ok());

    let mut devices = Vec::new();
    for device in host
        .input_devices()
        .context("Failed to enumerate audio input devices")?
    {
        if let Ok(name) = device.name() {
            let is_default = default_name.as_deref() == Some(name.as_str());
            devices.push(AudioDeviceInfo {
                id: name.clone(),
                name,
                is_default,
            });
        }
    }
    Ok(devices)
}

/// Active microphone capture handle.
///
/// The underlying `cpal::Stream` is `!Send` on several platforms, so it lives exclusively
/// on a dedicated capture thread. Dropping this handle signals that thread to stop cleanly,
/// keeping `AudioCaptureHandle` unconditionally `Send`.
pub struct AudioCaptureHandle {
    stop_tx: Option<Sender<()>>,
    join: Option<JoinHandle<()>>,
}

impl Drop for AudioCaptureHandle {
    fn drop(&mut self) {
        if let Some(tx) = self.stop_tx.take() {
            let _ = tx.send(());
        }
        if let Some(handle) = self.join.take() {
            let _ = handle.join();
        }
    }
}

impl AudioCaptureHandle {
    /// Start capturing audio from the requested device (or system default if `None`),
    /// downmixing and resampling every callback buffer into 16 kHz mono f32 chunks.
    pub fn start(device_name: Option<&str>, chunk_tx: Sender<Vec<f32>>) -> Result<Self> {
        let target_device = device_name.map(ToOwned::to_owned);
        let (ready_tx, ready_rx) = mpsc::channel::<Result<()>>();
        let (stop_tx, stop_rx) = mpsc::channel::<()>();

        let join = thread::Builder::new()
            .name("allophone-audio-capture".into())
            .spawn(move || {
                let init_result = (|| -> Result<cpal::Stream> {
                    let host = cpal::default_host();
                    let device = match target_device.as_deref() {
                        Some(target) => host
                            .input_devices()?
                            .find(|d| d.name().ok().as_deref() == Some(target))
                            .ok_or_else(|| anyhow!("Audio input device not found: {target}"))?,
                        None => host
                            .default_input_device()
                            .ok_or_else(|| anyhow!("No default microphone detected"))?,
                    };

                    let config = device
                        .default_input_config()
                        .context("Failed to query default input stream configuration")?;
                    let channels = config.channels() as usize;
                    let sample_rate = config.sample_rate().0;

                    let err_fn =
                        |err| tracing::error!(error = %err, "Audio capture stream error");

                    let stream = match config.sample_format() {
                        SampleFormat::F32 => {
                            let tx = chunk_tx.clone();
                            device.build_input_stream(
                                &config.into(),
                                move |data: &[f32], _| {
                                    let mono_16k =
                                        resample_to_mono_16k(data, channels, sample_rate);
                                    let _ = tx.send(mono_16k);
                                },
                                err_fn,
                                None,
                            )?
                        }
                        SampleFormat::I16 => {
                            let tx = chunk_tx.clone();
                            device.build_input_stream(
                                &config.into(),
                                move |data: &[i16], _| {
                                    let floats: Vec<f32> = data
                                        .iter()
                                        .map(|&s| s as f32 / i16::MAX as f32)
                                        .collect();
                                    let mono_16k =
                                        resample_to_mono_16k(&floats, channels, sample_rate);
                                    let _ = tx.send(mono_16k);
                                },
                                err_fn,
                                None,
                            )?
                        }
                        SampleFormat::U16 => {
                            let tx = chunk_tx.clone();
                            device.build_input_stream(
                                &config.into(),
                                move |data: &[u16], _| {
                                    let floats: Vec<f32> = data
                                        .iter()
                                        .map(|&s| (s as f32 / u16::MAX as f32) * 2.0 - 1.0)
                                        .collect();
                                    let mono_16k =
                                        resample_to_mono_16k(&floats, channels, sample_rate);
                                    let _ = tx.send(mono_16k);
                                },
                                err_fn,
                                None,
                            )?
                        }
                        fmt => return Err(anyhow!("Unsupported audio sample format: {fmt:?}")),
                    };

                    stream.play().context("Failed to start microphone stream")?;
                    Ok(stream)
                })();

                match init_result {
                    Ok(stream) => {
                        let _ = ready_tx.send(Ok(()));
                        let _ = stop_rx.recv();
                        drop(stream);
                    }
                    Err(err) => {
                        let _ = ready_tx.send(Err(err));
                    }
                }
            })
            .context("Failed to spawn audio capture thread")?;

        ready_rx
            .recv()
            .context("Audio capture thread exited before reporting status")??;

        Ok(Self {
            stop_tx: Some(stop_tx),
            join: Some(join),
        })
    }
}

/// Downmix interleaved PCM samples to mono and linearly resample to 16 kHz.
pub fn resample_to_mono_16k(interleaved: &[f32], channels: usize, src_rate: u32) -> Vec<f32> {
    if interleaved.is_empty() || channels == 0 || src_rate == 0 {
        return Vec::new();
    }

    let frame_count = interleaved.len() / channels;
    let mut mono = Vec::with_capacity(frame_count);
    for frame in interleaved.chunks_exact(channels) {
        let sum: f32 = frame.iter().copied().sum();
        mono.push(sum / channels as f32);
    }

    if src_rate == TARGET_SAMPLE_RATE {
        return mono;
    }

    let ratio = src_rate as f64 / TARGET_SAMPLE_RATE as f64;
    let out_len = ((mono.len() as f64) / ratio).floor() as usize;
    let mut out = Vec::with_capacity(out_len);

    for i in 0..out_len {
        let src_pos = i as f64 * ratio;
        let idx = src_pos.floor() as usize;
        let frac = (src_pos - idx as f64) as f32;
        let a = mono[idx];
        let b = mono.get(idx + 1).copied().unwrap_or(a);
        out.push(a + (b - a) * frac);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn downmixes_and_resamples_48k_stereo_to_16k_mono() {
        // 480 stereo frames at 48kHz = 10ms -> should become 160 samples at 16kHz.
        let mut stereo = Vec::with_capacity(480 * 2);
        for _ in 0..480 {
            stereo.push(0.4);
            stereo.push(0.2);
        }
        let out = resample_to_mono_16k(&stereo, 2, 48_000);
        assert_eq!(out.len(), 160);
        assert!((out[0] - 0.3).abs() < 1e-5);
    }
}
