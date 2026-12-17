//! The client of the team server against a server whatever its version (ESC-856, `docs/TEAM-SERVER.md` §14): this
//! tree's, started in the test, or a published `escouade-team-server` when `ESCOUADE_TEAM_COMPAT_SERVER` names its
//! program. The CI's job « Team server (published) » runs this file against each version of
//! `tests/compat/team-servers.json` (`scripts/team-server-compat.sh`, its archives checked by their `.sha256` and their
//! `.sig`).
//!
//! - What a device does every day goes through: the team created, a member joined, a project of the team and its
//!   names, a ticket taken and given back, a file, the live feed.
//! - The protocols: a newer client is taken by an older server as long as it still speaks its protocol, and speaks
//!   it (each request says the protocol it is spoken in, never one it does not speak); a client that no longer speaks
//!   it is told the server is too old; a client older than the server serves is told to update. Both ways: a newer
//!   server takes an older client it still serves (against this tree's alone, played at another protocol).
//! - A route the server does not have (a newer server's): « not served », and the lease of the team's Overseer waits
//!   without an error.

mod common;

use std::net::SocketAddr;
use std::path::PathBuf;
use std::time::Duration;

use common::*;
use escouade_team::client::patiently;
use escouade_team::crypto::invite::InviteLink;
use escouade_team::crypto::{ProjectId, Purpose, Role};
use escouade_team::lease::{self, LeaseKeeper};
use escouade_team::wire::{self, Protocols};
use escouade_team::{ClientError, Error, LeaseState, LiveEvent, Team, Transport};
use escouade_team_server::config::Config;
use escouade_team_server::transport::handshake;

/// The program of a published server to test against, if the run names one.
fn published() -> Option<PathBuf> {
    std::env::var_os("ESCOUADE_TEAM_COMPAT_SERVER")
        .filter(|p| !p.is_empty())
        .map(PathBuf::from)
}

/// The server under test.
enum Under {
    Here(TestServer),
    Published(std::process::Child),
}

struct Bench {
    under: Under,
    relay: Relay,
    /// The program and the data folder of a published server, for its next team's token.
    program: Option<(PathBuf, PathBuf)>,
    /// Its tokens drawn before it served.
    tokens: std::sync::Mutex<Vec<String>>,
    _dir: tempfile::TempDir,
}

