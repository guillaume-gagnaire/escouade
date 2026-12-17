//! MT-10 (`docs/TEAM-MULTI.md` §13) on SQLite and on PostgreSQL: what an operator did at the console, done from
//! « Gérer le serveur »: a recovery asked, granted or refused without anyone seeing its token; the entry that blocks a
//! team, named by its administrator then removed; the audit's key; the size of a file; what is in force of the
//! deployment. Each gesture by its role, refused to the others (`isolation.rs` tries every account of a team too).

#[macro_use]
mod common;

use common::*;
use escouade_team_server::api::wire::{DroppedEntries, Usage};
use escouade_team_server::db::{entry_digest, Kind};
use escouade_team_server::operate::wire::*;
use escouade_team_server::server::wire::*;
use escouade_team_server::util::{new_token, random, token_hash};
use reqwest::{Method, StatusCode};

both!(
    a_recovery_asked_then_granted_gives_the_token_to_its_asker_alone,
    a_recovery_refused_or_of_an_unknown_team_gives_nothing,
    two_recoveries_that_wait_never_show_the_same_code,
    the_recoveries_asked_are_bounded,
    the_entry_that_blocks_a_team_goes_once_its_administrator_asked,
    an_entry_kept_stays_and_its_request_goes,
    the_audit_s_key_for_the_operators_and_a_team_s_administrator,
    the_size_of_a_file_is_the_policy_s,
    what_is_in_force_is_shown_without_a_secret,
);

async fn no_content<B: serde::Serialize>(d: &Client, path: &str, body: &B) {
    let (status, said) = d.sent(Method::POST, path, body).await;
    assert_eq!(
        status,
        StatusCode::NO_CONTENT,
        "{path}: {}",
        String::from_utf8_lossy(&said)
    );
}

async fn refused<B: serde::Serialize>(d: &Client, path: &str, body: &B) -> (StatusCode, String) {
    let (status, said) = d.sent(Method::POST, path, body).await;
    let p: Problem = ciborium::from_reader(&said[..]).expect("a problem");
    (status, p.error)
}

/// The owner, an operator, and a team with its administrator and a member.
struct Four {
    owner: Device,
    operator: Device,
    admin: Device,
    member: Device,
}

async fn four(s: &TestServer) -> Four {
    let owner = s.claim_owner().await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    let admin = s.new_team().await;
    let member = s.add_device(&admin).await;
    Four {
        owner,
        operator,
        admin,
        member,
    }
}

async fn asked(d: &Device) -> ServerAsked {
    d.client.get("/v2/server/asked").await.ok()
}

async fn state(s: &TestServer, token: &str) -> RecoveryAnswer {
    let r: RecoveryState = s
        .client()
        .post(
            "/v2/recovery/state",
            &RecoveryLook {
                token_hash: token_hash(token).to_vec(),
            },
        )
        .await
        .ok();
    r.state
}

fn ask_of(team: &[u8], token: &str) -> RecoveryAsk {
    RecoveryAsk {
        team: team.to_vec(),
        token_hash: token_hash(token).to_vec(),
    }
}

async fn a_recovery_asked_then_granted_gives_the_token_to_its_asker_alone(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    let token = new_token();
    no_content(&s.client(), "/v2/recovery", &ask_of(&f.admin.team, &token)).await;
    // Asked is not granted: the token enrols nobody.
    assert_eq!(state(&s, &token).await, RecoveryAnswer::Waiting);
    assert!(Device::enroll(&s, &token).await.is_err());
    // The owner and the operator both see it: the team and the hour, never the token.
    for who in [&f.owner, &f.operator] {
        let seen = asked(who).await;
        assert_eq!(seen.recoveries.len(), 1);
        let r = &seen.recoveries[0];
        assert_eq!(r.team, f.admin.team);
        assert_eq!(r.token_hash, token_hash(&token).to_vec());
        assert!(r.at > 1_700_000_000);
        let raw = who
            .client
            .status(Method::GET, "/v2/server/asked", None)
            .await
            .1;
        assert!(!raw.windows(token.len()).any(|w| w == token.as_bytes()));
    }
    let grant = RecoverySettle {
        token_hash: token_hash(&token).to_vec(),
        grant: true,
    };
    // Neither an administrator of the team nor a member grants it.
    for who in [&f.admin, &f.member] {
        assert_eq!(
            refused(&who.client, "/v2/server/recovery", &grant).await,
            (StatusCode::FORBIDDEN, "not_operator".into())
        );
    }
    no_content(&f.operator.client, "/v2/server/recovery", &grant).await;
    assert_eq!(state(&s, &token).await, RecoveryAnswer::Granted);
    assert!(asked(&f.owner).await.recoveries.is_empty());
    // It is answered once.
    assert_eq!(
        refused(&f.owner.client, "/v2/server/recovery", &grant).await,
        (StatusCode::NOT_FOUND, "not_found".into())
    );
    // The asker enrols with the token nobody saw, administrator of that team; once.
    let mut device = Device::enroll(&s, &token).await.expect("it enrols");
    assert_eq!(device.team, f.admin.team);
    device.sign_in().await.unwrap();
    let _: EntriesAsked = device.client.get("/v2/teams/:t/blocked").await.ok();
    assert!(Device::enroll(&s, &token).await.is_err());
    s.finish().await;
}

