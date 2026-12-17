//! MT-5 against the real `escouade-team-server` (`docs/TEAM-MULTI.md` §6.3, §7.1, §7.3): the team code drawn by an
//! administrator's device and kept in the team's stream with its generation, the card put under the lookup alone, the
//! requests key wrapped for the administrators alone, « Vérifier chaque arrivée » off by default, in the stream and on
//! the card, out of the server's reach. **Every request** of every device is read: none carries the code nor a key
//! drawn from it, only its lookup.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use escouade_team::crypto::teamcode::CardAdmin;
use escouade_team::crypto::{Arrival, ObjectId, Role, TeamCode};
use escouade_team::teamcode::{self, Context, Expiry, Gesture, View, ARRIVAL_STREAM};
use escouade_team::{wire, Team};

const CERT: [u8; 32] = [0xce; 32];

fn now() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap()
        .as_secs() as i64
}

fn ctx() -> Context {
    Context {
        name: "Acme".into(),
        admins: vec![CardAdmin {
            member: hex::encode(member(1).0),
            name: "Léa Moreau".into(),
        }],
        server_cert: Some(CERT),
        now: now(),
    }
}

/// As the core reads a team: its stream first (the epochs, the roles), then the arrivals.
async fn read(t: &mut Team) -> View {
    t.sync().await.expect("the team is read");
    teamcode::read(t, &ctx())
        .await
        .expect("the arrivals are read")
}

async fn change(t: &mut Team, g: Gesture) -> View {
    t.sync().await.expect("the team is read");
    teamcode::change(t, &ctx(), g)
        .await
        .expect("the gesture is done")
}

fn new_code() -> Gesture {
    Gesture::New {
        role: Arrival::Member,
        expires: None,
    }
}

fn code_of(v: &View) -> TeamCode {
    TeamCode::parse(&v.code.as_ref().expect("a code").code).unwrap()
}

/// A device of another team on the same server: a newcomer with a session (its account), who has the code.
async fn newcomer(w: &World) -> (Place, Team) {
    let p = w.place();
    let t = w.create(&p, member(9)).await;
    (p, t)
}

async fn open(p: &Place, code: &TeamCode) -> Option<escouade_team::crypto::OpenedCard> {
    teamcode::open_card(&*p.liar, code, now())
        .await
        .expect("the card is asked")
}

fn holds(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

/// Every byte the server keeps on its disk.
fn server_bytes(w: &World) -> Vec<u8> {
    fn walk(dir: &std::path::Path, out: &mut Vec<u8>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                walk(&p, out);
            } else if let Ok(b) = std::fs::read(&p) {
                out.extend(b);
            }
        }
    }
    let mut out = Vec::new();
    walk(&w.server.folder, &mut out);
    out
}

