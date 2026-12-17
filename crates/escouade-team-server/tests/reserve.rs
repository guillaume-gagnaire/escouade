//! The reserve of the administrators: a team whose quota is full still takes their commits and their voids, on its
//! stream and on its projects', so that someone can be taken out of the group and a commit declared null. The reserve
//! is bounded, opens nothing else, nothing to a member, and the usage told counts it. On SQLite, and on PostgreSQL when
//! `ESCOUADE_TEST_POSTGRES_URL` is set.

#[macro_use]
mod common;

use common::*;
use escouade_team_server::api::wire::*;
use escouade_team_server::config::commit_reserve;
use escouade_team_server::db::{Kind, Role};
use escouade_team_server::server::wire::{PolicyWire, TeamQuota, Teams};
use escouade_team_server::util::random;
use reqwest::{Method, StatusCode};

both!(
    a_full_team_takes_its_administrators_commits_and_nothing_else,
    the_reserve_has_an_end,
    the_server_s_ceiling_leaves_the_reserve_and_no_more,
);

const PROJECT: [u8; 16] = *b"a project filled";
const MIB: usize = 1 << 20;

async fn usage(d: &Device) -> Usage {
    d.client.get("/v2/teams/:t/files/usage").await.ok()
}

async fn put(
    d: &Device,
    project: Option<&[u8; 16]>,
    kind: Kind,
    epoch: u64,
    payload: &[u8],
) -> Answer<Appended> {
    let path = match project {
        None => "/v2/teams/:t/stream".into(),
        Some(p) => format!("/v2/teams/:t/projects/{}/stream", hex::encode(p)),
    };
    let entry = AppendRequest {
        own: kind == Kind::Commit,
        lease: None,
        fence: None,
        kind,
        epoch: (kind != Kind::Message).then_some(epoch),
        payload: payload.to_vec(),
    };
    d.client.post(&path, &entry).await
}

fn full<T: std::fmt::Debug>(a: Answer<T>) {
    let (status, p) = a.refused();
    assert_eq!(
        (status, p.error.as_str()),
        (StatusCode::INSUFFICIENT_STORAGE, "quota")
    );
}

/// Writes messages in the project until not a byte is left under the quota.
async fn fill(d: &Device, quota: u64) {
    loop {
        let left = quota - usage(d).await.used;
        if left == 0 {
            return;
        }
        let payload = vec![7; (left as usize).min(MIB)];
        d.append_project(&PROJECT, &payload).await.ok();
    }
}

async fn a_full_team_takes_its_administrators_commits_and_nothing_else(b: Backend) {
    let quota = 2 * MIB as u64;
    let s = TestServer::start_with(&b, |c| c.limits.team_quota = quota).await;
    let admin = s.new_team().await;
    let member = s.add_device(&admin).await;
    // The last commit of each stream is the member's: what an administrator declares null.
    for project in [None, Some(&PROJECT)] {
        put(&member, project, Kind::Commit, 0, b"the member's")
            .await
            .ok();
    }
    fill(&member, quota).await;

    let mut used = quota;
    for project in [None, Some(&PROJECT)] {
        // A member's commit of their own devices, a message, whoever writes it: full.
        full(put(&member, project, Kind::Commit, 1, b"x").await);
        full(put(&member, project, Kind::Message, 0, b"x").await);
        full(put(&admin, project, Kind::Message, 0, b"x").await);
        // The administrator's void, then their commit of the epoch it frees, then the next.
        put(&admin, project, Kind::Void, 0, b"null").await.ok();
        full(put(&member, project, Kind::Commit, 0, b"x").await);
        put(&admin, project, Kind::Commit, 0, b"out").await.ok();
        put(&admin, project, Kind::Commit, 1, b"again").await.ok();
        used += 12;
        // What the reserve took is told, beside the quota of the team.
        let told = usage(&member).await;
        assert_eq!((told.used, told.quota), (used, quota));
    }
    // No file, no snapshot, no project's row: the administrator's neither.
    assert_eq!(
        admin.put_file(&random(), vec![1]).await,
        StatusCode::INSUFFICIENT_STORAGE
    );
    let snapshot = SnapshotPut {
        upto: 1,
        payload: vec![1],
    };
    let path = format!("/v2/teams/:t/projects/{}/snapshot", hex::encode(PROJECT));
    full(admin.client.put::<_, SnapshotKept>(&path, &snapshot).await);
    // An administrator made a member has the quota of a member.
    let second = s.add_device(&admin).await;
    let path = format!("/v2/teams/:t/devices/{}/role", second.id_hex());
    for (role, epoch) in [(Role::Admin, 2), (Role::Member, 3)] {
        let set = RoleRequest { role };
        let (status, _) = admin.client.sent(Method::POST, &path, &set).await;
        assert_eq!(status, StatusCode::NO_CONTENT);
        let said = put(&second, None, Kind::Commit, epoch, b"theirs").await;
        match role {
            Role::Admin => drop(said.ok()),
            _ => full(said),
        }
    }
    assert_eq!(usage(&admin).await.used, used + 6);
    assert_eq!(admin.revoke(&member).await, StatusCode::NO_CONTENT);
    s.finish().await;
}

