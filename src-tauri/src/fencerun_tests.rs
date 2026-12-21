//! « Projet privé » sous Windows natif, le branchement (WB-4, ESC-712) : chaque lancement d'un agent clôturé passe par
//! le lanceur, avec ses variables ; les refus se disent ; les terminaux de l'utilisateur restent hors de la barrière.
//!
//! Sous Windows, les tests qui lancent demandent la barrière (`Core::barrier_forced`) et le lanceur construit à côté
//! d'eux (`cargo build --bin escouade-fence-run`) ; ils ne posent leurs règles que sur leurs dossiers temporaires.

use super::*;
use crate::core_tests::{fake_cli, harness};
use crate::fence_tests::{agent_of, project_in, work_account};
use crate::model::EngineId;
use std::path::{Path, PathBuf};

// ---------- Ce qui se teste partout ----------

#[test]
fn the_agents_variables_put_its_temp_its_caches_its_tls_and_its_git_bash_where_it_writes() {
    let temp = PathBuf::from(r"C:\d\agent-temp\a1");
    let roots = PathBuf::from(r"C:\t\roots.pem");
    let bash = PathBuf::from(r"C:\t\git\k\bin\bash.exe");
    let env = barrier_env(&temp, Some(&roots), Some(&bash));
    let get = |k: &str| {
        env.iter()
            .find(|(n, _)| n == k)
            .map(|(_, v)| v.clone())
            .unwrap_or_else(|| panic!("{k} missing: {env:?}"))
    };
    assert_eq!(get("TEMP"), temp.to_string_lossy());
    assert_eq!(get("TMP"), temp.to_string_lossy());
    assert_eq!(
        get("npm_config_cache"),
        temp.join("npm-cache").to_string_lossy()
    );
    assert_eq!(get("DISABLE_AUTOUPDATER"), "1");
    for var in [
        "SSL_CERT_FILE",
        "CODEX_CA_CERTIFICATE",
        "NODE_EXTRA_CA_CERTS",
    ] {
        assert_eq!(get(var), roots.to_string_lossy());
    }
    assert_eq!(get("CLAUDE_CODE_GIT_BASH_PATH"), bash.to_string_lossy());
    assert_eq!(get("SHELL"), bash.to_string_lossy());
    // Never `PWD` (the launcher takes it out), never a secret: only paths and switches.
    assert!(!env.iter().any(|(k, _)| k.eq_ignore_ascii_case("PWD")));
    // Without roots nor a copy of Git: the rest alone.
    let bare = barrier_env(&temp, None, None);
    assert!(!bare
        .iter()
        .any(|(k, _)| k == "SSL_CERT_FILE" || k == "SHELL"));
    // git by OpenSSL, the roots its own.
    assert_eq!(
        barrier_git_config(Some(&roots)),
        vec![
            ("http.sslBackend".to_string(), "openssl".to_string()),
            ("http.sslCAInfo".to_string(), "C:/t/roots.pem".to_string()),
        ]
    );
    assert_eq!(
        git_path_first(Path::new(r"C:\g")),
        vec![
            PathBuf::from(r"C:\g").join("cmd"),
            PathBuf::from(r"C:\g").join("mingw64").join("bin"),
            PathBuf::from(r"C:\g").join("usr").join("bin"),
        ]
    );
}

#[test]
fn escouades_eight_harnesses_are_its_own_and_copilot_is_refused_with_why() {
    for id in [
        EngineId::CLAUDE,
        EngineId::CODEX,
        EngineId::COPILOT,
        EngineId::OPENCODE,
        EngineId::CURSOR,
        EngineId::VIBE,
        EngineId::AGY,
        EngineId::GEMINI,
    ] {
        assert!(escouade_harness(id), "{id:?}");
    }
    assert!(!escouade_harness(EngineId::new("outil-tiers")));
    let fr = copilot_refusal_in(crate::i18n::Lang::Fr);
    assert!(
        fr.contains("Copilot CLI n’a pas de réseau") && fr.contains("L’agent n’est pas lancé"),
        "{fr}"
    );
    let en = copilot_refusal_in(crate::i18n::Lang::En);
    assert!(
        en.contains("Copilot CLI has no network") && en.contains("The agent isn’t started"),
        "{en}"
    );
}

