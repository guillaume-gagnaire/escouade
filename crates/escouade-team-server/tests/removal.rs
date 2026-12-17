//! A person taken out of a team by one of its administrators (ESC-914): `POST /v2/teams/{team}/members/remove`, every
//! device of their accounts in one transaction (those added since, those that wait for their admission, those the team's
//! group never had), in this team alone. Their open invitations serve no more, and they leave the projects kept to some
//! members. Two administrators who take each other out leave one. On SQLite, and on PostgreSQL when
//! `ESCOUADE_TEST_POSTGRES_URL` is set.

#[macro_use]
mod common;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::db::{Role, Waiting};
use escouade_team_server::util::{now, random, token_hash, Id};
use reqwest::{Method, StatusCode};

both!(
    every_device_of_the_person_is_out_of_this_team_alone,
    a_device_that_waits_for_its_admission_is_out_too,
    no_device_of_the_person_comes_back_by_an_older_token,
    a_device_is_not_added_to_a_team_its_account_just_left,
    the_open_invitations_of_the_person_serve_no_more,
    the_device_an_open_invitation_let_in_is_named,
    the_person_leaves_the_projects_kept_to_some_members,
    the_same_removal_again_changes_nothing,
    only_an_administrator_of_the_team_removes_and_never_themself,
    two_administrators_who_remove_each_other_leave_one,
    the_audit_names_every_device_taken_out,
    an_administrator_alone_reads_how_each_device_came_in,
    a_revocation_of_an_entry_leaves_a_device_that_came_in_again,
);

/// The list of the devices `d` reads.
async fn devices(d: &Device) -> Vec<DeviceInfo> {
    let said: Answer<Devices> = d.client.get("/v2/teams/:t/devices").await;
    said.ok().devices
}

fn entry_of(list: &[DeviceInfo], of: &Device) -> DeviceEntry {
    let d = list.iter().find(|d| d.id == of.id).expect("in the list");
    let entry = d.entry.as_ref().expect("its entry");
    DeviceEntry {
        by: entry.by.clone(),
        ..*entry
    }
}

/// Revokes that very entry of `device`: the status, and the refusal's code.
async fn revoke_entry(by: &Device, device: &Device, e: &DeviceEntry) -> (StatusCode, String) {
    let path = format!(
        "/v2/teams/:t/devices/{}/revoke?epoch={}&since={}",
        device.id_hex(),
        e.epoch,
        e.since
    );
    let (status, body) = by.client.status(Method::POST, &path, None).await;
    let refused: Option<serde_json::Value> = ciborium::from_reader(&body[..]).ok();
    let code = refused.and_then(|p| Some(p.get("error")?.as_str()?.to_string()));
    (status, code.unwrap_or_default())
}

const REMOVE: &str = "/v2/teams/:t/members/remove";
const TOKENS: &str = "/v2/teams/:t/devices/enrollments";

fn id(bytes: &[u8]) -> Id {
    bytes.try_into().unwrap()
}

fn asked(devices: &[&Device]) -> MemberRemove {
    MemberRemove {
        devices: devices
            .iter()
            .map(|d| serde_bytes::ByteBuf::from(d.id.clone()))
            .collect(),
    }
}

async fn remove(admin: &Device, devices: &[&Device]) -> Answer<MemberRemoved> {
    admin.client.post(REMOVE, &asked(devices)).await
}

fn ids(list: &[serde_bytes::ByteBuf]) -> Vec<Vec<u8>> {
    let mut ids: Vec<Vec<u8>> = list.iter().map(|d| d.to_vec()).collect();
    ids.sort();
    ids
}

fn ids_of(devices: &[&Device]) -> Vec<Vec<u8>> {
    let mut ids: Vec<Vec<u8>> = devices.iter().map(|d| d.id.clone()).collect();
    ids.sort();
    ids
}

async fn set_role(admin: &Device, device: &Device, role: Role) {
    let path = format!("/v2/teams/:t/devices/{}/role", device.id_hex());
    let (status, _) = admin
        .client
        .sent(Method::POST, &path, &RoleRequest { role })
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}

async fn sees(d: &Device) -> StatusCode {
    d.client
        .status(Method::GET, "/v2/teams/:t/stream?since=0", None)
        .await
        .0
}

