//! Réglages › Clés SSH (ESC-4): the keys (generated, imported, deleted; the private half never returned), the known
//! hosts (the fingerprints shown before anything is written), Escouade's block of `~/.ssh/config` (the user's lines
//! untouched), « Tester » judged, and the journal without a key.

use crate::sshkeys::*;
use std::path::Path;

fn dir() -> tempfile::TempDir {
    tempfile::tempdir().unwrap()
}

#[test]
fn a_generated_key_is_ed25519_its_private_half_never_returned() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    let key = generate(&ssh, "deploy", "escouade@serveur", &[]).unwrap();
    assert_eq!(key.kind, "ed25519");
    assert!(key.private);
    assert!(
        key.public.starts_with("ssh-ed25519 AAAAC3NzaC1lZDI1NTE5"),
        "{}",
        key.public
    );
    assert!(key.public.ends_with(" escouade@serveur"));
    assert!(key.fingerprint.starts_with("SHA256:"));
    // What the API returns holds no private key.
    let json = serde_json::to_string(&key).unwrap();
    assert!(!json.contains("PRIVATE"), "{json}");
    let private = std::fs::read_to_string(ssh.join("deploy")).unwrap();
    assert!(private.starts_with("-----BEGIN OPENSSH PRIVATE KEY-----"));
    let body: String = private
        .lines()
        .filter(|l| !l.starts_with("-----"))
        .collect();
    assert!(!json.contains(&body[40..80]), "{json}");
    // The file is the owner's alone.
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(ssh.join("deploy"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
        let mode = std::fs::metadata(&ssh).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o700);
    }
    // Read back as an import would: its public half is the same, it is not under a passphrase.
    assert_eq!(
        judge(&private).unwrap(),
        Pasted::OpenSsh {
            public: key.public.clone()
        }
    );
    // A second key of the same name is refused, the first kept.
    assert_eq!(
        generate(&ssh, "deploy", "", &[]),
        Err(Error::Exists("deploy".into()))
    );
    assert_eq!(list_keys(&ssh, &[]), vec![key]);
}

#[test]
fn a_generated_key_is_one_ssh_keygen_reads() {
    // Against the system's ssh-keygen, when it is there: the same public key and fingerprint.
    let Ok(probe) = std::process::Command::new("ssh-keygen").arg("-?").output() else {
        eprintln!("no ssh-keygen here: skipped");
        return;
    };
    let _ = probe;
    let d = dir();
    let ssh = d.path().join(".ssh");
    let key = generate(&ssh, "k", "c", &[]).unwrap();
    let out = std::process::Command::new("ssh-keygen")
        .args(["-y", "-P", "", "-f"])
        .arg(ssh.join("k"))
        .output()
        .unwrap();
    let said = String::from_utf8_lossy(&out.stdout);
    let err = String::from_utf8_lossy(&out.stderr);
    if err.contains("UNPROTECTED") || err.contains("bad permissions") {
        eprintln!("ssh-keygen refuses the temporary folder's permissions here: skipped");
        return;
    }
    assert!(out.status.success(), "{err}");
    let theirs: Vec<&str> = said.split_whitespace().take(2).collect();
    let ours: Vec<&str> = key.public.split_whitespace().take(2).collect();
    assert_eq!(theirs, ours);
    let out = std::process::Command::new("ssh-keygen")
        .args(["-l", "-f"])
        .arg(ssh.join("k.pub"))
        .output()
        .unwrap();
    assert!(String::from_utf8_lossy(&out.stdout).contains(&key.fingerprint));
}

#[test]
fn bad_names_are_refused() {
    let d = dir();
    for name in [
        "",
        "../x",
        "a b",
        ".hidden",
        "-oProxy",
        "config",
        "known_hosts",
        "k.pub",
        "a/b",
    ] {
        assert_eq!(
            generate(d.path(), name, "", &[]),
            Err(Error::BadName),
            "{name}"
        );
    }
}