/// Criterion 1: the server sees the lookup alone. Every request of the administrator, a member and a newcomer, through
/// every gesture (set, settings, « Vérifier chaque arrivée », « Nouveau code », « Désactiver », set again) and the
/// card read, is read whole: neither the code (in any of its forms) nor the card key nor the request key is in one,
/// nor on the server's disk. The lookup is (the control that the reading reads).
async fn the_server_sees_only_the_lookup_of_the_code(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let (pn, _newcomer) = newcomer(&w).await;
    for p in [&pa, &pb, &pn] {
        *p.liar.seen.lock().unwrap() = Some(Vec::new());
    }

    read(&mut alice).await;
    let mut codes = Vec::new();
    let v = change(&mut alice, new_code()).await;
    codes.push(code_of(&v));
    change(
        &mut alice,
        Gesture::Settings {
            role: Arrival::Admin,
            expires: Expiry::Week.at(now()),
        },
    )
    .await;
    change(&mut alice, Gesture::Verify(true)).await;
    let v = change(&mut alice, new_code()).await;
    codes.push(code_of(&v));
    assert!(open(&pn, &codes[1]).await.is_some());
    assert!(open(&pn, &codes[0]).await.is_none());
    change(&mut alice, Gesture::Disable).await;
    let v = change(&mut alice, new_code()).await;
    codes.push(code_of(&v));
    assert!(open(&pn, &codes[2]).await.is_some());
    read(&mut bob).await;
    read(&mut alice).await;

    let seen: Vec<Seen> = [&pa, &pb, &pn]
        .iter()
        .flat_map(|p| p.liar.seen.lock().unwrap().take().unwrap())
        .collect();
    assert!(seen.len() > 20, "{} requests read", seen.len());
    let disk = server_bytes(&w);
    let mut lookups_seen = 0;
    for code in &codes {
        let keys = code.keys();
        let compact = code.compact();
        let forbidden: Vec<Vec<u8>> = vec![
            compact.as_bytes().to_vec(),
            compact.to_ascii_lowercase().into_bytes(),
            code.grouped().into_bytes(),
            code.as_bytes().to_vec(),
            hex::encode(code.as_bytes()).into_bytes(),
            keys.card.to_vec(),
            hex::encode(*keys.card).into_bytes(),
            keys.request.to_vec(),
            hex::encode(*keys.request).into_bytes(),
        ];
        for (what, body) in &seen {
            for f in &forbidden {
                assert!(
                    !holds(what.as_bytes(), f) && !holds(body, f),
                    "a form of the code or of a key drawn from it in {what}"
                );
            }
        }
        for f in &forbidden {
            assert!(!holds(&disk, f), "a form of the code on the server's disk");
        }
        // The control: the lookup goes, in the path of the card read or in the body of the code set.
        let lookup_hex = hex::encode(keys.lookup);
        if seen
            .iter()
            .any(|(what, body)| what.contains(&lookup_hex) || holds(body, &keys.lookup))
        {
            lookups_seen += 1;
        }
    }
    assert_eq!(lookups_seen, codes.len(), "each code's lookup went");
    w.finish().await;
}

/// Criterion 2: the card, sealed and signed, carries the fields of §7.1 (the server's certificate among them); under
/// another code it finds nothing; changed by the server, served for another team, or another team's card served under
/// this lookup, it is refused.
async fn the_card_carries_its_fields_and_is_refused_changed_or_under_another_code(
    backend: Backend,
) {
    let w = World::on(&backend).await;
    let pa = w.place();
    let mut alice = w.create(&pa, member(1)).await;
    let (pn, newcomer) = newcomer(&w).await;
    read(&mut alice).await;
    let expires = Expiry::Month.at(now());
    let v = change(
        &mut alice,
        Gesture::New {
            role: Arrival::Member,
            expires,
        },
    )
    .await;
    let code = code_of(&v);
    let opened = open(&pn, &code).await.expect("the card opens");
    let card = &opened.card;
    assert_eq!(card.team, alice.id());
    assert_eq!(card.name, "Acme");
    assert_eq!(card.group_id, alice.device().group_id().unwrap());
    assert_eq!(card.fingerprint, alice.device().fingerprint().unwrap().0);
    assert_eq!(card.admins, ctx().admins);
    assert_eq!(card.requests_key.len(), 32);
    assert!(card.requests_epoch >= 1);
    assert_eq!(card.generation, 1);
    assert_eq!(card.role, Arrival::Member);
    assert_eq!(card.expires, expires.map(|e| e as u64));
    assert!(!card.verify_arrivals, "off by default");
    assert_eq!(card.server_cert, Some(CERT));
    // Signed by the leaf of the administrator's device.
    assert_eq!(opened.author, alice.device().signature_key());

    // Another code: nothing on this server.
    assert!(open(&pn, &TeamCode::from_bytes([3; 10])).await.is_none());

    // The server changes a byte of the card: refused.
    pn.liar.lies.lock().unwrap().card_flip = true;
    assert!(teamcode::open_card(&*pn.liar, &code, now()).await.is_err());
    pn.liar.lies.lock().unwrap().card_flip = false;
    // The server says the card is another team's (the associated data): refused.
    let real = escouade_team::client::code_card(&*pn.liar, &code.keys().lookup)
        .await
        .unwrap()
        .unwrap();
    pn.liar.lies.lock().unwrap().card_swap = Some(wire::CodeCard {
        team: newcomer.id().to_vec(),
        ..real.clone()
    });
    assert!(teamcode::open_card(&*pn.liar, &code, now()).await.is_err());
    // The server serves under this lookup the card of another team's code: it does not open under this code.
    let pb = w.place();
    let mut other = w.create(&pb, member(5)).await;
    read(&mut other).await;
    let theirs = code_of(&change(&mut other, new_code()).await);
    let their_card = escouade_team::client::code_card(&*pn.liar, &theirs.keys().lookup)
        .await
        .unwrap()
        .unwrap();
    pn.liar.lies.lock().unwrap().card_swap = Some(their_card);
    assert!(teamcode::open_card(&*pn.liar, &code, now()).await.is_err());
    pn.liar.lies.lock().unwrap().card_swap = None;
    assert!(open(&pn, &code).await.is_some());
    w.finish().await;
}