/// What a write in the team answers.
async fn writes(d: &Device) -> StatusCode {
    match d
        .append_team(escouade_team_server::db::Kind::Message, None, b"a word")
        .await
    {
        Answer::Ok(_) => StatusCode::OK,
        Answer::No(status, _) => status,
    }
}

/// Neither reads nor writes in its team.
async fn out(d: &Device) {
    assert_eq!(sees(d).await, StatusCode::NOT_FOUND);
    assert_eq!(writes(d).await, StatusCode::NOT_FOUND);
}

async fn inside(d: &Device) {
    assert_eq!(sees(d).await, StatusCode::OK);
    assert_eq!(writes(d).await, StatusCode::OK);
}

/// A device added to `d`'s account by its code (MT-8), in the teams of `d`: it waits for its admission, or is admitted.
async fn added(s: &TestServer, d: &Device, admitted: bool) -> Device {
    let app = s.server.app();
    let teams = app.store.memberships(id(&d.id)).await.unwrap();
    let key = ed25519_dalek::SigningKey::from_bytes(&random::<32>());
    let grant = random::<32>();
    let made = app
        .store
        .add_account_device(
            id(&d.account),
            key.verifying_key().to_bytes(),
            teams.iter().map(|m| m.team).collect(),
            Waiting {
                until: now() + 600,
                grant,
                by: id(&d.id),
            },
            now(),
            app.quotas(),
        )
        .await
        .unwrap();
    if admitted {
        app.store
            .admit_account_device(id(&d.account), id(&d.id), grant, now())
            .await
            .unwrap()
            .unwrap();
    }
    let mut other = d.clone();
    other.key = key;
    other.id = made.id.to_vec();
    other.sign_in().await.unwrap();
    other
}

/// The hash of an invitation of `asker`, registered by the administrator `admin`: its token.
async fn invitation(admin: &Device, asker: &Device) -> (String, StatusCode) {
    let token = hex::encode(random::<32>());
    let (status, _) = admin
        .client
        .sent(
            Method::POST,
            TOKENS,
            &EnrollmentRequest {
                expires_in: None,
                token_hash: Some(token_hash(&token).to_vec()),
                device: Some(asker.id.clone()),
            },
        )
        .await;
    (token, status)
}

async fn every_device_of_the_person_is_out_of_this_team_alone(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let bystander = s.add_device(&admin).await;
    // Their other team, where they are the administrator.
    let mut other = person.clone();
    let theirs = s.add_team(&mut other).await;
    // A second device of theirs, in both teams, the group of neither has.
    let second = added(&s, &person, true).await;
    // A device no longer in the team.
    let old = added(&s, &person, true).await;
    assert_eq!(admin.revoke(&old).await, StatusCode::NO_CONTENT);

    let mut live = second.live(&s).await;
    let said = remove(&admin, &[&person]).await.ok();
    assert_eq!(ids(&said.removed), ids_of(&[&person, &second]));
    assert!(said.invited.is_empty());
    for d in [&person, &second, &old] {
        out(d).await;
        // The other team of the account is as before.
        inside(&d.on(&theirs)).await;
    }
    inside(&bystander).await;
    inside(&admin).await;
    // Its live connection heard it, and still serves the other team.
    let heard = live.frame().await;
    assert_eq!((heard.stream.as_str(), &heard.team), ("left", &admin.team));
    // A device added to the account since goes in the other team alone.
    let later = added(&s, &person, true).await;
    out(&later).await;
    inside(&later.on(&theirs)).await;
    s.finish().await;
}

async fn a_device_that_waits_for_its_admission_is_out_too(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let app = s.server.app();
    let grant = random::<32>();
    let key = ed25519_dalek::SigningKey::from_bytes(&random::<32>());
    let made = app
        .store
        .add_account_device(
            id(&person.account),
            key.verifying_key().to_bytes(),
            vec![id(&person.team)],
            Waiting {
                until: now() + 600,
                grant,
                by: id(&person.id),
            },
            now(),
            app.quotas(),
        )
        .await
        .unwrap();
    let said = remove(&admin, &[&person]).await.ok();
    assert!(ids(&said.removed).contains(&made.id.to_vec()));
    // Its words compared after the removal: a device of the account, with no right in the team.
    let teams = app
        .store
        .admit_account_device(id(&person.account), id(&person.id), grant, now())
        .await
        .unwrap()
        .unwrap();
    assert!(teams.is_empty(), "{teams:?}");
    let mut new = person.clone();
    new.key = key;
    new.id = made.id.to_vec();
    new.sign_in().await.unwrap();
    out(&new).await;
    s.finish().await;
}