/// An OpenSSH private key of the test's, under a passphrase (`ssh-keygen -t ed25519 -N secret`): only its header is
/// read, so its body may be short.
fn encrypted_key() -> String {
    use base64::Engine as _;
    let mut all = b"openssh-key-v1\0".to_vec();
    for s in [
        &b"aes256-ctr"[..],
        b"bcrypt",
        b"\0\0\0\x10saltsaltsaltsalt\0\0\0\x10",
    ] {
        all.extend_from_slice(&(s.len() as u32).to_be_bytes());
        all.extend_from_slice(s);
    }
    all.extend_from_slice(&1u32.to_be_bytes());
    format!(
        "-----BEGIN OPENSSH PRIVATE KEY-----\n{}\n-----END OPENSSH PRIVATE KEY-----\n",
        base64::engine::general_purpose::STANDARD.encode(all)
    )
}

#[test]
fn an_imported_key_is_written_0600_and_one_under_a_passphrase_refused() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    // A key made elsewhere, pasted with Windows's line ends.
    let (text, public) = openssh_ed25519(&[7u8; 32], "laptop");
    let pasted = text.replace('\n', "\r\n");
    let key = import(&ssh, "imported", &pasted, &[]).unwrap();
    assert_eq!(key.public, public);
    assert_eq!(key.comment, "laptop");
    let written = std::fs::read_to_string(ssh.join("imported")).unwrap();
    assert_eq!(written, text, "written as it was, its line ends ssh's");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(ssh.join("imported"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(mode & 0o777, 0o600);
    }
    assert!(!serde_json::to_string(&key).unwrap().contains("PRIVATE"));
    // Under a passphrase: refused, nothing written.
    assert_eq!(
        import(&ssh, "locked", &encrypted_key(), &[]),
        Err(Error::Encrypted)
    );
    assert!(!ssh.join("locked").exists());
    let pem = "-----BEGIN RSA PRIVATE KEY-----\nProc-Type: 4,ENCRYPTED\nDEK-Info: AES-128-CBC,00\n\nAAAA\n-----END RSA PRIVATE KEY-----\n";
    assert_eq!(import(&ssh, "locked", pem, &[]), Err(Error::Encrypted));
    assert_eq!(
        import(
            &ssh,
            "locked",
            "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----\n",
            &[]
        ),
        Err(Error::Encrypted)
    );
    // Not a key: refused.
    assert_eq!(
        import(&ssh, "x", "ssh-ed25519 AAAA… a public key", &[]),
        Err(Error::NotAKey)
    );
    assert!(
        Error::Encrypted.text().contains("phrase de passe")
            || Error::Encrypted.text().contains("passphrase")
    );
}

#[test]
fn a_key_is_deleted_with_its_public_half_unless_a_host_uses_it() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    generate(&ssh, "deploy", "", &[]).unwrap();
    let host = HostEntry {
        alias: "gh".into(),
        host_name: "github.com".into(),
        key: Some("deploy".into()),
        ..Default::default()
    };
    assert_eq!(
        list_keys(&ssh, std::slice::from_ref(&host))[0].used_by,
        vec!["gh".to_string()]
    );
    assert_eq!(
        delete(&ssh, "deploy", std::slice::from_ref(&host)),
        Err(Error::InUse(vec!["gh".into()]))
    );
    delete(&ssh, "deploy", &[]).unwrap();
    assert!(!ssh.join("deploy").exists() && !ssh.join("deploy.pub").exists());
    assert_eq!(
        delete(&ssh, "deploy", &[]),
        Err(Error::Missing("deploy".into()))
    );
}

/// A host's key line as `ssh-keyscan` writes it, and its fingerprint.
fn host_key(field: &str, seed: u8) -> (String, String) {
    let (_, public) = openssh_ed25519(&[seed; 32], "");
    let (_, blob, _) = parse_public(&public).unwrap();
    (format!("{field} {public}"), fingerprint(&blob))
}

