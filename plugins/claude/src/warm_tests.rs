//! A warm-up of an agent's cache (ESC-981, docs/AUTOWARM.md): asked by the raw field `warm` of `engine/launch`, so that
//! the plugin builds on the published protocol; the agent's arguments as they are, a copy of its whole session that
//! writes nothing, one turn, the message « . », and every call refused.

use crate::client::{WARM_ARGS, WARM_MESSAGE};
use crate::Plugin;
use escouade_plugin_protocol::engine::{
    method, Attach, Grant, Item, Launch, LaunchParams, StartAt,
};
use serde_json::{json, Value};

fn plugin() -> Plugin {
    let mut p = Plugin::default();
    let attach = serde_json::to_value(Attach {
        agent: "a1".into(),
        lang: "fr".into(),
        ..Attach::default()
    })
    .unwrap();
    p.handle(method::ATTACH, attach).unwrap();
    p
}

/// The agent's own launch parameters: a session resumed, its server, its folders, its settings file.
fn agent_params() -> LaunchParams {
    LaunchParams {
        agent: "a1".into(),
        cwd: "/w".into(),
        model: "opus".into(),
        effort: "high".into(),
        mode: "acceptEdits".into(),
        append_prompt: Some("Protocole du ticket".into()),
        read_dirs: vec!["/files".into()],
        escouade: Some(Grant {
            url: "http://127.0.0.1:1/mcp".into(),
            token: "secret".into(),
        }),
        escouade_file: Some("/home/mcp.json".into()),
        settings: Some("/home/fence.json".into()),
        fence: vec!["/private".into()],
        start: StartAt::Resume {
            session: "s1".into(),
        },
        ..LaunchParams::default()
    }
}

/// The parameters as the core sends them, `warm` added to the raw JSON (the published protocol has not the field).
fn raw(p: &LaunchParams, warm: bool) -> Value {
    let mut v = serde_json::to_value(p).unwrap();
    v.as_object_mut().unwrap().remove("warm");
    if warm {
        v["warm"] = json!(true);
    }
    v
}

fn launch(p: &mut Plugin, params: Value) -> Result<Launch, String> {
    p.handle(method::LAUNCH, params)
        .map(|v| serde_json::from_value(v).unwrap())
        .map_err(|e| e.message)
}

fn warm_params() -> LaunchParams {
    LaunchParams {
        start: StartAt::Fork {
            of: "s1".into(),
            at: None,
        },
        ..agent_params()
    }
}

#[test]
fn a_warm_up_has_the_agents_arguments_as_they_are_and_forks_its_whole_session() {
    let agent = launch(&mut plugin(), raw(&agent_params(), false)).unwrap();
    let warm = launch(&mut plugin(), raw(&warm_params(), true)).unwrap();
    // The agent's arguments, but where it starts from: its session copied in place of resumed.
    let resumed = agent.args.iter().position(|a| a == "--resume=s1").unwrap();
    assert_eq!(warm.args[..resumed], agent.args[..resumed]);
    let mut after = vec!["--resume=s1".to_string(), "--fork-session".to_string()];
    after.extend(WARM_ARGS.iter().map(|s| s.to_string()));
    assert_eq!(warm.args[resumed..resumed + after.len()], after[..]);
    assert_eq!(
        warm.args[resumed + after.len()..],
        agent.args[resumed + 1..]
    );
    // What the cache is keyed on is there as it is: model, effort, its server, its settings with the fence.
    for kept in [
        "opus",
        "high",
        "/home/mcp.json",
        "/home/fence.json",
        "--add-dir=/files",
    ] {
        assert!(warm.args.iter().any(|a| a == kept), "{kept} kept");
    }
    assert!(warm.args.windows(2).any(|w| w == ["--max-turns", "1"]));
    assert!(warm.args.contains(&"--no-session-persistence".to_string()));
    // Never the agent's own session, never a point in it: it would be written, or not all of it read.
    assert!(!warm
        .args
        .iter()
        .any(|a| a.starts_with("--resume-session-at")));
    assert_eq!(
        warm.args
            .iter()
            .filter(|a| a.starts_with("--resume"))
            .count(),
        1
    );
    assert_eq!(warm.env, agent.env);
    assert!(warm.fence_applied);
    // The token never in an argument.
    assert!(!warm.args.iter().any(|a| a.contains("secret")));
}

#[test]
fn a_warm_up_sends_its_dot_after_initialize_and_its_hook_takes_every_tool() {
    let warm = launch(&mut plugin(), raw(&warm_params(), true)).unwrap();
    assert_eq!(warm.writes.len(), 2);
    let init: Value = serde_json::from_str(&warm.writes[0]).unwrap();
    assert_eq!(init["request"]["subtype"], "initialize");
    let hooks = &init["request"]["hooks"]["PreToolUse"];
    assert_eq!(hooks.as_array().unwrap().len(), 1);
    // No matcher: every tool, Escouade's and the user's servers' included.
    assert!(hooks[0].get("matcher").is_none());
    assert_eq!(hooks[0]["hookCallbackIds"], json!(["warm"]));
    let message: Value = serde_json::from_str(&warm.writes[1]).unwrap();
    assert_eq!(message["type"], "user");
    assert_eq!(message["message"]["content"], WARM_MESSAGE);
    assert_eq!(WARM_MESSAGE, ".");
}

