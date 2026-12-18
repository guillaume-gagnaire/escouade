//! The MCP server on a free port, against a real MCP client (rmcp's) and raw HTTP requests.

use super::activity::{self, ActivityEntry, Outcome};
use super::http::{INVALID_PARAMS, INVALID_REQUEST, MAX_BODY, MAX_TEXT_BODY, REFUSED};
use super::tools::Tools;
use super::*;
use crate::core_tests::{harness, Harness};
use crate::model::{Project, Settings};
use crate::paths::{test_dir, DataDir};
use base64::Engine;
use escouade_mcp::activity::KEPT;
use escouade_mcp::port::held_port;
use escouade_mcp::PORTS;
use rmcp::model::CallToolRequestParams;
use rmcp::service::RunningService;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::{RoleClient, ServiceExt};
use serde_json::{json, Value};
use std::net::Ipv4Addr;
use std::sync::Arc;
use std::time::Duration;
use tauri::test::mock_app;

/// The tools the server offers, sorted: those that read (`READING`, M2), those that act
/// (`ACTING`, M4) and those only an agent of Escouade may call (`AGENTS_ONLY`, M4). A tool is added
/// here knowingly. None may run a command; the flow tools do what the window's buttons of the
/// board do, and so two are named for it (`NAMED_FOR_IT`: approving runs the tests and merges,
/// deleting deletes; `delete_agent` only asks the user, who confirms in the window). The only two that answer for the user (`ANSWERING`) never give a lasting
/// permission.
pub(super) const EXPOSED: &[&str] = &[
    "add_directive",
    "answer_ask",
    "answer_permission",
    "answer_question",
    "approve_ticket",
    "ask_user",
    "browser_console",
    "capture_browser",
    "claim_inbox_view",
    "close_browser",
    "close_page",
    "create_agent",
    "create_folder",
    "create_scheduled_task",
    "create_ticket",
    "delete_agent",
    "delete_folder",
    "delete_scheduled_task",
    "delete_ticket",
    "dismiss_block",
    "drive_browser",
    "forget_memory",
    "get_agent_summary",
    "get_ask",
    "get_ask_file",
    "get_background_output",
    "get_board",
    "get_page",
    "get_pull_request",
    "get_spec_tree",
    "get_ticket",
    "get_ticket_file",
    "get_ticket_image",
    "get_usage",
    "get_workflow",
    "leave_to_user",
    "list_agents",
    "list_asks",
    "list_background_work",
    "list_backups",
    "list_browsers",
    "list_directives",
    "list_folders",
    "list_projects",
    "list_pull_requests",
    "list_requests",
    "list_scheduled_tasks",
    "list_tickets",
    "message_subagent",
    "move_agent",
    "move_ticket",
    "open_browser",
    "pause_scheduled_task",
    "read_browser",
    "read_memory",
    "read_spec_page",
    "reject_ticket",
    "report_progress",
    "resolve_conflict",
    "resume_ticket",
    "revoke_directive",
    "search_memory",
    "search_spec",
    "send_message",
    "set_board",
    "settle_inbox_view",
    "show_page",
    "split_ticket",
    "start_ticket",
    "stop_agent",
    "stop_background_work",
    "switch_agent_account",
    "team_propose",
    "undo_action",
    "update_ask",
    "update_folder",
    "update_scheduled_task",
    "update_ticket",
    "wait_ask",
    "wait_ticket",
    "withdraw_ask",
    "write_memory",
    "write_spec_page",
];

/// Those of `EXPOSED` that only read.
pub(super) const READING: &[&str] = &[
    "browser_console",
    "capture_browser",
    "get_agent_summary",
    "get_ask",
    "get_ask_file",
    "get_background_output",
    "get_board",
    "get_page",
    "get_pull_request",
    "get_spec_tree",
    "get_ticket",
    "get_ticket_file",
    "get_ticket_image",
    "get_usage",
    "get_workflow",
    "list_agents",
    "list_asks",
    "list_background_work",
    "list_backups",
    "list_browsers",
    "list_folders",
    "list_projects",
    "list_pull_requests",
    "list_requests",
    "list_scheduled_tasks",
    "list_tickets",
    "read_browser",
    "read_memory",
    "read_spec_page",
    "search_memory",
    "search_spec",
    "wait_ask",
    "wait_ticket",
];

/// Those that act, under the guardrails of the window and the autopilot.
pub(super) const ACTING: &[&str] = &[
    "answer_ask",
    "answer_permission",
    "answer_question",
    "approve_ticket",
    "ask_user",
    "claim_inbox_view",
    "close_page",
    "create_agent",
    "create_folder",
    "create_scheduled_task",
    "create_ticket",
    "delete_folder",
    "delete_scheduled_task",
    "delete_ticket",
    "dismiss_block",
    "forget_memory",
    "message_subagent",
    "move_agent",
    "move_ticket",
    "pause_scheduled_task",
    "reject_ticket",
    "resolve_conflict",
    "resume_ticket",
    "send_message",
    "set_board",
    "settle_inbox_view",
    "show_page",
    "start_ticket",
    "stop_agent",
    "stop_background_work",
    "switch_agent_account",
    "update_ask",
    "update_folder",
    "update_scheduled_task",
    "update_ticket",
    "withdraw_ask",
    "write_memory",
    "write_spec_page",
];

/// Those that answer an agent's request for the user.
pub(super) const ANSWERING: &[&str] = &["answer_permission", "answer_question"];

/// The flow tools named for what they do, as the window's buttons are: (tool, the word of
/// `FORBIDDEN` it holds).
const NAMED_FOR_IT: &[(&str, &str)] = &[
    // The box « À toi »: a request the user left to the caller, and no other (ESC-509).
    ("answer_ask", "answer"),
    ("approve_ticket", "approve"),
    ("delete_agent", "delete"),
    ("delete_folder", "delete"),
    ("delete_scheduled_task", "delete"),
    ("delete_ticket", "delete"),
];

/// Those an external Claude is refused.
pub(super) const AGENTS_ONLY: &[&str] = &["delete_agent", "report_progress", "split_ticket"];

/// The Overseer's alone (ESC-462): refused to every other caller.
pub(super) const OVERSEER_ONLY: &[&str] = &[
    "add_directive",
    "leave_to_user",
    "list_directives",
    "revoke_directive",
    "undo_action",
];

/// The test's own tool, beside them in tests (`tools::Tools::test_router`).
pub(super) const TEST_TOOL: &str = "whoami";

/// What a tool's name may never hold.
const FORBIDDEN: &[&str] = &[
    "permission",
    "approve",
    "accept",
    "allow",
    "answer",
    "command",
    "bash",
    "shell",
    "exec",
    "run",
    "test",
    "merge",
    "delete",
    "remove",
    "discard",
    "kill",
];

/// The `initialize` of Claude Code 2.1.289 (the version of the handshake it falls back on).
pub(super) const INITIALIZE: &str = r#"{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2025-11-25","capabilities":{},"clientInfo":{"name":"claude-code","version":"2.1.289"}}}"#;

fn url(port: u16) -> String {
    format!("http://127.0.0.1:{port}/mcp")
}

/// The harness's server started: its port and the token of Claude outside Escouade.
pub(super) fn started(h: &Harness) -> (u16, String) {
    let port = h.core.mcp.start(0).unwrap();
    (port, h.core.mcp.external_token().unwrap())
}

