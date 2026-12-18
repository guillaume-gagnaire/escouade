//! The client and the translation on their own: what the process is told, what its lines make. The rest (a real process of
//! the fake `claude`) is in the core's tests: `process_tests.rs`, `engine/claude/bench.rs`, and every test of an agent.

use crate::client::Agent;
use crate::translate::Translator;
use escouade_plugin_protocol::engine::{
    AnswerPermission, Attach, Grant, Item, LaunchParams, RemoteLink, StartAt,
};
use serde_json::{json, Value};

fn agent() -> Agent {
    Agent::new(&Attach {
        agent: "a1".into(),
        lang: "fr".into(),
        ..Attach::default()
    })
}

fn params() -> LaunchParams {
    LaunchParams {
        agent: "a1".into(),
        cwd: "/w".into(),
        model: "opus".into(),
        effort: "high".into(),
        mode: "auto".into(),
        ..LaunchParams::default()
    }
}

fn parsed(line: &str) -> Value {
    serde_json::from_str(line).unwrap()
}

fn items(f: Value) -> Vec<Item> {
    let mut out = Vec::new();
    Translator::default().frame(&f, "fr", &mut out);
    out
}

fn answer(a: &mut Agent, id: &str, response: Value) -> Vec<Item> {
    let line = json!({
        "type": "control_response",
        "response": { "subtype": "success", "request_id": id, "response": response },
    });
    a.frames(&[line.to_string()])
}

#[test]
fn its_manifest_declares_claude_code_with_its_own_folder_variable() {
    let m: Value = serde_json::from_str(crate::MANIFEST).unwrap();
    let h = &m["contributes"]["harnesses"][0];
    assert_eq!(h["id"], "claude");
    assert_eq!(h["accountVar"], "CLAUDE_CONFIG_DIR");
    assert_eq!(h["opens"], true);
    assert_eq!(m["run"]["wasm"], "Cargo.toml");
}

#[test]
fn a_launch_says_where_it_starts_from_and_asks_initialize_first() {
    let mut a = agent();
    let l = a.launch(&LaunchParams {
        start: StartAt::Fork {
            of: "s1".into(),
            at: Some("e1".into()),
        },
        read_dirs: vec!["/files".into()],
        append_prompt: Some("Protocole\n  du ticket".into()),
        ..params()
    });
    let at = |flag: &str| l.args.iter().position(|x| x == flag).unwrap();
    assert_eq!(l.args[at("--model") + 1], "opus");
    assert_eq!(l.args[at("--effort") + 1], "high");
    assert_eq!(l.args[at("--permission-mode") + 1], "auto");
    assert_eq!(
        l.args[at("--append-system-prompt") + 1],
        "Protocole du ticket"
    );
    assert!(l
        .args
        .windows(3)
        .any(|w| w == ["--resume=s1", "--fork-session", "--resume-session-at=e1"]));
    assert!(l.args.contains(&"--add-dir=/files".to_string()));
    assert_eq!(parsed(&l.writes[0])["request"]["subtype"], "initialize");
    // In Auto, the rules of the tools of Escouade that act come next (ESC-962), nothing else.
    assert_eq!(l.writes.len(), 2);
    assert_eq!(
        parsed(&l.writes[1])["request"]["subtype"],
        "apply_flag_settings"
    );
}

/// The lines the plugin writes on the hook of a call of `tool`, in `mode` (ESC-896): what it sets first, then its answer.
fn hook_lines(a: &mut Agent, mode: &str, tool: &str, input: Value) -> (Vec<Value>, Value) {
    let line = json!({ "type": "control_request", "request_id": "h1", "request": {
        "subtype": "hook_callback", "callback_id": "kept", "tool_use_id": "t1",
        "input": { "hook_event_name": "PreToolUse", "permission_mode": mode, "cwd": "/w",
            "tool_name": tool, "tool_input": input, "tool_use_id": "t1" },
    } });
    let mut lines: Vec<Value> = a
        .frames(&[line.to_string()])
        .iter()
        .map(|i| match i {
            Item::Write { line } => parsed(line),
            other => panic!("a line to write: {other:?}"),
        })
        .collect();
    let r = lines.pop().unwrap();
    assert_eq!(r["type"], "control_response");
    assert_eq!(r["response"]["subtype"], "success");
    assert_eq!(r["response"]["request_id"], "h1");
    let set = lines
        .iter()
        .map(|l| {
            assert_eq!(l["request"]["subtype"], "apply_flag_settings");
            l["request"]["settings"]["permissions"].clone()
        })
        .collect();
    (set, r["response"]["response"].clone())
}

/// Its answer alone.
fn hook_answer(a: &mut Agent, mode: &str, tool: &str, input: Value) -> Value {
    hook_lines(a, mode, tool, input).1
}

