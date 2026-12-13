//! « Ajouter un appareil à mon compte » (MT-8, `docs/TEAM-MULTI.md` §3.3, §4.5), end to end against the real
//! `escouade-team-server`: two devices of one account, two teams. One short code (SPAKE2, one try), one comparison of
//! six words, and the new device is in both teams; the pins of the servers come with it; a wrong code or other words
//! let nothing in; « Retirer » takes it out of both teams (a commit in each, the epoch turned) and the server refuses
//! it everywhere.

mod common;

use std::sync::Arc;
use std::time::Duration;

use common::*;
use escouade_team::account::{self, AccountPairState, AccountPairing, ServerPin};
use escouade_team::crypto::{InvitationError, Role};
use escouade_team::{ClientError, CryptoError, Error, PairCode, Team, Transport};

const WAIT: Duration = Duration::from_secs(20);

/// The laptop's two teams: A, which it made (an administrator), and B, made by Carol, where it is a member.
struct Two {
    a: Team,
    b: Team,
    carol: Team,
}

async fn two_teams(w: &World, laptop: &Place, carol: &Place) -> Two {
    let a = w.create(laptop, member(1)).await;
    let mut carol_team = w.create(carol, member(7)).await;
    let b = w
        .join(&mut carol_team, laptop, member(2), Role::Member)
        .await;
    assert_eq!(
        a.identity().device,
        b.identity().device,
        "one device of one account"
    );
    Two {
        a,
        b,
        carol: carol_team,
    }
}

fn pins() -> Vec<ServerPin> {
    vec![ServerPin {
        origin: "team.example.org:443".into(),
        fingerprint: [0xab; 32],
        server: [0x11; 16],
        kind: "team".into(),
    }]
}

