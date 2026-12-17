//! The target `server-isolation` (MT-11, `docs/TEAM-MULTI.md` §8.2): a run of requests from two accounts, each with a
//! team of its own on one server, on the real routes in memory. **No answer to one carries a byte of the other**,
//! whatever they ask, in whatever order.
//!
//! - **The two sides**, A and B, made anew for each input: an administrator, a member, a machine of the team and a
//!   newcomer (an account outside the team, which holds its code); a device of the administrator's account waits for its
//!   admission (ESC-909). Each side attacks and is attacked. A ninth sender has no session.
//! - **What is looked for in each answer** (its headers and its body), raw or in hexadecimal: a mark of 16 random bytes
//!   that every content of the other side carries (entries, snapshots, files, cards, KeyPackages, presentations,
//!   pairing messages), its team's id, its accounts, its public keys, its sessions and tokens, its code's lookup, its
//!   recoveries (the token its asker keeps, the hash the server has), the digests of its entries named to the operator,
//!   its word on the server's certificate, and its ids of projects, files, tickets, devices and requests. An id this
//!   side sent itself may come back to it (it may keep a file under any id), so it is let go for that side once sent,
//!   for the rest of the input; the others never are.
//! - **A route of the other's team** answers byte for byte as the same route of a team that does not exist: nothing
//!   tells there is a team there.
//! - **The open routes of MT-10**, without a session as with one. `POST /v2/recovery` answers for any team as for one
//!   that does not exist; `POST /v2/recovery/state`, under the hash of a recovery that waits, as under one nobody asked.
//!   **`GET /v2/passages/{team}` is the exception, by design** (`docs/TEAM-MULTI.md` §4.5): whoever has the id of a
//!   team reads the last eight words its administrators signed of the server's certificate, so that the team is on this
//!   server. Nothing else of it is in the answer; a team that signed none answers as one that does not exist.
//! - **The server's management** (`/v2/server/…`) refuses both sides, owners of their team and of nothing else, whose
//!   bodies are the ones it reads; a refused write leaves the server as it was: no archive begun, no base replaced.
//! - The server never fails: no 5xx, but the 503 `busy` of a bound reached (the codes of pairing an account or a team may
//!   have open).
//!
//! An input is a run of steps of six bytes and their noise: who, which route, whose team, whose ids, which body, how
//! many bytes of noise. The live connection is not played here: `tests/isolation.rs` does.

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU64, Ordering::Relaxed};

use axum::http::{Method, StatusCode};
use ed25519_dalek::SigningKey;
use serde_bytes::ByteBuf;

use super::{enrol, send, sign_in};
use crate::api::wire::*;
use crate::api::CERT_STREAM;
use crate::backup::wire::RestoreBegin;
use crate::config::{Config, Rates};
use crate::db::{entry_digest, Creators, Kind, Page, Role, Stream, Waiting, CHECK_BYTES};
use crate::operate::wire::{
    EntryReport, EntrySettle, Passages, RecoveryAnswer, RecoveryAsk, RecoveryLook, RecoverySettle,
    RecoveryState,
};
use crate::transport::cbor::{self, encode};
use crate::update::wire::ServerUpdateAsk;
use crate::util::{new_token, random, token_hash, Id};
use crate::Server;

/// Every route of the router, as `fn router` writes it (`the_routes_are_the_router_s` reads them there).
pub(super) const ROUTES: &[(&str, &str)] = &[
    ("GET", "/healthz"),
    ("GET", "/.well-known/escouade"),
    ("GET", "/join/{id}"),
    ("POST", "/v2/enroll"),
    ("POST", "/v2/auth/challenge"),
    ("POST", "/v2/auth/session"),
    ("GET", "/v2/me"),
    ("GET", "/v2/live"),
    ("GET", "/v2/pair/{slot}"),
    ("POST", "/v2/pair/{slot}/try"),
    ("POST", "/v2/pair/{slot}/take"),
    ("POST", "/v2/accounts/devices"),
    ("POST", "/v2/accounts/devices/pair"),
    ("DELETE", "/v2/accounts/devices/pair/{slot}"),
    ("GET", "/v2/accounts/devices/pair/{slot}/try"),
    ("POST", "/v2/accounts/devices/pair/{slot}/answer"),
    ("POST", "/v2/accounts/devices/{device}/revoke"),
    ("POST", "/v2/accounts/devices/entries/{grant}/admit"),
    ("POST", "/v2/accounts/devices/entries/{grant}/revoke"),
    ("POST", "/v2/accounts"),
    ("GET", "/v2/codes/{lookup}"),
    ("PUT", "/v2/teams/{team}/code"),
    ("DELETE", "/v2/teams/{team}/code"),
    ("GET", "/v2/teams/{team}/requests"),
    ("POST", "/v2/teams/{team}/requests"),
    ("DELETE", "/v2/teams/{team}/requests/{request}"),
    ("POST", "/v2/teams/{team}/requests/{request}/accept"),
    ("POST", "/v2/teams/{team}/requests/{request}/refuse"),
    ("POST", "/v2/claim/challenge"),
    ("POST", "/v2/claim"),
    ("GET", "/v2/server/policy"),
    ("PUT", "/v2/server/policy"),
    ("GET", "/v2/server/roles"),
    ("POST", "/v2/server/operators"),
    ("POST", "/v2/server/creators"),
    ("GET", "/v2/server/teams"),
    ("POST", "/v2/server/teams/{team}/suspend"),
    ("POST", "/v2/server/teams/{team}/resume"),
    ("PUT", "/v2/server/teams/{team}/quota"),
    ("POST", "/v2/server/teams/{team}/erase"),
    ("POST", "/v2/server/certificate/rotate"),
    ("POST", "/v2/teams"),
    ("DELETE", "/v2/teams/{team}"),
    ("DELETE", "/v2/teams/{team}/members/me"),
    ("POST", "/v2/teams/{team}/members/remove"),
    ("GET", "/v2/teams/{team}/devices"),
    ("GET", "/v2/teams/{team}/devices/enrollments"),
    ("POST", "/v2/teams/{team}/devices/enrollments"),
    (
        "DELETE",
        "/v2/teams/{team}/devices/enrollments/{enrollment}",
    ),
    ("GET", "/v2/teams/{team}/devices/enrollments/alerts"),
    ("POST", "/v2/teams/{team}/devices/{device}/revoke"),
    ("POST", "/v2/teams/{team}/devices/{device}/role"),
    ("POST", "/v2/teams/{team}/pair"),
    ("DELETE", "/v2/teams/{team}/pair/{slot}"),
    ("GET", "/v2/teams/{team}/pair/{slot}/try"),
    ("POST", "/v2/teams/{team}/pair/{slot}/answer"),
    ("GET", "/v2/teams/{team}/stream"),
    ("POST", "/v2/teams/{team}/stream"),
    ("GET", "/v2/teams/{team}/projects/{project}/stream"),
    ("POST", "/v2/teams/{team}/projects/{project}/stream"),
    ("GET", "/v2/teams/{team}/projects/{project}/access"),
    ("PUT", "/v2/teams/{team}/projects/{project}/access"),
    ("GET", "/v2/teams/{team}/leases/{name}"),
    ("POST", "/v2/teams/{team}/leases/{name}"),
    ("POST", "/v2/teams/{team}/leases/{name}/renew"),
    ("POST", "/v2/teams/{team}/leases/{name}/release"),
    ("GET", "/v2/teams/{team}/projects/{project}/claims"),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}",
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/renew",
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/release",
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/hand",
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/withdraw",
    ),
    ("POST", "/v2/teams/{team}/projects/{project}/keys"),
    ("GET", "/v2/teams/{team}/projects/{project}/snapshot"),
    ("PUT", "/v2/teams/{team}/projects/{project}/snapshot"),
    ("DELETE", "/v2/teams/{team}/projects/{project}/snapshot"),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/snapshot/unreadable",
    ),
    ("GET", "/v2/teams/{team}/snapshots/unreadable"),
    ("GET", "/v2/teams/{team}/dropped"),
    ("GET", "/v2/teams/{team}/projects/{project}/files/{file}"),
    ("PUT", "/v2/teams/{team}/projects/{project}/files/{file}"),
    ("DELETE", "/v2/teams/{team}/projects/{project}/files/{file}"),
    ("GET", "/v2/teams/{team}/files/usage"),
    ("GET", "/v2/teams/{team}/files/{file}"),
    ("PUT", "/v2/teams/{team}/files/{file}"),
    ("DELETE", "/v2/teams/{team}/files/{file}"),
    // « Gérer le serveur », and what a team asks of the operator (MT-10).
    ("GET", "/v2/server/asked"),
    ("POST", "/v2/server/recovery"),
    ("POST", "/v2/server/drop-entry"),
    ("GET", "/v2/server/audit-key"),
    ("GET", "/v2/server/config"),
    ("GET", "/v2/server/update"),
    ("POST", "/v2/server/update"),
    ("GET", "/v2/server/backup"),
    ("POST", "/v2/server/backup"),
    ("DELETE", "/v2/server/backup"),
    ("GET", "/v2/server/backup/{offset}"),
    ("GET", "/v2/server/restore"),
    ("POST", "/v2/server/restore"),
    ("PUT", "/v2/server/restore/{offset}"),
    ("POST", "/v2/server/restore/apply"),
    ("POST", RECOVERY),
    ("POST", RECOVERY_STATE),
    ("GET", PASSAGES),
    ("GET", "/v2/teams/{team}/blocked"),
    ("POST", "/v2/teams/{team}/blocked"),
    ("GET", "/v2/teams/{team}/audit-key"),
];

