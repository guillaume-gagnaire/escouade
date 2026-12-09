//! Escouade in the car (CAR-2): the native side's calls of the remote API and its voice flow, through the local proxy
//! and the tunnel, to a core of test behind the peer of test of MO-3. The calls (`device_car_state`, `car_agents`),
//! the flow both ways (packets up, states and sound down), its end from either side, its resumption after a cut, the
//! phrase given up past the hold, the refusals after a revocation or a stop, and nothing written to a disk or a log.

mod common;

use std::net::UdpSocket;
use std::time::{Duration, Instant};

use common::fake_core::FakeCore;
use common::{eventually, phone_config, Keys, TestPeer};
use escouade_mobile::car::{
    Car, CarAgentKind, CarAgentState, CarError, CarOptions, CarTarget, CarVoice, CloseReason,
    VoiceEvent, VoiceState, HOLD,
};
use escouade_mobile::tunnel::direct::Direct;
use escouade_mobile::tunnel::{Tunnel, TunnelConfig};
use serde_json::json;

const UP: Duration = Duration::from_secs(10);
const TOKEN: &str = "tok-du-telephone";
const VERSION: &str = "2.4.0";

/// A core of test behind its peer, and the phone's tunnel to it, the device's token in the tunnel's configuration (as
/// the native side reads it from the Keystore or the Keychain).
struct Space {
    core: FakeCore,
    peer: TestPeer,
    tunnel: Tunnel,
    phone: Keys,
    config: TunnelConfig,
}

fn space() -> Space {
    let core = FakeCore::start(TOKEN, VERSION);
    let phone = Keys::new();
    let peer = TestPeer::start(&phone.public, core.addr);
    let config = TunnelConfig {
        device_token: Some(TOKEN.into()),
        ..phone_config(&phone, &peer.keys.public, peer.endpoint)
    };
    let tunnel = Tunnel::start(&config).unwrap();
    assert!(tunnel.wait_up(UP), "{:?}", tunnel.status());
    Space {
        core,
        peer,
        tunnel,
        phone,
        config,
    }
}

/// Short waits, for the tests.
fn quick() -> CarOptions {
    CarOptions {
        call_wait: Duration::from_secs(10),
        hold: Duration::from_secs(3),
        retry: Duration::from_millis(200),
        pong_wait: Duration::from_millis(800),
        ping_every: Duration::from_millis(100),
    }
}

/// The events until one matches `last` (included), within `within`.
fn until(
    voice: &CarVoice,
    within: Duration,
    last: impl Fn(&VoiceEvent) -> bool,
) -> Vec<VoiceEvent> {
    let end = Instant::now() + within;
    let mut seen = Vec::new();
    while Instant::now() < end {
        if let Some(e) = voice.next_event(Duration::from_millis(50)) {
            let done = last(&e);
            seen.push(e);
            if done {
                return seen;
            }
        }
    }
    panic!("not within {within:?}; seen: {seen:?}");
}

fn closed(e: &VoiceEvent) -> bool {
    matches!(e, VoiceEvent::Closed { .. })
}

#[test]
fn the_calls_go_through_the_tunnel_with_origin_car_and_the_token_of_the_proxy() {
    let s = space();
    let car = Car::new(s.tunnel.route(), VERSION);
    car.set_driving(true).unwrap();
    car.set_driving(false).unwrap();
    let agents = car.agents().unwrap();
    assert_eq!(
        agents
            .iter()
            .map(|a| (a.kind, a.name.as_str(), a.state))
            .collect::<Vec<_>>(),
        vec![
            (
                CarAgentKind::Overseer,
                "Chef d'escouade",
                CarAgentState::Working
            ),
            (CarAgentKind::Agent, "tests-e2e", CarAgentState::Waiting),
            (CarAgentKind::Agent, "api", CarAgentState::Working),
        ]
    );
    assert_eq!(agents[1].project.as_deref(), Some("Atlas"));

    assert_eq!(
        s.core.commands(),
        ["device_car_state", "device_car_state", "car_agents"]
    );
    let driving = s.core.args_of("device_car_state");
    assert_eq!(driving[0], json!({ "driving": true, "origin": "car" }));
    assert_eq!(driving[1], json!({ "driving": false, "origin": "car" }));
    assert_eq!(s.core.args_of("car_agents")[0], json!({ "origin": "car" }));
    // The token went in the proxy's header, never in the handshake: this layer never held it.
    let hellos = s.core.state().hellos.clone();
    assert_eq!(hellos.len(), 3);
    for h in hellos {
        assert_eq!(h.header.as_deref(), Some(TOKEN));
        assert_eq!(h.token, "");
    }
    // Each call closed its connection.
    assert!(eventually(Duration::from_secs(5), || s
        .tunnel
        .status()
        .connections
        == 0));
}

