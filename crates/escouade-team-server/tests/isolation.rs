//! The isolation between the teams of one server (MT-1, `docs/TEAM-MULTI.md` §8.2), on SQLite and on PostgreSQL.
//!
//! Two teams, A and B, each with its administrator, a member and a machine of the team (`service`), a project with
//! its entries, a snapshot, its files, a claim, a lease and an open pairing slot. Every device of B tries **every
//! route of the router** on A, with A's ids and with B's ids under A: each answers 404, refused by the membership (the
//! metrics count it), and nothing of A moves. **The table of the routes is read in the router** (`fn router` of
//! `src/lib.rs`): a route added without its line, or a line without its route, fails the test.
//!
//! Then the live connection (a device of B hears nothing of A), `GET /v2/me` (the teams of its account only), the
//! quotas (B full, A writes still), a device taken out of A and member of B (A: 404, B: served), and a base of
//! protocol 1, refused at the start.
//!
//! The server's routes (MT-2, `/v2/server/…`, the rotation of its certificate included): 403 to every device of A
//! and of B, 401 without a session; an operator lists the teams and reads nothing of what they hold.

#[macro_use]
mod common;

use std::sync::atomic::Ordering;
use std::time::Duration;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::db::{Role, Waiting, OLD_BASE};
use escouade_team_server::transport::cbor;
use escouade_team_server::util::{now, random, token_hash};
use reqwest::{Method, StatusCode};

both!(
    every_route_of_a_team_answers_404_to_another_team,
    a_team_made_by_b_touches_nothing_of_a,
    a_file_of_a_asked_under_b_is_not_found,
    the_live_connection_of_b_hears_nothing_of_a,
    me_lists_the_teams_of_its_account_only,
    the_account_routes_of_b_touch_nothing_of_a,
    a_device_that_waits_for_its_admission_has_no_right_on_any_route,
    a_code_lookup_says_nothing_of_a_code_of_a,
    a_full_quota_in_b_leaves_a_writing,
    a_device_taken_out_of_a_is_still_served_in_b,
    a_base_of_protocol_1_is_refused,
    the_server_s_routes_refuse_every_account_without_its_role,
    an_operator_reads_no_content_of_a_team,
);

/// What a route is, for the isolation.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Line {
    /// `/v2/teams/{team}` and under it: a device of another team gets 404, and nothing moves.
    Team,
    /// Without a session: nothing of a team but by the secret it carries (a token, a slot of the pairing, an id of
    /// a join page), or nothing of a team at all.
    Open,
    /// With a session, outside any team: what it tells is the account's own (`me_lists_the_teams_of_its_account_only`,
    /// `the_live_connection_of_b_hears_nothing_of_a`).
    Account,
    /// Under `/v2/server/` (MT-2): the server's owner and its operators alone, 403 to any other account; what it
    /// tells of the teams is ids, counts and sizes, never a name nor a content.
    Server,
}

