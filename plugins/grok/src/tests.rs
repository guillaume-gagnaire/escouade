use super::*;
use escouade_plugin_protocol::engine::{
    AccountLines, AccountRead, OneShotOutput, OneShotParams, TerminalLaunch, TerminalParams,
};
use serde_json::json;

fn params(weight: &str, model: &str) -> OneShotParams {
    OneShotParams {
        weight: weight.into(),
        cwd: "/tmp/projet".into(),
        system: "Réponds en une ligne.".into(),
        prompt: "Un nom pour cet agent ?".into(),
        model: model.into(),
        home: None,
        env_names: vec!["GROK_HOME".into(), "XAI_API_KEY".into()],
    }
}

#[test]
fn its_manifest_declares_grok_on_the_client_signed_in_by_authenticate() {
    let h = escouade_acp::plugin::harnesses_of(MANIFEST);
    assert_eq!(h.len(), 1);
    let grok = &h[0];
    assert_eq!(grok.id, "grok");
    assert_eq!(grok.name, "Grok Build");
    assert_eq!(grok.locate.names, ["grok"]);
    assert_eq!(grok.version_args, ["--version"]);
    assert_eq!(grok.account_var.as_deref(), Some("GROK_HOME"));
    assert_eq!(grok.key_var.as_deref(), Some("XAI_API_KEY"));
    assert_eq!(grok.update_command.as_deref(), Some("grok update"));
    let acp = grok.acp.as_ref().expect("its acp object");
    // `--no-auto-update` is an option of `grok` itself, refused after `agent stdio` (2.0.13).
    assert_eq!(acp.args, ["--no-auto-update", "agent", "stdio"]);
    // Grok's own requests served (GB-8): its question a question's card, the end of its mode plan « Plan à approuver ».
    assert_eq!(acp.extensions, ["grok"]);
    // Kept beside it: a client that does not know `grok` (escouade-acp before 0.1.9) asks them in its text.
    assert!(acp.questions_in_text);
    let auth = acp.authenticate.as_ref().expect("it asks to be signed in");
    assert!(auth.wanted());
    assert_eq!(auth.order(), ["xai.api_key", "cached_token"]);
    // Grok's session has three modes (2.0.13): `default` (« Agent »), `plan` and `ask`, its read-only one. « Agent »
    // asks each write and each command that does more than read once its Auto is off (`GROK_AUTO_PERMISSION_MODE=0`,
    // ESC-92): « Demander » goes on it as it is, « Édits auto » on it with `--permission-mode acceptEdits` and Bypass
    // with `--always-approve` (both at its launch, `by_mode`); Plan on `plan` (ESC-95).
    let modes: Vec<(&str, &str)> = acp
        .modes
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        modes,
        [
            ("acceptEdits", "default"),
            ("bypassPermissions", "default"),
            ("default", "default"),
            ("plan", "plan"),
        ]
    );
    assert_eq!(acp.read_only_mode.as_deref(), Some("ask"));
    // Grok 4.7 « has no effort levels »: none offered, none set.
    assert!(grok.efforts.is_empty());
    assert!(acp.efforts.is_empty());
    assert!(!grok.caps.effort);
    assert_eq!(grok.models[0].id, "grok-4.7");
    let tested = &grok.tested;
    assert_eq!(
        (tested.oldest.as_str(), tested.newest.as_str()),
        ("2.0.13", "2.0.13")
    );
}

#[test]
fn each_mode_launches_agent_with_its_options_and_auto_off() {
    let mut handle = handler();
    for (mode, read_only, args) in [
        ("default", false, vec!["--no-auto-update", "agent", "stdio"]),
        (
            "acceptEdits",
            false,
            vec![
                "--no-auto-update",
                "--permission-mode",
                "acceptEdits",
                "agent",
                "stdio",
            ],
        ),
        ("plan", false, vec!["--no-auto-update", "agent", "stdio"]),
        (
            "bypassPermissions",
            false,
            vec!["--no-auto-update", "agent", "--always-approve", "stdio"],
        ),
        // A read-only agent (its session on `ask`) gets neither, whatever its mode.
        (
            "acceptEdits",
            true,
            vec!["--no-auto-update", "agent", "stdio"],
        ),
        (
            "bypassPermissions",
            true,
            vec!["--no-auto-update", "agent", "stdio"],
        ),
    ] {
        let mut p = launch_params("/home/u/projet", &[], None, "fr");
        p["mode"] = json!(mode);
        p["readOnly"] = json!(read_only);
        let v = handle(method::LAUNCH, p).unwrap();
        assert_eq!(v["args"], json!(args), "{mode} {read_only}");
        // Its Auto, seeded from Claude Code's `permissions.defaultMode`, off in every mode: « Agent » asks (ESC-92).
        assert!(
            v["env"]
                .as_array()
                .unwrap()
                .contains(&json!({ "name": "GROK_AUTO_PERMISSION_MODE", "value": "0" })),
            "{mode}: {v}"
        );
    }
}

#[test]
fn a_fenced_agent_in_accept_edits_has_its_sandbox_and_its_mode_before_agent() {
    let mut handle = handler();
    let mut p = launch_params(
        "/home/u/projet",
        &["/home/u/clos"],
        Some("/home/u/.grok"),
        "fr",
    );
    p["mode"] = json!("acceptEdits");
    let v = handle(method::LAUNCH, p).unwrap();
    let args: Vec<&str> = v["args"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|a| a.as_str())
        .collect();
    let agent = args.iter().position(|a| *a == "agent").unwrap();
    assert_eq!(&args[agent..], ["agent", "stdio"]);
    let before = &args[..agent];
    assert!(before
        .windows(2)
        .any(|w| w == ["--permission-mode", "acceptEdits"]));
    assert!(before.contains(&"--sandbox"), "{args:?}");
}

