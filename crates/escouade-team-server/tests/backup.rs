//! The backup of the server and its restoration (MT-10, `docs/TEAM-MULTI.md` §13, §4.5), on SQLite and on PostgreSQL:
//! the archive holds the base and the files, never the private key of the server's certificate nor the audit's; it is
//! restored on a new server that has been taken, by its owner alone, and the team goes on there with its devices.

#[macro_use]
mod common;

use std::io::Read;
use std::sync::Arc;
use std::time::Duration;

use common::*;
use escouade_cert::own;
use escouade_team_server::api::wire::*;
use escouade_team_server::backup::{wire::*, PIECE};
use escouade_team_server::db::{RequestState, Role, ServerRole};
use escouade_team_server::operate::wire::{ServerAuditKey, ServerConfigInfo};
use escouade_team_server::server::wire::*;
use escouade_team_server::tls::serving;
use escouade_team_server::util::random;
use escouade_team_server::Server;
use reqwest::{Method, StatusCode};

both!(
    a_backup_restored_on_a_new_server_gives_the_teams_back,
    a_request_that_waits_and_a_blocked_account_are_restored,
    a_backup_and_a_restoration_are_the_owner_s,
    an_archive_that_is_not_a_backup_leaves_the_server_new,
);

async fn state(d: &Device, path: &str) -> ServerTransfer {
    for _ in 0..600 {
        let s: ServerTransfer = d.client.get(path).await.ok();
        if s.step != TransferStep::Working {
            return s;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("{path} never ends")
}

/// The archive, taken by pieces as the app takes it.
async fn backup(owner: &Device) -> Vec<u8> {
    let (status, _) = owner
        .client
        .status(Method::POST, "/v2/server/backup", None)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    let done = state(owner, "/v2/server/backup").await;
    assert_eq!(done.step, TransferStep::Done, "{done:?}");
    let mut out = Vec::new();
    while (out.len() as u64) < done.size {
        let path = format!("/v2/server/backup/{}", out.len());
        let (status, piece) = owner.client.status(Method::GET, &path, None).await;
        assert_eq!(status, StatusCode::OK);
        assert!(!piece.is_empty() && piece.len() <= PIECE);
        out.extend(piece);
    }
    assert_eq!(out.len() as u64, done.size);
    let (status, _) = owner
        .client
        .status(Method::DELETE, "/v2/server/backup", None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = owner
        .client
        .status(Method::GET, "/v2/server/backup/0", None)
        .await;
    assert_eq!(status, StatusCode::NOT_FOUND, "taken, it is forgotten");
    out
}

async fn restore(owner: &Device, archive: &[u8]) -> ServerTransfer {
    let begun: ServerTransfer = owner
        .client
        .post(
            "/v2/server/restore",
            &RestoreBegin {
                size: archive.len() as u64,
            },
        )
        .await
        .ok();
    assert_eq!(begun.step, TransferStep::Receiving);
    for (i, piece) in archive.chunks(PIECE).enumerate() {
        let path = format!("/v2/server/restore/{}", i * PIECE);
        // Sent twice, as after a cut connection: the same piece takes its own place.
        for _ in 0..2 {
            let (status, said) = owner
                .client
                .status(Method::PUT, &path, Some(piece.to_vec()))
                .await;
            assert_eq!(status, StatusCode::OK, "{said:?}");
        }
    }
    let (status, _) = owner
        .client
        .status(Method::POST, "/v2/server/restore/apply", None)
        .await;
    assert_eq!(status, StatusCode::ACCEPTED);
    state(owner, "/v2/server/restore").await
}

fn entries(archive: &[u8]) -> Vec<(String, Vec<u8>)> {
    let mut tar = tar::Archive::new(archive);
    tar.entries()
        .unwrap()
        .map(|e| {
            let mut e = e.unwrap();
            let name = e.path().unwrap().to_str().unwrap().to_string();
            let mut bytes = Vec::new();
            e.read_to_end(&mut bytes).unwrap();
            (name, bytes)
        })
        .collect()
}

fn holds(haystack: &[u8], needle: &[u8]) -> bool {
    haystack.windows(needle.len()).any(|w| w == needle)
}

async fn a_backup_restored_on_a_new_server_gives_the_teams_back(b: Backend) {
    // A server with its own certificate, whose private key lies in the same data folder.
    let data = tempfile::tempdir().unwrap();
    let names = ["localhost".to_string(), "127.0.0.1".to_string()];
    let tls = serving(None, None, false, false, data.path(), &names).unwrap();
    let key = data.path().join(own::DIR).join(own::KEY_FILE);
    let pem = std::fs::read_to_string(&key).unwrap();
    let (cfg, schema) = config(&b, data.path());
    let server = Arc::new(Server::open(cfg).await.unwrap());
    server.set_tls(tls.mode, tls.own.clone());
    let s = TestServer::serve(server, data, schema, None).await;

    let owner = s.claim_owner().await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    let mut p: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    p.teams_per_account = 7;
    owner
        .client
        .put::<_, PolicyWire>("/v2/server/policy", &p)
        .await
        .ok();
    let mut admin = s.new_team().await;
    let mut member = s.add_device(&admin).await;
    admin.message(b"first").await;
    member.message(b"second").await;
    let (project, project_file, file) = (random(), random(), random());
    admin.append_project(&project, b"an operation").await.ok();
    // A file larger than a piece, and one of a project.
    let large: Vec<u8> = (0..PIECE + 12_345).map(|i| (i % 251) as u8).collect();
    assert_eq!(
        admin.put_file(&file, large.clone()).await,
        StatusCode::CREATED
    );
    admin
        .file_in(Method::PUT, &project, &project_file, Some(vec![3; 100]))
        .await;

    // The audit's key is drawn when it is first asked.
    owner
        .client
        .get::<ServerAuditKey>("/v2/server/audit-key")
        .await
        .ok();
    let archive = backup(&owner).await;
    let c: ServerConfigInfo = owner.client.get("/v2/server/config").await.ok();
    assert!(
        c.backup_at.is_some_and(|at| at > 1_700_000_000),
        "its date is kept"
    );

    // Neither the private key of the certificate nor the audit's is in it, in any form; no other file either.
    let inside = entries(&archive);
    for (name, _) in &inside {
        assert!(
            name == "escouade-team-backup.json" || name == "team.db" || name.starts_with("files/"),
            "{name}"
        );
    }
    assert_eq!(inside.len(), 4);
    let line = pem.lines().nth(1).unwrap();
    let der = {
        use base64::Engine as _;
        let body: String = pem.lines().filter(|l| !l.starts_with("-----")).collect();
        base64::engine::general_purpose::STANDARD
            .decode(body)
            .unwrap()
    };
    let audit = std::fs::read(s.dir.path().join("audit-key")).unwrap();
    assert!(!holds(&archive, line.as_bytes()) && !holds(&archive, &der));
    assert!(!holds(&archive, b"PRIVATE KEY"));
    assert!(!holds(&archive, audit.trim_ascii()));

    // A new server, taken by someone, with another certificate.
    let new = TestServer::start(&b).await;
    let new_owner = new.claim_owner().await;
    let done = restore(&new_owner, &archive).await;
    assert_eq!((done.step, done.teams), (TransferStep::Done, 1), "{done:?}");
    // The team goes on there, its devices by their own keys: the streams, the files, the next number.
    admin.reconnect(new.client());
    admin.sign_in().await.unwrap();
    member.reconnect(new.client());
    member.sign_in().await.unwrap();
    let read = admin.read_team(0).await.entries;
    assert_eq!(read.len(), 2);
    assert_eq!(&read[0].payload[..], b"first");
    assert_eq!(member.message(b"third").await, 3);
    assert_eq!(admin.read_project(&project, 0).await.entries.len(), 1);
    assert_eq!(admin.get_file(&file).await, (StatusCode::OK, large));
    assert_eq!(
        admin
            .file_in(Method::GET, &project, &project_file, None)
            .await,
        (StatusCode::OK, vec![3; 100])
    );
    // Its owner is the one who took it; the operators and the policy came.
    let roles: Roles = new_owner.client.get("/v2/server/roles").await.ok();
    let of = |role: ServerRole| -> Vec<&Vec<u8>> {
        let it = roles.roles.iter().filter(|r| r.role == role);
        it.map(|r| &r.account).collect()
    };
    assert_eq!(of(ServerRole::Owner), [&new_owner.account]);
    assert_eq!(of(ServerRole::Operator), [&operator.account]);
    let p: PolicyWire = new_owner.client.get("/v2/server/policy").await.ok();
    assert_eq!(p.teams_per_account, 7);
    // It is new no more.
    let r: Answer<ServerTransfer> = new_owner
        .client
        .post("/v2/server/restore", &RestoreBegin { size: 10 })
        .await;
    let (status, p) = r.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "not_new")
    );
    // Nothing of it stays beside.
    for s in [&s, &new] {
        let left = std::fs::read_dir(s.dir.path().join("transfer"))
            .map(|d| d.count())
            .unwrap_or(0);
        assert_eq!(left, 0);
    }
    new.finish().await;
    s.finish().await;
}

/// MT-6: the requests to enter by the code go with the backup, and so do the accounts a team blocked.
async fn a_request_that_waits_and_a_blocked_account_are_restored(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let mut admin = s.new_team().await;
    let lookup: [u8; 16] = random();
    let code = CodePut {
        lookup: lookup.to_vec(),
        card: b"a sealed card".to_vec(),
        expires: None,
        role: Role::Member,
    };
    let kept: Answer<CodeKept> = admin.client.put("/v2/teams/:t/code", &code).await;
    kept.ok();
    let request = || RequestPost {
        id: random::<16>().to_vec(),
        lookup: lookup.to_vec(),
        gen: 1,
        key_package: b"a KeyPackage".to_vec(),
        intro: b"a sealed presentation".to_vec(),
        mac: vec![7; 32],
    };
    let path = format!("/v2/teams/{}/requests", hex::encode(&admin.team));
    let (mut waiting, mut blocked) = (s.new_account().await, s.new_account().await);
    let (asked, refused) = (request(), request());
    let r: Answer<RequestKept> = waiting.client.post(&path, &asked).await;
    r.ok();
    let r: Answer<RequestKept> = blocked.client.post(&path, &refused).await;
    r.ok();
    let mut body = Vec::new();
    let block = RequestRefuse {
        block: true,
        mac_failed: false,
    };
    ciborium::into_writer(&block, &mut body).unwrap();
    let refuse = format!("/v2/teams/:t/requests/{}/refuse", hex::encode(&refused.id));
    let sent = admin
        .client
        .request(Method::POST, &refuse)
        .header("content-type", "application/cbor")
        .body(body)
        .send()
        .await
        .unwrap();
    assert_eq!(sent.status(), StatusCode::NO_CONTENT);
    let before: Usage = admin.client.get("/v2/teams/:t/files/usage").await.ok();

    let archive = backup(&owner).await;
    let new = TestServer::start(&b).await;
    let new_owner = new.claim_owner().await;
    let done = restore(&new_owner, &archive).await;
    assert_eq!((done.step, done.teams), (TransferStep::Done, 1), "{done:?}");
    for d in [&mut admin, &mut waiting, &mut blocked] {
        d.reconnect(new.client());
        d.sign_in().await.unwrap();
    }

    // The blocked account is still blocked, and knows its answer; its request does not wait.
    let r: Answer<RequestKept> = blocked.client.post(&path, &request()).await;
    let (status, p) = r.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "blocked")
    );
    let me: Me = blocked.client.get("/v2/me").await.ok();
    assert_eq!(me.requests.len(), 1);
    assert_eq!(me.requests[0].state, RequestState::Refused);
    // The other waits as it did, whole; its bytes still count; the administrator lets it in there.
    let list: WaitingRequests = admin.client.get("/v2/teams/:t/requests").await.ok();
    assert_eq!(list.requests.len(), 1);
    let r = &list.requests[0];
    assert_eq!((&r.id, r.gen), (&asked.id, 1));
    assert_eq!(
        (&r.key_package, &r.intro, &r.mac),
        (&asked.key_package, &asked.intro, &asked.mac)
    );
    let after: Usage = admin.client.get("/v2/teams/:t/files/usage").await.ok();
    assert_eq!(after.used, before.used);
    // Restarted, the server does not count the code a second time (MT-9: `COUNT_CODES`).
    let new = new.restart(|_| {}).await;
    admin.reconnect(new.client());
    admin.sign_in().await.unwrap();
    let after: Usage = admin.client.get("/v2/teams/:t/files/usage").await.ok();
    assert_eq!(after.used, before.used);
    let accept = RequestAccept {
        epoch: 0,
        commit: b"a commit".to_vec(),
        welcome: b"a Welcome".to_vec(),
        role: Role::Member,
    };
    let path = format!("/v2/teams/:t/requests/{}/accept", hex::encode(&asked.id));
    let r: Answer<RequestAccepted> = admin.client.post(&path, &accept).await;
    r.ok();
    new.finish().await;
    s.finish().await;
}

