//! ESC-40 on what only the 2.3 runs of git (ESC-68): the settings read and written outside of tokio (the gate of
//! `escouade-server`, the identity a received project takes, the name the team sees), the clones of a team's
//! projects, the reads of every project at once (the team's projects, the proposals of the features). A git the
//! system could not start is started again there too, and the reads in the background take their turns.
//!
//! The failing git is the fake one of `gitfail_tests` (`examples/fake_git.rs`, `git::FAKE_GIT`).

use crate::core_tests::{git, harness};
use crate::git as g;
use crate::gitfail_tests::{fake_git, make_git_fail, not_started_said, Failing, RealGitBack, FAKE};
use crate::paths::test_dir;
use std::path::Path;
use std::time::{Duration, Instant};

/// From now on, git does what the fake git's `mode` says.
fn fake_mode(mode: String) -> RealGitBack {
    *g::FAKE_GIT.lock().unwrap() = Some((fake_git(), vec![(FAKE.to_string(), mode)]));
    RealGitBack
}

/// A repository whose `user.name` is `t`.
fn named_repo(dir: &Path) -> String {
    let r = dir.join("repo");
    std::fs::create_dir_all(&r).unwrap();
    git(&r, &["init", "-q", "-b", "main"]);
    git(&r, &["config", "user.name", "t"]);
    r.to_string_lossy().to_string()
}

fn printed(out: &std::io::Result<std::process::Output>) -> String {
    match out {
        Ok(o) => String::from_utf8_lossy(&o.stdout).trim().to_string(),
        Err(e) => format!("Err({e})"),
    }
}

#[test]
fn a_setting_read_outside_of_tokio_is_started_again_when_git_did_not_start() {
    let dir = test_dir("gitfail23-blocking");
    let r = named_repo(&dir);
    let args = ["-C", r.as_str(), "config", "--get", "user.name"];
    // The real git, by `-C` or in its folder.
    assert_eq!(printed(&g::blocking_output(None, &args, true)), "t");
    assert_eq!(
        printed(&g::blocking_output(
            Some(Path::new(&r)),
            &["config", "--get", "user.name"],
            true
        )),
        "t"
    );
    // A git that cannot be launched at all: said, never a panic.
    {
        let _back = make_git_fail(Failing::CannotLaunch, &dir);
        assert!(g::blocking_output(None, &args, true).is_err());
    }
    // Only Windows tells a process that did not start by its exit status (`gitfail_tests`).
    if cfg!(windows) {
        let marker = dir.join("not-started-once");
        {
            let _back = fake_mode(format!("once:{}", marker.display()));
            assert_eq!(printed(&g::blocking_output(None, &args, true)), "t");
            assert!(marker.exists(), "it did not start the first time");
        }
        // Never started: tried three times (two waits), then its status says why.
        let _back = fake_mode("exit:c0000142".into());
        let started = Instant::now();
        let out = g::blocking_output(None, &args, true).unwrap();
        assert_eq!(g::start_failure(out.status), Some(0xc000_0142));
        assert!(
            started.elapsed() >= Duration::from_millis(30),
            "{:?}",
            started.elapsed()
        );
    }
}

/// A bare repository of one commit, and the `-c` that clones `url` (no network) from it.
fn remote_for(dir: &Path, url: &str) -> String {
    let work = dir.join("work");
    std::fs::create_dir_all(&work).unwrap();
    git(&work, &["init", "-q", "-b", "main"]);
    git(&work, &["config", "user.email", "t@t"]);
    git(&work, &["config", "user.name", "t"]);
    git(&work, &["config", "commit.gpgsign", "false"]);
    std::fs::write(work.join("a.txt"), "a\n").unwrap();
    git(&work, &["add", "-A"]);
    git(&work, &["commit", "-qm", "un"]);
    let bare = dir.join("api.git");
    git(
        dir,
        &[
            "clone",
            "-q",
            "--bare",
            &work.to_string_lossy(),
            &bare.to_string_lossy(),
        ],
    );
    let path = bare.to_string_lossy().replace('\\', "/");
    let file = if path.starts_with('/') {
        format!("file://{path}")
    } else {
        format!("file:///{path}")
    };
    format!("url.{file}.insteadOf={url}")
}

#[tokio::test]
async fn a_team_clone_whose_git_did_not_start_is_started_again_and_said_as_such() {
    use crate::team_projects::{clone_followed, clone_one};
    let dir = test_dir("gitfail23-clone");
    let url = "https://git.example.test/acme/api.git";
    let config = vec![remote_for(&dir, url)];
    let a = escouade_team::catalog::address(url).unwrap();
    // The real git clones, the two ways.
    clone_one(&a, "", &dir.join("one"), &config).await.unwrap();
    clone_followed(&a, &dir.join("followed"), &config, |_| {})
        .await
        .unwrap();
    // A git that cannot be launched: no « access refused », the reason said.
    {
        let _back = make_git_fail(Failing::CannotLaunch, &dir);
        let (access, said) = clone_one(&a, "", &dir.join("never"), &config)
            .await
            .unwrap_err();
        assert!(!access, "{said}");
        let (access, said) = clone_followed(&a, &dir.join("never2"), &config, |_| {})
            .await
            .unwrap_err();
        assert!(!access, "{said}");
    }
    if !cfg!(windows) {
        return;
    }
    // Did not start the first time: started again, and cloned.
    let marker = dir.join("not-started-once");
    {
        let _back = fake_mode(format!("once:{}", marker.display()));
        clone_one(&a, "", &dir.join("again"), &config)
            .await
            .unwrap();
        assert!(marker.exists());
        assert!(dir.join("again").join(".git").exists());
    }
    std::fs::remove_file(&marker).unwrap();
    {
        let _back = fake_mode(format!("once:{}", marker.display()));
        clone_followed(&a, &dir.join("again2"), &config, |_| {})
            .await
            .unwrap();
        assert!(marker.exists());
        assert!(dir.join("again2").join(".git").exists());
    }
    // Never started: said as a git that could not start, not as a refused access.
    let _back = fake_mode("exit:c0000142".into());
    let (access, said) = clone_one(&a, "", &dir.join("down"), &config)
        .await
        .unwrap_err();
    assert!(!access && said.contains(&not_started_said()), "{said}");
    let (access, said) = clone_followed(&a, &dir.join("down2"), &config, |_| {})
        .await
        .unwrap_err();
    assert!(!access && said.contains(&not_started_said()), "{said}");
}

