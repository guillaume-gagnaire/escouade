//! MT-6 against the real `escouade-team-server` (`docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3 to §7.5): a newcomer who has
//! the code opens the team's card without an account, asks to enter, and waits; an administrator's device checks the
//! MAC before anything of the request is shown, then lets them in in one transaction; with « Vérifier chaque arrivée »
//! it finds the newcomer's six words again among three suites. The server, here, lies whenever the test tells it to.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use escouade_team::bycode::{self, Answer, Demand, Entered};
use escouade_team::crypto::teamcode::CardAdmin;
use escouade_team::crypto::{Arrival, Change, CodeAdmission, Intro, RequestSecret, Role, TeamCode};
use escouade_team::teamcode::{self, Context, Gesture};
use escouade_team::{wire, Error, LiveEvent, LiveFeed, Team};

const NAME: &str = "Malik Benali";
const MESSAGE: &str = "Salut, c'est Malik, on s'est vus lundi.";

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
        server_cert: None,
        now: now(),
    }
}

async fn change(t: &mut Team, g: Gesture) -> Option<TeamCode> {
    t.sync().await.expect("the team is read");
    let v = teamcode::change(t, &ctx(), g)
        .await
        .expect("the gesture is done");
    v.code.map(|c| TeamCode::parse(&c.code).unwrap())
}

async fn new_code(t: &mut Team, role: Arrival) -> TeamCode {
    t.sync().await.unwrap();
    teamcode::read(t, &ctx()).await.unwrap();
    let new = Gesture::New {
        role,
        expires: None,
    };
    change(t, new).await.expect("a code")
}

fn intro() -> Intro {
    Intro {
        name: NAME.into(),
        message: MESSAGE.into(),
    }
}

/// The newcomer's device opens the card and asks.
async fn ask(place: &Place, code: &TeamCode) -> Team {
    let card = teamcode::open_card(&*place.liar, code, now())
        .await
        .expect("the card is asked")
        .expect("the code finds the team");
    Team::ask_by_code(place.setup(), code, &card, &intro())
        .await
        .expect("the request goes")
}

async fn demands(admin: &mut Team) -> Vec<Demand> {
    admin.sync().await.expect("the team is read");
    bycode::read(admin, &ctx())
        .await
        .expect("the requests are read")
}

async fn hears_of_a_request(feed: &mut LiveFeed) -> bool {
    let heard = async {
        while let Some(e) = feed.next().await {
            if matches!(e, LiveEvent::Request) {
                return true;
            }
        }
        false
    };
    tokio::time::timeout(Duration::from_secs(10), heard)
        .await
        .unwrap_or(false)
}