#[test]
fn the_rules_go_before_the_first_write_that_asks_and_away_in_bypass() {
    // In Auto, Claude Code's classifier would decide of `.claude`, `.husky` and `.mcp.json` whatever a hook says: a rule
    // « ask » holds there. In Bypass, such a rule would still ask: it is taken away.
    let mut a = agent();
    a.launch(&params());
    let kept = || json!({ "file_path": "/w/.claude/settings.json" });
    let src = || json!({ "file_path": "/w/src/a.rs" });
    assert!(hook_lines(&mut a, "auto", "Write", src()).0.is_empty());
    let (set, _) = hook_lines(&mut a, "auto", "Write", kept());
    assert!(
        set[0]["ask"].to_string().contains("Edit(**/.claude/"),
        "{set:?}"
    );
    // No rule of a command there: it would also take the paths of a worktree under `.claude`.
    assert!(!set[0]["ask"].to_string().contains("Bash("), "{set:?}");
    assert!(
        hook_lines(&mut a, "auto", "Write", kept()).0.is_empty(),
        "once"
    );
    // A worktree under the folder goes on before and after: its rules leave it alone, and stay.
    let tree = json!({ "file_path": "/w/.claude/worktrees/x/src/a.rs" });
    assert_eq!(
        hook_lines(&mut a, "auto", "Write", tree),
        (vec![], json!({}))
    );
    assert!(!set[0]["ask"].to_string().contains("Edit(**/.claude)"));
    assert!(!set[0]["ask"].to_string().contains("Edit(**/.claude/**)"));
    let (set, answer) = hook_lines(&mut a, "bypassPermissions", "Write", kept());
    assert_eq!((set, answer), (vec![Value::Null], json!({})));
    assert!(hook_lines(&mut a, "bypassPermissions", "Write", kept())
        .0
        .is_empty());
    assert_eq!(
        hook_lines(&mut a, "acceptEdits", "Write", kept()).0.len(),
        1
    );
    // A new process has none (in « Demander », where the tools of Escouade have none either).
    a.launch(&LaunchParams {
        mode: "default".into(),
        ..params()
    });
    assert!(hook_lines(&mut a, "bypassPermissions", "Write", kept())
        .0
        .is_empty());
    assert_eq!(hook_lines(&mut a, "auto", "Write", kept()).0.len(), 1);
    // A plugin started again does not know what the process has.
    let mut again = Agent::new(&Attach {
        agent: "a1".into(),
        cwd: "/w".into(),
        ..Attach::default()
    });
    let (set, _) = hook_lines(&mut again, "bypassPermissions", "Write", kept());
    assert_eq!(set, vec![Value::Null]);
}

#[test]
fn a_launch_has_its_writes_and_commands_told_before_they_run() {
    let l = agent().launch(&params());
    let hooks = parsed(&l.writes[0])["request"]["hooks"]["PreToolUse"].clone();
    assert_eq!(hooks[0]["hookCallbackIds"], json!(["kept"]));
    let matcher = hooks[0]["matcher"].as_str().unwrap();
    for tool in ["Write", "Edit", "NotebookEdit", "Bash", "PowerShell"] {
        assert!(matcher.split('|').any(|t| t == tool), "{tool}");
    }
}

#[test]
fn a_write_in_a_configuration_folder_asks_in_every_mode_but_bypass() {
    let mut a = agent();
    a.launch(&params());
    let paths = [
        "/w/.claude/settings.json",
        "/w/.gemini/settings.json",
        "/w/.husky/pre-commit",
        "/w/.mcp.json",
    ];
    for mode in ["default", "acceptEdits", "auto", "plan"] {
        for path in paths {
            let r = hook_answer(&mut a, mode, "Write", json!({ "file_path": path }));
            let said = &r["hookSpecificOutput"];
            assert_eq!(said["hookEventName"], "PreToolUse", "{mode} {path}");
            assert_eq!(said["permissionDecision"], "ask", "{mode} {path}");
            assert!(!said["permissionDecisionReason"]
                .as_str()
                .unwrap()
                .is_empty());
        }
        let r = hook_answer(
            &mut a,
            mode,
            "Bash",
            json!({ "command": "echo x > .mcp.json" }),
        );
        assert_eq!(
            r["hookSpecificOutput"]["permissionDecision"], "ask",
            "{mode}"
        );
        // Nothing said: Claude Code decides as it would.
        let src = json!({ "file_path": "/w/src/a.rs" });
        assert_eq!(hook_answer(&mut a, mode, "Write", src), json!({}), "{mode}");
    }
    for path in paths {
        let input = json!({ "file_path": path });
        assert_eq!(
            hook_answer(&mut a, "bypassPermissions", "Write", input),
            json!({})
        );
    }
}

