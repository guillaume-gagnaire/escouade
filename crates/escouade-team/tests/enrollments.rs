//! The enrolment tokens of a team, read and cancelled by its administrators (an invitation given then regretted, by
//! whoever made it). On SQLite, and on PostgreSQL when `ESCOUADE_TEST_POSTGRES_URL` is set.

mod common;

use common::*;
use escouade_team::crypto::Role;

both!(an_administrator_lists_and_cancels_the_tokens);

async fn an_administrator_lists_and_cancels_the_tokens(b: Backend) {
    let w = World::on(&b).await;
    let (pa, pb) = (w.place(), w.place());
    let mut alice = w.create(&pa, member(1)).await;
    let bob = w.join(&mut alice, &pb, member(2), Role::Member).await;
    let (first, second) = ([7; 32], [8; 32]);
    for hash in [first, second] {
        alice.client().register_token(hash, 600).await.unwrap();
    }
    let listed = alice.client().enrollments().await.unwrap();
    // The token Bob came with served: it is no longer told.
    assert_eq!(listed.len(), 2);
    for token in &listed {
        assert!(token.token_hash == first || token.token_hash == second);
        assert_eq!(token.by.as_deref(), Some(&alice.client().device()[..]));
        assert!(token.expires_at.unwrap() > token.created_at);
    }
    assert!(alice.client().cancel_enrollment(&first).await.unwrap());
    assert!(!alice.client().cancel_enrollment(&first).await.unwrap());
    let left = alice.client().enrollments().await.unwrap();
    assert_eq!(left.len(), 1);
    assert_eq!(left[0].token_hash, second);
    // Not a member's.
    let refused = bob.client().enrollments().await.unwrap_err();
    assert_eq!(refused.status(), Some(403));
    let refused = bob.client().cancel_enrollment(&second).await.unwrap_err();
    assert_eq!(refused.status(), Some(403));
    w.finish().await;
}
