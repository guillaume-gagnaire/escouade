//! A team whose quota is full, from the devices: its administrator still takes someone out, of the team's group and of
//! a project's own, and declares a commit null; the others follow; the messages the server does not take meanwhile
//! wait on the device, and go once there is room. A member writes nothing more. On SQLite, and on PostgreSQL when
//! `ESCOUADE_TEST_POSTGRES_URL` is set.

mod common;

use std::collections::BTreeSet;

use common::*;
use escouade_team::crypto::{ProjectId, Role};
use escouade_team::{Error, Team};

both!(a_full_team_still_takes_someone_out);

/// Writes in a project until not a byte is left under the team's quota.
async fn fill(t: &Team) {
    loop {
        let u = t.client().usage().await.unwrap();
        let left = u.quota.saturating_sub(u.used).min(256 << 10);
        if left == 0 {
            return;
        }
        let payload = vec![7; left as usize];
        t.client()
            .append_project(b"a project filled", &payload)
            .await
            .unwrap();
    }
}

async fn a_full_team_still_takes_someone_out(b: Backend) {
    let w = World::on_with(&b, |c| c.limits.team_quota = 1 << 20).await;
    let (pa, pb, pc) = (w.place(), w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let mut bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let mut carol = w.join(&mut alice, &pc, member(3), Role::Member).await;
    for t in [&mut alice, &mut bob, &mut carol] {
        t.sync().await.unwrap();
        t.serve(NOW).await.unwrap();
    }
    let all: BTreeSet<_> = [member(1), member(2), member(3)].into_iter().collect();
    let kept: ProjectId = alice.create_project(Some(all)).await.unwrap();
    for _ in 0..2 {
        for t in [&mut alice, &mut bob, &mut carol] {
            t.sync().await.unwrap();
            t.serve(NOW).await.unwrap();
        }
    }
    assert!(bob.device().in_project(&kept) && carol.device().in_project(&kept));

    // A commit no device reads, then a team filled to its last byte.
    let epoch = alice.epoch().unwrap();
    bob.client()
        .append_commit(epoch, b"not a commit", true)
        .await
        .unwrap();
    fill(&bob).await;
    let refused = bob.client().append_message(b"x").await.unwrap_err();
    assert_eq!(refused.code(), Some("quota"));

    // The administrator declares it null, and takes its author out of the team, then of the project's group.
    alice.remove_member(member(2)).await.unwrap();
    assert!(alice.null_alerts()[0].voided);
    assert!(!alice.roster().unwrap().members.contains_key(&member(2)));
    let before = alice.device().project_epoch(&kept).unwrap();
    alice.serve(NOW).await.unwrap();
    assert!(alice.device().project_epoch(&kept).unwrap() > before);
    let without: BTreeSet<_> = [member(1), member(3)].into_iter().collect();
    alice
        .set_project_members(kept, without.clone())
        .await
        .unwrap();
    assert_eq!(alice.project_members(&kept).unwrap(), without);
    // The one who stays follows, though nothing of theirs is taken.
    carol.sync().await.unwrap();
    carol.sync_project(kept).await.unwrap();
    assert_eq!(carol.epoch().unwrap(), alice.epoch().unwrap());
    assert_eq!(carol.roster().unwrap(), alice.roster().unwrap());
    assert_eq!(carol.project_members(&kept).unwrap(), without);
    assert_eq!(
        carol.device().project_epoch(&kept).unwrap(),
        alice.device().project_epoch(&kept).unwrap()
    );

    // What the server did not take waits, and is said to who asks for it to go.
    assert!(alice.outbox_len() > 0);
    let said = alice.flush().await.unwrap_err();
    assert!(matches!(&said, Error::Client(e) if e.code() == Some("quota")));
    let team = alice.client().team();
    let app = w.server.server.app();
    let more = Some(8 << 20);
    assert!(app.store.set_team_quota(team, more).await.unwrap());
    app.server.reload(app).await;
    alice.sync().await.unwrap();
    assert_eq!(alice.outbox_len(), 0);
    w.finish().await;
}