#[tokio::test]
async fn the_remotes_of_every_project_read_at_once_take_the_turns_of_the_background() {
    let h = harness("gitfail23-locals");
    let (p, _) = h.project(false).await;
    let projects: Vec<_> = (0..12)
        .map(|i| {
            let mut q = p.clone();
            q.id = format!("p{i}");
            q
        })
        .collect();
    let _back = fake_mode("sleep:300".into());
    g::most_in_flight();
    let started = Instant::now();
    let locals = crate::team_projects::locals(projects).await;
    assert_eq!(locals.len(), 12);
    let most = g::most_in_flight();
    assert!(
        (1..=g::BACKGROUND_READS).contains(&most),
        "{most} git at once"
    );
    // Three rounds of four, not one of twelve.
    assert!(
        started.elapsed() >= Duration::from_millis(800),
        "{:?}",
        started.elapsed()
    );
}

#[tokio::test]
async fn the_proposals_read_the_spec_of_the_projects_in_their_turn_with_the_background() {
    let h = harness("gitfail23-offers");
    let (_, repo) = h.project(false).await;
    {
        let mut s = h.core.settings.read().clone();
        s.features
            .get_or_insert_with(Default::default)
            .set(crate::features::Feature::Docs, false);
        h.core.save_settings(s).unwrap();
    }
    let r = repo.to_string_lossy().to_string();
    let _back = fake_mode("sleep:600".into());
    g::most_in_flight();
    // Four reads in the background hold every turn for 600 ms.
    let held = futures_util::future::join_all((0..g::BACKGROUND_READS).map(|_| {
        let r = r.clone();
        tokio::spawn(async move { g::in_background(g::status(&r)).await })
    }));
    let offer = async {
        tokio::time::sleep(Duration::from_millis(150)).await;
        let started = Instant::now();
        h.core.feature_offer(&[]).await;
        started.elapsed()
    };
    let (_, took) = tokio::join!(held, offer);
    // Its git ran (600 ms), and never beside the four: it waited for a turn. A fifth at once would be one that did not.
    assert!(took >= Duration::from_millis(600), "{took:?}");
    let most = g::most_in_flight();
    assert_eq!(most, g::BACKGROUND_READS, "{most} git at once ({took:?})");
}

/// Every git of Escouade goes through `escouade_model::git` (`command`, `blocking_output`): a git started by hand
/// would miss the start again of a git that did not start and the turns of the background (ESC-40, ESC-68). The only
/// exception is the crate published for the plugins (`escouade-acp`), which knows no `escouade-model`: its git has
/// no console and a time limit.
#[test]
fn no_git_of_escouade_is_started_by_hand() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap();
    let allowed = [
        "crates/escouade-model/src/git.rs",
        "crates/escouade-acp/src/git.rs",
    ];
    let mut by_hand = Vec::new();
    let mut seen = 0;
    let mut dirs = vec![root.join("src-tauri").join("src")];
    for c in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        dirs.push(c.path().join("src"));
    }
    while let Some(d) = dirs.pop() {
        let Ok(entries) = std::fs::read_dir(&d) else {
            continue;
        };
        for e in entries.flatten() {
            let p = e.path();
            let name = p.file_name().unwrap().to_string_lossy().to_string();
            if p.is_dir() {
                if name != "tests" {
                    dirs.push(p);
                }
                continue;
            }
            if !name.ends_with(".rs") || name.ends_with("_tests.rs") || name == "tests.rs" {
                continue;
            }
            let text = std::fs::read_to_string(&p).unwrap();
            seen += 1;
            // The code before the file's tests (`#[cfg(test)]` and a `mod`, `pub(crate) mod`… on the next line).
            let lines: Vec<&str> = text.lines().collect();
            let end = lines
                .windows(2)
                .position(|w| {
                    let next = w[1].trim_start();
                    let next = next
                        .strip_prefix("pub(crate) ")
                        .or_else(|| next.strip_prefix("pub "))
                        .unwrap_or(next);
                    w[0].trim() == "#[cfg(test)]" && next.starts_with("mod ")
                })
                .unwrap_or(lines.len());
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            for (n, l) in lines[..end].iter().enumerate() {
                let by_hand_git =
                    l.contains("Command::new(\"git\")") || l.contains("Command::new(\"git.exe\")");
                if by_hand_git
                    && !allowed.contains(&rel.as_str())
                    && !l.trim_start().starts_with("//")
                {
                    by_hand.push(format!("{rel}:{}: {}", n + 1, l.trim()));
                }
            }
        }
    }
    assert!(seen > 500, "{seen} files read: the sources were not found");
    assert!(
        by_hand.is_empty(),
        "git started by hand:\n{}",
        by_hand.join("\n")
    );
}
