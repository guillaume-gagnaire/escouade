use super::*;
use flate2::read::GzDecoder;

/// An entry written as is: its name never checked by `tar` (what a forged archive holds).
fn raw(
    b: &mut tar::Builder<Vec<u8>>,
    name: &str,
    kind: tar::EntryType,
    data: &[u8],
    link: Option<&str>,
) {
    let mut h = tar::Header::new_old();
    {
        let old = h.as_old_mut();
        old.name[..name.len()].copy_from_slice(name.as_bytes());
        if let Some(l) = link {
            old.linkname[..l.len()].copy_from_slice(l.as_bytes());
        }
    }
    h.set_entry_type(kind);
    h.set_size(data.len() as u64);
    h.set_mode(if kind == tar::EntryType::Directory {
        0o755
    } else {
        0o644
    });
    h.set_mtime(1_700_000_000);
    h.set_cksum();
    b.append(&h, data).unwrap();
}

fn dir(b: &mut tar::Builder<Vec<u8>>, name: &str) {
    raw(b, name, tar::EntryType::Directory, b"", None);
}

fn file(b: &mut tar::Builder<Vec<u8>>, name: &str, data: &[u8]) {
    raw(b, name, tar::EntryType::Regular, data, None);
}

/// A tar beginning as a server's backup (its data folder, its state), then `more`.
fn forged(more: impl FnOnce(&mut tar::Builder<Vec<u8>>)) -> Vec<u8> {
    let mut b = tar::Builder::new(Vec::new());
    dir(&mut b, "home/.escouade/");
    file(&mut b, "home/.escouade/state.json", b"{\"projects\":[]}");
    more(&mut b);
    b.into_inner().unwrap()
}

fn places() -> (tempfile::TempDir, PathBuf, PathBuf) {
    let d = tempfile::tempdir().unwrap();
    let home = d.path().join("home");
    let data = home.join(".escouade");
    std::fs::create_dir_all(&data).unwrap();
    (d, home, data)
}

fn refused_for(bytes: &[u8], home: &Path, data: &Path) -> String {
    let e = verify(bytes, home, data).unwrap_err();
    assert!(e.contains("refusée") || e.contains("refused"), "{e}");
    e
}

#[test]
fn dangerous_names_links_and_kinds_are_refused_before_anything_is_written() {
    let (_d, home, data) = places();
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("..", forged(|b| file(b, "home/../../etc/passwd", b"x"))),
        ("absolu", forged(|b| file(b, "/etc/passwd", b"x"))),
        ("ni sous home", forged(|b| file(b, "etc/passwd", b"x"))),
        (
            "lien qui remonte",
            forged(|b| {
                raw(
                    b,
                    "home/.claude/l",
                    tar::EntryType::Symlink,
                    b"",
                    Some("../../../etc"),
                )
            }),
        ),
        (
            "lien absolu hors du home",
            forged(|b| {
                raw(
                    b,
                    "home/.ssh/k",
                    tar::EntryType::Symlink,
                    b"",
                    Some("/etc/shadow"),
                )
            }),
        ),
        (
            "sous un lien",
            forged(|b| {
                raw(
                    b,
                    "home/.claude/in",
                    tar::EntryType::Symlink,
                    b"",
                    Some("projects"),
                );
                file(b, "home/.claude/in/x", b"x");
            }),
        ),
        (
            "lien dur",
            forged(|b| {
                raw(
                    b,
                    "home/.claude/h",
                    tar::EntryType::Link,
                    b"",
                    Some("home/.escouade/state.json"),
                )
            }),
        ),
        (
            "périphérique",
            forged(|b| raw(b, "home/.claude/dev", tar::EntryType::Char, b"", None)),
        ),
        (
            "hors du home, d'aucun projet",
            forged(|b| file(b, "outside/srv/x/a", b"x")),
        ),
    ];
    for (why, bytes) in cases {
        let e = refused_for(&bytes, &home, &data);
        assert!(!e.is_empty(), "{why}");
    }
    // Not a backup of a server: its first entry is not a folder, or no state.
    let mut b = tar::Builder::new(Vec::new());
    file(&mut b, "home/a", b"x");
    refused_for(&b.into_inner().unwrap(), &home, &data);
    let mut b = tar::Builder::new(Vec::new());
    dir(&mut b, "home/.escouade/");
    refused_for(&b.into_inner().unwrap(), &home, &data);
}

