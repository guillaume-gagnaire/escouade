//! AU-5 against the real `escouade-team-server`, its own audit (S1) on: the audit machine (S2) reads the team's group,
//! the directory, the team's file, the circuit breakers, the private store, the claims and the facts of the stations,
//! and names them, never a title; each event of an entry carries its anchor, which the server's events of the same
//! entry repeat, and `escouade-audit verify` cross-checks the two exports: green, then an event removed, changed or
//! invented is found. A project kept to some members it is not among is said, not read.

mod common;

use std::collections::BTreeMap;
use std::time::Duration;

use common::*;
use escouade_audit::verify::{self, Keys, Place as Line, Problem};
use escouade_audit::{Chain, Draft, Emitter, Fact, Id, Record, Source, Time};
use escouade_team::breaker::{self, Scope, What};
use escouade_team::catalog::{self, Listed};
use escouade_team::crypto::{ProjectId, Role};
use escouade_team::machine::{self, Found};
use escouade_team::pairing::{self, PairCode};
use escouade_team::settings::{self, Classify, Sort, TeamFile};
use escouade_team::signing::SigningKey;
use escouade_team::{audit, plugins, PairState, Team};
use serde_json::{json, Value};

both!(the_machine_names_every_source_never_a_title_and_crosses_the_server,);

struct Keys2;

impl Classify for Keys2 {
    fn sort(&self, key: &str) -> Option<Sort> {
        Some(match key {
            "permissions.modes" => Sort::Restrict,
            "proxy.url" => Sort::Sensitive,
            "worktrees.setup" => Sort::Executable,
            _ => return None,
        })
    }
}

const TITLE: &str = "Titre secret zebrafish";

async fn step_until_done(team: &mut Team, pairing: &mut pairing::Pairing) -> PairState {
    for _ in 0..200 {
        match team.pair_step(pairing).await.unwrap() {
            PairState::Waiting | PairState::WaitingForToken => {
                tokio::time::sleep(Duration::from_millis(50)).await
            }
            done => return done,
        }
    }
    panic!("the pairing did not end");
}

/// A machine of the team (OE-1), enrolled by Alice's short code.
async fn enroll(alice: &mut Team, place: &Place) -> Team {
    let mut pairing = alice.pair_start_service(NOW).await.unwrap();
    let code = PairCode::parse(&pairing.code.shown()).unwrap();
    let transport = place.liar.clone();
    let typed = tokio::spawn(async move {
        pairing::fetch_link(&*transport, &code, Duration::from_secs(20)).await
    });
    assert_eq!(step_until_done(alice, &mut pairing).await, PairState::Sent);
    let link = typed.await.unwrap().unwrap();
    let mut machine = Team::join_link(place.setup(), &link).await.unwrap();
    alice.sync_at(NOW).await.unwrap();
    let shown = alice.admissions(NOW);
    let words = machine.join_words().unwrap();
    alice
        .admit_invitation(shown[0].invitation, &words.join(" "), NOW)
        .await
        .unwrap();
    assert!(machine.sync_at(NOW).await.unwrap().joined);
    alice.serve(NOW).await.unwrap();
    machine.sync().await.unwrap();
    machine
}

async fn read(t: &mut Team) {
    t.sync().await.expect("the team is read");
    audit::sync(t).await.expect("the audit is read");
    t.serve(NOW).await.expect("served");
    t.sync().await.expect("the team is read");
}

fn name_of(f: &Found) -> &'static str {
    f.fact.name()
}

fn json_of(f: &Found) -> String {
    let (a, t, d) = f.fact.parts();
    json!({ "actor": a, "target": t, "detail": d }).to_string()
}

/// The machine's events sealed as its outputs would: its own chain, each station's fact under `device`.
fn seal(found: &[Found], emitter: &mut Emitter) -> Vec<String> {
    found
        .iter()
        .map(|f| {
            let source = if f.station {
                Source::Device
            } else {
                Source::Machine
            };
            let team = escouade_audit::Team {
                id: Id::new("team").unwrap(),
                name: None,
            };
            emitter
                .seal_from(
                    source,
                    team,
                    Draft {
                        fact: f.fact.clone(),
                        at: Time::from_millis(f.at),
                        anchor: f.anchor.clone(),
                    },
                    Time::from_millis(f.seen.unwrap_or(f.at)),
                )
                .unwrap()
                .line
        })
        .collect()
}

