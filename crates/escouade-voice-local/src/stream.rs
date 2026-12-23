//! The voice of a call (CAR-3, ESC-725, `docs/CAR.md` § 4 and 8.6): the sound comes from a phone as Opus packets
//! instead of the microphone, and the agent's voice goes back to it as Opus packets instead of the speakers. Opus at
//! 48 kHz, mono, 20 ms a packet, by a codec written in Rust alone (`opus-pure`: no C, nothing to build, on the desktop as
//! in `escouade-server`).
//!
//! - [`Fed`] is a [`Source`] whose listening is fed by [`Fed::push`] (the decoded packets of a call), not by a device.
//! - [`OpusIn`] decodes a packet, [`OpusOut`] encodes 20 ms.
//! - [`opus_frames`] encodes the frames it is given and hands each packet on; [`voice_output`] is an [`Output`] that
//!   gives it what is read, 20 ms at a time, in real time.
//!
//! Nothing here keeps the sound: a packet decoded goes to the listening and is forgotten, a frame encoded goes to its
//! sender and is forgotten. Nothing is written to a disk or a log.

use crate::source::{Capture, Device, Sink, Source};
use crate::speech::output::{Frames, Output, Paced};
use crate::VoiceError;
use opus_pure::{Application, OpusDecoder, OpusEncoder, MAX_PACKET_BYTES};
use parking_lot::Mutex;
use std::sync::Arc;
use std::time::Duration;

/// The rate of a call's sound, both ways.
pub const RATE: u32 = 48_000;
/// The samples of a packet of 20 ms.
pub const FRAME: usize = RATE as usize / 50;
/// The largest packet a phone sends (`docs/CAR.md` § 8.6).
pub const MAX_PACKET: usize = 8 << 10;
/// The longest packet decoded: 120 ms, the longest Opus has.
const MAX_SAMPLES: usize = FRAME * 6;
/// How far ahead of the clock the voice is sent: what the phone keeps in its buffer against the network's jitter.
pub const LEAD: Duration = Duration::from_millis(120);

/// Why a packet could not be read or made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OpusError {
    TooLarge(usize),
    Codec(String),
}

impl std::fmt::Display for OpusError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            OpusError::TooLarge(n) => write!(f, "an Opus packet of {n} bytes, past {MAX_PACKET}"),
            OpusError::Codec(e) => write!(f, "Opus: {e}"),
        }
    }
}

impl std::error::Error for OpusError {}

/// The decoder of a call's packets: mono, 48 kHz.
pub struct OpusIn(OpusDecoder);

impl OpusIn {
    pub fn new() -> Result<Self, OpusError> {
        OpusDecoder::new(RATE as i32, 1)
            .map(Self)
            .map_err(|e| OpusError::Codec(e.to_string()))
    }

    /// The samples of `packet` (mono, 48 kHz, in [-1, 1]).
    pub fn decode(&mut self, packet: &[u8]) -> Result<Vec<f32>, OpusError> {
        if packet.len() > MAX_PACKET {
            return Err(OpusError::TooLarge(packet.len()));
        }
        let mut out = vec![0f32; MAX_SAMPLES];
        let n = self
            .0
            .decode(packet, MAX_SAMPLES, &mut out)
            .map_err(|e| OpusError::Codec(e.to_string()))?;
        out.truncate(n);
        for s in &mut out {
            *s = s.clamp(-1.0, 1.0);
        }
        Ok(out)
    }
}

/// The encoder of the voice a call hears: mono, 48 kHz, made for speech.
pub struct OpusOut(OpusEncoder);

impl OpusOut {
    pub fn new() -> Result<Self, OpusError> {
        let mut e = OpusEncoder::new(RATE as i32, 1, Application::Voip)
            .map_err(|e| OpusError::Codec(e.to_string()))?;
        // About 3 kB/s: a voice heard well, through a 4G tunnel (`docs/CAR.md` § 4.3).
        e.bitrate_bps = 24_000;
        Ok(Self(e))
    }

    /// The packet of `frame`: `FRAME` samples (padded with silence, or cut, to that).
    pub fn encode(&mut self, frame: &[f32]) -> Result<Vec<u8>, OpusError> {
        let mut pcm = frame.to_vec();
        pcm.resize(FRAME, 0.0);
        let mut packet = vec![0u8; MAX_PACKET_BYTES];
        let n = self
            .0
            .encode(&pcm, FRAME, &mut packet)
            .map_err(|e| OpusError::Codec(e.to_string()))?;
        packet.truncate(n);
        Ok(packet)
    }
}

/// What takes each packet of the voice, as it is made.
pub type Packets = Arc<dyn Fn(Vec<u8>) + Send + Sync>;

/// What a call plays to its phone: each frame of 20 ms encoded in Opus and its packet handed to `send`. One encoder for
/// the call, as the phone has one decoder: its voice and its two sounds (`cues`) are one stream.
pub fn opus_frames(send: Packets) -> Result<Frames, OpusError> {
    let encoder = Mutex::new(OpusOut::new()?);
    Ok(Arc::new(move |frame: &[f32]| {
        match encoder.lock().encode(frame) {
            Ok(packet) => send(packet),
            Err(e) => log::warn!("car voice: a frame not encoded ({e})"),
        }
    }))
}

/// The output of a call's voice: what is read given to `frames` (`opus_frames`), 20 ms at a time, `LEAD` ahead of the
/// clock. Its level, for the conversation, is what was given last.
pub fn voice_output(frames: Frames) -> Arc<dyn Output> {
    Arc::new(Paced {
        rate: RATE,
        lead: LEAD,
        frames: Arc::new(move |frame: &[f32]| {
            // Silence is not sent: the phone plays nothing between two sentences.
            if !crate::audio::all_zero(frame) {
                frames(frame);
            }
        }),
    })
}

