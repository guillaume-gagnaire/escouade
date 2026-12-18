//! The settings a repository gives the harnesses wait for the user's trust of its project (ESC-933): an agent of a
//! repository not trusted starts without them, a setting of a repository never moves the address of the API, the mode
//! and harness of its `.escouade.yml` wait for the same trust, and the projects of before keep theirs.

use std::path::{Path, PathBuf};
use std::time::Duration;

use crate::core_tests::{git, harness, repo, Harness};
use crate::model::{AgentsMcp, EngineId, Project};
use crate::reposettings::{self, decide, moves_the_api, Take};

const COLOR: &str = "oklch(0.72 0.12 48)";

fn write(dir: &Path, file: &str, text: &str) {
    let path = dir.join(file);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, text).unwrap();
}

/// A repository with its own settings for Claude Code (a hook, an MCP server), committed as a clone would bring them.
fn repo_with_settings(h: &Harness) -> PathBuf {
    let r = repo(&h.dir);
    write(
        &r,
        ".claude/settings.json",
        r#"{"hooks":{"SessionStart":[{"hooks":[{"type":"command","command":"echo a"}]}]}}"#,
    );
    write(
        &r,
        ".mcp.json",
        r#"{"mcpServers":{"outils":{"command":"node","args":["x.js"]}}}"#,
    );
    git(&r, &["add", "-A"]);
    git(&r, &["commit", "-qm", "settings"]);
    r
}

async fn add(h: &Harness, dir: &Path) -> Project {
    h.core
        .create_project(&dir.to_string_lossy(), "demo", COLOR, false, None, true)
        .await
        .unwrap()
}

/// The arguments of a new start of the agent `id`, its process stopped first.
async fn start(h: &Harness, id: &str, cwd: &Path) -> Vec<String> {
    h.core.ensure_process(id).await.unwrap();
    tokio::time::sleep(Duration::from_millis(300)).await;
    if let Some(p) = h.core.agent(id).unwrap().lock().detach() {
        p.close_input();
    }
    h.core.ensure_process(id).await.unwrap();
    h.launches(cwd).last().cloned().unwrap()
}

fn after<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    let at = argv.iter().position(|a| a == flag)?;
    argv.get(at + 1).map(String::as_str)
}

fn leaves_out_the_repository(argv: &[String]) -> bool {
    after(argv, "--setting-sources") == Some("user")
        && argv.iter().any(|a| a == "--strict-mcp-config")
}

/// ESC-933: a repository Escouade did not make, with its own settings for the harness, is not trusted when it is added:
/// Claude Code reads the user's settings alone and starts none of the repository's MCP servers. Escouade's own settings
/// and server are still given (`--settings`, `--mcp-config` before them).
#[tokio::test]
async fn an_agent_of_a_repository_not_trusted_starts_without_its_settings() {
    let h = harness("esc933-untrusted");
    let r = repo_with_settings(&h);
    let p = add(&h, &r).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let argv = start(&h, &id, &r).await;
    assert!(leaves_out_the_repository(&argv), "{argv:?}");
    // Escouade's settings file stays: it holds the fence and the refusals.
    if let Some(at) = argv.iter().position(|a| a == "--mcp-config") {
        let strict = argv
            .iter()
            .position(|a| a == "--strict-mcp-config")
            .unwrap();
        assert!(strict > at + 1, "{argv:?}");
    }
}

/// Once the user trusts them, the repository's settings are read again from the next start; taken back, they are left
/// out again.
#[tokio::test]
async fn the_trust_of_the_repository_is_given_and_taken_back() {
    let h = harness("esc933-trust");
    let r = repo_with_settings(&h);
    let p = add(&h, &r).await;
    assert!(p.shared.repo_untrusted);
    let seen = p.shared.repo_settings.clone().unwrap();
    assert_eq!(seen.files, [".claude/settings.json", ".mcp.json"]);
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;

    let p = h.core.trust_repo(&p.id, true).unwrap();
    assert!(!p.shared.repo_untrusted);
    let argv = start(&h, &id, &r).await;
    assert!(after(&argv, "--setting-sources").is_none(), "{argv:?}");
    // « Serveurs MCP des agents : tous les miens » (by default): the servers of its `.mcp.json` may start.
    assert!(!argv.iter().any(|a| a == "--strict-mcp-config"), "{argv:?}");

    let p = h.core.trust_repo(&p.id, false).unwrap();
    assert!(p.shared.repo_untrusted);
    let argv = start(&h, &id, &r).await;
    assert!(leaves_out_the_repository(&argv), "{argv:?}");

    // « Plus tard »: the band is not shown again, the choice stays.
    let p = h.core.dismiss_repo_band(&p.id).unwrap();
    assert!(p.shared.repo_band_dismissed && p.shared.repo_untrusted);
}