/// Every route of the router, by its method and its path as `fn router` writes it.
const TABLE: &[(&str, &str, Line)] = &[
    ("GET", "/healthz", Line::Open),
    // What the server is, its protocols and its certificate (EX-0): nothing of a team.
    ("GET", "/.well-known/escouade", Line::Open),
    ("GET", "/join/{id}", Line::Open),
    // A team code's card by its lookup (MT-5): what it tells is the card of the code one holds, nothing of a team one
    // has no code of (`a_code_lookup_says_nothing_of_a_code_of_a`).
    ("GET", "/v2/codes/{lookup}", Line::Open),
    // An account, for the holder of a code in force (MT-6): nothing of a team.
    ("POST", "/v2/accounts", Line::Open),
    // A request to enter, from a device outside the team by nature: it goes to the team of its code, and to no other
    // (`requests.rs`, `a_request_with_the_code_of_b_never_reaches_a`).
    ("POST", "/v2/teams/{team}/requests", Line::Account),
    ("GET", "/v2/teams/{team}/requests", Line::Team),
    // Taken back by the device that asked alone: 404 to any other.
    ("DELETE", "/v2/teams/{team}/requests/{request}", Line::Team),
    (
        "POST",
        "/v2/teams/{team}/requests/{request}/accept",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/requests/{request}/refuse",
        Line::Team,
    ),
    // The team code: set, replaced, taken away by an administrator of the team (MT-5).
    ("PUT", "/v2/teams/{team}/code", Line::Team),
    ("DELETE", "/v2/teams/{team}/code", Line::Team),
    ("POST", "/v2/enroll", Line::Open),
    ("POST", "/v2/auth/challenge", Line::Open),
    ("POST", "/v2/auth/session", Line::Open),
    ("GET", "/v2/me", Line::Account),
    ("GET", "/v2/live", Line::Account),
    ("GET", "/v2/pair/{slot}", Line::Open),
    ("POST", "/v2/pair/{slot}/try", Line::Open),
    ("POST", "/v2/pair/{slot}/take", Line::Open),
    // The devices of an account (MT-8): the new device enters by the token of its answer (nothing without it); the
    // other steps touch the account's own slots and devices alone (`the_account_routes_of_b_touch_nothing_of_a`).
    ("POST", "/v2/accounts/devices", Line::Open),
    ("POST", "/v2/accounts/devices/pair", Line::Account),
    ("DELETE", "/v2/accounts/devices/pair/{slot}", Line::Account),
    ("GET", "/v2/accounts/devices/pair/{slot}/try", Line::Account),
    (
        "POST",
        "/v2/accounts/devices/pair/{slot}/answer",
        Line::Account,
    ),
    (
        "POST",
        "/v2/accounts/devices/{device}/revoke",
        Line::Account,
    ),
    // A device added that waits, by the hash of its token (ESC-909).
    (
        "POST",
        "/v2/accounts/devices/entries/{grant}/admit",
        Line::Account,
    ),
    (
        "POST",
        "/v2/accounts/devices/entries/{grant}/revoke",
        Line::Account,
    ),
    // The claim of a new server (MT-2): nothing of a team, its key's signature or the code of its log.
    ("POST", "/v2/claim/challenge", Line::Open),
    ("POST", "/v2/claim", Line::Open),
    ("GET", "/v2/server/policy", Line::Server),
    ("PUT", "/v2/server/policy", Line::Server),
    ("GET", "/v2/server/roles", Line::Server),
    ("POST", "/v2/server/operators", Line::Server),
    ("POST", "/v2/server/creators", Line::Server),
    ("GET", "/v2/server/teams", Line::Server),
    ("POST", "/v2/server/teams/{team}/suspend", Line::Server),
    ("POST", "/v2/server/teams/{team}/resume", Line::Server),
    ("PUT", "/v2/server/teams/{team}/quota", Line::Server),
    ("POST", "/v2/server/teams/{team}/erase", Line::Server),
    ("POST", "/v2/server/certificate/rotate", Line::Server),
    // What the console did, from Escouade (MT-10).
    ("GET", "/v2/server/asked", Line::Server),
    ("POST", "/v2/server/recovery", Line::Server),
    ("POST", "/v2/server/drop-entry", Line::Server),
    ("GET", "/v2/server/audit-key", Line::Server),
    ("GET", "/v2/server/config", Line::Server),
    ("GET", "/v2/server/update", Line::Server),
    ("POST", "/v2/server/update", Line::Server),
    ("GET", "/v2/server/backup", Line::Server),
    ("POST", "/v2/server/backup", Line::Server),
    ("DELETE", "/v2/server/backup", Line::Server),
    ("GET", "/v2/server/backup/{offset}", Line::Server),
    ("GET", "/v2/server/restore", Line::Server),
    ("POST", "/v2/server/restore", Line::Server),
    ("PUT", "/v2/server/restore/{offset}", Line::Server),
    ("POST", "/v2/server/restore/apply", Line::Server),
    // A recovery asked and its answer, by the hash of the asker's token: never whether the team is there
    // (`tests/operate.rs`).
    ("POST", "/v2/recovery", Line::Open),
    ("POST", "/v2/recovery/state", Line::Open),
    // The fingerprints of this server its administrators signed, for a device the old certificate kept away: nothing
    // else of the team. The one exception to « a team of another answers as one that does not exist », by design: who
    // has its id learns it is here, once it signed one (`docs/TEAM-MULTI.md` §8.1; `src/fuzzing/isolation.rs`).
    ("GET", "/v2/passages/{team}", Line::Open),
    // The entry that blocks the team, named by its administrator; the server's audit key, for its register.
    ("GET", "/v2/teams/{team}/blocked", Line::Team),
    ("POST", "/v2/teams/{team}/blocked", Line::Team),
    ("GET", "/v2/teams/{team}/audit-key", Line::Team),
    // A team made by an account (MT-4): it makes its own, nothing of another (`a_team_made_by_b_touches_nothing_of_a`).
    ("POST", "/v2/teams", Line::Account),
    ("DELETE", "/v2/teams/{team}", Line::Team),
    ("DELETE", "/v2/teams/{team}/members/me", Line::Team),
    ("POST", "/v2/teams/{team}/members/remove", Line::Team),
    ("GET", "/v2/teams/{team}/devices", Line::Team),
    ("GET", "/v2/teams/{team}/devices/enrollments", Line::Team),
    ("POST", "/v2/teams/{team}/devices/enrollments", Line::Team),
    (
        "DELETE",
        "/v2/teams/{team}/devices/enrollments/{enrollment}",
        Line::Team,
    ),
    (
        "GET",
        "/v2/teams/{team}/devices/enrollments/alerts",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/devices/{device}/revoke",
        Line::Team,
    ),
    ("POST", "/v2/teams/{team}/devices/{device}/role", Line::Team),
    ("POST", "/v2/teams/{team}/pair", Line::Team),
    ("DELETE", "/v2/teams/{team}/pair/{slot}", Line::Team),
    ("GET", "/v2/teams/{team}/pair/{slot}/try", Line::Team),
    ("POST", "/v2/teams/{team}/pair/{slot}/answer", Line::Team),
    ("GET", "/v2/teams/{team}/stream", Line::Team),
    ("POST", "/v2/teams/{team}/stream", Line::Team),
    (
        "GET",
        "/v2/teams/{team}/projects/{project}/stream",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/stream",
        Line::Team,
    ),
    (
        "GET",
        "/v2/teams/{team}/projects/{project}/access",
        Line::Team,
    ),
    (
        "PUT",
        "/v2/teams/{team}/projects/{project}/access",
        Line::Team,
    ),
    ("GET", "/v2/teams/{team}/leases/{name}", Line::Team),
    ("POST", "/v2/teams/{team}/leases/{name}", Line::Team),
    ("POST", "/v2/teams/{team}/leases/{name}/renew", Line::Team),
    ("POST", "/v2/teams/{team}/leases/{name}/release", Line::Team),
    (
        "GET",
        "/v2/teams/{team}/projects/{project}/claims",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/renew",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/release",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/hand",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/claims/{ticket}/withdraw",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/keys",
        Line::Team,
    ),
    (
        "GET",
        "/v2/teams/{team}/projects/{project}/snapshot",
        Line::Team,
    ),
    (
        "PUT",
        "/v2/teams/{team}/projects/{project}/snapshot",
        Line::Team,
    ),
    (
        "DELETE",
        "/v2/teams/{team}/projects/{project}/snapshot",
        Line::Team,
    ),
    (
        "POST",
        "/v2/teams/{team}/projects/{project}/snapshot/unreadable",
        Line::Team,
    ),
    ("GET", "/v2/teams/{team}/snapshots/unreadable", Line::Team),
    ("GET", "/v2/teams/{team}/dropped", Line::Team),
    (
        "GET",
        "/v2/teams/{team}/projects/{project}/files/{file}",
        Line::Team,
    ),
    (
        "PUT",
        "/v2/teams/{team}/projects/{project}/files/{file}",
        Line::Team,
    ),
    (
        "DELETE",
        "/v2/teams/{team}/projects/{project}/files/{file}",
        Line::Team,
    ),
    ("GET", "/v2/teams/{team}/files/usage", Line::Team),
    ("GET", "/v2/teams/{team}/files/{file}", Line::Team),
    ("PUT", "/v2/teams/{team}/files/{file}", Line::Team),
    ("DELETE", "/v2/teams/{team}/files/{file}", Line::Team),
];