#[test]
fn a_host_s_keys_are_shown_before_anything_is_written_then_written_as_shown() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    // The user's own lines, kept.
    std::fs::write(
        ssh.join("known_hosts"),
        "# mine\nother.example ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIBERERERERERERERERERERERERERERERERERERERERER\n",
    )
    .unwrap();
    let (line, fp) = host_key("[git.test.internal]:2222", 3);
    let output = format!("# git.test.internal:2222 SSH-2.0-OpenSSH_9.6\n{line}\nnoise\n");
    let lines = parse_scan(&output, &host_field("git.test.internal", 2222));
    assert_eq!(lines.len(), 1);
    let scan = hold_scan(&ssh, "git.test.internal", 2222, lines, false);
    assert_eq!(scan.keys[0].fingerprint, fp);
    assert_eq!(scan.keys[0].state, "new");
    assert_eq!(scan.keys[0].published, None);
    // Nothing written before « Accepter ».
    assert_eq!(list_known(&ssh).len(), 1);
    let (field, written) = accept_scan(&scan.id).unwrap();
    assert_eq!(field, "[git.test.internal]:2222");
    assert_eq!(written, vec![fp.clone()]);
    let known = list_known(&ssh);
    assert_eq!(known.len(), 2);
    assert_eq!(known[1].hosts, "[git.test.internal]:2222");
    assert_eq!(known[1].fingerprint, fp);
    assert!(std::fs::read_to_string(ssh.join("known_hosts"))
        .unwrap()
        .starts_with("# mine\nother.example "));
    // A scan is accepted once.
    assert_eq!(accept_scan(&scan.id), Err(Error::NoScan));
    // Read again: known. Another key of the same kind: changed, and accepting it takes the old one out.
    let again = hold_scan(
        &ssh,
        "git.test.internal",
        2222,
        parse_scan(&line, "[git.test.internal]:2222"),
        false,
    );
    assert_eq!(again.keys[0].state, "known");
    let (line2, fp2) = host_key("[git.test.internal]:2222", 4);
    let changed = hold_scan(
        &ssh,
        "git.test.internal",
        2222,
        parse_scan(&line2, "[git.test.internal]:2222"),
        false,
    );
    assert_eq!(changed.keys[0].state, "changed");
    accept_scan(&changed.id).unwrap();
    let known = list_known(&ssh);
    assert_eq!(known.len(), 2);
    assert_eq!(known[1].fingerprint, fp2);
    // « Retirer »: by its place and its fingerprint; a stale one refused.
    let at = known[1].line;
    assert_eq!(at, 2, "its line in the file, the comment counted");
    assert!(remove_known(&ssh, at, &fp).is_err());
    assert_eq!(
        remove_known(&ssh, at, &fp2).unwrap(),
        "[git.test.internal]:2222"
    );
    assert_eq!(list_known(&ssh).len(), 1);
}

#[test]
fn github_s_published_fingerprints_are_compared() {
    let d = dir();
    let scan = hold_scan(
        d.path(),
        "github.com",
        22,
        parse_scan(&host_key("github.com", 9).0, "github.com"),
        false,
    );
    assert_eq!(scan.published_by.as_deref(), Some("GitHub"));
    assert!(scan
        .published_page
        .unwrap()
        .starts_with("https://docs.github.com/"));
    assert_eq!(
        scan.keys[0].published,
        Some(false),
        "a key GitHub does not publish"
    );
    // GitHub's real ed25519 host key.
    let real = "github.com ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIOMqqnkVzrm0SdG6UOoqKLsabgH5C9okWi0dh2l9GKJl";
    let scan = hold_scan(
        d.path(),
        "github.com",
        22,
        parse_scan(real, "github.com"),
        false,
    );
    assert_eq!(
        scan.keys[0].fingerprint,
        "SHA256:+DiY3wvvV6TuJJhbpZisF/zLDA0zPMSvHdkr4UvCOqU"
    );
    assert_eq!(scan.keys[0].published, Some(true));
}

#[test]
fn hosts_and_targets_are_never_options() {
    for bad in ["-oProxyCommand=x", "a b", "a;b", "", "a\nb"] {
        assert!(!valid_host(bad), "{bad}");
        assert!(!valid_target(bad), "{bad}");
    }
    assert!(valid_target("git@github.com"));
    assert!(!valid_target("-l@github.com"));
    assert!(valid_host("10.0.0.5"));
}

