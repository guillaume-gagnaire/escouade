//! The sound of a call (CAR-4, CAR-5, `docs/CAR.md` § 8.6): the native side captures and plays PCM; this makes the
//! Opus packets it sends ([`OpusUp`]) and reads those of Escouade's voice ([`OpusDown`]). 48 kHz, mono, 20 ms a
//! packet ([`FRAME`] samples), by `opus-pure` (Rust alone), as the core does (`escouade-voice-local::stream`). The
//! sound stays in memory.

use std::sync::Mutex;

use opus_pure::{Application, OpusDecoder, OpusEncoder, MAX_PACKET_BYTES};

use super::voice::MAX_PACKET;
use super::CarError;

/// The rate of a call's sound, both ways.
pub const RATE: u32 = 48_000;
/// The samples of a packet of 20 ms.
pub const FRAME: usize = RATE as usize / 50;
/// The longest packet decoded: 120 ms, the longest Opus has.
const MAX_SAMPLES: usize = FRAME * 6;

fn codec(e: impl std::fmt::Display) -> CarError {
    CarError::Failed {
        code: "opus".into(),
        text: e.to_string(),
    }
}

/// The microphone's sound made into packets: 20 ms at a time, made for speech, about 3 kB/s through a 4G tunnel.
pub struct OpusUp(Mutex<OpusEncoder>);

impl OpusUp {
    pub fn new() -> Result<OpusUp, CarError> {
        let mut e = OpusEncoder::new(RATE as i32, 1, Application::Voip).map_err(codec)?;
        e.bitrate_bps = 24_000;
        Ok(OpusUp(Mutex::new(e)))
    }

    /// The packet of `frame`: [`FRAME`] samples in [-1, 1] (padded with silence, or cut, to that).
    pub fn encode(&self, frame: &[f32]) -> Result<Vec<u8>, CarError> {
        let mut pcm = frame.to_vec();
        pcm.resize(FRAME, 0.0);
        let mut packet = vec![0u8; MAX_PACKET_BYTES];
        let n = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .encode(&pcm, FRAME, &mut packet)
            .map_err(codec)?;
        packet.truncate(n);
        Ok(packet)
    }
}

/// Escouade's voice read from its packets.
pub struct OpusDown(Mutex<OpusDecoder>);

impl OpusDown {
    pub fn new() -> Result<OpusDown, CarError> {
        OpusDecoder::new(RATE as i32, 1)
            .map(|d| OpusDown(Mutex::new(d)))
            .map_err(codec)
    }

    /// The samples of `packet` (mono, 48 kHz, in [-1, 1]).
    pub fn decode(&self, packet: &[u8]) -> Result<Vec<f32>, CarError> {
        if packet.len() > MAX_PACKET {
            return Err(CarError::TooLarge(
                u32::try_from(packet.len()).unwrap_or(u32::MAX),
            ));
        }
        let mut out = vec![0f32; MAX_SAMPLES];
        let n = self
            .0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .decode(packet, MAX_SAMPLES, &mut out)
            .map_err(codec)?;
        out.truncate(n);
        for s in &mut out {
            *s = s.clamp(-1.0, 1.0);
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A voice-like tone: 440 Hz, then 660 Hz.
    fn tone(n: usize) -> Vec<f32> {
        (0..n)
            .map(|i| {
                let t = i as f32 / RATE as f32;
                let f = if i < n / 2 { 440.0 } else { 660.0 };
                0.4 * (2.0 * std::f32::consts::PI * f * t).sin()
            })
            .collect()
    }

    #[test]
    fn a_voice_goes_through_opus_and_comes_back_alike() {
        let (up, down) = (OpusUp::new().unwrap(), OpusDown::new().unwrap());
        let pcm = tone(FRAME * 50);
        let mut back = Vec::new();
        let mut bytes = 0;
        for f in pcm.chunks(FRAME) {
            let p = up.encode(f).unwrap();
            assert!(!p.is_empty() && p.len() <= MAX_PACKET);
            bytes += p.len();
            let s = down.decode(&p).unwrap();
            assert_eq!(s.len(), FRAME);
            back.extend(s);
        }
        // About 3 kB/s (one second here).
        assert!(bytes < 6_000, "{bytes} bytes a second");
        // The energy comes back (the codec's delay aside).
        let energy = |v: &[f32]| v.iter().map(|x| x * x).sum::<f32>() / v.len() as f32;
        let (a, b) = (energy(&pcm[FRAME * 5..]), energy(&back[FRAME * 5..]));
        assert!((b / a - 1.0).abs() < 0.5, "{a} {b}");
    }

    #[test]
    fn a_short_frame_is_padded_and_a_packet_too_large_refused() {
        let up = OpusUp::new().unwrap();
        let p = up.encode(&[0.1; 100]).unwrap();
        assert_eq!(OpusDown::new().unwrap().decode(&p).unwrap().len(), FRAME);
        assert_eq!(
            OpusDown::new()
                .unwrap()
                .decode(&vec![0u8; MAX_PACKET + 1])
                .unwrap_err(),
            CarError::TooLarge((MAX_PACKET + 1) as u32)
        );
    }
}