#[test]
fn its_launch_turns_off_its_own_update_and_what_it_reads_of_claude_code_and_cursor_and_declares_it()
{
    let m: serde_json::Value = serde_json::from_str(MANIFEST).unwrap();
    let declared: Vec<&str> = m["permissions"]["env"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|v| v.as_str())
        .collect();
    let env = &m["contributes"]["harnesses"][0]["acp"]["env"];
    for (name, value) in [
        ("GROK_DISABLE_AUTOUPDATER", "1"),
        ("GROK_AUTO_PERMISSION_MODE", "0"),
        ("GROK_CLAUDE_MCPS_ENABLED", "0"),
        ("GROK_CURSOR_MCPS_ENABLED", "0"),
        ("GROK_CLAUDE_HOOKS_ENABLED", "0"),
        ("GROK_CURSOR_HOOKS_ENABLED", "0"),
    ] {
        assert_eq!(env[name], value, "{name}");
        assert!(declared.contains(&name), "{name} declared");
    }
    for given in ["GROK_HOME", "XAI_API_KEY"] {
        assert!(declared.contains(&given), "{given} declared");
    }
}

#[test]
fn a_text_goes_by_p_on_its_input_with_no_tool_but_reading() {
    let l = oneshot::launch(&params("light", "grok-build"), "fr").unwrap();
    assert_eq!(
        l.args,
        [
            "--no-auto-update",
            "--output-format",
            "json",
            "--permission-mode",
            "dontAsk",
            "-m",
            "grok-build",
            "-p"
        ]
    );
    let input = l.input.as_deref().unwrap();
    assert!(
        input.starts_with("<instructions>\nRéponds en une ligne.\n</instructions>"),
        "{input}"
    );
    assert!(input.ends_with("Un nom pour cet agent ?"));
    assert!(l
        .env
        .iter()
        .any(|v| v.name == "GROK_DISABLE_AUTOUPDATER" && v.value == "1"));
    assert!(l
        .env
        .iter()
        .any(|v| v.name == "GROK_CLAUDE_MCPS_ENABLED" && v.value == "0"));
    // The account's variables are the core's: never a value of the plugin's.
    assert!(!l
        .env
        .iter()
        .any(|v| v.name == "GROK_HOME" || v.name == "XAI_API_KEY"));
    let r = oneshot::launch(&params("reading", ""), "fr").unwrap();
    assert_eq!(
        r.args,
        [
            "--no-auto-update",
            "--output-format",
            "json",
            "--permission-mode",
            "dontAsk",
            "--allow",
            "Read",
            "-p"
        ]
    );
    // A model that would be an option is left out.
    let odd = oneshot::launch(&params("light", "--always-approve"), "fr").unwrap();
    assert!(
        !odd.args.iter().any(|a| a == "--always-approve"),
        "{:?}",
        odd.args
    );
    assert!(oneshot::launch(&params("given", ""), "fr").is_err());
}

#[test]
fn its_answer_is_the_text_of_its_json_object() {
    let out = |stdout: &str, stderr: &str| OneShotOutput {
        stdout: stdout.into(),
        stderr: stderr.into(),
        code: Some(0),
    };
    let said = json!({ "text": "  grok-agent \n", "sessionId": "s-1", "stopReason": "end_turn" })
        .to_string();
    assert_eq!(
        oneshot::read(&out(&said, ""), "fr").unwrap().text,
        "grok-agent"
    );
    // Lines before it (a notice) do not hide it.
    let noisy = format!("Checking for updates… skipped\n{said}\n");
    assert_eq!(
        oneshot::read(&out(&noisy, ""), "fr").unwrap().text,
        "grok-agent"
    );
    let e = oneshot::read(&out("", "Error: not signed in\n"), "fr").unwrap_err();
    assert_eq!(e, "Error: not signed in");
    assert_eq!(
        oneshot::read(&out("", ""), "en").unwrap_err(),
        "Grok Build gave no answer"
    );
    let failed = json!({ "error": { "message": "quota exceeded" } }).to_string();
    assert_eq!(
        oneshot::read(&out(&failed, ""), "fr").unwrap_err(),
        "quota exceeded"
    );
    let empty = json!({ "text": "", "stopReason": "refusal" }).to_string();
    assert!(oneshot::read(&out(&empty, ""), "fr")
        .unwrap_err()
        .contains("refusal"));
}

#[test]
fn what_is_not_its_own_goes_to_the_acp_client_and_what_neither_knows_is_refused() {
    let mut handle = handler();
    let launch = handle(
        method::ONE_SHOT,
        serde_json::to_value(params("light", "grok-build")).unwrap(),
    )
    .unwrap();
    assert_eq!(launch["args"].as_array().unwrap().last().unwrap(), "-p");
    let e = handle("nothing/here", json!({})).unwrap_err();
    assert_eq!(e.code, escouade_plugin_protocol::code::METHOD_NOT_FOUND);
}