/// A real MCP client, initialized with `token`.
pub(super) async fn client(
    port: u16,
    token: &str,
) -> Result<RunningService<RoleClient, ()>, Box<rmcp::service::ClientInitializeError>> {
    // rmcp's client is on reqwest 0.13, built here without a TLS provider of its own (another
    // crate asks for `rustls-no-provider`): it would panic without the process's (plain HTTP all
    // the same).
    let _ = rustls::crypto::ring::default_provider().install_default();
    let config = StreamableHttpClientTransportConfig::with_uri(url(port)).auth_header(token);
    ().serve(StreamableHttpClientTransport::from_config(config))
        .await
        .map_err(Box::new)
}

fn http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

/// A raw POST of `body` to the server, with `headers` besides what MCP asks: its status and its
/// text.
pub(super) async fn post(port: u16, headers: &[(&str, &str)], body: &str) -> (u16, String) {
    let mut req = http()
        .post(url(port))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let resp = req.body(body.to_string()).send().await.unwrap();
    (resp.status().as_u16(), resp.text().await.unwrap())
}

/// `post`, where the server may also cut the connection before it has read the whole body: a body
/// over the cap is refused with 413, which Linux may deliver as a broken pipe to a client still
/// writing it (Windows lets the 413 be read). None: cut.
async fn post_or_cut(port: u16, headers: &[(&str, &str)], body: &str) -> Option<(u16, String)> {
    let mut req = http()
        .post(url(port))
        .header("content-type", "application/json")
        .header("accept", "application/json, text/event-stream");
    for (name, value) in headers {
        req = req.header(*name, *value);
    }
    let resp = req.body(body.to_string()).send().await.ok()?;
    Some((resp.status().as_u16(), resp.text().await.ok()?))
}

/// Refused at the gate for its size: 413 (the message of its JSON-RPC error, answering the id 1
/// of `call_of`, when it says one), or the connection cut while the body was written.
async fn refused_for_size(port: u16, headers: &[(&str, &str)], body: &str, says: Option<&str>) {
    if let Some((status, text)) = post_or_cut(port, headers, body).await {
        assert_eq!(status, 413, "{text}");
        if let Some(says) = says {
            assert_eq!(refusal(&text, json!(1), INVALID_REQUEST), says);
        }
    }
}

/// The message of a refusal at the gate, once its body is seen to be a well-formed JSON-RPC error
/// (ESC-619) answering `id` with `code`, and nothing else.
fn refusal(text: &str, id: Value, code: i64) -> String {
    let answer: Value = serde_json::from_str(text).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(answer["jsonrpc"], "2.0", "{text}");
    assert_eq!(answer["id"], id, "{text}");
    assert_eq!(answer["error"]["code"], code, "{text}");
    assert!(answer.get("result").is_none(), "{text}");
    assert_eq!(answer.as_object().unwrap().len(), 3, "{text}");
    assert_eq!(answer["error"].as_object().unwrap().len(), 2, "{text}");
    answer["error"]["message"].as_str().unwrap().to_string()
}

pub(super) fn bearer(token: &str) -> String {
    format!("Bearer {token}")
}

/// `request` written as is on a connection of its own, and what the server answers until it
/// closes it (5 s at most): for what reqwest would not send (no `Host`, an absolute URI).
async fn raw(port: u16, request: &str) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let _ = tokio::time::timeout(Duration::from_secs(5), s.read_to_end(&mut out)).await;
    String::from_utf8_lossy(&out).to_string()
}

/// A raw `POST <target>` of `INITIALIZE` with `headers` (each a whole line), the connection closed
/// after the answer.
fn raw_post(target: &str, headers: &[String]) -> String {
    let mut request = format!("POST {target} HTTP/1.1\r\n");
    for h in headers {
        request.push_str(h);
        request.push_str("\r\n");
    }
    request.push_str(&format!(
        "Content-Type: application/json\r\nAccept: application/json, text/event-stream\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{INITIALIZE}",
        INITIALIZE.len()
    ));
    request
}

/// The status of a raw answer (its first line's code), 0 for none.
fn raw_status(answer: &str) -> u16 {
    answer
        .split_whitespace()
        .nth(1)
        .and_then(|c| c.parse().ok())
        .unwrap_or(0)
}

fn refusals(h: &Harness) -> Vec<ActivityEntry> {
    h.core
        .mcp
        .activity
        .entries()
        .into_iter()
        .filter(|e| e.outcome == "refused")
        .collect()
}

/// What a tool's call answered, as text.
pub(super) fn answer_text(result: &rmcp::model::CallToolResult) -> String {
    serde_json::to_value(result).unwrap()["content"][0]["text"]
        .as_str()
        .unwrap()
        .to_string()
}

pub(super) fn names(tools: &[rmcp::model::Tool]) -> Vec<String> {
    let mut names: Vec<String> = tools.iter().map(|t| t.name.to_string()).collect();
    names.sort();
    names
}

/// The two lists of the plugin Claude Code (ESC-962): the tools that act, which it asks for in Plan and in Auto, and the
/// others. Read from its source, which the plugin compiles alone.
fn claude_plugin_lists() -> (Vec<String>, Vec<String>) {
    let source = include_str!("../../../plugins/claude/src/acting.rs");
    let list = |name: &str| -> Vec<String> {
        let from = source
            .find(&format!("pub const {name}:"))
            .unwrap_or_else(|| panic!("{name} in acting.rs"));
        let body = &source[from..];
        let body = &body[body.find('[').unwrap() + 1..];
        let body = &body[body.find('[').unwrap() + 1..body.find("];").unwrap()];
        body.lines()
            .map(str::trim)
            .filter(|l| l.starts_with('"'))
            .map(|l| l.trim_end_matches(',').trim_matches('"').to_string())
            .collect()
    };
    (list("ACTING"), list("NOT_ACTING"))
}

#[test]
fn every_tool_of_the_server_is_classed_by_the_plugin_claude_code_as_acting_or_not() {
    // A new tool goes in one of the two lists of `plugins/claude/src/acting.rs`: whether Claude Code asks before it in
    // Plan and in Auto is decided, never left to chance.
    let (acting, not_acting) = claude_plugin_lists();
    let both: Vec<&String> = acting.iter().filter(|t| not_acting.contains(t)).collect();
    assert!(both.is_empty(), "in both lists: {both:?}");
    let mut classed: Vec<String> = acting.iter().chain(&not_acting).cloned().collect();
    classed.sort();
    let served = names(&Tools::tool_router().list_all());
    let unclassed: Vec<&String> = served.iter().filter(|t| !classed.contains(t)).collect();
    assert!(
        unclassed.is_empty(),
        "to class in plugins/claude/src/acting.rs: {unclassed:?}"
    );
    let gone: Vec<&String> = classed.iter().filter(|t| !served.contains(t)).collect();
    assert!(gone.is_empty(), "no longer served: {gone:?}");
    // What it reads is never asked for by this rule.
    for t in Tools::tool_router().list_all() {
        if t.annotations.as_ref().and_then(|a| a.read_only_hint) == Some(true) {
            assert!(!acting.contains(&t.name.to_string()), "{} reads", t.name);
        }
    }
}

