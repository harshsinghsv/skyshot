//! Hands-free listening. Speech is detected on this machine; audio leaves it only
//! once someone has actually spoken, and only to the chosen speech service.

use std::sync::mpsc::{channel, Sender};

use anyhow::{anyhow, bail, Result};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};

const RATE: usize = 16_000;
/// 20 ms.
const FRAME: usize = RATE / 50;

#[derive(Debug, PartialEq)]
pub enum Heard {
    Level(f32),
    Start,
    /// A cough or a click, too short to be speech.
    Noise,
    /// 16 kHz mono WAV.
    Speech(Vec<u8>),
}

pub struct Voice {
    stop: Sender<()>,
}

impl Drop for Voice {
    fn drop(&mut self) {
        let _ = self.stop.send(());
    }
}

impl Voice {
    pub fn start(on: impl FnMut(Heard) + Send + 'static) -> Result<Self> {
        let (stop, stopped) = channel::<()>();
        let (ready, started) = channel::<Result<()>>();
        // The audio stream has to live on the thread that made it.
        std::thread::Builder::new().name("skyshot-ears".into()).spawn(move || match open_mic(on) {
            Ok(stream) => {
                let _ = ready.send(Ok(()));
                let _ = stopped.recv();
                drop(stream);
            }
            Err(e) => {
                let _ = ready.send(Err(e));
            }
        })?;
        started.recv()??;
        Ok(Self { stop })
    }
}

fn open_mic(on: impl FnMut(Heard) + Send + 'static) -> Result<cpal::Stream> {
    let dev = cpal::default_host().default_input_device().ok_or_else(|| anyhow!("no microphone found"))?;
    let cfg = dev.default_input_config()?;
    let (ch, rate, fmt) = (cfg.channels() as usize, cfg.sample_rate() as usize, cfg.sample_format());
    let mut ear = Ear::new(rate, ch, on);
    let err = |_| {};
    let stream = match fmt {
        cpal::SampleFormat::F32 => dev.build_input_stream(cfg.into(), move |d: &[f32], _: &_| ear.push(d.iter().copied()), err, None)?,
        cpal::SampleFormat::I16 => dev.build_input_stream(cfg.into(), move |d: &[i16], _: &_| ear.push(d.iter().map(|s| *s as f32 / 32768.0)), err, None)?,
        cpal::SampleFormat::I32 => {
            dev.build_input_stream(cfg.into(), move |d: &[i32], _: &_| ear.push(d.iter().map(|s| *s as f32 / 2147483648.0)), err, None)?
        }
        f => bail!("unsupported microphone format {f}"),
    };
    stream.play()?;
    Ok(stream)
}

/// Mixes to mono, resamples to 16 kHz by averaging, and feeds whole frames to the detector.
struct Ear<F> {
    rate: usize,
    ch: usize,
    acc: f32,
    n: u32,
    phase: usize,
    chan: usize,
    frame: Vec<f32>,
    vad: Vad,
    on: F,
}

impl<F: FnMut(Heard)> Ear<F> {
    fn new(rate: usize, ch: usize, on: F) -> Self {
        Self { rate, ch: ch.max(1), acc: 0.0, n: 0, phase: 0, chan: 0, frame: Vec::with_capacity(FRAME), vad: Vad::default(), on }
    }

    fn push(&mut self, samples: impl Iterator<Item = f32>) {
        for s in samples {
            self.acc += s;
            self.n += 1;
            self.chan += 1;
            if self.chan < self.ch {
                continue;
            }
            self.chan = 0;
            self.phase += RATE;
            while self.phase >= self.rate {
                self.phase -= self.rate;
                self.frame.push(if self.n > 0 { self.acc / self.n as f32 } else { *self.frame.last().unwrap_or(&0.0) });
                self.acc = 0.0;
                self.n = 0;
                if self.frame.len() == FRAME {
                    for h in self.vad.frame(&self.frame) {
                        (self.on)(h);
                    }
                    self.frame.clear();
                }
            }
        }
    }
}

const ONSET_FRAMES: u32 = 4; // 80 ms of sound before we call it speech
const END_FRAMES: u32 = 32; // 640 ms of quiet ends the sentence
const MIN_VOICED: u32 = 11; // under 220 ms is a cough
const PREROLL: usize = 18 * FRAME; // keep 360 ms from before the onset
const MAX_LEN: usize = 30 * RATE;

/// Energy-based voice activity detection that adapts to the room.
struct Vad {
    floor: f32,
    loud: u32,
    quiet: u32,
    voiced: u32,
    talking: bool,
    buf: Vec<f32>,
    tick: u32,
}

impl Default for Vad {
    fn default() -> Self {
        Self { floor: 0.004, loud: 0, quiet: 0, voiced: 0, talking: false, buf: Vec::new(), tick: 0 }
    }
}