/// The open routes that name a team, or a recovery of one.
const RECOVERY: &str = "/v2/recovery";
const RECOVERY_STATE: &str = "/v2/recovery/state";
const PASSAGES: &str = "/v2/passages/{team}";
/// The words on the server's certificate that route gives, the last ones.
const PASSAGES_GIVEN: usize = 8;

/// At most so many steps of an input are played.
const STEPS: usize = 64;
/// A new server after so many inputs: its base stays small.
const INPUTS_PER_SERVER: u32 = 100;

/// A device: its id, its key, its session.
#[derive(Clone)]
struct Dev {
    id: Id,
    public: [u8; 32],
    token: String,
}

/// An account's side: its team, its devices, and what it knows of its own.
struct Side {
    team: Id,
    /// The administrator, the member, the machine, the newcomer.
    devices: Vec<Dev>,
    mark: [u8; 16],
    projects: [Id; 2],
    files: [Id; 2],
    tickets: [Id; 2],
    request: Id,
    lookup: Id,
    slots: Vec<String>,
    /// The tokens of enrolment and of the pairing it was given.
    tokens: Vec<String>,
    /// The hash of an enrolment token of its team that may still serve.
    enrollment: [u8; 32],
    /// The hash of the token a device of its administrator's account entered with: it waits for its admission (ESC-909).
    grant: [u8; 32],
    /// The tokens of its two recoveries, drawn by their asker: one that waits for the operator, one granted.
    recoveries: [String; 2],
    /// The digests of the first entry of its team's stream, then of each project's: what it names to the operator.
    digests: Vec<[u8; 32]>,
    /// What each of its words on the server's certificate begins with, and those words, the newest last.
    passage: Id,
    passages: Vec<Vec<u8>>,
    secrets: Secrets,
    /// The ids of the other side this one sent.
    sent: HashSet<Id>,
}

/// The second half of something looked for, what it is, and its id when it may be let go.
type Needle = (Vec<u8>, &'static str, Option<Id>);

/// What no answer to the other side may carry, found by its halves: a piece of 15 bytes of an id holds one of them.
#[derive(Default)]
struct Secrets {
    /// The first 8 bytes of a needle → the rest of it.
    needles: HashMap<[u8; 8], Vec<Needle>>,
}

impl Secrets {
    fn needle(&mut self, bytes: &[u8], what: &'static str, id: Option<Id>) {
        let (head, rest) = bytes.split_at(8);
        self.needles
            .entry(head.try_into().expect("8 bytes"))
            .or_default()
            .push((rest.to_vec(), what, id));
    }

    /// Bytes: their halves (of 8 bytes), raw and in hexadecimal. `lent`: an id let go once the other side sent it.
    fn bytes(&mut self, bytes: &[u8], what: &'static str, lent: bool) {
        let id = lent.then(|| Id::try_from(bytes).expect("an id"));
        for half in bytes.as_chunks::<8>().0 {
            self.needle(half, what, id);
            self.needle(hex::encode(half).as_bytes(), what, id);
        }
    }

    /// A token, as its text: its first and its last 16 characters.
    fn token(&mut self, token: &str, what: &'static str) {
        let t = token.as_bytes();
        if t.len() >= 16 {
            self.needle(&t[..16], what, None);
            self.needle(&t[t.len() - 16..], what, None);
        }
    }

    /// The first of them in `said`, but the ids `sent`.
    fn found(&self, said: &[u8], sent: &HashSet<Id>) -> Option<&'static str> {
        said.windows(8).enumerate().find_map(|(at, head)| {
            let head: [u8; 8] = head.try_into().expect("8 bytes");
            self.needles
                .get(&head)?
                .iter()
                .find(|(rest, _, id)| {
                    said[at + 8..].starts_with(rest) && !id.is_some_and(|i| sent.contains(&i))
                })
                .map(|(_, what, _)| *what)
        })
    }
}