async fn no_device_of_the_person_comes_back_by_an_older_token(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    // An invitation the administrator made before, kept by the person. The base counts in seconds.
    let before = admin.enrollment_token().await;
    tokio::time::sleep(std::time::Duration::from_millis(1100)).await;
    remove(&admin, &[&person]).await.ok();
    // A device of the account that was never in the team.
    let later = added(&s, &person, true).await;
    for d in [&person, &later] {
        let (status, p) = d.join(&before).await.refused();
        assert_eq!(
            (status, p.error.as_str()),
            (StatusCode::UNAUTHORIZED, "bad_token")
        );
        out(d).await;
    }
    // Made after: an administrator invites them again.
    let after = admin.enrollment_token().await;
    person.join(&after).await.ok();
    inside(&person).await;
    // Their account is in the team: another of its devices comes by the older token again.
    later.join(&before).await.ok();
    inside(&later).await;
    s.finish().await;
}

async fn a_device_is_not_added_to_a_team_its_account_just_left(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let app = s.server.app();
    // The teams were read before the removal.
    remove(&admin, &[&person]).await.ok();
    let key = ed25519_dalek::SigningKey::from_bytes(&random::<32>());
    let made = app
        .store
        .add_account_device(
            id(&person.account),
            key.verifying_key().to_bytes(),
            vec![id(&admin.team)],
            Waiting {
                until: now() + 600,
                grant: random(),
                by: id(&person.id),
            },
            now(),
            app.quotas(),
        )
        .await
        .unwrap();
    assert!(app.store.memberships(made.id).await.unwrap().is_empty());
    s.finish().await;
}

async fn the_open_invitations_of_the_person_serve_no_more(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let bystander = s.add_device(&admin).await;
    let (theirs, status) = invitation(&admin, &person).await;
    assert_eq!(status, StatusCode::OK);
    let (kept, status) = invitation(&admin, &bystander).await;
    assert_eq!(status, StatusCode::OK);
    remove(&admin, &[&person]).await.ok();
    let (status, p) = Device::enroll(&s, &theirs).await.err().expect("refused");
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::UNAUTHORIZED, "bad_token")
    );
    // Those of the others still do.
    Device::enroll(&s, &kept).await.expect("it enrols");
    // One asked by the person before, registered since: refused.
    let (late, status) = invitation(&admin, &person).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(Device::enroll(&s, &late).await.is_err());
    s.finish().await;
}

async fn the_device_an_open_invitation_let_in_is_named(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let (theirs, _) = invitation(&admin, &person).await;
    let guest = Device::enroll(&s, &theirs).await.expect("it enrols");
    let said = remove(&admin, &[&person]).await.ok();
    assert_eq!(ids(&said.removed), ids_of(&[&person]));
    // Still there for the administrator's app to decide: the group knows whether they are a member.
    assert_eq!(ids(&said.invited), ids_of(&[&guest]));
    let said = remove(&admin, &[&guest]).await.ok();
    assert_eq!(ids(&said.removed), ids_of(&[&guest]));
    // Nobody by an invitation of the person any more.
    assert!(remove(&admin, &[&person]).await.ok().invited.is_empty());
    s.finish().await;
}