/// Criterion 3: set, replace (« Nouveau code »), change in place, disable, expire; the generation; the codes replaced
/// kept seven days to check the requests made under them.
async fn set_replace_disable_and_expire_with_the_generation(backend: Backend) {
    let w = World::on(&backend).await;
    let pa = w.place();
    let mut alice = w.create(&pa, member(1)).await;
    let (pn, _newcomer) = newcomer(&w).await;
    let v = read(&mut alice).await;
    assert!(v.code.is_none(), "no code until an administrator sets one");
    assert!(v.holds, "the administrator's device holds the requests key");

    let v = change(&mut alice, new_code()).await;
    let first = code_of(&v);
    assert_eq!(v.code.as_ref().unwrap().generation, 1);
    assert!(v.published);
    assert!(open(&pn, &first).await.is_some());

    // In place: the same code, the same generation, the card made again.
    let v = change(
        &mut alice,
        Gesture::Settings {
            role: Arrival::Admin,
            expires: Expiry::Day.at(now()),
        },
    )
    .await;
    assert_eq!(code_of(&v), first);
    assert_eq!(v.code.as_ref().unwrap().generation, 1);
    let card = open(&pn, &first).await.unwrap().card;
    assert_eq!(card.role, Arrival::Admin);
    assert!(card.expires.is_some());

    // « Nouveau code »: generation 2, the first finds nothing, and stays kept to check its requests.
    let v = change(&mut alice, new_code()).await;
    let second = code_of(&v);
    assert_ne!(second, first);
    assert_eq!(v.code.as_ref().unwrap().generation, 2);
    assert!(open(&pn, &first).await.is_none());
    assert_eq!(open(&pn, &second).await.unwrap().card.generation, 2);
    assert_eq!(v.ended.len(), 1);
    assert_eq!(v.ended[0].generation, 1);
    let kept = teamcode::codes_for_requests(&alice, now()).unwrap();
    assert_eq!(kept.iter().map(|(g, _)| *g).collect::<Vec<_>>(), vec![2, 1]);
    assert_eq!(kept[1].1, first);
    // Seven days on, only the current one.
    let later = teamcode::codes_for_requests(&alice, now() + 7 * 24 * 3600 + 1).unwrap();
    assert_eq!(later.iter().map(|(g, _)| *g).collect::<Vec<_>>(), vec![2]);

    // « Désactiver »: nothing found, both kept.
    let v = change(&mut alice, Gesture::Disable).await;
    assert!(v.code.is_none());
    assert!(!v.published);
    assert_eq!(v.ended.len(), 2);
    assert!(open(&pn, &second).await.is_none());
    // A gesture on no code is refused; a new one is generation 3.
    assert!(teamcode::change(
        &mut alice,
        &ctx(),
        Gesture::Settings {
            role: Arrival::Member,
            expires: None
        }
    )
    .await
    .is_err());
    let v = change(&mut alice, new_code()).await;
    assert_eq!(v.code.as_ref().unwrap().generation, 3);

    // Expire: a code of a few seconds finds nothing once past, and says it is expired. A few, not one: the second may
    // turn before the server gets the gesture, which refuses an expiry already past.
    let expires = now() + 3;
    let v = change(
        &mut alice,
        Gesture::Settings {
            role: Arrival::Member,
            expires: Some(expires),
        },
    )
    .await;
    let third = code_of(&v);
    loop {
        let asked = now();
        if open(&pn, &third).await.is_none() {
            break;
        }
        assert!(asked < expires, "an expired code still opens its card");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    assert!(now() >= expires, "the card opens until the code expires");
    let v = read(&mut alice).await;
    assert!(v.code.as_ref().unwrap().expired);
    // An expiry already past is refused.
    assert!(teamcode::change(
        &mut alice,
        &ctx(),
        Gesture::New {
            role: Arrival::Member,
            expires: Some(now() - 10)
        }
    )
    .await
    .is_err());
    // The state survives a reading from scratch on this device (the generation is the stream's).
    let v = teamcode::view(&alice, now()).unwrap();
    assert_eq!(v.code.as_ref().unwrap().generation, 3);
    w.finish().await;
}

/// Criterion 3: the requests key is wrapped for the administrators' devices alone; the book (the code) opens on an
/// administrator's device, never on a member's; an administrator who leaves no longer reads the code set after.
async fn the_requests_key_and_the_code_are_the_administrators_alone(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Admin).await;
    // The server learns the roles from an administrator's device.
    alice.serve(NOW).await.unwrap();
    read(&mut alice).await;
    read(&mut carol).await;
    read(&mut alice).await;
    let v = change(&mut alice, new_code()).await;
    let first = code_of(&v);

    let c = read(&mut carol).await;
    assert!(c.holds, "the second administrator's device gets the wrap");
    assert_eq!(code_of(&c), first, "and reads the code");
    let b = read(&mut bob).await;
    assert!(!b.holds, "a member's device holds no key");
    assert!(b.code.is_none(), "nor reads the code");
    assert!(teamcode::codes_for_requests(&bob, now())
        .unwrap()
        .is_empty());
    // A member's gesture is refused on its device, and by the server.
    assert!(teamcode::change(&mut bob, &ctx(), new_code())
        .await
        .is_err());
    let forbidden = bob
        .client()
        .append_project(&ARRIVAL_STREAM.0, b"a key of my own")
        .await;
    assert!(
        forbidden.is_err(),
        "the server keeps no member's entry there"
    );

    // Carol leaves the administrators: the key turns, the code is sealed again to the new pair; she no longer reads
    // the code set after.
    alice.set_role(member(3), Role::Member).await.unwrap();
    alice.serve(NOW).await.unwrap();
    let a = read(&mut alice).await;
    assert_eq!(code_of(&a), first, "the administrator still reads it");
    let v = change(&mut alice, new_code()).await;
    let second = code_of(&v);
    let c = read(&mut carol).await;
    assert!(!c.holds);
    assert!(
        c.code.is_none(),
        "the former administrator does not read the new code"
    );
    assert!(teamcode::codes_for_requests(&carol, now())
        .unwrap()
        .iter()
        .all(|(_, code)| *code != second));
    w.finish().await;
}