#[tokio::test]
async fn claude_outside_escouade_initializes_and_lists_the_tools_with_its_token() {
    let h = harness("mcp-initialize");
    let (port, token) = started(&h);
    assert!(PORTS.contains(&port), "{port}");
    let c = client(port, &token).await.unwrap();
    let info = c.peer_info().unwrap();
    assert_eq!(info.server_info.as_ref().unwrap().name, "escouade");
    assert!(info.capabilities.tools.is_some());
    let mut listed = names(&c.list_all_tools().await.unwrap());
    listed.retain(|n| n != TEST_TOOL);
    assert_eq!(listed, EXPOSED);
    let who = c
        .call_tool(CallToolRequestParams::new(TEST_TOOL))
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&answer_text(&who)).unwrap(),
        json!({ "caller": "external" })
    );
    // The call is in the activity log, under the name the window shows.
    let last = h.core.mcp.activity.entries().pop().unwrap();
    assert_eq!(
        (last.caller.as_str(), last.tool.as_str(), last.outcome),
        ("Claude (hors Escouade)", TEST_TOOL, "ok")
    );
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn the_server_offers_exactly_its_tools_and_only_three_are_named_for_approving_or_deleting() {
    // The router the app ships, without the test's tool.
    let shipped = names(&Tools::tool_router().list_all());
    assert_eq!(shipped, EXPOSED);
    let h = harness("mcp-tools");
    let (port, token) = started(&h);
    let c = client(port, &token).await.unwrap();
    let listed = names(&c.list_all_tools().await.unwrap());
    let mut expected: Vec<String> = EXPOSED.iter().map(|s| s.to_string()).collect();
    expected.push(TEST_TOOL.to_string());
    expected.sort();
    assert_eq!(listed, expected);
    for name in &listed {
        for word in FORBIDDEN {
            // The two tools that answer for the user are named for it, and only they.
            if ANSWERING.contains(&name.as_str()) && ["permission", "answer"].contains(word) {
                continue;
            }
            // So are the three that approve (tests, commit, merge) or delete (a ticket, a folder).
            if NAMED_FOR_IT.contains(&(name.as_str(), *word)) {
                continue;
            }
            assert!(!name.contains(word), "{name} holds {word}");
        }
    }
    c.cancel().await.unwrap();
    h.core.mcp.stop();
}

#[tokio::test]
async fn a_request_without_a_token_or_with_an_unknown_one_is_refused_and_logged() {
    let h = harness("mcp-no-token");
    let (port, token) = started(&h);
    // No token, another scheme, an unknown token, the token of another run: 401.
    let wrong = "d3JvbmctdG9rZW4td3JvbmctdG9rZW4td3JvbmctdG9r";
    for auth in [
        None,
        Some(format!("Basic {token}")),
        Some(bearer(wrong)),
        Some(bearer(&token[..token.len() - 1])),
        Some("Bearer".to_string()),
    ] {
        let headers: Vec<(&str, &str)> = auth
            .as_deref()
            .map(|a| vec![("authorization", a)])
            .unwrap_or_default();
        let (status, text) = post(port, &headers, INITIALIZE).await;
        assert_eq!(status, 401, "{auth:?}: {text}");
    }
    // The real client cannot even initialize.
    assert!(client(port, wrong).await.is_err());
    // The token passes, its scheme in any case.
    let (status, text) = post(
        port,
        &[("authorization", &format!("bearer {token}"))],
        INITIALIZE,
    )
    .await;
    assert_eq!(status, 200, "{text}");
    // Each refusal is logged, from an unknown client, without the token it brought.
    let refused = refusals(&h);
    assert!(refused.len() >= 6, "{refused:?}");
    let messages: Vec<&str> = refused
        .iter()
        .map(|e| e.message.as_deref().unwrap())
        .collect();
    assert!(
        messages.contains(&"Requête refusée : pas de jeton"),
        "{messages:?}"
    );
    assert!(
        messages.contains(&"Requête refusée : jeton inconnu"),
        "{messages:?}"
    );
    for e in &refused {
        assert_eq!((e.caller.as_str(), e.tool.as_str()), ("Client inconnu", ""));
        assert_eq!(e.summary, "POST /mcp");
        let shown = serde_json::to_string(e).unwrap();
        assert!(!shown.contains(wrong) && !shown.contains(&token), "{shown}");
    }
    // The window was told of each one as it came.
    let told = h
        .events
        .lock()
        .iter()
        .filter(|e| e["type"] == "mcpActivity" && e["entry"]["outcome"] == "refused")
        .count();
    assert_eq!(told, refused.len());
    // Whatever the method: a GET (an SSE stream) or a DELETE (a session's end) without a token
    // is refused by our guard too, before rmcp.
    for method in [reqwest::Method::GET, reqwest::Method::DELETE] {
        let before = refusals(&h).len();
        let resp = http()
            .request(method.clone(), url(port))
            .header("accept", "application/json, text/event-stream")
            .send()
            .await
            .unwrap();
        assert_eq!(resp.status().as_u16(), 401, "{method}");
        let refused = refusals(&h);
        assert_eq!(refused.len(), before + 1, "{method}: {refused:?}");
        let last = refused.last().unwrap();
        assert_eq!(last.summary, format!("{method} /mcp"));
        assert_eq!(
            last.message.as_deref(),
            Some("Requête refusée : pas de jeton")
        );
    }
    h.core.mcp.stop();
}

#[tokio::test]
async fn a_foreign_host_or_a_web_pages_origin_is_refused_whatever_the_token() {
    let h = harness("mcp-host-origin");
    let (port, token) = started(&h);
    let auth = bearer(&token);
    let other = if port == *PORTS.end() {
        port - 1
    } else {
        port + 1
    };
    // Each one refused by our own guard (rmcp's, behind it, logs nothing): its entry says so.
    let refused_by_us = |h: &Harness, before: usize, message: &str| {
        let refused = refusals(h);
        assert_eq!(refused.len(), before + 1, "{message}: {refused:?}");
        let last = refused.last().unwrap();
        assert_eq!(last.message.as_deref(), Some(message));
        assert_eq!(
            (last.caller.as_str(), last.tool.as_str()),
            ("Client inconnu", "")
        );
    };
    for host in [
        format!("evil.example:{port}"),
        format!("127.0.0.1:{other}"),
        "localhost".to_string(),
        format!("127.0.0.1.evil.example:{port}"),
    ] {
        let before = refusals(&h).len();
        let (status, text) = post(
            port,
            &[("host", &host), ("authorization", &auth)],
            INITIALIZE,
        )
        .await;
        assert_eq!(status, 403, "{host}: {text}");
        refused_by_us(
            &h,
            before,
            &format!("Requête refusée : en-tête Host inattendu ({host})"),
        );
    }
    // No Host at all.
    let before = refusals(&h).len();
    let answer = raw(port, &raw_post("/mcp", &[format!("Authorization: {auth}")])).await;
    assert_eq!(raw_status(&answer), 403, "{answer}");
    refused_by_us(&h, before, "Requête refusée : pas d’en-tête Host");
    // An absolute URI that names another host than its own header.
    let before = refusals(&h).len();
    let answer = raw(
        port,
        &raw_post(
            &format!("http://evil.example:{port}/mcp"),
            &[
                format!("Host: 127.0.0.1:{port}"),
                format!("Authorization: {auth}"),
            ],
        ),
    )
    .await;
    assert_eq!(raw_status(&answer), 403, "{answer}");
    refused_by_us(
        &h,
        before,
        &format!("Requête refusée : en-tête Host inattendu (evil.example:{port})"),
    );
    // The same, naming this server: it passes.
    let answer = raw(
        port,
        &raw_post(
            &format!("http://127.0.0.1:{port}/mcp"),
            &[
                format!("Host: 127.0.0.1:{port}"),
                format!("Authorization: {auth}"),
            ],
        ),
    )
    .await;
    assert_eq!(raw_status(&answer), 200, "{answer}");
    let before = refusals(&h).len();
    let (status, text) = post(
        port,
        &[("origin", "http://localhost"), ("authorization", &auth)],
        INITIALIZE,
    )
    .await;
    assert_eq!(status, 403, "{text}");
    refused_by_us(
        &h,
        before,
        "Requête refusée : en-tête Origin d’une page web (http://localhost)",
    );
    // The server's own names pass.
    for host in [format!("localhost:{port}"), format!("127.0.0.1:{port}")] {
        let (status, text) = post(
            port,
            &[("host", &host), ("authorization", &auth)],
            INITIALIZE,
        )
        .await;
        assert_eq!(status, 200, "{host}: {text}");
    }
    // Another path than the endpoint's, with the token: refused too, the caller known.
    let resp = http()
        .post(format!("http://127.0.0.1:{port}/other"))
        .header("authorization", &auth)
        .send()
        .await
        .unwrap();
    assert_eq!(resp.status().as_u16(), 404);
    let last = refusals(&h).pop().unwrap();
    assert_eq!(
        (last.caller.as_str(), last.message.as_deref()),
        (
            "Claude (hors Escouade)",
            Some("Requête refusée : chemin inconnu (/other)")
        )
    );
    h.core.mcp.stop();
}

