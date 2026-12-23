//! The two sounds of a call from the car that are no voice (ESC-986, `docs/CAR.md` § 8.7): [`taken`], the short one that
//! says a sentence was heard, and [`thinking`], the « pluplup » that comes back while the agent works. [`Cues`] plays
//! them to the phone, on the stream of the voice.
//!
//! Both are pairs of short notes of the band every car's Bluetooth keeps (300 to 3 400 Hz), a fifth up for the first, a
//! fourth up and much lower for the second. Neither can be taken for speech, should the phone's echo canceller let it
//! through: whatever their place in the frames, fewer than `vad`'s 8 loud frames in 12 come of them.

use crate::speech::output::Frames;
use crate::stream::{FRAME, RATE};
use parking_lot::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc};
use std::time::Duration;

/// From one « pluplup » to the next, and from the sound of a sentence taken to the first.
pub const PERIOD: Duration = Duration::from_millis(1500);

/// The silence sent after each of them: a phone that waits for its buffer to fill before it plays (Android's
/// `AudioTrack`, once run dry) plays the sound at once and whole. Nothing is sent between two « pluplup »: what the
/// network held is caught up there.
const PAD: usize = FRAME * 6;

/// A sentence is taken: 880 then 1 320 Hz, 40 ms each, 20 ms apart, soft.
pub fn taken() -> Vec<f32> {
    pair(880.0, 1320.0, 20, 0.18, 0.030)
}

/// The agent works: « pluplup », 660 then 880 Hz, 40 ms each, 40 ms apart, some 10 dB lower and rounder.
pub fn thinking() -> Vec<f32> {
    pair(660.0, 880.0, 40, 0.055, 0.015)
}

/// Two notes of 40 ms, at `low` then `high` Hz, `gap` ms apart, dying away in `decay` s.
fn pair(low: f32, high: f32, gap: usize, peak: f32, decay: f32) -> Vec<f32> {
    let ms = RATE as usize / 1000;
    let mut s = note(low, 40 * ms, peak, decay);
    s.extend(std::iter::repeat_n(0.0, gap * ms));
    s.extend(note(high, 40 * ms, peak, decay));
    s
}

/// A note that rises in 6 ms and ends over 12, both along a cosine: no click.
fn note(hz: f32, len: usize, peak: f32, decay: f32) -> Vec<f32> {
    use std::f32::consts::{PI, TAU};
    let rate = RATE as f32;
    let ramp = |i: usize, over: f32| 0.5 - 0.5 * (PI * (i as f32 / (rate * over)).min(1.0)).cos();
    (0..len)
        .map(|i| {
            let t = i as f32 / rate;
            peak * (-t / decay).exp()
                * ramp(i, 0.006)
                * ramp(len - 1 - i, 0.012)
                * (TAU * hz * t).sin()
        })
        .collect()
}

/// The two sounds of a call, played to `frames`. Each goes whole, ahead of the clock: told to stop, no note is cut
/// (nothing clicks), and the phone has 120 ms of it left at most.
pub struct Cues {
    frames: Frames,
    state: Mutex<State>,
    motifs: AtomicU64,
}

#[derive(Default)]
struct State {
    /// The wait under way: dropped, its thread ends.
    waiting: Option<mpsc::Sender<()>>,
    /// Which wait it is: a thread that wakes as it is told to stop plays nothing more.
    turn: u64,
    closed: bool,
}

impl Cues {
    pub fn new(frames: Frames) -> Arc<Self> {
        Arc::new(Self {
            frames,
            state: Mutex::default(),
            motifs: AtomicU64::new(0),
        })
    }

    /// Plays that a sentence is taken, at once; a wait under way is over.
    pub fn taken(&self) {
        let mut state = self.state.lock();
        state.waiting = None;
        if !state.closed {
            self.play(taken());
        }
    }