/// The routes of `fn router` (`src/lib.rs`), read in its source: each `.route("path", get(…).post(…)…)`, by method.
fn routes_of_the_router() -> Vec<(String, String)> {
    let source = include_str!("../src/lib.rs");
    let start = source
        .find("pub fn router(&self) -> Router {")
        .expect("fn router in src/lib.rs");
    let body = &source[start..];
    let body = &body[..body.find("\n    }\n").expect("the end of fn router")];
    let mut routes = Vec::new();
    let mut rest = body;
    while let Some(at) = rest.find(".route(") {
        rest = &rest[at + ".route(".len()..];
        // Its arguments, to the parenthesis that closes them.
        let mut depth = 1;
        let mut end = None;
        for (i, c) in rest.char_indices() {
            match c {
                '(' => depth += 1,
                ')' => {
                    depth -= 1;
                    if depth == 0 {
                        end = Some(i);
                        break;
                    }
                }
                _ => {}
            }
        }
        let end = end.expect("a .route( closed");
        let args = &rest[..end];
        let open = args.find('"').expect("a route's path is a literal");
        let close = open + 1 + args[open + 1..].find('"').unwrap();
        let path = &args[open + 1..close];
        let handlers = &args[close + 1..];
        for method in ["get", "post", "put", "delete", "patch"] {
            let call = format!("{method}(");
            let mut from = 0;
            while let Some(i) = handlers[from..].find(&call) {
                let i = from + i;
                // `get(` at the head of the chain, `.put(` along it; never inside a name (`api::get_file(`).
                let before = handlers[..i].chars().last();
                if before.is_some_and(|c| c == '.' || c == ',' || c.is_whitespace()) {
                    routes.push((method.to_uppercase(), path.to_string()));
                }
                from = i + call.len();
            }
        }
        rest = &rest[end..];
    }
    routes
}

/// Each route of the router has its line, each line its route.
#[test]
fn the_table_holds_every_route_of_the_router_and_no_other() {
    let routes = routes_of_the_router();
    assert_eq!(escouade_cert::wellknown::PATH, "/.well-known/escouade");
    assert!(routes.len() > 40, "the router read: {routes:?}");
    for (method, path) in &routes {
        assert!(
            TABLE.iter().any(|(m, p, _)| m == method && p == path),
            "{method} {path} is served without its line in the isolation table (tests/isolation.rs)"
        );
    }
    for (method, path, _) in TABLE {
        assert!(
            routes.iter().any(|(m, p)| m == method && p == path),
            "{method} {path} has a line, and the router does not serve it"
        );
    }
    // The server's routes are under `/v2/server/`, and only those.
    for (_, path, line) in TABLE {
        assert_eq!(
            path.starts_with("/v2/server/"),
            *line == Line::Server,
            "{path}"
        );
    }
    // A team's route carries the team in its path, and only those; but one, by which a device outside the team asks to
    // enter it (MT-6).
    for (method, path, line) in TABLE {
        let asks = (*method, *path) == ("POST", "/v2/teams/{team}/requests");
        assert_eq!(
            path.starts_with("/v2/teams/{team}") && !asks,
            *line == Line::Team,
            "{method} {path}"
        );
    }
}

/// A team, filled: its administrator, a member, a machine, and what each route of a team names.
struct Team {
    admin: Device,
    member: Device,
    machine: Device,
    project: [u8; 16],
    project_file: [u8; 16],
    file: [u8; 16],
    ticket: [u8; 16],
    slot: String,
    /// The lookup of the team's code (MT-5).
    lookup: [u8; 16],
    /// A request to enter it that waits (MT-6).
    request: [u8; 16],
    /// An enrolment token that may still serve.
    enrollment: String,
}

const LEASE: &str = "overseer";