async fn the_person_leaves_the_projects_kept_to_some_members(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let project: Id = random();
    let path = format!("/v2/teams/:t/projects/{}/access", hex::encode(project));
    let kept = AccessWire {
        everyone: false,
        devices: [&admin, &person]
            .iter()
            .map(|d| serde_bytes::ByteBuf::from(d.id.clone()))
            .collect(),
    };
    let (status, _) = admin.client.sent(Method::PUT, &path, &kept).await;
    assert!(status.is_success(), "{status}");
    person.append_project(&project, b"a word").await.ok();
    remove(&admin, &[&person]).await.ok();
    let now: AccessWire = admin.client.get(&path).await.ok();
    assert!(!now.everyone);
    assert_eq!(ids(&now.devices), ids_of(&[&admin]));
    // Invited again, they are in the team and not in that project.
    let token = admin.enrollment_token().await;
    person.join(&token).await.ok();
    inside(&person).await;
    let (status, _) = person.append_project(&project, b"a word").await.refused();
    assert!(status.is_client_error(), "{status}");
    s.finish().await;
}

async fn the_same_removal_again_changes_nothing(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    remove(&admin, &[&person]).await.ok();
    for _ in 0..2 {
        let said = remove(&admin, &[&person]).await.ok();
        assert!(said.removed.is_empty());
    }
    // A device the server does not know, one of another team: nothing told, nothing done.
    let stranger = s.new_team().await;
    let mut unknown = person.clone();
    unknown.id = random::<16>().to_vec();
    let said = remove(&admin, &[&unknown, &stranger]).await.ok();
    assert!(said.removed.is_empty() && said.invited.is_empty());
    inside(&stranger).await;
    // Nobody named, or more than a team has: refused.
    for n in [0, 2000] {
        let many: Vec<&Device> = std::iter::repeat_n(&person, n).collect();
        let (status, _) = remove(&admin, &many).await.refused();
        assert_eq!(status, StatusCode::BAD_REQUEST, "{n}");
    }
    s.finish().await;
}