fn holds(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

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

/// Criteria 2 and 4, the option off: the newcomer asks, the administrator reads their name and message and lets them in
/// in one gesture, the newcomer is in with the code's role. Neither the name, the message nor the code is in a request
/// of either device, nor on the server's disk.
async fn one_click_lets_the_newcomer_in_and_the_server_reads_nothing(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Admin).await;
    for p in [&pa, &pn] {
        *p.liar.seen.lock().unwrap() = Some(Vec::new());
    }

    // The card opens without an account: none is made before the request goes.
    teamcode::open_card(&*pn.liar, &code, now())
        .await
        .unwrap()
        .unwrap();
    assert!(
        Team::account(&pn.setup()).await.unwrap().is_none(),
        "no account before the request"
    );
    let mut malik = ask(&pn, &code).await;
    assert!(Team::account(&pn.setup()).await.unwrap().is_some());
    assert!(!malik.is_in());
    let asking = malik.asking().expect("the request waits").clone();
    assert!(asking.expires - asking.at >= 7 * 24 * 3600 - 1);
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::Waiting);

    let seen = demands(&mut alice).await;
    assert_eq!(seen.len(), 1);
    let d = &seen[0];
    assert_eq!((d.name.as_str(), d.message.as_str()), (NAME, MESSAGE));
    assert_eq!(d.id, asking.request);
    assert_eq!(d.role, Arrival::Admin);
    assert!(!d.old_code && !d.known);
    assert!(d.suites.is_none(), "no words without the option");

    let done = bycode::admit(&mut alice, &ctx(), d.id, None).await.unwrap();
    assert_eq!(done, Entered::In);
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::In);
    assert!(malik.is_in() && malik.asking().is_none());
    let me = malik.identity().member;
    for t in [&alice, &malik] {
        let members = t.members().unwrap();
        assert!(members
            .iter()
            .any(|(m, r, _)| *m == me && *r == Role::Admin));
    }
    assert!(demands(&mut alice).await.is_empty());
    // They read what is written after, and the server takes their writes.
    malik.rotate().await.unwrap();
    alice.sync().await.unwrap();
    assert_eq!(alice.epoch().unwrap(), malik.epoch().unwrap());

    let disk = server_bytes(&w);
    let forbidden = [
        NAME.as_bytes().to_vec(),
        MESSAGE.as_bytes().to_vec(),
        b"Malik".to_vec(),
        code.compact().into_bytes(),
        code.as_bytes().to_vec(),
        code.keys().request.to_vec(),
    ];
    for f in &forbidden {
        assert!(!holds(&disk, f));
        for p in [&pa, &pn] {
            for (what, body) in p.liar.seen.lock().unwrap().as_ref().unwrap() {
                assert!(!holds(what.as_bytes(), f) && !holds(body, f), "in {what}");
            }
        }
    }
    w.finish().await;
}

/// Criterion 2, the option on: three suites, the newcomer's among them, the two others in no request of the
/// administrator's device; the right one lets in; a wrong one refuses and tells the administrators.
async fn with_the_option_the_six_words_are_found_among_three(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pb, pn, pm) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    change(&mut alice, Gesture::Verify(true)).await;
    *pa.liar.seen.lock().unwrap() = Some(Vec::new());
    let card = teamcode::open_card(&*pn.liar, &code, now())
        .await
        .unwrap()
        .unwrap();
    assert!(card.card.verify_arrivals);
    let mut malik = ask(&pn, &code).await;
    let theirs = malik.join_words().expect("their six words").join(" ");

    let d = demands(&mut alice).await.remove(0);
    let suites = d.suites.clone().expect("three suites");
    assert_eq!(suites.len(), 3);
    let distinct: std::collections::BTreeSet<_> = suites.iter().collect();
    assert_eq!(distinct.len(), 3);
    assert_eq!(suites.iter().filter(|s| **s == theirs).count(), 1);
    // The same three, in the same order, at each reading.
    assert_eq!(demands(&mut alice).await[0].suites.as_ref(), Some(&suites));

    // Without the words: refused on this device, nothing sent, the request still waits.
    assert!(matches!(
        bycode::admit(&mut alice, &ctx(), d.id, None).await,
        Err(Error::WordsNeeded)
    ));
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::Waiting);
    let done = bycode::admit(&mut alice, &ctx(), d.id, Some(&theirs)).await;
    assert_eq!(done.unwrap(), Entered::In);
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::In);

    // Another newcomer; a suite that is not theirs: refused, and the other administrator is told.
    let mut mia = ask(&pm, &code).await;
    let hers = mia.join_words().unwrap().join(" ");
    let d = demands(&mut alice).await.remove(0);
    let theirs_or_not = d.suites.clone().unwrap();
    let wrong = theirs_or_not.into_iter().find(|s| *s != hers).unwrap();
    let done = bycode::admit(&mut alice, &ctx(), d.id, Some(&wrong)).await;
    assert_eq!(done.unwrap(), Entered::WrongWords);
    assert_eq!(mia.hear_answer(now()).await.unwrap(), Answer::Refused);
    bob.sync().await.unwrap();
    let told = bob.refusals();
    assert_eq!(told.len(), 1);
    assert_eq!(told[0].asker.as_deref(), Some(NAME));
    assert_eq!(told[0].by, member(1));

    // The decoys went nowhere.
    let seen = pa.liar.seen.lock().unwrap().take().unwrap();
    for s in suites.iter().filter(|s| **s != theirs).chain([&wrong]) {
        for (what, body) in &seen {
            assert!(!holds(body, s.as_bytes()), "a decoy in {what}");
            let words = s.split(' ').all(|word| holds(body, word.as_bytes()));
            assert!(!words, "a decoy's words in {what}");
        }
    }
    w.finish().await;
}

