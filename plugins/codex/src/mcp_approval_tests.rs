//! The approval of a call of an MCP server's tool (ESC-960): Codex asks it by `mcpServer/elicitation/request`
//! (`_meta.codex_approval_kind: "mcp_tool_call"`); it becomes a card of Escouade, whose answer goes back to Codex. Out
//! of Bypass and Auto, Codex is launched so that it asks it for every tool of Escouade's server, not only for those
//! its annotations call destructive: the card stands between an agent and Escouade's tools, whatever their annotations.

use super::*;

fn granted(mode: &str) -> LaunchParams {
    LaunchParams {
        mode: mode.into(),
        escouade: Some(Grant {
            url: "http://127.0.0.1:1/mcp".into(),
            token: "jeton".into(),
        }),
        ..params()
    }
}

const PROMPT: &str = "mcp_servers.escouade.default_tools_approval_mode=\"prompt\"";

fn asks_every_tool(p: LaunchParams) -> bool {
    Agent::new(&attach())
        .launch(&p)
        .args
        .iter()
        .any(|a| a == PROMPT)
}

#[test]
fn out_of_bypass_and_auto_codex_asks_for_every_tool_of_escouades_server() {
    for mode in ["default", "acceptEdits", "plan"] {
        assert!(asks_every_tool(granted(mode)), "{mode}");
    }
    // Neither in Bypass, which asks nothing, nor in Auto, whose reviewer is Codex's own (another ticket).
    for mode in ["bypassPermissions", "auto"] {
        assert!(!asks_every_tool(granted(mode)), "{mode}");
    }
    // A discussion is read only, whatever its mode: it asks as Plan does.
    assert!(asks_every_tool(LaunchParams {
        read_only: true,
        ..granted("bypassPermissions")
    }));
    // Without Escouade's server, nothing of it.
    assert!(!asks_every_tool(params()));
}

#[test]
fn its_option_comes_after_the_server_it_sets() {
    let args = Agent::new(&attach()).launch(&granted("default")).args;
    let url = args
        .iter()
        .position(|a| a.starts_with("mcp_servers.escouade.url="));
    let prompt = args.iter().position(|a| a == PROMPT);
    assert!(url.is_some() && prompt > url, "{args:?}");
    assert_eq!(args[prompt.unwrap() - 1], "-c");
}

/// The item of a call of `tool`, as Codex starts it.
fn call_started(id: &str, tool: &str, arguments: Value) -> String {
    json!({ "method": "item/started", "params": { "threadId": "thr", "turnId": "t1", "item": {
        "type": "mcpToolCall", "id": id, "server": "escouade", "tool": tool, "status": "inProgress",
        "arguments": arguments,
    } } })
    .to_string()
}

/// Codex's request, as 0.177.4 makes it (`tool_name` in its `_meta`).
fn elicitation(id: u64, tool: &str, params: Value) -> String {
    json!({ "id": id, "method": "mcpServer/elicitation/request", "params": {
        "threadId": "thr", "turnId": "t1", "serverName": "escouade", "mode": "form",
        "_meta": {
            "codex_approval_kind": "mcp_tool_call", "persist": ["session", "always"], "tool_name": tool,
            "tool_params": params,
        },
        "message": format!("Allow the escouade MCP server to run tool \"{tool}\"?"),
        "requestedSchema": { "type": "object", "properties": {} },
    } })
    .to_string()
}

fn card(items: &[Item]) -> (String, String, String, Value, bool) {
    items
        .iter()
        .find_map(|i| match i {
            Item::PermissionCard {
                request,
                call,
                tool,
                input,
                can_always,
                ..
            } => Some((
                request.clone(),
                call.clone(),
                tool.clone(),
                input.clone(),
                *can_always,
            )),
            _ => None,
        })
        .unwrap_or_else(|| panic!("no card: {items:?}"))
}