async fn a_recovery_refused_or_of_an_unknown_team_gives_nothing(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    let token = new_token();
    no_content(&s.client(), "/v2/recovery", &ask_of(&f.admin.team, &token)).await;
    no_content(
        &f.owner.client,
        "/v2/server/recovery",
        &RecoverySettle {
            token_hash: token_hash(&token).to_vec(),
            grant: false,
        },
    )
    .await;
    assert_eq!(state(&s, &token).await, RecoveryAnswer::Refused);
    assert!(Device::enroll(&s, &token).await.is_err());
    assert!(asked(&f.owner).await.recoveries.is_empty());
    // A team the server does not hold: the same answer, and nobody is bothered.
    let other = new_token();
    no_content(
        &s.client(),
        "/v2/recovery",
        &ask_of(&random::<16>(), &other),
    )
    .await;
    assert_eq!(state(&s, &other).await, RecoveryAnswer::Waiting);
    assert!(asked(&f.owner).await.recoveries.is_empty());
    let (status, code) = refused(
        &s.client(),
        "/v2/recovery",
        &RecoveryAsk {
            team: vec![1; 3],
            token_hash: vec![0; 32],
        },
    )
    .await;
    assert_eq!((status, code.as_str()), (StatusCode::BAD_REQUEST, "bad_id"));
    s.finish().await;
}