impl Drop for Bench {
    fn drop(&mut self) {
        if let Under::Published(child) = &mut self.under {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// A published server's team: the one-use token of its first administrator, a word of 20 characters or more alone on
/// its line. The published servers of protocol 2 have no command for it (`init` is gone, the teams are made from
/// Escouade, MT-4): MT-11 brings this job back against them; until then the CI's list is empty.
fn init(program: &PathBuf, data: &PathBuf) -> String {
    let out = std::process::Command::new(program)
        .arg("test-team")
        .env("ESCOUADE_TEAM_DATA", data)
        .output()
        .expect("the published server runs");
    assert!(
        out.status.success(),
        "init: {}",
        String::from_utf8_lossy(&out.stderr)
    );
    String::from_utf8_lossy(&out.stdout)
        .lines()
        .map(str::trim)
        .find(|l| l.len() >= 20 && !l.contains(char::is_whitespace))
        .expect("init prints a token")
        .to_string()
}

impl Bench {
    /// The server of the run: a published one when it names one, else this tree's.
    async fn start() -> Bench {
        match published() {
            Some(program) => Self::published(program).await,
            None => Self::here(|_| {}).await,
        }
    }

    /// This tree's server, whatever the run names: for a server of another protocol (`Config::protocols`).
    async fn here(change: impl FnOnce(&mut Config)) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let server = TestServer::start(dir.path().join("server"), change).await;
        let relay = Relay::to(server.addr).await;
        Bench {
            under: Under::Here(server),
            relay,
            program: None,
            tokens: Default::default(),
            _dir: dir,
        }
    }

    async fn published(program: PathBuf) -> Bench {
        let dir = tempfile::tempdir().unwrap();
        let data = dir.path().join("server");
        let token = init(&program, &data);
        // A free address of the machine's, as this tree's server takes in the tests.
        let addr: SocketAddr = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            l.local_addr().unwrap()
        };
        let log = std::fs::File::create(dir.path().join("server.log")).unwrap();
        let child = std::process::Command::new(&program)
            .arg("serve")
            .env("ESCOUADE_TEAM_DATA", &data)
            .env("ESCOUADE_TEAM_LISTEN", addr.to_string())
            .stdout(log.try_clone().unwrap())
            .stderr(log)
            .spawn()
            .expect("the published server starts");
        let http = reqwest::Client::builder().no_proxy().build().unwrap();
        let health = format!("http://{addr}/healthz");
        let mut up = false;
        for _ in 0..150 {
            if http
                .get(&health)
                .send()
                .await
                .is_ok_and(|r| r.status() == 200)
            {
                up = true;
                break;
            }
            tokio::time::sleep(Duration::from_millis(200)).await;
        }
        let relay = Relay::to(addr).await;
        let bench = Bench {
            under: Under::Published(child),
            relay,
            program: Some((program, data)),
            tokens: std::sync::Mutex::new(vec![token]),
            _dir: dir,
        };
        assert!(
            up,
            "the published server does not answer: {}",
            std::fs::read_to_string(bench._dir.path().join("server.log")).unwrap_or_default()
        );
        bench
    }

    fn published_run(&self) -> bool {
        matches!(self.under, Under::Published(_))
    }

    async fn team_token(&self) -> String {
        if let Some(t) = self.tokens.lock().unwrap().pop() {
            return t;
        }
        match (&self.under, &self.program) {
            (Under::Here(s), _) => s.server.new_team_token().await.unwrap(),
            (_, Some((program, data))) => init(program, data),
            _ => unreachable!("a published server has its program"),
        }
    }

    fn place(&self) -> Place {
        Place::new(&self.relay.base())
    }

    fn speaking(&self, protocols: Protocols) -> Place {
        Place::speaking(&self.relay.base(), protocols)
    }

    /// The server's protocol, as every answer says it.
    async fn server_protocol(&self) -> u32 {
        let r = reqwest::Client::builder()
            .no_proxy()
            .build()
            .unwrap()
            .get(format!("{}/v2/me", self.relay.base()))
            .header(handshake::HEADER, wire::PROTOCOL.to_string())
            .send()
            .await
            .unwrap();
        r.headers()[handshake::HEADER]
            .to_str()
            .unwrap()
            .parse()
            .unwrap()
    }

    async fn create(
        &self,
        place: &Place,
        who: escouade_team::crypto::MemberId,
    ) -> Result<Team, Error> {
        let token = self.team_token().await;
        Team::create(place.setup(), Some(&token), who, None, NOW)
            .await
            .map(|(team, _recovery)| team)
    }
}

/// A project of the whole team, followed by both devices, their names written.
async fn project(alice: &mut Team, bob: &mut Team) -> ProjectId {
    let p = alice.create_project(None).await.unwrap();
    for (t, name) in [(&mut *alice, "Alice"), (&mut *bob, "Bob")] {
        t.follow(p).unwrap();
        t.sync_project(p).await.unwrap();
        t.set_name(p, name).unwrap();
        t.sync_project(p).await.unwrap();
    }
    alice.sync_project(p).await.unwrap();
    bob.sync_project(p).await.unwrap();
    p
}

/// Bob's device joins Alice's team, as `World::join` does: the invitation, the request, the admission, the Welcome.
async fn join(alice: &mut Team, pb: &Place) -> Team {
    let (link, token) = alice
        .invite(Purpose::NewMember(Role::Member), NOW)
        .await
        .expect("an invitation");
    let link = InviteLink::parse(&link.to_url()).unwrap();
    let token = token.expect("an administrator gets the server's token");
    let mut bob = Team::join(pb.setup(), &token, &link, member(2))
        .await
        .expect("the device enrols and asks");
    alice.sync().await.unwrap();
    let request = alice.requests().last().cloned().expect("a request");
    let words = bob.join_words().expect("six words").join(" ");
    alice.admit(&request, &words, NOW).await.expect("admitted");
    assert!(bob.sync().await.unwrap().joined, "Bob joins by his Welcome");
    bob
}

/// Two devices of a team on `bench`: Alice's of `pa`, who creates it, and Bob's of `pb`, who joins it.
async fn pair(bench: &Bench, pa: &Place, pb: &Place) -> (Team, Team) {
    let mut alice = bench
        .create(pa, member(1))
        .await
        .expect("the team is created");
    let mut bob = join(&mut alice, pb).await;
    for t in [&mut alice, &mut bob] {
        t.sync().await.unwrap();
        t.serve(NOW).await.unwrap();
    }
    alice.sync().await.unwrap();
    bob.sync().await.unwrap();
    (alice, bob)
}

/// What a device does every day, and the live feed that tells the other.
async fn everyday_work(alice: &mut Team, bob: &mut Team) {
    let p = project(alice, bob).await;
    let mut feed = bob.live();
    let connected = tokio::time::timeout(Duration::from_secs(10), feed.next()).await;
    assert!(
        matches!(connected, Ok(Some(LiveEvent::Connected))),
        "{connected:?}"
    );

    // A ticket taken, seen by the other, given back.
    let claim = [5u8; 16];
    let taken = alice.take_claim(p, claim, None).await.unwrap();
    let list = bob.claims(p).await.unwrap();
    assert_eq!(list.claims.len(), 1);
    alice
        .release_claim(p, claim, taken.claim.token)
        .await
        .unwrap();

    // An object of the project, written by one and read by the other; the feed says it came.
    alice.set_name(p, "Alice B.").unwrap();
    alice.sync_project(p).await.unwrap();
    let mut heard = false;
    while let Ok(Some(event)) = tokio::time::timeout(Duration::from_secs(10), feed.next()).await {
        if matches!(event, LiveEvent::Project(..) | LiveEvent::Claim(..)) {
            heard = true;
            break;
        }
    }
    assert!(heard, "the live feed tells Bob");
    bob.sync_project(p).await.unwrap();

    // A file of the project.
    let file = [6u8; 16];
    alice
        .client()
        .put_file(&p.0, &file, b"sealed bytes".to_vec())
        .await
        .unwrap();
    assert_eq!(
        bob.client().get_file(&p.0, &file).await.unwrap().as_deref(),
        Some(b"sealed bytes".as_slice())
    );
    assert!(alice.client().devices().await.unwrap().len() >= 2);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn everyday_work_goes_through_whatever_the_server() {
    patiently(async {
        let bench = Bench::start().await;
        let (pa, pb) = (bench.place(), bench.place());
        let (mut alice, mut bob) = pair(&bench, &pa, &pb).await;
        everyday_work(&mut alice, &mut bob).await;
        let server = bench.server_protocol().await;
        assert_eq!(
            alice.client().protocol(),
            Protocols::OURS.common(server).unwrap()
        );
    })
    .await;
}

/// A client one protocol ahead of the server, that still speaks the server's: taken, in the server's protocol, from its
/// first answer on (its first request, in its own, is refused before any route and sent again).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_newer_client_is_taken_by_an_older_server_in_the_server_s_protocol() {
    patiently(async {
        let bench = Bench::start().await;
        let server = bench.server_protocol().await;
        let newer = Protocols {
            protocol: server + 1,
            min_server: server,
        };
        let (pa, pb) = (bench.speaking(newer), bench.speaking(newer));
        assert_eq!(pa.liar.protocol(), server + 1, "its own, before any answer");
        let (mut alice, mut bob) = pair(&bench, &pa, &pb).await;
        assert_eq!(alice.client().protocol(), server);
        assert_eq!(bob.client().protocol(), server);
        everyday_work(&mut alice, &mut bob).await;
    })
    .await;
}

/// A client whose oldest server is newer than this one: told the server is too old (its administrator updates it).
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_that_no_longer_speaks_the_server_s_protocol_is_told_the_server_is_too_old() {
    let bench = Bench::start().await;
    let server = bench.server_protocol().await;
    let far = bench.speaking(Protocols {
        protocol: server + 2,
        min_server: server + 1,
    });
    let e = bench.create(&far, member(1)).await.err().expect("refused");
    assert!(
        matches!(e, Error::Client(ClientError::ServerTooOld)),
        "{e:?}"
    );
    assert_eq!(
        far.liar.protocol(),
        server + 2,
        "it never says one it does not speak"
    );
}

/// A server of protocol 1 (MT-3): refused as such, whatever the gesture, with the words of `docs/TEAM-MULTI.md` §4.4.
/// This tree's server played at protocol 1 answers as a server of protocol 1 since ESC-856 does.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_server_of_protocol_1_is_refused_with_its_words() {
    let bench = Bench::here(|c| {
        c.protocols = handshake::Protocols {
            protocol: 1,
            min_client: 1,
        }
    })
    .await;
    let place = bench.place();
    let e = bench
        .create(&place, member(1))
        .await
        .err()
        .expect("refused");
    assert!(
        matches!(e, Error::Client(ClientError::ServerProtocol1)),
        "{e:?}"
    );
    assert_eq!(
        e.to_string(),
        "Ce serveur d'équipe est d'une version d'avant (protocole 1). Son administrateur doit le réinstaller."
    );
    assert_eq!(
        place.liar.protocol(),
        wire::PROTOCOL,
        "it speaks no protocol 1"
    );
}