#[test]
fn the_card_says_why_the_hook_asked_when_a_rule_asked_too() {
    let asked = |more: Value| {
        let mut request =
            json!({ "subtype": "can_use_tool", "tool_name": "Write", "tool_use_id": "t1" });
        request
            .as_object_mut()
            .unwrap()
            .extend(more.as_object().unwrap().clone());
        let f = json!({ "type": "control_request", "request_id": "r1", "request": request });
        match items(f).remove(0) {
            Item::Ask { reason, .. } => reason,
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(
        asked(json!({ "hook_ask_reason": "dossier" })).as_deref(),
        Some("dossier")
    );
    let both = json!({ "hook_ask_reason": "dossier", "decision_reason": "sensible" });
    assert_eq!(asked(both).as_deref(), Some("sensible"));
}

#[test]
fn a_plugin_started_again_places_the_writes_of_the_agent_it_is_given() {
    let mut a = Agent::new(&Attach {
        agent: "a1".into(),
        cwd: "/p/.claude/worktrees/x".into(),
        lang: "en".into(),
        ..Attach::default()
    });
    let own = json!({ "file_path": "/p/.claude/worktrees/x/src/a.rs" });
    assert_eq!(hook_answer(&mut a, "acceptEdits", "Edit", own), json!({}));
    let kept = json!({ "file_path": "/p/.claude/worktrees/x/.claude/a" });
    let r = hook_answer(&mut a, "acceptEdits", "Edit", kept);
    assert_eq!(r["hookSpecificOutput"]["permissionDecision"], "ask");
}

#[test]
fn the_effort_follows_what_its_account_told_else_the_rule() {
    let has = |p: LaunchParams| agent().launch(&p).args.contains(&"--effort".to_string());
    let haiku = LaunchParams {
        model: "haiku".into(),
        ..params()
    };
    assert!(!has(haiku.clone()));
    assert!(has(LaunchParams {
        takes_effort: Some(true),
        ..haiku
    }));
    assert!(!has(LaunchParams {
        takes_effort: Some(false),
        ..params()
    }));
}

#[test]
fn escouades_server_goes_by_its_file_and_never_by_its_token() {
    let granted = agent().launch(&LaunchParams {
        escouade: Some(Grant {
            url: "http://127.0.0.1:1/mcp".into(),
            token: "secret".into(),
        }),
        escouade_file: Some("/own/a1.json".into()),
        ..params()
    });
    assert!(granted
        .args
        .windows(2)
        .any(|w| w == ["--mcp-config", "/own/a1.json"]));
    assert!(!granted.args.iter().any(|a| a.contains("secret")));
    // Refused: kept out by the core's file, its tools refused, what follows no value of theirs.
    let refused = agent().launch(&LaunchParams {
        refusal_file: Some("/own/refusal.json".into()),
        ..params()
    });
    let n = refused.args.len();
    assert_eq!(
        refused.args[n - 4..],
        [
            "--settings",
            "/own/refusal.json",
            "--disallowedTools",
            "mcp__escouade"
        ]
    );
}

#[test]
fn the_fence_is_the_settings_file_the_core_wrote() {
    let fence = vec!["C:/prive".to_string()];
    let l = agent().launch(&LaunchParams {
        fence: fence.clone(),
        settings: Some("/own/settings.json".into()),
        refusal_file: Some("/own/refusal.json".into()),
        ..params()
    });
    assert!(l.fence_applied);
    // Claude Code reads the last `--settings` only: its own holds the refusal too.
    assert!(l
        .args
        .windows(2)
        .any(|w| w == ["--settings", "/own/settings.json"]));
    assert!(!l.args.contains(&"/own/refusal.json".to_string()));
    // Without its file, no fence: the core refuses the launch.
    let bare = agent().launch(&LaunchParams { fence, ..params() });
    assert!(!bare.fence_applied);
}

/// Its stream-json makes Claude Code an Agent SDK session (`CLAUDE_CODE_ENTRYPOINT=sdk-cli`), whose artifacts are off
/// unless `CLAUDE_CODE_ARTIFACT` says on (ESC-400, Claude Code 2.1.319): without it, no `Artifact` tool and « Unknown skill:
/// artifact-design » (tests/fixtures/claude-artifacts). Every launch turns them on, a discussion's too.
#[test]
fn a_launch_turns_on_the_artifacts_as_the_terminal_has_them() {
    for read_only in [false, true] {
        let l = agent().launch(&LaunchParams {
            read_only,
            ..params()
        });
        assert!(
            l.env
                .iter()
                .any(|v| v.name == "CLAUDE_CODE_ARTIFACT" && v.value == "1"),
            "{:?}",
            l.env
        );
    }
}

#[test]
fn a_discussion_is_refused_what_writes_in_one_value() {
    let l = agent().launch(&LaunchParams {
        read_only: true,
        ..params()
    });
    assert!(l.read_only);
    assert!(l
        .args
        .contains(&"--disallowedTools=Edit,Write,MultiEdit,NotebookEdit,Bash,PowerShell,Monitor,EnterWorktree".to_string()));
}

#[test]
fn the_answer_to_initialize_tells_the_core_and_opens_the_agent() {
    let mut a = agent();
    let l = a.launch(&params());
    let id = parsed(&l.writes[0])["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    let got = answer(
        &mut a,
        &id,
        json!({ "commands": [{ "name": "clear" }], "models": [{ "value": "opus" }] }),
    );
    assert_eq!(
        got,
        vec![
            Item::Told {
                commands: json!([{ "name": "clear" }]),
                models: json!([{ "value": "opus" }]),
            },
            Item::Ready { models: json!([]) },
        ]
    );
    // Told once: the same id again is nobody's.
    assert!(answer(&mut a, &id, json!({})).is_empty());
}

#[test]
fn a_refused_initialize_stops_it_with_its_words() {
    let mut a = agent();
    let l = a.launch(&params());
    let id = parsed(&l.writes[0])["request_id"].clone();
    let line = json!({ "type": "control_response",
        "response": { "subtype": "error", "request_id": id, "error": "non" } });
    assert_eq!(
        a.frames(&[line.to_string()]),
        vec![Item::Stop {
            reason: "non".into()
        }]
    );
}

#[test]
fn what_is_asked_has_its_answer_under_its_id_and_the_quota_comes_as_usage() {
    let mut a = agent();
    let asked = a.set_mode("plan");
    // After the rules of Plan (ESC-962).
    let sent = parsed(asked.writes.last().unwrap());
    assert_eq!(sent["request"]["subtype"], "set_permission_mode");
    assert_eq!(sent["request_id"], json!(asked.ask));
    assert_eq!(
        answer(&mut a, &asked.ask, json!({ "ok": true })),
        vec![Item::Answer {
            ask: asked.ask.clone(),
            answer: json!({ "ok": true }),
            error: None,
        }]
    );
    let lines = a.read_usage();
    let id = parsed(&lines[0])["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        answer(&mut a, &id, json!({ "rate_limits": { "five_hour": {} } })),
        vec![Item::Usage {
            usage: json!({ "five_hour": {} })
        }]
    );
    let lines = a.read_usage();
    let id = parsed(&lines[0])["request_id"]
        .as_str()
        .unwrap()
        .to_string();
    assert_eq!(
        answer(&mut a, &id, json!({})),
        vec![Item::Usage { usage: Value::Null }]
    );
}

#[test]
fn a_line_that_is_no_frame_is_kept_for_what_its_end_says() {
    let mut a = agent();
    assert_eq!(
        a.frames(&["w\0s\0l\0: erreur".to_string(), "   ".to_string()]),
        vec![Item::Said {
            line: "wsl: erreur".into()
        }]
    );
}

#[test]
fn an_answer_to_a_card_says_what_was_chosen() {
    let mut a = agent();
    let base = AnswerPermission {
        agent: "a1".into(),
        request: "r1".into(),
        allow: true,
        always: false,
        input: json!({ "command": "ls" }),
        message: None,
        resume: None,
        call: "c1".into(),
        rules: Value::Null,
    };
    // Its answer comes last, after the rules of the mode a plan approved goes on in (ESC-962).
    let mut said =
        |p: &AnswerPermission| parsed(a.answer_permission(p).last().unwrap())["response"].clone();
    let allowed = said(&base);
    assert_eq!(allowed["request_id"], "r1");
    assert_eq!(allowed["response"]["behavior"], "allow");
    assert_eq!(allowed["response"]["toolUseID"], "c1");
    assert_eq!(allowed["response"]["updatedInput"]["command"], "ls");
    assert!(allowed["response"].get("updatedPermissions").is_none());
    let always = said(&AnswerPermission {
        always: true,
        rules: json!([{ "type": "addRules" }]),
        ..base.clone()
    });
    assert_eq!(
        always["response"]["updatedPermissions"],
        json!([{ "type": "addRules" }])
    );
    let plan = said(&AnswerPermission {
        resume: Some("auto".into()),
        ..base.clone()
    });
    assert_eq!(
        plan["response"]["updatedPermissions"],
        json!([{ "type": "setMode", "mode": "auto", "destination": "session" }])
    );
    let denied = said(&AnswerPermission {
        allow: false,
        message: Some("non".into()),
        ..base
    });
    assert_eq!(denied["response"]["behavior"], "deny");
    assert_eq!(denied["response"]["message"], "non");
}

#[test]
fn a_link_to_claude_ai_says_only_what_it_needs() {
    let mut a = agent();
    let off = a.remote(&RemoteLink {
        agent: "a1".into(),
        enabled: false,
        name: "x".into(),
        keep: true,
        reattach: Some("s".into()),
    });
    assert_eq!(
        parsed(&off.writes[0])["request"],
        json!({ "subtype": "remote_control", "enabled": false })
    );
    let on = a.remote(&RemoteLink {
        agent: "a1".into(),
        enabled: true,
        name: "agent".into(),
        keep: true,
        reattach: Some("s".into()),
    });
    assert_eq!(
        parsed(&on.writes[0])["request"],
        json!({ "subtype": "remote_control", "enabled": true, "name": "agent",
                "keep_session_on_exit": true, "reattach_session_id": "s" })
    );
}

#[test]
fn a_message_streamed_then_whole_keeps_its_rows() {
    let mut t = Translator::default();
    let mut out = Vec::new();
    let stream = |event: Value| json!({ "type": "stream_event", "event": event });
    for f in [
        stream(
            json!({ "type": "message_start", "message": { "id": "m1", "model": "claude-opus-5-5",
            "usage": { "input_tokens": 3 } } }),
        ),
        stream(
            json!({ "type": "content_block_start", "index": 0, "content_block": { "type": "text" } }),
        ),
        stream(json!({ "type": "content_block_delta", "index": 0,
            "delta": { "type": "text_delta", "text": "Bon" } })),
        stream(json!({ "type": "content_block_start", "index": 1,
            "content_block": { "type": "tool_use", "id": "t1", "name": "Bash" } })),
        stream(json!({ "type": "message_delta", "usage": { "output_tokens": 9 } })),
        json!({ "type": "assistant", "uuid": "e1", "message": { "id": "m1", "content": [
            { "type": "text", "text": "Bonjour" },
            { "type": "tool_use", "id": "t1", "name": "Bash", "input": { "command": "ls" } },
        ] } }),
    ] {
        t.frame(&f, "fr", &mut out);
    }
    assert_eq!(t.main_model, "claude-opus-5-5");
    assert_eq!(
        out,
        vec![
            Item::Message {
                id: "m1".into(),
                model: "claude-opus-5-5".into(),
                usage: json!({ "input_tokens": 3 }),
                main: true,
            },
            Item::Delta {
                id: "m1:0".into(),
                text: String::new(),
                thinking: false,
                parent: None,
            },
            Item::Delta {
                id: "m1:0".into(),
                text: "Bon".into(),
                thinking: false,
                parent: None,
            },
            Item::Tool {
                id: "t1".into(),
                name: "Bash".into(),
                input: json!({}),
                parent: None,
                unplanned: true,
            },
            Item::MessageOutput {
                id: "m1".into(),
                output: 9,
            },
            Item::Entry {
                entry: Some("e1".into()),
            },
            Item::Text {
                text: "Bonjour".into(),
                parent: None,
                id: Some("m1:0".into()),
            },
            Item::Call {
                id: "t1".into(),
                name: "Bash".into(),
                input: json!({ "command": "ls" }),
                parent: None,
            },
        ]
    );
}

#[test]
fn a_turn_counts_what_each_model_read_since_the_last_one() {
    let mut t = Translator::default();
    let result = |input: u64, cost: f64| {
        json!({ "type": "result", "subtype": "success", "is_error": false, "result": "ok",
            "duration_ms": 12, "uuid": "u1",
            "modelUsage": { "opus": { "inputTokens": input, "outputTokens": 1, "costUSD": cost,
                "contextWindow": 200000, "canonicalModel": "claude-opus-5-5" } } })
    };
    let mut out = Vec::new();
    t.frame(&result(10, 0.5), "fr", &mut out);
    t.frame(&result(25, 0.75), "fr", &mut out);
    let Item::Result {
        tokens,
        cost,
        models,
        window,
        failed,
        reply,
        ..
    } = &out[1]
    else {
        panic!("{out:?}");
    };
    assert_eq!(*tokens, 15);
    assert_eq!(*cost, 0.25);
    assert_eq!(models[0].model, "claude-opus-5-5");
    assert_eq!(*window, Some(200000));
    assert!(!failed);
    assert_eq!(reply, "ok");
}

#[test]
fn a_turn_stopped_by_a_limit_or_a_lost_sign_in_says_so() {
    let mut t = Translator::default();
    let mut out = Vec::new();
    t.frame(
        &json!({ "type": "rate_limit_event", "rate_limit_info": { "status": "rejected",
            "resetsAt": 1000, "rateLimitType": "seven_day_opus", "isUsingOverage": true,
            "unifiedWindows": { "five_hour": { "utilization": 0.5, "resetsAt": 2 },
                "seven_day_overage_included": { "utilization": 1.0, "resetsAt": 3 } } } }),
        "fr",
        &mut out,
    );
    assert_eq!(
        out,
        vec![
            Item::Limit { scoped: true },
            Item::Quota {
                meters: json!([
                    { "minutes": 300, "pct": 50.0, "resetsAt": 2000 },
                    { "minutes": 10080, "pct": 100.0, "resetsAt": 3000, "model": "" },
                ])
            },
            Item::Overage { on: true },
        ]
    );
    out.clear();
    t.frame(
        &json!({ "type": "assistant", "error": "rate_limit",
            "message": { "content": [{ "type": "text", "text": "limite" }] } }),
        "fr",
        &mut out,
    );
    t.frame(
        &json!({ "type": "result", "subtype": "error_during_execution", "is_error": true }),
        "fr",
        &mut out,
    );
    let Item::Result {
        limited,
        resets,
        failure,
        ..
    } = &out[1]
    else {
        panic!("{out:?}");
    };
    assert!(limited);
    assert_eq!(*resets, Some(1_000_000));
    assert_eq!(failure, "error_during_execution");
    // A sign-in lost: no error in red before its turn says it.
    let lost = "OAuth session expired and could not be refreshed";
    assert!(items(json!({ "type": "assistant", "error": "auth",
        "message": { "content": [{ "type": "text", "text": lost }] } }))
    .is_empty());
    let Item::Result { sign_in, .. } = &items(json!({
        "type": "result", "subtype": "error", "is_error": true, "result": lost,
    }))[0] else {
        panic!();
    };
    assert!(sign_in);
}

#[test]
fn a_task_of_the_foreground_shows_on_its_row_and_one_in_the_background_as_an_event() {
    let mut t = Translator::default();
    let mut out = Vec::new();
    for (id, bg) in [("fore", false), ("back", true)] {
        t.frame(
            &json!({ "type": "system", "subtype": "task_started", "task_id": id, "is_backgrounded": bg }),
            "fr",
            &mut out,
        );
    }
    out.clear();
    t.frame(
        &json!({ "type": "system", "subtype": "task_notification", "task_id": "fore" }),
        "fr",
        &mut out,
    );
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(matches!(out[0], Item::Tasks { .. }));
    out.clear();
    t.frame(
        &json!({ "type": "system", "subtype": "task_notification", "task_id": "back",
            "status": "completed", "summary": "fini", "uuid": "u1" }),
        "fr",
        &mut out,
    );
    let Item::Event {
        id, source, text, ..
    } = &out[1]
    else {
        panic!("{out:?}");
    };
    assert_eq!(id.as_deref(), Some("u1"));
    assert_eq!(source, "task");
    assert!(text.contains("<task-id>back</task-id>"));
}

#[test]
fn what_claude_code_asks_goes_on_a_card_and_the_rest_is_answered_here() {
    let asked = items(
        json!({ "type": "control_request", "request_id": "r1", "request": {
        "subtype": "can_use_tool", "tool_name": "Bash", "tool_use_id": "c1",
        "input": { "command": "ls" }, "permission_suggestions": [{ "type": "addRules" }],
        "default_to_no": true, "agent_id": "t1", "decision_reason": "pourquoi" } }),
    );
    assert_eq!(
        asked,
        vec![Item::Ask {
            request: "r1".into(),
            call: "c1".into(),
            tool: "Bash".into(),
            input: json!({ "command": "ls" }),
            title: None,
            description: None,
            reason: Some("pourquoi".into()),
            suggestions: json!([{ "type": "addRules" }]),
            no_always: false,
            default_no: true,
            task: Some("t1".into()),
        }]
    );
    let written = |subtype: &str| {
        let got = items(json!({ "type": "control_request", "request_id": "r2",
            "request": { "subtype": subtype } }));
        match &got[0] {
            Item::Write { line } => parsed(line)["response"].clone(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!(written("elicitation")["response"]["action"], "decline");
    assert_eq!(written("autre")["error"], "unsupported request: autre",);
    assert_eq!(
        items(json!({ "type": "control_cancel_request", "request_id": "r3" })),
        vec![Item::Answered {
            request: "r3".into(),
            decision: None,
            answers: None,
        }]
    );
}

#[test]
fn a_replay_says_who_it_comes_from_and_a_local_command_its_output() {
    assert_eq!(
        items(json!({ "type": "user", "isReplay": true, "uuid": "u1",
            "origin": { "kind": "peer", "from": "a2" },
            "message": { "content": [
                { "type": "text", "text": "Bonjour" }, { "type": "image" },
                { "type": "document", "title": "a.pdf" },
            ] } })),
        vec![Item::Replayed {
            id: Some("u1".into()),
            text: "Bonjour".into(),
            origin: Some("peer".into()),
            from: Some("a2".into()),
            synthetic: false,
            local: None,
            images: 1,
            files: vec!["a.pdf".into()],
        }]
    );
    assert_eq!(
        items(json!({ "type": "user", "uuid": "u2", "message": {
            "content": "<local-command-stdout>ok</local-command-stdout>" } })),
        vec![Item::Output {
            id: Some("u2:out0".into()),
            level: "output".into(),
            text: "ok".into(),
        }]
    );
}

#[test]
fn a_tools_result_says_the_file_it_changed() {
    assert_eq!(
        items(
            json!({ "type": "user", "uuid": "u1", "parent_tool_use_id": null,
            "tool_use_result": { "structuredPatch": [], "filePath": "src/a.rs" },
            "message": { "content": [{ "type": "tool_result", "tool_use_id": "c1",
                "content": [{ "text": "fait" }] }] } })
        ),
        vec![
            Item::Entry {
                entry: Some("u1".into())
            },
            Item::Touched {
                path: "src/a.rs".into()
            },
            Item::ToolResult {
                id: "c1".into(),
                output: "fait".into(),
                error: false,
                result: json!({ "structuredPatch": [], "filePath": "src/a.rs" }),
            },
        ]
    );
}

#[test]
fn a_new_conversation_is_told_in_the_language_of_the_app() {
    let got = |lang: &str| {
        let mut out = Vec::new();
        Translator::default().frame(
            &json!({ "type": "system", "subtype": "init", "session_id": "s1" }),
            lang,
            &mut out,
        );
        out
    };
    assert_eq!(
        got("en"),
        vec![Item::Conversation {
            session: "s1".into(),
            notice: "New Claude conversation (context cleared)".into(),
        }]
    );
}

/// The entry Claude Code 2.1.322 writes in the transcript when a safety classifier refused the request (ESC-416), field
/// for field as its code makes it (`cvo` for the synthetic message, `Y9t` for the refusal): `error: "invalid_request"`,
/// as for many other errors; what tells it is `message.stop_reason: "refusal"`.
const REFUSAL_ENTRY: &str = include_str!("../tests/refusal-2.1.322.jsonl");

/// The same error as the stream gives it (`--output-format stream-json`): the frame of an `assistant` message.
fn refusal_frame() -> Value {
    let e: Value = serde_json::from_str(REFUSAL_ENTRY.lines().next().unwrap()).unwrap();
    json!({
        "type": "assistant", "message": e["message"], "parent_tool_use_id": null, "session_id": e["sessionId"],
        "uuid": e["uuid"], "timestamp": e["timestamp"], "error": e["error"], "request_id": e["requestId"],
        "is_api_error_message": true, "refused_message_id": e["refusedMessageId"],
    })
}

/// The errors of the API Claude Code writes otherwise (`cvo` with `stop_reason: "stop_sequence"`).
fn api_error_frame(error: &str, text: &str) -> Value {
    json!({
        "type": "assistant", "parent_tool_use_id": null, "uuid": "e1", "error": error,
        "message": { "id": "m1", "model": "<synthetic>", "role": "assistant", "stop_reason": "stop_sequence",
            "stop_details": null, "type": "message", "content": [{ "type": "text", "text": text }] },
    })
}

#[test]
fn a_safeguards_refusal_is_told_apart_from_the_other_errors_of_the_api() {
    let refused = items(refusal_frame());
    assert_eq!(refused[0], Item::Refused { category: None });
    assert!(
        matches!(&refused[1], Item::Notice { text, level } if level == "error" && text.contains("safeguards flagged")),
        "{refused:?}"
    );
    for (error, text) in [
        ("server_error", "API Error: 500 Internal server error"),
        ("overloaded", "API Error: 529 Overloaded"),
        ("rate_limit", "You've hit your limit · resets 3pm"),
        ("invalid_request", "API Error: 400 Prompt is too long"),
    ] {
        let got = items(api_error_frame(error, text));
        assert!(
            !got.iter().any(|i| matches!(i, Item::Refused { .. })),
            "{error}: {got:?}"
        );
    }
    // A subagent's refusal ends its call, not the agent's turn.
    let mut sub = refusal_frame();
    sub["parent_tool_use_id"] = json!("toolu_1");
    assert!(!items(sub).iter().any(|i| matches!(i, Item::Refused { .. })));
    // The category the API gave, when it gave one.
    let mut cyber = refusal_frame();
    cyber["message"]["stop_details"] = json!({ "category": "cyber", "explanation": null });
    assert_eq!(
        items(cyber)[0],
        Item::Refused {
            category: Some("cyber".into())
        }
    );
}

#[test]
fn a_refused_turn_ends_on_the_refusal_in_the_language_of_the_app() {
    let result = json!({
        "type": "result", "subtype": "success", "is_error": true, "uuid": "r1",
        "result": "API Error: Claude Opus 5.5's safeguards flagged this message",
    });
    for (lang, words) in [
        ("fr", "Refus d'un safeguard d'Anthropic"),
        ("en", "Refused by an Anthropic safeguard"),
    ] {
        let mut t = Translator::default();
        let mut out = Vec::new();
        t.frame(&refusal_frame(), lang, &mut out);
        t.frame(&result, lang, &mut out);
        let Some(Item::Result { failure, error, .. }) = out.last() else {
            panic!("{out:?}")
        };
        assert_eq!(failure, words);
        // Claude Code's own words stay on the turn.
        assert!(error.as_deref().unwrap().contains("safeguards flagged"));
        // The next turn is not a refusal.
        let mut out = Vec::new();
        t.frame(&result, lang, &mut out);
        let Some(Item::Result { failure, .. }) = out.last() else {
            panic!("{out:?}")
        };
        assert!(failure.contains("safeguards flagged"), "{failure}");
    }
}

#[test]
fn the_view_tells_a_safeguards_refusal_from_its_transcript() {
    let p = escouade_plugin_protocol::engine::ViewParams {
        agent: "a1".into(),
        cwd: "/w".into(),
        lang: "fr".into(),
        active: true,
        ..Default::default()
    };
    let mut v = crate::view::View::default();
    let mut out = Vec::new();
    v.line(REFUSAL_ENTRY.lines().next().unwrap(), &p, &mut out);
    assert!(out.contains(&Item::Refused { category: None }), "{out:?}");
    assert!(out
        .iter()
        .any(|i| matches!(i, Item::ViewError { error } if error.contains("safeguards flagged"))));
    // An error of the API that is no refusal.
    let mut other: Value = serde_json::from_str(REFUSAL_ENTRY.lines().next().unwrap()).unwrap();
    other["message"]["stop_reason"] = json!("stop_sequence");
    other["error"] = json!("server_error");
    let mut out = Vec::new();
    v.line(&other.to_string(), &p, &mut out);
    assert!(!out.iter().any(|i| matches!(i, Item::Refused { .. })));
}

/// The rules « ask » a list of lines sets (`apply_flag_settings`), in order: `Value::Null` for none.
fn rules_set(lines: &[String]) -> Vec<Value> {
    lines
        .iter()
        .map(|l| parsed(l))
        .filter(|l| l["request"]["subtype"] == "apply_flag_settings")
        .map(|l| l["request"]["settings"]["permissions"].clone())
        .collect()
}

/// Whether `set` asks before the tool `tool` of Escouade's server.
fn asks_for(set: &Value, tool: &str) -> bool {
    set["ask"].as_array().is_some_and(|a| {
        a.iter()
            .any(|r| r == &json!(format!("mcp__escouade__{tool}")))
    })
}

/// The launch of an agent in `mode`, the squad lead of its project or not, through the plugin as the core calls it.
fn launched(mode: &str, chef: bool) -> Vec<String> {
    let mut plugin = crate::Plugin::default();
    let mut attach = serde_json::to_value(Attach {
        agent: "a1".into(),
        mode: mode.into(),
        ..Attach::default()
    })
    .unwrap();
    let mut launch = serde_json::to_value(LaunchParams {
        mode: mode.into(),
        ..params()
    })
    .unwrap();
    if chef {
        attach["chef"] = json!(true);
        launch["chef"] = json!(true);
    }
    plugin
        .handle(escouade_plugin_protocol::engine::method::ATTACH, attach)
        .unwrap();
    let l = plugin
        .handle(escouade_plugin_protocol::engine::method::LAUNCH, launch)
        .unwrap();
    serde_json::from_value::<Vec<String>>(l["writes"].clone()).unwrap()
}

#[test]
fn in_plan_and_auto_an_agent_is_asked_before_each_tool_of_escouade_that_acts_and_never_before_a_read(
) {
    // ESC-962: Claude Code lets a read go in Plan and every tool in Auto, without a card. A rule « ask » holds there.
    for mode in ["plan", "auto"] {
        let writes = launched(mode, false);
        assert_eq!(parsed(&writes[0])["request"]["subtype"], "initialize");
        let set = rules_set(&writes);
        assert_eq!(set.len(), 1, "{mode}: {writes:?}");
        for tool in crate::acting::ACTING {
            assert!(asks_for(&set[0], tool), "{mode}: {tool}");
        }
        for tool in crate::acting::NOT_ACTING {
            assert!(!asks_for(&set[0], tool), "{mode}: {tool}");
        }
        // Only those: no rule of a file, nor of the whole server.
        assert_eq!(
            set[0]["ask"].as_array().unwrap().len(),
            crate::acting::ACTING.len()
        );
    }
}

#[test]
fn the_squad_lead_and_the_other_modes_have_no_rule_of_escouade() {
    for mode in ["plan", "auto"] {
        assert!(rules_set(&launched(mode, true)).is_empty(), "chef {mode}");
    }
    // Bypass: a rule « ask » would still ask. « Demander » and « Édits auto » ask already before every tool.
    for mode in ["bypassPermissions", "default", "acceptEdits"] {
        for chef in [false, true] {
            assert!(rules_set(&launched(mode, chef)).is_empty(), "{mode} {chef}");
        }
    }
}

#[test]
fn the_rules_follow_the_mode_set_and_go_first() {
    let mut a = agent();
    a.launch(&LaunchParams {
        mode: "default".into(),
        ..params()
    });
    // Into Auto: the rules before the mode, so no call of Auto goes without them.
    let w = a.set_mode("auto").writes;
    assert_eq!(w.len(), 2, "{w:?}");
    assert!(asks_for(&rules_set(&w[..1])[0], "approve_ticket"));
    assert_eq!(parsed(&w[1])["request"]["subtype"], "set_permission_mode");
    // Plan keeps them, nothing to write again.
    assert_eq!(a.set_mode("plan").writes.len(), 1);
    // Bypass: taken away, before the mode.
    let w = a.set_mode("bypassPermissions").writes;
    assert_eq!(rules_set(&w[..1]), vec![Value::Null]);
    assert_eq!(parsed(&w[1])["request"]["subtype"], "set_permission_mode");
    // « Demander »: none needed.
    assert_eq!(a.set_mode("default").writes.len(), 1);
    // The squad lead has none in any mode.
    let mut chef = agent();
    chef.set_chef(true);
    chef.launch(&LaunchParams {
        mode: "default".into(),
        ..params()
    });
    assert_eq!(chef.set_mode("auto").writes.len(), 1);
}

#[test]
fn a_plan_approved_into_bypass_takes_the_rules_away_first() {
    let mut a = agent();
    a.launch(&LaunchParams {
        mode: "plan".into(),
        ..params()
    });
    let w = a.answer_permission(&plan_approved("bypassPermissions"));
    assert_eq!(rules_set(&w[..1]), vec![Value::Null]);
    assert_eq!(parsed(&w[1])["type"], "control_response");
    // Into Auto: they stay as they are.
    let mut b = agent();
    b.launch(&LaunchParams {
        mode: "plan".into(),
        ..params()
    });
    let w = b.answer_permission(&plan_approved("auto"));
    assert_eq!(w.len(), 1);
}

#[test]
fn the_rules_of_a_configuration_folder_and_of_escouade_go_together() {
    let mut a = agent();
    a.launch(&params());
    let (set, _) = hook_lines(
        &mut a,
        "auto",
        "Write",
        json!({ "file_path": "/w/.claude/settings.json" }),
    );
    assert!(set[0]["ask"].to_string().contains("Edit(**/.claude/"));
    assert!(asks_for(&set[0], "delete_ticket"));
    // A mode the hook tells, however it came: the rules follow it.
    let (set, _) = hook_lines(&mut a, "default", "Write", json!({ "file_path": "/w/a" }));
    assert!(set[0]["ask"].to_string().contains("Edit(**/.claude/"));
    assert!(!asks_for(&set[0], "delete_ticket"));
    // The squad lead, its plugin started again, is told it again.
    let mut again = Agent::new(&Attach {
        agent: "a1".into(),
        cwd: "/w".into(),
        mode: "auto".into(),
        ..Attach::default()
    });
    again.set_chef(true);
    let (set, _) = hook_lines(
        &mut again,
        "auto",
        "Write",
        json!({ "file_path": "/w/.claude/settings.json" }),
    );
    assert!(set[0]["ask"].to_string().contains("Edit(**/.claude/"));
    assert!(!asks_for(&set[0], "delete_ticket"));
}

/// A plan approved, its work going on in `mode`.
fn plan_approved(mode: &str) -> AnswerPermission {
    AnswerPermission {
        agent: "a1".into(),
        request: "r1".into(),
        allow: true,
        always: false,
        input: json!({}),
        message: None,
        resume: Some(mode.into()),
        call: "c1".into(),
        rules: Value::Null,
    }
}