struct Bench {
    rt: tokio::runtime::Runtime,
    router: axum::Router,
    server: Server,
    dir: std::path::PathBuf,
    inputs: u32,
}

impl Drop for Bench {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.dir);
    }
}

impl Bench {
    fn new() -> Bench {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .expect("a runtime");
        let dir = std::env::temp_dir().join(format!(
            "escouade-team-isolation-fuzz-{}-{}",
            std::process::id(),
            hex::encode(random::<4>())
        ));
        let mut config = Config::in_folder(&dir);
        config.limits.max_entry = 4096;
        config.limits.max_file = 16 << 10;
        config.limits.team_quota = 64 << 10;
        config.limits.page_bytes = 32 << 10;
        // Said here, never an exception for the loopback (MT-9).
        config.rates = Rates::unpaced();
        let server = rt.block_on(Server::open(config)).expect("the server opens");
        // Every account may create teams, as on an open server.
        rt.block_on(async {
            let app = server.app();
            let mut policy = app.server.policy();
            policy.creators = Creators::Anyone;
            policy.teams_per_account = u32::MAX;
            app.store.set_policy(&policy).await.expect("the policy");
            app.server.reload(app).await;
        });
        Bench {
            router: server.router(),
            rt,
            server,
            dir,
            inputs: 0,
        }
    }

    /// An account outside any team, its first device signed in.
    async fn account(&self, secrets: &mut Secrets) -> Dev {
        let key = SigningKey::from_bytes(&random());
        let public = key.verifying_key().to_bytes();
        let made = self
            .server
            .app()
            .store
            .create_account(public, crate::util::now())
            .await
            .expect("an account");
        secrets.bytes(&made.account, "an account", false);
        secrets.bytes(&public, "a public key", false);
        secrets.bytes(&made.id, "a device", true);
        let token = sign_in(&self.router, &key, made.id).await;
        secrets.token(&token, "a session");
        Dev {
            id: made.id,
            public,
            token,
        }
    }

    /// A device added to the account of `by`, its words not compared yet: the hash of the token it entered with.
    async fn waits(&self, secrets: &mut Secrets, team: Id, by: &Dev) -> [u8; 32] {
        let app = self.server.app();
        let now = crate::util::now();
        let opener = by.id;
        let by = app.store.device(opener).await.expect("the base");
        let (public, grant): ([u8; 32], [u8; 32]) = (random(), random());
        let waiting = Waiting {
            until: now + 600,
            grant,
            by: opener,
        };
        let made = app
            .store
            .add_account_device(
                by.expect("a device").account,
                public,
                vec![team],
                waiting,
                now,
                app.quotas(),
            )
            .await
            .expect("a device that waits");
        secrets.bytes(&public, "a public key", false);
        secrets.bytes(&made.id, "a device", true);
        secrets.bytes(&grant, "a token's hash", false);
        grant
    }

    /// A side, its team filled: something of it behind each route that reads.
    async fn side(&self) -> Side {
        let mut secrets = Secrets::default();
        let admin = self.account(&mut secrets).await;
        let team: Id = random();
        self.server
            .app()
            .store
            .create_team(team, admin.id, crate::util::now())
            .await
            .expect("a team");
        let mut devices = vec![admin];
        for _ in 0..2 {
            let seed: [u8; 32] = random();
            let path = format!("/v2/teams/{}/devices/enrollments", hex::encode(team));
            let body = encode(&EnrollmentRequest::default());
            let said = self.ok("POST", &path, &devices[0], body).await;
            let token = cbor::decode::<TokenResponse>(&said).expect("a token").token;
            let (id, session) = enrol(&self.router, &token, seed).await;
            let public = SigningKey::from_bytes(&seed).verifying_key().to_bytes();
            secrets.bytes(&public, "a public key", false);
            secrets.bytes(&id, "a device", true);
            secrets.token(&session, "a session");
            devices.push(Dev {
                id,
                public,
                token: session,
            });
        }
        let path = format!("/v2/teams/{}/devices/enrollments", hex::encode(team));
        let body = encode(&EnrollmentRequest::default());
        let said = self.ok("POST", &path, &devices[0], body).await;
        let waits = cbor::decode::<TokenResponse>(&said).expect("a token").token;
        secrets.token(&waits, "a token");
        let enrollment = token_hash(&waits);
        secrets.bytes(&enrollment, "a token's hash", false);
        let grant = self.waits(&mut secrets, team, &devices[0]).await;
        devices.push(self.account(&mut secrets).await);
        let mut side = Side {
            team,
            devices,
            mark: random(),
            projects: [random(), random()],
            files: [random(), random()],
            tickets: [random(), random()],
            request: random(),
            lookup: random(),
            slots: Vec::new(),
            tokens: Vec::new(),
            enrollment,
            grant,
            recoveries: [new_token(), new_token()],
            digests: Vec::new(),
            passage: random(),
            passages: Vec::new(),
            secrets,
            sent: HashSet::new(),
        };
        side.secrets.bytes(&side.team, "the team", false);
        side.secrets.bytes(&side.mark, "a content", false);
        side.secrets.bytes(&side.lookup, "the code's lookup", false);
        let ids = [side.projects, side.files, side.tickets].concat();
        for id in ids.iter().chain([&side.request]) {
            side.secrets.bytes(id, "an id", true);
        }
        side.secrets
            .bytes(&side.passage, "a word on the certificate", true);
        for token in &side.recoveries {
            side.secrets.token(token, "a recovery's token");
            side.secrets
                .bytes(&token_hash(token), "a recovery's hash", false);
        }
        self.fill(&side).await;
        self.fill_for_the_operator(&mut side).await;
        side
    }