#[tokio::test]
async fn claude_codes_discover_probe_its_initialize_and_an_unknown_method_get_json_rpc_answers() {
    let h = harness("mcp-protocol");
    let (port, token) = started(&h);
    let auth = bearer(&token);
    // Claude Code 2.1.289 first probes with `server/discover` (2026-07-28).
    let discover = json!({
        "jsonrpc": "2.0",
        "id": 0,
        "method": "server/discover",
        "params": { "_meta": {
            "io.modelcontextprotocol/protocolVersion": "2026-07-28",
            "io.modelcontextprotocol/clientInfo": { "name": "claude-code", "version": "2.1.289" },
            "io.modelcontextprotocol/clientCapabilities": {}
        } }
    });
    let (status, text) = post(
        port,
        &[
            ("authorization", &auth),
            ("mcp-protocol-version", "2026-07-28"),
            ("mcp-method", "server/discover"),
        ],
        &discover.to_string(),
    )
    .await;
    assert_eq!(status, 200, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(answer["id"], 0, "{answer}");
    let versions = answer["result"]["supportedVersions"].as_array().unwrap();
    assert!(versions.contains(&json!("2025-11-25")), "{answer}");
    // Then its `initialize`, in JSON.
    let (status, text) = post(port, &[("authorization", &auth)], INITIALIZE).await;
    assert_eq!(status, 200, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        answer["result"]["protocolVersion"], "2025-11-25",
        "{answer}"
    );
    assert_eq!(
        answer["result"]["serverInfo"]["name"], "escouade",
        "{answer}"
    );
    // A method the server does not know: a JSON-RPC error, not a broken answer.
    let unknown = r#"{"jsonrpc":"2.0","id":7,"method":"escouade/nothing","params":{}}"#;
    let (_, text) = post(
        port,
        &[
            ("authorization", &auth),
            ("mcp-protocol-version", "2025-11-25"),
        ],
        unknown,
    )
    .await;
    let answer: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(
        (&answer["id"], &answer["error"]["code"]),
        (&json!(7), &json!(-32601)),
        "{answer}"
    );
    h.core.mcp.stop();
}

#[tokio::test]
async fn a_tool_called_as_claude_code_calls_it_without_initialize_knows_its_caller() {
    // Claude Code 2.1.296, its `server/discover` answered, goes on in 2026-07-28 (no
    // `initialize`, the version in each request): so it was seen in a trial.
    let h = harness("mcp-protocol-2026");
    let (port, _) = started(&h);
    let token = h.core.mcp.register_agent("a1");
    let call = json!({
        "jsonrpc": "2.0",
        "id": 3,
        "method": "tools/call",
        "params": {
            "name": TEST_TOOL,
            "arguments": {},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientInfo": { "name": "claude-code", "version": "2.1.296" },
                "io.modelcontextprotocol/clientCapabilities": {}
            }
        }
    });
    let (status, text) = post(
        port,
        &[
            ("authorization", &bearer(&token)),
            ("mcp-protocol-version", "2026-07-28"),
            ("mcp-method", "tools/call"),
            ("mcp-name", TEST_TOOL),
        ],
        &call.to_string(),
    )
    .await;
    assert_eq!(status, 200, "{text}");
    let answer: Value = serde_json::from_str(&text).unwrap();
    let said = answer["result"]["content"][0]["text"].as_str().unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(said).unwrap(),
        json!({ "caller": "agent", "agent": "a1" })
    );
    // No agent of that id any more: the log names it by its id.
    let last = h.core.mcp.activity.entries().pop().unwrap();
    assert_eq!(
        (last.caller.as_str(), last.tool.as_str()),
        ("a1", TEST_TOOL)
    );
    h.core.mcp.stop();
}

#[tokio::test]
async fn an_agents_token_is_taken_for_that_agent_until_it_is_forgotten() {
    let h = harness("mcp-agent-token");
    let (p, _) = h.project(false).await;
    let agent = h.core.create_agent(&p.id, None).await.unwrap().meta;
    let (port, external) = started(&h);
    let token = h.core.mcp.register_agent(&agent.id);
    assert_ne!(token, external);
    let c = client(port, &token).await.unwrap();
    let who = c
        .call_tool(CallToolRequestParams::new(TEST_TOOL))
        .await
        .unwrap();
    assert_eq!(
        serde_json::from_str::<Value>(&answer_text(&who)).unwrap(),
        json!({ "caller": "agent", "agent": agent.id })
    );
    let last = h.core.mcp.activity.entries().pop().unwrap();
    assert_eq!(
        (last.caller.as_str(), last.outcome),
        (agent.name.as_str(), "ok")
    );
    c.cancel().await.unwrap();
    // A new one in place of the first: the first is refused.
    let renewed = h.core.mcp.register_agent(&agent.id);
    let (status, _) = post(port, &[("authorization", &bearer(&token))], INITIALIZE).await;
    assert_eq!(status, 401);
    let (status, _) = post(port, &[("authorization", &bearer(&renewed))], INITIALIZE).await;
    assert_eq!(status, 200);
    // Forgotten: refused; the external token still passes.
    h.core.mcp.forget_agent(&agent.id);
    let (status, _) = post(port, &[("authorization", &bearer(&renewed))], INITIALIZE).await;
    assert_eq!(status, 401);
    let (status, _) = post(port, &[("authorization", &bearer(&external))], INITIALIZE).await;
    assert_eq!(status, 200);
    h.core.mcp.stop();
}