fn view(over: impl FnOnce(&mut TerminalParams)) -> TerminalParams {
    let mut p = TerminalParams {
        agent: "tui-a1".into(),
        cwd: "/x/repo".into(),
        hook_url: "http://127.0.0.1:4120/hook".into(),
        hook_token_var: "ESCOUADE_HOOK_TOKEN".into(),
        hook_url_var: "ESCOUADE_HOOK_URL".into(),
        home: Some("/h/comptes/grok-pro".into()),
        private_file: "/data/tui/a1.json".into(),
        model: "grok-build".into(),
        effort: "high".into(),
        mode: "default".into(),
        session: Some("0b6f0c0e-1111-4222-8333-444455556666".into()),
        ..TerminalParams::default()
    };
    over(&mut p);
    p
}

fn pair(a: &[String], k: &str) -> Option<String> {
    a.windows(2).find(|w| w[0] == k).map(|w| w[1].clone())
}

#[test]
fn its_interface_resumes_the_agents_session_in_its_grok_home_never_trusting_the_folder() {
    let t = terminal::launch(&view(|_| {}));
    let l = &t.launch;
    assert_eq!(
        pair(&l.args, "--resume").as_deref(),
        Some("0b6f0c0e-1111-4222-8333-444455556666")
    );
    assert!(l.args.iter().any(|a| a == "--no-auto-update"));
    assert_eq!(pair(&l.args, "-m").as_deref(), Some("grok-build"));
    assert_eq!(pair(&l.args, "--effort").as_deref(), Some("high"));
    assert!(
        !l.args
            .iter()
            .any(|a| a == "--trust" || a.starts_with("--trust=")),
        "{:?}",
        l.args
    );
    let env = |k: &str| l.env.iter().rfind(|v| v.name == k).map(|v| v.value.clone());
    assert_eq!(env("GROK_HOME").as_deref(), Some("/h/comptes/grok-pro"));
    assert_eq!(
        env("ESCOUADE_HOOK_URL").as_deref(),
        Some("http://127.0.0.1:4120/hook")
    );
    assert_eq!(env("GROK_DISABLE_AUTOUPDATER").as_deref(), Some("1"));
    assert_eq!(env("GROK_CLAUDE_HOOKS_ENABLED").as_deref(), Some("0"));
    // Nothing of a read-only discussion is held by its interface: never said held.
    assert!(
        !terminal::launch(&view(|p| p.read_only = true))
            .launch
            .read_only
    );
    // A new agent: a session under the id Escouade gives it.
    let new = terminal::launch(&view(|p| {
        p.session = None;
        p.new_session = Some("n-1".into());
    }));
    assert_eq!(
        pair(&new.launch.args, "--session-id").as_deref(),
        Some("n-1")
    );
    assert!(!new.launch.args.iter().any(|a| a == "--resume"));
}

#[test]
fn its_hooks_are_http_hooks_to_escouade_written_in_its_grok_home_alone_with_the_tokens_variable() {
    let t = terminal::launch(&view(|_| {}));
    assert_eq!(t.launch.files.len(), 1);
    let file = &t.launch.files[0];
    assert_eq!(file.path, "/h/comptes/grok-pro/hooks/escouade.json");
    assert!(!file.path.starts_with("/x/repo"), "never in the project");
    let doc: serde_json::Value = serde_json::from_str(&file.text).unwrap();
    for event in terminal::EVENTS {
        let hook = &doc["hooks"][event][0]["hooks"][0];
        assert_eq!(hook["type"], "http", "{event}");
        assert_eq!(
            hook["url"],
            format!("http://127.0.0.1:4120/hook?event={event}")
        );
        assert_eq!(
            hook["headers"]["Authorization"],
            "Bearer ${ESCOUADE_HOOK_TOKEN}"
        );
        assert_eq!(hook["allowedEnvVars"], json!(["ESCOUADE_HOOK_TOKEN"]));
    }
    // Under Windows, with its separators.
    let win = terminal::launch(&view(|p| p.home = Some(r"C:\Users\ada\.grok".into())));
    assert_eq!(
        win.launch.files[0].path,
        r"C:\Users\ada\.grok\hooks\escouade.json"
    );
    // Without its GROK_HOME, no file is written anywhere.
    assert!(terminal::launch(&view(|p| p.home = None))
        .launch
        .files
        .is_empty());
}

#[test]
fn its_modes_and_its_instructions_go_by_its_options_and_a_model_that_is_an_option_is_left_out() {
    let mode = |m: &str| terminal::launch(&view(|p| p.mode = m.into())).launch.args;
    assert!(mode("plan").iter().any(|a| a == "--plan"));
    assert_eq!(
        pair(&mode("acceptEdits"), "--permission-mode").as_deref(),
        Some("acceptEdits")
    );
    assert!(mode("bypassPermissions")
        .iter()
        .any(|a| a == "--always-approve"));
    assert!(!mode("default")
        .iter()
        .any(|a| a == "--always-approve" || a == "--plan"));
    let odd = terminal::launch(&view(|p| p.model = "--always-approve".into()))
        .launch
        .args;
    assert!(!odd.iter().any(|a| a == "--always-approve"), "{odd:?}");
    let rules = terminal::launch(&view(|p| {
        p.append_prompt = Some("Ticket ESC-1\nfais ça".into())
    }))
    .launch
    .args;
    assert_eq!(
        pair(&rules, "--rules").as_deref(),
        Some("Ticket ESC-1 fais ça")
    );
    // Escouade's server goes to its agents by ACP: its interface says it goes without.
    let granted = terminal::launch(&view(|p| {
        p.escouade = Some(escouade_plugin_protocol::engine::Grant {
            url: "http://127.0.0.1:4121/mcp".into(),
            token: "tok".into(),
        });
        p.lang = "fr".into();
    }));
    assert!(granted.warn.as_deref().unwrap().contains("serveur MCP"));
    assert!(!granted
        .launch
        .args
        .iter()
        .chain(granted.launch.files.iter().map(|f| &f.text))
        .any(|a| a.contains("tok")));
}