/// Criterion 1: the server changes the KeyPackage, the presentation, the generation or the MAC, or makes a request up:
/// the administrator's device never shows it, and drops it.
async fn a_request_changed_or_made_up_is_dropped_unseen(backend: Backend) {
    let w = World::on(&backend).await;
    let pa = w.place();
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    // Another true request, to borrow its parts.
    let pe = w.place();
    let eve = ask(&pe, &code).await;
    let theirs = eve.asking().unwrap().clone();
    let d = demands(&mut alice).await.remove(0);
    bycode::refuse(&mut alice, d.id, false).await.unwrap();
    let (kp, sealed) = (theirs.sent.key_package.clone(), theirs.sent.intro.clone());

    type Edit = Box<dyn Fn(&mut wire::WaitingRequest) + Send>;
    let edits: Vec<(&str, Edit)> = vec![
        ("KeyPackage", Box::new(move |r| r.key_package = kp.clone())),
        ("presentation", Box::new(move |r| r.intro = sealed.clone())),
        ("generation", Box::new(|r| r.gen += 1)),
        ("MAC", Box::new(|r| r.mac = vec![7; 32])),
        ("device", Box::new(|r| r.device = vec![3; 16])),
    ];
    for (what, edit) in edits {
        let pn = w.place();
        let mut malik = ask(&pn, &code).await;
        pa.liar.lies.lock().unwrap().requests_edit = Some(Box::new(move |page| {
            for r in &mut page.requests {
                edit(r);
            }
        }));
        assert!(demands(&mut alice).await.is_empty(), "{what}: shown");
        let heard = malik.hear_answer(now()).await.unwrap();
        assert_eq!(heard, Answer::Refused, "{what}: dropped");
        pa.liar.lies.lock().unwrap().requests_edit = None;
    }
    // A request the server makes up under a generation it knows, its KeyPackage a real one: never shown.
    let made_up = theirs.sent.clone();
    pa.liar.lies.lock().unwrap().requests_edit = Some(Box::new(move |page| {
        page.requests.push(wire::WaitingRequest {
            id: vec![9; 16],
            device: vec![8; 16],
            gen: made_up.generation,
            key_package: made_up.key_package.clone(),
            intro: made_up.intro.clone(),
            mac: vec![0; 32],
            at: now(),
            known: false,
        });
    }));
    assert!(demands(&mut alice).await.is_empty());
    w.finish().await;
}