const USERS: &str =
    "# my own config\nServerAliveInterval 30\n\nHost bastion\n  HostName 203.0.113.7\n  User me\n";

fn entry(alias: &str) -> HostEntry {
    HostEntry {
        alias: alias.into(),
        host_name: "gitlab.acme.internal".into(),
        port: Some(2222),
        user: Some("git".into()),
        key: Some("deploy".into()),
        proxy_jump: Some("bastion".into()),
        private_network: false,
    }
}

#[test]
fn the_config_is_written_in_a_block_of_its_own_the_user_s_lines_untouched() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    std::fs::create_dir_all(&ssh).unwrap();
    std::fs::write(ssh.join("config"), USERS).unwrap();
    write_config(
        &ssh,
        true,
        &[entry("acme")],
        "/usr/bin/escouade-server via %h %p",
    )
    .unwrap();
    let text = std::fs::read_to_string(ssh.join("config")).unwrap();
    assert!(text.starts_with(BLOCK_START), "{text}");
    assert!(
        text.ends_with(USERS),
        "the user's lines after it, as they were: {text}"
    );
    assert!(text.contains("Host acme\n  HostName gitlab.acme.internal\n  Port 2222\n  User git\n  IdentityFile ~/.ssh/deploy\n  IdentitiesOnly yes\n  ProxyJump bastion\n"));
    // The user's global lines after the block still apply to every host.
    assert!(text.contains("Host *\n# <<< Escouade\n"));
    assert_eq!(read_config(&ssh), vec![entry("acme")]);
    // Saved again in place, then a second host; the user's lines still untouched.
    let mut changed = entry("acme");
    changed.proxy_jump = None;
    changed.private_network = true;
    let all = save_entry(&read_config(&ssh), changed.clone(), Some("acme")).unwrap();
    let all = save_entry(&all, entry("other"), None).unwrap();
    write_config(&ssh, true, &all, "/usr/bin/escouade-server via %h %p").unwrap();
    let text = std::fs::read_to_string(ssh.join("config")).unwrap();
    assert!(text.ends_with(USERS));
    assert!(text.contains("  ProxyCommand /usr/bin/escouade-server via %h %p\n"));
    assert_eq!(read_config(&ssh), vec![changed, entry("other")]);
    assert_eq!(text.matches(BLOCK_START).count(), 1);
    // An alias taken is refused.
    assert!(save_entry(&all, entry("other"), None).is_err());
    // Every host taken out: the block goes, the file is the user's again.
    write_config(&ssh, true, &[], "").unwrap();
    assert_eq!(
        std::fs::read_to_string(ssh.join("config")).unwrap(),
        format!("\n{USERS}").trim_start_matches('\n')
    );
}

#[test]
fn the_block_keeps_windows_line_ends_and_a_block_in_the_middle_stays_there() {
    let before = "Host a\r\n  User x\r\n";
    let block = vec![
        BLOCK_START.to_string(),
        "Host b".into(),
        BLOCK_END.to_string(),
    ];
    let once = with_block(before, &block);
    assert!(once.contains("Host b\r\n"));
    assert!(once.ends_with(before));
    // A block the user moved down: kept where it is.
    let moved = format!("Host first\n{BLOCK_START}\nHost old\n{BLOCK_END}\nHost last\n");
    let out = with_block(
        &moved,
        &[
            BLOCK_START.to_string(),
            "Host new".into(),
            BLOCK_END.to_string(),
        ],
    );
    assert_eq!(
        out,
        format!("Host first\n{BLOCK_START}\nHost new\n{BLOCK_END}\nHost last\n")
    );
}