/// Criterion 4: « Vérifier chaque arrivée » is off by default, lives in the team's stream (every device of the team
/// reads it there) and on the card, and the server cannot turn it off: an entry it forges, or one a member signed that
/// it slips in, is refused by every device.
async fn verify_each_arrival_is_off_by_default_in_the_stream_and_on_the_card_out_of_the_servers_reach(
    backend: Backend,
) {
    let w = World::on(&backend).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let (pn, _newcomer) = newcomer(&w).await;
    read(&mut alice).await;
    let code = code_of(&change(&mut alice, new_code()).await);
    assert!(!read(&mut bob).await.verify_arrivals, "off by default");
    assert!(!teamcode::verifies_arrivals(&alice).unwrap());
    assert!(!open(&pn, &code).await.unwrap().card.verify_arrivals);

    let v = change(&mut alice, Gesture::Verify(true)).await;
    assert!(v.verify_arrivals);
    assert!(
        read(&mut bob).await.verify_arrivals,
        "a member reads it in the stream"
    );
    assert!(
        open(&pn, &code).await.unwrap().card.verify_arrivals,
        "and the card says it"
    );

    // An administrator turns it off: the stream and the card follow; then on again.
    let v = change(&mut alice, Gesture::Verify(false)).await;
    assert!(!v.verify_arrivals);
    assert!(!read(&mut bob).await.verify_arrivals);
    assert!(!open(&pn, &code).await.unwrap().card.verify_arrivals);
    assert!(
        change(&mut alice, Gesture::Verify(true))
            .await
            .verify_arrivals
    );
    assert!(read(&mut bob).await.verify_arrivals);

    // The server slips in an entry that turns it off: signed by Bob's leaf (a member), sealed under the team's key
    // as a true entry would be; and bytes it makes up.
    let off = wire::encode(&serde_json::json!({ "kind": "verify", "on": false }));
    let sealed = bob
        .device()
        .seal(ARRIVAL_STREAM, ObjectId([7; 16]), 0, &off)
        .unwrap();
    let seq = alice
        .client()
        .read_project(&ARRIVAL_STREAM.0, 0, None)
        .await
        .unwrap()
        .entries
        .last()
        .unwrap()
        .seq;
    for p in [&pa, &pb] {
        let mut lies = p.liar.lies.lock().unwrap();
        lies.project = Some(hex::encode(ARRIVAL_STREAM.0));
        lies.project_inject = vec![
            (seq + 1, wire::encode(&sealed)),
            (seq + 2, b"verify off".to_vec()),
        ];
    }
    let a = read(&mut alice).await;
    assert!(a.verify_arrivals, "the administrator's device keeps it on");
    assert_eq!(a.refused, 2, "both forged entries are refused");
    let b = read(&mut bob).await;
    assert!(b.verify_arrivals, "and so does the member's");
    assert_eq!(b.refused, 2);
    assert!(teamcode::verifies_arrivals(&alice).unwrap());
    assert!(open(&pn, &code).await.unwrap().card.verify_arrivals);
    w.finish().await;
}