fn lines(name: &str, ls: &[String]) -> Vec<(Line, String)> {
    ls.iter()
        .enumerate()
        .map(|(i, l)| {
            (
                Line {
                    file: name.into(),
                    line: i + 1,
                },
                l.clone(),
            )
        })
        .collect()
}

async fn the_machine_names_every_source_never_a_title_and_crosses_the_server(backend: Backend) {
    let w = World::on_with(&backend, |c| {
        c.audit.file = Some(c.data.join("out").join("audit.jsonl"));
    })
    .await;
    let (pa, pb, pm) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut m = enroll(&mut alice, &pm).await;
    read(&mut m).await;
    read(&mut alice).await;
    // The machine switches the audit on, and inscribes its signing key.
    let signer = Emitter::generate_key();
    let public = escouade_audit::words::PublicKey::of(&signer.verifying_key());
    assert!(audit::switch(&mut m, true).await.unwrap().on);
    audit::inscribe_signer(&mut m, public.as_str())
        .await
        .unwrap();
    // Alice, an administrator, inscribes the server's key (AU-2), as `escouade-team-server audit-key` prints it.
    let server_key = escouade_audit::words::PublicKey::of(
        &ed25519_dalek::SigningKey::from_bytes(&[7; 32]).verifying_key(),
    );
    audit::inscribe_server_key(&mut alice, "server-0011223344556677", server_key.as_str())
        .await
        .unwrap();

    // Bob comes in after the machine: it lives the commit.
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    read(&mut m).await;
    // A project of the whole team, in the catalog, with the names; a project kept to Alice and Bob.
    let p = alice.create_project(None).await.unwrap();
    let kept = alice
        .create_project(Some([member(1), member(2)].into_iter().collect()))
        .await
        .unwrap();
    for (t, n) in [
        (&mut alice, "Alice Martin"),
        (&mut bob, "Bob Leroy"),
        (&mut m, "build-2"),
    ] {
        t.follow(p).unwrap();
        t.sync_project(p).await.unwrap();
        t.set_name(p, n).unwrap();
        t.sync_project(p).await.unwrap();
    }
    alice.sync_access(kept).await.unwrap();
    for (board, name) in [(p, "api"), (kept, "paie")] {
        catalog::put(
            &mut alice,
            None,
            Listed {
                name: name.into(),
                board: hex::encode(board.0),
                repos: vec![catalog::Repo {
                    url: format!("git@github.com:acme/{name}.git"),
                    folder: name.into(),
                }],
                ..Listed::default()
            },
            NOW,
        )
        .await
        .unwrap();
    }
    // A ticket with a title, taken by Bob.
    let claim = [9u8; 16];
    let mut f = BTreeMap::new();
    f.insert("title".to_owned(), json!(TITLE));
    f.insert(
        "description".to_owned(),
        json!("Une description à ne jamais sortir"),
    );
    f.insert("key".to_owned(), json!("API-7"));
    f.insert("claim".to_owned(), json!(hex::encode(claim)));
    bob.create_ticket(p, f).unwrap();
    bob.sync_project(p).await.unwrap();
    bob.take_claim(p, claim, None).await.unwrap();

    // The role, the team's file, a breaker raised and lifted, the store declared.
    let bob_id = bob.identity().member;
    alice.set_role(bob_id, Role::Admin).await.unwrap();
    let mut file = TeamFile::default();
    file.enforced
        .insert("permissions.modes".into(), json!(["plan", "default"]));
    file.enforced.insert(
        "proxy.url".into(),
        json!("http://user:hunter2@proxy.acme.fr:3128"),
    );
    file.reasons
        .insert("permissions.modes".into(), "Les modes sûrs.".into());
    let proposed = settings::propose(
        &mut alice,
        &Keys2,
        file,
        "Alice Martin",
        "Seuls les modes sûrs.",
        NOW,
    )
    .await
    .unwrap();
    // A sensitive key under the quorum of two administrators: Bob, one now, signs it second.
    read(&mut bob).await;
    settings::cosign(&mut bob, &Keys2, &proposed.versions[0].digest)
        .await
        .unwrap();
    let (breaker_id, _) = breaker::set(
        &mut alice,
        Scope::Team,
        What::Agents,
        "Incident en cours",
        "Alice Martin",
        NOW,
    )
    .await
    .unwrap();
    breaker::lift(&mut alice, &breaker_id, "Alice Martin", NOW)
        .await
        .unwrap();
    // The scope « Overseer d'équipe » (OE-5): raised as its own scope.
    breaker::set(
        &mut alice,
        Scope::Team,
        What::Overseer,
        "Consigne mal donnée",
        "Alice Martin",
        NOW,
    )
    .await
    .unwrap();
    let daily = SigningKey::generate().unwrap();
    plugins::declare(&mut alice, vec![daily.public()], "fr.acme.*", NOW)
        .await
        .unwrap();
    // A fact of Bob's station.
    read(&mut bob).await;
    let fact = Fact::from_parts(
        "lock.refused",
        json!({}),
        json!({ "keys": ["permissions.modes"] }),
        json!({ "via": "window" }),
    )
    .unwrap();
    assert!(audit::note(&bob, &fact, NOW as i64 * 1000)
        .unwrap()
        .is_some());
    audit::send(&mut bob).await.unwrap();

    // The machine reads.
    read(&mut m).await;
    m.sync_project(p).await.unwrap();
    let pass = machine::pass(&mut m, &Keys2).await.unwrap();
    let names: Vec<&str> = pass.found.iter().map(name_of).collect();
    for want in [
        "member.added",
        "device.added",
        "epoch.opened",
        "role.changed",
        "settings.changed",
        "killswitch.raised",
        "killswitch.lifted",
        "store.namespace.declared",
        "lock.refused",
        "claim.taken",
        "stream.written",
    ] {
        assert!(names.contains(&want), "{want} not among {names:?}");
    }
    let by = |n: &'static str| pass.found.iter().filter(move |f| name_of(f) == n);
    // Each breaker raised by its scope: every agent, then the team's Overseer alone (OE-5).
    let raised = by("killswitch.raised")
        .map(json_of)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(
        raised.contains("\"agents\"") && raised.contains("\"overseer\""),
        "{raised}"
    );
    // Bob named, his role; the ticket by its key; the setting by its key, its sensitive value by its fingerprint.
    let added = by("member.added")
        .map(json_of)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(added.contains("Bob Leroy"), "{added}");
    let role = by("role.changed").next().unwrap();
    assert!(
        json_of(role).contains("\"to\":\"admin\""),
        "{}",
        json_of(role)
    );
    assert!(json_of(role).contains("Alice Martin"), "the actor named");
    let taken = by("claim.taken").next().unwrap();
    assert!(json_of(taken).contains("API-7"), "{}", json_of(taken));
    let set = by("settings.changed").next().unwrap();
    let set_json = json_of(set);
    assert!(
        set_json.contains("permissions.modes") && set_json.contains("Seuls les modes"),
        "{set_json}"
    );
    assert!(
        !set_json.contains("hunter2"),
        "a sensitive value by its fingerprint: {set_json}"
    );
    let station = by("lock.refused").next().unwrap();
    assert!(station.station && station.seen.is_some());
    assert_eq!(
        station.anchor.as_ref().unwrap().stream.as_str(),
        "escouade.audit.f"
    );
    assert!(
        json_of(station).contains("Bob Leroy"),
        "{}",
        json_of(station)
    );
    // Every event of an entry carries its anchor; never a title nor a description.
    for f in &pass.found {
        let j = json_of(f);
        assert!(
            !j.contains("zebrafish") && !j.contains("description à"),
            "{j}"
        );
        if !name_of(f).starts_with("claim.") && !name_of(f).starts_with("handoff.") {
            assert!(f.anchor.is_some(), "{} without its anchor", name_of(f));
        }
    }
    // The project kept to Alice and Bob is said, not read.
    assert_eq!(pass.projects, 2);
    assert_eq!(pass.unfollowed, vec!["paie".to_owned()]);
    machine::save(&m, &pass).unwrap();
    // Read again: nothing twice.
    let again = machine::pass(&mut m, &Keys2).await.unwrap();
    assert!(
        again
            .found
            .iter()
            .all(|f| name_of(f) != "member.added" && name_of(f) != "claim.taken"),
        "{:?}",
        again.found.iter().map(name_of).collect::<Vec<_>>()
    );

    // The keys the machine exports: its own and the server's, read by a member too.
    read(&mut bob).await;
    let keys = audit::keys(&m).unwrap();
    assert!(keys.contains_key(&hex::encode(m.identity().device.0)));
    assert!(keys.contains_key("server-0011223344556677"));
    assert!(audit::keys(&bob)
        .unwrap()
        .contains_key("server-0011223344556677"));

    // The cross-check: the server's export and the machine's, green.
    w.server.server.app().audit.flush();
    let s1_text = std::fs::read_to_string(w.server.folder.join("out").join("audit.jsonl")).unwrap();
    let s1: Vec<String> = s1_text.lines().map(str::to_owned).collect();
    let mut emitter = Emitter::new(
        signer.clone(),
        Id::new(hex::encode(m.identity().device.0)).unwrap(),
        Source::Machine,
        escouade_audit::Team {
            id: Id::new("team").unwrap(),
            name: None,
        },
        Chain::default(),
    );
    let s2 = seal(&pass.found, &mut emitter);
    let r = verify::verify(
        [lines("server.jsonl", &s1), lines("machine.jsonl", &s2)].concat(),
        None,
        vec![],
    );
    let crossing: Vec<&Problem> = r
        .findings
        .iter()
        .map(|f| &f.problem)
        .filter(|p| {
            matches!(
                p,
                Problem::Anchor { .. }
                    | Problem::NoServerEntry { .. }
                    | Problem::NoMachineEvent { .. }
            )
        })
        .collect();
    assert!(crossing.is_empty(), "{r}");
    assert!(r.crossed > 5, "{r}");

    // The machine's events of an entry of the team's stream taken away (Bob's arrival, between others): found.
    let bob_added = by("member.added")
        .find(|f| json_of(f).contains("Bob Leroy"))
        .unwrap()
        .anchor
        .clone()
        .unwrap()
        .n;
    let mut e2 = Emitter::new(
        signer.clone(),
        Id::new(hex::encode(m.identity().device.0)).unwrap(),
        Source::Machine,
        escouade_audit::Team {
            id: Id::new("team").unwrap(),
            name: None,
        },
        Chain::default(),
    );
    let resealed: Vec<Found> = pass
        .found
        .iter()
        .filter(|f| {
            !f.anchor
                .as_ref()
                .is_some_and(|a| a.stream.as_str() == "team" && a.n == bob_added)
        })
        .cloned()
        .collect();
    let less = seal(&resealed, &mut e2);
    let r = verify::verify(
        [lines("server.jsonl", &s1), lines("machine.jsonl", &less)].concat(),
        None,
        vec![],
    );
    assert!(
        r.findings.iter().any(|f| f.problem
            == Problem::NoMachineEvent {
                stream: "team".into(),
                n: bob_added
            }),
        "{r}"
    );
    let at = s2
        .iter()
        .position(|l| l.contains("\"settings.changed\""))
        .unwrap();
    let settings_n = Record::from_line(&s2[at]).unwrap().anchor.unwrap().n;
    // Changed: the bytes of the settings' entry are not the server's.
    let mut changed = pass.found.clone();
    for f in &mut changed {
        if let Some(a) = &mut f.anchor {
            if a.stream.as_str() == "escouade.setting" && a.n == settings_n {
                a.ct = escouade_audit::Digest::of(b"other bytes");
            }
        }
    }
    let mut e3 = Emitter::new(
        signer.clone(),
        Id::new(hex::encode(m.identity().device.0)).unwrap(),
        Source::Machine,
        escouade_audit::Team {
            id: Id::new("team").unwrap(),
            name: None,
        },
        Chain::default(),
    );
    let r = verify::verify(
        [
            lines("server.jsonl", &s1),
            lines("machine.jsonl", &seal(&changed, &mut e3)),
        ]
        .concat(),
        None,
        vec![],
    );
    assert!(
        r.findings.iter().any(|f| f.problem
            == Problem::Anchor {
                stream: "escouade.setting".into(),
                n: settings_n
            }),
        "{r}"
    );
    // Invented: an entry of the team's stream the server never wrote, between two it did.
    let mut invented = pass.found.clone();
    let team_ns: Vec<u64> = s1
        .iter()
        .filter_map(|l| Record::from_line(l).ok())
        .filter_map(|r| r.anchor)
        .filter(|a| a.stream.as_str() == "team")
        .map(|a| a.n)
        .collect();
    let (lo, hi) = (
        *team_ns.iter().min().unwrap(),
        *team_ns.iter().max().unwrap(),
    );
    let free = (lo..hi).find(|n| !team_ns.contains(n));
    if let Some(n) = free {
        let mut fake = pass
            .found
            .iter()
            .find(|f| name_of(f) == "epoch.opened")
            .unwrap()
            .clone();
        fake.anchor.as_mut().unwrap().n = n;
        invented.push(fake);
    } else {
        // Every number taken: invent one in the breakers' stream between its first and its last.
        let mut fake = by("killswitch.raised").next().unwrap().clone();
        let a = fake.anchor.as_mut().unwrap();
        a.n += 1;
        a.ct = escouade_audit::Digest::of(b"invented");
        invented.push(fake);
    }
    let mut e4 = Emitter::new(
        signer,
        Id::new(hex::encode(m.identity().device.0)).unwrap(),
        Source::Machine,
        escouade_audit::Team {
            id: Id::new("team").unwrap(),
            name: None,
        },
        Chain::default(),
    );
    let r = verify::verify(
        [
            lines("server.jsonl", &s1),
            lines("machine.jsonl", &seal(&invented, &mut e4)),
        ]
        .concat(),
        None,
        vec![],
    );
    assert!(
        r.findings.iter().any(|f| matches!(
            f.problem,
            Problem::NoServerEntry { .. } | Problem::Anchor { .. }
        )),
        "{r}"
    );
    // The list of keys the machine exports, signed by its key, verifies the machine's export.
    let exported = Keys::export(&audit::keys(&m).unwrap(), None);
    let parsed = Keys::parse(&exported).unwrap();
    let mut e5 = Emitter::new(
        Emitter::generate_key(),
        Id::new(hex::encode(m.identity().device.0)).unwrap(),
        Source::Machine,
        escouade_audit::Team {
            id: Id::new("team").unwrap(),
            name: None,
        },
        Chain::default(),
    );
    let forged = seal(&pass.found[..1], &mut e5);
    let r = verify::verify(lines("machine.jsonl", &forged), Some(&parsed), vec![]);
    assert!(
        r.findings
            .iter()
            .any(|f| matches!(f.problem, Problem::BadSignature { .. })),
        "another key than the one inscribed: {r}"
    );
    // The checkpoint of the head: written in the output and in the team's stream, read there by every member.
    let head = emitter.chain().clone();
    let checkpoint = emitter
        .seal(
            Draft {
                fact: Fact::AuditCheckpoint {
                    actor: Default::default(),
                    target: escouade_audit::Nothing {},
                    detail: escouade_audit::event::Checkpoint {
                        seq: head.seq,
                        head: head.prev.clone().unwrap(),
                    },
                },
                at: Time::from_millis(NOW as i64 * 1000),
                anchor: None,
            },
            Time::from_millis(NOW as i64 * 1000),
        )
        .unwrap()
        .line;
    let mut s2_whole = s2.clone();
    s2_whole.push(checkpoint.clone());
    let v = audit::write_head(&mut m, &checkpoint).await.unwrap();
    assert_eq!(v.heads, 1);
    read(&mut bob).await;
    let heads = audit::heads(&bob).unwrap();
    assert_eq!(heads, vec![checkpoint.clone()]);
    // A member writes none, nor a signing key.
    assert!(audit::write_head(&mut bob, &checkpoint).await.is_err());
    assert!(audit::inscribe_signer(&mut bob, public.as_str())
        .await
        .is_err());
    // The export cut at its end: the checkpoint read from the stream says it.
    let r = verify::verify(
        lines("machine.jsonl", &s2[..s2.len() - 3]),
        None,
        lines("team.jsonl", &heads),
    );
    assert!(
        r.findings
            .iter()
            .any(|f| matches!(f.problem, Problem::EndMissing { .. })),
        "{r}"
    );
    let r = verify::verify(
        lines("machine.jsonl", &s2_whole),
        None,
        lines("team.jsonl", &heads),
    );
    assert!(r.ok(), "{r}");
    let _ = (Value::Null, ProjectId([0; 16]));
    w.finish().await;
}