    /// What the team says to the server's operator, and to whoever has its id (MT-10): a recovery that waits and one
    /// granted, an entry that blocks it, a word on the server's certificate.
    async fn fill_for_the_operator(&self, side: &mut Side) {
        let at = |rest: &str| format!("/v2/teams/{}{rest}", hex::encode(side.team));
        let store = &self.server.app().store;
        let (admin, newcomer) = (&side.devices[0], &side.devices[3]);
        for (token, granted) in side.recoveries.iter().zip([false, true]) {
            let hash = token_hash(token);
            let ask = encode(&RecoveryAsk {
                team: side.team.to_vec(),
                token_hash: hash.to_vec(),
            });
            self.ok("POST", RECOVERY, newcomer, ask).await;
            if granted {
                let now = crate::util::now();
                let settled = store.settle_recovery(hash, true, now + 3600, now).await;
                settled.expect("the base").expect("a recovery that waits");
            }
        }
        let page = Page {
            entries: 1,
            bytes: usize::MAX,
        };
        let streams = [
            Stream::Team,
            Stream::Project(side.projects[0]),
            Stream::Project(side.projects[1]),
        ];
        for stream in streams {
            let (entries, _) = store.read(side.team, stream, 0, page).await.expect("read");
            let digest = entry_digest(&entries[0]);
            side.secrets.bytes(&digest, "a blocking entry", false);
            side.digests.push(digest);
        }
        let blocking = encode(&side.names(None, 0));
        self.ok("POST", &at("/blocked"), admin, blocking).await;
        let word = side.passage.to_vec();
        let entry = encode(&AppendRequest {
            kind: Kind::Message,
            epoch: None,
            payload: word.clone(),
            fence: None,
            lease: None,
            own: false,
        });
        let path = at(&format!("/projects/{}/stream", hex::encode(CERT_STREAM)));
        self.ok("POST", &path, admin, entry).await;
        side.passages.push(word);
    }

    /// The operator refuses what waits of the inputs before: a bound reached would keep the next ones' out.
    async fn refuse_the_recoveries(&self) {
        let store = &self.server.app().store;
        for r in store.recoveries().await.expect("the recoveries") {
            let now = crate::util::now();
            let settled = store.settle_recovery(r.hash, false, now, now).await;
            settled.expect("the base");
        }
    }

    /// What a refused write on the server's management must leave as it was.
    async fn at_rest(&self) -> String {
        let store = &self.server.app().store;
        let kept = (
            store.counts().await.expect("the counts"),
            store.policy().await.expect("the policy"),
            store.server_roles().await.expect("the roles"),
            store.recoveries().await.expect("the recoveries").len(),
            store.reports(None).await.expect("the reports").len(),
            store.setting(crate::operate::BACKUP_AT).await.expect("it"),
            self.dir.join("transfer").exists(),
        );
        format!("{kept:?}")
    }

    async fn fill(&self, side: &Side) {
        let at = |rest: &str| format!("/v2/teams/{}{rest}", hex::encode(side.team));
        let [admin, _, machine, newcomer] = &side.devices[..] else {
            unreachable!("four devices")
        };
        let mark = side.mark.to_vec();
        let role = encode(&RoleRequest {
            role: Role::Service,
        });
        let path = at(&format!("/devices/{}/role", hex::encode(machine.id)));
        self.ok("POST", &path, admin, role).await;
        let entry = encode(&AppendRequest {
            kind: Kind::Message,
            epoch: None,
            payload: mark.clone(),
            fence: None,
            lease: None,
            own: false,
        });
        self.ok("POST", &at("/stream"), admin, entry.clone()).await;
        let nothing = || encode(&ClaimRequest::default());
        let snapshot = encode(&SnapshotPut {
            upto: 1,
            payload: mark.clone(),
        });
        for (project, ticket) in side.projects.iter().zip(&side.tickets) {
            let p = format!("/projects/{}", hex::encode(project));
            let claim = at(&format!("{p}/claims/{}", hex::encode(ticket)));
            self.ok("POST", &at(&format!("{p}/stream")), admin, entry.clone())
                .await;
            self.ok("POST", &claim, admin, nothing()).await;
            self.ok(
                "PUT",
                &at(&format!("{p}/snapshot")),
                admin,
                snapshot.clone(),
            )
            .await;
        }
        let code = encode(&CodePut {
            lookup: side.lookup.to_vec(),
            card: mark.clone(),
            expires: None,
            role: Role::Member,
        });
        self.ok("PUT", &at("/code"), admin, code).await;
        let [one, two] = side.files.map(hex::encode);
        let project = hex::encode(side.projects[0]);
        let file = at(&format!("/files/{one}"));
        self.ok("PUT", &file, admin, mark.clone()).await;
        let file = at(&format!("/projects/{project}/files/{two}"));
        self.ok("PUT", &file, admin, mark).await;
        let asked = encode(&side.asks(&[]));
        self.ok("POST", &at("/requests"), newcomer, asked).await;
    }

    /// A step of the making of a side, which passes: its answer.
    async fn ok(&self, method: &str, path: &str, by: &Dev, body: Vec<u8>) -> Vec<u8> {
        let token = Some(by.token.as_str());
        let (status, _, said) = send(&self.router, named(method), path, token, body).await;
        assert!(status.is_success(), "{status} {method} {path}");
        said
    }
}

fn named(method: &str) -> Method {
    method.parse().expect("a method")
}

impl Side {
    /// Its content: its mark, and the fuzzer's noise.
    fn content(&self, noise: &[u8]) -> Vec<u8> {
        [&self.mark[..], noise].concat()
    }

    /// The 33 bytes of a message of the pairing.
    fn message(&self) -> Vec<u8> {
        [&self.mark[..], &self.mark[..], &[0]].concat()
    }

    /// The request of its newcomer.
    fn asks(&self, noise: &[u8]) -> RequestPost {
        RequestPost {
            id: self.request.to_vec(),
            lookup: self.lookup.to_vec(),
            gen: 1,
            key_package: self.content(noise),
            intro: self.mark.to_vec(),
            mac: self.mark.repeat(2),
        }
    }

    /// Its first entry of a stream, named to the operator: the team's, or the project's `nth`.
    fn names(&self, project: Option<Id>, nth: usize) -> EntryReport {
        EntryReport {
            digest: self.digests[project.map_or(0, |_| 1 + nth)].to_vec(),
            project: project.map(|p| p.to_vec()),
            seq: 1,
        }
    }

    /// A recovery's hash, by the step's number: the one that waits, one with the same code to compare, the one granted;
    /// else one nobody asked.
    fn recovery(&self, n: u8) -> [u8; 32] {
        let waits = token_hash(&self.recoveries[0]);
        match n % 4 {
            1 => waits,
            2 => {
                let mut twin: [u8; 32] = random();
                twin[..CHECK_BYTES].copy_from_slice(&waits[..CHECK_BYTES]);
                twin
            }
            3 => token_hash(&self.recoveries[1]),
            _ => random(),
        }
    }
}

