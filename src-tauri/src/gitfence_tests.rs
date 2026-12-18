//! The app's git in the folder of a fenced agent (SR8C-02): what is said of a remote, and nothing said where the barrier
//! does not apply.

use super::*;

#[test]
fn a_remote_of_this_machine_is_told_apart() {
    for local in [
        "D:/remotes/p.git",
        r"C:\remotes\p.git",
        "file:///D:/remotes/p.git",
        "/srv/git/p.git",
        "../p.git",
        r"\\serveur\partage\p.git",
    ] {
        assert!(is_local_url(local), "{local}");
    }
    for remote in [
        "https://example.invalid/p.git",
        "ssh://git@example.invalid/p.git",
        "git@example.invalid:team/p.git",
        "example.invalid:p.git",
    ] {
        assert!(!is_local_url(remote), "{remote}");
    }
}

/// Without the barrier (no private project, or elsewhere than Windows), the core says nothing of the app's git: it runs
/// as it always did.
#[tokio::test]
async fn without_the_barrier_the_app_s_git_is_as_it_was() {
    let h = crate::core_tests::harness("gitfence-without");
    let dir = h.dir.join("repo");
    std::fs::create_dir_all(&dir).unwrap();
    let cwd = dir.to_string_lossy().into_owned();
    assert_eq!(h.core.git_guard(&cwd, &["status"]), None);
    assert_eq!(h.core.git_guard(&cwd, &["push", "origin", "main"]), None);
    // A test asks for the barrier, but no project is private.
    h.core
        .barrier_forced
        .store(true, std::sync::atomic::Ordering::Relaxed);
    assert_eq!(h.core.git_guard(&cwd, &["status"]), None);
    h.core.stop_for_good();
}
