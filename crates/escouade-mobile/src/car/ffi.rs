//! The car's calls for the native side (CAR-2), through UniFFI's Kotlin and Swift bindings: the CarPlay scene (CAR-4)
//! and Android's `CarAppService` (CAR-5) call them, never the WebView. A space's tunnel (or its direct proxy) gives its
//! client by `car(app_version)`; no token nor key goes through here: the proxy writes the device's token itself.
//!
//! An error reaches Kotlin as `CarException.<Variant>` and Swift as `CarError.<Variant>`.

use std::sync::Arc;
use std::time::Duration;

use super::{Car, CarAgent, CarError, CarTarget, CarVoice, VoiceEvent};
use crate::ffi::{MobileDirect, MobileTunnel};

#[uniffi::export]
impl MobileTunnel {
    /// The car's client of this space; `app_version`: the app's (the core asks for its own).
    pub fn car(&self, app_version: String) -> Arc<MobileCar> {
        Arc::new(MobileCar {
            inner: Car::new(self.inner.route(), &app_version),
        })
    }
}

#[uniffi::export]
impl MobileDirect {
    /// The car's client of this space, reached without the tunnel.
    pub fn car(&self, app_version: String) -> Arc<MobileCar> {
        Arc::new(MobileCar {
            inner: Car::new(self.inner.route(), &app_version),
        })
    }
}

/// The car's client of a space: blocking calls, to make off the main thread.
#[derive(uniffi::Object)]
pub struct MobileCar {
    inner: Car,
}

#[uniffi::export]
impl MobileCar {
    /// `device_car_state`: whether the user drives (at each change, and every 10 minutes).
    pub fn device_car_state(&self, driving: bool) -> Result<(), CarError> {
        self.inner.set_driving(driving)
    }

    /// `car_agents`: the list to draw (the Overseer first, then the agents that wait, then those that work).
    pub fn car_agents(&self) -> Result<Vec<CarAgent>, CarError> {
        self.inner.agents()
    }

    /// `car_voice_open`: calls `target`. One call at a time.
    pub fn car_voice_open(&self, target: CarTarget) -> Result<Arc<MobileCarVoice>, CarError> {
        Ok(Arc::new(MobileCarVoice {
            inner: self.inner.open_voice(target)?,
        }))
    }

    /// Whether the core refused this device: every call is refused from now on.
    pub fn is_revoked(&self) -> bool {
        self.inner.is_revoked()
    }
}

/// A voice flow: the native side sends the microphone's Opus packets, reads the events from a thread of its own, and
/// hangs up.
#[derive(uniffi::Object)]
pub struct MobileCarVoice {
    inner: CarVoice,
}

#[uniffi::export]
impl MobileCarVoice {
    /// An Opus packet of the microphone (48 kHz, mono, 20 ms usually).
    pub fn send(&self, opus: Vec<u8>) -> Result<(), CarError> {
        self.inner.send(&opus)
    }

    /// The next event, waiting up to `timeout_ms`; none when nothing came (or all was read after the end).
    pub fn next_event(&self, timeout_ms: u32) -> Option<VoiceEvent> {
        self.inner
            .next_event(Duration::from_millis(u64::from(timeout_ms)))
    }

    /// Hangs up; the end comes as an event. Returns at once.
    pub fn hang_up(&self) {
        self.inner.hang_up();
    }

    pub fn is_closed(&self) -> bool {
        self.inner.is_closed()
    }
}