#[test]
fn the_models_of_an_account_are_what_grok_models_lists() {
    let step = account::read(&AccountRead {
        read: "models".into(),
        ..AccountRead::default()
    });
    assert_eq!(
        step.launch.as_ref().unwrap().args,
        ["--no-auto-update", "models"]
    );
    assert!(account::read(&AccountRead {
        read: "hooks".into(),
        ..AccountRead::default()
    })
    .error
    .is_some());
    let lines =
        |lines: &[&str], ended: bool, code: Option<i32>, state: serde_json::Value| AccountLines {
            read: "models".into(),
            state,
            lines: lines.iter().map(|l| l.to_string()).collect(),
            ended,
            code,
        };
    let more = account::lines(&lines(
        &["Available models:", "grok-4.3-fast"],
        false,
        None,
        json!({ "listed": "" }),
    ));
    assert!(more.done.is_none());
    let done = account::lines(&lines(
        &["  grok-build (default)", "grok-4.3-fast"],
        true,
        Some(0),
        more.state,
    ));
    let models = done.done.unwrap();
    let ids: Vec<&str> = models
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["grok-4.3-fast", "grok-build"]);
    assert_eq!(models[1]["default"], true);
    // Grok 4.7 « has no effort levels » (2.0.13): none offered.
    assert_eq!(models[0]["efforts"], json!([]));
    // What 2.0.13 prints (GB-7, a Free account signed in by Cursor): a mark before the model, `(default)` after.
    let real = account::lines(&lines(
        &[
            "You are logged in with cursor.com.",
            "",
            "Default model: grok-4.7",
            "",
            "Available models:",
            "  * grok-4.7 (default)",
            "    grok-4.3-fast",
        ],
        true,
        Some(0),
        json!({ "listed": "" }),
    ))
    .done
    .unwrap();
    let ids: Vec<&str> = real
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m["id"].as_str().unwrap())
        .collect();
    assert_eq!(ids, ["grok-4.7", "grok-4.3-fast"]);
    assert_eq!(real[0]["default"], true);
    assert_eq!(real[1]["default"], false);
    // Failed, or none listed: none.
    assert!(
        account::lines(&lines(&["Error: not signed in"], true, Some(1), json!({})))
            .done
            .unwrap()
            .is_null()
    );
    // By the handler.
    let mut handle = handler();
    let read = handle(method::ACCOUNT_READ, json!({ "read": "models" })).unwrap();
    assert_eq!(read["launch"]["args"][1], "models");
    let launch = handle(
        method::TERMINAL_LAUNCH,
        serde_json::to_value(view(|_| {})).unwrap(),
    )
    .unwrap();
    assert_eq!(launch["args"][0], "--resume");
}

/// The params of an agent's launch, fenced by `fence`, its account in `home`.
fn launch_params(cwd: &str, fence: &[&str], home: Option<&str>, lang: &str) -> Value {
    json!({
        "agent": "a-1",
        "cwd": cwd,
        "model": "grok-build",
        "mode": "default",
        "fence": fence,
        "home": home,
        "lang": lang,
        "described": serde_json::to_value(escouade_acp::plugin::harnesses_of(MANIFEST).remove(0)).unwrap(),
    })
}