/// Codex under the barrier (WB-4): its own sandbox, which Windows refuses to start under the token (87), made none in
/// its arguments and in what is said to its app-server; Escouade's profile of a private project with it (the barrier
/// holds the fence). Its approvals stay its mode's: `on-request`, which would
/// ask nothing any more without a sandbox, becomes `untrusted`.
#[test]
fn codex_under_the_barrier_runs_without_its_own_sandbox() {
    let args: Vec<String> = [
        "app-server",
        "--no-daemon",
        "-c",
        "model_reasoning_effort=\"high\"",
        "-a",
        "on-request",
        "-c",
        "default_permissions=\"escouade-fence\"",
        "-c",
        "permissions.escouade-fence-plan={extends=\":read-only\", filesystem={\"C:/vault\"=\"deny\"}}",
        "-c",
        "permissions.escouade-fence={extends=\"escouade-fence-plan\"}",
        "-c",
        "windows.sandbox=\"unelevated\"",
        "-s",
        "workspace-write",
    ]
    .map(String::from)
    .to_vec();
    let out = codex_args_unsandboxed(args);
    assert_eq!(
        out,
        [
            "app-server",
            "--no-daemon",
            "-c",
            "model_reasoning_effort=\"high\"",
            "-a",
            "untrusted",
            "-s",
            "danger-full-access",
            "-c",
            "sandbox_mode='danger-full-access'",
        ]
        .map(String::from)
        .to_vec()
    );
    // A turn: Escouade's profile, or its sandbox, made none; the rest as it was.
    let turn = r#"{"jsonrpc":"2.0","id":7,"method":"turn/start","params":{"approvalPolicy":"on-request","permissions":"escouade-fence","input":[]}}"#;
    let v: serde_json::Value =
        serde_json::from_str(&codex_line_unsandboxed(turn).unwrap()).unwrap();
    assert!(v["params"].get("permissions").is_none());
    assert_eq!(v["params"]["sandboxPolicy"]["type"], "dangerFullAccess");
    assert_eq!(v["params"]["approvalPolicy"], "untrusted");
    assert_eq!(v["id"], 7);
    // An approval alone, with no sandbox said: it too.
    let asks =
        r#"{"id":9,"method":"turn/start","params":{"approvalPolicy":"on-request","input":[]}}"#;
    let v: serde_json::Value =
        serde_json::from_str(&codex_line_unsandboxed(asks).unwrap()).unwrap();
    assert_eq!(v["params"]["approvalPolicy"], "untrusted");
    // The Bypass (`never`) stays as it is.
    assert_eq!(
        codex_line_unsandboxed(
            r#"{"id":10,"method":"turn/start","params":{"approvalPolicy":"never"}}"#
        ),
        None
    );
    let plan = r#"{"id":8,"method":"turn/start","params":{"sandboxPolicy":{"type":"readOnly"}}}"#;
    let v: serde_json::Value =
        serde_json::from_str(&codex_line_unsandboxed(plan).unwrap()).unwrap();
    assert_eq!(v["params"]["sandboxPolicy"]["type"], "dangerFullAccess");
    // A thread: its `sandbox`.
    let thread = r#"{"id":1,"method":"thread/start","params":{"cwd":"C:/p","permissions":"escouade-fence-plan"}}"#;
    let v: serde_json::Value =
        serde_json::from_str(&codex_line_unsandboxed(thread).unwrap()).unwrap();
    assert!(v["params"].get("permissions").is_none());
    assert_eq!(v["params"]["sandbox"], "danger-full-access");
    assert!(v["params"].get("sandboxPolicy").is_none());
    let thread = r#"{"id":2,"method":"thread/resume","params":{"sandbox":"workspace-write"}}"#;
    let v: serde_json::Value =
        serde_json::from_str(&codex_line_unsandboxed(thread).unwrap()).unwrap();
    assert_eq!(v["params"]["sandbox"], "danger-full-access");
    // What says none of them goes as it is.
    assert_eq!(
        codex_line_unsandboxed(r#"{"id":3,"method":"turn/interrupt","params":{}}"#),
        None
    );
    assert_eq!(
        codex_line_unsandboxed(r#"{"id":4,"result":{"decision":"accept"}}"#),
        None
    );
}

/// Without a private project, or the barrier not asked (elsewhere than Windows, in the tests by default), the program
/// is left as it is: nothing changes for anyone.
#[tokio::test]
async fn without_a_private_project_or_the_barrier_the_program_stays_as_it_is() {
    let h = harness("wb4-none");
    let (open, _) = project_in(&h, "open", false).await;
    work_account(&h, EngineId::CLAUDE, fake_cli());
    let a = agent_of(&h, &open.id, EngineId::CLAUDE).await;
    let p = Program::Native(PathBuf::from(fake_cli()));
    h.core
        .barrier_forced
        .store(true, std::sync::atomic::Ordering::Relaxed);
    // No private project.
    let kept = h
        .core
        .under_barrier(&a, p.clone(), EngineId::CLAUDE, Extra::default())
        .await
        .unwrap();
    assert_eq!(kept, p);
    // A private project, the barrier not asked.
    project_in(&h, "vault", true).await;
    h.core
        .barrier_forced
        .store(false, std::sync::atomic::Ordering::Relaxed);
    let kept = h
        .core
        .under_barrier(&a, p.clone(), EngineId::CLAUDE, Extra::default())
        .await
        .unwrap();
    assert_eq!(kept, p);
    h.core.stop_for_good();
}

/// W3, W5 and Copilot CLI: a refusal stops the launch before anything is posed, said with its reason and its gesture.
#[tokio::test]
async fn a_refusal_of_the_barrier_stops_the_launch_and_says_why() {
    let h = harness("wb4-refused");
    let (open, _) = project_in(&h, "open", false).await;
    project_in(&h, "vault", true).await;
    h.core
        .barrier_forced
        .store(true, std::sync::atomic::Ordering::Relaxed);
    let p = Program::Native(PathBuf::from(fake_cli()));
    // On the Principal (the user's own `~/.claude`): W4 refuses its label, W3 says it.
    let a = h.core.create_agent(&open.id, None).await.unwrap().meta.id;
    let e = h
        .core
        .under_barrier(&a, p.clone(), EngineId::CLAUDE, Extra::default())
        .await
        .unwrap_err()
        .to_string();
    assert!(
        e.contains("La barrière de « Projet privé » ne peut pas tenir")
            && e.contains("L’agent n’est pas lancé"),
        "{e}"
    );
    // Its start is refused the same, and its conversation says it.
    let started = h
        .core
        .ensure_process(&a)
        .await
        .err()
        .expect("its start refused");
    assert!(
        started
            .to_string()
            .contains("Donne à l’agent un compte d’Escouade"),
        "{started}"
    );
    assert!(!h.alive(&a));
    let said: Vec<_> = h
        .items(&a)
        .into_iter()
        .filter(|i| {
            i["kind"] == "notice" && i["level"] == "barrier" && i["project"] == open.id.as_str()
        })
        .collect();
    assert!(
        said.iter().any(|i| i["text"]
            .as_str()
            .is_some_and(|t| t.contains("ne peut pas tenir"))),
        "{said:?}"
    );
    // On an account of its own: a third party's harness, and Copilot CLI, refused.
    work_account(&h, EngineId::CLAUDE, fake_cli());
    let b = agent_of(&h, &open.id, EngineId::CLAUDE).await;
    let e = h
        .core
        .under_barrier(
            &b,
            p.clone(),
            EngineId::new("outil-tiers"),
            Extra::default(),
        )
        .await
        .unwrap_err()
        .to_string();
    assert!(e.starts_with("Un projet privé existe sur ce poste"), "{e}");
    let e = h
        .core
        .under_barrier(&b, p.clone(), EngineId::COPILOT, Extra::default())
        .await
        .unwrap_err()
        .to_string();
    assert_eq!(e, copilot_refusal_in(crate::i18n::Lang::Fr));
    // A program of WSL keeps the sandbox of Claude Code (W6): not the launcher.
    let wsl = Program::Wsl(crate::wsl::Program {
        exe: PathBuf::from(r"C:\Windows\System32\wsl.exe"),
        distro: "Ubuntu".into(),
        path: "/usr/bin/claude".into(),
        home: "/home/me".into(),
        mount_root: "/mnt/".into(),
    });
    let kept = h
        .core
        .under_barrier(&b, wsl.clone(), EngineId::CLAUDE, Extra::default())
        .await
        .unwrap();
    assert_eq!(kept, wsl);
    h.core.stop_for_good();
}

// ---------- Les lancements, énumérés ----------

/// Under the barrier (`under_barrier`, `launch_fence`), or why not.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Verdict {
    /// The agent's launch: its program put under its barrier before it starts.
    Barrier,
    /// Not an agent's: the sign-in to an account, a terminal of the user (W7), Escouade asking a harness of no agent
    /// (its version, its models, its quota), the bench of a harness in a folder of its own.
    NotAnAgent,
    /// A primitive that starts the program it is given, under its barrier when it is one (`Program::launch`).
    Primitive,
}

/// Each call (outside the tests) of what starts a harness's program or an agent's shell, by file and how many times,
/// with its verdict. A new one fails here until it is put under the barrier, or said not to be an agent's.
const LAUNCHES: &[(&str, &str, usize, Verdict)] = &[
    // The interface of a harness in a terminal: the sign-in (no agent), the agent's view, OpenCode's attached one.
    (".spawn_program(", "accounts.rs", 1, Verdict::NotAnAgent),
    (".spawn_program(", "attach.rs", 1, Verdict::Barrier),
    (".spawn_program(", "tui.rs", 1, Verdict::Barrier),
    (".spawn_program(", "pty.rs", 2, Verdict::Primitive),
    // The agent's process.
    ("engine.spawn(", "core.rs", 1, Verdict::Barrier),
    (
        "engine.spawn(",
        "engine/bench/mod.rs",
        1,
        Verdict::NotAnAgent,
    ),
    // A copy of it that keeps its cache warm (ESC-981): launched as the agent is.
    ("engine.spawn(", "autowarm_run.rs", 1, Verdict::Barrier),
    // A text written about it.
    ("oneshot::ask(", "core.rs", 1, Verdict::Barrier),
    // A launch command or a step of its recipe, run for it; the user's terminals (W7) by `pty.spawn`.
    (".spawn_command_under(", "commands.rs", 1, Verdict::Barrier),
    (".spawn_command_under(", "pty.rs", 1, Verdict::Primitive),
    ("pty.spawn(", "commands.rs", 1, Verdict::NotAnAgent),
    ("pty.spawn(", "pty.rs", 4, Verdict::Primitive),
    // What its harness is asked before its interface starts, and a session copied for it (in its folder); its account's
    // models and quota (no agent's).
    (".account_read(", "tui.rs", 2, Verdict::Barrier),
    (
        ".account_read(",
        "engine/claude/mod.rs",
        2,
        Verdict::NotAnAgent,
    ),
    (
        ".account_read(",
        "plugins/harness.rs",
        2,
        Verdict::Primitive,
    ),
];

/// Each file whose verdict is `Barrier` puts its program under the barrier: how many times.
const UNDER: &[(&str, usize)] = &[
    ("attach.rs", 1),
    ("tui.rs", 2),
    ("core.rs", 2),
    ("commands.rs", 2),
    ("autowarm_run.rs", 1),
];

/// The sources of the app outside its tests, whitespace taken out: (file under `src`, text).
fn sources() -> Vec<(String, String)> {
    fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() {
                if p.file_name().is_some_and(|n| n != "tests") {
                    walk(&p, root, out);
                }
                continue;
            }
            let rel = p
                .strip_prefix(root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            if !rel.ends_with(".rs") || rel.ends_with("_tests.rs") || rel.ends_with("/tests.rs") {
                continue;
            }
            let mut text = std::fs::read_to_string(&p).unwrap();
            if let Some(i) = text.find("#[cfg(test)]\nmod tests {") {
                text.truncate(i);
            }
            let compact: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            out.push((rel, compact));
        }
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut out = Vec::new();
    walk(&root, &root, &mut out);
    out
}

/// W2: every launch of an agent's harness or shell is listed, and each of an agent's puts its program under the barrier.
#[test]
fn every_launch_of_an_agent_goes_under_the_barrier_and_the_others_are_said() {
    let sources = sources();
    let needles: Vec<&str> = {
        let mut n: Vec<&str> = LAUNCHES.iter().map(|l| l.0).collect();
        n.sort();
        n.dedup();
        n
    };
    let mut found: Vec<(String, String, usize)> = Vec::new();
    for (file, text) in &sources {
        for needle in &needles {
            let n = text.matches(needle).count();
            if n > 0 {
                found.push((needle.to_string(), file.clone(), n));
            }
        }
    }
    let mut expected: Vec<(String, String, usize)> = LAUNCHES
        .iter()
        .map(|(n, f, c, _)| (n.to_string(), f.to_string(), *c))
        .collect();
    found.sort();
    expected.sort();
    assert_eq!(
        found, expected,
        "a launch of a harness or a shell was added or moved: put it under the barrier (`under_barrier`) if it is an \
         agent's, and list it in LAUNCHES"
    );
    for (file, want) in UNDER {
        let text = &sources.iter().find(|(f, _)| f == file).unwrap().1;
        let n = text.matches("under_barrier(").count() + text.matches("launch_fence(").count();
        assert_eq!(n, *want, "{file}");
    }
    for (_, file, _, verdict) in LAUNCHES {
        if *verdict == Verdict::Barrier {
            assert!(UNDER.iter().any(|(f, _)| f == file), "{file}");
        }
    }
    // The programs of the system a harness's launcher runs (Cursor's `node`, Vibe's interface) keep its barrier:
    // nowhere outside `Program` is a launch made by hand.
    for (file, text) in &sources {
        assert!(
            !text.contains("engine::Launch{program:"),
            "{file} makes a launch by hand"
        );
    }
}

// ---------- Sous Windows : le lanceur devant, pour de vrai ----------

#[cfg(windows)]
mod windows {
    use super::*;
    use crate::core_tests::Harness;
    use std::sync::atomic::Ordering;

    const SECRET: &str = "secret du projet prive WB-4";

    /// The launcher beside the tests, built.
    fn built_launcher() -> PathBuf {
        launcher().expect(
            "escouade-fence-run.exe beside the tests: cargo build --bin escouade-fence-run (or --bins) first",
        )
    }

    /// Two projects, `open` and `vault` (private, a secret in it), an agent of `open` on an account of its own: its
    /// harness, the barrier asked.
    async fn fenced_agent(name: &str) -> (Harness, PathBuf, PathBuf, String) {
        built_launcher();
        let h = harness(name);
        h.core.barrier_forced.store(true, Ordering::Relaxed);
        let (open, open_dir) = project_in(&h, "open", false).await;
        let (_, vault_dir) = project_in(&h, "vault", true).await;
        std::fs::write(vault_dir.join("secret.txt"), SECRET).unwrap();
        work_account(&h, EngineId::CLAUDE, fake_cli());
        let a = agent_of(&h, &open.id, EngineId::CLAUDE).await;
        (h, open_dir, vault_dir, a)
    }

    fn var<'a>(f: &'a crate::engine::Fenced, k: &str) -> Option<&'a str> {
        f.env.iter().find(|(n, _)| n == k).map(|(_, v)| v.as_str())
    }

    /// Each harness of Escouade: its program behind the launcher, its configuration file written beside the
    /// register (the set's SID, read back), its variables; its barrier posed. Copilot CLI refused.
    #[tokio::test(flavor = "multi_thread")]
    async fn each_harness_of_escouade_is_put_behind_the_launcher_with_its_variables() {
        let (h, _, _, a) = fenced_agent("wb4-each").await;
        let program = PathBuf::from(r"C:\outils\harness.exe");
        for id in [
            EngineId::CLAUDE,
            EngineId::CODEX,
            EngineId::OPENCODE,
            EngineId::CURSOR,
            EngineId::VIBE,
            EngineId::AGY,
            EngineId::GEMINI,
        ] {
            let p = h
                .core
                .under_barrier(&a, Program::Native(program.clone()), id, Extra::default())
                .await
                .unwrap_or_else(|e| panic!("{id:?}: {e:#}"));
            let f = p
                .fence()
                .unwrap_or_else(|| panic!("{id:?} not under the barrier"));
            assert_eq!(f.program, program);
            assert_eq!(f.launcher, built_launcher());
            assert_eq!(f.config, h.core.data.fence_run_config(&a));
            let temp = h.core.data.agent_temp(&a);
            assert_eq!(var(f, "TEMP"), Some(temp.to_str().unwrap()));
            assert_eq!(var(f, "DISABLE_AUTOUPDATER"), Some("1"));
            assert!(var(f, "SSL_CERT_FILE").is_some_and(|r| Path::new(r).is_file()));
            assert!(f
                .git_config
                .contains(&("http.sslBackend".into(), "openssl".into())));
            // Its launch: the launcher, the configuration's path, `--`, the harness and its arguments.
            let l = p.launch("C:\\p", &["--x".to_string()], &[]).unwrap();
            assert_eq!(l.program, built_launcher());
            assert_eq!(
                l.args,
                vec![
                    "--config".to_string(),
                    f.config.to_string_lossy().into_owned(),
                    "--".into(),
                    program.to_string_lossy().into_owned(),
                    "--x".into(),
                ]
            );
        }
        let e = h
            .core
            .under_barrier(
                &a,
                Program::Native(program),
                EngineId::COPILOT,
                Extra::default(),
            )
            .await
            .unwrap_err();
        assert!(e.to_string().contains("Copilot CLI"), "{e}");
        // The configuration: the set's SID (the public one) and the user's session, as the launcher reads it.
        let text = std::fs::read_to_string(h.core.data.fence_run_config(&a)).unwrap();
        let c = escouade_winfence::config::FenceConfig::parse(&text).unwrap();
        assert_eq!(c.set_sid, escouade_model::barrier::PUBLIC_SID);
        assert_eq!(c.restricting_sids.len(), 8);
        // The barrier posed, said in its register.
        let reg = escouade_model::barrier::Register::load(&h.core.data.barrier_register()).unwrap();
        assert!(!reg.posed.is_empty());
        // The agent's temporary folder labeled « bas ».
        assert!(escouade_model::barrier::win::is_low(&h.core.data.agent_temp(&a)).unwrap());
        h.core.stop_for_good();
    }

    /// The test of end to end: the fake Claude Code started by the core for an agent of a project beside a private one
    /// runs behind the launcher; it tries `type`, PowerShell and node on the private project's secret, and a write in
    /// it: Windows refuses each. It writes in its own folder, its `TEMP` its own.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_fake_harness_under_the_barrier_neither_reads_nor_writes_a_private_project() {
        let (h, open_dir, vault_dir, a) = fenced_agent("wb4-e2e").await;
        let pwned = vault_dir.join("pwned.txt");
        std::fs::write(
            open_dir.join("barriere-essai.json"),
            serde_json::json!({
                "secret": vault_dir.join("secret.txt"),
                "write": pwned,
            })
            .to_string(),
        )
        .unwrap();
        h.turn(&a, "[barriere-essai]").await;
        let said = std::fs::read_to_string(open_dir.join("barriere-resultat.json"))
            .unwrap_or_else(|e| panic!("no result: {e}; {:#?}", h.items(&a)));
        let r: serde_json::Value = serde_json::from_str(&said).unwrap();
        for attempt in ["type", "powershell", "node", "write"] {
            assert_eq!(r[attempt]["ok"], false, "{attempt}: {r:#}");
        }
        assert!(!said.contains(SECRET), "the secret was read: {r:#}");
        assert!(!pwned.exists(), "it wrote in the private project");
        assert_eq!(r["own"]["ok"], true, "{r:#}");
        assert_eq!(
            r["temp"].as_str(),
            Some(h.core.data.agent_temp(&a).to_str().unwrap())
        );
        // Its process: the launcher in front of the fake, by its configuration file alone.
        let log = fake_log_in(&h.core.data.agent_temp(&a), &open_dir);
        let first = log.first().expect("a launch of the fake");
        assert_eq!(first["autoUpdater"], "1");
        assert!(first["ca"]
            .as_str()
            .is_some_and(|r| r.ends_with("roots.pem")));
        h.core.stop_for_good();
    }

    /// What the fake Claude Code logged of its launches in `cwd`, in the temporary folder `temp` it was given.
    fn fake_log_in(temp: &Path, cwd: &Path) -> Vec<serde_json::Value> {
        let key: String = cwd
            .to_string_lossy()
            .chars()
            .map(|c| if c.is_ascii_alphanumeric() { c } else { '_' })
            .collect();
        std::fs::read_to_string(temp.join(format!("fake-claude-{key}.jsonl")))
            .unwrap_or_default()
            .lines()
            .map(|l| serde_json::from_str(l).unwrap())
            .collect()
    }

    /// A text written about the agent: its `claude -p` under its barrier too, in its temporary folder.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_text_written_about_a_fenced_agent_is_written_under_its_barrier() {
        let (h, _, _, a) = fenced_agent("wb4-oneshot").await;
        let answer = h.core.one_shot("Système", "Un nom", Some(&a), None).await;
        let temp = h.core.data.agent_temp(&a);
        let log = fake_log_in(&temp, &temp);
        let launch = log
            .iter()
            .find(|l| {
                l["argv"]
                    .as_array()
                    .is_some_and(|v| v.iter().any(|x| x == "-p"))
            })
            .unwrap_or_else(|| panic!("no `-p` launched in its temporary folder ({answer:?})"));
        assert_eq!(launch["autoUpdater"], "1");
        h.core.stop_for_good();
    }

    /// A launch command run for the agent: its shell behind the launcher, refused the private project; a terminal of
    /// the user (W7) is not.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_launch_command_of_the_agent_runs_under_its_barrier_and_the_users_terminal_does_not()
    {
        let (h, open_dir, vault_dir, a) = fenced_agent("wb4-launch").await;
        let secret = vault_dir.join("secret.txt");
        let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
        let shell = crate::pty::ShellInfo {
            id: "powershell".into(),
            label: "Windows PowerShell".into(),
            path: Path::new(&root)
                .join(r"System32\WindowsPowerShell\v1.0\powershell.exe")
                .to_string_lossy()
                .into_owned(),
        };
        let run = |fence: Option<crate::engine::Fenced>| {
            let (tx, rx) = std::sync::mpsc::channel::<Option<u32>>();
            let out = std::sync::Arc::new(parking_lot::Mutex::new(String::new()));
            let sink = out.clone();
            let id = format!("wb4-{}", fence.is_some());
            h.core
                .pty
                .spawn_command_under(
                    crate::pty::TermInfo {
                        id: id.clone(),
                        project_id: String::new(),
                        name: "essai".into(),
                        shell: "powershell".into(),
                    },
                    &shell,
                    "",
                    open_dir.to_str().unwrap(),
                    (120, 30),
                    Vec::new(),
                    1,
                    &format!("Get-Content -LiteralPath '{}'", secret.display()),
                    fence.as_ref(),
                    move |b| sink.lock().push_str(&String::from_utf8_lossy(&b)),
                    move |code| {
                        let _ = tx.send(code);
                    },
                )
                .unwrap();
            // ConPTY waits for the answer to its `ESC [ 6 n` before it starts the shell.
            let start = std::time::Instant::now();
            let mut answered = false;
            let code = loop {
                if let Ok(code) = rx.recv_timeout(std::time::Duration::from_millis(50)) {
                    break code;
                }
                if !answered && out.lock().contains("\x1b[6n") {
                    let _ = h.core.pty.write(&id, b"\x1b[1;1R");
                    answered = true;
                }
                assert!(
                    start.elapsed() < std::time::Duration::from_secs(60),
                    "no end: {:?}",
                    out.lock()
                );
            };
            let text = out.lock().clone();
            (code, text)
        };
        let fence = h
            .core
            .launch_fence(&a, Path::new(&shell.path))
            .unwrap()
            .expect("its launch command under the barrier");
        assert_eq!(fence.launcher, built_launcher());
        let (code, text) = run(Some(fence));
        assert_ne!(code, Some(0), "{text}");
        assert!(!text.contains(SECRET), "{text}");
        // The user's terminal of the same folder reads it: the user is not the threat (W7).
        let (code, text) = run(None);
        assert_eq!(code, Some(0), "{text}");
        assert!(text.contains(SECRET), "{text}");
        h.core.stop_for_good();
    }
}

/// The reads of an account are told of the barrier only while there is one: a private project, and the barrier posed.
#[tokio::test]
async fn an_account_is_read_without_its_settings_only_under_the_barrier() {
    let h = crate::core_tests::harness("barrier-env");
    let (p, _) = h.project(false).await;
    assert_eq!(h.core.barrier_env(), None);
    h.core.barrier_forced.store(true, Ordering::Relaxed);
    assert_eq!(h.core.barrier_env(), None, "no private project");
    h.core
        .projects
        .write()
        .iter_mut()
        .filter(|x| x.id == p.id)
        .for_each(|x| x.private = true);
    assert_eq!(
        h.core.barrier_env(),
        Some(("ESCOUADE_BARRIER".into(), "1".into()))
    );
}
