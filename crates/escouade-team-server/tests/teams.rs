//! The teams made, erased and left from Escouade (MT-4, `docs/TEAM-MULTI.md` §6.2, §6.7, §9, §10.1), on SQLite and on
//! PostgreSQL: a team made without a token by an account the policy lets, under the ceilings, also when several are
//! made at once; erased by one of its administrators or by the server's owner or an operator, with everything the
//! server kept of it; left by an account with every device of it, its last administrator kept.

#[macro_use]
mod common;

use std::time::Duration;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::db::{Creators, Role};
use escouade_team_server::server::wire::{PolicyWire, RoleChange};
use escouade_team_server::transport::cbor;
use escouade_team_server::util::random;
use reqwest::{Method, StatusCode};

both!(
    an_allowed_account_makes_a_team_and_is_its_first_administrator,
    an_account_not_allowed_and_the_ceilings_are_refused,
    creations_at_once_never_pass_a_ceiling,
    a_new_device_makes_a_team_on_an_open_server_alone,
    an_administrator_erases_the_team_and_everything_of_it_goes,
    an_operator_erases_a_team_of_others,
    leaving_takes_out_every_device_of_the_account,
    the_last_administrator_does_not_leave,
    the_audit_says_team_created_and_team_deleted,
);

async fn make(d: &Device) -> Answer<EnrollResponse> {
    d.client
        .post("/v2/teams", &CreateTeamRequest::default())
        .await
}

/// The device's new team, made by the route: the same device, seen in it.
async fn made(d: &Device) -> Device {
    let r = make(d).await.ok();
    assert_eq!((&r.device, &r.account), (&d.id, &d.account));
    assert_eq!(r.role, Role::Admin);
    d.on(&r.team)
}

async fn refused(d: &Device) -> (StatusCode, String) {
    let (status, p) = make(d).await.refused();
    (status, p.error)
}

async fn delete(d: &Device, path: &str) -> (StatusCode, String) {
    let (status, said) = d.client.status(Method::DELETE, path, None).await;
    let error = ciborium::from_reader::<Problem, _>(&said[..])
        .map(|p| p.error)
        .unwrap_or_default();
    (status, error)
}