/// A code that makes administrators always expires, within thirty days (ESC-910): neither drawn nor changed into one
/// otherwise, and the code in force stays as it was when refused.
async fn a_code_for_administrators_always_expires(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    read(&mut alice).await;
    let code = code_of(&change(&mut alice, new_code()).await);
    let role = Arrival::Admin;
    let long = Some(now() + teamcode::ADMIN_CODE_MAX_SECS + 3600);
    for expires in [None, long] {
        for g in [
            Gesture::New { role, expires },
            Gesture::Settings { role, expires },
        ] {
            assert!(matches!(
                teamcode::change(&mut alice, &ctx(), g).await,
                Err(escouade_team::Error::Refused(_))
            ));
        }
    }
    let v = read(&mut alice).await;
    assert_eq!(code_of(&v), code);
    assert_eq!(v.code.unwrap().role, Arrival::Member);
    for e in [Expiry::Never.for_role(role), Expiry::Month] {
        let expires = e.at(now());
        let v = change(&mut alice, Gesture::New { role, expires }).await;
        assert_eq!(v.code.as_ref().unwrap().expires, expires);
        let card = open(&pn, &code_of(&v)).await.unwrap().card;
        assert_eq!(card.expires, expires.map(|at| at as u64));
    }
    w.finish().await;
}

both!(
    a_code_for_administrators_always_expires,
    the_server_sees_only_the_lookup_of_the_code,
    the_card_carries_its_fields_and_is_refused_changed_or_under_another_code,
    set_replace_disable_and_expire_with_the_generation,
    the_requests_key_and_the_code_are_the_administrators_alone,
    verify_each_arrival_is_off_by_default_in_the_stream_and_on_the_card_out_of_the_servers_reach,
);