#[test]
fn the_voice_flow_goes_both_ways_and_the_phone_hangs_up() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car
        .open_voice(CarTarget::Agent { id: "a1".into() })
        .unwrap();
    for p in [&b"un"[..], b"deux", b"fin"] {
        voice.send(p).unwrap();
    }
    let events = until(&voice, Duration::from_secs(10), |e| {
        matches!(
            e,
            VoiceEvent::State {
                state: VoiceState::Listening,
                ..
            }
        )
    });
    assert_eq!(
        events,
        vec![
            VoiceEvent::State {
                state: VoiceState::Thinking,
                text: Some("tu as dit fin".into())
            },
            VoiceEvent::State {
                state: VoiceState::Speaking,
                text: None
            },
            VoiceEvent::Audio {
                opus: b"opus-1".to_vec()
            },
            VoiceEvent::Audio {
                opus: b"opus-2".to_vec()
            },
            VoiceEvent::State {
                state: VoiceState::Listening,
                text: None
            },
        ]
    );
    assert_eq!(
        s.core.packets(),
        vec![b"un".to_vec(), b"deux".to_vec(), b"fin".to_vec()]
    );
    assert!(s.core.state().up.iter().all(|(c, _)| *c == 1));
    assert_eq!(
        s.core.args_of("car_voice_open"),
        vec![
            json!({ "agent": "a1", "channel": "__CHANNEL__:1", "codec": "opus", "origin": "car" })
        ]
    );
    // One call at a time.
    assert_eq!(
        car.open_voice(CarTarget::Overseer).unwrap_err(),
        CarError::Busy
    );

    voice.hang_up();
    assert!(voice.is_closed());
    assert_eq!(voice.send(b"trop tard").unwrap_err(), CarError::Closed);
    let end = until(&voice, Duration::from_secs(5), closed);
    assert_eq!(
        end.last(),
        Some(&VoiceEvent::Closed {
            reason: CloseReason::HungUp
        })
    );
    assert_eq!(
        s.core.args_of("car_voice_close"),
        vec![json!({ "channel": "__CHANNEL__:1", "origin": "car" })]
    );
    assert!(voice.next_event(Duration::from_millis(200)).is_none());
    // The line is free again: the Overseer is called.
    let again = car.open_voice(CarTarget::Overseer).unwrap();
    assert_eq!(
        s.core.args_of("car_voice_open")[1],
        json!({ "overseer": true, "channel": "__CHANNEL__:1", "codec": "opus", "origin": "car" })
    );
    drop(again);
}

#[test]
fn arreter_tells_the_core_to_stop_its_reading_and_it_listens_again() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car
        .open_voice(CarTarget::Agent { id: "a1".into() })
        .unwrap();
    voice.interrupt().unwrap();
    let events = until(&voice, Duration::from_secs(10), |e| {
        matches!(
            e,
            VoiceEvent::State {
                state: VoiceState::Listening,
                ..
            }
        )
    });
    assert_eq!(
        events.last(),
        Some(&VoiceEvent::State {
            state: VoiceState::Listening,
            text: None
        })
    );
    assert_eq!(
        s.core.args_of("car_voice_interrupt"),
        vec![json!({ "channel": "__CHANNEL__:1", "origin": "car" })]
    );
    voice.hang_up();
    assert_eq!(voice.interrupt().unwrap_err(), CarError::Closed);
}

#[test]
fn the_fallback_sends_what_the_phone_heard_as_a_message_from_the_car() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    car.send_text("a1", "lance les tests").unwrap();
    assert_eq!(
        s.core.args_of("send_message"),
        vec![json!({ "id": "a1", "text": "lance les tests", "attachments": [], "origin": "car" })]
    );
}