async fn role(admin: &Device, device: &Device, role: Role) {
    let r = admin
        .client
        .request(
            Method::POST,
            &format!("/v2/teams/:t/devices/{}/role", device.id_hex()),
        )
        .header("content-type", "application/cbor")
        .body(cbor::encode(&RoleRequest { role }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
}

impl Team {
    async fn filled(s: &TestServer) -> Team {
        let admin = s.new_team().await;
        let member = s.add_device(&admin).await;
        let mut machine = s.add_device(&admin).await;
        role(&admin, &machine, Role::Service).await;
        machine.sign_in().await.unwrap();
        let (project, project_file, file, ticket) = (random(), random(), random(), random());
        admin.message(b"a message").await;
        admin.append_project(&project, b"an operation").await.ok();
        let kept: Answer<SnapshotKept> = admin
            .client
            .put(
                &format!("/v2/teams/:t/projects/{}/snapshot", hex::encode(project)),
                &SnapshotPut {
                    upto: 1,
                    payload: b"a snapshot".to_vec(),
                },
            )
            .await;
        kept.ok();
        assert_eq!(
            admin
                .file_in(Method::PUT, &project, &project_file, Some(vec![1; 10]))
                .await
                .0,
            StatusCode::CREATED
        );
        assert_eq!(
            admin.put_file(&file, vec![2; 10]).await,
            StatusCode::CREATED
        );
        let claimed: Answer<ClaimAnswer> = member
            .client
            .post(
                &format!(
                    "/v2/teams/:t/projects/{}/claims/{}",
                    hex::encode(project),
                    hex::encode(ticket)
                ),
                &ClaimRequest { expected: None },
            )
            .await;
        claimed.ok();
        let leased: Answer<LeaseAnswer> = machine
            .client
            .post(
                &format!("/v2/teams/:t/leases/{LEASE}"),
                &ciborium::Value::Map(Vec::new()),
            )
            .await;
        leased.ok();
        let opened: PairOpened = admin
            .client
            .post(
                "/v2/teams/:t/pair",
                &PairOpen {
                    message: vec![1; 33],
                },
            )
            .await
            .ok();
        let lookup: [u8; 16] = random();
        let kept: CodeKept = admin
            .client
            .put(
                "/v2/teams/:t/code",
                &CodePut {
                    lookup: lookup.to_vec(),
                    card: b"a sealed card".to_vec(),
                    expires: None,
                    role: Role::Member,
                },
            )
            .await
            .ok();
        assert!(!kept.replaced);
        // A request to enter by the code, waiting (MT-6).
        let request: [u8; 16] = random();
        let asked: Answer<RequestKept> = s
            .new_account()
            .await
            .client
            .post(
                &format!("/v2/teams/{}/requests", admin.team_hex()),
                &RequestPost {
                    id: request.to_vec(),
                    lookup: lookup.to_vec(),
                    gen: 1,
                    key_package: b"a KeyPackage".to_vec(),
                    intro: b"a sealed presentation".to_vec(),
                    mac: vec![7; 32],
                },
            )
            .await;
        asked.ok();
        let enrollment = admin.enrollment_token().await;
        Team {
            admin,
            member,
            machine,
            project,
            project_file,
            file,
            ticket,
            slot: opened.slot,
            lookup,
            request,
            enrollment,
        }
    }

    /// A route's path, its team `team` and its other ids this team's.
    fn fill(&self, path: &str, team: &[u8]) -> String {
        let file = if path.contains("/projects/{project}/files/{file}") {
            self.project_file
        } else {
            self.file
        };
        path.replace("{team}", &hex::encode(team))
            .replace("{project}", &hex::encode(self.project))
            .replace("{file}", &hex::encode(file))
            .replace("{ticket}", &hex::encode(self.ticket))
            .replace("{device}", &self.member.id_hex())
            .replace("{slot}", &self.slot)
            .replace("{request}", &hex::encode(self.request))
            .replace("{enrollment}", &hex::encode(token_hash(&self.enrollment)))
            .replace("{name}", LEASE)
            .replace("{offset}", "0")
    }

    /// What the team holds, as its administrator reads it: what no device of another team may move.
    async fn seen(&self) -> String {
        let a = &self.admin;
        let devices: Devices = a.client.get("/v2/teams/:t/devices").await.ok();
        let mut devices: Vec<_> = devices
            .devices
            .iter()
            .map(|d| (hex::encode(&d.id), format!("{:?}", d.role), d.revoked))
            .collect();
        devices.sort();
        let team = a.read_team(0).await;
        let project = a.read_project(&self.project, 0).await;
        let snapshot: Answer<SnapshotInfo> = a
            .client
            .get(&format!(
                "/v2/teams/:t/projects/{}/snapshot",
                hex::encode(self.project)
            ))
            .await;
        let claims: Claims = a
            .client
            .get(&format!(
                "/v2/teams/:t/projects/{}/claims",
                hex::encode(self.project)
            ))
            .await
            .ok();
        // The lease, as the machine reads it (a person's device does not); without the server's clock.
        let lease: LeaseAnswer = self
            .machine
            .client
            .get(&format!("/v2/teams/:t/leases/{LEASE}"))
            .await
            .ok();
        let usage: Usage = a.client.get("/v2/teams/:t/files/usage").await.ok();
        let tried = a
            .client
            .status(
                Method::GET,
                &format!("/v2/teams/:t/pair/{}/try", self.slot),
                None,
            )
            .await
            .0;
        let code: Answer<CodeCard> = a
            .client
            .get(&format!("/v2/codes/{}", hex::encode(self.lookup)))
            .await;
        let code = said(code);
        let requests: WaitingRequests = a.client.get("/v2/teams/:t/requests").await.ok();
        let requests: Vec<_> = requests
            .requests
            .iter()
            .map(|r| hex::encode(&r.id))
            .collect();
        let tokens: Enrollments = a.client.get("/v2/teams/:t/devices/enrollments").await.ok();
        let tokens: Vec<_> = tokens
            .enrollments
            .iter()
            .map(|e| hex::encode(&e.token_hash))
            .collect();
        format!(
            "devices {devices:?}\nteam {:?}\nproject {:?}\nsnapshot {:?}\nclaims {:?}\nlease {:?}\nusage {}\n\
             file {:?}\nproject file {:?}\nslot {tried}\ncode {code}\nrequests {requests:?}\n\
             tokens {tokens:?}",
            team.entries.iter().map(|e| e.seq).collect::<Vec<_>>(),
            project.entries.iter().map(|e| e.seq).collect::<Vec<_>>(),
            said(snapshot),
            claims.claims,
            lease.lease,
            usage.used,
            a.get_file(&self.file).await,
            a.file_in(Method::GET, &self.project, &self.project_file, None)
                .await,
        )
    }
}

/// An answer, as text: what it holds, or its refusal.
fn said<T: std::fmt::Debug>(answer: Answer<T>) -> String {
    match answer {
        Answer::Ok(t) => format!("{t:?}"),
        Answer::No(status, p) => format!("{status} {}", p.error),
    }
}

fn refused(s: &TestServer) -> u64 {
    s.server
        .app()
        .metrics
        .refused_access
        .load(Ordering::Relaxed)
}

/// §8.2: every route of a team, by each device of B (administrator, member, machine), on A's ids and on B's ids under
/// A: 404, refused by the membership, and A as it was.
async fn every_route_of_a_team_answers_404_to_another_team(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let before = a.seen().await;
    let routes = routes_of_the_router();
    let mut tried = 0;
    for (method, path) in &routes {
        let line = TABLE
            .iter()
            .find(|(m, p, _)| m == method && p == path)
            .unwrap_or_else(|| panic!("{method} {path} has no line in the isolation table"))
            .2;
        if line != Line::Team {
            continue;
        }
        let method: Method = method.parse().unwrap();
        for who in [&other.admin, &other.member, &other.machine] {
            for ids in [&a, &other] {
                let path = ids.fill(path, &a.admin.team);
                let body = matches!(method, Method::POST | Method::PUT).then(|| vec![0xa0]);
                let counted = refused(&s);
                let (status, said) = who.client.status(method.clone(), &path, body).await;
                assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
                let problem: Problem = ciborium::from_reader(&said[..]).unwrap();
                assert_eq!(problem.error, "not_found", "{method} {path}");
                assert_eq!(
                    refused(&s),
                    counted + 1,
                    "{method} {path}: refused by the membership, before anything else"
                );
                tried += 1;
            }
        }
    }
    assert!(tried >= 41 * 6, "{tried} tries");
    assert_eq!(a.seen().await, before, "nothing of A moved");
    // The same 404 as a team that does not exist: nothing says A is there.
    let made_up = hex::encode(random::<16>());
    let (status, said) = other
        .admin
        .client
        .status(Method::GET, &format!("/v2/teams/{made_up}/devices"), None)
        .await;
    let (a_status, a_said) = other
        .admin
        .client
        .status(
            Method::GET,
            &format!("/v2/teams/{}/devices", a.admin.team_hex()),
            None,
        )
        .await;
    assert_eq!((status, said), (a_status, a_said));
    s.finish().await;
}

/// MT-4: a team made by each device of B, then erased, then left by B's member: A as it was, and the team made opens to
/// no device of A.
async fn a_team_made_by_b_touches_nothing_of_a(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let before = a.seen().await;
    let make = |who: &Device| {
        let client = who.client.clone();
        async move {
            client
                .post::<_, EnrollResponse>("/v2/teams", &CreateTeamRequest::default())
                .await
        }
    };
    // The policy of a new server: no account of a team makes one.
    let (status, p) = make(&other.admin).await.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "not_allowed")
    );
    let mut policy: escouade_team_server::server::wire::PolicyWire =
        owner.client.get("/v2/server/policy").await.ok();
    policy.creators = escouade_team_server::db::Creators::Anyone;
    let _: escouade_team_server::server::wire::PolicyWire =
        owner.client.put("/v2/server/policy", &policy).await.ok();
    for who in [&other.admin, &other.member] {
        let made = make(who).await.ok();
        for outside in [&a.admin, &a.member, &a.machine] {
            let (status, _) = outside
                .on(&made.team)
                .client
                .status(Method::DELETE, "/v2/teams/:t", None)
                .await;
            assert_eq!(status, StatusCode::NOT_FOUND);
        }
        let (status, _) = who
            .on(&made.team)
            .client
            .status(Method::DELETE, "/v2/teams/:t", None)
            .await;
        assert_eq!(status, StatusCode::NO_CONTENT);
    }
    let (status, _) = other
        .member
        .client
        .status(Method::DELETE, "/v2/teams/:t/members/me", None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(a.seen().await, before, "nothing of A moved");
    s.finish().await;
}

/// §8.2: A's file asked under B (its id, B's team in the path) is not found: an id never crosses from a team to
/// another.
async fn a_file_of_a_asked_under_b_is_not_found(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    for who in [&other.admin, &other.member] {
        assert_eq!(who.get_file(&a.file).await.0, StatusCode::NOT_FOUND);
        assert_eq!(
            who.file_in(Method::GET, &other.project, &a.project_file, None)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
        assert_eq!(
            who.file_in(Method::GET, &a.project, &a.project_file, None)
                .await
                .0,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        other.admin.delete_file(&a.file).await,
        StatusCode::NOT_FOUND
    );
    // A's stream of a project, read under B: B's own (empty), never A's.
    let page = other.admin.read_project(&a.project, 0).await;
    assert!(page.entries.is_empty());
    // A keeps them.
    assert_eq!(
        a.admin.get_file(&a.file).await,
        (StatusCode::OK, vec![2; 10])
    );
    s.finish().await;
}

/// §8.2: the live connection of B's devices, subscribed to B, receives no frame of a write in A; it receives B's, which
/// say their team.
async fn the_live_connection_of_b_hears_nothing_of_a(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let mut admin_live = other.admin.live(&s).await;
    let mut member_live = other.member.live(&s).await;
    let mut a_live = a.member.live(&s).await;
    a.admin.message(b"of A").await;
    a.admin.append_project(&a.project, b"of A too").await.ok();
    let ticket = random::<16>();
    let claimed: Answer<ClaimAnswer> = a
        .admin
        .client
        .post(
            &format!(
                "/v2/teams/:t/projects/{}/claims/{}",
                hex::encode(a.project),
                hex::encode(ticket)
            ),
            &ClaimRequest { expected: None },
        )
        .await;
    claimed.ok();
    // A's member hears them, with A's team.
    for _ in 0..3 {
        assert_eq!(a_live.frame().await.team, a.admin.team);
    }
    assert!(admin_live.next(Duration::from_millis(400)).await.is_none());
    assert!(member_live.next(Duration::from_millis(100)).await.is_none());
    // B's write: B's devices hear it, with B's team; A's do not.
    other.member.message(b"of B").await;
    let f = admin_live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("team", &other.admin.team));
    assert!(a_live.next(Duration::from_millis(300)).await.is_none());
    s.finish().await;
}

/// §8.2: `GET /v2/me` tells the account's devices and its own teams, with its role in each; never another's.
async fn me_lists_the_teams_of_its_account_only(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let me: Me = other.admin.client.get("/v2/me").await.ok();
    assert_eq!(me.device, other.admin.id);
    assert_eq!(me.account, other.admin.account);
    assert_eq!(me.devices.len(), 1);
    let teams: Vec<_> = me.teams.iter().map(|t| (t.team.clone(), t.role)).collect();
    assert_eq!(teams, [(other.admin.team.clone(), Role::Admin)]);
    let me: Me = other.machine.client.get("/v2/me").await.ok();
    let teams: Vec<_> = me.teams.iter().map(|t| (t.team.clone(), t.role)).collect();
    assert_eq!(teams, [(other.admin.team.clone(), Role::Service)]);
    // A device in both: both, and nothing else.
    let token = a.admin.enrollment_token().await;
    other.member.join(&token).await.ok();
    let me: Me = other.member.client.get("/v2/me").await.ok();
    let mut teams: Vec<_> = me.teams.iter().map(|t| (t.team.clone(), t.role)).collect();
    teams.sort_by(|x, y| x.0.cmp(&y.0));
    let mut expected = vec![
        (a.admin.team.clone(), Role::Member),
        (other.admin.team.clone(), Role::Member),
    ];
    expected.sort_by(|x, y| x.0.cmp(&y.0));
    assert_eq!(teams, expected);
    // Without a session: nothing.
    assert_eq!(
        s.client().status(Method::GET, "/v2/me", None).await.0,
        StatusCode::UNAUTHORIZED
    );
    s.finish().await;
}

/// MT-8: every route of an account, by each device of B, on A's slot of its account, A's devices and A's teams: 404
/// (a machine of B, 403 before anything: it adds no device), and nothing of A moves: its slot still waits for its
/// try, its devices are served, its teams have the same members.
async fn the_account_routes_of_b_touch_nothing_of_a(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let opened: PairOpened = a
        .admin
        .client
        .post(
            "/v2/accounts/devices/pair",
            &PairOpen {
                message: vec![1; 33],
            },
        )
        .await
        .ok();
    let slot = opened.slot;
    // A device of A's that waits for its admission.
    let grant: [u8; 32] = random();
    let waits = s
        .server
        .app()
        .store
        .add_account_device(
            a.admin.account.as_slice().try_into().unwrap(),
            random(),
            vec![a.admin.team.as_slice().try_into().unwrap()],
            Waiting {
                until: now() + 600,
                grant,
                by: a.admin.id.as_slice().try_into().unwrap(),
            },
            now(),
            s.server.app().quotas(),
        )
        .await
        .unwrap();
    let before = a.seen().await;
    let routes = routes_of_the_router();
    let mut tried = 0;
    for (method, path) in &routes {
        if !path.starts_with("/v2/accounts/") || path == "/v2/accounts/devices" {
            continue;
        }
        let method: Method = method.parse().unwrap();
        for who in [&other.admin, &other.member] {
            for device in [&a.admin, &a.member] {
                let path = path
                    .replace("{slot}", &slot)
                    .replace("{grant}", &hex::encode(grant))
                    .replace("{device}", &device.id_hex());
                let body = (method == Method::POST).then(|| {
                    if path.ends_with("/answer") {
                        // B's slot would be its own: A's teams, named under A's slot.
                        cbor::encode(&AccountPairAnswer {
                            sealed: vec![1; 8],
                            token_hash: vec![0; 32],
                            teams: vec![serde_bytes::ByteBuf::from(a.admin.team.clone())],
                            admits: true,
                        })
                    } else {
                        cbor::encode(&PairOpen {
                            message: vec![1; 33],
                        })
                    }
                });
                let r = who
                    .client
                    .request(method.clone(), &path)
                    .header("content-type", "application/cbor");
                let r = match body {
                    Some(b) => r.body(b),
                    None => r,
                };
                let status = r.send().await.unwrap().status();
                if path == "/v2/accounts/devices/pair" {
                    // B opens its own slot: nothing of A.
                    assert_eq!(status, StatusCode::OK, "{method} {path}");
                } else if path.contains("/entries/") && path.ends_with("/revoke") {
                    // None of B's: nothing to give up, and nothing told (A's still waits, below).
                    assert_eq!(status, StatusCode::OK, "{method} {path}");
                } else {
                    assert_eq!(status, StatusCode::NOT_FOUND, "{method} {path}");
                }
                tried += 1;
            }
        }
        // A machine of B: refused before anything.
        if path == "/v2/accounts/devices/pair" {
            let (status, _) = other
                .machine
                .client
                .status(
                    method.clone(),
                    path,
                    Some(cbor::encode(&PairOpen {
                        message: vec![1; 33],
                    })),
                )
                .await;
            assert!(status.is_client_error(), "{status}");
        }
    }
    assert!(tried >= 5 * 4, "{tried} tries");
    // A's slot waits still, for A's device alone.
    assert_eq!(
        a.admin
            .client
            .status(
                Method::GET,
                &format!("/v2/accounts/devices/pair/{slot}/try"),
                None
            )
            .await
            .0,
        StatusCode::NO_CONTENT
    );
    for d in [&a.admin, &a.member] {
        let me: Me = d.client.get("/v2/me").await.ok();
        assert!(me.devices.iter().all(|x| !x.revoked));
    }
    let me: Me = a.admin.client.get("/v2/me").await.ok();
    assert!(me.devices.iter().any(|d| d.id == waits.id && d.pending));
    assert_eq!(a.seen().await, before, "nothing of A moved");
    s.finish().await;
}

/// ESC-909: a device added to an account, its words not compared yet, is refused by **every route that takes a
/// session**, its own team's and the server's included though its account owns the server: but its own `me`, and its
/// request to enter. The routes are read in the router: one added later is refused too, or is named here.
async fn a_device_that_waits_for_its_admission_has_no_right_on_any_route(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let a = Team::filled(&s).await;
    // The server's owner, an administrator of A's team.
    let token = a.admin.enrollment_token().await;
    let mut owner = owner;
    owner.join(&token).await.ok();
    owner.set_team(&a.admin.team);
    role(&a.admin, &owner, Role::Admin).await;
    let key = ed25519_dalek::SigningKey::from_bytes(&random::<32>());
    let grant: [u8; 32] = random();
    let made = s
        .server
        .app()
        .store
        .add_account_device(
            owner.account.as_slice().try_into().unwrap(),
            key.verifying_key().to_bytes(),
            vec![a.admin.team.as_slice().try_into().unwrap()],
            Waiting {
                until: now() + 600,
                grant,
                by: owner.id.as_slice().try_into().unwrap(),
            },
            now(),
            s.server.app().quotas(),
        )
        .await
        .unwrap();
    let mut new = Device {
        key,
        id: made.id.to_vec(),
        team: a.admin.team.clone(),
        account: owner.account.clone(),
        client: s.client(),
    };
    new.sign_in().await.unwrap();
    new.set_team(&a.admin.team);
    let open = [("GET", "/v2/me"), ("POST", "/v2/teams/{team}/stream")];
    let before = a.seen().await;
    let mut tried = 0;
    for (method, path, line) in TABLE {
        if *line == Line::Open || open.contains(&(*method, *path)) {
            continue;
        }
        let filled = a
            .fill(path, &a.admin.team)
            .replace("{grant}", &hex::encode(grant));
        let body = (*method != "GET").then(|| vec![0xa0]);
        let (status, said) = new
            .client
            .status(method.parse().unwrap(), &filled, body)
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        let problem: Problem = ciborium::from_reader(&said[..]).unwrap();
        assert_eq!(problem.error, "pending", "{method} {path}");
        tried += 1;
    }
    assert!(tried > 60, "{tried} tries");
    // With its session, the routes that take one or none: refused too.
    for path in ["/v2/teams", "/v2/enroll"] {
        let (status, _) = new
            .client
            .status(Method::POST, path, Some(vec![0xa0]))
            .await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path}");
    }
    assert_eq!(a.seen().await, before, "nothing moved");
    // Its `me` tells it nothing of the account's other devices.
    let me: Me = new.client.get("/v2/me").await.ok();
    assert!(me.devices.iter().all(|d| d.id == new.id && d.pending));
    // Its request to enter goes; a commit does not.
    new.message(b"a request to enter").await;
    let commit = new.commit_own(1, b"a commit").await;
    assert_eq!(commit.refused().0, StatusCode::FORBIDDEN);
    // Admitted: what its account may, it may.
    let admit = format!("/v2/accounts/devices/entries/{}/admit", hex::encode(grant));
    assert_eq!(
        owner.client.status(Method::POST, &admit, None).await.0,
        StatusCode::NO_CONTENT
    );
    assert_eq!(
        new.client
            .status(Method::GET, "/v2/server/policy", None)
            .await
            .0,
        StatusCode::OK
    );
    let devices: Devices = a.admin.client.get("/v2/teams/:t/devices").await.ok();
    let it = devices.devices.iter().find(|d| d.id == new.id).unwrap();
    assert_eq!(
        it.role,
        Role::Admin,
        "the role of the device that admits it"
    );
    s.finish().await;
}

/// §8.2: the quota is the team's: B full, A writes still.
async fn a_full_quota_in_b_leaves_a_writing(b: Backend) {
    let s = TestServer::start_with(&b, |c| c.limits.team_quota = 64 << 10).await;
    let a = s.new_team().await;
    let other = s.new_team().await;
    assert_eq!(
        other.put_file(&random(), vec![1; 60 << 10]).await,
        StatusCode::CREATED
    );
    assert_eq!(
        other.put_file(&random(), vec![1; 8 << 10]).await,
        StatusCode::INSUFFICIENT_STORAGE
    );
    let (status, said) = other
        .client
        .status(Method::POST, "/v2/teams/:t/stream", Some(vec![0xa0]))
        .await;
    assert!(
        status.is_client_error() || status == StatusCode::INSUFFICIENT_STORAGE,
        "{status}"
    );
    let _ = said;
    // A: its own quota, whole.
    assert_eq!(
        a.put_file(&random(), vec![1; 60 << 10]).await,
        StatusCode::CREATED
    );
    assert_eq!(a.message(b"still").await, 1);
    let used: Usage = a.client.get("/v2/teams/:t/files/usage").await.ok();
    assert!(
        used.used >= 60 << 10 && used.used < 64 << 10,
        "{}",
        used.used
    );
    s.finish().await;
}

/// §8.2: a device taken out of A, member of B: A answers it 404, B serves it; its live connection receives `left` for
/// A, and B's frames still.
async fn a_device_taken_out_of_a_is_still_served_in_b(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = s.new_team().await;
    let other = s.new_team().await;
    let both = s.add_device(&a).await;
    let token = other.enrollment_token().await;
    let joined = both.join(&token).await.ok();
    assert_eq!(
        (joined.device.clone(), joined.team.clone()),
        (both.id.clone(), other.team.clone())
    );
    let in_b = both.on(&other.team);
    let mut live = both.live(&s).await;
    assert_eq!(a.revoke(&both).await, StatusCode::NO_CONTENT);
    let f = live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("left", &a.team));
    for path in [
        "/v2/teams/:t/devices",
        "/v2/teams/:t/stream",
        "/v2/teams/:t/files/usage",
    ] {
        assert_eq!(
            both.client.status(Method::GET, path, None).await.0,
            StatusCode::NOT_FOUND,
            "{path} in A"
        );
        assert_eq!(
            in_b.client.status(Method::GET, path, None).await.0,
            StatusCode::OK,
            "{path} in B"
        );
    }
    assert_eq!(in_b.message(b"in B").await, 1);
    let f = live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("team", &other.team));
    a.message(b"in A").await;
    assert!(live.next(Duration::from_millis(300)).await.is_none());
    let me: Me = in_b.client.get("/v2/me").await.ok();
    let teams: Vec<_> = me.teams.iter().map(|t| t.team.clone()).collect();
    assert_eq!(teams, std::slice::from_ref(&other.team));
    s.finish().await;
}