#[tokio::test]
async fn a_stopped_server_refuses_connections_and_the_app_stops_it_when_it_quits() {
    let h = harness("mcp-stop");
    let (port, token) = started(&h);
    let (status, _) = post(port, &[("authorization", &bearer(&token))], INITIALIZE).await;
    assert_eq!(status, 200);
    h.core.mcp.stop();
    let err = http().post(url(port)).send().await.unwrap_err();
    assert!(err.is_connect(), "{err:?}");
    assert!(!h.core.mcp.status().running);
    // Started again: on the same port, which it saved.
    h.core.settings.write().mcp_enabled = true;
    h.core.sync_mcp();
    let port = h.core.mcp.status().port;
    assert_eq!(h.core.settings.read().mcp_port, port);
    let (status, _) = post(port, &[("authorization", &bearer(&token))], INITIALIZE).await;
    assert_eq!(status, 200);
    h.core.mcp.stop();
    h.core.sync_mcp();
    assert_eq!(h.core.mcp.status().port, port);
    // The app quits: stopped, and never started again.
    h.core.shutdown();
    assert!(!h.core.mcp.status().running);
    let err = http().post(url(port)).send().await.unwrap_err();
    assert!(err.is_connect(), "{err:?}");
    h.core.sync_mcp();
    assert!(!h.core.mcp.status().running);
}

#[tokio::test]
async fn once_the_app_quits_a_start_under_way_does_not_run_the_server() {
    // A sync that read « not quitting » just before the app quit, then starts: refused.
    let h = harness("mcp-quit-race");
    h.core.quitting.store(true, Ordering::Release);
    assert!(h.core.mcp.start(0).is_err());
    assert!(!h.core.mcp.status().running);
}

#[tokio::test]
async fn a_start_or_a_stop_waits_for_the_sync_under_way() {
    let h = harness("mcp-serialized");
    started(&h);
    // A sync under way (between the settings it read and the start or stop it does).
    let sync = h.core.mcp.sync.lock();
    let done = Arc::new(std::sync::atomic::AtomicBool::new(false));
    let (core, flag) = (h.core.clone(), done.clone());
    let stopping = std::thread::spawn(move || {
        core.mcp.stop();
        flag.store(true, Ordering::SeqCst);
    });
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !done.load(Ordering::SeqCst),
        "stopped in the middle of a sync"
    );
    assert!(h.core.mcp.status().running);
    drop(sync);
    stopping.join().unwrap();
    assert!(!h.core.mcp.status().running);
}

#[test]
fn the_server_starts_and_stops_from_a_thread_an_async_worker_or_a_single_threaded_runtime() {
    let h = {
        let rt = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .unwrap();
        rt.block_on(async { harness("mcp-stop-contexts") })
    };
    // A plain thread (the app's main thread, `shutdown`).
    started(&h);
    h.core.mcp.stop();
    assert!(!h.core.mcp.status().running);
    // A worker of a multi-threaded runtime (a command, a tool): the wait leaves it to the others.
    let rt = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_all()
        .build()
        .unwrap();
    let core = h.core.clone();
    rt.block_on(async move {
        tokio::spawn(async move {
            let port = core.mcp.start(0).unwrap();
            core.mcp.stop();
            assert!(!core.mcp.status().running);
            // Closed: a start right after takes the same port again (the bind waits for what holds
            // it for a moment, another test's server sharing the range or an outgoing connection
            // given it as its own port).
            assert_eq!(core.mcp.start(port).unwrap(), port);
            core.mcp.stop();
        })
        .await
        .unwrap();
    });
    // A single-threaded runtime (the tests' own).
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let core = h.core.clone();
    rt.block_on(async move {
        core.mcp.start(0).unwrap();
        core.mcp.stop();
        assert!(!core.mcp.status().running);
    });
}

#[tokio::test]
async fn a_connection_that_sends_no_headers_in_time_is_cut_off_even_after_an_answer() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let h = harness("mcp-slow-headers");
    h.core.mcp.limits.lock().header_read = Duration::from_millis(300);
    let (port, token) = started(&h);
    let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    s.write_all(format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n").as_bytes())
        .await
        .unwrap();
    let mut out = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut out)).await;
    assert!(closed.is_ok(), "the connection is still open");
    // Answered (its body read whole), then kept open without a next request: closed the same.
    let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    let request = raw_post(
        "/mcp",
        &[
            format!("Host: 127.0.0.1:{port}"),
            format!("Authorization: {}", bearer(&token)),
        ],
    )
    .replace("Connection: close\r\n", "");
    s.write_all(request.as_bytes()).await.unwrap();
    let mut out = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(3), s.read_to_end(&mut out)).await;
    assert!(closed.is_ok(), "the idle connection is still open");
    assert_eq!(raw_status(&String::from_utf8_lossy(&out)), 200);
    h.core.mcp.stop();
}

#[tokio::test]
async fn connections_beyond_the_cap_wait_for_one_to_close() {
    let h = harness("mcp-connection-cap");
    h.core.mcp.limits.lock().connections = 3;
    let (port, token) = started(&h);
    let mut idle = Vec::new();
    for _ in 0..3 {
        idle.push(
            tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
                .await
                .unwrap(),
        );
    }
    tokio::time::sleep(Duration::from_millis(200)).await;
    let asked = tokio::spawn(async move {
        let auth = bearer(&token);
        post(port, &[("authorization", &auth)], INITIALIZE).await.0
    });
    tokio::time::sleep(Duration::from_millis(500)).await;
    assert!(!asked.is_finished(), "answered beyond the cap");
    drop(idle.pop());
    let status = tokio::time::timeout(Duration::from_secs(5), asked)
        .await
        .expect("still waiting once a connection closed")
        .unwrap();
    assert_eq!(status, 200);
    h.core.mcp.stop();
}

#[tokio::test]
async fn whether_the_server_is_wanted_is_read_one_lock_at_a_time() {
    let h = harness("mcp-wanted-locks");
    // Someone holds the projects: the question waits for them, the settings left free.
    let projects = h.core.projects.write();
    let core = h.core.clone();
    let asking = std::thread::spawn(move || core.mcp_wanted());
    std::thread::sleep(Duration::from_millis(200));
    let settings_free = h
        .core
        .settings
        .try_write_for(Duration::from_millis(500))
        .is_some();
    drop(projects);
    assert!(!asking.join().unwrap());
    assert!(
        settings_free,
        "the settings stayed read while the projects were awaited"
    );
}