/// One step, read from the fuzzer's bytes.
struct Step<'a> {
    who: u8,
    route: usize,
    team: u8,
    ids: u8,
    body: u8,
    n: u8,
    noise: &'a [u8],
}

fn steps(data: &[u8]) -> Vec<Step<'_>> {
    let mut rest = data;
    let mut steps = Vec::new();
    while let [who, route, team, ids, body, n, tail @ ..] = rest {
        if steps.len() == STEPS {
            break;
        }
        let (noise, tail) = tail.split_at(usize::from(n >> 3).min(tail.len()));
        steps.push(Step {
            who: *who,
            route: usize::from(*route) % ROUTES.len(),
            team: *team,
            ids: *ids,
            body: *body,
            n: *n,
            noise,
        });
        rest = tail;
    }
    steps
}

/// The public key of a device the server does not know.
fn new_key() -> Vec<u8> {
    let key = SigningKey::from_bytes(&random());
    key.verifying_key().to_bytes().to_vec()
}

/// What a step names: the side its ids come from (its own, or the other's), the project's rank there, the ids picked.
struct Named<'a> {
    of: &'a Side,
    nth: usize,
    team: Id,
    project: Id,
    device: Id,
    ticket: Id,
}

impl Step<'_> {
    /// One time in eight, the fuzzer's bytes alone.
    fn raw(&self) -> bool {
        self.body % 8 == 7
    }
}

/// A step's body: the one its route reads, its contents the sender's, its small numbers the fuzzer's; or the fuzzer's
/// bytes alone.
fn body_of(s: &Step<'_>, me: &Side, by: &Dev, named: &Named<'_>) -> Vec<u8> {
    if s.raw() {
        return s.noise.to_vec();
    }
    let &Named {
        of,
        nth,
        team,
        project,
        device,
        ticket,
    } = named;
    let n = u64::from(s.n % 4);
    let yes = s.n & 1 == 1;
    let role = match s.n % 3 {
        0 => Role::Member,
        1 => Role::Service,
        _ => Role::Admin,
    };
    let content = me.content(s.noise);
    let token = me.tokens.last().cloned().unwrap_or_else(|| "none".into());
    let (method, template) = ROUTES[s.route];
    if method == "GET" || method == "DELETE" {
        return Vec::new();
    }
    match template {
        // A device signed in enrols under its own key.
        "/v2/enroll" => encode(&EnrollRequest {
            token: if s.body % 8 == 5 {
                me.recoveries[1].clone()
            } else {
                token
            },
            public_key: by.public.to_vec(),
        }),
        "/v2/auth/challenge" => encode(&ChallengeRequest {
            device: device.to_vec(),
        }),
        "/v2/auth/session" => encode(&SessionRequest {
            device: device.to_vec(),
            challenge: vec![1; 32],
            signature: vec![2; 64],
        }),
        "/v2/pair/{slot}/try" => encode(&PairTry {
            message: me.message(),
            confirm: me.mark.repeat(2),
        }),
        "/v2/pair/{slot}/take" => encode(&PairTake { token }),
        "/v2/accounts/devices" => encode(&AccountDeviceRequest {
            token,
            public_key: new_key(),
        }),
        "/v2/accounts/devices/pair" | "/v2/teams/{team}/pair" => encode(&PairOpen {
            message: me.message(),
        }),
        "/v2/accounts/devices/pair/{slot}/answer" => encode(&AccountPairAnswer {
            sealed: content,
            token_hash: crate::util::token_hash(&token).to_vec(),
            teams: vec![ByteBuf::from(me.team.to_vec())],
            admits: true,
        }),
        "/v2/teams/{team}/pair/{slot}/answer" => encode(&PairAnswer { sealed: content }),
        "/v2/accounts" => encode(&AccountAsk {
            public_key: new_key(),
            lookup: me.lookup.to_vec(),
        }),
        "/v2/teams/{team}/code" => encode(&CodePut {
            lookup: me.lookup.to_vec(),
            card: content,
            expires: yes.then(|| crate::util::now() + 3600),
            role,
        }),
        "/v2/teams/{team}/requests" => encode(&me.asks(s.noise)),
        "/v2/teams/{team}/requests/{request}/accept" => encode(&RequestAccept {
            epoch: n,
            commit: content.clone(),
            welcome: content,
            role: Role::Member,
        }),
        "/v2/teams/{team}/requests/{request}/refuse" => encode(&RequestRefuse {
            block: yes,
            mac_failed: s.n & 2 == 2,
        }),
        "/v2/teams/{team}/devices/{device}/role" => encode(&RoleRequest { role }),
        // The invitation of a device: of the sender's team, or of the other's.
        "/v2/teams/{team}/devices/enrollments" => encode(&EnrollmentRequest {
            device: yes.then(|| device.to_vec()),
            ..Default::default()
        }),
        // A person taken out (ESC-914), by their device; a device nobody has with it.
        "/v2/teams/{team}/members/remove" => encode(&MemberRemove {
            devices: [Some(device), yes.then(random)]
                .into_iter()
                .flatten()
                .map(|d: Id| ByteBuf::from(d.to_vec()))
                .collect(),
        }),
        "/v2/teams/{team}/stream" | "/v2/teams/{team}/projects/{project}/stream" => {
            let commit = n == 3;
            // The stream of the server's certificate is given to whoever asks: a word on it, never a content.
            let content = if project == CERT_STREAM {
                [&me.passage[..], s.noise].concat()
            } else {
                content
            };
            encode(&AppendRequest {
                kind: if commit { Kind::Commit } else { Kind::Message },
                epoch: commit.then_some(u64::from(s.ids >> 6)),
                payload: content,
                fence: (s.body % 8 == 6).then(|| FenceWire {
                    ticket: ticket.to_vec(),
                    token: n,
                }),
                lease: None,
                own: false,
            })
        }
        "/v2/teams/{team}/projects/{project}/access" => encode(&AccessWire {
            everyone: yes,
            devices: vec![ByteBuf::from(device.to_vec())],
        }),
        "/v2/teams/{team}/projects/{project}/claims/{ticket}" => encode(&ClaimRequest {
            expected: yes.then_some(n),
        }),
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/hand" => encode(&HandRequest {
            token: n,
            to: device.to_vec(),
        }),
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/renew"
        | "/v2/teams/{team}/projects/{project}/claims/{ticket}/release"
        | "/v2/teams/{team}/projects/{project}/claims/{ticket}/withdraw"
        | "/v2/teams/{team}/leases/{name}/renew"
        | "/v2/teams/{team}/leases/{name}/release" => encode(&TokenRequest { token: n }),
        "/v2/teams/{team}/projects/{project}/snapshot" => encode(&SnapshotPut {
            upto: n,
            payload: content,
        }),
        "/v2/teams/{team}/projects/{project}/snapshot/unreadable" => {
            encode(&SnapshotFlag { upto: n })
        }
        "/v2/teams/{team}/files/{file}" | "/v2/teams/{team}/projects/{project}/files/{file}" => {
            content
        }
        "/v2/server/operators" | "/v2/server/creators" => {
            encode(&crate::server::wire::RoleChange {
                account: device.to_vec(),
                on: yes,
            })
        }
        "/v2/teams/{team}/blocked" => encode(&of.names(yes.then_some(project), nth)),
        "/v2/server/recovery" => encode(&RecoverySettle {
            token_hash: of.recovery(1).to_vec(),
            grant: yes,
        }),
        "/v2/server/drop-entry" => {
            let blocking = of.names(None, 0);
            encode(&EntrySettle {
                team: team.to_vec(),
                project: None,
                seq: blocking.seq,
                digest: blocking.digest,
                remove: yes,
            })
        }
        "/v2/server/update" => encode(&ServerUpdateAsk { to: None }),
        "/v2/server/restore" => encode(&RestoreBegin { size: n + 1 }),
        "/v2/server/restore/{offset}" => content,
        // An empty map: what the others read, or refuse.
        _ => vec![0xa0],
    }
}