#[test]
fn a_host_of_the_form_is_checked() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    let key = generate(&ssh, "deploy", "", &[]).unwrap();
    let keys = vec![key];
    assert!(check_entry(&entry("acme"), &keys, false).is_ok());
    let bad = |f: &dyn Fn(&mut HostEntry)| {
        let mut e = entry("acme");
        f(&mut e);
        check_entry(&e, &keys, false).unwrap_err()
    };
    bad(&|e| e.alias = "a b".into());
    bad(&|e| e.alias = "*".into());
    bad(&|e| e.host_name = "h\n  ProxyCommand evil".into());
    bad(&|e| e.user = Some("-oX".into()));
    bad(&|e| e.proxy_jump = Some("b;rm".into()));
    assert_eq!(
        bad(&|e| e.key = Some("none".into())),
        Error::Missing("none".into())
    );
    // Through the gate: without a jump host, and with the gate on.
    let mut through = entry("acme");
    through.proxy_jump = None;
    through.private_network = true;
    assert!(check_entry(&through, &keys, false).is_err());
    assert!(check_entry(&through, &keys, true).is_ok());
    through.proxy_jump = Some("bastion".into());
    assert!(check_entry(&through, &keys, true).is_err());
    // Port 22 and empty fields are none.
    let mut plain = entry("p");
    plain.port = Some(22);
    plain.user = Some("  ".into());
    let checked = check_entry(&plain, &keys, false).unwrap();
    assert_eq!((checked.port, checked.user), (None, None));
}

#[test]
fn a_test_is_said_simply() {
    let gh =
        "Hi octo-cat! You've successfully authenticated, but GitHub does not provide shell access.";
    assert_eq!(
        judge_test(Some(1), "", gh),
        Outcome::Connected {
            account: Some("octo-cat".into())
        }
    );
    assert_eq!(
        judge_test(Some(0), "Welcome to GitLab, @jdoe!", ""),
        Outcome::Connected {
            account: Some("jdoe".into())
        }
    );
    assert_eq!(
        judge_test(
            Some(255),
            "",
            "git@github.com: Permission denied (publickey)."
        ),
        Outcome::KeyRefused { offered: vec![] }
    );
    assert_eq!(
        judge_test(Some(255), "", "No ED25519 host key is known for x and you have requested strict checking.\r\nHost key verification failed."),
        Outcome::UnknownHost
    );
    assert_eq!(
        judge_test(
            Some(255),
            "",
            "ssh: Could not resolve hostname nope: Name or service not known"
        ),
        Outcome::NotFound
    );
    assert_eq!(
        judge_test(
            Some(255),
            "",
            "ssh: connect to host x port 22: Connection refused"
        ),
        Outcome::Unreachable
    );
    assert_eq!(
        judge_test(Some(0), "", ""),
        Outcome::Connected { account: None }
    );
    assert_eq!(judge_test(Some(1), "", "weird"), Outcome::Other);
}

#[test]
fn the_journal_holds_names_and_fingerprints_never_a_key() {
    let d = dir();
    let data = d.path().join("data");
    std::fs::create_dir_all(&data).unwrap();
    let ssh = d.path().join(".ssh");
    let (text, _) = openssh_ed25519(&[5u8; 32], "x");
    let key = import(&ssh, "imported", &text, &[]).unwrap();
    journal(
        &data,
        "import",
        "Poste de test",
        serde_json::json!({ "name": key.name, "fingerprint": key.fingerprint }),
    );
    let written = std::fs::read_to_string(journal_file(&data)).unwrap();
    assert!(written.contains("\"event\":\"import\"") && written.contains(&key.fingerprint));
    assert!(!written.contains("PRIVATE KEY"));
    let body: String = text.lines().filter(|l| !l.starts_with("-----")).collect();
    for chunk in body.as_bytes().chunks(24) {
        assert!(
            !written.contains(std::str::from_utf8(chunk).unwrap()),
            "a piece of the key in the journal"
        );
    }
    let _ = Path::new("");
}

#[test]
fn no_mcp_tool_reads_makes_or_deletes_a_key() {
    let tools = crate::mcp::tools::Tools::router().list_all();
    assert!(tools.len() > 20);
    for t in &tools {
        let name = t.name.to_lowercase();
        let about = t.description.as_deref().unwrap_or_default().to_lowercase();
        assert!(!name.contains("ssh") && !name.contains("key"), "{name}");
        assert!(
            !about.contains("known_hosts") && !about.contains("ssh_key"),
            "{name}"
        );
    }
}