/// A base of protocol 1 (its devices still in one team) is refused at the start, with what to do; it is left as it
/// is (protocol 2 does not migrate it).
async fn a_base_of_protocol_1_is_refused(b: Backend) {
    let dir = tempfile::tempdir().unwrap();
    let (config, schema) = common::config(&b, dir.path());
    let old = "CREATE TABLE teams (id BYTEA PRIMARY KEY, created_at BIGINT NOT NULL);
               CREATE TABLE devices (id BYTEA PRIMARY KEY, team_id BYTEA NOT NULL, public_key BYTEA NOT NULL);";
    let pg = match &b {
        Backend::Sqlite => {
            let db = rusqlite::Connection::open(dir.path().join("team.db")).unwrap();
            db.execute_batch(old).unwrap();
            None
        }
        Backend::Postgres(url) => {
            let schema = schema.clone().unwrap();
            let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls)
                .await
                .unwrap();
            tokio::spawn(connection);
            client
                .batch_execute(&format!(
                    "CREATE SCHEMA {schema}; SET search_path TO {schema}; {old}"
                ))
                .await
                .unwrap();
            Some((client, schema))
        }
    };
    let refused = escouade_team_server::Server::open(config)
        .await
        .err()
        .expect("a base of protocol 1 is refused");
    assert!(refused.to_string().contains(OLD_BASE), "{refused}");
    match pg {
        None => {
            let db = rusqlite::Connection::open(dir.path().join("team.db")).unwrap();
            let accounts: i64 = db
                .query_row(
                    "SELECT COUNT(*) FROM sqlite_master WHERE name = 'accounts'",
                    [],
                    |r| r.get(0),
                )
                .unwrap();
            assert_eq!(accounts, 0, "left as it is");
        }
        Some((client, schema)) => {
            let row = client
                .query_one(
                    "SELECT COUNT(*) FROM information_schema.tables WHERE table_schema = $1 AND table_name = 'accounts'",
                    &[&schema],
                )
                .await
                .unwrap();
            assert_eq!(row.get::<_, i64>(0), 0, "left as it is");
            client
                .batch_execute(&format!("DROP SCHEMA {schema} CASCADE"))
                .await
                .unwrap();
        }
    }
}