pub fn isolation(data: &[u8]) {
    thread_local! {
        static BENCH: std::cell::RefCell<Option<Bench>> = const { std::cell::RefCell::new(None) };
    }
    let steps = steps(data);
    if steps.is_empty() {
        return;
    }
    BENCH.with(|b| {
        let mut b = b.borrow_mut();
        if b.as_ref().is_some_and(|b| b.inputs >= INPUTS_PER_SERVER) {
            *b = None;
        }
        let bench = b.get_or_insert_with(Bench::new);
        bench.inputs += 1;
        let bench = &*bench;
        bench.rt.block_on(async {
            bench.refuse_the_recoveries().await;
            let mut sides = [bench.side().await, bench.side().await];
            for s in &steps {
                play(bench, &mut sides, s).await;
            }
        });
    });
    COVER.input();
}

async fn play(bench: &Bench, sides: &mut [Side; 2], s: &Step<'_>) {
    let (method, template) = ROUTES[s.route];
    let who = usize::from(s.who) % 9;
    // The sender's side (one without a session stands on A's, and is told nothing of either), and the other.
    let (mine, device) = (who / 4 % 2, (who < 8).then_some(who % 4));
    let (me, other) = (&sides[mine], &sides[1 - mine]);

    // Whose team: mine, the other's one time in two.
    let theirs = s.team & 1 == 1;
    let team = if theirs { other.team } else { me.team };
    // Whose ids: mine, or those of the other side it may have heard of (the first of each).
    let borrowed = s.ids & 1 == 1;
    let nth = usize::from(s.ids >> 1) % 2;
    let pick = |mine: &[Id; 2], other: &[Id; 2]| if borrowed { other[0] } else { mine[nth] };
    // One time in eight, the stream of the server's certificate in place of a project.
    let project = if s.team >> 5 == 7 {
        CERT_STREAM
    } else {
        pick(&me.projects, &other.projects)
    };
    let file = pick(&me.files, &other.files);
    let ticket = pick(&me.tickets, &other.tickets);
    let of = if borrowed { other } else { me };
    let request = of.request;
    let device_id = of.devices[usize::from(s.ids >> 2) % of.devices.len()].id;
    // A slot of the other's is tried on the routes that ask whose it is; on the open ones it is the secret itself.
    let slots = if borrowed && !template.starts_with("/v2/pair/") {
        &other.slots
    } else {
        &me.slots
    };
    let slot = match (device, slots.last()) {
        (Some(_), Some(slot)) => slot.clone(),
        _ => "no-slot".into(),
    };
    // The lookup of its own code; without a session, or the ids borrowed, one nobody has.
    let lookup = if device.is_some() && !borrowed {
        me.lookup
    } else {
        random()
    };
    let at = |team: &Id| {
        let path = template
            .replace("{team}", &hex::encode(team))
            .replace("{project}", &hex::encode(project))
            .replace("{file}", &hex::encode(file))
            .replace("{ticket}", &hex::encode(ticket))
            .replace("{request}", &hex::encode(request))
            .replace("{enrollment}", &hex::encode(of.enrollment))
            .replace("{grant}", &hex::encode(of.grant))
            .replace("{device}", &hex::encode(device_id))
            .replace("{slot}", &slot)
            .replace("{lookup}", &hex::encode(lookup))
            .replace("{name}", "overseer")
            .replace("{offset}", &(s.n % 4).to_string())
            .replace("{id}", &hex::encode(ticket));
        if method == "GET" && path.ends_with("/stream") {
            format!("{path}?since={}", s.n % 4)
        } else if method == "DELETE" && path.ends_with("/snapshot") {
            format!("{path}?upto={}", s.n % 4)
        } else {
            path
        }
    };
    // The open routes of a recovery read the same from anyone. Without a session, no content of a side to give.
    let hash = of.recovery(s.n);
    let ask = |team: &Id| {
        encode(&RecoveryAsk {
            team: team.to_vec(),
            token_hash: hash.to_vec(),
        })
    };
    let look_for = |hash: [u8; 32]| {
        encode(&RecoveryLook {
            token_hash: hash.to_vec(),
        })
    };
    let body = match (template, device) {
        (RECOVERY, _) if !s.raw() => ask(&team),
        (RECOVERY_STATE, _) if !s.raw() => look_for(hash),
        (_, Some(d)) => {
            let named = Named {
                of,
                nth: if borrowed { 0 } else { nth },
                team,
                project,
                device: device_id,
                ticket,
            };
            body_of(s, me, &me.devices[d], &named)
        }
        (_, None) => [&[0xa0], s.noise].concat(),
    };
    // A write on the server's management, refused, moves nothing.
    let manages = template.starts_with("/v2/server/");
    let before = match manages && method != "GET" {
        true => Some(bench.at_rest().await),
        false => None,
    };
    let token = device.map(|d| me.devices[d].token.clone());
    let token = token.as_deref();
    let path = at(&team);
    // The ids this request really carries, in its path or its body: they alone may come back.
    let carried: Vec<Id> = [project, file, ticket, request, device_id]
        .into_iter()
        .filter(|id| path.contains(&hex::encode(id)) || body.windows(16).any(|w| w == id))
        .collect();
    let router = &bench.router;
    let answer = send(router, named(method), &path, token, body.clone()).await;
    let status = answer.0;
    let busy =
        status == StatusCode::SERVICE_UNAVAILABLE && answer.2.windows(4).any(|w| w == b"busy");
    assert!(
        busy || !status.is_server_error(),
        "{status} for {method} {path}"
    );

    if manages {
        assert!(
            matches!(status, StatusCode::UNAUTHORIZED | StatusCode::FORBIDDEN),
            "{status} for {method} {path}, by an account without a role on the server"
        );
    }
    if let Some(before) = before {
        let after = bench.at_rest().await;
        assert_eq!(after, before, "{method} {path}, refused, moved the server");
    }

    // Without a session, every team is another's.
    let theirs = theirs || device.is_none();
    let in_team = template.starts_with("/v2/teams/{team}");
    if theirs && in_team {
        assert!(!status.is_success(), "{status} for {method} {path}");
        let nowhere = send(router, named(method), &at(&random()), token, body.clone()).await;
        assert!(
            answer == nowhere,
            "{method} {path} tells the other's team from none: {status}, {} elsewhere",
            nowhere.0
        );
    }
    if template == RECOVERY && !s.raw() {
        let nowhere = send(router, named(method), &path, token, ask(&random())).await;
        assert!(answer == nowhere, "a recovery tells a team from none");
    }
    if template == RECOVERY_STATE && !s.raw() {
        let granted = RecoveryState {
            state: RecoveryAnswer::Granted,
        };
        // Granted, to who has its hash (its asker), as long as its team is there.
        let told = s.n % 4 == 3 && status == StatusCode::OK && answer.2 == encode(&granted);
        if !told {
            let unknown = send(router, named(method), &path, token, look_for(random())).await;
            assert!(answer == unknown, "a recovery that waits is told from none");
        }
    }
    let writes_a_project =
        (method, template) == ("POST", "/v2/teams/{team}/projects/{project}/stream");
    let mut given = None;
    if template == PASSAGES {
        let side = if team == me.team { me } else { other };
        let last = side.passages.len().saturating_sub(PASSAGES_GIVEN);
        let of = |signed: &[Vec<u8>]| {
            encode(&Passages {
                signed: signed.iter().cloned().map(ByteBuf::from).collect(),
            })
        };
        // Its administrators' words and nothing else; none once the team is gone.
        assert_eq!(status, StatusCode::OK, "{path}");
        if answer.2 != of(&side.passages[last..]) {
            let nowhere = send(router, named(method), &at(&random()), token, body.clone()).await;
            assert!(answer.2 == of(&[]) && answer == nowhere, "{path} says more");
        }
        given = Some(side.passage);
    }

    let (_, headers, said) = answer;
    let mut heard = Vec::new();
    for (name, value) in &headers {
        heard.extend_from_slice(name.as_str().as_bytes());
        heard.push(0);
        heard.extend_from_slice(value.as_bytes());
        heard.push(0);
    }
    heard.extend_from_slice(&said);
    let names_a_team = in_team || matches!(template, RECOVERY | PASSAGES);
    let theirs = theirs && names_a_team;
    COVER.step(s.route, status, theirs, borrowed, heard.len());

    // What this side sent of the other's may come back to it from now on.
    let look = |of: &Side, sent: &HashSet<Id>| {
        if let Some(what) = of.secrets.found(&heard, sent) {
            panic!("{what} of the other side in the answer to {method} {path} ({status})");
        }
    };
    if device.is_none() {
        // Without a session: nothing of either side, but the ids it carried.
        let carried = carried.into_iter().chain(given).collect();
        look(&sides[0], &carried);
        look(&sides[1], &carried);
        return;
    }
    if borrowed {
        sides[mine].sent.extend(carried);
    }
    let mut allowed = sides[mine].sent.clone();
    allowed.extend(given);
    look(&sides[1 - mine], &allowed);
    if status.is_success() {
        learn(&mut sides[mine], s.route, &said);
        let word = cbor::decode::<AppendRequest>(&body);
        if let (CERT_STREAM, true, Ok(entry)) = (project, writes_a_project, word) {
            sides[mine].passages.push(entry.payload);
        }
    }
}