    /// The agent works (`on`): « pluplup » every `PERIOD`, the first one after it, until told otherwise. Told the same
    /// again, it goes on as it was. Once told to stop, nothing more is played.
    pub fn wait(self: &Arc<Self>, on: bool) {
        let mut state = self.state.lock();
        if !on {
            state.waiting = None;
            return;
        }
        if state.closed || state.waiting.is_some() {
            return;
        }
        let (tx, rx) = mpsc::channel::<()>();
        state.waiting = Some(tx);
        state.turn += 1;
        let (cues, turn) = (Arc::downgrade(self), state.turn);
        let thread = std::thread::Builder::new()
            .name("car-thinking".into())
            .spawn(move || {
                while rx.recv_timeout(PERIOD) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let Some(cues) = cues.upgrade() else { return };
                    let state = cues.state.lock();
                    if state.waiting.is_none() || state.turn != turn {
                        return;
                    }
                    cues.play(thinking());
                    cues.motifs.fetch_add(1, Ordering::Relaxed);
                }
            });
        if let Err(e) = thread {
            log::warn!("car voice: no thinking sound ({e})");
        }
    }

    /// The call is over: nothing is played any more.
    pub fn close(&self) {
        let mut state = self.state.lock();
        state.waiting = None;
        state.closed = true;
    }

    /// How many « pluplup » were played.
    pub fn motifs(&self) -> u64 {
        self.motifs.load(Ordering::Relaxed)
    }

    fn play(&self, mut sound: Vec<f32>) {
        sound.resize(sound.len().next_multiple_of(FRAME) + PAD, 0.0);
        for frame in sound.chunks(FRAME) {
            (self.frames)(frame);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stream::{OpusIn, OpusOut};
    use crate::vad::{rms, Endpointer};
    use std::time::Instant;

    const R: f32 = RATE as f32;

    fn both() -> [(&'static str, Vec<f32>); 2] {
        [("taken", taken()), ("thinking", thinking())]
    }

    fn peak(s: &[f32]) -> f32 {
        s.iter().fold(0f32, |m, x| m.max(x.abs()))
    }

    /// A sound as the phone plays it: through Opus, some silence after it.
    fn played(sound: &[f32]) -> Vec<f32> {
        let mut pcm = sound.to_vec();
        pcm.resize(pcm.len().div_ceil(FRAME) * FRAME + FRAME * 15, 0.0);
        let (mut enc, mut dec) = (OpusOut::new().unwrap(), OpusIn::new().unwrap());
        pcm.chunks(FRAME)
            .flat_map(|f| dec.decode(&enc.encode(f).unwrap()).unwrap())
            .collect()
    }

    /// `s` in the cabin of a car: its reverberation (60 dB in 80 ms), as loud as a quarter of the sound itself.
    fn in_a_car(s: &[f32]) -> Vec<f32> {
        let taps: Vec<(usize, f32)> = (1..=64usize)
            .map(|k| {
                let at = k * 60;
                let sign = if (k * 7919) % 13 < 6 { -1.0 } else { 1.0 };
                (at, sign * (-6.9 * at as f32 / (R * 0.08)).exp())
            })
            .collect();
        let energy = taps.iter().map(|(_, g)| g * g).sum::<f32>().sqrt() * 2.0;
        let mut out = s.to_vec();
        for (at, g) in taps {
            for i in at..s.len() {
                out[i] += s[i - at] * g / energy;
            }
        }
        out
    }

    #[test]
    fn both_sounds_are_short_and_the_thinking_one_is_much_the_lower() {
        for (name, s) in both() {
            let ms = s.len() as f32 * 1000.0 / R;
            assert!((60.0..=150.0).contains(&ms), "{name}: {ms} ms");
        }
        let (taken, thinking) = (peak(&taken()), peak(&thinking()));
        assert!(taken > 0.1 && taken <= 0.2, "{taken}");
        // 9 dB at least under the sound of a sentence taken, itself under a voice's peaks; still heard.
        assert!(thinking > 0.03 && thinking * 2.8 < taken, "{thinking}");
    }

    #[test]
    fn neither_sound_clicks_at_its_start_nor_at_its_end() {
        for (name, s) in both() {
            let p = peak(&s);
            let ms = RATE as usize / 1000;
            assert!(!s.is_empty());
            // Its first and last half millisecond next to nothing, and no jump a sine of its pitch would not make.
            assert!(peak(&s[..ms / 2]) < p * 0.1, "{name}");
            assert!(peak(&s[s.len() - ms / 2..]) < p * 0.1, "{name}");
            let jump = s.windows(2).fold(0f32, |m, w| m.max((w[1] - w[0]).abs()));
            assert!(jump < p * std::f32::consts::TAU * 1400.0 / R, "{name}");
        }
    }

    /// Bluetooth's narrow band (300 to 3 400 Hz) keeps nearly all of both.
    #[test]
    fn a_bluetooth_call_s_narrow_band_keeps_both_sounds() {
        for (name, s) in both() {
            assert!(!s.is_empty());
            let (mut kept, mut all) = (0f32, 0f32);
            for k in 0..500 {
                let hz = k as f32 * 20.0;
                let (mut re, mut im) = (0f32, 0f32);
                for (i, x) in s.iter().enumerate() {
                    let a = std::f32::consts::TAU * hz * i as f32 / R;
                    re += x * a.cos();
                    im += x * a.sin();
                }
                let e = re * re + im * im;
                all += e;
                if (300.0..=3400.0).contains(&hz) {
                    kept += e;
                }
            }
            assert!(kept > all * 0.97, "{name}: {}", kept / all);
        }
    }

    /// The most loud frames an `Endpointer` counts in its window of 12 as `mic` comes, at the worst place of the frames.
    fn starts_a_sentence(mic: &[f32], gain: f32, sensitivity: i32) -> bool {
        (0..FRAME).step_by(120).any(|offset| {
            let mut e = Endpointer::new(1200).with_sensitivity(sensitivity);
            // The room before it, quiet.
            for _ in 0..20 {
                e.push(0.0005);
            }
            let mut s = vec![0.0; offset];
            s.extend(mic.iter().map(|x| x * gain));
            s.as_chunks::<FRAME>()
                .0
                .iter()
                .any(|f| e.push(rms(f)).is_some())
        })
    }

    /// Their echo starts no sentence: as loud in the microphone as it was played (no canceller at all), or reverberated by
    /// the cabin at a third of it, at every sensitivity of the microphone.
    #[test]
    fn neither_sound_is_ever_taken_for_a_sentence() {
        for (name, s) in both() {
            assert!(!s.is_empty());
            let dry = played(&s);
            let wet = in_a_car(&dry);
            for sensitivity in [-5, 0, 5] {
                assert!(
                    !starts_a_sentence(&dry, 1.0, sensitivity),
                    "{name}, sensitivity {sensitivity}"
                );
                assert!(
                    !starts_a_sentence(&wet, 0.3, sensitivity),
                    "{name} in a car, sensitivity {sensitivity}"
                );
            }
        }
        // What the test measures does start one: a voice of 200 ms.
        let voice: Vec<f32> = (0..RATE as usize / 4)
            .map(|i| 0.1 * (i as f32 * 200.0 * std::f32::consts::TAU / R).sin())
            .collect();
        assert!(starts_a_sentence(&voice, 1.0, 0));
    }

    /// What `Cues` played: each frame, and when.
    type Heard = Arc<Mutex<Vec<(Instant, Vec<f32>)>>>;

    fn rig() -> (Arc<Cues>, Heard) {
        let heard: Heard = Default::default();
        let h = heard.clone();
        let cues = Cues::new(Arc::new(move |f: &[f32]| {
            h.lock().push((Instant::now(), f.to_vec()))
        }));
        (cues, heard)
    }

    fn sound(heard: &Heard) -> Vec<f32> {
        heard.lock().iter().flat_map(|(_, f)| f.clone()).collect()
    }

    #[test]
    fn a_sentence_taken_sounds_at_once_and_once() {
        let (cues, heard) = rig();
        cues.taken();
        let s = sound(&heard);
        assert!(!s.is_empty() && s.starts_with(&taken()));
        // Silence after it: a phone that waits for its buffer to fill plays it whole, at once.
        assert!(
            s.len() >= taken().len() + FRAME * 5 && s[taken().len()..].iter().all(|x| *x == 0.0)
        );
        std::thread::sleep(PERIOD + Duration::from_millis(300));
        assert_eq!(sound(&heard).len(), s.len());
    }

    #[test]
    fn the_thinking_sound_comes_back_until_told_and_never_after() {
        let (cues, heard) = rig();
        cues.wait(true);
        // Told again (each look at the turn), it keeps its pace.
        let end = Instant::now() + PERIOD * 3 + PERIOD / 2;
        while Instant::now() < end {
            cues.wait(true);
            std::thread::sleep(Duration::from_millis(50));
        }
        assert_eq!(cues.motifs(), 3);
        cues.wait(false);
        let n = heard.lock().len();
        std::thread::sleep(PERIOD + Duration::from_millis(300));
        assert_eq!(heard.lock().len(), n);
        // Again, then closed: for good.
        cues.wait(true);
        std::thread::sleep(PERIOD + Duration::from_millis(300));
        assert_eq!(cues.motifs(), 4);
        cues.close();
        cues.wait(true);
        cues.taken();
        let n = heard.lock().len();
        std::thread::sleep(PERIOD + Duration::from_millis(300));
        assert_eq!(heard.lock().len(), n);
    }

    /// Writes both to WAV files, to listen to them (`ESCOUADE_CUES_WAV=<folder>`): `taken`, then what a sentence taken
    /// and a wait of 8 s sound like.
    #[test]
    fn the_sounds_written_to_listen_to_them() {
        let Ok(dir) = std::env::var("ESCOUADE_CUES_WAV") else {
            return;
        };
        let write = |name: &str, s: &[f32]| {
            let spec = hound::WavSpec {
                channels: 1,
                sample_rate: RATE,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            };
            let path = std::path::Path::new(&dir).join(name);
            let mut w = hound::WavWriter::create(path, spec).unwrap();
            for x in s {
                w.write_sample((x * i16::MAX as f32) as i16).unwrap();
            }
            w.finalize().unwrap();
        };
        let at = |s: &mut Vec<f32>, ms: usize, sound: &[f32]| {
            s.resize(RATE as usize / 1000 * ms, 0.0);
            s.extend_from_slice(sound);
        };
        let period = PERIOD.as_millis() as usize;
        let mut one = Vec::new();
        at(&mut one, 200, &taken());
        at(&mut one, 1000, &[]);
        write("entendu.wav", &one);
        let mut wait = Vec::new();
        for i in 0..5 {
            at(&mut wait, 200 + i * period, &thinking());
        }
        at(&mut wait, 200 + 5 * period, &[]);
        write("je-reflechis.wav", &wait);
        let mut both = Vec::new();
        at(&mut both, 200, &taken());
        for i in 1..=5 {
            at(&mut both, 200 + i * period, &thinking());
        }
        at(&mut both, 200 + 6 * period, &[]);
        write("entendu-puis-je-reflechis.wav", &both);
    }
}