/// A client older than every protocol the server serves: told to update Escouade.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_client_older_than_the_server_serves_is_told_to_update() {
    let bench = Bench::start().await;
    let old = bench.speaking(Protocols {
        protocol: 0,
        min_server: 0,
    });
    let e = bench.create(&old, member(1)).await.err().expect("refused");
    assert!(
        matches!(e, Error::Client(ClientError::ClientTooOld)),
        "{e:?}"
    );
}

/// The other way: a server one protocol ahead, that still serves this build's, takes it and speaks it.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_newer_server_takes_an_older_client_it_still_serves() {
    let ours = wire::PROTOCOL;
    let bench = Bench::here(|c| {
        c.protocols = handshake::Protocols {
            protocol: ours + 1,
            min_client: ours,
        }
    })
    .await;
    assert_eq!(bench.server_protocol().await, ours + 1);
    let (pa, pb) = (bench.place(), bench.place());
    let (mut alice, mut bob) = pair(&bench, &pa, &pb).await;
    everyday_work(&mut alice, &mut bob).await;
    assert_eq!(alice.client().protocol(), ours);

    // A server that no longer serves it: « Mets Escouade à jour ».
    let bench = Bench::here(|c| {
        c.protocols = handshake::Protocols {
            protocol: ours + 1,
            min_client: ours + 1,
        }
    })
    .await;
    let e = bench
        .create(&bench.place(), member(1))
        .await
        .err()
        .expect("refused");
    assert!(
        matches!(e, Error::Client(ClientError::ClientTooOld)),
        "{e:?}"
    );
}