#[test]
fn a_link_inside_the_home_and_a_project_out_of_it_are_taken() {
    let (d, home, data) = places();
    let srv = d.path().join("srv");
    std::fs::create_dir_all(&srv).unwrap();
    let project = srv.join("q");
    let state =
        serde_json::json!({ "projects": [{ "path": project.to_string_lossy() }] }).to_string();
    let mut b = tar::Builder::new(Vec::new());
    dir(&mut b, "home/.escouade/");
    file(&mut b, "home/.escouade/state.json", state.as_bytes());
    dir(&mut b, "home/.claude/");
    raw(
        &mut b,
        "home/.claude/l",
        tar::EntryType::Symlink,
        b"",
        Some("../.ssh"),
    );
    let outside = crate::server::backup::archive_name(&home, &project);
    #[cfg(not(windows))]
    {
        dir(&mut b, &format!("{outside}/"));
        file(&mut b, &format!("{outside}/a.rs"), b"fn a() {}");
    }
    let bytes = b.into_inner().unwrap();
    let plan = verify(bytes.as_slice(), &home, &data).unwrap();
    assert_eq!(plan.report.links, 1);
    assert_eq!(plan.report.projects, 1);
    assert_eq!(plan.report.harnesses, vec![".claude".to_string()]);
    #[cfg(not(windows))]
    {
        assert_eq!(plan.report.outside, vec![outside.clone()]);
        // Its folder there already: the server would not be new.
        std::fs::create_dir_all(&project).unwrap();
        let e = verify(bytes.as_slice(), &home, &data).unwrap_err();
        assert!(e.contains("existe déjà") || e.contains("already"), "{e}");
    }
    let _ = outside;
}

fn backup_of(home: &Path, data: &Path) -> Vec<u8> {
    let ps = crate::server::backup::parts(home, data, &[], false);
    let (_, gz) = crate::server::backup::archive(Vec::new(), data, &ps, &[]).unwrap();
    gz
}

fn write(path: &Path, text: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A server of before, backed up: its state, a device, an account; then the new one, its own device and journal.
fn old_and_new() -> (tempfile::TempDir, PathBuf, PathBuf, Vec<u8>) {
    let d = tempfile::tempdir().unwrap();
    let before = d.path().join("before");
    let bdata = before.join(".escouade");
    write(
        &bdata.join("state.json"),
        "{\"projects\":[{\"path\":\"/x\"}]}",
    );
    write(
        &bdata.join("remote-devices.json"),
        "[{\"id\":\"old\",\"name\":\"Ancien\",\"createdAt\":1}]",
    );
    write(
        &bdata.join("secrets.json"),
        "{\"remote-device-old\":\"t-old\",\"k\":\"v\"}",
    );
    write(
        &before.join(".claude").join(".credentials.json"),
        "{\"old\":true}",
    );
    write(&before.join(".config").join("gh").join("hosts.yml"), "old");
    let gz = backup_of(&before, &bdata);

    let home = d.path().join("home");
    let data = home.join(".escouade");
    write(&data.join("state.json"), "{\"projects\":[]}");
    write(
        &data.join("remote-devices.json"),
        "[{\"id\":\"new\",\"name\":\"Portable\",\"createdAt\":2}]",
    );
    write(
        &data.join("secrets.json"),
        "{\"remote-device-new\":\"t-new\"}",
    );
    write(
        &data.join(crate::server::admin::JOURNAL),
        "{\"event\":\"restore-start\"}\n",
    );
    write(&home.join(".claude").join("fresh.txt"), "new");
    write(&home.join(".config").join("other").join("x"), "kept");
    (d, home, data, gz)
}

fn receive(data: &Path, home: &Path, gz: &[u8]) -> Result<Report, String> {
    let id = start(data, gz.len() as u64, "Portable")?;
    for chunk in gz.chunks(1000) {
        write_chunk(data, &id, chunk)?;
    }
    finish(data, home, &id)
}

fn write_chunk(data: &Path, id: &str, chunk: &[u8]) -> Result<u64, String> {
    super::write(data, id, chunk)
}

#[test]
fn a_backup_is_checked_written_apart_switched_at_the_start_then_confirmed() {
    let (_d, home, data, gz) = old_and_new();
    let report = receive(&data, &home, &gz).unwrap();
    assert!(report.files >= 5, "{report:?}");
    assert_eq!(report.projects, 1);
    assert!(report.harnesses.contains(&".claude".to_string()));
    // Nothing live touched yet: written apart, the archive gone.
    assert_eq!(
        std::fs::read_to_string(home.join(".claude").join("fresh.txt")).unwrap(),
        "new"
    );
    assert!(staging(&data)
        .join(TREE)
        .join("home")
        .join(".claude")
        .exists());
    assert!(!staging(&data).join(ARCHIVE).exists());
    assert!(check(&data, 0, 0).pending);
    assert!(start(&data, 10, "x").is_err(), "one ready at a time");

    // The start: switched, the new device and the journal kept.
    let said = on_start(&data);
    assert!(said[0].contains("switched"), "{said:?}");
    let state = std::fs::read_to_string(data.join("state.json")).unwrap();
    assert!(state.contains("/x"), "{state}");
    assert!(home.join(".claude").join(".credentials.json").exists());
    assert!(
        !home.join(".claude").join("fresh.txt").exists(),
        "a part replaced whole, never mixed"
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".config").join("gh").join("hosts.yml")).unwrap(),
        "old"
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".config").join("other").join("x")).unwrap(),
        "kept",
        "a folder made only for a part merges"
    );
    let devices = std::fs::read_to_string(data.join("remote-devices.json")).unwrap();
    assert!(
        devices.contains("\"old\"") && devices.contains("\"new\""),
        "{devices}"
    );
    let secrets = std::fs::read_to_string(data.join("secrets.json")).unwrap();
    assert!(
        secrets.contains("t-new") && secrets.contains("t-old"),
        "{secrets}"
    );
    let journal = std::fs::read_to_string(data.join(crate::server::admin::JOURNAL)).unwrap();
    assert!(journal.contains("restore-start"), "{journal}");
    assert!(
        old_dir(&data).join("0").join("state.json").exists(),
        "the folders of before kept"
    );

    // It served: confirmed, the folders of before removed.
    confirm(&data);
    let o = outcome(&data).unwrap();
    assert_eq!(o.outcome, "restored");
    assert_eq!(o.by, "Portable");
    assert_eq!(o.devices_kept, 1);
    let journal = std::fs::read_to_string(data.join(crate::server::admin::JOURNAL)).unwrap();
    assert!(journal.contains("\"event\":\"restore\""), "{journal}");
    for _ in 0..50 {
        if !old_dir(&data).exists() && !staging(&data).exists() {
            break;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    assert!(!old_dir(&data).exists());
    assert!(!staging(&data).exists());
    assert!(on_start(&data).is_empty());
}

#[test]
fn a_restored_server_that_never_served_is_undone_at_the_next_start() {
    let (_d, home, data, gz) = old_and_new();
    receive(&data, &home, &gz).unwrap();
    on_start(&data);
    assert!(std::fs::read_to_string(data.join("state.json"))
        .unwrap()
        .contains("/x"));
    // No confirm: the next start undoes it.
    let said = on_start(&data);
    assert!(said[0].contains("undone"), "{said:?}");
    assert_eq!(
        std::fs::read_to_string(data.join("state.json")).unwrap(),
        "{\"projects\":[]}"
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".claude").join("fresh.txt")).unwrap(),
        "new"
    );
    assert!(!home.join(".claude").join(".credentials.json").exists());
    assert!(!home.join(".config").join("gh").exists());
    let o = outcome(&data).unwrap();
    assert_eq!(o.outcome, "undone");
    assert!(o.error.is_some());
    assert!(!old_dir(&data).exists());
    assert!(!staging(&data).exists());
    // Undone again by a cut: nothing of before is lost.
    assert!(on_start(&data).is_empty());
    assert_eq!(
        std::fs::read_to_string(home.join(".claude").join("fresh.txt")).unwrap(),
        "new"
    );
}