/// A folder of the tests, made empty.
fn scratch(name: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("escouade-grok-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

#[test]
fn a_fenced_agent_on_macos_or_linux_runs_in_a_profile_of_its_own_that_denies_the_fence() {
    let mut handle = handler();
    let home = "/home/u/.escouade/comptes/grok-1";
    let fence = ["/home/u/prive", "/home/u/.escouade/agents/b/"];
    let v = handle(
        method::LAUNCH,
        launch_params("/home/u/projet", &fence, Some(home), "fr"),
    )
    .unwrap();
    let l: escouade_plugin_protocol::engine::Launch = serde_json::from_value(v).unwrap();
    let name = sandbox::profile_name(&fence.map(String::from), None);
    assert!(name.starts_with("escouade-"), "{name}");
    assert_eq!(
        l.args,
        [
            "--no-auto-update",
            "--sandbox",
            name.as_str(),
            "agent",
            "stdio"
        ]
    );
    assert!(l.fence_applied, "the fence in its launch");
    assert!(!l.fence_by_client, "held by its sandbox, not by the client");
    assert_eq!(l.files.len(), 1);
    let file = &l.files[0];
    assert_eq!(file.path, format!("{home}/sandbox.toml"));
    let text = &file.text;
    assert!(text.contains(&format!("[profiles.{name}]")), "{text}");
    assert!(text.contains("extends = \"workspace\""), "{text}");
    assert!(
        text.contains(r#"deny = ["/home/u/prive", "/home/u/prive/**", "/home/u/.escouade/agents/b", "/home/u/.escouade/agents/b/**"]"#),
        "{text}"
    );
    assert!(!text.contains("strict"), "{text}");
    // The same fence, the same profile; another fence, another.
    assert_eq!(
        name,
        sandbox::profile_name(&[fence[1].into(), fence[0].into()], None)
    );
    assert_ne!(name, sandbox::profile_name(&[fence[0].into()], None));
    // No fence: the launch of the client as it was, no sandbox.
    let v = handle(
        method::LAUNCH,
        launch_params("/home/u/projet", &[], Some(home), "fr"),
    )
    .unwrap();
    let l: escouade_plugin_protocol::engine::Launch = serde_json::from_value(v).unwrap();
    assert_eq!(l.args, ["--no-auto-update", "agent", "stdio"]);
    assert!(l.files.is_empty() && !l.fence_applied);
}

#[test]
fn a_fenced_agent_on_windows_is_refused_with_its_reason_in_french_and_english() {
    for (lang, said) in [
        ("fr", "Grok Build n’a pas de bac à sable sous Windows : la clôture des projets privés ne tiendrait pas, l’agent ne démarre pas dans ce projet privé."),
        ("en", "Grok Build has no sandbox on Windows: the fence of private projects wouldn’t hold, the agent doesn’t start in this private project."),
    ] {
        let mut handle = handler();
        let e = handle(
            method::LAUNCH,
            launch_params(r"C:\Users\u\projet", &["C:/Users/u/prive"], Some(r"C:\Users\u\.escouade\grok-1"), lang),
        )
        .unwrap_err();
        assert_eq!(e.message, said);
        // Not fenced, it starts there as anywhere.
        let mut handle = handler();
        assert!(handle(method::LAUNCH, launch_params(r"C:\Users\u\projet", &[], None, lang)).is_ok());
    }
    // Under WSL its paths are Linux's: its sandbox holds.
    let mut handle = handler();
    let v = handle(
        method::LAUNCH,
        launch_params(
            "/mnt/c/Users/u/projet",
            &["/mnt/c/Users/u/prive"],
            Some("/mnt/c/Users/u/.escouade/grok-1"),
            "fr",
        ),
    )
    .unwrap();
    assert!(v["args"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == "--sandbox"));
}

#[test]
fn an_account_with_no_folder_of_its_own_is_refused_in_a_private_project() {
    let mut handle = handler();
    let e = handle(
        method::LAUNCH,
        launch_params("/home/u/projet", &["/home/u/prive"], None, "en"),
    )
    .unwrap_err();
    assert!(e.message.contains("this account has none"), "{}", e.message);
}

#[test]
fn the_profile_file_keeps_what_it_held_and_writes_its_own_profile_again() {
    let existing = "[sandbox]\nauto_allow_bash = false\n\n[profiles.mine]\nextends = \"strict\"\ndeny = [\"/x\"]\n\n# Escouade: the fence of private projects for its agents of Grok Build, written at each launch.\n[profiles.escouade-1]\nextends = \"workspace\"\ndeny = [\"/old\"]\n\n[profiles.escouade-2]\nextends = \"workspace\"\ndeny = [\"/other\"]\n";
    let new = sandbox::section("escouade-1", &["/new".into()], None);
    let out = sandbox::merged(existing, "escouade-1", &new);
    assert!(
        out.contains("[profiles.mine]\nextends = \"strict\"\ndeny = [\"/x\"]"),
        "{out}"
    );
    assert!(
        out.contains("[profiles.escouade-2]\nextends = \"workspace\"\ndeny = [\"/other\"]"),
        "{out}"
    );
    assert!(!out.contains("/old"), "{out}");
    assert_eq!(out.matches("[profiles.escouade-1]").count(), 1, "{out}");
    assert_eq!(out.matches("# Escouade:").count(), 1, "{out}");
    assert!(out.ends_with(&new));
    // Written again, the same.
    assert_eq!(sandbox::merged(&out, "escouade-1", &new), out);
    assert_eq!(sandbox::merged("", "escouade-1", &new), new);
}

#[test]
fn the_git_of_a_worktree_s_repository_is_writable_in_its_profile() {
    let dir = scratch("worktree");
    let repo = dir.join("depot");
    let wt = repo.join(".claude").join("worktrees").join("t-1");
    std::fs::create_dir_all(repo.join(".git").join("worktrees").join("t-1")).unwrap();
    std::fs::create_dir_all(&wt).unwrap();
    let slash = |p: &std::path::Path| p.to_string_lossy().replace('\\', "/");
    let gitdir = slash(&repo.join(".git").join("worktrees").join("t-1"));
    std::fs::write(wt.join(".git"), format!("gitdir: {gitdir}\n")).unwrap();
    assert_eq!(
        sandbox::repository_git(&slash(&wt)).as_deref(),
        Some(slash(&repo.join(".git")).as_str())
    );
    // A folder that holds its `.git` itself, or none: nothing to add.
    assert_eq!(sandbox::repository_git(&slash(&repo)), None);
    assert_eq!(sandbox::repository_git(&slash(&dir)), None);
    let s = sandbox::section("escouade-1", &["/p".into()], Some("/r/.git"));
    assert!(s.contains("read_write = [\"/r/.git\"]"), "{s}");
    // A path with a quote or a backslash stays one string of TOML.
    let odd = sandbox::section("escouade-1", &["/a \"b\"\\c".into()], None);
    assert!(odd.contains(r#""/a \"b\"\\c""#), "{odd}");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn an_agent_given_again_to_the_plugin_started_again_has_its_fence_in_its_sandbox() {
    let mut handle = handler();
    let attach = |fence: &[&str]| {
        json!({
            "agent": "a-2",
            "cwd": "/home/u/projet",
            "model": "grok-build",
            "mode": "default",
            "fence": fence,
            "described": serde_json::to_value(escouade_acp::plugin::harnesses_of(MANIFEST).remove(0)).unwrap(),
        })
    };
    assert!(handle(method::ATTACH, attach(&["/home/u/prive"])).is_ok());
    assert!(handle(method::ATTACH, attach(&["C:/Users/u/prive"])).is_ok());
}

#[test]
fn a_fenced_path_that_reads_as_a_glob_is_denied_whatever_grok_makes_of_it() {
    assert_eq!(
        sandbox::denied(&["/p/projet[1]".into(), "/q/".into(), "/q".into()]),
        [
            "/p/projet[1]",
            "/p/projet[1]/**",
            "/p/projet?1?",
            "/p/projet?1?/**",
            "/q",
            "/q/**"
        ]
    );
}

#[test]
fn its_interface_in_a_private_project_runs_in_the_same_sandbox_and_is_refused_under_windows() {
    let home = "/home/u/.escouade/comptes/grok-1";
    let fence = ["/home/u/prive"];
    let p = view(|p| {
        p.cwd = "/home/u/projet".into();
        p.home = Some(home.into());
        p.fence = fence.iter().map(|f| f.to_string()).collect();
        p.lang = "fr".into();
    });
    let v = handler()(method::TERMINAL_LAUNCH, serde_json::to_value(&p).unwrap()).unwrap();
    let t: TerminalLaunch = serde_json::from_value(v).unwrap();
    let name = sandbox::profile_name(&fence.map(String::from), None);
    assert_eq!(
        pair(&t.launch.args, "--sandbox").as_deref(),
        Some(name.as_str())
    );
    assert!(t.launch.fence_applied && !t.launch.fence_by_client);
    let paths: Vec<&str> = t.launch.files.iter().map(|f| f.path.as_str()).collect();
    assert_eq!(
        paths,
        [
            format!("{home}/hooks/escouade.json"),
            format!("{home}/sandbox.toml")
        ]
    );
    assert!(t.launch.files[1]
        .text
        .contains(&format!("[profiles.{name}]")));
    // Under Windows: refused, as its process is.
    let p = view(|p| {
        p.cwd = r"C:\Users\u\projet".into();
        p.home = Some(r"C:\Users\u\.escouade\grok-1".into());
        p.fence = vec!["C:/Users/u/prive".into()];
        p.lang = "en".into();
    });
    let e = handler()(method::TERMINAL_LAUNCH, serde_json::to_value(&p).unwrap()).unwrap_err();
    assert_eq!(e.message, sandbox::refused_on_windows("en"));
    // Not fenced: no sandbox.
    let v = handler()(
        method::TERMINAL_LAUNCH,
        serde_json::to_value(view(|_| {})).unwrap(),
    )
    .unwrap();
    assert!(!v["args"]
        .as_array()
        .unwrap()
        .iter()
        .any(|a| a == "--sandbox"));
}

/// What `grok usage --json` wrote on a Free account (2.0.13, GB-9): its plan's limit, half used, reset the next month.
const USAGE_FREE: &str = r#"{
  "status": "ok",
  "plan": "Free",
  "period": null,
  "usedPercent": 51.0,
  "resetsAt": "2027-01-02T08:58:16Z",
  "payAsYouGo": {
    "mode": "disabled"
  },
  "partialFailure": null
}"#;

#[test]
fn the_quota_of_an_account_is_what_grok_usage_json_tells() {
    let step = account::read(&AccountRead {
        read: "quota".into(),
        ..AccountRead::default()
    });
    let launch = step.launch.as_ref().unwrap();
    assert_eq!(launch.args, ["--no-auto-update", "usage", "--json"]);
    assert!(launch
        .env
        .iter()
        .any(|e| e.name == "GROK_DISABLE_AUTOUPDATER" && e.value == "1"));
    let lines =
        |lines: Vec<&str>, ended: bool, code: Option<i32>, state: serde_json::Value| AccountLines {
            read: "quota".into(),
            state,
            lines: lines.into_iter().map(str::to_string).collect(),
            ended,
            code,
        };
    let all: Vec<&str> = USAGE_FREE.lines().collect();
    let more = account::lines(&lines(all[..4].to_vec(), false, None, step.state));
    assert!(more.done.is_none() && more.error.is_none());
    let done = account::lines(&lines(all[4..].to_vec(), true, Some(0), more.state));
    assert_eq!(
        done.done.unwrap(),
        json!({ "meters": [{ "minutes": null, "pct": 51.0, "resetsAt": 1_798_880_296_000_i64 }] })
    );
    // Not signed in (« Error: Not signed in. », its code 1), or a status that tells no share: failed, the last values stand.
    let out = account::lines(&lines(Vec::new(), true, Some(1), json!({ "listed": "" })));
    assert!(out.done.is_none() && out.error.is_some());
    let failed = account::lines(&lines(
        vec![r#"{"status":"unavailable","usedPercent":null,"partialFailure":"backend"}"#],
        true,
        Some(0),
        json!({ "listed": "" }),
    ));
    assert!(failed.error.unwrap().contains("unavailable"));
    // By the handler.
    let mut handle = handler();
    let read = handle(method::ACCOUNT_READ, json!({ "read": "quota" })).unwrap();
    assert_eq!(read["launch"]["args"][1], "usage");
}

#[test]
fn its_reset_date_reads_as_epoch_milliseconds() {
    assert_eq!(account::rfc3339_ms("1970-01-01T00:00:00Z"), Some(0));
    assert_eq!(
        account::rfc3339_ms("2027-01-02T08:58:16Z"),
        Some(1_798_880_296_000)
    );
    assert_eq!(
        account::rfc3339_ms("2027-01-02T09:58:16.25+01:00"),
        Some(1_798_880_296_250)
    );
    assert_eq!(
        account::rfc3339_ms("2024-02-29T00:00:00Z"),
        Some(1_709_164_800_000)
    );
    for bad in ["", "demain", "2027-13-02T08:58:16Z", "2027-01-02T08:58:16"] {
        assert_eq!(account::rfc3339_ms(bad), None, "{bad}");
    }
}

/// The models of 2.0.13 on a Free account, as `tests/fixtures/grok/*.jsonl` recorded them (GB-7).
const MODELS_RECORDED: &str = r#"{"currentModelId":"grok-4.7","availableModels":[{"modelId":"grok-4.7","name":"Grok 4.7","description":"SpaceXAI's most powerful model, built for complex coding and knowledge work.","_meta":{"agentType":"grok-build-plan","totalContextTokens":256000}}],"_meta":{"acceptsUnlistedModelIds":true}}"#;

/// What `grok agent stdio` (2.0.13) wrote of its models and its turns in the flows `tests/fixtures/grok/<name>.jsonl`
/// recorded (GB-7), copied here for a plugin built alone in its folder: `_x.ai/models/update`, the answer to `session/new`
/// (its modes and options left out), its `_x.ai/session_notification`, a turn its quota refused.
fn recorded(name: &str) -> Vec<String> {
    let models: serde_json::Value = serde_json::from_str(MODELS_RECORDED).unwrap();
    let session = match name {
        "init-session.jsonl" => "b19d2939-94f3-482d-8def-87bcfeb49ca6",
        "rate-limit.jsonl" => "0bb25f82-ca6c-4684-b1bf-679ebfcedd43",
        other => panic!("not copied: {other}"),
    };
    let refused = json!({ "code": -32003, "message": "Rate limited", "data": {
        "message": "You've hit your usage limit: Get Cursor Pro for more Agent usage, unlimited Tab, and more.",
        "failure": "rate_limited_changeable" } });
    let mut frames = vec![
        json!({ "jsonrpc": "2.0", "method": "_x.ai/models/update", "params": models }),
        json!({ "jsonrpc": "2.0", "id": 3, "result": { "sessionId": session, "models": models } }),
    ];
    if name == "init-session.jsonl" {
        frames.push(json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification", "params": {
            "sessionId": session, "update": { "sessionUpdate": "model_changed", "model_id": "grok-4.7" } } }));
    } else {
        frames.push(json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification", "params": {
            "sessionId": session, "update": { "sessionUpdate": "turn_completed",
            "prompt_id": "b9b77a9b-3401-4918-8acb-8956a576f02a", "stop_reason": "rate_limit", "error": refused,
            "elapsed_ms": 837 } } }));
        frames.push(json!({ "jsonrpc": "2.0", "id": 4, "error": refused }));
    }
    frames.iter().map(|f| f.to_string()).collect()
}