/// A route the server does not have, added since it: « not served », never an error to show; the lease of the team's
/// Overseer waits, said, and asks again later. The leases (OE-2) are such a route on the servers before them.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_route_the_server_does_not_have_is_not_served() {
    patiently(async {
        let bench = Bench::start().await;
        let pa = bench.place();
        let alice = bench.create(&pa, member(1)).await.unwrap();
        let client = alice.client().clone();

        // The leases, whether this server has them or not: a server that has them answers (a member is refused them,
        // they are the team's machines'), one of before them does not serve them.
        // The list of the published servers says the one without them (`ESCOUADE_TEAM_COMPAT_WITHOUT`).
        let without = bench.published_run()
            && std::env::var("ESCOUADE_TEAM_COMPAT_WITHOUT")
                .unwrap_or_default()
                .split_whitespace()
                .any(|w| w == "leases");
        match client.lease(lease::OVERSEER).await {
            Err(ClientError::NotServed) => assert!(without, "this server has the leases"),
            Ok(_) | Err(ClientError::Refused { status: 403, .. }) => {
                assert!(!without, "this server has no leases")
            }
            Err(e) => panic!("never another error: {e:?}"),
        }

        // A route no server has.
        pa.liar.lies.lock().unwrap().unserved = Some("/leases".into());
        assert!(matches!(
            client.take_lease("another").await,
            Err(ClientError::NotServed)
        ));
        assert!(matches!(
            client.lease("another").await,
            Err(ClientError::NotServed)
        ));
        let e = Error::Client(ClientError::NotServed);
        assert_eq!(
            e.to_string(),
            "Cette fonction demande un serveur d'équipe plus récent : son administrateur doit le mettre à jour"
        );
        let keeper = LeaseKeeper::start(client.clone(), "another", Duration::from_millis(50));
        let mut watch = keeper.watch();
        // Its borrow of the state let go at once: `stop` writes it.
        let said = tokio::time::timeout(
            Duration::from_secs(10),
            watch.wait_for(|s| *s == LeaseState::NotServed),
        )
        .await
        .is_ok_and(|r| r.is_ok());
        assert!(said, "the keeper says the lease is not served");
        keeper.stop().await;
    })
    .await;
}