#[test]
fn the_field_is_read_raw_and_without_it_the_launch_is_the_agents() {
    // The same parameters but `warm`: the agent's own launch, its rules and none of a warm-up's arguments.
    let mut p = plugin();
    let plain = launch(&mut p, raw(&warm_params(), false)).unwrap();
    assert!(!plain.args.contains(&"--no-session-persistence".to_string()));
    assert!(!plain.args.contains(&"--max-turns".to_string()));
    // `warm` false said in the JSON: not a warm-up either.
    let mut v = raw(&warm_params(), false);
    v["warm"] = json!(false);
    let plain = launch(&mut p, v).unwrap();
    assert!(!plain.args.contains(&"--max-turns".to_string()));
}

#[test]
fn a_warm_up_is_only_made_from_a_copy_of_a_whole_session() {
    for start in [
        StartAt::New,
        StartAt::Resume {
            session: "s1".into(),
        },
        StartAt::Fork {
            of: "s1".into(),
            at: Some("e1".into()),
        },
        StartAt::Fork {
            of: String::new(),
            at: None,
        },
    ] {
        let p = LaunchParams {
            start: start.clone(),
            ..agent_params()
        };
        let refused = launch(&mut plugin(), raw(&p, true)).unwrap_err();
        assert!(refused.contains("warm-up"), "{start:?}: {refused}");
    }
}

fn frames(p: &mut Plugin, line: Value) -> Vec<Item> {
    let v = p
        .handle(
            method::FRAMES,
            json!({ "agent": "a1", "frames": [line.to_string()] }),
        )
        .unwrap();
    serde_json::from_value(v["items"].clone()).unwrap()
}

fn written(items: &[Item]) -> Vec<Value> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Write { line } => Some(serde_json::from_str(line).unwrap()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_warm_up_runs_no_tool_and_asks_the_user_nothing() {
    let mut p = plugin();
    launch(&mut p, raw(&warm_params(), true)).unwrap();
    // Its hook, whatever the tool: denied.
    for tool in ["Bash", "Read", "mcp__escouade__approve_ticket", "Write"] {
        let hook = json!({ "type": "control_request", "request_id": "h1", "request": {
            "subtype": "hook_callback", "callback_id": "warm", "tool_use_id": "t1",
            "input": { "hook_event_name": "PreToolUse", "tool_name": tool, "tool_input": {}, "permission_mode": "acceptEdits" },
        } });
        let items = frames(&mut p, hook);
        let lines = written(&items);
        assert_eq!(lines.len(), 1, "{tool}: one answer, no rule");
        let r = &lines[0]["response"];
        assert_eq!(r["request_id"], "h1");
        assert_eq!(
            r["response"]["hookSpecificOutput"]["permissionDecision"],
            "deny"
        );
    }
    // A call that would ask: denied here, no card.
    let ask = json!({ "type": "control_request", "request_id": "c1", "request": {
        "subtype": "can_use_tool", "tool_name": "Bash", "tool_use_id": "t2", "input": { "command": "ls" },
    } });
    let items = frames(&mut p, ask);
    assert!(!items
        .iter()
        .any(|i| matches!(i, Item::Permission { .. } | Item::PermissionCard { .. })));
    let lines = written(&items);
    assert_eq!(lines[0]["response"]["request_id"], "c1");
    assert_eq!(lines[0]["response"]["response"]["behavior"], "deny");
}

#[test]
fn the_agents_own_launch_after_a_warm_up_has_its_hook_again() {
    // One plugin, the agent warmed then launched again under the same key: its own rules come back.
    let mut p = plugin();
    launch(&mut p, raw(&warm_params(), true)).unwrap();
    let own = launch(&mut p, raw(&agent_params(), false)).unwrap();
    let init: Value = serde_json::from_str(&own.writes[0]).unwrap();
    assert_eq!(
        init["request"]["hooks"]["PreToolUse"][0]["hookCallbackIds"],
        json!(["kept"])
    );
}

#[test]
fn its_manifest_declares_it_warms_and_its_settings() {
    let m: Value = serde_json::from_str(crate::MANIFEST).unwrap();
    // What the core read in its own code before ESC-982, now declared (docs/PLUGINS.md §2.2).
    assert_eq!(
        m["contributes"]["harnesses"][0]["caps"]["warm"],
        json!({
            "leads": [{ "ttl": 3600, "after": 3000 }, { "ttl": 300, "after": 210 }],
            "minContext": 60000,
            "compactAt": 0.85,
            "clean": ["file-history/{copy}", "session-env/{copy}"]
        })
    );
    let settings = m["contributes"]["settings"].as_array().unwrap();
    let get = |k: &str| settings.iter().find(|s| s["key"] == k).unwrap().clone();
    assert_eq!(get("autowarm.on")["default"], false);
    assert_eq!(get("autowarm.hours")["default"], "4");
    let options = get("autowarm.hours");
    let hours: Vec<&str> = options["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["value"].as_str().unwrap())
        .collect();
    assert_eq!(hours.first(), Some(&"1"));
    assert_eq!(hours.last(), Some(&"12"));
    assert_eq!(hours.len(), 12);
    assert_eq!(get("autowarm.quota")["default"], "80");
    assert_eq!(get("autowarm.project.on")["scope"], "project");
    assert_eq!(get("autowarm.project.on")["default"], "inherit");
}