#[tokio::test]
async fn the_external_token_renewed_replaces_the_old_one_everywhere() {
    let h = harness("mcp-token-renew");
    let (port, old) = started(&h);
    let new = h.core.mcp.renew_external_token().unwrap();
    assert_ne!(new, old);
    assert_eq!(h.core.mcp.external_token().unwrap(), new);
    let store = crate::integrations::secrets::memory_of(&h.core.data);
    assert_eq!(
        store.entry(crate::integrations::secrets::MCP_ENTRY),
        Some(new.clone())
    );
    assert!(!h.core.data.mcp_token_file().exists());
    // The old one is refused at once, the new one taken.
    let (status, _) = post(port, &[("authorization", &bearer(&old))], INITIALIZE).await;
    assert_eq!(status, 401);
    let (status, _) = post(port, &[("authorization", &bearer(&new))], INITIALIZE).await;
    assert_eq!(status, 200);
    h.core.mcp.stop();
    // The keychain out of reach: the new one waits in the file, which wins over the old entry
    // at the next start.
    store.refuse.store(true, Ordering::SeqCst);
    let newer = h.core.mcp.renew_external_token().unwrap();
    assert_ne!(newer, new);
    assert!(std::fs::read_to_string(h.core.data.mcp_token_file())
        .unwrap()
        .contains(&newer));
    store.refuse.store(false, Ordering::SeqCst);
    let app = mock_app();
    let (again, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    assert_eq!(again.mcp.external_token().unwrap(), newer);
}

#[tokio::test]
async fn two_first_needs_of_the_external_token_get_the_same_one() {
    let h = harness("mcp-token-race");
    let threads = 16;
    let barrier = Arc::new(std::sync::Barrier::new(threads));
    let asked: Vec<_> = (0..threads)
        .map(|_| {
            let (core, barrier) = (h.core.clone(), barrier.clone());
            std::thread::spawn(move || {
                barrier.wait();
                core.mcp.external_token().unwrap()
            })
        })
        .collect();
    let tokens: Vec<String> = asked.into_iter().map(|t| t.join().unwrap()).collect();
    let first = tokens[0].clone();
    assert!(tokens.iter().all(|t| *t == first), "{tokens:?}");
    let store = crate::integrations::secrets::memory_of(&h.core.data);
    assert_eq!(
        store.entry(crate::integrations::secrets::MCP_ENTRY),
        Some(first.clone())
    );
    assert_eq!(h.core.mcp.external_token().unwrap(), first);
}

#[tokio::test]
async fn the_status_is_told_at_once_while_the_server_waits_for_its_port() {
    // The window asks for it (on a thread of its own) while a start waits for a port that is held:
    // it must not wait with it.
    let h = harness("mcp-status-while-binding");
    let (holder, port) = held_port();
    let core = h.core.clone();
    let starting = std::thread::spawn(move || core.mcp.start(port));
    std::thread::sleep(Duration::from_millis(300));
    let asked = std::time::Instant::now();
    let status = h.core.mcp.status();
    let took = asked.elapsed();
    assert!(took < Duration::from_millis(500), "waited {took:?}");
    assert!(!status.running, "{status:?}");
    // The port is free in the end: the start takes it.
    drop(holder);
    assert_eq!(starting.join().unwrap().unwrap(), port);
    assert!(h.core.mcp.status().running);
    h.core.mcp.stop();
}

#[tokio::test]
async fn the_app_quitting_ends_the_wait_for_the_port() {
    let h = harness("mcp-quit-while-binding");
    let (_holder, port) = held_port();
    let core = h.core.clone();
    let started = std::time::Instant::now();
    let starting = std::thread::spawn(move || core.mcp.start(port));
    std::thread::sleep(Duration::from_millis(300));
    h.core.quitting.store(true, Ordering::Release);
    assert!(starting.join().unwrap().is_err());
    let took = started.elapsed();
    assert!(took < Duration::from_secs(2), "waited {took:?}");
    assert!(!h.core.mcp.status().running);
}

#[tokio::test]
async fn a_port_taken_at_the_start_gives_another_free_one_saved_and_told() {
    let h = harness("mcp-port-taken");
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let busy = taken.local_addr().unwrap().port();
    {
        let mut s = h.core.settings.write();
        s.mcp_enabled = true;
        s.mcp_port = busy;
    }
    h.core.sync_mcp();
    let status = h.core.mcp.status();
    assert!(status.running, "{status:?}");
    assert_ne!(status.port, busy);
    assert!(PORTS.contains(&status.port), "{status:?}");
    // Saved, in memory and on disk, for the next start (and the declaration in Claude).
    assert_eq!(h.core.settings.read().mcp_port, status.port);
    let saved: Settings =
        serde_json::from_slice(&std::fs::read(h.core.data.settings_file()).unwrap()).unwrap();
    assert_eq!(saved.mcp_port, status.port);
    // The window was told.
    let told: Vec<Value> = h
        .events
        .lock()
        .iter()
        .filter(|e| e["type"] == "mcpStatus")
        .cloned()
        .collect();
    assert_eq!(
        told.last().unwrap()["status"],
        json!({ "running": true, "port": status.port, "error": null })
    );
    let token = h.core.mcp.external_token().unwrap();
    let (code, _) = post(
        status.port,
        &[("authorization", &bearer(&token))],
        INITIALIZE,
    )
    .await;
    assert_eq!(code, 200);
    drop(taken);
    h.core.mcp.stop();
}

#[tokio::test]
async fn the_server_runs_while_claude_may_drive_escouade() {
    let h = harness("mcp-lifecycle");
    // The settings of before: off, no port yet.
    h.core.sync_mcp();
    assert_eq!(
        h.core.mcp.status(),
        McpStatus {
            running: false,
            port: 0,
            error: None
        }
    );
    let on = Settings {
        mcp_enabled: true,
        ..h.core.settings.read().clone()
    };
    h.core.save_settings(on.clone()).unwrap();
    let status = h.core.mcp.status();
    assert!(status.running);
    let port = status.port;
    assert_eq!(h.core.settings.read().mcp_port, port);
    // A save from the window, its copy older (no port): the port stays.
    h.core.save_settings(on.clone()).unwrap();
    assert_eq!(h.core.mcp.status(), status);
    assert_eq!(h.core.settings.read().mcp_port, port);
    let off = Settings {
        mcp_enabled: false,
        ..on
    };
    h.core.save_settings(off).unwrap();
    assert_eq!(
        h.core.mcp.status(),
        McpStatus {
            running: false,
            port,
            error: None
        }
    );
    // A project saved from the window starts nothing: the switch alone wants the server (a
    // project no longer lets its agents use Escouade on its own, ESC-91).
    let (p, _) = h.project(false).await;
    h.core.update_project(p.clone()).unwrap();
    assert!(!h.core.mcp_wanted());
    assert!(!h.core.mcp.status().running);
    // On again: on its port, whatever the projects; the last one closed leaves it running.
    let on = Settings {
        mcp_enabled: true,
        ..h.core.settings.read().clone()
    };
    h.core.save_settings(on).unwrap();
    assert!(h.core.mcp.status().running);
    assert_eq!(h.core.mcp.status().port, port);
    h.core.remove_project(&p.id, false).await.unwrap();
    assert!(h.core.mcp.status().running);
    h.core.mcp.stop();
}

#[tokio::test]
async fn settings_and_projects_saved_before_the_mcp_server_leave_it_off() {
    let s: Settings = serde_json::from_value(json!({ "sound": false })).unwrap();
    assert_eq!((s.mcp_enabled, s.mcp_port), (false, 0));
    let d = Settings::default();
    assert_eq!((d.mcp_enabled, d.mcp_port), (false, 0));
    let v = serde_json::to_value(Settings {
        mcp_enabled: true,
        mcp_port: 47123,
        ..Default::default()
    })
    .unwrap();
    assert_eq!(
        (&v["mcpEnabled"], &v["mcpPort"]),
        (&json!(true), &json!(47123))
    );
    // A project of 1.7 that let its agents use Escouade (« Les agents peuvent utiliser
    // Escouade », gone with ESC-91): read without a word, and saved without it.
    let p: Project = serde_json::from_value(json!({
        "id": "p1", "name": "demo", "path": "C:/demo", "color": "red", "agentsUseEscouade": true
    }))
    .unwrap();
    assert!(serde_json::to_value(&p)
        .unwrap()
        .get("agentsUseEscouade")
        .is_none());
    // A data folder of 1.6, its project in it, and one of 1.7 that let its agents use Escouade:
    // the core loads them with the server off (the switch of the app alone wants it now).
    let data = DataDir::new(test_dir("mcp-old-settings"));
    data.ensure().unwrap();
    std::fs::write(data.settings_file(), r#"{ "sound": false }"#).unwrap();
    std::fs::write(
        data.state_file(),
        r#"{ "projects": [
            { "id": "p1", "name": "demo", "path": "C:/demo", "color": "red" },
            { "id": "p2", "name": "site", "path": "C:/site", "color": "red", "agentsUseEscouade": true }
        ] }"#,
    )
    .unwrap();
    let app = mock_app();
    let (core, _rx) = Core::load(app.handle().clone(), data);
    assert_eq!(core.projects.read().len(), 2);
    assert!(!core.mcp_wanted());
    core.sync_mcp();
    assert_eq!(
        core.mcp.status(),
        McpStatus {
            running: false,
            port: 0,
            error: None
        }
    );
}