async fn allow(owner: &Device, account: &Device, on: bool) {
    let r = owner
        .client
        .request(Method::POST, "/v2/server/creators")
        .header("content-type", "application/cbor")
        .body(cbor::encode(&RoleChange {
            account: account.account.clone(),
            on,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
}

async fn policy(owner: &Device, change: impl FnOnce(&mut PolicyWire)) {
    let mut p: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    change(&mut p);
    let _: PolicyWire = owner.client.put("/v2/server/policy", &p).await.ok();
}

async fn devices(d: &Device) -> Devices {
    d.client.get("/v2/teams/:t/devices").await.ok()
}

async fn sees(d: &Device) -> StatusCode {
    d.client
        .status(Method::GET, "/v2/teams/:t/devices", None)
        .await
        .0
}

async fn named(admin: &Device, device: &Device, role: Role) {
    let path = format!("/v2/teams/:t/devices/{}/role", device.id_hex());
    let r = admin
        .client
        .request(Method::POST, &path)
        .header("content-type", "application/cbor")
        .body(cbor::encode(&RoleRequest { role }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
}

/// A second device of `d`'s account, in the teams of `d` (as the code of MT-8 enters it).
async fn second_device(s: &TestServer, d: &Device) -> Device {
    let mut other = s.new_account().await;
    let app = s.server.app();
    let teams = app
        .store
        .memberships(d.id.as_slice().try_into().unwrap())
        .await
        .unwrap();
    let key = ed25519_dalek::SigningKey::from_bytes(&random::<32>());
    let grant = random::<32>();
    let added = app
        .store
        .add_account_device(
            d.account.as_slice().try_into().unwrap(),
            key.verifying_key().to_bytes(),
            teams.iter().map(|m| m.team).collect(),
            escouade_team_server::db::Waiting {
                until: escouade_team_server::util::now() + 600,
                grant,
                by: d.id.as_slice().try_into().unwrap(),
            },
            escouade_team_server::util::now(),
            escouade_team_server::db::Quotas {
                team_bytes: 1 << 30,
                commit_bytes: 1 << 30,
                devices: 100,
                projects: 100,
            },
        )
        .await
        .unwrap();
    // Its six words compared (ESC-909).
    app.store
        .admit_account_device(
            d.account.as_slice().try_into().unwrap(),
            d.id.as_slice().try_into().unwrap(),
            grant,
            escouade_team_server::util::now(),
        )
        .await
        .unwrap()
        .unwrap();
    other.key = key;
    other.id = added.id.to_vec();
    other.account = d.account.clone();
    other.set_team(&d.team);
    other.sign_in().await.unwrap();
    other
}

async fn an_allowed_account_makes_a_team_and_is_its_first_administrator(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let someone = s.new_account().await;
    allow(&owner, &someone, true).await;
    // Its live connection, open before, hears its new team at once.
    let mut live = someone.live(&s).await;
    let team = made(&someone).await;
    let list = devices(&team).await;
    assert_eq!(list.devices.len(), 1);
    assert_eq!(
        (&list.devices[0].id, list.devices[0].role),
        (&someone.id, Role::Admin)
    );
    let me: Me = someone.client.get("/v2/me").await.ok();
    assert_eq!(me.teams.len(), 1);
    assert_eq!(
        (&me.teams[0].team, me.teams[0].role),
        (&team.team, Role::Admin)
    );
    team.message(b"first").await;
    assert_eq!(live.frame().await.team, team.team);
    // The owner makes one of its own: two teams, closed to each other.
    let other = made(&owner).await;
    assert_ne!(other.team, team.team);
    assert_eq!(sees(&owner.on(&team.team)).await, StatusCode::NOT_FOUND);
    s.finish().await;
}

async fn an_account_not_allowed_and_the_ceilings_are_refused(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let someone = s.new_account().await;
    let forbidden = |code: &str| (StatusCode::FORBIDDEN, code.to_string());
    assert_eq!(refused(&someone).await, forbidden("not_allowed"));
    // A member of a team is no more allowed for it.
    let member = s.add_device(&s.new_team().await).await;
    assert_eq!(refused(&member).await, forbidden("not_allowed"));

    // Allowed: three teams an account, by default; one erased makes room for another.
    allow(&owner, &someone, true).await;
    let first = made(&someone).await;
    made(&someone).await;
    made(&someone).await;
    assert_eq!(refused(&someone).await, forbidden("teams_per_account"));
    assert_eq!(
        delete(&first, "/v2/teams/:t").await.0,
        StatusCode::NO_CONTENT
    );
    made(&someone).await;
    assert_eq!(refused(&someone).await, forbidden("teams_per_account"));
    // No longer allowed: the first reason.
    allow(&owner, &someone, false).await;
    assert_eq!(refused(&someone).await, forbidden("not_allowed"));
    // The owner runs the server: not bounded by account.
    for _ in 0..4 {
        made(&owner).await;
    }

    // Open to every account, under the server's ceiling, the owner's too (8 teams are there).
    policy(&owner, |p| {
        p.creators = Creators::Anyone;
        p.max_teams = 9;
    })
    .await;
    let newcomer = s.new_account().await;
    made(&newcomer).await;
    assert_eq!(refused(&newcomer).await, forbidden("max_teams"));
    assert_eq!(refused(&owner).await, forbidden("max_teams"));

    // A machine of a team makes none, whatever the policy.
    policy(&owner, |p| p.max_teams = 0).await;
    let admin = s.new_team().await;
    let machine = s.add_device(&admin).await;
    named(&admin, &machine, Role::Service).await;
    assert_eq!(refused(&machine).await, forbidden("forbidden"));
    s.finish().await;
}

async fn creations_at_once_never_pass_a_ceiling(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    policy(&owner, |p| {
        p.creators = Creators::Anyone;
        p.max_teams = 5;
    })
    .await;
    let one = s.new_account().await;
    let at_once = futures_util::future::join_all((0..8).map(|_| make(&one))).await;
    let got = at_once
        .into_iter()
        .filter(|a| matches!(a, Answer::Ok(_)))
        .count();
    assert_eq!(got, 3, "three teams an account");
    let mut others = Vec::new();
    for _ in 0..6 {
        others.push(s.new_account().await);
    }
    let at_once = futures_util::future::join_all(others.iter().map(make)).await;
    let got = at_once
        .into_iter()
        .filter(|a| matches!(a, Answer::Ok(_)))
        .count();
    assert_eq!(got, 2, "five teams in all");
    s.finish().await;
}

/// M2-A: an account is born of the gesture that needs it. On a server open to every account, a device it does not know
/// makes its team and its account at once; on a closed one, neither.
async fn a_new_device_makes_a_team_on_an_open_server_alone(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let key = ed25519_dalek::SigningKey::from_bytes(&random::<32>());
    let ask = CreateTeamRequest {
        public_key: Some(key.verifying_key().to_bytes().to_vec()),
    };
    let accounts = || async { s.server.app().store.counts().await.unwrap().accounts };
    let before = accounts().await;
    let (status, p) = s
        .client()
        .post::<_, EnrollResponse>("/v2/teams", &ask)
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::FORBIDDEN, "not_allowed")
    );
    assert_eq!(accounts().await, before, "no account without its team");
    // Neither a session nor a key: 401.
    let (status, _) = s
        .client()
        .post::<_, EnrollResponse>("/v2/teams", &CreateTeamRequest::default())
        .await
        .refused();
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    policy(&owner, |p| p.creators = Creators::Anyone).await;
    let r: EnrollResponse = s.client().post("/v2/teams", &ask).await.ok();
    let mut device = Device {
        key,
        id: r.device,
        team: Vec::new(),
        account: r.account,
        client: s.client(),
    };
    device.set_team(&r.team);
    device.sign_in().await.unwrap();
    assert_eq!(devices(&device).await.devices.len(), 1);
    // The same key again, without a session: it signs in instead.
    let (status, p) = s
        .client()
        .post::<_, EnrollResponse>("/v2/teams", &ask)
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::CONFLICT, "key_taken")
    );
    s.finish().await;
}

/// The rows the base keeps of `team`, in every table with a team in it: read in the base's own catalogue, so that a
/// table added later and forgotten by the erasure is seen.
async fn rows_of(s: &TestServer, b: &Backend, team: &[u8]) -> Vec<(String, i64)> {
    let mut out = Vec::new();
    match b {
        Backend::Sqlite => {
            let db = rusqlite::Connection::open(s.dir.path().join("team.db")).unwrap();
            let tables: Vec<String> = db
                .prepare(
                    "SELECT m.name FROM sqlite_master m, pragma_table_info(m.name) c
                     WHERE m.type = 'table' AND c.name = 'team_id' ORDER BY m.name",
                )
                .unwrap()
                .query_map([], |r| r.get(0))
                .unwrap()
                .collect::<Result<_, _>>()
                .unwrap();
            for t in tables {
                let n = db
                    .query_row(
                        &format!("SELECT COUNT(*) FROM {t} WHERE team_id = ?1"),
                        [team],
                        |r| r.get(0),
                    )
                    .unwrap();
                out.push((t, n));
            }
        }
        Backend::Postgres(url) => {
            let (client, connection) = tokio_postgres::connect(url, tokio_postgres::NoTls)
                .await
                .unwrap();
            tokio::spawn(connection);
            let schema = s.schema().unwrap();
            let tables = client
                .query(
                    "SELECT c.table_name::text FROM information_schema.columns c
                     JOIN information_schema.tables t USING (table_schema, table_name)
                     WHERE c.table_schema = $1 AND c.column_name = 'team_id' AND t.table_type = 'BASE TABLE'
                     ORDER BY 1",
                    &[&schema],
                )
                .await
                .unwrap();
            for t in tables {
                let t: String = t.get(0);
                let n = client
                    .query_one(
                        &format!("SELECT COUNT(*) FROM {schema}.{t} WHERE team_id = $1"),
                        &[&team],
                    )
                    .await
                    .unwrap()
                    .get(0);
                out.push((t, n));
            }
        }
    }
    out
}

fn files_under(dir: &std::path::Path, name: &str) -> usize {
    let Ok(read) = std::fs::read_dir(dir) else {
        return 0;
    };
    read.flatten()
        .map(|e| {
            let p = e.path();
            if p.is_dir() {
                files_under(&p, name)
            } else {
                usize::from(p.to_string_lossy().contains(name))
            }
        })
        .sum()
}

async fn an_administrator_erases_the_team_and_everything_of_it_goes(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let mut admin = s.new_account().await;
    allow(&owner, &admin, true).await;
    admin = made(&admin).await;
    let member = s.add_device(&admin).await;
    let kept = made(&admin).await;
    kept.message(b"of the other team").await;

    // Something in each thing a team keeps.
    let (project, file, own) = (random(), random(), random());
    admin.message(b"a message").await;
    admin.append_project(&project, b"an operation").await.ok();
    assert_eq!(
        admin.put_file(&file, vec![7; 64]).await,
        StatusCode::CREATED
    );
    let (status, _) = admin
        .file_in(Method::PUT, &project, &own, Some(vec![8; 64]))
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let lookup: [u8; 16] = random();
    let code = CodePut {
        lookup: lookup.to_vec(),
        card: b"a card".to_vec(),
        expires: None,
        role: Role::Member,
    };
    let _: CodeKept = admin.client.put("/v2/teams/:t/code", &code).await.ok();
    let card = format!("/v2/codes/{}", hex::encode(lookup));
    let held = rows_of(&s, &b, &admin.team).await;
    assert!(held.iter().filter(|(_, n)| *n > 0).count() >= 6, "{held:?}");
    assert_eq!(files_under(s.dir.path(), &hex::encode(file)), 1);

    // A member does not; nor does a device outside, for whom the team is not there.
    assert_eq!(
        delete(&member, "/v2/teams/:t").await,
        (StatusCode::FORBIDDEN, "forbidden".into())
    );
    let outside = s.new_account().await.on(&admin.team);
    assert_eq!(
        delete(&outside, "/v2/teams/:t").await,
        (StatusCode::NOT_FOUND, "not_found".into())
    );

    let mut live = member.live(&s).await;
    assert_eq!(
        delete(&admin, "/v2/teams/:t").await.0,
        StatusCode::NO_CONTENT
    );
    let f = live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("left", &admin.team));
    for d in [&admin, &member] {
        assert_eq!(sees(d).await, StatusCode::NOT_FOUND);
    }
    assert_eq!(
        member.client.status(Method::GET, &card, None).await.0,
        StatusCode::NOT_FOUND
    );
    let left = rows_of(&s, &b, &admin.team).await;
    assert_eq!(left.len(), held.len());
    assert!(left.iter().all(|(_, n)| *n == 0), "{left:?}");
    for f in [file, own] {
        assert_eq!(files_under(s.dir.path(), &hex::encode(f)), 0);
    }
    assert!(!s
        .server
        .app()
        .store
        .team_exists(admin.team.as_slice().try_into().unwrap())
        .await
        .unwrap());
    // Erased again: not there. The account's other team stays, as its session does.
    assert_eq!(
        delete(&admin, "/v2/teams/:t").await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(kept.read_team(0).await.entries.len(), 1);
    s.finish().await;
}

async fn an_operator_erases_a_team_of_others(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let operator = s.new_account().await;
    s.name_operator(&owner, &operator.account).await;
    for who in [&operator, &owner] {
        let a = s.new_team().await;
        // Suspended: its own administrator no longer erases it.
        let suspend = format!("/v2/server/teams/{}/suspend", a.team_hex());
        assert_eq!(
            who.client.status(Method::POST, &suspend, None).await.0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(
            delete(&a, "/v2/teams/:t").await,
            (StatusCode::FORBIDDEN, "suspended".into())
        );
        assert_eq!(
            delete(&who.on(&a.team), "/v2/teams/:t").await.0,
            StatusCode::NO_CONTENT
        );
        assert_eq!(sees(&a).await, StatusCode::NOT_FOUND);
    }
    // An account allowed to make teams is no operator.
    let a = s.new_team().await;
    let creator = s.new_account().await;
    allow(&owner, &creator, true).await;
    assert_eq!(
        delete(&creator.on(&a.team), "/v2/teams/:t").await.0,
        StatusCode::NOT_FOUND
    );
    s.finish().await;
}

async fn leaving_takes_out_every_device_of_the_account(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let laptop = s.add_device(&admin).await;
    let token = s.new_team().await.enrollment_token().await;
    let other = laptop.on(&laptop.join(&token).await.ok().team);
    let desktop = second_device(&s, &laptop).await;
    assert_eq!(devices(&admin).await.devices.len(), 3);
    let mut live = desktop.live(&s).await;
    assert_eq!(
        delete(&laptop, "/v2/teams/:t/members/me").await.0,
        StatusCode::NO_CONTENT
    );
    let f = live.frame().await;
    assert_eq!((f.stream.as_str(), &f.team), ("left", &admin.team));
    for d in [&laptop, &desktop] {
        assert_eq!(sees(d).await, StatusCode::NOT_FOUND);
        // The account keeps its other teams.
        assert_eq!(sees(&d.on(&other.team)).await, StatusCode::OK);
    }
    let list = devices(&admin).await;
    assert_eq!(list.devices.iter().filter(|d| !d.revoked).count(), 1);
    // Left already.
    assert_eq!(
        delete(&laptop, "/v2/teams/:t/members/me").await.0,
        StatusCode::NOT_FOUND
    );
    // A machine of the team does not leave: an administrator takes it out.
    let machine = s.add_device(&admin).await;
    named(&admin, &machine, Role::Service).await;
    assert_eq!(
        delete(&machine, "/v2/teams/:t/members/me").await.0,
        StatusCode::FORBIDDEN
    );
    s.finish().await;
}

async fn the_last_administrator_does_not_leave(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let refused = (StatusCode::CONFLICT, "last_admin".to_string());
    assert_eq!(delete(&admin, "/v2/teams/:t/members/me").await, refused);
    // Two administrator's devices of one account are one administrator.
    let second = second_device(&s, &admin).await;
    let member = s.add_device(&admin).await;
    assert_eq!(devices(&admin).await.devices.len(), 3);
    for d in [&admin, &second] {
        assert_eq!(delete(d, "/v2/teams/:t/members/me").await, refused);
        assert_eq!(sees(d).await, StatusCode::OK, "nothing moved");
    }
    // Another named: both devices leave.
    named(&admin, &member, Role::Admin).await;
    assert_eq!(
        delete(&second, "/v2/teams/:t/members/me").await.0,
        StatusCode::NO_CONTENT
    );
    for d in [&admin, &second] {
        assert_eq!(sees(d).await, StatusCode::NOT_FOUND);
    }
    assert_eq!(delete(&member, "/v2/teams/:t/members/me").await, refused);
    // Both administrators at once: one stays.
    let third = s.add_device(&member).await;
    named(&member, &third, Role::Admin).await;
    let (x, y) = tokio::join!(
        delete(&member, "/v2/teams/:t/members/me"),
        delete(&third, "/v2/teams/:t/members/me")
    );
    let mut said = [x.0, y.0];
    said.sort();
    assert_eq!(said, [StatusCode::NO_CONTENT, StatusCode::CONFLICT]);
    s.finish().await;
}

async fn the_audit_says_team_created_and_team_deleted(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.audit.file = Some(c.data.join("out").join("audit.jsonl"));
    })
    .await;
    let owner = s.claim_owner().await;
    let mine = made(&owner).await;
    let theirs = s.new_team().await;
    for team in [&mine, &owner.on(&theirs.team)] {
        assert_eq!(delete(team, "/v2/teams/:t").await.0, StatusCode::NO_CONTENT);
    }
    tokio::time::sleep(Duration::from_millis(100)).await;
    s.server.app().audit.flush();
    let text = std::fs::read_to_string(s.dir.path().join("out").join("audit.jsonl")).unwrap();
    let events: Vec<serde_json::Value> = text
        .lines()
        .map(|l| {
            escouade_audit::Record::from_line(l).unwrap_or_else(|e| panic!("{e}: {l}"));
            serde_json::from_str(l).unwrap()
        })
        .collect();
    let of = |name: &str| -> Vec<String> {
        events
            .iter()
            .filter(|e| e["event"] == name)
            .map(|e| e["target"]["team"].as_str().unwrap_or_default().to_string())
            .collect()
    };
    assert_eq!(of("team.created"), [mine.team_hex()]);
    assert_eq!(of("team.deleted"), [mine.team_hex(), theirs.team_hex()]);
    // The owner's hand on a team of others is its management of the server; on its own, its administrator's.
    assert_eq!(of("server.policy"), [theirs.team_hex()]);
    s.finish().await;
}