/// Criterion 3: refused; refused and blocked, the account asks no more; a request under a replaced code is marked, and
/// all of them are refused in one gesture, those of the new code kept.
async fn refuse_block_and_the_old_code(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pb, pn, pm, po) = (w.place(), w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let first = new_code(&mut alice, Arrival::Member).await;
    let mut malik = ask(&pn, &first).await;
    let mut mia = ask(&pm, &first).await;

    // A member sees none of it.
    bob.sync().await.unwrap();
    assert!(bycode::read(&mut bob, &ctx()).await.unwrap().is_empty());

    let second = new_code(&mut alice, Arrival::Member).await;
    let mut omar = ask(&po, &second).await;
    let seen = demands(&mut alice).await;
    assert_eq!(seen.len(), 3);
    assert_eq!(seen.iter().filter(|d| d.old_code).count(), 2);
    assert_eq!(bycode::refuse_old(&mut alice, &ctx()).await.unwrap(), 2);
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::Refused);
    assert_eq!(mia.hear_answer(now()).await.unwrap(), Answer::Refused);
    assert_eq!(omar.hear_answer(now()).await.unwrap(), Answer::Waiting);

    // Refused, they may ask again; blocked, no more.
    malik.forget().unwrap();
    let mut malik = ask(&pn, &second).await;
    let id = malik.asking().unwrap().request;
    demands(&mut alice).await;
    bycode::refuse(&mut alice, id, true).await.unwrap();
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::Refused);
    malik.forget().unwrap();
    let card = teamcode::open_card(&*pn.liar, &second, now())
        .await
        .unwrap()
        .unwrap();
    assert!(matches!(
        Team::ask_by_code(pn.setup(), &second, &card, &intro()).await,
        Err(Error::AskerBlocked)
    ));
    // Nothing of it stays on the device.
    assert!(matches!(
        Team::open(pn.setup(), alice.id()),
        Err(Error::NoKeys)
    ));

    // Cancelled by the one who asked: it leaves the administrator's list.
    omar.cancel_request().await.unwrap();
    assert!(demands(&mut alice).await.is_empty());
    // Asked of a team they are in already: said so.
    assert!(matches!(
        Team::ask_by_code(pb.setup(), &second, &card, &intro()).await,
        Err(Error::AlreadyInTeam)
    ));
    w.finish().await;
}

/// Criterion 4: the entry is one transaction. Another commit takes the epoch meanwhile: it is made again; the answer
/// lost after the server took it: the next reading finds it, nobody is let in twice; cut before: nothing is in.
async fn the_entry_is_whole_whatever_happens_meanwhile(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pb, pn, pm) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
    alice.serve(NOW).await.unwrap();
    let code = new_code(&mut alice, Arrival::Member).await;
    demands(&mut bob).await;

    let mut malik = ask(&pn, &code).await;
    let id = malik.asking().unwrap().request;
    assert_eq!(demands(&mut alice).await.len(), 1);
    bob.sync().await.unwrap();
    bob.rotate().await.unwrap();
    pa.liar.lies.lock().unwrap().lose_accept_answer = true;
    assert!(bycode::admit(&mut alice, &ctx(), id, None).await.is_err());
    // The server took it: the newcomer is in, and the administrator's device finds it at its next reading.
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::In);
    alice.sync().await.unwrap();
    assert_eq!(alice.members().unwrap().len(), 3);
    // The other administrator clicks on the same request: it waits no more, nobody is in twice.
    assert!(matches!(
        bycode::admit(&mut bob, &ctx(), id, None).await,
        Err(Error::RequestGone)
    ));
    assert_eq!(bob.members().unwrap().len(), 3);

    // Cut before the server hears: nothing is in; the same gesture again lets them in.
    let mut mia = ask(&pm, &code).await;
    let id = mia.asking().unwrap().request;
    assert_eq!(demands(&mut alice).await.len(), 1);
    pa.liar.lies.lock().unwrap().offline = true;
    assert!(bycode::admit(&mut alice, &ctx(), id, None).await.is_err());
    pa.liar.lies.lock().unwrap().offline = false;
    assert_eq!(mia.hear_answer(now()).await.unwrap(), Answer::Waiting);
    let done = bycode::admit(&mut alice, &ctx(), id, None).await;
    assert_eq!(done.unwrap(), Entered::In);
    assert_eq!(mia.hear_answer(now()).await.unwrap(), Answer::In);
    w.finish().await;
}