#[test]
fn the_core_hangs_up() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car.open_voice(CarTarget::Overseer).unwrap();
    s.core.hang_up("une minute sans parler");
    let end = until(&voice, Duration::from_secs(10), closed);
    assert_eq!(
        end.last(),
        Some(&VoiceEvent::Closed {
            reason: CloseReason::ByCore {
                reason: Some("une minute sans parler".into())
            }
        })
    );
    assert!(voice.is_closed());
    assert_eq!(voice.send(b"x").unwrap_err(), CarError::Closed);
    // The line is free again.
    car.open_voice(CarTarget::Overseer).unwrap();
}

#[test]
fn an_unknown_agent_is_refused_and_frees_the_line() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    assert_eq!(
        car.open_voice(CarTarget::Agent {
            id: "inconnu".into()
        })
        .unwrap_err(),
        CarError::Failed {
            code: "unknown-agent".into(),
            text: "no such agent".into()
        }
    );
    car.open_voice(CarTarget::Agent { id: "a2".into() })
        .unwrap();
    // An app at another version of the same protocol is taken (ESC-834): the core's update no longer stops the car.
    let other = Car::new(s.tunnel.route(), "2.3.9");
    assert!(other.agents().is_ok());
    let said = s.core.state().hellos.last().cloned().unwrap();
    assert_eq!(
        said.protocol,
        Some(u64::from(escouade_mobile::car::PROTOCOL))
    );
    // A core that no longer serves this app's protocol refuses the handshake, and says its version.
    s.core.state().min_client = u64::from(escouade_mobile::car::PROTOCOL) + 1;
    assert!(matches!(
        other.agents().unwrap_err(),
        CarError::Version { server, .. } if server == VERSION
    ));
}

#[test]
fn after_a_cut_of_the_connection_the_flow_resumes_and_what_was_said_goes_on() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car
        .open_voice(CarTarget::Agent { id: "a1".into() })
        .unwrap();
    voice.send(b"avant").unwrap();
    assert!(eventually(Duration::from_secs(5), || s
        .core
        .packets()
        .len()
        == 1));
    s.core.cut();
    // Said during the cut: held, then sent once the flow is back.
    voice.send(b"pendant-1").unwrap();
    voice.send(b"pendant-2").unwrap();
    let events = until(&voice, Duration::from_secs(15), |e| {
        *e == VoiceEvent::Resumed
    });
    assert!(events.contains(&VoiceEvent::Reconnecting), "{events:?}");
    voice.send(b"fin").unwrap();
    until(&voice, Duration::from_secs(10), |e| {
        matches!(
            e,
            VoiceEvent::State {
                state: VoiceState::Listening,
                ..
            }
        )
    });
    let packets = s.core.packets();
    let after: Vec<&[u8]> = packets
        .iter()
        .skip(1)
        .map(Vec::as_slice)
        .filter(|p| *p != b"avant")
        .collect();
    assert_eq!(after, vec![&b"pendant-1"[..], b"pendant-2", b"fin"]);
    // Reopened in the same session, on a new channel, as the same flow.
    let opens = s.core.args_of("car_voice_open");
    assert_eq!(opens.len(), 2);
    assert_eq!(opens[1]["resume"], "v1");
    assert_eq!(opens[1]["channel"], "__CHANNEL__:2");
    assert_eq!(opens[1]["origin"], "car");
    let hellos = s.core.state().hellos.clone();
    assert_eq!(hellos[1].session.as_deref(), Some("s1"));
    assert!(s
        .core
        .state()
        .up
        .iter()
        .any(|(c, p)| *c == 2 && p == b"fin"));
}

