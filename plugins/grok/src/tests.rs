use super::*;
use escouade_plugin_protocol::engine::{OneShotOutput, OneShotParams};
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
    assert_eq!(acp.args, ["agent", "stdio", "--no-auto-update"]);
    assert!(
        acp.extensions.is_empty(),
        "the generic client: no extension of Grok's is known yet (GB-7)"
    );
    let auth = acp.authenticate.as_ref().expect("it asks to be signed in");
    assert!(auth.wanted());
    assert_eq!(auth.order(), ["xai.api_key", "cached_token"]);
    // Escouade's four modes, each on one of Grok's.
    let modes: Vec<(&str, &str)> = acp
        .modes
        .iter()
        .map(|(k, v)| (k.as_str(), v.as_str()))
        .collect();
    assert_eq!(
        modes,
        [
            ("acceptEdits", "acceptEdits"),
            ("bypassPermissions", "always-approve"),
            ("default", "ask"),
            ("plan", "plan"),
        ]
    );
    assert_eq!(grok.efforts, ["low", "medium", "high"]);
    assert_eq!(acp.efforts.len(), 3);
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
