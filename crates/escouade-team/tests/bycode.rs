//! MT-6 against the real `escouade-team-server` (`docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3 to §7.5): a newcomer who has
//! the code opens the team's card without an account, asks to enter, and waits; an administrator's device checks the
//! MAC before anything of the request is shown, then lets them in in one transaction; with « Vérifier chaque arrivée »
//! it finds the newcomer's six words again among three suites. Whoever lets in goes back to the founder of the team by
//! a chain of signatures (ESC-907, §7.6). The server, here, lies whenever the test tells it to.

mod common;

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use common::*;
use escouade_team::bycode::{self, Answer, Demand, Entered};
use escouade_team::crypto::teamcode::{request_mac, CardAdmin};
use escouade_team::crypto::{Arrival, Change, CodeAdmission, Intro, RequestSecret, Role, TeamCode};
use escouade_team::recovery::Choice;
use escouade_team::teamcode::{self, Context, Expiry, Gesture};
use escouade_team::{wire, CryptoError, Error, LiveEvent, LiveFeed, Team};
use sha2::{Digest, Sha256};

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
        expires: Expiry::Never.for_role(role).at(now()),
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
    let code = new_code(&mut alice, Arrival::Member).await;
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
    assert_eq!(d.role, Arrival::Member);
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
            .any(|(m, r, _)| *m == me && *r == Role::Member));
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
    let seq = welcome_seq(&alice).await;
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

// === Back to the founder (ESC-907, §7.6) ===

/// The administrators' devices read the team, twice: what one gives (a wrap of the requests key), the others take.
async fn all_read(admins: &mut [&mut Team]) {
    for _ in 0..2 {
        for t in admins.iter_mut() {
            t.sync().await.unwrap();
            t.serve(NOW).await.unwrap();
            teamcode::read(t, &ctx()).await.unwrap();
        }
    }
}

/// `admin` puts its own card, a newcomer asks on it, and `admin` lets them in: what the newcomer hears.
async fn lets_in(w: &World, admin: &mut Team, code: &TeamCode) -> Answer {
    all_read(&mut [admin]).await;
    put_its_card(admin).await;
    let place = w.place();
    let mut newcomer = ask(&place, code).await;
    let author = newcomer.device().arriving().unwrap().cards[0]
        .author
        .clone();
    assert_eq!(author, admin.device().signature_key());
    let d = demands(admin).await.remove(0);
    let done = bycode::admit(admin, &ctx(), d.id, None).await;
    assert_eq!(done.unwrap(), Entered::In);
    newcomer.hear_answer(now()).await.unwrap()
}

/// The card on the server is this device's: it reads the team the day after, hence makes it again.
async fn put_its_card(admin: &mut Team) {
    let tomorrow = Context {
        now: now() + teamcode::CARD_RENEW_SECS + 60,
        ..ctx()
    };
    for ctx in [tomorrow, ctx()] {
        teamcode::read(admin, &ctx).await.unwrap();
    }
}

/// The card the server has for `code`, to serve it again.
async fn card_of(place: &Place, code: &TeamCode) -> wire::CodeCard {
    escouade_team::client::code_card(&*place.liar, &code.keys().lookup)
        .await
        .unwrap()
        .unwrap()
}

/// Whoever lets in is an administrator whose signatures go back to the founder: the founder, one named by another, one
/// whose leaf turned, the founder's new device, and the others once the founder is gone.
async fn every_administrator_that_goes_back_to_the_founder_lets_in(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pa2, pb, pc) = (w.place(), w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
    alice.serve(NOW).await.unwrap();
    let mut carol = w.join(&mut bob, &pc, member(3), Role::Admin).await;
    all_read(&mut [&mut alice, &mut bob, &mut carol]).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    all_read(&mut [&mut alice, &mut bob, &mut carol]).await;
    let lineage = |t: &Team| t.device().card_origin().unwrap().lineage.len();
    assert_eq!((lineage(&alice), lineage(&bob), lineage(&carol)), (0, 1, 2));
    for admin in [&mut alice, &mut bob, &mut carol] {
        assert_eq!(lets_in(&w, admin, &code).await, Answer::In);
    }
    carol.sync().await.unwrap();
    carol.rotate().await.unwrap();
    assert_eq!(lets_in(&w, &mut carol, &code).await, Answer::In);

    // The founder changes device: the new one is named by the old one, which then goes.
    alice.sync().await.unwrap();
    let mut desk = own_device(&mut alice, &pa2, member(1)).await;
    all_read(&mut [&mut alice, &mut desk]).await;
    desk.revoke_device(alice.identity().device).await.unwrap();
    assert_eq!(lineage(&desk), 1);
    assert_eq!(lets_in(&w, &mut desk, &code).await, Answer::In);

    // The founder goes: the team is the others'.
    carol.sync().await.unwrap();
    carol.remove_member(member(1)).await.unwrap();
    assert_eq!(lets_in(&w, &mut carol, &code).await, Answer::In);
    assert_eq!(lets_in(&w, &mut bob, &code).await, Answer::In);
    w.finish().await;
}

