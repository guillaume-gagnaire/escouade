//! MT-5: the team code on the server (`docs/TEAM-MULTI.md` §7.1, §9, §10.1), on SQLite then on PostgreSQL. The server
//! keeps a lookup and a sealed card, never the code: an administrator sets, replaces and takes the code away; a lookup
//! replaced, taken away, expired or never set finds the same 404; a member and a machine of the team do not touch it;
//! its audit says `code.set` and `code.removed` in opaque ids; the stream of the arrivals is the administrators'.

#[macro_use]
mod common;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::api::{ARRIVAL_STREAM, MAX_CARD};
use escouade_team_server::db::{Quotas, Role};
use escouade_team_server::transport::cbor;
use escouade_team_server::util::{now, random};
use reqwest::{Method, StatusCode};
use serde_json::Value;

both!(
    an_administrator_sets_replaces_and_takes_the_code_away,
    a_lookup_replaced_removed_expired_or_unknown_finds_the_same_404,
    only_an_administrator_touches_the_code_and_only_with_a_proper_body,
    a_lookup_of_another_team_is_refused,
    the_audit_says_code_set_and_code_removed_without_the_lookup,
    the_stream_of_the_arrivals_is_the_administrators,
);

fn code(lookup: [u8; 16], card: &[u8], expires: Option<i64>) -> CodePut {
    CodePut {
        lookup: lookup.to_vec(),
        card: card.to_vec(),
        expires,
        role: Role::Member,
    }
}

async fn put(d: &Device, body: &CodePut) -> Answer<CodeKept> {
    d.client.put("/v2/teams/:t/code", body).await
}

async fn remove(d: &Device) -> StatusCode {
    d.client
        .status(Method::DELETE, "/v2/teams/:t/code", None)
        .await
        .0
}

async fn card(d: &Device, lookup: &str) -> (StatusCode, Vec<u8>) {
    d.client
        .status(Method::GET, &format!("/v2/codes/{lookup}"), None)
        .await
}