async fn a_backup_and_a_restoration_are_the_owner_s(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    for (method, path, body) in [
        (Method::POST, "/v2/server/backup", None),
        (Method::GET, "/v2/server/backup", None),
        (Method::GET, "/v2/server/backup/0", None),
        (Method::DELETE, "/v2/server/backup", None),
        (Method::GET, "/v2/server/restore", None),
        (Method::PUT, "/v2/server/restore/0", Some(vec![1])),
        (Method::POST, "/v2/server/restore/apply", None),
    ] {
        let (status, said) = operator.client.status(method.clone(), path, body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path}");
        let p: Problem = ciborium::from_reader(&said[..]).unwrap();
        assert_eq!(p.error, "not_owner", "{method} {path}");
    }
    let r: Answer<ServerTransfer> = operator
        .client
        .post("/v2/server/restore", &RestoreBegin { size: 10 })
        .await;
    assert_eq!(r.refused().1.error, "not_owner");
    let none: ServerTransfer = owner.client.get("/v2/server/backup").await.ok();
    assert_eq!(none.step, TransferStep::None);
    s.finish().await;
}

async fn an_archive_that_is_not_a_backup_leaves_the_server_new(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let tar_of = |files: &[(&str, &[u8])]| {
        let mut tar = tar::Builder::new(Vec::new());
        for (name, bytes) in files {
            let mut h = tar::Header::new_gnu();
            h.set_size(bytes.len() as u64);
            h.set_cksum();
            tar.append_data(&mut h, name, *bytes).unwrap();
        }
        tar.into_inner().unwrap()
    };
    let manifest = br#"{"format":1,"version":"2.4.0","at":1}"#;
    let name = "escouade-team-backup.json";
    for (archive, code) in [
        (b"garbage, and no tar".repeat(60), "not_a_backup"),
        (tar_of(&[("tls/server.key", b"x")]), "not_a_backup"),
        (tar_of(&[(name, manifest)]), "not_a_backup"),
        (
            tar_of(&[(name, br#"{"format":9,"version":"9.0.0","at":1}"#)]),
            "newer",
        ),
        (tar_of(&[(name, manifest), ("team.db", b"no base")]), "base"),
    ] {
        let failed = restore(&owner, &archive).await;
        assert_eq!(failed.step, TransferStep::Failed);
        assert_eq!(failed.error.as_deref(), Some(code));
    }
    // A piece out of its place, or an archive cut short: refused.
    let _: ServerTransfer = owner
        .client
        .post("/v2/server/restore", &RestoreBegin { size: 10 })
        .await
        .ok();
    for (method, path, body) in [
        (Method::PUT, "/v2/server/restore/5", Some(vec![1; 2])),
        (Method::PUT, "/v2/server/restore/0", Some(vec![1; 11])),
        (Method::POST, "/v2/server/restore/apply", None),
    ] {
        let (status, _) = owner.client.status(method, path, body).await;
        assert_eq!(status, StatusCode::CONFLICT, "{path}");
    }
    // It may still restore a good one: no team came of the others.
    assert!(s
        .server
        .app()
        .store
        .server_teams()
        .await
        .unwrap()
        .is_empty());
    s.finish().await;
}