#[test]
fn the_approval_of_an_mcp_tool_is_a_card_that_names_the_tool_and_its_arguments() {
    let mut a = opened(granted("default"));
    started(&mut a);
    let args = json!({ "project": "demo", "title": "Un ticket" });
    a.frames(&[call_started("call-1", "create_ticket", args.clone())]);
    let items = a.frames(&[elicitation(7, "create_ticket", args.clone())]);
    let (request, call, tool, input, can_always) = card(&items);
    assert_eq!(request, "7");
    assert_eq!(call, "call-1", "the card is the one of its call");
    assert_eq!(tool, "mcp__escouade__create_ticket");
    assert_eq!(input, args);
    // « Toujours » is not offered: what Codex would keep of it is not decided here.
    assert!(!can_always);
    assert!(
        writes(&items).is_empty(),
        "nothing answered without the user"
    );
}

#[test]
fn the_tool_is_read_from_codexs_message_when_its_meta_does_not_name_it() {
    // 0.144.5: no `tool_name`.
    let mut a = opened(granted("plan"));
    started(&mut a);
    a.frames(&[call_started(
        "call-2",
        "delete_ticket",
        json!({ "ticket": "DEM-1" }),
    )]);
    let mut asked = parsed(&elicitation(
        8,
        "delete_ticket",
        json!({ "ticket": "DEM-1" }),
    ));
    asked["params"]["_meta"]
        .as_object_mut()
        .unwrap()
        .remove("tool_name");
    let items = a.frames(&[asked.to_string()]);
    let (_, call, tool, input, _) = card(&items);
    assert_eq!(tool, "mcp__escouade__delete_ticket");
    assert_eq!(call, "call-2");
    assert_eq!(input, json!({ "ticket": "DEM-1" }));
}

#[test]
fn allowed_codex_runs_the_call_once_refused_it_declines_it() {
    let mut a = opened(granted("default"));
    started(&mut a);
    a.frames(&[elicitation(
        9,
        "approve_ticket",
        json!({ "ticket": "DEM-1" }),
    )]);
    let lines = a.answer_permission(&answer("9", true, None));
    let m = parsed(&lines[0]);
    assert_eq!(m["id"], 9);
    assert_eq!(m["result"]["action"], "accept");
    // Once: nothing kept by Codex for the session or for good.
    assert!(m["result"]["_meta"].is_null(), "{m}");

    a.frames(&[elicitation(
        10,
        "approve_ticket",
        json!({ "ticket": "DEM-1" }),
    )]);
    let lines = a.answer_permission(&AnswerPermission {
        always: true,
        ..answer("10", true, None)
    });
    let m = parsed(&lines[0]);
    assert_eq!(m["result"]["action"], "accept");
    assert!(
        m["result"]["_meta"].is_null(),
        "« Toujours » is not this card's: {m}"
    );

    a.frames(&[elicitation(
        11,
        "delete_ticket",
        json!({ "ticket": "DEM-1" }),
    )]);
    let lines = a.answer_permission(&answer("11", false, Some("Pas ce ticket.")));
    let m = parsed(&lines[0]);
    assert_eq!(m["id"], 11);
    assert_eq!(m["result"]["action"], "decline");
    // The reason given is told to the agent, as for its other cards.
    assert_eq!(parsed(&lines[1])["method"], "turn/steer");
}

#[test]
fn another_elicitation_of_a_server_is_no_card_of_a_tool() {
    let mut a = opened(granted("default"));
    started(&mut a);
    let items = a.frames(&[json!({ "id": 12, "method": "mcpServer/elicitation/request", "params": {
        "threadId": "thr", "turnId": "t1", "serverName": "autre", "mode": "form",
        "message": "Votre nom ?", "requestedSchema": { "type": "object", "properties": { "nom": { "type": "string" } } },
    } })
    .to_string()]);
    assert!(!items
        .iter()
        .any(|i| matches!(i, Item::PermissionCard { .. })));
}
