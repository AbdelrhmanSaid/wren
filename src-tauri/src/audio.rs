//! Microphone capture, and conversion to the 16 kHz mono audio the recognizer takes.

use std::f64::consts::PI;

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{Data, ErrorKind, FromSample, SampleFormat, SizedSample};
use serde::{Deserialize, Serialize};

pub enum Input {
    /// Mono samples at the source's own rate.
    Samples(Vec<f32>),
    /// The source stopped working; nothing more will come.
    Lost(String),
}

/// A microphone, as macOS knows it.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Microphone {
    pub id: String,
    pub name: String,
}

/// The microphones that are connected.
pub fn microphones() -> Vec<Microphone> {
    let named = |device: cpal::Device| {
        Some(Microphone { id: device.id().ok()?.id().into(), name: device.description().ok()?.name().into() })
    };
    cpal::default_host().input_devices().map(|devices| devices.filter_map(named).collect()).unwrap_or_default()
}

/// A running input. Dropping it closes the microphone.
pub struct Source {
    pub rate: u32,
    _stream: Option<cpal::Stream>,
}

impl Source {
    /// Opens the microphone with the id `wanted`, or the default one if there is none like that. `sink` runs on the
    /// audio thread.
    pub fn microphone(wanted: Option<&str>, sink: impl Fn(Input) + Send + Clone + 'static) -> Result<Source, String> {
        let host = cpal::default_host();
        let chosen = wanted.and_then(|wanted| {
            host.input_devices().ok()?.find(|device| device.id().is_ok_and(|id| id.id() == wanted))
        });
        let device = chosen
            .or_else(|| host.default_input_device())
            .ok_or("No microphone found. Connect one and try again.")?;
        let config = device.default_input_config().map_err(describe)?;
        let (format, rate, channels) = (config.sample_format(), config.sample_rate(), config.channels() as usize);

        let on_error = {
            let sink = sink.clone();
            move |e: cpal::Error| match e.kind() {
                // The stream carries on after these.
                ErrorKind::DeviceChanged | ErrorKind::Xrun | ErrorKind::RealtimeDenied => eprintln!("audio input: {e}"),
                _ => sink(Input::Lost(describe(e))),
            }
        };
        let on_data = move |data: &Data, _: &cpal::InputCallbackInfo| {
            if let Some(mono) = to_mono(data, format, channels) {
                sink(Input::Samples(mono));
            }
        };
        let stream = device
            .build_input_stream_raw(config.into(), format, on_data, on_error, None)
            .map_err(describe)?;
        stream.play().map_err(describe)?;
        Ok(Source { rate, _stream: Some(stream) })
    }

    /// Plays 16-bit mono PCM from a file in real time in place of the microphone, to try the app without speaking.
    #[cfg(debug_assertions)]
    pub fn raw_file(path: &str, rate: u32, sink: impl Fn(Input) + Send + 'static) -> Result<Source, String> {
        let bytes = std::fs::read(path).map_err(|e| format!("{path}: {e}"))?;
        let pcm: Vec<f32> = bytes.chunks_exact(2).map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0).collect();
        std::thread::spawn(move || {
            let mut due = std::time::Instant::now();
            for block in pcm.chunks(rate as usize / 50) {
                sink(Input::Samples(block.to_vec()));
                // Sleeping takes longer than asked, so go by the clock: otherwise the delays add up.
                due += std::time::Duration::from_millis(20);
                std::thread::sleep(due.saturating_duration_since(std::time::Instant::now()));
            }
        });
        Ok(Source { rate, _stream: None })
    }
}

fn describe(e: cpal::Error) -> String {
    match e.kind() {
        ErrorKind::PermissionDenied => {
            "Wren may not use the microphone. Allow it in System Settings, under Privacy & Security.".into()
        }
        ErrorKind::DeviceNotAvailable => "The microphone was disconnected.".into(),
        ErrorKind::DeviceBusy => "Another app is using the microphone. Close it and try again.".into(),
        _ => format!("The microphone could not be used: {e}"),
    }
}