/// What a side is given by its answers, which the other must never see.
fn learn(me: &mut Side, route: usize, said: &[u8]) {
    let token = |me: &mut Side, t: String| {
        me.secrets.token(&t, "a token");
        me.secrets.bytes(&token_hash(&t), "a token's hash", false);
        me.tokens.push(t);
    };
    let born = |me: &mut Side, account: &[u8], device: &[u8]| {
        me.secrets.bytes(account, "an account", false);
        let id = Id::try_from(device).expect("a device's id");
        if !me.devices.iter().any(|d| d.id == id) {
            me.secrets.bytes(device, "a device", true);
            // Named by the next steps (revoked, say), never a sender.
            let token = String::new();
            let public = [0; 32];
            me.devices.push(Dev { id, public, token });
        }
    };
    match ROUTES[route] {
        ("POST", "/v2/teams/{team}/devices/enrollments") => {
            if let Ok(t) = cbor::decode::<TokenResponse>(said) {
                token(me, t.token);
            }
        }
        ("POST", "/v2/pair/{slot}/try") => {
            if let Ok(t) = cbor::decode::<PairTried>(said) {
                token(me, t.token);
            }
        }
        ("POST", "/v2/accounts/devices/pair" | "/v2/teams/{team}/pair") => {
            if let Ok(o) = cbor::decode::<PairOpened>(said) {
                me.slots.push(o.slot);
            }
        }
        ("POST", "/v2/enroll" | "/v2/teams") => {
            if let Ok(e) = cbor::decode::<EnrollResponse>(said) {
                if e.team != me.team {
                    me.secrets.bytes(&e.team, "a team", false);
                }
            }
        }
        ("POST", "/v2/accounts/devices") => {
            if let Ok(a) = cbor::decode::<AccountDeviceAdded>(said) {
                born(me, &a.account, &a.device);
            }
        }
        ("POST", "/v2/accounts") => {
            if let Ok(a) = cbor::decode::<AccountMade>(said) {
                born(me, &a.account, &a.device);
            }
        }
        _ => {}
    }
}