fn contexts(items: &[escouade_plugin_protocol::engine::Item]) -> Vec<(Option<u64>, Option<u64>)> {
    items
        .iter()
        .filter_map(|i| match i {
            escouade_plugin_protocol::engine::Item::Context { tokens, window } => {
                Some((*tokens, *window))
            }
            _ => None,
        })
        .collect()
}

#[test]
fn the_context_of_an_agent_is_what_acp_tells_of_its_model_and_its_turns() {
    use escouade_plugin_protocol::engine::{Item, TurnUsage};
    let mut told = context::Told::default();
    // Its session opened (2.0.13): the window of its model, `totalContextTokens` of `grok-4.7`, and no tokens yet.
    let mut items = Vec::new();
    told.frames(&recorded("init-session.jsonl"), &mut items);
    assert_eq!(contexts(&items), [(None, Some(256_000))]);
    // Told again, nothing changed: nothing said.
    let mut items = Vec::new();
    told.frames(&recorded("init-session.jsonl"), &mut items);
    assert!(contexts(&items).is_empty());
    let session = "b19d2939-94f3-482d-8def-87bcfeb49ca6";
    let frame = |v: serde_json::Value| v.to_string();
    // A turn: its usage in `turn_completed`, then in the `_meta` of the answer, which the client ended with none.
    let usage = json!({ "inputTokens": 19_093, "outputTokens": 100, "cachedReadTokens": 2_560, "reasoningTokens": 40 });
    let mut items = vec![Item::Turn {
        interrupted: false,
        limited: None,
        usage: TurnUsage::default(),
        error: None,
        entry: None,
    }];
    told.frames(
        &[
            frame(json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification",
                "params": { "sessionId": session, "update": { "sessionUpdate": "turn_completed", "stop_reason": "end_turn", "usage": usage } } })),
            frame(json!({ "jsonrpc": "2.0", "id": 4, "result": { "stopReason": "end_turn",
                "_meta": { "totalTokens": 19_193, "inputTokens": 19_093, "outputTokens": 100, "cachedReadTokens": 2_560, "reasoningTokens": 40 } } })),
        ],
        &mut items,
    );
    assert_eq!(contexts(&items), [(Some(19_193), Some(256_000))]);
    // The cache inside its input (`totalTokens` = input + output): apart, as Escouade counts it.
    assert!(
        matches!(&items[1], Item::Turn { usage, .. } if *usage == TurnUsage { input: 16_533, output: 100, cache: 2_560, cost: 0.0 }),
        "{items:?}"
    );
    // A turn of several calls: its last call (`turn_usage`) says the context, not the turn's sum.
    let mut items = Vec::new();
    told.frames(
        &[
            frame(json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification",
                "params": { "sessionId": session, "update": { "sessionUpdate": "turn_usage", "usage": { "totalTokens": 20_000 } } } })),
            frame(json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification",
                "params": { "sessionId": session, "update": { "sessionUpdate": "turn_usage", "usage": { "totalTokens": 21_500 } } } })),
            // A subagent's session: left aside.
            frame(json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification",
                "params": { "sessionId": "un-sous-agent", "update": { "sessionUpdate": "turn_usage", "usage": { "totalTokens": 3 } } } })),
            frame(json!({ "jsonrpc": "2.0", "id": 5, "result": { "stopReason": "end_turn", "_meta": { "totalTokens": 41_500 } } })),
        ],
        &mut items,
    );
    assert_eq!(contexts(&items), [(Some(21_500), Some(256_000))]);
    // Another model (`config_option_update`), of another window (`_x.ai/models/update`); a variant takes its model's.
    let mut items = Vec::new();
    told.frames(
        &[
            frame(json!({ "jsonrpc": "2.0", "method": "_x.ai/models/update", "params": { "currentModelId": "grok-4.7",
                "availableModels": [{ "modelId": "grok-4.7", "_meta": { "totalContextTokens": 256_000 } },
                                    { "modelId": "grok-5", "_meta": { "totalContextTokens": 1_000_000 } }] } })),
            frame(json!({ "jsonrpc": "2.0", "method": "session/update", "params": { "sessionId": session,
                "update": { "sessionUpdate": "config_option_update", "configOptions": [{ "id": "model", "currentValue": "grok-5" }] } } })),
        ],
        &mut items,
    );
    assert_eq!(contexts(&items), [(Some(21_500), Some(1_000_000))]);
    told.set_model("grok-4.7-medium");
    let mut items = Vec::new();
    told.frames(&[], &mut items);
    assert_eq!(contexts(&items), [(Some(21_500), Some(256_000))]);
}