/// The new device types `code`; the laptop answers (its pins with it). The gift, or the new device's refusal.
async fn pair(
    two: &mut Two,
    phone: &Place,
    typed: impl FnOnce(&PairCode) -> String,
) -> (AccountPairing, Result<account::Gift, Error>) {
    let session = two.a.client().server().clone();
    let mut pairing = AccountPairing::start(&session, NOW).await.unwrap();
    assert_eq!(pairing.code.shown().len(), 11, "the short code: 5 + 5");
    assert!(pairing.expires_at >= NOW + 600, "ten minutes");
    let code = PairCode::parse(&typed(&pairing.code)).unwrap();
    let transport: Arc<dyn Transport> = phone.liar.clone();
    let fetch = tokio::spawn(async move { account::fetch_gift(&*transport, &code, WAIT).await });
    let pins = pins();
    let until = std::time::Instant::now() + WAIT;
    loop {
        let state = pairing
            .step(&session, &mut [&mut two.a, &mut two.b], &[], &pins, NOW)
            .await
            .unwrap();
        if state != AccountPairState::Waiting || std::time::Instant::now() > until {
            break;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    (pairing, fetch.await.unwrap())
}

/// The new device, in both teams after one comparison.
async fn added(w: &World, two: &mut Two, phone: &Place) -> (AccountPairing, Vec<Team>) {
    let (pairing, gift) = pair(two, phone, |c| c.shown()).await;
    assert_eq!(pairing.state, AccountPairState::Sent);
    let gift = gift.expect("the new device opens the answer");
    assert_eq!(
        gift.pins,
        pins(),
        "the pins of the servers came by the PAKE"
    );
    assert_eq!(gift.teams.len(), 2);
    let (entered, mut teams) = account::enter(&phone.setup(), &gift).await.unwrap();
    assert_eq!(teams.len(), 2, "both teams, in one gesture");
    let laptop_account = two.a.client().server().me().await.unwrap();
    assert_eq!(entered.account, laptop_account.account, "the same account");
    // The six words: the new device's, and the laptop's once it read both requests.
    let shown = account::waiting_code(&teams.iter().collect::<Vec<_>>()).expect("its words");
    two.a.sync().await.unwrap();
    two.b.sync().await.unwrap();
    let admission = account::admission(&pairing.invitations, &[&two.a, &two.b], NOW)
        .expect("both requests read");
    assert_eq!(admission.code, shown, "one comparison: the same six words");
    assert_eq!(admission.teams.len(), 2);
    account::admit(
        &admission,
        &shown.words().join(" "),
        &mut [&mut two.a, &mut two.b],
        NOW,
    )
    .await
    .unwrap();
    for t in teams.iter_mut() {
        assert!(t.sync().await.unwrap().joined, "in by its Welcome");
    }
    let _ = w;
    (pairing, teams)
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_new_device_enters_both_teams_of_its_account_in_one_gesture() {
    let w = World::new().await;
    let (laptop, carol, phone) = (w.place(), w.place(), w.place());
    let mut two = two_teams(&w, &laptop, &carol).await;
    let (_, mut teams) = added(&w, &mut two, &phone).await;
    two.carol.sync().await.unwrap();
    // The same member in each team, a second device of theirs; the roles of the roster kept.
    for (old, new) in [(&two.a, &teams[0]), (&two.b, &teams[1])] {
        let new = if new.id() == old.id() {
            new
        } else {
            teams.iter().find(|t| t.id() == old.id()).unwrap()
        };
        assert_eq!(new.identity().member, old.identity().member);
        let devices = new
            .members()
            .unwrap()
            .into_iter()
            .find(|(m, _, _)| *m == old.identity().member)
            .unwrap()
            .2;
        assert_eq!(devices.len(), 2, "two devices of one member");
    }
    let a_new = teams.iter().find(|t| t.id() == two.a.id()).unwrap();
    assert_eq!(a_new.roster().unwrap().role(&member(1)), Some(Role::Admin));
    // Carol writes in B: the new device reads it.
    let b_new = teams.iter_mut().find(|t| t.id() == two.b.id()).unwrap();
    assert_eq!(b_new.epoch().unwrap(), two.carol.epoch().unwrap());
    // One account on the server, two devices; the new one in both teams.
    let me = Team::account(&phone.setup()).await.unwrap().unwrap();
    assert_eq!(me.devices.len(), 2);
    assert_eq!(me.teams.len(), 2);
    w.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_wrong_code_spends_its_one_try_and_lets_nothing_in() {
    let w = World::new().await;
    let (laptop, carol, phone) = (w.place(), w.place(), w.place());
    let mut two = two_teams(&w, &laptop, &carol).await;
    let (pairing, gift) = pair(&mut two, &phone, |c| {
        let shown = c.shown();
        // The secret's last character changed.
        let last = if shown.ends_with('0') { '1' } else { '0' };
        format!("{}{last}", &shown[..shown.len() - 1])
    })
    .await;
    assert_eq!(pairing.state, AccountPairState::WrongCode);
    assert!(matches!(gift, Err(Error::WrongCode)), "{gift:?}");
    assert!(pairing.invitations.is_empty(), "no invitation made");
    // The right code now: the slot is gone, a new code is needed.
    let again = account::fetch_gift(&*phone.liar, &pairing.code, WAIT).await;
    assert!(
        matches!(again, Err(Error::CodeGone) | Err(Error::CodeTried)),
        "{again:?}"
    );
    // Nothing of the account on the new device, nothing new in the account.
    let me = two.a.client().server().me().await.unwrap();
    assert_eq!(me.devices.len(), 1);
    w.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn other_words_admit_nothing() {
    let w = World::new().await;
    let (laptop, carol, phone) = (w.place(), w.place(), w.place());
    let mut two = two_teams(&w, &laptop, &carol).await;
    let (pairing, gift) = pair(&mut two, &phone, |c| c.shown()).await;
    let (_, mut teams) = account::enter(&phone.setup(), &gift.unwrap())
        .await
        .unwrap();
    two.a.sync().await.unwrap();
    two.b.sync().await.unwrap();
    let admission = account::admission(&pairing.invitations, &[&two.a, &two.b], NOW).unwrap();
    let refused = account::admit(
        &admission,
        "abandon ability able about above absent",
        &mut [&mut two.a, &mut two.b],
        NOW,
    )
    .await;
    assert!(matches!(
        refused,
        Err(Error::Crypto(CryptoError::Invitation(
            InvitationError::CodeMismatch
        )))
    ));
    account::refuse(&pairing.invitations, &mut [&mut two.a, &mut two.b], NOW)
        .await
        .unwrap();
    for t in teams.iter_mut() {
        assert!(!t.sync().await.map(|s| s.joined).unwrap_or(false));
    }
    assert_eq!(two.a.members().unwrap()[0].2.len(), 1);
    w.finish().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_device_taken_out_of_the_account_leaves_every_team_and_is_refused_everywhere() {
    let w = World::new().await;
    let (laptop, carol, phone) = (w.place(), w.place(), w.place());
    let mut two = two_teams(&w, &laptop, &carol).await;
    let (_, mut teams) = added(&w, &mut two, &phone).await;
    let phone_id = teams[0].identity().device;
    let (epoch_a, epoch_b) = (two.a.epoch().unwrap(), two.b.epoch().unwrap());
    let session = two.a.client().server().clone();
    let removed = account::remove_device(&session, phone_id.0, &mut [&mut two.a, &mut two.b])
        .await
        .unwrap();
    assert_eq!(removed, 2, "a commit in each team");
    assert!(
        two.a.epoch().unwrap() > epoch_a && two.b.epoch().unwrap() > epoch_b,
        "the keys turned"
    );
    for t in [&two.a, &two.b] {
        assert!(t
            .device()
            .leaves()
            .unwrap()
            .iter()
            .all(|i| i.device != phone_id));
    }
    // Carol's device sees it gone from B.
    two.carol.sync().await.unwrap();
    assert!(two
        .carol
        .device()
        .leaves()
        .unwrap()
        .iter()
        .all(|i| i.device != phone_id));
    // The server refuses it everywhere: no session, in neither team.
    for t in teams.iter_mut() {
        let refused = t.sync().await;
        assert!(
            matches!(
                refused,
                Err(Error::Client(ClientError::SignInRefused))
                    | Err(Error::Client(ClientError::NotInTeam))
            ),
            "{refused:?}"
        );
    }
    assert!(Team::account(&phone.setup()).await.is_err());
    let me = two.a.client().server().me().await.unwrap();
    assert!(me.devices.iter().any(|d| d.revoked));
    w.finish().await;
}