/// A source fed by a call: its listening takes what [`Fed::push`] is given, at `RATE`. One listening at a time.
#[derive(Default)]
pub struct Fed {
    sink: Arc<Mutex<Option<crate::source::Samples>>>,
}

impl Fed {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// Samples heard (mono, `RATE`): to the listening, if one is open; else dropped.
    pub fn push(&self, samples: &[f32]) {
        if let Some(take) = self.sink.lock().as_mut() {
            take(samples);
        }
    }

    /// Whether a listening takes what is pushed.
    pub fn listening(&self) -> bool {
        self.sink.lock().is_some()
    }

    /// The source of a conversation, fed by this.
    pub fn source(self: &Arc<Self>) -> Box<dyn Source> {
        Box::new(FedSource(self.clone()))
    }
}

struct FedSource(Arc<Fed>);

/// A listening of a fed source: dropped, nothing more reaches its sink.
struct FedCapture(Arc<Mutex<Option<crate::source::Samples>>>);

impl Capture for FedCapture {
    fn rate(&self) -> u32 {
        RATE
    }
}

impl Drop for FedCapture {
    fn drop(&mut self) {
        self.0.lock().take();
    }
}

impl Source for FedSource {
    fn open(&self, _device: &str, sink: Sink) -> Result<Box<dyn Capture>, VoiceError> {
        let mut held = self.0.sink.lock();
        if held.is_some() {
            return Err(VoiceError::AlreadyListening);
        }
        *held = Some(sink.samples);
        Ok(Box::new(FedCapture(self.0.sink.clone())))
    }

    fn devices(&self) -> Vec<Device> {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    fn tone(ms: usize, hz: f32) -> Vec<f32> {
        (0..RATE as usize * ms / 1000)
            .map(|i| 0.4 * (i as f32 * hz * std::f32::consts::TAU / RATE as f32).sin())
            .collect()
    }

    #[test]
    fn a_voice_goes_through_opus_and_comes_back_alike() {
        let (mut enc, mut dec) = (OpusOut::new().unwrap(), OpusIn::new().unwrap());
        let said = tone(400, 220.0);
        let mut heard = Vec::new();
        for frame in said.chunks(FRAME) {
            let packet = enc.encode(frame).unwrap();
            assert!(!packet.is_empty() && packet.len() < 400, "{}", packet.len());
            heard.extend(dec.decode(&packet).unwrap());
        }
        assert_eq!(heard.len(), said.len());
        // The codec's delay aside, the level holds.
        let level = |s: &[f32]| crate::audio::level(&s[FRAME * 4..]);
        let (a, b) = (level(&said), level(&heard));
        assert!((a - b).abs() < a * 0.3, "{a} {b}");
    }

    #[test]
    fn a_packet_too_large_is_refused() {
        let mut dec = OpusIn::new().unwrap();
        assert_eq!(
            dec.decode(&vec![0u8; MAX_PACKET + 1]).unwrap_err(),
            OpusError::TooLarge(MAX_PACKET + 1)
        );
    }

    #[test]
    fn a_fed_source_hands_what_it_is_pushed_to_one_listening() {
        let fed = Fed::new();
        let got = Arc::new(AtomicUsize::new(0));
        fed.push(&[0.1; 10]);
        let g = got.clone();
        let source = fed.source();
        let capture = source
            .open(
                "",
                Sink {
                    samples: Box::new(move |s| {
                        g.fetch_add(s.len(), Ordering::Relaxed);
                    }),
                    error: Box::new(|_| {}),
                },
            )
            .unwrap();
        assert_eq!(capture.rate(), RATE);
        assert!(fed.listening());
        let again = source.open(
            "",
            Sink {
                samples: Box::new(|_| {}),
                error: Box::new(|_| {}),
            },
        );
        assert!(matches!(again, Err(VoiceError::AlreadyListening)));
        fed.push(&[0.1; 960]);
        assert_eq!(got.load(Ordering::Relaxed), 960);
        drop(capture);
        assert!(!fed.listening());
        fed.push(&[0.1; 960]);
        assert_eq!(got.load(Ordering::Relaxed), 960);
    }

    #[test]
    fn the_output_of_a_call_sends_its_voice_in_real_time_and_tells_its_end() {
        let packets = Arc::new(Mutex::new(Vec::<Vec<u8>>::new()));
        let p = packets.clone();
        let out = voice_output(opus_frames(Arc::new(move |packet| p.lock().push(packet))).unwrap());
        let (tx, rx) = std::sync::mpsc::channel();
        let started = Instant::now();
        // Piper's rate: brought to 48 kHz.
        let play = out
            .open(
                22_050,
                1.0,
                Box::new(move || {
                    let _ = tx.send(());
                }),
            )
            .unwrap();
        let voice: Vec<f32> = (0..22_050 / 2)
            .map(|i| 0.4 * (i as f32 * 0.05).sin())
            .collect();
        play.push(&voice);
        play.finish();
        rx.recv_timeout(Duration::from_secs(5)).unwrap();
        let took = started.elapsed();
        // Half a second of voice, sent ahead of the clock by `LEAD`.
        assert!(
            took >= Duration::from_millis(330) && took < Duration::from_millis(1500),
            "{took:?}"
        );
        let packets = packets.lock();
        assert!((24..=26).contains(&packets.len()), "{}", packets.len());
        let mut dec = OpusIn::new().unwrap();
        let heard: usize = packets.iter().map(|p| dec.decode(p).unwrap().len()).sum();
        assert_eq!(heard, packets.len() * FRAME);
    }
}