/// The code the operator compares is the start of the hash: who learnt it draws another token with the same one. Their
/// request is not kept, and the answer says nothing of it.
async fn two_recoveries_that_wait_never_show_the_same_code(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    let hash = |end: u8| {
        let mut h = vec![end; 32];
        h[..4].copy_from_slice(&[0x7f, 0x3a, 0x91, 0xc2]);
        h
    };
    let ask = |team: &[u8], token_hash: Vec<u8>| RecoveryAsk {
        team: team.to_vec(),
        token_hash,
    };
    let seen = |a: ServerAsked| -> Vec<Vec<u8>> {
        a.recoveries.into_iter().map(|r| r.token_hash).collect()
    };
    let (first, twin) = (hash(1), hash(2));
    let (mine, other) = (f.admin.team.clone(), s.new_team().await.team);
    no_content(&s.client(), "/v2/recovery", &ask(&mine, first.clone())).await;
    for team in [&mine, &other] {
        no_content(&s.client(), "/v2/recovery", &ask(team, twin.clone())).await;
        assert_eq!(seen(asked(&f.owner).await), std::slice::from_ref(&first));
    }
    // The first one sent again is the same request, still there.
    no_content(&s.client(), "/v2/recovery", &ask(&mine, first.clone())).await;
    assert_eq!(seen(asked(&f.owner).await), std::slice::from_ref(&first));
    // Another code waits beside it.
    let apart = vec![9; 32];
    no_content(&s.client(), "/v2/recovery", &ask(&mine, apart.clone())).await;
    assert_eq!(asked(&f.owner).await.recoveries.len(), 2);
    // The one kept aside was never asked: the operator has nothing to grant under its hash.
    let grant = RecoverySettle {
        token_hash: twin,
        grant: true,
    };
    assert_eq!(
        refused(&f.owner.client, "/v2/server/recovery", &grant)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    s.finish().await;
}

async fn the_recoveries_asked_are_bounded(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    for _ in 0..12 {
        let ask = ask_of(&f.admin.team, &new_token());
        no_content(&s.client(), "/v2/recovery", &ask).await;
    }
    let n = asked(&f.owner).await.recoveries.len();
    assert!((1..=5).contains(&n), "{n}");
    s.finish().await;
}

async fn the_entry_that_blocks_a_team_goes_once_its_administrator_asked(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    assert_eq!(f.admin.commit(0, b"epoch 0 -> 1").await.ok().seq, 1);
    // The member takes the next epoch with bytes no device reads.
    assert_eq!(f.member.commit_own(1, b"garbage").await.ok().seq, 2);
    let entry = f.admin.read_team(1).await.entries.remove(0);
    let digest = entry_digest(&entry).to_vec();
    let report = EntryReport {
        project: None,
        seq: 2,
        digest: digest.clone(),
    };
    let remove = EntrySettle {
        team: f.admin.team.clone(),
        project: None,
        seq: 2,
        digest: digest.clone(),
        remove: true,
    };
    // Nothing a team did not ask for is removed from the app.
    assert_eq!(
        refused(&f.owner.client, "/v2/server/drop-entry", &remove).await,
        (StatusCode::NOT_FOUND, "not_found".into())
    );
    // A member asks nothing; another digest is not this entry.
    assert_eq!(
        refused(&f.member.client, "/v2/teams/:t/blocked", &report)
            .await
            .0,
        StatusCode::FORBIDDEN
    );
    let mut other = EntryReport {
        digest: vec![9; 32],
        ..report
    };
    assert_eq!(
        refused(&f.admin.client, "/v2/teams/:t/blocked", &other)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    other.digest = digest.clone();
    no_content(&f.admin.client, "/v2/teams/:t/blocked", &other).await;
    // Asked twice, it waits once.
    no_content(&f.admin.client, "/v2/teams/:t/blocked", &other).await;
    let mine: EntriesAsked = f.admin.client.get("/v2/teams/:t/blocked").await.ok();
    assert_eq!(mine.entries.len(), 1);
    // The operator sees the team, the stream, the number, the digest, the device and the date; never the bytes.
    let seen = asked(&f.operator).await;
    assert_eq!(seen.entries.len(), 1);
    let e = &seen.entries[0];
    assert_eq!(e.team, f.admin.team);
    assert_eq!((e.project.clone(), e.seq, e.kind), (None, 2, Kind::Commit));
    assert_eq!((e.epoch, e.size), (Some(1), 7));
    assert_eq!((&e.digest, &e.device), (&digest, &f.member.id));
    assert_eq!(e.asked_by, f.admin.id);
    let raw = f
        .operator
        .client
        .status(Method::GET, "/v2/server/asked", None)
        .await
        .1;
    assert!(!raw.windows(7).any(|w| w == b"garbage"));
    // Neither the administrator who asked nor the member removes it; a digest that is not the one shown neither.
    for who in [&f.admin, &f.member] {
        assert_eq!(
            refused(&who.client, "/v2/server/drop-entry", &remove).await,
            (StatusCode::FORBIDDEN, "not_operator".into())
        );
    }
    let wrong = EntrySettle {
        digest: vec![9; 32],
        ..remove
    };
    assert_eq!(
        refused(&f.operator.client, "/v2/server/drop-entry", &wrong)
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    let remove = EntrySettle { digest, ..wrong };
    no_content(&f.operator.client, "/v2/server/drop-entry", &remove).await;
    assert!(asked(&f.owner).await.entries.is_empty());
    // The team writes again, and its devices are told what went.
    assert_eq!(f.admin.commit(1, b"epoch 1 -> 2").await.ok().seq, 3);
    let told: DroppedEntries = f.admin.client.get("/v2/teams/:t/dropped").await.ok();
    assert_eq!(told.dropped.len(), 1);
    assert_eq!(told.dropped[0].seq, 2);
    // The audit of the base names the account that did it.
    let team: [u8; 16] = f.admin.team.clone().try_into().unwrap();
    let kept = s.server.app().store.dropped(team).await.unwrap();
    assert_eq!(
        kept[0].operator,
        format!("account {}", hex::encode(&f.operator.account))
    );
    s.finish().await;
}

async fn an_entry_kept_stays_and_its_request_goes(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    let project: [u8; 16] = random();
    f.admin.append_project(&project, b"an operation").await.ok();
    let entry = f.admin.read_project(&project, 0).await.entries.remove(0);
    let digest = entry_digest(&entry).to_vec();
    no_content(
        &f.admin.client,
        "/v2/teams/:t/blocked",
        &EntryReport {
            project: Some(project.to_vec()),
            seq: 1,
            digest: digest.clone(),
        },
    )
    .await;
    let settle = |remove| EntrySettle {
        team: f.admin.team.clone(),
        project: Some(project.to_vec()),
        seq: 1,
        digest: digest.clone(),
        remove,
    };
    no_content(&f.operator.client, "/v2/server/drop-entry", &settle(false)).await;
    assert_eq!(f.admin.read_project(&project, 0).await.entries.len(), 1);
    assert!(asked(&f.operator).await.entries.is_empty());
    // Kept, it is no longer asked: removing it needs the administrator again.
    assert_eq!(
        refused(&f.operator.client, "/v2/server/drop-entry", &settle(true))
            .await
            .0,
        StatusCode::NOT_FOUND
    );
    s.finish().await;
}

async fn the_audit_s_key_for_the_operators_and_a_team_s_administrator(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    let k: ServerAuditKey = f.operator.client.get("/v2/server/audit-key").await.ok();
    assert!(k.public_key.starts_with("ed25519:"), "{}", k.public_key);
    assert!(k.keys.contains(&k.emitter));
    let same: ServerAuditKey = f.owner.client.get("/v2/server/audit-key").await.ok();
    assert_eq!(same.public_key, k.public_key);
    let same: ServerAuditKey = f.admin.client.get("/v2/teams/:t/audit-key").await.ok();
    assert_eq!((same.emitter, same.public_key), (k.emitter, k.public_key));
    // The private half never leaves.
    let secret = std::fs::read(s.dir.path().join("audit-key")).unwrap();
    for (who, path) in [
        (&f.owner, "/v2/server/audit-key"),
        (&f.admin, "/v2/teams/:t/audit-key"),
    ] {
        let raw = who.client.status(Method::GET, path, None).await.1;
        let line = secret.trim_ascii();
        assert!(!raw.windows(line.len()).any(|w| w == line));
    }
    // A member reads it under neither road; an operator of no team not under the team's.
    for (who, path, want) in [
        (&f.member, "/v2/teams/:t/audit-key", StatusCode::FORBIDDEN),
        (&f.admin, "/v2/server/audit-key", StatusCode::FORBIDDEN),
    ] {
        assert_eq!(
            who.client.status(Method::GET, path, None).await.0,
            want,
            "{path}"
        );
    }
    let path = format!("/v2/teams/{}/audit-key", f.admin.team_hex());
    assert_eq!(
        f.operator.client.status(Method::GET, &path, None).await.0,
        StatusCode::NOT_FOUND
    );
    s.finish().await;
}

async fn the_size_of_a_file_is_the_policy_s(b: Backend) {
    let s = TestServer::start(&b).await;
    let f = four(&s).await;
    let mut p: PolicyWire = f.operator.client.get("/v2/server/policy").await.ok();
    let before = p.max_file.expect("the size in force is said");
    let u: Usage = f.admin.client.get("/v2/teams/:t/files/usage").await.ok();
    assert_eq!(u.max_file, before);
    assert_eq!(
        f.admin.put_file(&random(), vec![1; (1 << 20) + 10]).await,
        StatusCode::CREATED
    );
    p.max_file = Some(1 << 20);
    let after: PolicyWire = f.operator.client.put("/v2/server/policy", &p).await.ok();
    assert_eq!(after.max_file, Some(1 << 20));
    let u: Usage = f.admin.client.get("/v2/teams/:t/files/usage").await.ok();
    assert_eq!(u.max_file, 1 << 20);
    // Refused on its length, before its body is read: the connection may close while the client still writes, and the
    // answer is then lost. Sent again until it is read.
    let mut said = None;
    for _ in 0..20 {
        let path = format!("/v2/teams/:t/files/{}", hex::encode(random::<16>()));
        let sent = f.admin.client.request(Method::PUT, &path);
        if let Ok(r) = sent.body(vec![1; (1 << 20) + 10]).send().await {
            said = Some(r.status());
            break;
        }
    }
    assert_eq!(said, Some(StatusCode::PAYLOAD_TOO_LARGE));
    for out in [10u64, 1 << 30] {
        p.max_file = Some(out);
        let r: Answer<PolicyWire> = f.operator.client.put("/v2/server/policy", &p).await;
        assert_eq!(r.refused().1.error, "bad_size", "{out}");
    }
    s.finish().await;
}

async fn what_is_in_force_is_shown_without_a_secret(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.deployment.listen = Some("0.0.0.0:8443".into());
        c.deployment.behind_proxy = true;
    })
    .await;
    let f = four(&s).await;
    let c: ServerConfigInfo = f.operator.client.get("/v2/server/config").await.ok();
    assert_eq!(c.version, env!("CARGO_PKG_VERSION"));
    assert_eq!(c.listen.as_deref(), Some("0.0.0.0:8443"));
    assert!(c.behind_proxy && c.certificate.is_none() && c.backup_at.is_none());
    assert_eq!(
        c.database,
        if s.schema().is_some() {
            "postgres"
        } else {
            "sqlite"
        }
    );
    assert_eq!((c.files.as_str(), c.s3), ("disk", None));
    if let Ok(url) = std::env::var("ESCOUADE_TEST_POSTGRES_URL") {
        let raw = f
            .operator
            .client
            .status(Method::GET, "/v2/server/config", None)
            .await
            .1;
        assert!(!String::from_utf8_lossy(&raw).contains(&url));
    }
    s.finish().await;
}