#[test]
fn the_activity_log_keeps_the_last_200_entries() {
    let log = activity::Activity::default();
    let entry = |i: usize| ActivityEntry {
        at: i as i64,
        caller: "Claude (hors Escouade)".into(),
        tool: "list_projects".into(),
        summary: String::new(),
        outcome: "ok",
        message: None,
    };
    for i in 0..KEPT + 5 {
        log.push(entry(i));
    }
    let kept = log.entries();
    assert_eq!(kept.len(), KEPT);
    assert_eq!((kept[0].at, kept[KEPT - 1].at), (5, (KEPT + 4) as i64));
    assert_eq!(KEPT, 200);
}

#[tokio::test]
async fn an_entry_names_its_caller_and_keeps_its_texts_short_on_one_line() {
    let h = harness("mcp-record");
    activity::record(
        &h.core,
        Some(&Caller::Agent("gone".into())),
        "get_ticket",
        &format!("ticket: {}\nnext", "x".repeat(400)),
        Outcome::Error("introuvable".into()),
    );
    let e = h.core.mcp.activity.entries().pop().unwrap();
    // An agent that is gone: its id.
    assert_eq!(e.caller, "gone");
    assert_eq!(
        (e.outcome, e.message.as_deref()),
        ("error", Some("introuvable"))
    );
    assert!(!e.summary.contains('\n'));
    assert_eq!(e.summary.chars().count(), 300);
    assert!(e.summary.ends_with('…'));
    let told = h.events.lock().last().cloned().unwrap();
    assert_eq!(told["type"], "mcpActivity");
    assert_eq!(told["entry"]["tool"], "get_ticket");
    assert_eq!(told["entry"]["outcome"], "error");
}

#[tokio::test]
async fn an_entry_that_says_what_a_call_changed_keeps_a_message_far_longer_than_a_line_of_text() {
    let h = harness("mcp-record-changed");
    // Thirteen settings with their values before and after outgrow the 300 characters of a line.
    let changes = (0..13)
        .map(|i| format!("setting{i}: valeur avant → valeur après"))
        .collect::<Vec<_>>()
        .join(" · ");
    assert!(changes.chars().count() > 300 && changes.chars().count() < 1500);
    activity::record(
        &h.core,
        Some(&Caller::External),
        "set_board",
        "project: demo",
        Outcome::Changed(changes.clone()),
    );
    let e = h.core.mcp.activity.entries().pop().unwrap();
    assert_eq!((e.outcome, e.message.as_deref()), ("ok", Some(&*changes)));
    let told = h.events.lock().last().cloned().unwrap();
    assert_eq!(told["entry"]["outcome"], "ok");
    assert_eq!(told["entry"]["message"], changes.as_str());

    // Still one line, and a bound of its own: cut at 1 500 characters with « … ».
    let long = format!("a: 1 → 2\n{}", "x".repeat(2_000));
    activity::record(
        &h.core,
        Some(&Caller::External),
        "set_board",
        "project: demo",
        Outcome::Changed(long),
    );
    let e = h.core.mcp.activity.entries().pop().unwrap();
    let message = e.message.unwrap();
    assert!(!message.contains('\n'));
    assert_eq!(message.chars().count(), 1_500);
    assert!(message.starts_with("a: 1 → 2 xxx") && message.ends_with('…'));
    // What a refusal or a failure says stays a line of 300.
    activity::record(
        &h.core,
        Some(&Caller::External),
        "set_board",
        "project: demo",
        Outcome::Refused("y".repeat(400)),
    );
    let e = h.core.mcp.activity.entries().pop().unwrap();
    assert_eq!(e.message.unwrap().chars().count(), 300);
}