async fn the_reserve_has_an_end(b: Backend) {
    let quota = MIB as u64;
    let s = TestServer::start_with(&b, |c| c.limits.team_quota = quota).await;
    let admin = s.new_team().await;
    fill(&admin, quota).await;
    let reserve = commit_reserve(quota);
    let payload = vec![7; MIB];
    let mut epoch = 0;
    while usage(&admin).await.used + MIB as u64 <= quota + reserve {
        admin.commit(epoch, &payload).await.ok();
        epoch += 1;
    }
    assert!(epoch > 0);
    full(admin.commit(epoch, &payload).await);
    let left = quota + reserve - usage(&admin).await.used;
    if left > 0 {
        admin.commit(epoch, &vec![7; left as usize]).await.ok();
        epoch += 1;
    }
    full(admin.commit(epoch, b"x").await);
    assert_eq!(usage(&admin).await.used, quota + reserve);
    s.finish().await;
}

/// The ceiling over every team has its own reserve, counted from the ceiling: the bytes written past it do not move its
/// end. Each team keeps its own quota, the one its usage tells.
async fn the_server_s_ceiling_leaves_the_reserve_and_no_more(b: Backend) {
    let s = TestServer::start(&b).await;
    let owner = s.claim_owner().await;
    let ceiling = MIB as u64;
    let policy: PolicyWire = owner.client.get("/v2/server/policy").await.ok();
    let policy = PolicyWire {
        server_bytes: ceiling,
        ..policy
    };
    let _: PolicyWire = owner.client.put("/v2/server/policy", &policy).await.ok();
    let (filler, admin) = (s.new_team().await, s.new_team().await);
    let own = 100 * MIB as u64;
    let path = format!("/v2/server/teams/{}/quota", admin.team_hex());
    let set = TeamQuota { quota: Some(own) };
    let (status, _) = owner.client.sent(Method::PUT, &path, &set).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(usage(&admin).await.quota, own);
    fill(&filler, ceiling).await;

    full(put(&admin, None, Kind::Message, 0, b"x").await);
    let payload = vec![7; MIB];
    let commits = commit_reserve(ceiling) / MIB as u64;
    assert!(commits > 0 && commits * (MIB as u64) < own);
    for epoch in 0..commits {
        admin.commit(epoch, &payload).await.ok();
    }
    full(admin.commit(commits, &payload).await);
    // What the operator reads of the teams counts it too.
    let teams: Teams = owner.client.get("/v2/server/teams").await.ok();
    let row = teams.teams.iter().find(|t| t.id == admin.team).unwrap();
    assert_eq!(row.bytes, commits * MIB as u64);
    s.finish().await;
}