/// The end of a turn goes alone to the agent, and the core acts on it at once (the temperature of its cache saved with
/// its context, the agent shown and saved, the overseer's measure): what its context holds is told before it, never in
/// the frame after (ESC-100: 0 read at the end of the first turn under Linux).
#[test]
fn the_context_of_a_turn_is_told_before_its_end() {
    use escouade_plugin_protocol::engine::{Item, TurnUsage};
    let mut told = context::Told::default();
    let mut items = Vec::new();
    told.frames(&recorded("init-session.jsonl"), &mut items);
    let session = "b19d2939-94f3-482d-8def-87bcfeb49ca6";
    let turn = || Item::Turn {
        interrupted: false,
        limited: None,
        usage: TurnUsage::default(),
        error: None,
        entry: None,
    };
    let text = || Item::Text {
        text: "Grok a reçu : bonjour".into(),
        parent: None,
        id: None,
    };
    // Its usage and its answer in one batch, the client's items ending with the turn's end.
    let mut items = vec![text(), turn()];
    told.frames(
        &[
            json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification",
                "params": { "sessionId": session, "update": { "sessionUpdate": "turn_completed", "stop_reason": "end_turn",
                    "usage": { "totalTokens": 1_380, "inputTokens": 1_300, "outputTokens": 80 } } } })
            .to_string(),
            json!({ "jsonrpc": "2.0", "id": 4, "result": { "stopReason": "end_turn", "_meta": { "totalTokens": 1_380 } } })
                .to_string(),
        ],
        &mut items,
    );
    assert!(
        matches!(
            items.as_slice(),
            [
                Item::Text { .. },
                Item::Context {
                    tokens: Some(1_380),
                    window: Some(256_000)
                },
                Item::Turn { .. }
            ]
        ),
        "{items:?}"
    );
    // The answer alone, its context grown: told before the turn's end too.
    let mut items = vec![turn()];
    told.frames(
        &[json!({ "jsonrpc": "2.0", "id": 5, "result": { "stopReason": "end_turn", "_meta": { "totalTokens": 2_500 } } })
            .to_string()],
        &mut items,
    );
    assert!(
        matches!(
            items.as_slice(),
            [
                Item::Context {
                    tokens: Some(2_500),
                    ..
                },
                Item::Turn { .. }
            ]
        ),
        "{items:?}"
    );
    // No turn's end: after the client's items, as before.
    let mut items = vec![text()];
    told.frames(
        &[json!({ "jsonrpc": "2.0", "method": "_x.ai/session_notification",
            "params": { "sessionId": session, "update": { "sessionUpdate": "turn_usage", "usage": { "totalTokens": 3_000 } } } })
        .to_string()],
        &mut items,
    );
    assert!(
        matches!(
            items.as_slice(),
            [
                Item::Text { .. },
                Item::Context {
                    tokens: Some(3_000),
                    ..
                }
            ]
        ),
        "{items:?}"
    );
}

#[test]
fn a_turn_refused_by_its_quota_tells_no_context() {
    let mut told = context::Told::default();
    let mut items = Vec::new();
    told.frames(&recorded("rate-limit.jsonl"), &mut items);
    // Its window, from its session; no tokens, its turn refused before any call.
    assert_eq!(contexts(&items), [(None, Some(256_000))]);
}