async fn own_device(admin: &mut Team, place: &Place, who: escouade_team::crypto::MemberId) -> Team {
    let purpose = escouade_team::crypto::Purpose::OwnDevice(who);
    let (link, token) = admin.invite(purpose, NOW).await.unwrap();
    let mut device = Team::join(place.setup(), &token.unwrap(), &link, who)
        .await
        .unwrap();
    admin.sync().await.unwrap();
    let request = admin.requests().last().cloned().unwrap();
    let words = device.join_words().unwrap().join(" ");
    admin.admit(&request, &words, NOW).await.unwrap();
    assert!(device.sync().await.unwrap().joined);
    device
}

/// A team whose only device is lost, brought back by the 24 words: its new administrator lets in, whether the founder,
/// whose device it was, goes after the recovery or as the team comes back.
async fn a_team_recovered_by_the_24_words_lets_in(backend: Backend) {
    for with_it in [false, true] {
        let w = World::on(&backend).await;
        let (pa, rescue, pr) = (w.place(), w.place(), w.place());
        let token = w.server.server.new_team_token().await.unwrap();
        let (mut alice, recovery) = Team::create(pa.setup(), Some(&token), member(1), None, NOW)
            .await
            .unwrap();
        new_code(&mut alice, Arrival::Member).await;
        let six = alice.device().fingerprint().unwrap().words().join(" ");
        let id = alice.id();
        drop(alice);
        let token = w.server.server.new_recovery_token(id).await.unwrap();
        let words = recovery.words().join(" ");
        // The devices that were lost go, and the code drawn on them with them.
        let mut back = if with_it {
            let (leaf, onto) = (rescue.setup(), pr.setup());
            let found = Team::look_back(&leaf, &onto, &token, &words, &six, NOW)
                .await
                .unwrap();
            let mut choice = Choice::everyone(&found);
            choice.members.insert(member(1));
            Team::recover_onto(leaf, onto, &token, &words, &six, &choice, NOW)
                .await
                .unwrap()
                .0
        } else {
            let (mut back, _) = rescue_onto(&rescue, &pr, &token, &words, &six).await;
            back.remove_member(member(1)).await.unwrap();
            back
        };
        let code = new_code(&mut back, Arrival::Member).await;
        let place = w.place();
        let mut newcomer = ask(&place, &code).await;
        let d = demands(&mut back).await.remove(0);
        let done = bycode::admit(&mut back, &ctx(), d.id, None).await;
        assert_eq!(done.unwrap(), Entered::In, "with the recovery: {with_it}");
        assert_eq!(newcomer.hear_answer(now()).await.unwrap(), Answer::In);
        w.finish().await;
    }
}

/// The server serves again the card of an administrator made a member, or removed, since: the group the newcomer is let
/// in says they are one no longer, and nothing of it stays.
async fn the_card_of_a_former_administrator_is_refused(backend: Backend) {
    for removed in [false, true] {
        let w = World::on(&backend).await;
        let (pa, pb, pn, pm) = (w.place(), w.place(), w.place(), w.place());
        let mut alice = w.create(&pa, member(1)).await;
        let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
        let code = new_code(&mut alice, Arrival::Member).await;
        all_read(&mut [&mut alice, &mut bob]).await;
        put_its_card(&mut bob).await;
        let theirs = card_of(&pn, &code).await;
        if removed {
            alice.remove_member(member(2)).await.unwrap();
        } else {
            alice.set_role(member(2), Role::Member).await.unwrap();
        }
        all_read(&mut [&mut alice]).await;

        pn.liar.lies.lock().unwrap().card_swap = Some(theirs);
        let mut malik = ask(&pn, &code).await;
        let d = demands(&mut alice).await.remove(0);
        let done = bycode::admit(&mut alice, &ctx(), d.id, None).await;
        assert_eq!(done.unwrap(), Entered::In);
        assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::OldCard);
        assert!(!malik.is_in(), "removed: {removed}");

        // The card the team has now, made again by who stays: in.
        let mut mia = ask(&pm, &code).await;
        let d = demands(&mut alice).await.remove(0);
        bycode::admit(&mut alice, &ctx(), d.id, None).await.unwrap();
        assert_eq!(mia.hear_answer(now()).await.unwrap(), Answer::In);
        w.finish().await;
    }
}