#[test]
fn a_phrase_held_without_the_tunnel_is_given_up_after_the_hold_then_the_flow_comes_back() {
    assert_eq!(HOLD, Duration::from_secs(120), "two minutes at most");
    let core = FakeCore::start(TOKEN, VERSION);
    let phone = Keys::new();
    let udp = UdpSocket::bind("127.0.0.1:0").unwrap();
    let port = udp.local_addr().unwrap();
    let core_keys = Keys::new();
    let core_public = core_keys.public;
    let peer = TestPeer::start_on(udp, core_keys, &phone.public, core.addr);
    let tunnel = Tunnel::start(&TunnelConfig {
        device_token: Some(TOKEN.into()),
        ..phone_config(&phone, &core_public, port)
    })
    .unwrap();
    assert!(tunnel.wait_up(UP));
    let car = Car::with_options(tunnel.route(), VERSION, quick());
    let voice = car
        .open_voice(CarTarget::Agent { id: "a1".into() })
        .unwrap();
    voice.send(b"avant").unwrap();
    assert!(eventually(Duration::from_secs(5), || core.packets().len() == 1));

    // The tunnel is cut: the core's peer is gone.
    let keys_again = Keys {
        private: peer.keys.private,
        public: peer.keys.public,
    };
    drop(peer);
    let said = Instant::now();
    voice.send(b"perdu-1").unwrap();
    voice.send(b"perdu-2").unwrap();
    let events = until(&voice, Duration::from_secs(10), |e| {
        matches!(e, VoiceEvent::NotSent { .. })
    });
    let took = said.elapsed();
    assert!(events.contains(&VoiceEvent::Reconnecting), "{events:?}");
    assert!(
        matches!(events.last(), Some(VoiceEvent::NotSent { packets }) if *packets >= 2),
        "{events:?}"
    );
    // Given up at the hold (3 s here), not before, and not much after.
    assert!(
        took >= Duration::from_millis(2900) && took < Duration::from_millis(4500),
        "{took:?}"
    );
    assert!(!voice.is_closed(), "the flow still tries");

    // The core's peer comes back on its port: the flow resumes; what is said now goes.
    let _peer = TestPeer::start_on(
        UdpSocket::bind(port).unwrap(),
        keys_again,
        &phone.public,
        core.addr,
    );
    until(&voice, Duration::from_secs(40), |e| {
        *e == VoiceEvent::Resumed
    });
    voice.send(b"fin").unwrap();
    until(&voice, Duration::from_secs(10), |e| {
        matches!(
            e,
            VoiceEvent::State {
                state: VoiceState::Listening,
                ..
            }
        )
    });
    let packets = core.packets();
    assert!(
        !packets.iter().any(|p| p.starts_with(b"perdu")),
        "given up, never sent"
    );
    assert_eq!(packets.last().map(Vec::as_slice), Some(&b"fin"[..]));
}

#[test]
fn a_revocation_cuts_the_flow_and_the_calls() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car
        .open_voice(CarTarget::Agent { id: "a1".into() })
        .unwrap();
    voice.send(b"un").unwrap();
    s.core.revoke();
    voice.send(b"deux").unwrap();
    let end = until(&voice, Duration::from_secs(10), closed);
    assert_eq!(
        end.last(),
        Some(&VoiceEvent::Closed {
            reason: CloseReason::Revoked
        })
    );
    assert!(voice.is_closed());
    assert_eq!(voice.send(b"trois").unwrap_err(), CarError::Closed);
    assert!(car.is_revoked());
    // Refused at once, without the network.
    let hellos = s.core.state().hellos.len();
    assert_eq!(car.set_driving(true).unwrap_err(), CarError::Revoked);
    assert_eq!(car.agents().unwrap_err(), CarError::Revoked);
    assert_eq!(
        car.open_voice(CarTarget::Overseer).unwrap_err(),
        CarError::Revoked
    );
    assert_eq!(s.core.state().hellos.len(), hellos);
    // A new client of the same device is refused by the core.
    let fresh = Car::new(s.tunnel.route(), VERSION);
    assert_eq!(fresh.agents().unwrap_err(), CarError::Revoked);
    assert!(fresh.is_revoked());
}

#[test]
fn a_stopped_tunnel_closes_the_flow_and_refuses_the_calls() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car.open_voice(CarTarget::Overseer).unwrap();
    // The app forgot the space (MO-4): its tunnel stops.
    s.tunnel.stop();
    let end = until(&voice, Duration::from_secs(10), closed);
    assert_eq!(
        end.last(),
        Some(&VoiceEvent::Closed {
            reason: CloseReason::Stopped
        })
    );
    assert_eq!(car.set_driving(false).unwrap_err(), CarError::Stopped);
    assert_eq!(car.agents().unwrap_err(), CarError::Stopped);
    assert_eq!(
        car.open_voice(CarTarget::Overseer).unwrap_err(),
        CarError::Stopped
    );
    drop((s.peer, s.phone, s.config));
}