#[test]
fn a_refused_archive_leaves_nothing_apart_and_the_size_said_bounds_it() {
    let (_d, home, data) = places();
    let mut gz = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
    gz.write_all(&forged(|b| file(b, "home/../../x", b"x")))
        .unwrap();
    let gz = gz.finish().unwrap();
    let e = receive(&data, &home, &gz).unwrap_err();
    assert!(e.contains(".."), "{e}");
    assert!(!staging(&data).exists());
    assert!(on_start(&data).is_empty());

    let id = start(&data, 4, "x").unwrap();
    assert!(write_chunk(&data, &id, b"12345").is_err());
    cancel(&data, &id).unwrap();
    assert!(!staging(&data).exists());
    assert!(write_chunk(&data, &id, b"1").is_err());
}

#[test]
fn a_new_server_alone_is_restored() {
    let (_d, _home, data) = places();
    let c = check(&data, 0, 0);
    assert!(c.fresh && refusal(&c).is_none());
    let c = check(&data, 2, 0);
    assert!(!c.fresh);
    let why = refusal(&c).unwrap();
    assert!(why.contains("neuf") || why.contains("new"), "{why}");
    assert!(refusal(&check(&data, 0, 1)).is_some());
}

#[test]
fn the_tree_written_apart_holds_what_the_archive_had() {
    let (_d, home, data, gz) = old_and_new();
    let mut tar = Vec::new();
    GzDecoder::new(gz.as_slice()).read_to_end(&mut tar).unwrap();
    let plan = verify(tar.as_slice(), &home, &data).unwrap();
    let tree = staging(&data).join(TREE);
    extract(tar.as_slice(), &tree).unwrap();
    let us = units(&tree, &plan, &home, &data);
    assert_eq!(us[0].to, data);
    assert!(us.iter().any(|u| u.to == home.join(".claude")));
    assert!(us.iter().any(|u| u.to == home.join(".config").join("gh")));
    assert!(!us.iter().any(|u| u.to == home.join(".config")));
}