/// An administrator made a member whose device has not read it lets no one in: its Welcome is of a group that does not go
/// on from the card, which says they are one no longer.
async fn the_welcome_of_a_former_administrator_is_refused(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pb, pn) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Admin).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    bob.sync().await.unwrap();
    alice.set_role(member(2), Role::Member).await.unwrap();
    all_read(&mut [&mut alice]).await;
    let mut malik = ask(&pn, &code).await;
    let asking = malik.asking().unwrap().clone();
    let change = Change::AdmitByCode(CodeAdmission {
        request: asking.sent.clone(),
        team: alice.id(),
        role: Role::Member,
        secret: RequestSecret(*code.keys().request),
    });
    let made = bob.device_mut().stage(&change).unwrap();
    let (invitation, delivery) = made.welcome.unwrap();
    let theirs = wire::encode(&wire::TeamMessage::Welcome {
        invitation,
        delivery,
    });
    demands(&mut alice).await;
    bycode::admit(&mut alice, &ctx(), asking.request, None)
        .await
        .unwrap();
    let seq = welcome_seq(&alice).await;
    pn.liar.lies.lock().unwrap().team_payload = Some((seq, theirs));
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::OtherTeam);
    assert!(!malik.is_in());
    w.finish().await;
}

/// Where the last Welcome is in the team's stream.
async fn welcome_seq(t: &Team) -> u64 {
    let entries = t.client().read_team(0, None).await.unwrap().entries;
    let welcome = |e: &&wire::Entry| {
        matches!(
            wire::decode::<wire::TeamMessage>(&e.payload),
            Ok(wire::TeamMessage::Welcome { .. })
        )
    };
    entries.iter().rev().find(welcome).expect("the Welcome").seq
}

/// A presentation sealed for one request is not shown for another, nor with another KeyPackage: although the MAC holds
/// (whoever has the code makes one), the administrator never reads a name beside a key it was not sealed with.
async fn a_presentation_put_with_another_key_is_dropped_unseen(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn, pm) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    let malik = ask(&pn, &code).await.asking().unwrap().sent.clone();
    let mut mia = ask(&pm, &code).await;
    let hers = mia.asking().unwrap().request;
    let (team, keys) = (alice.id(), code.keys());
    // `id` with Mia's key and Malik's presentation.
    let put = |id: [u8; 16]| {
        let (malik, request_key) = (malik.clone(), keys.request.clone());
        pa.liar.lies.lock().unwrap().requests_edit = Some(Box::new(move |page| {
            page.requests.retain(|r| r.id == hers);
            for r in &mut page.requests {
                r.id = id.to_vec();
                r.intro = malik.intro.clone();
                let digest = Sha256::digest(&r.intro).into();
                r.mac =
                    request_mac(&request_key, &team, r.gen, &id, &r.key_package, &digest).into();
            }
        }));
    };
    for id in [malik.request, hers] {
        put(id);
        assert!(demands(&mut alice).await.is_empty(), "shown");
        assert!(matches!(
            bycode::admit(&mut alice, &ctx(), id, None).await,
            Err(Error::RequestGone)
        ));
    }
    // As she sent it: shown, under the name she gave.
    pa.liar.lies.lock().unwrap().requests_edit = None;
    let seen = demands(&mut alice).await;
    assert!(seen.iter().any(|d| d.id == hers && d.name == NAME));
    assert_eq!(mia.hear_answer(now()).await.unwrap(), Answer::Waiting);
    w.finish().await;
}

/// A code that makes administrators asks the six words of each arrival, « Vérifier chaque arrivée » off.
async fn a_code_for_administrators_always_asks_the_six_words(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Admin).await;
    assert!(!teamcode::view(&alice, now()).unwrap().verify_arrivals);
    let mut malik = ask(&pn, &code).await;
    let card = &malik.asking().unwrap().card;
    assert!(card.verify_arrivals, "the card says it");
    let theirs = malik.join_words().unwrap().join(" ");
    let d = demands(&mut alice).await.remove(0);
    assert_eq!(d.role, Arrival::Admin);
    let suites = d.suites.expect("three suites");
    assert!(suites.contains(&theirs));
    assert!(matches!(
        bycode::admit(&mut alice, &ctx(), d.id, None).await,
        Err(Error::WordsNeeded)
    ));
    let done = bycode::admit(&mut alice, &ctx(), d.id, Some(&theirs)).await;
    assert_eq!(done.unwrap(), Entered::In);
    assert_eq!(malik.hear_answer(now()).await.unwrap(), Answer::In);
    let me = malik.identity().member;
    let members = alice.members().unwrap();
    let named = |(m, r, _): &(_, Role, _)| *m == me && *r == Role::Admin;
    assert!(members.iter().any(named));
    // Named through the founder, they let in in their turn once the code makes members again.
    all_read(&mut [&mut malik, &mut alice]).await;
    let members_too = Gesture::Settings {
        role: Arrival::Member,
        expires: None,
    };
    change(&mut alice, members_too).await;
    all_read(&mut [&mut malik, &mut alice]).await;
    assert_eq!(lets_in(&w, &mut malik, &code).await, Answer::In);
    w.finish().await;
}