#[test]
fn a_space_reached_without_the_tunnel_takes_the_same_calls() {
    let core = FakeCore::start(TOKEN, VERSION);
    let direct = Direct::start(&core.addr.to_string(), Some(TOKEN.into())).unwrap();
    let car = Car::with_options(direct.route(), VERSION, quick());
    assert_eq!(car.agents().unwrap().len(), 3);
    let voice = car.open_voice(CarTarget::Overseer).unwrap();
    voice.send(b"fin").unwrap();
    until(&voice, Duration::from_secs(10), |e| {
        matches!(e, VoiceEvent::Audio { .. })
    });
    assert_eq!(
        core.state().hellos[0].header.as_deref(),
        Some(TOKEN),
        "the direct proxy writes the token too"
    );
    direct.stop();
    assert_eq!(car.agents().unwrap_err(), CarError::Stopped);
}

#[test]
fn a_packet_larger_than_opus_is_refused() {
    let s = space();
    let car = Car::with_options(s.tunnel.route(), VERSION, quick());
    let voice = car.open_voice(CarTarget::Overseer).unwrap();
    assert_eq!(
        voice.send(&vec![0u8; 9000]).unwrap_err(),
        CarError::TooLarge(9000)
    );
    voice.send(&[]).unwrap();
}

/// The words that would write the sound or the text to a disk or a log.
fn forbidden() -> Vec<String> {
    [
        ["std", "::fs"],
        ["File", "::"],
        ["OpenOptions", ""],
        ["print", "ln!"],
        ["eprint", "ln!"],
        ["eprint", "!("],
        ["dbg", "!("],
        ["log", "::"],
        ["tracing", "::"],
        ["temp", "_dir"],
    ]
    .iter()
    .map(|[a, b]| format!("{a}{b}"))
    .collect()
}

#[test]
fn nothing_of_the_car_is_written_to_a_disk_or_a_log() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src/car");
    let mut read = 0;
    for entry in std::fs::read_dir(&dir).unwrap() {
        let path = entry.unwrap().path();
        let text = std::fs::read_to_string(&path).unwrap();
        for word in forbidden() {
            assert!(!text.contains(&word), "{} holds « {word} »", path.display());
        }
        read += 1;
    }
    assert!(read >= 4, "{read} files");
    // And no dependency that logs: the crate has none.
    let manifest = std::fs::read_to_string(
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("Cargo.toml"),
    )
    .unwrap();
    for dep in ["\nlog ", "\ntracing ", "\nenv_logger"] {
        assert!(!manifest.contains(dep), "{dep}");
    }
}

#[cfg(feature = "uniffi")]
#[test]
fn the_bindings_call_the_car_through_the_tunnel() {
    use escouade_mobile::ffi::{MobileTunnel, MobileTunnelConfig};
    let s = space();
    let c = s.config.clone();
    let tunnel = MobileTunnel::start(MobileTunnelConfig {
        private_key: c.private_key,
        peer_public_key: c.peer_public_key,
        preshared_key: c.preshared_key,
        endpoint: c.endpoint,
        address: c.address,
        api: c.api,
        keepalive_secs: c.keepalive_secs,
        device_token: c.device_token,
    })
    .unwrap();
    assert!(eventually(UP, || tunnel.status().state
        == escouade_mobile::ffi::MobileTunnelState::Up));
    let car = tunnel.car(VERSION.into());
    car.device_car_state(true).unwrap();
    assert_eq!(car.car_agents().unwrap().len(), 3);
    let voice = car.car_voice_open(CarTarget::Overseer).unwrap();
    voice.send(b"fin".to_vec()).unwrap();
    let mut got = Vec::new();
    while let Some(e) = voice.next_event(5000) {
        let done = matches!(e, VoiceEvent::Audio { .. });
        got.push(e);
        if done {
            break;
        }
    }
    assert!(
        matches!(got.last(), Some(VoiceEvent::Audio { .. })),
        "{got:?}"
    );
    voice.hang_up();
    assert!(voice.is_closed());
    assert!(!car.is_revoked());
}