/// Criterion 4: someone else who has the code makes the Welcome of their own team, and the server serves it in place
/// of the true one: the newcomer's device does not enter, and says the server shows another team.
async fn the_welcome_of_another_team_is_refused(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pm, pn) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut mallory = w.create(&pm, member(6)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    let mut malik = ask(&pn, &code).await;
    let asking = malik.asking().unwrap().clone();
    let made = mallory
        .device_mut()
        .stage(&Change::AdmitByCode(CodeAdmission {
            request: asking.sent.clone(),
            team: alice.id(),
            role: Role::Member,
            secret: RequestSecret(*code.keys().request),
        }))
        .unwrap();
    let (invitation, delivery) = made.welcome.unwrap();
    let theirs = wire::encode(&wire::TeamMessage::Welcome {
        invitation,
        delivery,
    });
    demands(&mut alice).await;
    bycode::admit(&mut alice, &ctx(), asking.request, None)
        .await
        .unwrap();
    let entries = alice.client().read_team(0, None).await.unwrap().entries;
    let welcome = |e: &&wire::Entry| {
        matches!(
            wire::decode::<wire::TeamMessage>(&e.payload),
            Ok(wire::TeamMessage::Welcome { .. })
        )
    };
    let seq = entries.iter().find(welcome).expect("the Welcome").seq;
    pn.liar.lies.lock().unwrap().team_payload = Some((seq, theirs));
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::OtherTeam);
    assert!(!malik.is_in());
    // Said again after a restart.
    drop(malik);
    let mut malik = Team::open(pn.setup(), alice.id()).unwrap();
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::OtherTeam);
    w.finish().await;
}

/// The wait survives a restart and is told live: the administrators of a request, the newcomer of its answer.
async fn the_wait_is_live_and_survives_a_restart(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    let mut of_alice = alice.live();
    assert!(matches!(of_alice.next().await, Some(LiveEvent::Connected)));
    let malik = ask(&pn, &code).await;
    assert!(
        hears_of_a_request(&mut of_alice).await,
        "the administrator hears of the request"
    );

    let (id, words) = (malik.asking().unwrap().request, malik.join_words());
    drop(malik);
    let mut malik = Team::open(pn.setup(), alice.id()).unwrap();
    assert_eq!(malik.asking().unwrap().request, id);
    assert_eq!(malik.join_words(), words);
    let mut of_malik = malik.live();
    assert!(matches!(of_malik.next().await, Some(LiveEvent::Connected)));
    demands(&mut alice).await;
    bycode::admit(&mut alice, &ctx(), id, None).await.unwrap();
    assert!(
        hears_of_a_request(&mut of_malik).await,
        "the newcomer hears the answer"
    );
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::In);
    w.finish().await;
}

/// A wait of days is no drain on the rate of the cards, which the whole address shares: the card is read again now and
/// then, not at each reading, and always before the Welcome is checked against it.
async fn the_card_is_read_again_now_and_then_while_the_request_waits(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    let mut malik = ask(&pn, &code).await;
    let verifies = |t: &Team| t.asking().unwrap().card.verify_arrivals;

    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::Waiting);
    assert!(!verifies(&malik));
    change(&mut alice, Gesture::Verify(true)).await;
    for later in [1, 60, 590] {
        let heard = malik.hear_answer(now() + later).await.unwrap();
        assert_eq!(heard, Answer::Waiting);
        assert!(!verifies(&malik), "not read again after {later} s");
    }
    let heard = malik.hear_answer(now() + 610).await.unwrap();
    assert_eq!(heard, Answer::Waiting);
    assert!(verifies(&malik), "read again ten minutes later");
    w.finish().await;
}

both!(
    the_card_is_read_again_now_and_then_while_the_request_waits,
    one_click_lets_the_newcomer_in_and_the_server_reads_nothing,
    with_the_option_the_six_words_are_found_among_three,
    a_request_changed_or_made_up_is_dropped_unseen,
    refuse_block_and_the_old_code,
    the_entry_is_whole_whatever_happens_meanwhile,
    the_welcome_of_another_team_is_refused,
    the_wait_is_live_and_survives_a_restart,
);