/// An administrator's device makes the card again each day. One two weeks old says nothing any more, whether nobody came
/// or the server serves it in place of the last; nor does one that goes back, read again during the wait.
async fn an_old_card_is_refused_and_the_team_makes_it_again_each_day(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    let day = 24 * 3600;
    let made = |c: Option<escouade_team::crypto::OpenedCard>| c.unwrap().card.made_at as i64;
    let first = made(open_at(&pn, &code, now()).await.unwrap());
    let old = card_of(&pn, &code).await;
    let on = |later: i64| Context {
        now: first + later,
        ..ctx()
    };
    // The same day, it stays as it is; the day after, it is made again.
    teamcode::read(&mut alice, &on(day - 60)).await.unwrap();
    assert_eq!(made(open_at(&pn, &code, now()).await.unwrap()), first);
    teamcode::read(&mut alice, &on(day)).await.unwrap();
    assert_eq!(
        made(open_at(&pn, &code, first + day).await.unwrap()),
        first + day
    );

    // Two weeks on: the last still opens, the first no more.
    let later = first + 14 * day;
    open_at(&pn, &code, later).await.unwrap().unwrap();
    pn.liar.lies.lock().unwrap().card_swap = Some(old.clone());
    assert!(matches!(
        open_at(&pn, &code, later).await,
        Err(Error::Crypto(CryptoError::StaleCard))
    ));
    open_at(&pn, &code, later - 1).await.unwrap().unwrap();
    pn.liar.lies.lock().unwrap().card_swap = None;

    // Read again during the wait: the older one changes nothing.
    let mut malik = ask(&pn, &code).await;
    let read = |t: &Team| t.asking().unwrap().card.made_at as i64;
    assert_eq!(read(&malik), first + day);
    pn.liar.lies.lock().unwrap().card_swap = Some(old);
    malik.hear_answer(now() + 3600).await.unwrap();
    assert_eq!(read(&malik), first + day);
    w.finish().await;
}

async fn open_at(
    place: &Place,
    code: &TeamCode,
    now: i64,
) -> Result<Option<escouade_team::crypto::OpenedCard>, Error> {
    teamcode::open_card(&*place.liar, code, now).await
}

/// A team whose administrators are not signed (made before ESC-907): its code and its card go, and a new code is
/// refused with what to do.
async fn a_team_made_before_has_no_code_any_more(backend: Backend) {
    let w = World::on(&backend).await;
    let (pa, pn) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let code = new_code(&mut alice, Arrival::Member).await;
    // Its roster, as such a team has it.
    let mut roster = alice.roster().unwrap();
    roster.chain = None;
    let (provider, signer, group) = alice.device_mut().mls();
    let extensions = roster.to_extensions().unwrap();
    group
        .update_group_context_extensions(provider, extensions, signer)
        .unwrap();
    group.merge_pending_commit(provider).unwrap();

    let v = teamcode::read(&mut alice, &ctx()).await.unwrap();
    assert!(v.code.is_none() && !v.published);
    assert!(open_at(&pn, &code, now()).await.unwrap().is_none());
    let new = Gesture::New {
        role: Arrival::Member,
        expires: None,
    };
    assert!(matches!(
        teamcode::change(&mut alice, &ctx(), new).await,
        Err(Error::Crypto(CryptoError::NoChain))
    ));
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
    every_administrator_that_goes_back_to_the_founder_lets_in,
    a_team_recovered_by_the_24_words_lets_in,
    the_card_of_a_former_administrator_is_refused,
    the_welcome_of_a_former_administrator_is_refused,
    a_presentation_put_with_another_key_is_dropped_unseen,
    a_code_for_administrators_always_asks_the_six_words,
    an_old_card_is_refused_and_the_team_makes_it_again_each_day,
    a_team_made_before_has_no_code_any_more,
);