async fn an_administrator_sets_replaces_and_takes_the_code_away(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    // A newcomer: an account of its own, in no team.
    let newcomer = s.new_account().await;
    let (one, two): ([u8; 16], [u8; 16]) = (random(), random());

    let kept = put(&admin, &code(one, b"a sealed card", None)).await.ok();
    assert!(!kept.replaced);
    let (status, said) = card(&newcomer, &hex::encode(one)).await;
    assert_eq!(status, StatusCode::OK);
    let got: CodeCard = ciborium::from_reader(&said[..]).unwrap();
    assert_eq!(got.team, admin.team);
    assert_eq!(got.card, b"a sealed card");
    assert_eq!(got.expires, None);

    // The same code again, its card made anew (the setting changed): still one code.
    let kept = put(&admin, &code(one, b"the card again", None)).await.ok();
    assert!(kept.replaced);
    let got: CodeCard =
        ciborium::from_reader(&card(&newcomer, &hex::encode(one)).await.1[..]).unwrap();
    assert_eq!(got.card, b"the card again");

    // « Nouveau code »: the old lookup finds nothing from then.
    let kept = put(&admin, &code(two, b"a new card", None)).await.ok();
    assert!(kept.replaced);
    assert_eq!(
        card(&newcomer, &hex::encode(one)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(card(&newcomer, &hex::encode(two)).await.0, StatusCode::OK);

    // « Désactiver ».
    assert_eq!(remove(&admin).await, StatusCode::NO_CONTENT);
    assert_eq!(
        card(&newcomer, &hex::encode(two)).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(remove(&admin).await, StatusCode::NOT_FOUND);
    // A code set again after.
    assert!(!put(&admin, &code(one, b"back", None)).await.ok().replaced);
    assert_eq!(card(&newcomer, &hex::encode(one)).await.0, StatusCode::OK);
    s.finish().await;
}

async fn a_lookup_replaced_removed_expired_or_unknown_finds_the_same_404(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let newcomer = s.new_account().await;
    let (replaced, removed_team_lookup, expiring): ([u8; 16], [u8; 16], [u8; 16]) =
        (random(), random(), random());

    // A code replaced.
    put(&admin, &code(replaced, b"card", None)).await.ok();
    let other = s.new_team().await;
    put(&admin, &code(random(), b"card", None)).await.ok();
    // A code taken away (another team).
    put(&other, &code(removed_team_lookup, b"card", None))
        .await
        .ok();
    assert_eq!(remove(&other).await, StatusCode::NO_CONTENT);
    // A code that expires: in an hour first, its card found.
    let third = s.new_team().await;
    put(&third, &code(expiring, b"card", Some(now() + 3600)))
        .await
        .ok();
    let got: CodeCard =
        ciborium::from_reader(&card(&newcomer, &hex::encode(expiring)).await.1[..]).unwrap();
    assert!(got.expires.is_some());
    // Its hour over: the base holds it as it was, its expiry behind. No wait, and nothing judged to the second: the
    // clock may pass to the next one between any two requests.
    let team: [u8; 16] = third.team.as_slice().try_into().unwrap();
    let store = &s.server.app().store;
    let mut kept = store.code_of(team).await.unwrap().expect("the code");
    assert_eq!(kept.lookup, expiring);
    kept.expires_at = Some(now() - 1);
    let quotas = Quotas {
        team_bytes: u64::MAX,
        commit_bytes: u64::MAX,
        devices: 1,
        projects: 1,
    };
    assert!(store.put_code(team, kept, now(), quotas).await.unwrap());

    let unknown = card(&newcomer, &hex::encode(random::<16>())).await;
    assert_eq!(unknown.0, StatusCode::NOT_FOUND);
    for lookup in [
        hex::encode(replaced),
        hex::encode(removed_team_lookup),
        hex::encode(expiring),
        "not-a-lookup".to_string(),
    ] {
        assert_eq!(card(&newcomer, &lookup).await, unknown, "{lookup}");
    }
    // An expiry already past is refused when it is set.
    let (status, p) = put(&admin, &code(random(), b"card", Some(now() - 1)))
        .await
        .refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::BAD_REQUEST, "expired")
    );
    // Without a session (a newcomer has no account yet, MT-6): the same answers, the card for the holder of the code.
    let anonymous = s.client();
    let fresh: [u8; 16] = random();
    put(&admin, &code(fresh, b"card", None)).await.ok();
    for (lookup, status) in [
        (fresh, StatusCode::OK),
        (replaced, StatusCode::NOT_FOUND),
        (random(), StatusCode::NOT_FOUND),
    ] {
        let path = format!("/v2/codes/{}", hex::encode(lookup));
        assert_eq!(anonymous.status(Method::GET, &path, None).await.0, status);
    }
    s.finish().await;
}

async fn only_an_administrator_touches_the_code_and_only_with_a_proper_body(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let member = s.add_device(&admin).await;
    let mut machine = s.add_device(&admin).await;
    let r = admin
        .client
        .request(
            Method::POST,
            &format!("/v2/teams/:t/devices/{}/role", machine.id_hex()),
        )
        .header("content-type", "application/cbor")
        .body(cbor::encode(&RoleRequest {
            role: Role::Service,
        }))
        .send()
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::NO_CONTENT);
    machine.sign_in().await.unwrap();

    let lookup: [u8; 16] = random();
    for who in [&member, &machine] {
        let (status, _) = put(who, &code(lookup, b"card", None)).await.refused();
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    put(&admin, &code(lookup, b"card", None)).await.ok();
    for who in [&member, &machine] {
        assert_eq!(remove(who).await, StatusCode::FORBIDDEN);
    }
    // The code is still there.
    assert_eq!(card(&member, &hex::encode(lookup)).await.0, StatusCode::OK);

    // A lookup that is not 16 bytes, an empty card, a card too large, a machine's role.
    let mut bad = code(lookup, b"card", None);
    bad.lookup = vec![1; 15];
    assert_eq!(put(&admin, &bad).await.refused().1.error, "bad_lookup");
    assert_eq!(
        put(&admin, &code(lookup, b"", None))
            .await
            .refused()
            .1
            .error,
        "empty"
    );
    assert_eq!(
        put(&admin, &code(lookup, &vec![7; MAX_CARD + 1], None))
            .await
            .refused()
            .0,
        StatusCode::PAYLOAD_TOO_LARGE
    );
    let mut service = code(lookup, b"card", None);
    service.role = Role::Service;
    assert_eq!(put(&admin, &service).await.refused().1.error, "bad_role");
    // An administrator who arrives by the code is allowed.
    let mut admins = code(lookup, b"card", None);
    admins.role = Role::Admin;
    put(&admin, &admins).await.ok();
    s.finish().await;
}

async fn a_lookup_of_another_team_is_refused(b: Backend) {
    let s = TestServer::start(&b).await;
    let a = s.new_team().await;
    let other = s.new_team().await;
    let lookup: [u8; 16] = random();
    put(&a, &code(lookup, b"card of A", None)).await.ok();
    let (status, p) = put(&other, &code(lookup, b"card of B", None))
        .await
        .refused();
    assert_eq!((status, p.error.as_str()), (StatusCode::CONFLICT, "exists"));
    let got: CodeCard =
        ciborium::from_reader(&card(&other, &hex::encode(lookup)).await.1[..]).unwrap();
    assert_eq!(
        (got.team, got.card),
        (a.team.clone(), b"card of A".to_vec())
    );
    s.finish().await;
}

async fn the_audit_says_code_set_and_code_removed_without_the_lookup(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.audit.file = Some(c.data.join("out").join("audit.jsonl"));
    })
    .await;
    let admin = s.new_team().await;
    let lookup: [u8; 16] = random();
    put(&admin, &code(lookup, b"a card", Some(now() + 3600)))
        .await
        .ok();
    put(&admin, &code(random(), b"a card", None)).await.ok();
    assert_eq!(remove(&admin).await, StatusCode::NO_CONTENT);
    s.server.app().audit.flush();
    let text = std::fs::read_to_string(s.dir.path().join("out").join("audit.jsonl")).unwrap();
    let records: Vec<Value> = text
        .lines()
        .map(|l| {
            escouade_audit::Record::from_line(l).unwrap_or_else(|e| panic!("{e}: {l}"));
            serde_json::from_str(l).unwrap()
        })
        .collect();
    let set: Vec<&Value> = records
        .iter()
        .filter(|r| r["event"] == "code.set")
        .collect();
    assert_eq!(set.len(), 2);
    assert_eq!(set[0]["detail"]["replaced"], false);
    assert_eq!(set[0]["detail"]["role"], "member");
    assert!(set[0]["detail"]["expires"].is_string());
    assert_eq!(set[1]["detail"]["replaced"], true);
    assert_eq!(
        records
            .iter()
            .filter(|r| r["event"] == "code.removed")
            .count(),
        1
    );
    // Never the lookup, nor the card.
    assert!(!text.contains(&hex::encode(lookup)));
    assert!(!text.contains("a card"));
    s.finish().await;
}

async fn the_stream_of_the_arrivals_is_the_administrators(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let member = s.add_device(&admin).await;
    let (status, p) = member
        .append_project(&ARRIVAL_STREAM, b"a key")
        .await
        .refused();
    assert_eq!(status, StatusCode::FORBIDDEN, "{}", p.message);
    admin.append_project(&ARRIVAL_STREAM, b"a key").await.ok();
    // Every device of the team reads it (what is secret there is sealed to the requests key).
    assert_eq!(
        member.read_project(&ARRIVAL_STREAM, 0).await.entries.len(),
        1
    );
    s.finish().await;
}