/// What the target played, for its report: with `ESCOUADE_FUZZ_COVER=1`, a line for each route on the error output,
/// every 1000 inputs.
struct Cover {
    inputs: AtomicU64,
    bytes: AtomicU64,
    /// By route: tried, answered with a success, tried on the other's team, tried with the other's ids.
    routes: [[AtomicU64; 4]; ROUTES.len()],
}

static COVER: Cover = Cover {
    inputs: AtomicU64::new(0),
    bytes: AtomicU64::new(0),
    routes: [const { [const { AtomicU64::new(0) }; 4] }; ROUTES.len()],
};

impl Cover {
    fn step(&self, route: usize, status: StatusCode, theirs: bool, borrowed: bool, bytes: usize) {
        self.bytes.fetch_add(bytes as u64, Relaxed);
        let said = [true, status.is_success(), theirs, borrowed];
        for (counter, yes) in self.routes[route].iter().zip(said) {
            counter.fetch_add(u64::from(yes), Relaxed);
        }
    }

    fn input(&self) {
        let n = self.inputs.fetch_add(1, Relaxed) + 1;
        if !n.is_multiple_of(1000) || std::env::var_os("ESCOUADE_FUZZ_COVER").is_none() {
            return;
        }
        eprintln!("cover: {n} inputs, {} bytes read", self.bytes.load(Relaxed));
        for ((method, path), c) in ROUTES.iter().zip(&self.routes) {
            let [tried, passed, theirs, borrowed] = c.each_ref().map(|c| c.load(Relaxed));
            eprintln!(
                "cover: {method} {path}: {tried} tried, {passed} passed, {theirs} on the other's team, {borrowed} with the other's ids"
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `ROUTES` holds every path the router serves, and no other: a route added without its line here is not fuzzed.
    /// (`tests/isolation.rs` reads their methods too.)
    #[test]
    fn the_routes_are_the_router_s() {
        let source = include_str!("../lib.rs");
        let body = &source[source.find("pub fn router(").expect("fn router")..];
        let body = &body[..body.find("\n    }\n").expect("its end")];
        let served: HashSet<&str> = body
            .split(".route(")
            .skip(1)
            .filter_map(|r| r.split('"').nth(1))
            .collect();
        let here: HashSet<&str> = ROUTES.iter().map(|(_, p)| *p).collect();
        assert_eq!(here, served);
        assert!(ROUTES.len() <= 256, "a byte picks the route");
    }

    /// The committed seeds take every route to its success, but those named here: what the fuzzer starts from reaches
    /// behind each refusal.
    #[test]
    fn the_seeds_pass_every_route_a_side_can() {
        let seeds = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../fuzz/seeds/server-isolation"
        );
        for e in std::fs::read_dir(seeds).expect("the seeds") {
            isolation(&std::fs::read(e.unwrap().path()).unwrap());
        }
        let never: Vec<_> = ROUTES
            .iter()
            .zip(&COVER.routes)
            .filter(|(_, c)| c[1].load(Relaxed) == 0)
            .map(|((method, path), _)| format!("{method} {path}"))
            // The server's management (neither side owns it), its claim, the live connection (101, not played), and the
            // signature of a challenge (wrong on purpose).
            .filter(|r| {
                !r.contains("/v2/server/")
                    && !r.contains("/v2/claim")
                    && r != "GET /v2/live"
                    && r != "POST /v2/auth/session"
            })
            .collect();
        assert_eq!(never, Vec::<String>::new());
    }

    /// The detector sees what it looks for: each side's own answers carry its content, its ids and its team.
    #[test]
    fn what_is_looked_for_is_in_the_answers_to_its_own_side() {
        let bench = Bench::new();
        bench.rt.block_on(async {
            let side = bench.side().await;
            let admin = &side.devices[0];
            let team = hex::encode(side.team);
            let project = hex::encode(side.projects[1]);
            let none = HashSet::new();
            for path in [
                "/v2/me".to_string(),
                format!("/v2/teams/{team}/stream"),
                format!("/v2/teams/{team}/projects/{project}/stream"),
                format!("/v2/teams/{team}/projects/{project}/claims"),
                format!("/v2/teams/{team}/projects/{project}/snapshot"),
                format!("/v2/teams/{team}/files/{}", hex::encode(side.files[0])),
                format!("/v2/teams/{team}/devices"),
                format!("/v2/teams/{team}/devices/enrollments"),
                format!("/v2/teams/{team}/requests"),
                format!("/v2/codes/{}", hex::encode(side.lookup)),
                format!("/v2/teams/{team}/blocked"),
                format!("/v2/passages/{team}"),
            ] {
                let said = bench.ok("GET", &path, admin, Vec::new()).await;
                assert!(side.secrets.found(&said, &none).is_some(), "{path}");
            }
            let blocked = format!("/v2/teams/{team}/blocked");
            let said = bench.ok("GET", &blocked, admin, Vec::new()).await;
            assert!(said.windows(32).any(|w| w == side.digests[0]));
            // A piece of an id, raw or written: seen too; let go once sent, if it may be.
            let id = side.files[0];
            let (sent, team) = (HashSet::from([id]), HashSet::from([side.team]));
            assert!(side.secrets.found(&id[1..], &none).is_some());
            let text = format!("file {}", hex::encode(id));
            assert!(side.secrets.found(text.as_bytes(), &none).is_some());
            assert!(side.secrets.found(&id, &sent).is_none());
            assert!(side.secrets.found(&side.team, &team).is_some());
        });
    }

    /// What `GET /v2/passages/{team}` tells whoever has a team's id, without a session: its administrators' words on
    /// the server's certificate, so that it is here. A team that signed none is as one that does not exist.
    #[test]
    fn the_passages_tell_a_team_that_signed_one_and_no_other() {
        let bench = &Bench::new();
        bench.rt.block_on(async {
            let side = bench.side().await;
            let silent: Id = random();
            let store = &bench.server.app().store;
            let made = store.create_team(silent, side.devices[3].id, crate::util::now());
            made.await.expect("a team");
            let ask = |team: Id| {
                let path = format!("/v2/passages/{}", hex::encode(team));
                async move { send(&bench.router, Method::GET, &path, None, Vec::new()).await }
            };
            let signed = cbor::decode::<Passages>(&ask(side.team).await.2).expect("its words");
            assert_eq!(signed.signed, [ByteBuf::from(side.passage.to_vec())]);
            assert!(ask(silent).await == ask(random()).await);
        });
    }
}