#[tokio::test]
async fn a_host_of_a_private_network_s_list_goes_through_the_gate() {
    let h = crate::core_tests::harness("ssh-gate");
    let (p, _) = h.project(false).await;
    std::fs::write(
        h.core.data.root().join(escouade_gate::lists::FILE),
        format!(
            r#"{{"projects":{{"{}":{{"hosts":[{{"host":"gitlab.acme.internal","port":22,"connector":"acme"}}]}}}}}}"#,
            p.id
        ),
    )
    .unwrap();
    // The hosts of the lists, with their project, whether the gate runs or not.
    let hosts = crate::commands::ssh_private_hosts(&h.core);
    assert_eq!(hosts.len(), 1);
    assert_eq!(
        (
            hosts[0].host.as_str(),
            hosts[0].port,
            hosts[0].project_id.as_str()
        ),
        ("gitlab.acme.internal", 22, p.id.as_str())
    );
    // Without the gate (the desktop): no variables, and the form refuses the private network.
    assert!(crate::commands::ssh_gate_env(&h.core, "gitlab.acme.internal", 22).is_none());
    let gate = h
        .core
        .start_gate(std::sync::Arc::new(escouade_gate::NoConnectors))
        .await
        .unwrap();
    // With it: ssh's line through `escouade-server via`, and the variables of the project's git, its token the gate's.
    let line = h.core.gate.proxy_command();
    assert!(line.ends_with(" via %h %p"), "{line}");
    let env = crate::commands::ssh_gate_env(&h.core, "GitLab.acme.internal", 22).unwrap();
    let proxy = env
        .iter()
        .find(|(k, _)| k == "HTTPS_PROXY")
        .unwrap()
        .1
        .clone();
    let token = proxy
        .trim_start_matches("http://")
        .split('@')
        .next()
        .unwrap()
        .trim_end_matches(&format!(":{}", escouade_gate::PASSWORD))
        .to_string();
    let holder = gate.holder(&token).unwrap();
    assert_eq!(
        (holder.who.as_str(), holder.project.as_str()),
        ("git", p.id.as_str())
    );
    assert!(crate::commands::ssh_gate_env(&h.core, "gitlab.other", 22).is_none());
    // Written in the block: the host goes through the gate.
    let d = dir();
    let ssh = d.path().join(".ssh");
    let entry = HostEntry {
        alias: "acme".into(),
        host_name: "gitlab.acme.internal".into(),
        user: Some("git".into()),
        private_network: true,
        ..Default::default()
    };
    let entry = check_entry(&entry, &[], h.core.gate.is_on()).unwrap();
    write_config(&ssh, true, std::slice::from_ref(&entry), &line).unwrap();
    let text = std::fs::read_to_string(ssh.join("config")).unwrap();
    assert!(
        text.contains(&format!(
            "Host acme\n  HostName gitlab.acme.internal\n  User git\n  ProxyCommand {line}\n"
        )),
        "{text}"
    );
    assert_eq!(read_config(&ssh), vec![entry]);
    h.core.gate.stop();
}

// ─── ESC-10: a key of another name, « Utiliser pour… », and why a key is refused ───────────────────────────────────

#[test]
fn the_first_key_takes_the_name_ssh_offers_by_itself() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    assert_eq!(suggested_name(&[]), "id_ed25519");
    let first = generate(&ssh, &suggested_name(&list_keys(&ssh, &[])), "", &[]).unwrap();
    assert_eq!(first.name, "id_ed25519");
    assert!(first.offered_by_default);
    // Taken: another name, which a host must name.
    let keys = list_keys(&ssh, &[]);
    assert_eq!(suggested_name(&keys), "escouade");
    let other = generate(&ssh, &suggested_name(&keys), "", &[]).unwrap();
    assert!(!other.offered_by_default);
    assert_eq!(suggested_name(&list_keys(&ssh, &[])), "escouade-2");
    for n in ["id_rsa", "id_ecdsa", "id_ed25519_sk"] {
        assert!(offered_by_default(n), "{n}");
    }
    assert!(!offered_by_default("deploy"));
}