/// MT-2: every route of the server (its policy, its roles, its teams, the rotation of its certificate), by each device
/// of A and of B, on A's id: 403 `not_operator`, and A as it was; without a session, 401.
async fn the_server_s_routes_refuse_every_account_without_its_role(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let before = a.seen().await;
    let mut tried = 0;
    for (method, path, line) in TABLE {
        if *line != Line::Server {
            continue;
        }
        let method: Method = method.parse().unwrap();
        let path = a.fill(path, &a.admin.team);
        let body = || matches!(method, Method::POST | Method::PUT).then(|| vec![0xa0]);
        for who in [
            &a.admin,
            &a.member,
            &a.machine,
            &other.admin,
            &other.member,
            &other.machine,
        ] {
            let (status, said) = who.client.status(method.clone(), &path, body()).await;
            assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
            let problem: Problem = ciborium::from_reader(&said[..]).unwrap();
            assert_eq!(problem.error, "not_operator", "{method} {path}");
            tried += 1;
        }
        let (status, _) = s.client().status(method.clone(), &path, body()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED, "{method} {path}");
    }
    assert!(tried >= 26 * 6, "{tried} tries");
    assert_eq!(a.seen().await, before, "nothing of A moved");
    let teams = s.server.app().store.server_teams().await.unwrap();
    assert!(teams
        .iter()
        .all(|t| t.suspended_at.is_none() && t.quota.is_none()));
    s.finish().await;
}

