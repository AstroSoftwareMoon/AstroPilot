//! The microphone, recorded natively: browser recording is missing or muted
//! in some system webviews. 16 kHz mono WAV, what speech models want.

use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::Duration;

const RATE: u32 = 16_000;
/// A forgotten push-to-talk stops growing after two minutes.
const MAX_SECONDS: usize = 120;

pub struct Recorder {
    stop: mpsc::Sender<()>,
    done: std::thread::JoinHandle<()>,
    samples: Arc<Mutex<Vec<f32>>>,
    rate: u32,
    level: Arc<AtomicU32>,
}

/// A finished recording.
pub struct Clip {
    pub wav: Vec<u8>,
    pub seconds: f32,
    /// Loudest sample, 0 to 1. Near zero means a muted or blocked microphone.
    pub peak: f32,
}

impl Recorder {
    pub fn start() -> anyhow::Result<Self> {
        let samples = Arc::new(Mutex::new(Vec::new()));
        let level = Arc::new(AtomicU32::new(0));
        let (stop, stopped) = mpsc::channel::<()>();
        let (ready_tx, ready) = mpsc::channel::<anyhow::Result<u32>>();
        let (s, l) = (samples.clone(), level.clone());
        // Audio streams must stay on the thread that opened them.
        let done = std::thread::Builder::new().name("astropilot-mic".into()).spawn(move || match open(s, l) {
            Ok((stream, rate)) => {
                let _ = ready_tx.send(Ok(rate));
                let _ = stopped.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready_tx.send(Err(e));
            }
        })?;
        let rate = ready
            .recv_timeout(Duration::from_secs(10))
            .map_err(|_| anyhow::anyhow!("the microphone did not start / el micrófono no arrancó"))??;
        Ok(Self { stop, done, samples, rate, level })
    }

    /// Loudness right now, 0 to 1, for the meter.
    pub fn level(&self) -> f32 {
        f32::from_bits(self.level.load(Ordering::Relaxed))
    }

    pub fn finish(self) -> Clip {
        let _ = self.stop.send(());
        let _ = self.done.join();
        let raw = std::mem::take(&mut *self.samples.lock().unwrap());
        let mono = resample(&raw, self.rate, RATE);
        let peak = mono.iter().fold(0.0f32, |m, v| m.max(v.abs()));
        Clip { wav: wav(&mono), seconds: mono.len() as f32 / RATE as f32, peak }
    }
}

fn open(samples: Arc<Mutex<Vec<f32>>>, level: Arc<AtomicU32>) -> anyhow::Result<(cpal::Stream, u32)> {
    let device = cpal::default_host()
        .default_input_device()
        .ok_or_else(|| anyhow::anyhow!("no microphone found / no se encontró ningún micrófono"))?;
    let config = device.default_input_config()?;
    let (rate, format) = (config.sample_rate(), config.sample_format());
    let stream = match format {
        SampleFormat::F32 => build::<f32>(&device, config.into(), samples, level),
        SampleFormat::I16 => build::<i16>(&device, config.into(), samples, level),
        SampleFormat::U16 => build::<u16>(&device, config.into(), samples, level),
        SampleFormat::I32 => build::<i32>(&device, config.into(), samples, level),
        other => anyhow::bail!("microphone format {other} is not supported"),
    }?;
    stream.play()?;
    Ok((stream, rate))
}

fn build<T>(
    device: &cpal::Device,
    config: cpal::StreamConfig,
    samples: Arc<Mutex<Vec<f32>>>,
    level: Arc<AtomicU32>,
) -> anyhow::Result<cpal::Stream>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let channels = config.channels.max(1) as usize;
    let limit = config.sample_rate as usize * MAX_SECONDS;
    let on_data = move |data: &[T], _: &cpal::InputCallbackInfo| {
        let mut peak = 0.0f32;
        let mut out = samples.lock().unwrap();
        for f in data.chunks(channels) {
            let v = f.iter().map(|s| f32::from_sample(*s)).sum::<f32>() / f.len() as f32;
            peak = peak.max(v.abs());
            if out.len() < limit {
                out.push(v);
            }
        }
        level.store(peak.min(1.0).to_bits(), Ordering::Relaxed);
    };
    Ok(device.build_input_stream(config, on_data, |e| tracing::warn!("microphone: {e}"), None)?)
}

/// Average down (a simple low-pass) or interpolate up to the wanted rate.
fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let step = from as f64 / to as f64;
    (0..(input.len() as f64 / step) as usize)
        .map(|i| {
            let a = i as f64 * step;
            if step > 1.0 {
                let (lo, hi) = (a as usize, ((a + step) as usize).min(input.len()));
                input[lo..hi].iter().sum::<f32>() / (hi - lo).max(1) as f32
            } else {
                let lo = a as usize;
                let hi = (lo + 1).min(input.len() - 1);
                input[lo] + (input[hi] - input[lo]) * (a - lo as f64) as f32
            }
        })
        .collect()
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let bytes = samples.len() as u32 * 2;
    let mut w = Vec::with_capacity(44 + bytes as usize);
    w.extend(b"RIFF");
    w.extend((36 + bytes).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend(1u16.to_le_bytes()); // PCM
    w.extend(1u16.to_le_bytes()); // mono
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 2).to_le_bytes());
    w.extend(2u16.to_le_bytes());
    w.extend(16u16.to_le_bytes());
    w.extend(b"data");
    w.extend(bytes.to_le_bytes());
    for s in samples {
        w.extend(((s.clamp(-1.0, 1.0) * i16::MAX as f32) as i16).to_le_bytes());
    }
    w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clips_are_16k_mono() {
        let tone: Vec<f32> = (0..48_000).map(|i| (i as f32 * 440.0 * std::f32::consts::TAU / 48_000.0).sin() * 0.5).collect();
        let down = resample(&tone, 48_000, RATE);
        assert_eq!(down.len(), 16_000);
        assert!(down.iter().fold(0.0f32, |m, v| m.max(*v)) > 0.45);
        assert_eq!(resample(&tone[..8_000], 8_000, RATE).len(), 16_000);
        let w = wav(&down);
        assert_eq!(&w[..4], b"RIFF");
        assert_eq!(w.len(), 44 + 32_000);
    }
}