#[test]
fn use_for_writes_the_host_s_block_in_a_gesture() {
    let d = dir();
    let ssh = d.path().join(".ssh");
    generate(&ssh, "escouade", "", &[]).unwrap();
    std::fs::write(ssh.join("config"), "Host *\n  ServerAliveInterval 30\n").unwrap();
    // A host not in the block: added, named by its own name, so that git@github.com:… takes the key.
    let all = use_for(&[], "escouade", "GitHub.com", None).unwrap();
    assert_eq!(
        all,
        vec![HostEntry {
            alias: "github.com".into(),
            host_name: "github.com".into(),
            user: Some("git".into()),
            key: Some("escouade".into()),
            ..Default::default()
        }]
    );
    write_config(&ssh, true, &all, "").unwrap();
    let text = std::fs::read_to_string(ssh.join("config")).unwrap();
    assert!(
        text.contains(
            "Host github.com\n  HostName github.com\n  User git\n  IdentityFile ~/.ssh/escouade\n  IdentitiesOnly yes\n"
        ),
        "{text}"
    );
    assert!(
        text.ends_with("Host *\n  ServerAliveInterval 30\n"),
        "{text}"
    );
    assert_eq!(
        list_keys(&ssh, &read_config(&ssh))[0].used_by,
        vec!["github.com"]
    );
    // A host of the block: given the key, its other fields kept.
    let mut forge = entry("forge");
    forge.port = Some(2222);
    let again = use_for(&[forge.clone()], "escouade", "forge", None).unwrap();
    assert_eq!(again.len(), 1);
    assert_eq!(
        (again[0].key.as_deref(), again[0].port),
        (Some("escouade"), Some(2222))
    );
    // Off 22, the port kept; never an option nor a port in the name.
    assert_eq!(
        use_for(&[], "k", "git.acme", Some(2222)).unwrap()[0].port,
        Some(2222)
    );
    assert!(use_for(&[], "k", "-oProxyCommand=x", None).is_err());
    assert!(use_for(&[], "k", "host:22", None).is_err());
}

#[test]
fn the_keys_ssh_offered_are_read_from_its_v() {
    let err = "OpenSSH_9.6p1\n\
        debug1: Will attempt key: /root/.ssh/id_ed25519 ED25519 SHA256:abc explicit\n\
        debug1: Offering public key: /root/.ssh/id_ed25519 ED25519 SHA256:abc explicit\n\
        debug1: Offering public key: RSA SHA256:old /home/u/.ssh/id_rsa\n\
        debug1: Trying private key: C:\\Users\\u\\.ssh\\id_ecdsa\n\
        debug1: Offering public key: /root/.ssh/id_ed25519 ED25519 SHA256:abc explicit\n\
        git@github.com: Permission denied (publickey).";
    assert_eq!(
        offered_keys(err),
        vec![
            OfferedKey {
                name: "id_ed25519".into(),
                fingerprint: "SHA256:abc".into()
            },
            OfferedKey {
                name: "id_rsa".into(),
                fingerprint: "SHA256:old".into()
            },
            OfferedKey {
                name: "id_ecdsa".into(),
                fingerprint: String::new()
            },
        ]
    );
    // Said in -v with no key offered: no key, not a key refused.
    let none = "debug1: Authentications that can continue: publickey\n\
        debug1: No more authentication methods to try.\n\
        git@github.com: Permission denied (publickey).";
    assert_eq!(
        judge_test(Some(255), "", none),
        Outcome::NoKeyOffered { unlinked: vec![] }
    );
    assert!(matches!(
        judge_test(Some(255), "", err),
        Outcome::KeyRefused { offered } if offered.len() == 3
    ));
    // The debug lines never make an outcome.
    let ok = "debug1: Connection closed by 1.2.3.4\n\
        Hi octo! You have successfully authenticated, but GitHub does not provide shell access.";
    assert_eq!(
        judge_test(Some(1), "", ok),
        Outcome::Connected {
            account: Some("octo".into())
        }
    );
}