/// MT-2: the operator lists the teams (ids, counts, sizes) and reads the policy and the roles: no byte of what a team
/// holds (its entries, its snapshot, its files), and no route of a team opens to it.
async fn an_operator_reads_no_content_of_a_team(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let a = Team::filled(&s).await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    let mut said = Vec::new();
    for path in ["/v2/server/teams", "/v2/server/policy", "/v2/server/roles"] {
        for who in [&owner, &operator] {
            let (status, bytes) = who.client.status(Method::GET, path, None).await;
            assert_eq!(status, StatusCode::OK, "{path}");
            said.extend(bytes);
        }
    }
    let teams: escouade_team_server::server::wire::Teams =
        operator.client.get("/v2/server/teams").await.ok();
    assert!(teams.teams.iter().any(|t| t.id == a.admin.team));
    for content in [
        &b"a message"[..],
        b"an operation",
        b"a snapshot",
        &[1; 10],
        &[2; 10],
        &[1; 33],
    ] {
        assert!(
            !said.windows(content.len()).any(|w| w == content),
            "{content:?} said to an operator"
        );
    }
    // Its role opens no team: A's routes answer it 404, as to any account outside A.
    for who in [&owner, &operator] {
        let on_a = who.on(&a.admin.team);
        for path in [
            "/v2/teams/:t/devices",
            "/v2/teams/:t/stream",
            "/v2/teams/:t/files/usage",
        ] {
            let (status, _) = on_a.client.status(Method::GET, path, None).await;
            assert_eq!(status, StatusCode::NOT_FOUND, "{path}");
        }
        let (status, _) = on_a
            .client
            .status(
                Method::GET,
                &format!("/v2/teams/:t/files/{}", hex::encode(a.file)),
                None,
            )
            .await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    s.finish().await;
}

/// §8.2, `GET /v2/codes/{L}`: a device of B finds A's card only by A's lookup (the code's holder); a lookup that does
/// not exist and the lookup of A's code taken away give the same 404, and B's code, set or taken away, never moves A's.
async fn a_code_lookup_says_nothing_of_a_code_of_a(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = Team::filled(&s).await;
    let other = Team::filled(&s).await;
    let before = a.seen().await;
    // B's administrator sets, replaces, takes away B's code: A's stays.
    let fresh: [u8; 16] = random();
    let kept: CodeKept = other
        .admin
        .client
        .put(
            "/v2/teams/:t/code",
            &CodePut {
                lookup: fresh.to_vec(),
                card: b"B's card".to_vec(),
                expires: None,
                role: Role::Member,
            },
        )
        .await
        .ok();
    assert!(kept.replaced);
    let (status, _) = other
        .admin
        .client
        .status(Method::DELETE, "/v2/teams/:t/code", None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(a.seen().await, before, "nothing of A moved");
    // A lookup nobody set, and B's code taken away: one same 404.
    let made_up = other
        .member
        .client
        .status(
            Method::GET,
            &format!("/v2/codes/{}", hex::encode(random::<16>())),
            None,
        )
        .await;
    let removed = other
        .member
        .client
        .status(
            Method::GET,
            &format!("/v2/codes/{}", hex::encode(fresh)),
            None,
        )
        .await;
    assert_eq!(made_up.0, StatusCode::NOT_FOUND);
    assert_eq!(made_up, removed);
    // A's lookup gives A's card, and A's team: what the holder of A's code would read.
    let card: CodeCard = other
        .member
        .client
        .get(&format!("/v2/codes/{}", hex::encode(a.lookup)))
        .await
        .ok();
    assert_eq!(card.team, a.admin.team);
    s.finish().await;
}