async fn only_an_administrator_of_the_team_removes_and_never_themself(b: Backend) {
    let s = TestServer::start(&b).await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let machine = s.add_device(&admin).await;
    set_role(&admin, &machine, Role::Service).await;
    for who in [&person, &machine] {
        let (status, _) = remove(who, &[&admin]).await.refused();
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    let stranger = s.new_team().await;
    let (status, _) = remove(&stranger.on(&admin.team), &[&person])
        .await
        .refused();
    assert_eq!(status, StatusCode::NOT_FOUND);
    // Themself, by any device of theirs: that is leaving, whose rule is another's.
    let second = added(&s, &admin, true).await;
    for who in [&admin, &second] {
        let (status, p) = remove(&admin, &[&person, who]).await.refused();
        assert_eq!(
            (status, p.error.as_str()),
            (StatusCode::BAD_REQUEST, "self")
        );
    }
    inside(&admin).await;
    inside(&person).await;
    s.finish().await;
}

async fn two_administrators_who_remove_each_other_leave_one(b: Backend) {
    let s = TestServer::start(&b).await;
    for _ in 0..8 {
        let one = s.new_team().await;
        let two = s.add_device(&one).await;
        set_role(&one, &two, Role::Admin).await;
        let (a, b) = (asked(&[&two]), asked(&[&one]));
        let (a, b) = tokio::join!(
            one.client.sent(Method::POST, REMOVE, &a),
            two.client.sent(Method::POST, REMOVE, &b),
        );
        let won: Vec<bool> = [a.0, b.0].iter().map(|s| s.is_success()).collect();
        assert_eq!(won.iter().filter(|w| **w).count(), 1, "{} {}", a.0, b.0);
        let (winner, loser, lost) = if won[0] {
            (&one, &two, b.0)
        } else {
            (&two, &one, a.0)
        };
        assert!(
            [StatusCode::FORBIDDEN, StatusCode::NOT_FOUND].contains(&lost),
            "{lost}"
        );
        inside(winner).await;
        out(loser).await;
        let left: Devices = winner.client.get("/v2/teams/:t/devices").await.ok();
        let admins = left
            .devices
            .iter()
            .filter(|d| !d.revoked && d.role == Role::Admin);
        assert_eq!(admins.count(), 1);
    }
    s.finish().await;
}

async fn the_audit_names_every_device_taken_out(b: Backend) {
    let s = TestServer::start_with(&b, |c| {
        c.audit.file = Some(c.data.join("out").join("audit.jsonl"));
    })
    .await;
    let admin = s.new_team().await;
    let person = s.add_device(&admin).await;
    let second = added(&s, &person, true).await;
    remove(&admin, &[&person]).await.ok();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    s.server.app().audit.flush();
    let text = std::fs::read_to_string(s.dir.path().join("out").join("audit.jsonl")).unwrap();
    for d in [&person, &second] {
        let told = text
            .lines()
            .any(|l| l.contains("device.revoked") && l.contains(&d.id_hex()));
        assert!(told, "{text}");
    }
    s.finish().await;
}

/// ESC-917: what an administrator's device compares the list to its group with.
async fn an_administrator_alone_reads_how_each_device_came_in(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    for epoch in 0..3u8 {
        let commit = [epoch; 8];
        let kind = escouade_team_server::db::Kind::Commit;
        alice
            .append_team(kind, Some(epoch.into()), &commit)
            .await
            .ok();
    }
    let carol = s.add_device(&bob_as_admin(&alice, &bob).await).await;
    let (phone, waits) = (
        added(&s, &carol, true).await,
        added(&s, &carol, false).await,
    );

    let list = devices(&alice).await;
    let of = |d: &Device| entry_of(&list, d);
    assert_eq!((of(&alice).epoch, of(&alice).by), (0, None));
    assert_eq!((of(&bob).epoch, of(&bob).by), (0, Some(alice.id.clone())));
    assert_eq!((of(&carol).epoch, of(&carol).by), (3, Some(bob.id.clone())));
    for (d, waiting) in [(&phone, false), (&waits, true)] {
        let e = of(d);
        assert_eq!((e.epoch, e.waits), (3, waiting));
        assert_eq!(e.by, Some(carol.id.clone()));
        assert!(!e.recovery && e.age < 60 && (now() - e.since).abs() < 60);
    }
    // A member reads the list without it; a device that is out has none.
    assert!(devices(&carol).await.iter().all(|d| d.entry.is_none()));
    assert_eq!(alice.revoke(&phone).await, StatusCode::NO_CONTENT);
    let list = devices(&alice).await;
    let gone = list.iter().find(|d| d.id == phone.id).unwrap();
    assert!(gone.revoked && gone.entry.is_none());
    s.finish().await;
}

async fn bob_as_admin(alice: &Device, bob: &Device) -> Device {
    set_role(alice, bob, Role::Admin).await;
    bob.clone()
}

async fn a_revocation_of_an_entry_leaves_a_device_that_came_in_again(b: Backend) {
    let s = TestServer::start(&b).await;
    let alice = s.new_team().await;
    let bob = s.add_device(&alice).await;
    let carol = s.add_device(&alice).await;
    let first = entry_of(&devices(&alice).await, &bob);
    // In again by a new invitation, out in between or not: another entry.
    let enters = |at: i64| {
        let (alice, app, who) = (alice.clone(), s.server.app().clone(), id(&bob.id));
        async move {
            let token = token_hash(&alice.enrollment_token().await);
            let signed = escouade_team_server::db::Enrollee::Signed(who);
            app.store
                .enroll(token, signed, at, app.quotas())
                .await
                .unwrap();
        }
    };
    enters(first.since + 5).await;
    let second = entry_of(&devices(&alice).await, &bob);
    assert_eq!(second.since, first.since + 5);
    let again = (StatusCode::CONFLICT, "entered_again".to_string());
    assert_eq!(revoke_entry(&alice, &bob, &first).await, again);
    inside(&bob).await;
    let other = DeviceEntry {
        epoch: second.epoch + 1,
        by: None,
        ..second
    };
    assert_eq!(revoke_entry(&alice, &bob, &other).await, again);
    // Not a member's.
    assert_eq!(
        revoke_entry(&carol, &bob, &second).await.0,
        StatusCode::FORBIDDEN
    );
    let done = (StatusCode::NO_CONTENT, String::new());
    assert_eq!(revoke_entry(&alice, &bob, &second).await, done);
    out(&bob).await;
    // Out already: the same answer.
    assert_eq!(revoke_entry(&alice, &bob, &second).await, done);
    // The team keeps an administrator.
    let mine = entry_of(&devices(&alice).await, &alice);
    assert_eq!(
        revoke_entry(&alice, &alice, &mine).await,
        (StatusCode::CONFLICT, "last_admin".to_string())
    );
    s.finish().await;
}