#[test]
fn a_clone_s_address_gives_its_ssh_target() {
    assert_eq!(
        ssh_target_of("git@github.com:acme/api.git"),
        Some(("git@github.com".into(), None))
    );
    assert_eq!(
        ssh_target_of("ssh://git@git.acme:2222/acme/api.git"),
        Some(("git@git.acme".into(), Some(2222)))
    );
    assert_eq!(
        ssh_target_of("ssh://gitlab.com/acme/api"),
        Some(("gitlab.com".into(), None))
    );
    assert_eq!(ssh_target_of("https://github.com/acme/api.git"), None);
    assert_eq!(ssh_target_of("-oProxyCommand=x:y"), None);
}

/// The fake ssh of the e2e (`tests/fixtures/fake-ssh-tools.mjs`), for this test's thread.
fn fake_ssh() {
    let fake = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("tests")
        .join("fixtures")
        .join("fake-ssh-tools.mjs");
    FAKE.with(|f| *f.borrow_mut() = Some(fake));
}

const FAKE_HOST_KEY: &str =
    "ssh-ed25519 AAAAC3NzaC1lZDI1NTE5AAAAIL9HhKJvKRlFYyE4GJwKHBx5TZKUUUWlS5KSHnHlqdEC";

#[test]
fn test_says_no_key_offered_then_a_key_refused_then_connected() {
    fake_ssh();
    let d = dir();
    let ssh = d.path().join(".ssh");
    let key = generate(&ssh, "escouade", "", &[]).unwrap();
    std::fs::write(
        known_hosts_file(&ssh),
        format!("git.test.local {FAKE_HOST_KEY}\n"),
    )
    .unwrap();
    let authorized = d.path().join("deploy-keys");
    let env = vec![(
        "FAKE_SSH_AUTHORIZED".to_string(),
        authorized.to_string_lossy().into_owned(),
    )];
    // A key named « escouade »: ssh offers it to no host.
    let t = test(&ssh, false, "git@git.test.local", None, &env).unwrap();
    assert_eq!(t.host, "git.test.local");
    assert_eq!(
        t.outcome,
        Outcome::NoKeyOffered {
            unlinked: vec!["escouade".into()]
        }
    );
    assert!(!t.detail.contains("debug1"), "{}", t.detail);
    let said = refusal_text(&t).unwrap();
    assert!(
        said.contains("escouade") && said.contains("git.test.local"),
        "{said}"
    );
    // « Utiliser pour git.test.local »: offered now, refused by the host (not in its keys), with its fingerprint.
    let all = use_for(&read_config(&ssh), "escouade", &t.host, None).unwrap();
    write_config(&ssh, false, &all, "").unwrap();
    let t = test(&ssh, false, "git@git.test.local", None, &env).unwrap();
    assert_eq!(
        t.outcome,
        Outcome::KeyRefused {
            offered: vec![OfferedKey {
                name: "escouade".into(),
                fingerprint: key.fingerprint.clone()
            }]
        }
    );
    assert!(refusal_text(&t).unwrap().contains(&key.fingerprint));
    // Pasted at the host: connected.
    std::fs::write(&authorized, format!("{}\n", key.public)).unwrap();
    let t = test(&ssh, false, "git@git.test.local", None, &env).unwrap();
    assert_eq!(
        t.outcome,
        Outcome::Connected {
            account: Some("tester".into())
        }
    );
    assert_eq!(refusal_text(&t), None);
}

#[test]
fn a_key_of_the_default_name_is_offered_without_a_host() {
    fake_ssh();
    let d = dir();
    let ssh = d.path().join(".ssh");
    let key = generate(&ssh, DEFAULT_NAME, "", &[]).unwrap();
    std::fs::write(
        known_hosts_file(&ssh),
        format!("git.test.local {FAKE_HOST_KEY}\n"),
    )
    .unwrap();
    let t = test(&ssh, false, "git@git.test.local", None, &[]).unwrap();
    assert_eq!(
        t.outcome,
        Outcome::KeyRefused {
            offered: vec![OfferedKey {
                name: "id_ed25519".into(),
                fingerprint: key.fingerprint
            }]
        }
    );
}