impl Vad {
    fn frame(&mut self, f: &[f32]) -> Vec<Heard> {
        let mut out = Vec::new();
        let rms = (f.iter().map(|s| s * s).sum::<f32>() / f.len() as f32).sqrt();
        self.tick += 1;
        if self.tick % 3 == 0 {
            out.push(Heard::Level((rms * 9.0).min(1.0)));
        }
        let threshold = (self.floor * 3.2).max(0.010);
        // Once talking, a lower bar keeps soft word endings.
        let loud = rms > if self.talking { threshold * 0.6 } else { threshold };
        self.buf.extend_from_slice(f);

        if !self.talking {
            // Follow the room down quickly and up slowly.
            let k = if rms < self.floor { 0.2 } else { 0.02 };
            self.floor = (self.floor + (rms - self.floor) * k).clamp(0.0005, 0.05);
            self.loud = if loud { self.loud + 1 } else { 0 };
            if self.loud >= ONSET_FRAMES {
                self.talking = true;
                self.voiced = self.loud;
                self.quiet = 0;
                out.push(Heard::Start);
            } else if self.buf.len() > PREROLL {
                self.buf.drain(..self.buf.len() - PREROLL);
            }
            return out;
        }

        if loud {
            self.voiced += 1;
            self.quiet = 0;
        } else {
            self.quiet += 1;
        }
        if self.quiet >= END_FRAMES || self.buf.len() >= MAX_LEN {
            let audio = std::mem::take(&mut self.buf);
            out.push(if self.voiced >= MIN_VOICED { Heard::Speech(wav(&audio)) } else { Heard::Noise });
            self.talking = false;
            self.loud = 0;
        }
        out
    }
}

fn wav(samples: &[f32]) -> Vec<u8> {
    let len = samples.len() as u32 * 2;
    let mut v = Vec::with_capacity(44 + len as usize);
    v.extend(b"RIFF");
    v.extend((36 + len).to_le_bytes());
    v.extend(b"WAVEfmt ");
    v.extend(16u32.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend(1u16.to_le_bytes());
    v.extend((RATE as u32).to_le_bytes());
    v.extend((RATE as u32 * 2).to_le_bytes());
    v.extend(2u16.to_le_bytes());
    v.extend(16u16.to_le_bytes());
    v.extend(b"data");
    v.extend(len.to_le_bytes());
    for s in samples {
        v.extend(((s.clamp(-1.0, 1.0) * 32767.0) as i16).to_le_bytes());
    }
    v
}

/// Things speech models "hear" in silence.
pub fn is_noise(text: &str) -> bool {
    let t = text.trim().trim_end_matches(['.', '!', '?']).to_lowercase();
    t.is_empty() || matches!(t.as_str(), "you" | "thank you" | "thanks for watching" | "bye" | "uh" | "um" | "hmm") || t.starts_with(['[', '('])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(ms: usize, amp: f32, rate: usize, ch: usize) -> Vec<f32> {
        (0..ms * rate / 1000)
            .flat_map(|i| std::iter::repeat_n((i as f32 * 220.0 * 6.283 / rate as f32).sin() * amp, ch))
            .collect()
    }

    fn run(rate: usize, ch: usize, parts: &[(usize, f32)]) -> Vec<Heard> {
        let got = std::sync::Arc::new(parking_lot::Mutex::new(Vec::new()));
        let g = got.clone();
        let mut ear = Ear::new(rate, ch, move |h| {
            if !matches!(h, Heard::Level(_)) {
                g.lock().push(h)
            }
        });
        for (ms, amp) in parts {
            ear.push(tone(*ms, *amp, rate, ch).into_iter());
        }
        drop(ear);
        std::sync::Arc::try_unwrap(got).unwrap().into_inner()
    }

    #[test]
    fn hears_a_sentence_at_any_mic_format() {
        for (rate, ch) in [(48_000, 2), (44_100, 1), (16_000, 1), (8_000, 1)] {
            let h = run(rate, ch, &[(1000, 0.002), (900, 0.2), (1000, 0.002)]);
            assert_eq!(h.len(), 2, "{rate} Hz");
            assert_eq!(h[0], Heard::Start);
            let Heard::Speech(w) = &h[1] else { panic!("expected speech") };
            let ms = (w.len() - 44) / 32;
            assert!((1700..2100).contains(&ms), "{rate} Hz gave {ms} ms");
        }
    }

    #[test]
    fn a_click_is_noise_and_a_pause_is_not_the_end() {
        assert_eq!(run(48_000, 1, &[(500, 0.002), (110, 0.3), (1000, 0.002)]), vec![Heard::Start, Heard::Noise]);
        let h = run(48_000, 1, &[(500, 0.002), (400, 0.2), (300, 0.002), (400, 0.2), (1000, 0.002)]);
        assert_eq!(h.len(), 2, "a 300 ms pause must not split the sentence");
    }

    #[test]
    fn ignores_imagined_words() {
        assert!(is_noise(" Thank you. "));
        assert!(is_noise("[BLANK_AUDIO]"));
        assert!(!is_noise("open notepad"));
    }
}