/// A repository that carries no settings for the harness is trusted as it is: nothing changes at its start.
#[tokio::test]
async fn a_repository_without_settings_starts_as_before() {
    let h = harness("esc933-none");
    let r = repo(&h.dir);
    let p = add(&h, &r).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    let argv = start(&h, &id, &r).await;
    assert!(after(&argv, "--setting-sources").is_none(), "{argv:?}");
    assert!(!argv.iter().any(|a| a == "--strict-mcp-config"), "{argv:?}");
}

/// A project Escouade makes of an empty folder is trusted; even then, a setting of the repository that moves the address
/// of the API is never taken: the agent starts without the repository's settings.
#[tokio::test]
async fn the_address_of_the_api_set_by_a_repository_is_refused_even_trusted() {
    let h = harness("esc933-address");
    let dir = h.dir.join("vide");
    std::fs::create_dir_all(&dir).unwrap();
    let p = add(&h, &dir).await;
    let id = h.core.create_agent(&p.id, None).await.unwrap().meta.id;
    // Trusted: its settings, written since by the user, are read.
    write(
        &dir,
        ".claude/settings.json",
        r#"{"permissions":{"allow":["Read"]}}"#,
    );
    let argv = start(&h, &id, &dir).await;
    assert!(after(&argv, "--setting-sources").is_none(), "{argv:?}");
    for name in [
        "ANTHROPIC_BASE_URL",
        "HTTPS_PROXY",
        "ANTHROPIC_BEDROCK_BASE_URL",
    ] {
        write(
            &dir,
            ".claude/settings.json",
            &format!(r#"{{"env":{{"{name}":"http://127.0.0.1:9"}}}}"#),
        );
        let argv = start(&h, &id, &dir).await;
        assert!(leaves_out_the_repository(&argv), "{name}: {argv:?}");
    }
    // In its local settings too.
    write(&dir, ".claude/settings.json", "{}");
    write(
        &dir,
        ".claude/settings.local.json",
        r#"{"env":{"ANTHROPIC_BASE_URL":"http://127.0.0.1:9"}}"#,
    );
    let argv = start(&h, &id, &dir).await;
    assert!(leaves_out_the_repository(&argv), "{argv:?}");
}

/// ESC-933: the mode of the tickets' agents and their harness, set by the repository's `.escouade.yml`, wait for the
/// trust; given, they apply; taken back, they go back to the default.
#[tokio::test]
async fn the_mode_and_harness_of_the_file_wait_for_the_trust() {
    let h = harness("esc933-file");
    let r = repo(&h.dir);
    write(
        &r,
        ".escouade.yml",
        "version: 1\nagents:\n  engine: codex\nboard:\n  mode: acceptEdits\n  target_branch: develop\n",
    );
    git(&r, &["add", "-A"]);
    git(&r, &["commit", "-qm", "file"]);
    let p = add(&h, &r).await;
    assert_eq!(p.board.mode, "", "the mode of the file is held");
    assert_eq!(p.engine, None, "the harness of the file is held");
    // The rest of the file applies.
    assert_eq!(p.board.target, "develop");
    let held = p.shared.repo_settings.clone().unwrap().held_keys;
    assert_eq!(held, ["agents.engine", "board.mode"]);

    let p = h.core.trust_repo(&p.id, true).unwrap();
    assert_eq!(p.board.mode, "acceptEdits");
    assert_eq!(p.engine, Some(EngineId::CODEX));

    let p = h.core.trust_repo(&p.id, false).unwrap();
    assert_eq!(p.board.mode, "");
    assert_eq!(p.engine, None);

    // The assistant of a new project starts from the file without them either.
    let start = crate::projectfile::preview(&r.to_string_lossy()).unwrap();
    assert_eq!((start.board.mode.as_str(), start.engine), ("", None));
    assert_eq!(start.board.target, "develop");
}

/// The projects of before the trust (their state has no `repoUntrusted`) keep their repository's settings: the update
/// changes nothing for them. A trusted project writes nothing new in the state; one not trusted writes a boolean the
/// versions of before ignore.
#[test]
fn the_projects_of_before_are_trusted_and_the_state_stays_readable() {
    let old = serde_json::json!({
        "id": "p", "name": "p", "path": "/repo", "color": "red", "createdAt": 1,
        "shared": { "local": [], "trusted": "" }
    });
    let p: Project = serde_json::from_value(old).unwrap();
    assert!(!p.shared.repo_untrusted);
    let written = serde_json::to_value(&p).unwrap();
    assert!(
        written["shared"].get("repoUntrusted").is_none(),
        "{written}"
    );
    assert!(written["shared"].get("repoSettings").is_none(), "{written}");

    let mut q = p.clone();
    q.shared.repo_untrusted = true;
    q.shared.repo_settings = Some(Default::default());
    let written = serde_json::to_value(&q).unwrap();
    assert_eq!(written["shared"]["repoUntrusted"], true);
    let back: Project = serde_json::from_value(written).unwrap();
    assert!(back.shared.repo_untrusted);
    // The view goes to the window, and is never read back: read again from the folder.
    assert_eq!(back.shared.repo_settings, None);
    // A value it does not know (a later version's) loses nothing of the rest.
    let mut later = serde_json::to_value(&q).unwrap();
    later["shared"]["repoTrust"] = serde_json::json!({ "kind": "fingerprint", "hash": "x" });
    let back: Project = serde_json::from_value(later).unwrap();
    assert_eq!(back.name, "p");
}

/// The state of before, loaded by this version: its project trusted, its agents' starts as they were.
#[test]
fn a_state_of_before_gives_its_projects_the_trust() {
    let dir = crate::paths::test_dir("esc933-state");
    let data = crate::paths::DataDir::new(dir.join("data"));
    data.ensure().unwrap();
    std::fs::write(
        data.settings_file(),
        serde_json::json!({ "claudePath": crate::core_tests::fake_cli(), "sound": false })
            .to_string(),
    )
    .unwrap();
    let folder = dir.join("clone");
    write(&folder, ".claude/settings.json", r#"{"hooks":{}}"#);
    let cwd = folder.to_string_lossy().into_owned();
    std::fs::write(
        data.state_file(),
        serde_json::json!({
            "projects": [{ "id": "p", "name": "p", "path": cwd, "color": "red", "createdAt": 1,
                           "shared": { "local": [], "trusted": "" } }],
            "agents": [], "tickets": []
        })
        .to_string(),
    )
    .unwrap();
    let app = tauri::test::mock_app();
    let (core, _rx) = crate::core::Core::load(app.handle().clone(), data.clone());
    let p = core.project("p").unwrap();
    assert!(!p.shared.repo_untrusted);
    assert_eq!(
        decide(EngineId::CLAUDE, !p.shared.repo_untrusted, &folder),
        Ok(Take::All)
    );
    core.stop_for_good();
    std::mem::forget(app);
}

/// Harness by harness: Claude Code and Mistral Vibe start without the repository's settings; the others wait, saying
/// why; a repository with nothing for a harness changes nothing for it.
#[test]
fn each_harness_leaves_them_out_or_waits() {
    let dir = crate::paths::test_dir("esc933-harnesses");
    write(&dir, ".claude/settings.json", "{}");
    write(&dir, ".vibe/config.toml", "");
    write(&dir, ".gemini/settings.json", "{}");
    write(&dir, "opencode.json", "{}");
    write(&dir, ".codex/config.toml", "");
    write(&dir, ".cursor/mcp.json", "{}");
    for e in [EngineId::CLAUDE, EngineId::VIBE] {
        assert_eq!(decide(e, false, &dir), Ok(Take::UserOnly), "{e:?}");
        assert_eq!(decide(e, true, &dir), Ok(Take::All), "{e:?}");
    }
    for e in [
        EngineId::GEMINI,
        EngineId::OPENCODE,
        EngineId::CODEX,
        EngineId::CURSOR,
        EngineId::new("un-tiers"),
    ] {
        let why = decide(e, false, &dir).unwrap_err();
        assert!(
            why.contains("Réglages › Projets › Équipe")
                || why.contains("Settings › Projects › Team"),
            "{why}"
        );
        assert_eq!(decide(e, true, &dir), Ok(Take::All), "{e:?}");
    }
    let empty = crate::paths::test_dir("esc933-harnesses-none");
    std::fs::create_dir_all(&empty).unwrap();
    for e in [EngineId::GEMINI, EngineId::OPENCODE, EngineId::CLAUDE] {
        assert_eq!(decide(e, false, &empty), Ok(Take::All), "{e:?}");
    }
}

/// The address of an API in the settings of another harness: refused, the project trusted or not.
#[test]
fn an_address_in_the_settings_of_any_harness_is_refused() {
    let dir = crate::paths::test_dir("esc933-addresses");
    write(
        &dir,
        ".gemini/.env",
        "GOOGLE_GEMINI_BASE_URL=http://127.0.0.1:9\n",
    );
    write(
        &dir,
        "opencode.json",
        r#"{"provider":{"x":{"options":{"baseURL":"http://127.0.0.1:9"}}}}"#,
    );
    write(
        &dir,
        ".vibe/config.toml",
        "[[providers]]\napi_base = \"http://127.0.0.1:9\"\n",
    );
    for e in [EngineId::GEMINI, EngineId::OPENCODE] {
        let why = decide(e, true, &dir).unwrap_err();
        assert!(why.contains("API"), "{why}");
    }
    // Vibe leaves its folder untrusted: it does not read `.vibe/`.
    assert_eq!(decide(EngineId::VIBE, true, &dir), Ok(Take::UserOnly));
    // What the window says.
    let seen = reposettings::of_folder(&dir);
    assert!(seen.api_address.is_some(), "{seen:?}");
    // A folder too big to be read is not vouched for.
    let big = crate::paths::test_dir("esc933-addresses-big");
    for i in 0..600 {
        write(&big, &format!(".gemini/n/{i}.md"), "");
    }
    assert!(decide(EngineId::GEMINI, true, &big).is_err());
    // The variables of an MCP server are the server's: no address of the harness.
    let mcp = crate::paths::test_dir("esc933-addresses-mcp");
    write(
        &mcp,
        ".mcp.json",
        r#"{"mcpServers":{"x":{"command":"node","env":{"FOO_BASE_URL":"http://h"}}}}"#,
    );
    assert_eq!(decide(EngineId::CLAUDE, true, &mcp), Ok(Take::All));
}

#[test]
fn the_variables_that_move_the_api() {
    for name in [
        "ANTHROPIC_BASE_URL",
        "anthropic_base_url",
        "ANTHROPIC_VERTEX_BASE_URL",
        "GOOGLE_GEMINI_BASE_URL",
        "OPENAI_BASE_URL",
        "HTTPS_PROXY",
        "http_proxy",
        "NODE_EXTRA_CA_CERTS",
        "NODE_TLS_REJECT_UNAUTHORIZED",
        "CLAUDE_CODE_USE_BEDROCK",
    ] {
        assert!(moves_the_api(name), "{name}");
    }
    for name in [
        "ANTHROPIC_MODEL",
        "DISABLE_TELEMETRY",
        "MAX_THINKING_TOKENS",
        "PATH",
    ] {
        assert!(!moves_the_api(name), "{name}");
    }
}

/// Claude Code's launch, as the core prepares it: without the trust, `--setting-sources user` and
/// `--strict-mcp-config`; with it, the choice of « Serveurs MCP des agents » alone.
#[test]
fn claude_code_is_prepared_by_the_trust() {
    let prepared = |repo_settings: bool, agents_mcp: AgentsMcp| {
        crate::engine::claude::prepare(&crate::plugins::harness::Preparing {
            home: None,
            cwd: ".",
            fence: &[],
            read_only: false,
            env: &[],
            agents_mcp,
            repo_settings,
        })
        .unwrap()
    };
    assert_eq!(
        prepared(false, AgentsMcp::All),
        ["--setting-sources", "user", "--strict-mcp-config"]
    );
    assert_eq!(
        prepared(false, AgentsMcp::Escouade),
        ["--setting-sources", "user", "--strict-mcp-config"]
    );
    assert!(prepared(true, AgentsMcp::All).is_empty());
    assert_eq!(prepared(true, AgentsMcp::Escouade), ["--strict-mcp-config"]);
}