fn to_mono(data: &Data, format: SampleFormat, channels: usize) -> Option<Vec<f32>> {
    fn mix<T: SizedSample>(data: &Data, channels: usize) -> Option<Vec<f32>>
    where
        f32: FromSample<T>,
    {
        let frames = data.as_slice::<T>()?.chunks_exact(channels);
        Some(frames.map(|f| f.iter().map(|&s| f32::from_sample_(s)).sum::<f32>() / channels as f32).collect())
    }
    match format {
        SampleFormat::F32 => mix::<f32>(data, channels),
        SampleFormat::F64 => mix::<f64>(data, channels),
        SampleFormat::I8 => mix::<i8>(data, channels),
        SampleFormat::I16 => mix::<i16>(data, channels),
        SampleFormat::I32 => mix::<i32>(data, channels),
        SampleFormat::U8 => mix::<u8>(data, channels),
        SampleFormat::U16 => mix::<u16>(data, channels),
        _ => None,
    }
}

/// Streaming windowed-sinc resampler to 16 kHz. Removes what 16 kHz cannot carry, so it does not fold back as noise.
pub struct Resampler {
    /// Input samples per output sample.
    step: f64,
    /// Low-pass cutoff, as a fraction of the input rate.
    cutoff: f64,
    half: usize,
    /// Input not fully used yet, starting with `half` samples of history.
    buf: Vec<f32>,
    /// Position in `buf` of the next output sample.
    pos: f64,
}

impl Resampler {
    const ZEROS: f64 = 16.0;

    pub fn new(rate: u32) -> Resampler {
        let step = rate as f64 / tinyasr::SAMPLE_RATE as f64;
        let cutoff = if step > 1.0 { 0.5 / step * 0.95 } else { 0.5 };
        let half = (Self::ZEROS / (2.0 * cutoff)).ceil() as usize;
        Resampler { step, cutoff, half, buf: vec![0.0; half], pos: half as f64 }
    }

    pub fn push(&mut self, x: &[f32]) -> Vec<f32> {
        if self.step == 1.0 {
            return x.to_vec();
        }
        self.buf.extend_from_slice(x);
        let mut out = Vec::with_capacity((x.len() as f64 / self.step) as usize + 1);
        while self.pos as usize + self.half < self.buf.len() {
            let first = self.pos as usize + 1 - self.half;
            let window = &self.buf[first..first + 2 * self.half];
            let (mut sum, mut norm) = (0.0, 0.0);
            for (i, &s) in window.iter().enumerate() {
                let w = self.kernel((first + i) as f64 - self.pos);
                sum += s as f64 * w;
                norm += w;
            }
            out.push((sum / norm) as f32);
            self.pos += self.step;
        }
        let used = (self.pos as usize + 1).saturating_sub(self.half).min(self.buf.len());
        self.buf.drain(..used);
        self.pos -= used as f64;
        out
    }

    /// The last few milliseconds, still waiting for audio after them.
    pub fn finish(&mut self) -> Vec<f32> {
        if self.step == 1.0 { Vec::new() } else { self.push(&vec![0.0; self.half]) }
    }

    fn kernel(&self, t: f64) -> f64 {
        let x = 2.0 * self.cutoff * t;
        let sinc = if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) };
        let hann = 0.5 + 0.5 * (PI * t / self.half as f64).clamp(-PI, PI).cos();
        sinc * hann
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64) -> Vec<f32> {
        (0..rate).map(|i| (2.0 * PI * hz * i as f64 / rate as f64).sin() as f32).collect()
    }

    /// One second of `hz` pushed through in uneven blocks, as a sound card delivers it.
    fn resample(rate: u32, hz: f64) -> Vec<f32> {
        let mut r = Resampler::new(rate);
        let mut out = Vec::new();
        for (i, block) in tone(rate, hz).chunks(441).enumerate() {
            let (a, b) = block.split_at((i * 37) % block.len());
            out.extend(r.push(a));
            out.extend(r.push(b));
        }
        out.extend(r.finish());
        out
    }

    #[test]
    fn speech_band_is_kept() {
        for rate in [8_000, 16_000, 24_000, 44_100, 48_000, 96_000] {
            let out = resample(rate, 1000.0);
            assert!(out.len().abs_diff(16_000) <= 1, "{rate} Hz gave {} samples", out.len());
            let want = tone(16_000, 1000.0);
            for i in 200..15_800 {
                assert!((out[i] - want[i]).abs() < 0.01, "{rate} Hz, sample {i}: {} for {}", out[i], want[i]);
            }
        }
    }

    #[test]
    fn sound_above_the_new_range_is_removed() {
        for rate in [44_100, 48_000, 96_000] {
            let out = resample(rate, 10_000.0);
            let peak = out[200..15_800].iter().fold(0f32, |m, s| m.max(s.abs()));
            assert!(peak < 0.01, "{rate} Hz left a peak of {peak}");
        }
    }
}