#[test]
fn a_token_is_32_random_bytes_in_base64url() {
    let a = new_token();
    let b = new_token();
    assert_eq!(a.len(), 43, "{a}");
    assert!(a
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    assert_ne!(a, b);
    // Every bit random: none fixed, as a UUID's version and variant bits would be.
    let tokens: Vec<Vec<u8>> = (0..64)
        .map(|_| {
            base64::engine::general_purpose::URL_SAFE_NO_PAD
                .decode(new_token())
                .unwrap()
        })
        .collect();
    assert!(tokens.iter().all(|t| t.len() == 32));
    for at in [6, 22] {
        assert!(tokens.iter().any(|t| t[at] >> 4 != 4), "byte {at}");
    }
    for at in [8, 24] {
        assert!(tokens.iter().any(|t| t[at] >> 6 != 0b10), "byte {at}");
    }
}

#[tokio::test]
async fn the_external_token_is_kept_in_the_keychain_and_the_same_after_a_restart() {
    let h = harness("mcp-token-kept");
    let (_, token) = started(&h);
    h.core.mcp.stop();
    let store = crate::integrations::secrets::memory_of(&h.core.data);
    assert_eq!(
        store.entry(crate::integrations::secrets::MCP_ENTRY),
        Some(token.clone())
    );
    // Another core on the same data folder (the app started again): the same token.
    let app = mock_app();
    let (again, _rx) = Core::load(app.handle().clone(), h.core.data.clone());
    assert_eq!(again.mcp.external_token().unwrap(), token);
}

/// A `tools/call` of `name` with a `padding` of that many characters in its arguments.
fn call_of(name: &str, padding: usize) -> String {
    json!({
        "jsonrpc": "2.0", "id": 1, "method": "tools/call",
        "params": { "name": name, "arguments": { "padding": "x".repeat(padding) } }
    })
    .to_string()
}

#[tokio::test]
async fn a_call_of_an_unknown_tool_is_refused_before_rmcp_keeps_its_name() {
    // RUSTSEC-2026-0461: rmcp kept the name of each tool called, refused or not. The long
    // unknown names of the audit's test (B-05) are refused at the gate, and logged shortened.
    let h = harness("mcp-unknown-tool");
    let (port, token) = started(&h);
    let auth = bearer(&token);
    let headers = [
        ("authorization", auth.as_str()),
        ("mcp-protocol-version", "2026-07-28"),
    ];
    for n in 0..5 {
        let (status, text) = post(
            port,
            &headers,
            &call_of(&format!("audit-{n}-{}", "x".repeat(256 * 1024)), 0),
        )
        .await;
        assert_eq!(status, 400, "{text}");
        assert_eq!(
            refusal(&text, json!(1), INVALID_PARAMS),
            "Requête refusée : outil inconnu"
        );
    }
    // In a batch, or with a name that is no string, it is refused all the same.
    let batch = format!(
        "[{},{}]",
        call_of("list_projects", 0),
        call_of("not_a_tool", 0)
    );
    assert_eq!(post(port, &headers, &batch).await.0, 400);
    let nameless = r#"{"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":42}}"#;
    assert_eq!(post(port, &headers, nameless).await.0, 400);
    let refused = refusals(&h);
    assert_eq!(refused.len(), 7, "{refused:?}");
    assert!(refused
        .iter()
        .all(|e| e.message.as_deref().unwrap().len() < 400));
    // A tool the server has still answers.
    let plain = [("authorization", auth.as_str())];
    let (status, text) = post(port, &plain, &call_of("list_projects", 0)).await;
    assert_eq!(status, 200, "{text}");
    // Without a token, the body is not even read: 401 as ever.
    let (status, _) = post(port, &[], &call_of("not_a_tool", 0)).await;
    assert_eq!(status, 401);
    h.core.mcp.stop();
}

#[tokio::test]
async fn a_request_without_image_or_file_is_capped_far_below_the_one_of_a_ticket_with_images() {
    let h = harness("mcp-body-cap");
    let (port, token) = started(&h);
    let auth = bearer(&token);
    let headers = [("authorization", auth.as_str())];
    // Under the cap: a message of 32,000 characters, thrice over, goes through to the tool.
    let (status, text) = post(port, &headers, &call_of("list_projects", 100_000)).await;
    assert_eq!(status, 200, "{text}");
    // Over it: refused, whatever the tool (and whatever the method).
    let over = MAX_TEXT_BODY + 1;
    refused_for_size(
        port,
        &headers,
        &call_of("list_projects", over),
        Some("Requête refusée : trop volumineuse"),
    )
    .await;
    let junk = "x".repeat(over);
    refused_for_size(port, &headers, &junk, None).await;
    // The tools that take attachments keep the 32 MiB: it passes the gate (rmcp answers).
    for tool in ["create_ticket", "update_ticket"] {
        let (status, text) = post(port, &headers, &call_of(tool, over)).await;
        assert_ne!(status, 413, "{tool}: {text}");
        assert_ne!(status, 400, "{tool}: {text}");
    }
    // Beyond 32 MiB nothing passes, declared or not.
    refused_for_size(port, &headers, &call_of("create_ticket", MAX_BODY), None).await;
    h.core.mcp.stop();
}

/// ESC-619: whatever the guard that refuses it, a request is answered a JSON-RPC error its client
/// reads (`application/json`, `jsonrpc`, `id`, `error.code`, `error.message`), never a bare text,
/// with the HTTP status of the guard: an agent whose process stopped (its token forgotten) reads
/// why, as the JSON it awaits.
#[tokio::test]
async fn a_request_refused_at_the_gate_is_answered_a_well_formed_json_rpc_error() {
    let h = harness("mcp-refusal-json-rpc");
    let (port, token) = started(&h);
    let auth = bearer(&token);
    let answer = |status: u16, resp: &reqwest::Response| {
        assert_eq!(resp.status().as_u16(), status);
        assert_eq!(
            resp.headers()["content-type"].to_str().unwrap(),
            "application/json"
        );
    };
    let send = |headers: Vec<(&'static str, String)>, body: String| {
        let mut req = http()
            .post(url(port))
            .header("content-type", "application/json")
            .header("accept", "application/json, text/event-stream");
        for (name, value) in headers {
            req = req.header(name, value);
        }
        req.body(body).send()
    };
    // No token, or one the server no longer knows (an agent's whose process stopped): 401, the
    // id unread (`null`), `WWW-Authenticate` as ever.
    for headers in [
        vec![],
        vec![("authorization", bearer("jeton-d-un-process-arrete"))],
    ] {
        let resp = send(headers, INITIALIZE.to_string()).await.unwrap();
        answer(401, &resp);
        assert_eq!(resp.headers()["www-authenticate"], "Bearer");
        let text = resp.text().await.unwrap();
        let message = refusal(&text, Value::Null, REFUSED);
        assert!(message.starts_with("Requête refusée : "), "{message}");
    }
    // A web page's Origin: 403.
    let resp = send(
        vec![
            ("origin", "http://localhost".into()),
            ("authorization", auth.clone()),
        ],
        INITIALIZE.to_string(),
    )
    .await
    .unwrap();
    answer(403, &resp);
    assert_eq!(
        refusal(&resp.text().await.unwrap(), Value::Null, REFUSED),
        "Requête refusée : en-tête Origin d’une page web (http://localhost)"
    );
    // Another path: 404.
    let resp = http()
        .post(format!("http://127.0.0.1:{port}/other"))
        .header("authorization", &auth)
        .send()
        .await
        .unwrap();
    answer(404, &resp);
    assert_eq!(
        refusal(&resp.text().await.unwrap(), Value::Null, REFUSED),
        "Requête refusée : chemin inconnu (/other)"
    );
    // A tool the server does not have: 400, the request's own id answered (a number, or a string),
    // a long one or one that is no id answered `null`.
    for (id, answered) in [
        (json!(7), json!(7)),
        (json!("appel-7"), json!("appel-7")),
        (json!("x".repeat(129)), Value::Null),
        (json!({"pas": "un id"}), Value::Null),
    ] {
        let body = json!({
            "jsonrpc": "2.0", "id": id, "method": "tools/call",
            "params": { "name": "not_a_tool", "arguments": {} }
        });
        let resp = send(vec![("authorization", auth.clone())], body.to_string())
            .await
            .unwrap();
        answer(400, &resp);
        assert_eq!(
            refusal(&resp.text().await.unwrap(), answered, INVALID_PARAMS),
            "Requête refusée : outil inconnu"
        );
    }
    // Every one logged, as before.
    assert_eq!(refusals(&h).len(), 8);
    h.core.mcp.stop();
}

/// SEC-17 of the 2.2.0 audit: by default, a connection that sends no headers is closed after 2 seconds (a local client
/// sends its request at once), not 10: muted connections hold the server back no longer than that.
#[tokio::test]
async fn by_default_a_connection_without_headers_is_cut_off_after_two_seconds() {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    assert_eq!(
        super::http::Limits::default().header_read,
        Duration::from_secs(2)
    );
    let h = harness("mcp-default-headers");
    let (port, _) = started(&h);
    let mut s = tokio::net::TcpStream::connect((Ipv4Addr::LOCALHOST, port))
        .await
        .unwrap();
    s.write_all(format!("POST /mcp HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n").as_bytes())
        .await
        .unwrap();
    let start = std::time::Instant::now();
    let mut out = Vec::new();
    let closed = tokio::time::timeout(Duration::from_secs(4), s.read_to_end(&mut out)).await;
    assert!(closed.is_ok(), "still open after {:?}", start.elapsed());
    h.core.mcp.stop();
}
