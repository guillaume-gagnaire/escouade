//! The remote API of the core (ESC-478, `docs/REMOTE.md`, « La fondation commune »): the single list of the commands,
//! then a WebSocket client of test against the core without a window (`Headless`) and the fake `claude`.

use crate::core_tests::repo;
use crate::headless::Headless;
use crate::headless_tests::{data, wait};
use crate::remoteapi::proto::{self, Frame, ToClient, ToServer};
use crate::remoteapi::server::{RemoteApi, Via};
use crate::remoteapi::{self, codes, list, Class};
use futures_util::{SinkExt, StreamExt};
use serde_json::{json, Value};
use std::collections::BTreeSet;
use std::net::{IpAddr, SocketAddr};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;
use tokio_tungstenite::tungstenite::client::IntoClientRequest;
use tokio_tungstenite::tungstenite::Message;

type Ws = tokio_tungstenite::WebSocketStream<tokio::net::TcpStream>;

/// The version this client says it is: the app's, as the server's.
const VERSION: &str = env!("CARGO_PKG_VERSION");

/// A core without a window on a data folder of its own (the fake `claude`), its remote API served on a free port of
/// 127.0.0.1, and the token of a device « Téléphone ».
pub(crate) async fn served(name: &str) -> (PathBuf, Headless, Arc<RemoteApi>, String) {
    let (dir, data) = data(name);
    let h = Headless::start(data).unwrap();
    let api = h.serve_remote(0).await.unwrap();
    let (_, token) = api.devices().add("Téléphone").unwrap();
    (dir, h, api, token)
}

/// The WebSocket opened on `addr` (its path, its `Host` and its `Origin` as given), before any message.
async fn open(
    addr: SocketAddr,
    path: &str,
    host: Option<&str>,
    origin: Option<&str>,
) -> Result<Ws, String> {
    let mut req = format!("ws://{addr}{path}").into_client_request().unwrap();
    if let Some(h) = host {
        req.headers_mut().insert("host", h.parse().unwrap());
    }
    if let Some(o) = origin {
        req.headers_mut().insert("origin", o.parse().unwrap());
    }
    let tcp = tokio::net::TcpStream::connect(addr).await.unwrap();
    tokio_tungstenite::client_async(req, tcp)
        .await
        .map(|(ws, _)| ws)
        .map_err(|e| match e {
            tokio_tungstenite::tungstenite::Error::Http(resp) => {
                format!("HTTP {}", resp.status().as_u16())
            }
            other => other.to_string(),
        })
}

/// A client of the remote API, as the tests drive it.
pub(crate) struct Client {
    ws: Ws,
    next: u64,
    /// What came and was not taken yet.
    seen: Vec<Message>,
}

impl Client {
    /// Connected to `api` with `token`, saying `version` and no protocol (a client of before them): the server's
    /// first answer.
    async fn hello(api: &RemoteApi, version: &str, token: &str) -> (Self, ToClient) {
        Self::hello_speaking(api, version, token, None).await
    }

    /// The same, saying the protocols `spoken` (its own, the oldest of a server it speaks to; ESC-834).
    async fn hello_speaking(
        api: &RemoteApi,
        version: &str,
        token: &str,
        spoken: Option<(u32, u32)>,
    ) -> (Self, ToClient) {
        let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
        let mut c = Client {
            ws,
            next: 1,
            seen: Vec::new(),
        };
        c.send(&ToServer::Hello {
            version: version.into(),
            token: token.into(),
            session: None,
            protocol: spoken.map(|(p, _)| p),
            min_protocol: spoken.map(|(_, min)| min),
        })
        .await;
        let first = c.recv().await.expect("an answer to the handshake");
        (c, parse(&first).expect("a message of the protocol"))
    }

    /// Connected, its handshake passed.
    pub(crate) async fn connect(api: &RemoteApi, token: &str) -> Self {
        let (c, welcome) = Self::hello(api, VERSION, token).await;
        assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
        c
    }

    async fn send(&mut self, message: &ToServer) {
        self.ws
            .send(Message::text(serde_json::to_string(message).unwrap()))
            .await
            .unwrap();
    }

    /// The next message, 60 s at most; None once the connection is closed.
    async fn recv(&mut self) -> Option<Message> {
        match tokio::time::timeout(Duration::from_secs(60), self.ws.next()).await {
            Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => None,
            Ok(Some(Ok(m))) => Some(m),
            Err(_) => panic!("nothing came in 60 s"),
        }
    }

    /// Whether the server closed the connection (what came before it skipped).
    async fn closed(&mut self) -> bool {
        loop {
            match tokio::time::timeout(Duration::from_secs(30), self.ws.next()).await {
                Ok(Some(Ok(Message::Close(_)))) | Ok(None) | Ok(Some(Err(_))) => return true,
                Ok(Some(Ok(_))) => continue,
                Err(_) => return false,
            }
        }
    }

    /// The command `cmd` called with `args`: its answer (the messages that came meanwhile kept).
    pub(crate) async fn call(&mut self, cmd: &str, args: Value) -> ToClient {
        let id = self.next;
        self.next += 1;
        let Value::Object(args) = args else {
            panic!("args are an object")
        };
        self.send(&ToServer::Call {
            id,
            cmd: cmd.into(),
            args,
            body: None,
            headers: Default::default(),
        })
        .await;
        loop {
            let m = self
                .recv()
                .await
                .unwrap_or_else(|| panic!("closed before the answer to {cmd}"));
            if let Some(reply @ ToClient::Reply { id: got, .. }) = parse(&m) {
                if got == id {
                    return reply;
                }
            }
            self.seen.push(m);
        }
    }

    /// Its value, the call gone well.
    async fn ok(&mut self, cmd: &str, args: Value) -> Value {
        match self.call(cmd, args).await {
            ToClient::Reply {
                ok, error: None, ..
            } => ok.unwrap_or(Value::Null),
            other => panic!("{cmd}: {other:?}"),
        }
    }

    /// The first message, kept or to come, that `pred` takes.
    async fn until(&mut self, what: &str, pred: impl Fn(&Message) -> bool) -> Message {
        if let Some(i) = self.seen.iter().position(&pred) {
            return self.seen.remove(i);
        }
        let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
        loop {
            let left = deadline.saturating_duration_since(tokio::time::Instant::now());
            match tokio::time::timeout(left, self.ws.next()).await {
                Ok(Some(Ok(m))) if pred(&m) => return m,
                Ok(Some(Ok(m))) => self.seen.push(m),
                Ok(other) => panic!("closed waiting for {what}: {other:?}"),
                Err(_) => panic!("timed out waiting for {what}"),
            }
        }
    }
}

fn parse(m: &Message) -> Option<ToClient> {
    match m {
        Message::Text(t) => serde_json::from_str(t).ok(),
        _ => None,
    }
}

/// The data of a message of the channel `channel`, in JSON.
fn channel_data(m: &Message, channel: u32) -> Option<Value> {
    match parse(m)? {
        ToClient::Channel { channel: c, data } if c == channel => Some(data),
        _ => None,
    }
}

/// The bytes of a binary message of the channel `channel` (a terminal's output, numbered or not).
fn channel_bytes(m: &Message, channel: u32) -> Option<Vec<u8>> {
    match m {
        Message::Binary(b) => match proto::read_frame(b)? {
            (Frame::Channel, id, bytes) if id == u64::from(channel) => Some(bytes.to_vec()),
            (Frame::Term, id, rest) if id == u64::from(channel) => {
                proto::read_term(rest).map(|(_, bytes)| bytes.to_vec())
            }
            _ => None,
        },
        _ => None,
    }
}

/// A project of a new repository, made through the API.
async fn project(c: &mut Client, dir: &Path) -> Value {
    let r = repo(dir);
    c.ok(
        "create_project",
        json!({
            "path": r.to_string_lossy(),
            "name": "demo",
            "color": "oklch(0.72 0.12 48)",
            "worktreePerAgent": false,
        }),
    )
    .await
}

pub(crate) fn code_of(reply: &ToClient) -> Option<&str> {
    match reply {
        ToClient::Reply { code, .. } => code.as_deref(),
        ToClient::Refused { code, .. } => Some(code),
        _ => None,
    }
}

/// The functions of `src` written as commands (`#[tauri::command]`, `#[escouade_command::command]`), by name.
fn commands_written() -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut stack = vec![Path::new(env!("CARGO_MANIFEST_DIR")).join("src")];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            // The tests' own commands (`windowthread_tests`) are not the app's, nor a probe's (`agentpage_probe`'s
            // `probe_touch`, served by the probe's own app, an example: ESC-701).
            let name = path.file_name().unwrap_or_default().to_string_lossy();
            if path.extension().is_none_or(|e| e != "rs")
                || name.ends_with("tests.rs")
                || name.ends_with("_probe.rs")
            {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let mut lines = text.lines();
            while let Some(line) = lines.next() {
                let line = line.trim();
                if !(line.starts_with("#[tauri::command")
                    || line.starts_with("#[escouade_command::command"))
                {
                    continue;
                }
                // Its function, past its other attributes and its comments.
                for next in lines.by_ref() {
                    let next = next.trim();
                    if let Some(i) = next.find("fn ") {
                        if next.starts_with("pub")
                            || next.starts_with("fn")
                            || next.starts_with("async")
                        {
                            let name: String = next[i + 3..]
                                .chars()
                                .take_while(|c| c.is_alphanumeric() || *c == '_')
                                .collect();
                            found.insert(name);
                            break;
                        }
                    }
                }
            }
        }
    }
    found
}

#[test]
fn the_ipc_and_the_remote_api_serve_the_same_commands_each_written_once() {
    let ipc: BTreeSet<String> = list::IPC.iter().map(|s| s.to_string()).collect();
    let api: BTreeSet<String> = list::COMMANDS.iter().map(|c| c.name.to_string()).collect();
    assert_eq!(
        ipc.len(),
        list::IPC.len(),
        "a command twice in the IPC's list"
    );
    assert_eq!(
        api.len(),
        list::COMMANDS.len(),
        "a command twice in the API's table"
    );
    let missing_from_api: Vec<_> = ipc.difference(&api).collect();
    let missing_from_ipc: Vec<_> = api.difference(&ipc).collect();
    assert!(
        missing_from_api.is_empty(),
        "served by the IPC, not by the remote API: {missing_from_api:?}"
    );
    assert!(
        missing_from_ipc.is_empty(),
        "served by the remote API, not by the IPC: {missing_from_ipc:?}"
    );
    // And every command written in the crate is in the list (else neither serves it).
    let written = commands_written();
    let unlisted: Vec<_> = written.difference(&ipc).collect();
    let unwritten: Vec<_> = ipc.difference(&written).collect();
    assert!(
        unlisted.is_empty(),
        "written but in no class of remoteapi/list.rs: {unlisted:?}"
    );
    assert!(
        unwritten.is_empty(),
        "in the list but written nowhere: {unwritten:?}"
    );
    assert!(written.len() > 300, "{}", written.len());
}

#[test]
fn each_command_has_its_class_as_docs_remote_says() {
    let class = |name: &str| remoteapi::find(name).map(|c| c.class);
    assert_eq!(class("create_agent"), Some(Class::Served));
    assert_eq!(class("term_spawn"), Some(Class::Served));
    assert_eq!(class("subscribe"), Some(Class::Served));
    // The window, the dialogs, the microphone, the global shortcut, the updater: the desktop's.
    for desk in [
        "open_url",
        "save_image",
        "voice_start",
        "overseer_shortcut_set",
        "update_check",
        "quit_app",
    ] {
        assert_eq!(class(desk), Some(Class::Desk), "{desk}");
    }
    assert_eq!(class("create_project"), Some(Class::Moves { served: true }));
    assert_eq!(
        class("clipboard_image"),
        Some(Class::Moves { served: false })
    );
    assert_eq!(class("attach_chunk"), Some(Class::Moves { served: true }));
    assert_eq!(class("fs_write_bytes"), Some(Class::Served));
    assert_eq!(class("no_such_command"), None);
    // `docs/REMOTE.md` lists them all, in the same classes.
    let doc =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/REMOTE.md"))
            .unwrap();
    let errors = classes_as_docs_says(&doc);
    assert!(errors.is_empty(), "docs/REMOTE.md: {errors:#?}");
}

/// The title of a class's part in `docs/REMOTE.md`, « Le classement des commandes ».
fn class_title(class: Class) -> &'static str {
    match class {
        Class::Served => "Servies telles quelles",
        Class::Desk => "Du poste seulement",
        Class::Moves { served: true } => "Changent de machine, servies",
        Class::Moves { served: false } => "Changent de machine, refusées",
    }
}

/// What « Le classement des commandes » of `doc` says amiss of `list.rs`: one part per class (`#### <its title>`), one
/// bullet per command (`` - `name` ``, then « · téléphone » when a phone may call it, ESC-570, maybe with why), in
/// alphabetical order, so that two tickets that each add a command touch two lines. A command missing, one too many,
/// in the wrong class, of another scope or out of its place: each said.
fn classes_as_docs_says(doc: &str) -> Vec<String> {
    let mut errors = Vec::new();
    let Some(start) = doc.find("### Le classement des commandes") else {
        return vec!["no section « Le classement des commandes »".into()];
    };
    let section = &doc[start..];
    let end = ["\n## ", "\n### "]
        .iter()
        .filter_map(|h| section[4..].find(h))
        .min()
        .map_or(section.len(), |i| i + 4);
    let mut phone_marked: Vec<&str> = Vec::new();
    let parts: Vec<(&str, Vec<&str>)> = section[..end]
        .split("\n#### ")
        .skip(1)
        .map(|p| {
            let (title, body) = p.split_once('\n').unwrap_or((p, ""));
            let names = body
                .lines()
                .filter_map(|l| l.strip_prefix("- `"))
                .filter_map(|l| {
                    let (name, rest) = l.split_once('`')?;
                    if rest.trim_start().starts_with("· téléphone") {
                        phone_marked.push(name);
                    }
                    Some(name)
                })
                .collect();
            (title.trim(), names)
        })
        .collect();
    for c in list::COMMANDS {
        let marked = phone_marked.contains(&c.name);
        if marked != (c.scope == remoteapi::Scope::Phone) {
            errors.push(format!(
                "`{}`: of the scope {} in remoteapi/list.rs, {} « · téléphone » here",
                c.name,
                c.scope.as_str(),
                if marked { "with" } else { "without" }
            ));
        }
    }
    let titles: Vec<&str> = parts.iter().map(|(t, _)| *t).collect();
    let wanted = [
        class_title(Class::Served),
        class_title(Class::Desk),
        class_title(Class::Moves { served: true }),
        class_title(Class::Moves { served: false }),
    ];
    if titles != wanted {
        errors.push(format!("the parts are {titles:?}, not {wanted:?}"));
    }
    for (part, names) in &parts {
        for pair in names.windows(2) {
            if pair[0] >= pair[1] {
                errors.push(format!(
                    "« {part} »: `{}` before `{}`: not in alphabetical order, or twice",
                    pair[0], pair[1]
                ));
            }
        }
        for name in names {
            match remoteapi::find(name) {
                None => errors.push(format!(
                    "« {part} »: `{name}` is no command of remoteapi/list.rs"
                )),
                Some(c) if class_title(c.class) != *part => errors.push(format!(
                    "`{name}`: in « {part} », of « {} » in remoteapi/list.rs",
                    class_title(c.class)
                )),
                Some(_) => {}
            }
        }
    }
    for c in list::COMMANDS {
        if !parts.iter().any(|(_, names)| names.contains(&c.name)) {
            errors.push(format!(
                "`{}`: missing from « {} »",
                c.name,
                class_title(c.class)
            ));
        }
    }
    errors
}

/// The check of « Le classement des commandes » fails on each way it can be wrong.
#[test]
fn the_classes_of_docs_remote_fail_when_a_command_is_missing_extra_misplaced_or_out_of_order() {
    let doc =
        std::fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("../docs/REMOTE.md"))
            .unwrap();
    assert!(classes_as_docs_says(&doc).is_empty());
    let says = |doc: String, what: &str| {
        let errors = classes_as_docs_says(&doc);
        assert!(
            errors.iter().any(|e| e.contains(what)),
            "wanted « {what} » in {errors:#?}"
        );
    };
    // Missing.
    says(
        doc.replace("- `create_agent`\n", ""),
        "`create_agent`: missing",
    );
    // One too many.
    says(
        doc.replace(
            "- `create_agent`\n",
            "- `create_agent`\n- `create_agentz`\n",
        ),
        "`create_agentz` is no command",
    );
    // In the wrong class: a command of the desk among the served ones.
    let misplaced = doc.replace("- `data_dir`\n", "- `data_dir`\n- `deep_links_take`\n");
    says(
        misplaced,
        "`deep_links_take`: in « Servies telles quelles »",
    );
    // Of another scope (ESC-570): a computer's command said a phone's, a phone's said a computer's.
    says(
        doc.replace("- `term_spawn`\n", "- `term_spawn` · téléphone\n"),
        "`term_spawn`: of the scope computer",
    );
    says(
        doc.replace("- `inbox_answer` · téléphone", "- `inbox_answer`"),
        "`inbox_answer`: of the scope phone",
    );
    // Out of its place.
    says(
        doc.replace("- `create_agent`\n", "")
            .replace("- `data_dir`\n", "- `data_dir`\n- `create_agent`\n"),
        "before `create_agent`",
    );
}

// ---------- the WebSocket, against the core without a window ----------

#[tokio::test(flavor = "multi_thread")]
async fn the_handshake_passes_with_a_device_token_and_the_server_s_version_and_a_command_answers() {
    let (dir, h, api, token) = served("remote-handshake").await;
    let (mut c, welcome) = Client::hello(&api, VERSION, &token).await;
    let ToClient::Welcome { session, desk, .. } = &welcome else {
        panic!("{welcome:?}")
    };
    assert_eq!(session.len(), 32, "{session}");
    // The desktop's commands, for a client that has a desktop to do them.
    assert!(desk.iter().any(|c| c == "open_url") && !desk.iter().any(|c| c == "term_spawn"));
    assert_eq!(
        welcome,
        ToClient::Welcome {
            version: VERSION.into(),
            client: "c1".into(),
            device: "Téléphone".into(),
            session: session.clone(),
            resumed: false,
            desk: desk.clone(),
            // A core whose host keeps no file of secrets (the tests' memory store): the keychain's, as the desktop.
            secrets_in_file: false,
            // The machine it runs on (ESC-537).
            machine: Some(crate::remoteapi::this_machine()),
            // A new session: nothing missed.
            missed: None,
            // Its protocols (ESC-834), and what it serves this device: a computer's, every command served.
            protocol: proto::PROTOCOL,
            min_protocol: proto::MIN_CLIENT_PROTOCOL,
            served: Some(crate::remoteapi::server::served_to(
                remoteapi::Scope::Computer
            )),
        }
    );
    let ToClient::Welcome {
        served: Some(served),
        ..
    } = &welcome
    else {
        unreachable!()
    };
    assert!(
        served.iter().any(|c| c == "closed_projects") && served.iter().any(|c| c == "term_spawn")
    );
    // Neither the desktop's nor those not served yet: they are refused at a distance.
    assert!(!served.iter().any(|c| desk.contains(c)));
    assert_eq!(api.clients(), 1);
    // A command and its answer, as the IPC gives it.
    let p = project(&mut c, &dir).await;
    assert_eq!(p["name"], "demo");
    assert!(h.core.projects.read().iter().any(|x| x.id == p["id"]));
    let closed = c.ok("closed_projects", json!({})).await;
    assert!(closed.is_array(), "{closed}");
    // The device was seen.
    assert!(api.devices().list()[0].last_seen.is_some());
    h.stop();
}

/// A client of before the protocols (ESC-834: the phone's apps already installed, which say none) keeps the rule of
/// before them, and nothing more open: its version exactly the server's, else refused, the client to update, whichever
/// version it says; the server never looks for an update for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_without_a_protocol_keeps_the_rule_of_the_same_version_exactly() {
    let (_dir, h, api, token) = served("remote-version").await;
    let newer = format!("{VERSION}.1");
    for other in ["999.0.0", "0.0.1", "2.3.0-beta.11", newer.as_str()] {
        let (mut c, refused) = Client::hello(&api, other, &token).await;
        match &refused {
            ToClient::Refused {
                code,
                error,
                server_version,
                update,
                server_update,
                protocol,
                ..
            } => {
                assert_eq!(code, codes::VERSION, "{other}");
                assert_eq!(server_version.as_deref(), Some(VERSION));
                // « Mettre à jour le client », never the server: it says no protocol to be newer by.
                assert_eq!(update.as_deref(), Some(proto::UPDATE_CLIENT), "{other}");
                assert_eq!(server_update, &None, "{other}");
                assert_eq!(*protocol, Some(proto::PROTOCOL));
                assert!(error.contains(VERSION) && error.contains(other), "{error}");
            }
            other => panic!("{other:?}"),
        }
        assert!(c.closed().await);
    }
    // At the server's version exactly: taken, as before.
    let (_c, welcome) = Client::hello(&api, VERSION, &token).await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    h.stop();
}

/// The fault of ESC-834: a phone's app built at another version of Escouade, of the same protocol, is taken (the rule
/// of before refused it: « Le serveur est en 2.3.0-beta.13, ce client en 2.3.0-beta.11 »).
#[tokio::test(flavor = "multi_thread")]
async fn a_client_of_the_same_protocol_and_another_version_is_taken_and_told_what_is_served() {
    let (_dir, h, api, _) = served("remote-protocol").await;
    let (_, phone) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    for other in ["2.3.0-beta.11", "999.0.0", "0.0.1"] {
        let (mut c, welcome) = Client::hello_speaking(
            &api,
            other,
            &phone,
            Some((proto::PROTOCOL, proto::MIN_SERVER_PROTOCOL)),
        )
        .await;
        let ToClient::Welcome {
            version,
            protocol,
            min_protocol,
            served: Some(served),
            ..
        } = &welcome
        else {
            panic!("{other}: {welcome:?}")
        };
        assert_eq!(version, VERSION);
        assert_eq!(
            (*protocol, *min_protocol),
            (proto::PROTOCOL, proto::MIN_CLIENT_PROTOCOL)
        );
        // What a phone may call alone: the client hides the rest.
        assert_eq!(
            served,
            &crate::remoteapi::server::served_to(remoteapi::Scope::Phone)
        );
        assert!(served.iter().any(|c| c == "inbox_list"));
        assert!(!served.iter().any(|c| c == "term_spawn"), "{served:?}");
        // And it is served.
        let glance = c.ok("space_glance", json!({})).await;
        assert!(glance.is_object(), "{glance}");
    }
    h.stop();
}

/// A protocol out of the server's range (ESC-834) is refused at the handshake, before any command, with the side to
/// update: its own too old, the client; the oldest server it speaks to newer than this one, the server, which then looks
/// for its update (ESC-702) and says how (ESC-515). A token that is none is refused for its token first, whatever it
/// says of its protocol.
#[tokio::test(flavor = "multi_thread")]
async fn a_protocol_out_of_range_is_refused_before_any_command_with_the_side_to_update() {
    let (_dir, h, api, token) = served("remote-protocol-range").await;
    let older = proto::MIN_CLIENT_PROTOCOL - 1;
    let newer = proto::PROTOCOL + 1;
    for (spoken, side) in [
        ((older, older), proto::UPDATE_CLIENT),
        ((newer, newer), proto::UPDATE_SERVER),
    ] {
        let (mut c, refused) = Client::hello_speaking(&api, "9.9.9", &token, Some(spoken)).await;
        let ToClient::Refused {
            code,
            update,
            server_update,
            server_version,
            ..
        } = &refused
        else {
            panic!("{spoken:?}: {refused:?}")
        };
        assert_eq!(code, codes::VERSION);
        assert_eq!(update.as_deref(), Some(side), "{spoken:?}");
        assert_eq!(server_version.as_deref(), Some(VERSION));
        assert_eq!(
            server_update.is_some(),
            side == proto::UPDATE_SERVER,
            "{refused:?}"
        );
        // A call sent at once is never answered: the connection closes.
        c.send(&ToServer::Call {
            id: 1,
            cmd: "closed_projects".into(),
            args: Default::default(),
            body: None,
            headers: Default::default(),
        })
        .await;
        while let Some(m) = c.recv().await {
            assert!(!matches!(parse(&m), Some(ToClient::Reply { .. })), "{m:?}");
        }
    }
    // A newer client that still speaks to this server's protocol is taken.
    let (_c, welcome) =
        Client::hello_speaking(&api, "9.9.9", &token, Some((newer, proto::PROTOCOL))).await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    // The token before the protocol: none known, refused as such.
    let (mut c, refused) =
        Client::hello_speaking(&api, "9.9.9", "pas-un-jeton", Some((newer, newer))).await;
    assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    assert!(c.closed().await);
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_token_missing_wrong_or_revoked_is_refused_and_a_revoked_device_is_put_out() {
    let (_dir, h, api, token) = served("remote-token").await;
    for presented in ["", "not-a-token", &token[..token.len() - 1]] {
        let (mut c, refused) = Client::hello(&api, VERSION, presented).await;
        assert_eq!(
            code_of(&refused),
            Some(codes::TOKEN),
            "{presented}: {refused:?}"
        );
        assert!(c.closed().await);
    }
    // A first message that is not the handshake.
    let mut ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    ws.send(Message::text(
        r#"{"t":"call","id":1,"cmd":"closed_projects"}"#,
    ))
    .await
    .unwrap();
    let first = ws.next().await.unwrap().unwrap();
    assert_eq!(code_of(&parse(&first).unwrap()), Some(codes::HANDSHAKE));

    // Revoked while connected: put out, then refused.
    let (device, second) = api.devices().add("Portable").unwrap();
    let mut c = Client::connect(&api, &second).await;
    let mut other = Client::connect(&api, &token).await;
    assert!(api.revoke(&device.id).unwrap());
    assert!(c.closed().await, "the revoked device stays connected");
    let (mut again, refused) = Client::hello(&api, VERSION, &second).await;
    assert_eq!(code_of(&refused), Some(codes::TOKEN));
    assert!(again.closed().await);
    // The other device is still there; a device's token is kept, its name in the file, never its token there.
    assert!(other.ok("closed_projects", json!({})).await.is_array());
    let file = std::fs::read_to_string(h.core.data.root().join(remoteapi::devices::FILE)).unwrap();
    assert!(
        file.contains("Téléphone") && !file.contains("Portable"),
        "{file}"
    );
    assert!(
        !file.contains(&token),
        "the token is in the keychain, not the file"
    );
    assert!(!api.revoke(&device.id).unwrap());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_web_page_s_origin_a_host_that_is_not_the_loopback_and_another_path_are_refused_before_the_websocket(
) {
    let (_dir, h, api, token) = served("remote-origin").await;
    let addr = api.addr();
    assert_eq!(
        open(addr, proto::PATH, None, Some("https://evil.example"))
            .await
            .unwrap_err(),
        "HTTP 403"
    );
    assert_eq!(
        open(addr, proto::PATH, None, Some("http://localhost:5173"))
            .await
            .unwrap_err(),
        "HTTP 403"
    );
    assert_eq!(
        open(addr, proto::PATH, Some("evil.example"), None)
            .await
            .unwrap_err(),
        "HTTP 403"
    );
    assert_eq!(
        open(addr, "/mcp", None, None).await.unwrap_err(),
        "HTTP 404"
    );
    // Escouade's own window (fondation 2b), and a program of its own (no Origin), through a tunnel's port.
    for origin in ["http://tauri.localhost", "tauri://localhost"] {
        open(addr, proto::PATH, None, Some(origin)).await.unwrap();
    }
    open(addr, proto::PATH, Some("localhost:4999"), None)
        .await
        .unwrap();
    // A message past the bound closes the connection.
    let mut c = Client::connect(&api, &token).await;
    let big = "x".repeat(proto::MAX_MESSAGE + 1);
    let _ = c.ws.send(Message::text(big)).await;
    assert!(c.closed().await, "a message past the bound was read");
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn it_listens_on_127_0_0_1_alone() {
    let (_dir, h, api, _token) = served("remote-loopback").await;
    let addr = api.addr();
    assert_eq!(addr.ip(), std::net::Ipv4Addr::LOCALHOST);
    let port = addr.port();
    // Not on IPv6's loopback, nor on the address of the machine on its network.
    assert!(tokio::net::TcpStream::connect(("::1", port)).await.is_err());
    // The system's route toward TEST-NET-1, no socket bound (ESC-77).
    let outward = escouade_base::route::source_toward([192, 0, 2, 1].into());
    match outward {
        Some(ip) if !ip.is_loopback() && !ip.is_unspecified() => {
            let r = tokio::time::timeout(
                Duration::from_secs(5),
                tokio::net::TcpStream::connect((ip, port)),
            )
            .await;
            assert!(!matches!(r, Ok(Ok(_))), "reached on {ip}:{port}");
        }
        // No network on this machine: nothing else to try.
        _ => {}
    }
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn an_error_comes_back_as_the_ipc_gives_it_and_the_desktop_s_commands_are_refused_by_name() {
    let (_dir, h, api, token) = served("remote-errors").await;
    let mut c = Client::connect(&api, &token).await;
    // The command's own error: a text, no code.
    match c
        .call("rename_agent", json!({"id": "nope", "name": "x"}))
        .await
    {
        ToClient::Reply {
            ok: None,
            error: Some(Value::String(e)),
            code: None,
            ..
        } => assert!(!e.is_empty()),
        other => panic!("{other:?}"),
    }
    // An argument missing, as the IPC says it.
    match c.call("rename_agent", json!({"id": "nope"})).await {
        ToClient::Reply { error: Some(e), .. } => {
            assert_eq!(e, "command rename_agent missing required key name")
        }
        other => panic!("{other:?}"),
    }
    // The desktop's: refused by name, never run.
    let refused = c
        .call("open_url", json!({"url": "https://escouade.dev"}))
        .await;
    assert_eq!(code_of(&refused), Some(codes::DESK_ONLY), "{refused:?}");
    let refused = c.call("voice_start", json!({})).await;
    assert_eq!(code_of(&refused), Some(codes::DESK_ONLY));
    let refused = c.call("clipboard_image", json!({})).await;
    assert_eq!(code_of(&refused), Some(codes::NOT_SERVED_YET));
    let refused = c.call("no_such_command", json!({})).await;
    assert_eq!(code_of(&refused), Some(codes::UNKNOWN_COMMAND));
    // A message that is not a call: told, and the connection stays.
    c.ws.send(Message::text("{}")).await.unwrap();
    let told = c
        .until("the bad message", |m| {
            matches!(parse(m), Some(ToClient::Error { .. }))
        })
        .await;
    assert!(
        matches!(parse(&told), Some(ToClient::Error { code, .. }) if code == codes::BAD_MESSAGE)
    );
    assert!(c.ok("closed_projects", json!({})).await.is_array());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_events_of_an_agent_led_to_the_end_of_a_turn_are_pushed_with_what_the_host_shows() {
    let (dir, h, api, token) = served("remote-events").await;
    let mut c = Client::connect(&api, &token).await;
    let initial = c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    assert_eq!(initial["version"], VERSION);
    let p = project(&mut c, &dir).await;
    let agent = c.ok("create_agent", json!({"projectId": p["id"]})).await;
    let id = agent["id"].as_str().unwrap().to_string();
    c.ok(
        "send_message",
        json!({"id": id, "text": "Bonjour", "attachments": []}),
    )
    .await;
    c.until("the agent done", |m| {
        channel_data(m, 1).is_some_and(|d| {
            d["type"] == "agent"
                && d["agent"]["id"] == id.as_str()
                && d["agent"]["status"] == "done"
        })
    })
    .await;
    c.until("the reply in the conversation", |m| {
        channel_data(m, 1).is_some_and(|d| {
            d["type"] == "conv" && d.to_string().contains("Bonjour, tu as dit : Bonjour")
        })
    })
    .await;
    // What the desktop would show, out of the host.
    let notify = c
        .until(
            "the notification",
            |m| matches!(parse(m), Some(ToClient::Host { event }) if event["type"] == "notify"),
        )
        .await;
    let Some(ToClient::Host { event }) = parse(&notify) else {
        unreachable!()
    };
    assert!(
        event["title"].as_str().unwrap().starts_with("demo · "),
        "{event}"
    );
    h.stop();
}

// La relecture en direct (LR-1, ESC-53): the turn of an agent of the fake `claude` read from a distance, a block refused
// on the core's disk (its hash checked), a stale one refused, the refusal undone, the other block kept.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_at_a_distance_reads_an_agent_s_turn_and_refuses_a_block_on_the_core_s_disk() {
    let (dir, h, api, token) = served("remote-review").await;
    let turns = dir.join("turns.json");
    std::fs::write(
        &turns,
        json!({ "Relis": [
            { "tool": "Edit", "file": "src/app.ts", "old": "deux", "new": "DEUX" },
            { "tool": "Edit", "file": "src/app.ts", "old": "quatre", "new": "QUATRE" },
            { "text": "Fait." }
        ] })
        .to_string(),
    )
    .unwrap();
    std::env::set_var("FAKE_CLAUDE_DEMO", &turns);
    let mut c = Client::connect(&api, &token).await;
    c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let p = project(&mut c, &dir).await;
    let app = Path::new(p["path"].as_str().unwrap())
        .join("src")
        .join("app.ts");
    std::fs::write(&app, "un\ndeux\ntrois\nquatre\ncinq\n").unwrap();
    let agent = c.ok("create_agent", json!({"projectId": p["id"]})).await;
    let id = agent["id"].as_str().unwrap().to_string();
    c.ok(
        "send_message",
        json!({"id": id, "text": "Relis", "attachments": []}),
    )
    .await;
    c.until("the agent done", |m| {
        channel_data(m, 1).is_some_and(|d| {
            d["type"] == "agent"
                && d["agent"]["id"] == id.as_str()
                && d["agent"]["status"] == "done"
        })
    })
    .await;
    c.until("the review told", |m| {
        channel_data(m, 1).is_some_and(|d| d["type"] == "review" && d["agentId"] == id.as_str())
    })
    .await;
    let turn = c.ok("review_turn", json!({"agent": id})).await;
    let f = &turn["files"][0];
    assert_eq!(f["path"], "src/app.ts", "{turn}");
    assert_eq!(
        (f["add"].as_u64(), f["del"].as_u64()),
        (Some(2), Some(2)),
        "{turn}"
    );
    assert_eq!(f["blocks"].as_array().unwrap().len(), 2, "{turn}");
    let (first, second) = (f["blocks"][0]["id"].clone(), f["blocks"][1]["id"].clone());
    let hash = f["hash"].clone();
    // A hash the client did not see: nothing is touched.
    let stale = c
        .call(
            "review_refuse",
            json!({"agent": id, "file": "src/app.ts", "block": first, "expectedHash": "0-0"}),
        )
        .await;
    match stale {
        ToClient::Reply { error: Some(e), .. } => {
            assert!(e.to_string().contains("Le bloc a changé depuis"), "{e}")
        }
        other => panic!("{other:?}"),
    }
    let refusal = c
        .ok(
            "review_refuse",
            json!({"agent": id, "file": "src/app.ts", "block": first, "expectedHash": hash}),
        )
        .await;
    assert_eq!(
        std::fs::read_to_string(&app).unwrap(),
        "un\ndeux\ntrois\nQUATRE\ncinq\n"
    );
    assert_eq!(refusal["turn"]["files"][0]["blocks"][0]["state"], "refused");
    c.ok("review_undo", json!({"agent": id, "undo": refusal["undo"]}))
        .await;
    assert_eq!(
        std::fs::read_to_string(&app).unwrap(),
        "un\nDEUX\ntrois\nQUATRE\ncinq\n"
    );
    let kept = c
        .ok(
            "review_keep",
            json!({"agent": id, "file": "src/app.ts", "block": second}),
        )
        .await;
    let states: Vec<&str> = kept["files"][0]["blocks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["state"].as_str().unwrap())
        .collect();
    assert_eq!(states, vec!["toReview", "kept"]);
    // LR-4: the note of a refusal, in the language of the texts for the agent, then sent as a message whose item says
    // it is the review's (a line of the turn's work in the conversation, never a bubble).
    let text = c
        .ok(
            "review_note",
            json!({"agent": id, "file": "src/app.ts", "parts": [
                {"kind": "block", "from": 2, "to": 2, "old": "deux", "new": "DEUX", "reason": "garde deux"}
            ]}),
        )
        .await;
    let text = text.as_str().unwrap().to_string();
    assert!(
        text.contains("`src/app.ts`, l. 2 (`deux` → `DEUX`). Raison : « garde deux »"),
        "{text}"
    );
    c.ok(
        "review_send",
        json!({"agent": id, "text": text, "review": {
            "file": "src/app.ts", "kind": "blocks", "count": 1, "reasons": ["garde deux"]
        }}),
    )
    .await;
    let conv = c.ok("get_conversation", json!({"id": id})).await;
    let item = conv
        .as_array()
        .unwrap()
        .iter()
        .rev()
        .find(|i| i["kind"] == "user")
        .unwrap()
        .clone();
    assert_eq!(item["origin"], "review", "{item}");
    assert_eq!(item["text"], text.as_str());
    assert_eq!(item["review"]["file"], "src/app.ts");
    assert_eq!(item["review"]["reasons"][0], "garde deux");
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_s_output_comes_in_binary_on_its_channel() {
    let (dir, h, api, token) = served("remote-terminal").await;
    let mut c = Client::connect(&api, &token).await;
    let initial = c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let shell = initial["shells"][0]["id"]
        .as_str()
        .expect("a shell")
        .to_string();
    let p = project(&mut c, &dir).await;
    let term = c
        .ok(
            "term_spawn",
            json!({
                "projectId": p["id"], "shell": shell, "name": "t", "cols": 100, "rows": 30,
                "output": "__CHANNEL__:7",
            }),
        )
        .await;
    let tid = term["id"].as_str().unwrap().to_string();
    // Its first bytes, in binary on its channel. A pseudo-console of Windows first asks where the cursor is (DSR), and
    // waits for the answer xterm.js gives in the window: the test gives it.
    let first = c
        .until("the terminal's first bytes", |m| {
            channel_bytes(m, 7).is_some()
        })
        .await;
    let first = channel_bytes(&first, 7).unwrap();
    assert!(!first.is_empty());
    if first.windows(4).any(|w| w == b"\x1b[6n") {
        c.ok("term_write", json!({"id": tid, "data": "\u{1b}[1;1R"}))
            .await;
    }
    c.ok(
        "term_write",
        json!({"id": tid, "data": "echo escouade-a-distance\r"}),
    )
    .await;
    // The bytes of the terminal, in binary frames of its channel, until the echo shows.
    let mut out = Vec::new();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    // Typed, then said back: twice.
    while String::from_utf8_lossy(&out)
        .matches("escouade-a-distance")
        .count()
        < 2
    {
        assert!(
            tokio::time::Instant::now() < deadline,
            "{}",
            String::from_utf8_lossy(&out)
        );
        let m = c
            .until("the terminal's output", |m| channel_bytes(m, 7).is_some())
            .await;
        out.extend(channel_bytes(&m, 7).unwrap());
    }
    c.ok("term_kill", json!({"id": tid})).await;
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn two_clients_have_each_their_state_of_the_interface_and_an_answer_of_one_closes_the_request_at_the_other(
) {
    let (dir, h, api, token) = served("remote-two").await;
    let (_, second) = api.devices().add("Portable").unwrap();
    let mut a = Client::connect(&api, &token).await;
    let mut b = Client::connect(&api, &second).await;
    a.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    b.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    assert_eq!(h.core.hub.subscribers(), 2);

    // Each its own state of the interface, the window's untouched.
    let window_before = h.core.ui.read().view.clone();
    a.ok(
        "set_ui",
        json!({"ui": {"view": "stats", "activeProject": "pa"}}),
    )
    .await;
    b.ok("set_ui", json!({"ui": {"view": "board"}})).await;
    let a_again = a.ok("subscribe", json!({"channel": "__CHANNEL__:2"})).await;
    let b_again = b.ok("subscribe", json!({"channel": "__CHANNEL__:2"})).await;
    assert_eq!(a_again["ui"]["view"], "stats");
    assert_eq!(a_again["ui"]["activeProject"], "pa");
    assert_eq!(b_again["ui"]["view"], "board");
    assert_eq!(b_again["ui"]["activeProject"], Value::Null);
    assert_eq!(h.core.ui.read().view, window_before);
    // Subscribing again took the place of the client's channel, not the other's.
    assert_eq!(h.core.hub.subscribers(), 2);

    // A permission asked: both see it; one answers, it closes at the other.
    let p = project(&mut a, &dir).await;
    let agent = a.ok("create_agent", json!({"projectId": p["id"]})).await;
    let id = agent["id"].as_str().unwrap().to_string();
    a.ok(
        "send_message",
        json!({"id": id, "text": "permission", "attachments": []}),
    )
    .await;
    let asked = |m: &Message| {
        channel_data(m, 2).is_some_and(|d| {
            d["type"] == "conv" && d["agentId"] == id.as_str() && permission_id(&d).is_some()
        })
    };
    let request = b.until("the request at the other client", asked).await;
    let request_id = permission_id(&channel_data(&request, 2).unwrap()).unwrap();
    a.until("the request at the client that answers", asked)
        .await;
    a.ok(
        "answer_permission",
        json!({"id": id, "requestId": request_id, "decision": "allow"}),
    )
    .await;
    b.until("the request closed at the other client", |m| {
        channel_data(m, 2).is_some_and(|d| {
            d["type"] == "conv"
                && d["agentId"] == id.as_str()
                && d.to_string().contains(r#""decision":""#)
        })
    })
    .await;

    // A client gone: its subscriber and its state with it.
    drop(b);
    wait("the client gone", || h.core.hub.subscribers() == 1).await;
    assert_eq!(h.core.client_ui.read().len(), 1);
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_policies_of_the_device_forbid_the_remote_api_at_its_start_and_at_each_connection() {
    let (_dir, h, api, token) = served("remote-policy").await;
    let mut c = Client::connect(&api, &token).await;
    h.core.set_managed(crate::locks::Managed {
        values: [(
            escouade_policy::list::REMOTE_API.to_string(),
            (Value::Bool(false), "test".to_string()),
        )]
        .into(),
        warnings: Vec::new(),
    });
    let (mut refused, told) = Client::hello(&api, VERSION, &token).await;
    assert_eq!(code_of(&told), Some(codes::POLICY), "{told:?}");
    assert!(refused.closed().await);
    let services = Arc::new(remoteapi::Services::new(h.core.clone()));
    let err = RemoteApi::start(services, 0).await.err().expect("refused");
    assert!(err.to_string().contains("servers.remoteApi"), "{err}");
    // The connection already open goes on: the policy is read at each new one.
    assert!(c.ok("closed_projects", json!({})).await.is_array());
    h.stop();
}

#[test]
fn the_older_side_is_the_one_to_update_and_a_binary_frame_reads_back() {
    assert_eq!(proto::to_update("2.3.0", "2.2.1"), "client");
    assert_eq!(proto::to_update("2.2.1", "2.3.0"), "server");
    // With their pre-release (ESC-834): the client of the older beta is the one to update.
    assert_eq!(proto::to_update("2.3.0-beta.2", "2.3.0-beta.1"), "client");
    let frame = proto::frame(Frame::Channel, 7, b"abc");
    assert_eq!(
        proto::read_frame(&frame),
        Some((Frame::Channel, 7, &b"abc"[..]))
    );
    assert_eq!(proto::read_frame(&[1, 2]), None);
}

/// The id of the permission asked somewhere in `v` (an item of the conversation whose kind is `permission`).
fn permission_id(v: &Value) -> Option<String> {
    if v["kind"] == "permission" {
        return v["id"].as_str().map(str::to_string);
    }
    match v {
        Value::Object(m) => m.values().find_map(permission_id),
        Value::Array(a) => a.iter().find_map(permission_id),
        _ => None,
    }
}

// ---------- fondation 2b (ESC-495): the resume, the bounded queue, the bounds, the raw bodies ----------

/// A core without a window whose remote API keeps to `limits`.
async fn served_within(
    name: &str,
    limits: crate::remoteapi::server::Limits,
) -> (PathBuf, Headless, Arc<RemoteApi>, String) {
    let (dir, data) = data(name);
    let h = Headless::start(data).unwrap();
    let api = h.serve_remote_with(0, limits).await.unwrap();
    let (_, token) = api.devices().add("Téléphone").unwrap();
    (dir, h, api, token)
}

impl Client {
    /// Connected with `token`, giving back `session` (a session of before a cut): its `Welcome`.
    async fn hello_in(api: &RemoteApi, token: &str, session: Option<&str>) -> (Self, ToClient) {
        let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
        let mut c = Client {
            ws,
            next: 1_000,
            seen: Vec::new(),
        };
        c.send(&ToServer::Hello {
            version: VERSION.into(),
            token: token.into(),
            session: session.map(str::to_string),
            protocol: None,
            min_protocol: None,
        })
        .await;
        let first = c.recv().await.expect("an answer to the handshake");
        (c, parse(&first).expect("a message of the protocol"))
    }

    /// The command `cmd` called with `args` and a raw body, sent before it in parts, with `headers`.
    pub(crate) async fn call_body(
        &mut self,
        cmd: &str,
        args: Value,
        headers: &[(&str, &str)],
        body: &[u8],
    ) -> ToClient {
        let id = self.next;
        self.next += 1;
        for part in body.chunks(proto::MAX_MESSAGE - proto::FRAME_HEAD - 1) {
            self.ws
                .send(Message::binary(proto::frame(Frame::Body, id, part)))
                .await
                .unwrap();
        }
        let Value::Object(args) = args else {
            panic!("args are an object")
        };
        let headers = headers
            .iter()
            .map(|(k, v)| (k.to_string(), Value::String(v.to_string())))
            .collect();
        self.send(&ToServer::Call {
            id,
            cmd: cmd.into(),
            args,
            body: Some(body.len() as u64),
            headers,
        })
        .await;
        self.reply_to(id, cmd).await
    }

    async fn reply_to(&mut self, id: u64, cmd: &str) -> ToClient {
        loop {
            let m = self
                .recv()
                .await
                .unwrap_or_else(|| panic!("closed before the answer to {cmd}"));
            if let Some(reply @ ToClient::Reply { id: got, .. }) = parse(&m) {
                if got == id {
                    return reply;
                }
            }
            self.seen.push(m);
        }
    }

    /// The answer in bytes to `cmd`, its parts put together, and how many frames it came in.
    async fn call_bytes(&mut self, cmd: &str, args: Value) -> (Vec<u8>, usize) {
        let id = self.next;
        self.next += 1;
        let Value::Object(args) = args else {
            panic!("args are an object")
        };
        self.send(&ToServer::Call {
            id,
            cmd: cmd.into(),
            args,
            body: None,
            headers: Default::default(),
        })
        .await;
        let mut bytes = Vec::new();
        let mut frames = 0;
        loop {
            let m = self
                .recv()
                .await
                .unwrap_or_else(|| panic!("closed before the answer to {cmd}"));
            if let Message::Binary(b) = &m {
                match proto::read_frame(b) {
                    Some((Frame::ReplyPart, got, part)) if got == id => {
                        assert!(b.len() <= proto::MAX_MESSAGE);
                        bytes.extend_from_slice(part);
                        frames += 1;
                        continue;
                    }
                    Some((Frame::Reply, got, part)) if got == id => {
                        assert!(b.len() <= proto::MAX_MESSAGE);
                        bytes.extend_from_slice(part);
                        return (bytes, frames + 1);
                    }
                    _ => {}
                }
            }
            if let Some(ToClient::Reply { id: got, .. }) = parse(&m) {
                assert_ne!(got, id, "{cmd} answered in JSON: {m:?}");
            }
            self.seen.push(m);
        }
    }
}

/// A terminal as the window's transport shows it (`src/lib/transport.ts`): the end of the last numbered byte, what
/// it shows, whether a resume's replay is under way.
#[derive(Default)]
struct Screen {
    last: Option<u64>,
    shown: Vec<u8>,
    resuming: bool,
    gaps: u32,
    lost: u64,
}

impl Screen {
    /// `m`, if it is of the channel `channel`. Its gap to resume, when it is one.
    fn take(&mut self, m: &Message, channel: u32) -> Option<bool> {
        match m {
            Message::Binary(b) => match proto::read_frame(b)? {
                (Frame::Term, id, rest) if id == u64::from(channel) => {
                    let (end, data) = proto::read_term(rest)?;
                    let start = end - data.len() as u64;
                    let last = *self.last.get_or_insert(start);
                    if end <= last {
                        return Some(false);
                    }
                    if start > last {
                        // A hole: a resume makes up for it.
                        let ask = !self.resuming;
                        self.resuming = true;
                        self.gaps += u32::from(ask);
                        return Some(ask);
                    }
                    self.shown
                        .extend_from_slice(&data[(last - start) as usize..]);
                    self.last = Some(end);
                    Some(false)
                }
                (Frame::Channel, id, data) if id == u64::from(channel) => {
                    self.shown.extend_from_slice(data);
                    Some(false)
                }
                _ => None,
            },
            m => match parse(m)? {
                ToClient::Mark { channel: c, end } if c == channel => {
                    self.last = Some(end);
                    Some(false)
                }
                ToClient::Lost { channel: c, bytes } if c == channel => {
                    self.lost += bytes;
                    self.last = self.last.map(|l| l + bytes);
                    Some(false)
                }
                ToClient::Resumed { channel: c, .. } if c == channel => {
                    self.resuming = false;
                    Some(false)
                }
                ToClient::Gap { channel: c } if c == channel => {
                    let ask = !self.resuming;
                    self.resuming = true;
                    Some(ask)
                }
                _ => None,
            },
        }
    }

    fn text(&self) -> String {
        String::from_utf8_lossy(&self.shown).into_owned()
    }
}

/// What `c` receives of the terminal of `channel`, into `screen`, until `done` says so (90 s at most); a hole is
/// resumed at once.
async fn pump(c: &mut Client, screen: &mut Screen, channel: u32, done: impl Fn(&Screen) -> bool) {
    let deadline = tokio::time::Instant::now() + Duration::from_secs(90);
    let mut kept = std::mem::take(&mut c.seen).into_iter();
    while !done(screen) {
        let m = match kept.next() {
            Some(m) => m,
            None => {
                let left = deadline.saturating_duration_since(tokio::time::Instant::now());
                match tokio::time::timeout(left, c.ws.next()).await {
                    Ok(Some(Ok(m))) => m,
                    other => panic!("{other:?} waiting for the terminal: {}", screen.text()),
                }
            }
        };
        if screen.take(&m, channel) == Some(true) {
            c.send(&ToServer::Resume {
                channels: vec![proto::Resume {
                    channel,
                    after: screen.last,
                }],
            })
            .await;
        }
    }
    c.seen.extend(kept);
}

/// The lines `L0001.` to `L<n>.` a terminal is to print, a few milliseconds apart, in its shell `shell`.
fn numbered_lines(shell: &str, n: u32) -> String {
    match shell {
        "pwsh" | "powershell" => {
            format!("1..{n} | % {{ 'L{{0:d4}}.' -f $_; Start-Sleep -Milliseconds 4 }}\r")
        }
        "fish" => format!("for i in (seq 1 {n}); printf 'L%04d.\\n' $i; sleep 0.004; end\r"),
        _ => format!("for i in $(seq 1 {n}); do printf 'L%04d.\\n' $i; sleep 0.004; done\r"),
    }
}

/// Each line `L0001.` to `L<n>.` once, in order, in `text`.
fn each_line_once(text: &str, n: u32) -> std::result::Result<(), String> {
    let mut at = 0;
    for i in 1..=n {
        let line = format!("L{i:04}.");
        let count = text.matches(&line).count();
        if count != 1 {
            return Err(format!("{line} {count} times"));
        }
        let place = text.find(&line).unwrap();
        if place < at {
            return Err(format!("{line} out of order"));
        }
        at = place;
    }
    Ok(())
}

#[tokio::test(flavor = "multi_thread")]
async fn a_terminal_cut_while_it_writes_resumes_with_no_byte_missing_or_twice() {
    let (dir, h, api, token) = served("remote-resume").await;
    let (mut c, welcome) = Client::hello_in(&api, &token, None).await;
    let ToClient::Welcome { session, .. } = welcome else {
        panic!("{welcome:?}")
    };
    let initial = c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let shell = initial["shells"][0]["id"].as_str().unwrap().to_string();
    let p = project(&mut c, &dir).await;
    let term = c
        .ok(
            "term_spawn",
            json!({
                "projectId": p["id"], "shell": shell, "name": "t", "cols": 100, "rows": 30,
                "output": "__CHANNEL__:7",
            }),
        )
        .await;
    let tid = term["id"].as_str().unwrap().to_string();
    let mut screen = Screen::default();
    pump(&mut c, &mut screen, 7, |s| !s.shown.is_empty()).await;
    if screen.shown.windows(4).any(|w| w == b"\x1b[6n") {
        c.ok("term_write", json!({"id": tid, "data": "\u{1b}[1;1R"}))
            .await;
    }
    const N: u32 = 600;
    c.ok(
        "term_write",
        json!({"id": tid, "data": numbered_lines(&shell, N)}),
    )
    .await;
    // Some lines shown, then the connection cut while the terminal writes on.
    pump(&mut c, &mut screen, 7, |s| s.text().contains("L0040.")).await;
    drop(c);
    tokio::time::sleep(Duration::from_millis(600)).await;
    // Back in its session: it resumes the terminal from the end of the last bytes it received.
    let (mut c, welcome) = Client::hello_in(&api, &token, Some(&session)).await;
    assert!(
        matches!(&welcome, ToClient::Welcome { session: s, resumed: true, .. } if *s == session),
        "{welcome:?}"
    );
    c.send(&ToServer::Resume {
        channels: vec![proto::Resume {
            channel: 7,
            after: screen.last,
        }],
    })
    .await;
    screen.resuming = true;
    let last_line = format!("L{N:04}.");
    pump(&mut c, &mut screen, 7, |s| {
        !s.resuming && s.text().contains(&last_line)
    })
    .await;
    let text = screen.text();
    each_line_once(&text, N).unwrap_or_else(|e| panic!("{e}: {text}"));
    assert_eq!(screen.lost, 0);
    c.ok("term_kill", json!({"id": tid})).await;
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_session_is_its_device_s_alone_and_a_channel_it_does_not_hold_is_gone() {
    let (_dir, h, api, token) = served("remote-session-device").await;
    let (c, welcome) = Client::hello_in(&api, &token, None).await;
    let ToClient::Welcome { session, .. } = welcome else {
        panic!("{welcome:?}")
    };
    drop(c);
    // Another device that gives this session's id gets a session of its own.
    let (_, other) = api.devices().add("Portable").unwrap();
    let (mut o, welcome) = Client::hello_in(&api, &other, Some(&session)).await;
    assert!(
        matches!(&welcome, ToClient::Welcome { session: s, resumed: false, .. } if *s != session),
        "{welcome:?}"
    );
    // And resumes nothing: the channel is not one of its own.
    o.send(&ToServer::Resume {
        channels: vec![proto::Resume {
            channel: 7,
            after: Some(0),
        }],
    })
    .await;
    let m = o
        .until("the resume's answer", |m| {
            matches!(parse(m), Some(ToClient::Resumed { .. }))
        })
        .await;
    assert_eq!(
        parse(&m),
        Some(ToClient::Resumed {
            channel: 7,
            ended: false,
            gone: true
        })
    );
    // A session id too long, or made up: a new session.
    let long = "x".repeat(proto::MAX_SESSION + 1);
    let (_c, welcome) = Client::hello_in(&api, &token, Some(&long)).await;
    assert!(matches!(welcome, ToClient::Welcome { resumed: false, .. }));
    h.stop();
}

/// The bounds of the muted client's tests: a soft bound of 256 KB, closed past 4 MB or after 2 s with nothing sent.
fn muted_limits() -> crate::remoteapi::server::Limits {
    crate::remoteapi::server::Limits {
        queue: crate::remoteapi::outbox::Bounds {
            messages: 64,
            bytes: 256 << 10,
            hard_bytes: 4 << 20,
            stall: Duration::from_secs(2),
        },
        ..Default::default()
    }
}

/// The core pushes events of 4 KB at a client that reads nothing, until it is closed (30 s at most), then says it was
/// closed as slow and that what waited for it never went past the soft bound by more than a message.
///
/// Pushed until closed, never a burst of a set size: a client is found muted only once its socket is full and a
/// message waits in the core (`Outbox::stuck`). Until then what was sent lies in the kernel's buffers, not the core's:
/// Windows sizes them itself (its send backlog and receive window grow), and took on the CI all a burst of 64 MB let
/// through the re-read (ESC-86): nothing waited, so nothing was ever late, and the client stayed connected.
///
/// Pushed at the writer's pace, never in rounds a sleep apart (ESC-102): the queue keeps at most its soft bound of a
/// round, the rest melting into a re-read, so the sockets filled by that much a round. Behind the 16 MB the client asks,
/// Windows held 32 MB on a workstation (16 MB of receive, as much of send backlog); a sleep of 10 ms is one of 15.6 ms
/// there, longer on a loaded runner, and the CI took 18 s, then more than 30 s, to fill them. A burst past the soft
/// bound (64 events of 4 KB) each time the writer has taken all, so the sockets fill as fast as it writes; once they are
/// full, the last burst melts and waits, and nothing more is made for nothing until the stall (2 s) closes the client.
///
/// How fast the kernel takes what is written to a client that reads nothing is the kernel's: see
/// [`a_client_that_reads_nothing_behind_big_socket_buffers_is_closed_all_the_same`] for the CI's Windows (ESC-830).
async fn fed_until_closed(h: &Headless, api: &RemoteApi) {
    let text = "x".repeat(4 << 10);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while api.clients() > 0 {
        assert!(tokio::time::Instant::now() < deadline, "still connected");
        if api.waiting() == 0 {
            for _ in 0..64 {
                h.core
                    .hub
                    .emit(crate::model::UiEvent::Toast { text: text.clone() });
            }
        }
        tokio::task::yield_now().await;
    }
    let counts = api.counts();
    assert_eq!(
        counts
            .closed_slow
            .load(std::sync::atomic::Ordering::Relaxed),
        1
    );
    // What waited for it never went past the soft bound by more than a message: the events melted into a re-read.
    let peak = counts
        .peak_queued
        .load(std::sync::atomic::Ordering::Relaxed);
    assert!(peak <= (256 << 10) + (8 << 10), "{peak} bytes waited");
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_reads_nothing_is_closed_and_the_core_keeps_little_for_it() {
    let (_dir, h, api, token) = served_within("remote-muted", muted_limits()).await;
    let mut c = Client::connect(&api, &token).await;
    c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    assert_eq!(api.clients(), 1);
    // The client reads nothing from now on: closed once nothing could be sent to it for 2 s.
    fed_until_closed(&h, &api).await;
    drop(c);
    h.stop();
}

/// The case of the CI's Windows (ESC-86), made on any machine: a client whose socket takes 16 MB unread (what it asks
/// of its kernel), so that tens of MB leave the core before anything waits in it. Still closed, the core keeping little.
///
/// The server's socket asks 16 MB of send buffer too (ESC-830). The CI's Windows gives an accepted socket a send buffer
/// of 128 KB (64 KB on a workstation, whose sends are not held back); toward a peer that reads nothing, once those 128 KB
/// are taken, the next send is let through about a second later only, though TCP has sent all and has it acknowledged
/// (`SIO_TCP_INFO`: nothing in flight, a window of 16 MB open, limited by what it is given). The writer went on 128 KB a
/// second: never 2 s without sending, so never stalled, and 16 MB at that pace take two minutes. A client that reads
/// is not held back (8 MB in 0.25 s on the runner): the server is right, the test made the machine's pace its own. With
/// 16 MB of send buffer, the runner takes some 50 MB in under 3 s, then the writer blocks and the stall closes the client.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_reads_nothing_behind_big_socket_buffers_is_closed_all_the_same() {
    let limits = crate::remoteapi::server::Limits {
        send_buffer: Some(16 << 20),
        ..muted_limits()
    };
    let (_dir, h, api, token) = served_within("remote-muted-big", limits).await;
    let socket = tokio::net::TcpSocket::new_v4().unwrap();
    socket.set_recv_buffer_size(16 << 20).unwrap();
    let tcp = socket.connect(api.addr()).await.unwrap();
    let req = format!("ws://{}{}", api.addr(), proto::PATH)
        .into_client_request()
        .unwrap();
    let (ws, _) = tokio_tungstenite::client_async(req, tcp).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(&ToServer::Hello {
        version: VERSION.into(),
        token: token.clone(),
        session: None,
        protocol: None,
        min_protocol: None,
    })
    .await;
    let welcome = parse(&c.recv().await.expect("an answer to the handshake")).unwrap();
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    assert_eq!(api.clients(), 1);
    fed_until_closed(&h, &api).await;
    drop(c);
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_client_that_lets_answers_pile_up_unread_is_closed_past_the_hard_bound() {
    let limits = crate::remoteapi::server::Limits {
        queue: crate::remoteapi::outbox::Bounds {
            messages: 64,
            bytes: 256 << 10,
            hard_bytes: 3 << 20,
            stall: Duration::from_secs(60),
        },
        ..Default::default()
    };
    let (dir, h, api, token) = served_within("remote-hard", limits).await;
    let mut c = Client::connect(&api, &token).await;
    let p = project(&mut c, &dir).await;
    let r = PathBuf::from(p["path"].as_str().unwrap());
    std::fs::write(r.join("big.bin"), vec![7u8; 2 << 20]).unwrap();
    // Asked again and again, never read: past 3 MB waiting, it is closed.
    for id in 0..64u64 {
        c.send(&ToServer::Call {
            id: 50_000 + id,
            cmd: "fs_read_bytes".into(),
            args: json!({"projectId": p["id"], "path": "big.bin"})
                .as_object()
                .unwrap()
                .clone(),
            body: None,
            headers: Default::default(),
        })
        .await;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while api.clients() > 0 {
        assert!(tokio::time::Instant::now() < deadline, "still connected");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    let peak = api
        .counts()
        .peak_queued
        .load(std::sync::atomic::Ordering::Relaxed);
    assert!(peak <= 3 << 20, "{peak} bytes waited");
    drop(c);
    h.stop();
}

/// ESC-99: the phone closed for too much left unread took its session again every 10 s, and was closed again, 44 times.
/// The session taken again after such a close sends nothing of what waited: it starts with a re-read of the state
/// (`Resync`), its answers come at once, and a second resume (closed well) has no re-read.
#[tokio::test(flavor = "multi_thread")]
async fn a_session_taken_again_after_too_much_left_unread_starts_with_a_resync_and_never_the_queue()
{
    let limits = crate::remoteapi::server::Limits {
        queue: crate::remoteapi::outbox::Bounds {
            messages: 64,
            bytes: 256 << 10,
            hard_bytes: 3 << 20,
            stall: Duration::from_secs(60),
        },
        ..Default::default()
    };
    let (dir, h, api, token) = served_within("remote-resume-overflow", limits).await;
    let mut setup = Client::connect(&api, &token).await;
    let p = project(&mut setup, &dir).await;
    drop(setup);
    let r = PathBuf::from(p["path"].as_str().unwrap());
    std::fs::write(r.join("big.bin"), vec![7u8; 2 << 20]).unwrap();
    let (mut c, welcome) = Client::hello_in(&api, &token, None).await;
    let ToClient::Welcome { session, .. } = welcome else {
        panic!("{welcome:?}")
    };
    // Asked again and again, never read: past 3 MB waiting, it is closed.
    for id in 0..64u64 {
        c.send(&ToServer::Call {
            id: 50_000 + id,
            cmd: "fs_read_bytes".into(),
            args: json!({"projectId": p["id"], "path": "big.bin"})
                .as_object()
                .unwrap()
                .clone(),
            body: None,
            headers: Default::default(),
        })
        .await;
    }
    let deadline = tokio::time::Instant::now() + Duration::from_secs(60);
    while api
        .counts()
        .closed_slow
        .load(std::sync::atomic::Ordering::Relaxed)
        == 0
    {
        assert!(tokio::time::Instant::now() < deadline, "never closed");
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    drop(c);
    // The session taken again: welcome, resumed, then a re-read; none of the answers that waited, and a call answered.
    let (mut again, welcome) = Client::hello_in(&api, &token, Some(&session)).await;
    assert!(
        matches!(&welcome, ToClient::Welcome { session: s, resumed: true, .. } if *s == session),
        "{welcome:?}"
    );
    let first = again.recv().await.expect("a message after the welcome");
    assert_eq!(parse(&first), Some(ToClient::Resync {}), "{first:?}");
    let glance = again.call("space_glance", json!({})).await;
    assert!(
        matches!(glance, ToClient::Reply { error: None, .. }),
        "{glance:?}"
    );
    for m in &again.seen {
        assert!(
            !matches!(m, Message::Binary(_)),
            "an answer that waited was sent again"
        );
    }
    let peak_now = api
        .counts()
        .closed_slow
        .load(std::sync::atomic::Ordering::Relaxed);
    assert_eq!(peak_now, 1, "the session taken again was closed too");
    drop(again);
    let deadline = tokio::time::Instant::now() + Duration::from_secs(30);
    while api.clients() > 0 {
        assert!(tokio::time::Instant::now() < deadline, "still connected");
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Closed well this time: the next resume has nothing to re-read.
    let (mut third, welcome) = Client::hello_in(&api, &token, Some(&session)).await;
    assert!(
        matches!(welcome, ToClient::Welcome { resumed: true, .. }),
        "{welcome:?}"
    );
    let pong = third.call("space_glance", json!({})).await;
    assert!(
        matches!(pong, ToClient::Reply { error: None, .. }),
        "{pong:?}"
    );
    assert!(
        !third
            .seen
            .iter()
            .any(|m| parse(m) == Some(ToClient::Resync {})),
        "a resync after a close that went well"
    );
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_connections_of_a_device_and_in_all_are_bounded() {
    let limits = crate::remoteapi::server::Limits {
        per_device: 2,
        total: 3,
        ..Default::default()
    };
    let (_dir, h, api, token) = served_within("remote-bounds", limits).await;
    let _a = Client::connect(&api, &token).await;
    let _b = Client::connect(&api, &token).await;
    let (mut third, refused) = Client::hello(&api, VERSION, &token).await;
    assert_eq!(code_of(&refused), Some(codes::TOO_MANY), "{refused:?}");
    assert!(third.closed().await);
    // Another device has room, until all are taken.
    let (_, other) = api.devices().add("Portable").unwrap();
    let _c = Client::connect(&api, &other).await;
    let (_d, refused) = Client::hello(&api, VERSION, &other).await;
    assert_eq!(code_of(&refused), Some(codes::TOO_MANY), "{refused:?}");
    assert_eq!(api.clients(), 3);
    h.stop();
}

/// SR1-04, ESC-654: the failures of a minute once shut the door on everyone, the owner's right token with them (« 20
/// wrong tokens from the tailnet: the owner's right token is turned away »). A token is 256 bits: nothing to guess, so a
/// right one always passes; the failures only cost their source its pairing codes (below).
#[tokio::test(flavor = "multi_thread")]
async fn wrong_tokens_never_shut_the_door_on_a_right_one() {
    let limits = crate::remoteapi::server::Limits {
        failures_per_minute: 3,
        ..Default::default()
    };
    let (_dir, h, api, token) = served_within("remote-failures", limits).await;
    for _ in 0..5 {
        let (mut c, refused) = Client::hello(&api, VERSION, "not-a-token").await;
        assert_eq!(code_of(&refused), Some(codes::TOKEN));
        assert!(c.closed().await);
    }
    let _owner = Client::connect(&api, &token).await;
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn too_many_calls_waiting_are_refused_as_busy() {
    let limits = crate::remoteapi::server::Limits {
        in_flight: 0,
        ..Default::default()
    };
    let (_dir, h, api, token) = served_within("remote-busy", limits).await;
    let mut c = Client::connect(&api, &token).await;
    let reply = c.call("closed_projects", json!({})).await;
    assert_eq!(code_of(&reply), Some(codes::BUSY), "{reply:?}");
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_raw_body_sent_in_parts_writes_a_file_and_a_large_answer_comes_in_parts() {
    let (dir, h, api, token) = served("remote-body").await;
    let mut c = Client::connect(&api, &token).await;
    let p = project(&mut c, &dir).await;
    // 20 MB: past one message, in two parts each way.
    let bytes: Vec<u8> = (0..(20u32 << 20)).map(|i| (i % 253) as u8).collect();
    let pid = p["id"].as_str().unwrap().to_string();
    let reply = c
        .call_body(
            "fs_write_bytes",
            json!({}),
            &[
                ("x-project", &pid),
                ("x-agent", ""),
                ("x-path", "big.bin"),
                ("x-expect", "absent"),
            ],
            &bytes,
        )
        .await;
    assert!(
        matches!(&reply, ToClient::Reply { ok: Some(stamp), error: None, .. } if stamp["size"] == bytes.len()),
        "{reply:?}"
    );
    assert_eq!(
        std::fs::read(PathBuf::from(p["path"].as_str().unwrap()).join("big.bin")).unwrap(),
        bytes
    );
    let (back, frames) = c
        .call_bytes(
            "fs_read_bytes",
            json!({"projectId": pid, "path": "big.bin"}),
        )
        .await;
    assert_eq!(frames, 2);
    assert!(back == bytes, "the bytes read back differ");
    // A body whose length is not the one its call says: refused, nothing written.
    let id = c.next;
    c.next += 1;
    c.ws.send(Message::binary(proto::frame(Frame::Body, id, b"abc")))
        .await
        .unwrap();
    c.send(&ToServer::Call {
        id,
        cmd: "fs_write_bytes".into(),
        args: Default::default(),
        body: Some(4),
        headers: Default::default(),
    })
    .await;
    let reply = c.reply_to(id, "fs_write_bytes").await;
    assert_eq!(code_of(&reply), Some(codes::TOO_LARGE), "{reply:?}");
    // A file joined, in raw chunks.
    let handle = c
        .ok(
            "attach_open",
            json!({"owner": "draft", "name": "note.txt", "size": 5}),
        )
        .await;
    let handle = handle.as_str().unwrap().to_string();
    let reply = c
        .call_body(
            "attach_chunk",
            json!({}),
            &[("x-handle", &handle)],
            b"hello",
        )
        .await;
    assert!(
        matches!(reply, ToClient::Reply { error: None, .. }),
        "{reply:?}"
    );
    let file = c.ok("attach_finish", json!({"handle": handle})).await;
    let path = file["path"].as_str().expect("its path");
    assert_eq!(std::fs::read(path).unwrap(), b"hello");
    h.stop();
}

// ---------- the box « À toi » at a distance (ESC-509, ESC-520) ----------

/// A remote client — the phone, whose first screen the box is — is told the box changed, lists its requests, reads one
/// whole and its file in raw bytes (binary frames, never base64), and answers with a file sent in raw chunks; opening a
/// file is the core's machine's, refused for now (`not-served-yet`).
#[tokio::test(flavor = "multi_thread")]
async fn a_remote_client_gets_the_requests_of_the_box_their_files_in_bytes_and_answers_them() {
    use crate::asks::{AskAuthor, AskDraft, AskKind, Incoming, Source};
    let (dir, h, api, token) = served("remote-inbox").await;
    h.core.settings.write().mcp_enabled = true;
    let mut c = Client::connect(&api, &token).await;
    c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let p = project(&mut c, &dir).await;
    let pid = p["id"].as_str().unwrap().to_string();
    // A PDF of 5 MB: more than one part of `inbox_file`, one message of the API.
    let mut pdf = b"%PDF-1.7\n%\xE2\xE3\xCF\xD3\n".to_vec();
    pdf.extend((0..(5u32 << 20)).map(|i| (i % 251) as u8));
    let ask = h
        .core
        .ask_deposit(
            AskAuthor {
                agent: None,
                name: "Claude · client MCP".into(),
                chef: false,
            },
            &pid,
            None,
            AskDraft {
                kind: AskKind::Confirm,
                title: "Je publie la note de version ?".into(),
                wake: true,
                ..Default::default()
            },
            vec![Incoming {
                name: "note.pdf".into(),
                declared: None,
                option: None,
                source: Source::Bytes(pdf.clone()),
            }],
        )
        .unwrap();
    c.until("the box changed", |m| {
        channel_data(m, 1).is_some_and(|d| d["type"] == "inbox" && d["projectId"] == pid.as_str())
    })
    .await;
    let view = c.ok("inbox_list", json!({})).await;
    assert_eq!(view["enabled"], true);
    assert_eq!(view["open"], 1);
    assert_eq!(view["asks"][0]["id"], ask.id.as_str());
    let whole = c.ok("inbox_get", json!({"id": ask.id})).await;
    assert_eq!(whole["title"], "Je publie la note de version ?");
    let file = whole["files"][0]["file"].as_str().unwrap().to_string();
    let (bytes, frames) = c
        .call_bytes("inbox_file_bytes", json!({"id": ask.id, "file": file}))
        .await;
    assert_eq!(frames, 1);
    assert!(bytes == pdf, "the bytes read back differ");
    // Its answer, with a file of the user's sent in raw chunks.
    let handle = c
        .ok(
            "attach_open",
            json!({"owner": "draft", "name": "relu.txt", "size": 5}),
        )
        .await;
    let handle = handle.as_str().unwrap().to_string();
    let reply = c
        .call_body(
            "attach_chunk",
            json!({}),
            &[("x-handle", &handle)],
            b"relu.",
        )
        .await;
    assert!(
        matches!(reply, ToClient::Reply { error: None, .. }),
        "{reply:?}"
    );
    let joined = c.ok("attach_finish", json!({"handle": handle})).await;
    let answered = c
        .ok(
            "inbox_answer",
            json!({"id": ask.id, "answer": {"yes": true}, "files": [joined]}),
        )
        .await;
    assert_eq!(answered["state"], "answered");
    assert_eq!(c.ok("inbox_list", json!({})).await["open"], 0);
    // Opened on the core's machine: not at a distance yet.
    let id = c.next;
    c.next += 1;
    c.send(&ToServer::Call {
        id,
        cmd: "inbox_open_file".into(),
        args: json!({"id": ask.id, "file": file, "reveal": false})
            .as_object()
            .unwrap()
            .clone(),
        body: None,
        headers: Default::default(),
    })
    .await;
    let reply = c.reply_to(id, "inbox_open_file").await;
    assert_eq!(code_of(&reply), Some(codes::NOT_SERVED_YET), "{reply:?}");
    h.stop();
}

/// What Escouade puts in the box of its own (ESC-513, ESC-540) is served too: a remote client is told the box moved
/// when an agent proposes a scheduled task, reads its view, puts it off and back, accepts it from the box (the task
/// runs), and its counts are the core's. What the window sees of the box is counted on the core; « Enregistrer
/// sous… » is the core's machine's dialog, refused for now (`not-served-yet`).
#[tokio::test(flavor = "multi_thread")]
async fn a_remote_client_gets_what_escouade_puts_in_the_box_and_settles_it_there() {
    let (dir, h, api, token) = served("remote-inbox-views").await;
    h.core.settings.write().mcp_enabled = true;
    let mut c = Client::connect(&api, &token).await;
    c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let p = project(&mut c, &dir).await;
    let pid = p["id"].as_str().unwrap().to_string();
    // A scheduled task an agent made (ESC-647), waiting for the user's go-ahead: the decisions of before are no
    // source of the box any more (ESC-848).
    let made = h
        .core
        .scheduled_create_by(
            &pid,
            crate::scheduled::ScheduledDraft {
                title: Some("Trois échéances".into()),
                description: Some("Relis les échéances.".into()),
                rhythm: Some(crate::model::Rhythm {
                    kind: crate::model::RhythmKind::Cron,
                    cron: "0 18 * * *".into(),
                    ..Default::default()
                }),
                ..Default::default()
            },
            Some(crate::model::ScheduledAuthor {
                agent_id: "a-x".into(),
                agent_name: "Claude".into(),
                project_id: pid.clone(),
                ..Default::default()
            }),
        )
        .unwrap();
    c.until("the box moved", |m| {
        channel_data(m, 1).is_some_and(|d| d["type"] == "inbox" && d["projectId"] == pid.as_str())
    })
    .await;
    let views = c.ok("inbox_views", json!({"projectId": null})).await;
    let view = views["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["source"] == "scheduled" && v["projectId"] == pid.as_str())
        .unwrap_or_else(|| panic!("its view: {views}"))
        .clone();
    let key = view["key"].as_str().unwrap().to_string();
    let total = views["total"].as_u64().unwrap();
    assert!(total >= 1, "{views}");
    // « Plus tard »: out of the counts, its source alone; then back.
    let later = 4_102_444_800_000i64;
    c.ok("inbox_view_snooze", json!({"key": key, "until": later}))
        .await;
    let put_off = c.ok("inbox_views", json!({"projectId": pid})).await;
    assert_eq!(put_off["total"].as_u64().unwrap(), total - 1, "{put_off}");
    c.ok("inbox_view_snooze", json!({"key": key, "until": null}))
        .await;
    assert_eq!(
        c.ok("inbox_views", json!({"projectId": pid})).await["total"],
        total
    );
    // Accepted from the box: the task runs, the view is gone.
    c.ok(
        "inbox_view_act",
        json!({"key": key, "act": {"act": "accept"}}),
    )
    .await;
    assert!(!h.core.scheduled_view(&made.task.id).unwrap().task.awaiting);
    let views = c.ok("inbox_views", json!({"projectId": null})).await;
    assert!(
        !views["views"]
            .as_array()
            .unwrap()
            .iter()
            .any(|v| v["key"] == key.as_str()),
        "{views}"
    );
    // What the window sees of the box, counted on the core.
    c.ok("inbox_track", json!({"event": "compare"})).await;
    // « Enregistrer sous… »: the system's dialog of the core's machine, not at a distance yet.
    let id = c.next;
    c.next += 1;
    c.send(&ToServer::Call {
        id,
        cmd: "inbox_save_file".into(),
        args: json!({"id": "a-1", "file": "f-1"})
            .as_object()
            .unwrap()
            .clone(),
        body: None,
        headers: Default::default(),
    })
    .await;
    let reply = c.reply_to(id, "inbox_save_file").await;
    assert_eq!(code_of(&reply), Some(codes::NOT_SERVED_YET), "{reply:?}");
    h.stop();
}

// ---------- the bounded queue and the sessions, alone ----------

#[test]
fn the_events_of_a_slow_client_melt_into_a_re_read_and_a_terminal_s_dropped_output_is_said() {
    use crate::remoteapi::outbox::{Bounds, Lane, Outbox};
    let out = Outbox::new(Bounds {
        messages: 2,
        bytes: 1 << 20,
        hard_bytes: 2 << 20,
        stall: Duration::from_secs(60),
    });
    let rt = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()
        .unwrap();
    let text = |m: &Message| match m {
        Message::Text(t) => t.to_string(),
        Message::Binary(b) => format!("bin {}", b.len()),
        _ => String::new(),
    };
    out.push(Message::text("answer"), Lane::Control);
    for i in 0..10 {
        out.push(Message::text(format!("state {i}")), Lane::State);
    }
    out.push(Message::binary(vec![0; 10]), Lane::Term(7));
    // The answer is never dropped; the events melted into one re-read; the terminal's output dropped, and said.
    let mut sent = Vec::new();
    while out.waiting() > 0 {
        sent.push(text(&rt.block_on(out.next()).unwrap()));
    }
    assert_eq!(
        sent,
        ["answer", r#"{"t":"resync"}"#, r#"{"t":"gap","channel":7}"#]
    );
    assert!(out.dropped() >= 11, "{}", out.dropped());
    // Room again: the state is queued as it comes.
    out.push(Message::text("state 11"), Lane::State);
    assert_eq!(text(&rt.block_on(out.next()).unwrap()), "state 11");
    // Nothing read while something waits: stuck once its time is past; past the hard bound at once.
    out.push(Message::text("waiting"), Lane::Control);
    assert_eq!(out.stuck(std::time::Instant::now()), None);
    assert!(out
        .stuck(std::time::Instant::now() + Duration::from_secs(61))
        .is_some());
    out.push(Message::binary(vec![0; 3 << 20]), Lane::Control);
    assert_eq!(
        out.stuck(std::time::Instant::now()),
        Some("too much left unread")
    );
    assert!(rt.block_on(out.next()).is_none());
}

#[test]
fn a_session_keeps_its_terminals_within_its_bounds_and_is_forgotten_in_time() {
    use crate::remoteapi::sessions::{self, Sessions};
    use crate::termlog::{Replay, TermLog};
    let s = Sessions::default();
    let now = std::time::Instant::now();
    let (id, again) = s.open("phone", None, now);
    assert!(!again);
    for channel in 0..(sessions::MAX_CHANNELS as u32 + 10) {
        let log: Arc<dyn Replay> = TermLog::with_size(16, Box::new(|_: Vec<u8>| {}));
        s.bind(&id, channel, log);
    }
    assert_eq!(s.channels(&id), sessions::MAX_CHANNELS);
    assert!(s.find(&id, "phone", 0).is_none(), "the oldest let go");
    assert!(s.find(&id, "phone", 265).is_some());
    assert!(s.find(&id, "laptop", 265).is_none(), "another device's");
    s.leave(&id, now);
    // Taken again in time; a new one past it.
    assert_eq!(s.open("phone", Some(&id), now), (id.clone(), true));
    s.leave(&id, now);
    let later = now + sessions::KEPT + Duration::from_secs(1);
    let (fresh, again) = s.open("phone", Some(&id), later);
    assert!(!again && fresh != id);
    // A device's sessions bounded: the oldest without a connection let go.
    for _ in 0..(sessions::MAX_PER_DEVICE * 2) {
        let (x, _) = s.open("tablet", None, later);
        s.leave(&x, later);
    }
    assert!(s.len() <= sessions::MAX_PER_DEVICE + 1, "{}", s.len());
    s.forget_device("phone");
    assert!(s.find(&fresh, "phone", 0).is_none());
}

// The features (F-1, ESC-550): a client at a distance shows its core's switches, and switches them there.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_at_a_distance_reads_and_switches_the_features_of_its_core() {
    use crate::features::Feature;
    let (_dir, h, api, token) = served("remote-features").await;
    // Its core has the scheduled tasks off, the rest on (a new installation's are off until its assistant, F-2).
    {
        let mut s = h.core.settings.read().clone();
        let mut f = crate::features::Features::all(true);
        f.set(Feature::Scheduled, false);
        s.features = Some(f);
        h.core.save_settings(s).unwrap();
    }
    let mut c = Client::connect(&api, &token).await;
    let initial = c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    assert_eq!(initial["settings"]["features"]["scheduled"], json!(false));
    assert_eq!(initial["settings"]["features"]["kanban"], json!(true));
    // Switched back on from the client: the core has it on.
    let mut settings = initial["settings"].clone();
    settings["features"]["scheduled"] = json!(true);
    settings["features"]["voice"] = json!(false);
    // A client of before (ESC-848) still sends the Docs' switch: read, kept as it was, and serving nothing.
    settings["features"]["docs"] = json!(true);
    c.ok("save_settings", json!({ "settings": settings })).await;
    assert!(h.core.feature_on(Feature::Scheduled));
    assert_eq!(
        h.core.settings.read().features.as_ref().unwrap().docs,
        Some(true)
    );
    assert!(!h.core.feature_on(Feature::Voice));
    h.stop();
}

// The reservation of an account (ESC-564): a client at a distance sees the same lock as the window, and the core refuses
// it the gesture the policy forbids.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_at_a_distance_sees_the_reservation_locked_and_is_refused_the_gesture() {
    use escouade_policy::list::ACCOUNT_RESERVATION;
    let (_dir, h, api, token) = served("remote-reservation").await;
    {
        let mut s = h.core.settings.read().clone();
        s.accounts.push(crate::model::Account {
            id: "pro".into(),
            name: "Pro".into(),
            config_dir: _dir.join("claude-pro").to_string_lossy().into(),
            ..Default::default()
        });
        h.core.save_settings(s).unwrap();
    }
    let policy = |v: &str| crate::locks::Managed {
        values: [(
            ACCOUNT_RESERVATION.to_string(),
            (Value::String(v.into()), "test".to_string()),
        )]
        .into(),
        warnings: Vec::new(),
    };
    h.core.set_managed(policy("denied"));
    let mut c = Client::connect(&api, &token).await;
    let initial = c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let lock = &initial["locks"]["locks"][ACCOUNT_RESERVATION];
    assert_eq!(lock["value"], "denied", "{initial:#}");
    assert_eq!(lock["by"]["kind"], "device", "{lock}");
    // « Réserver Pro à ce projet » from the client: refused, said as the window says it.
    let mut pro = initial["settings"]["accounts"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == "pro")
        .unwrap()
        .clone();
    pro["projects"] = json!(["client"]);
    match c.call("account_update", json!({ "account": pro })).await {
        ToClient::Reply { error: Some(e), .. } => {
            assert!(e.to_string().contains("accounts.reservation"), "{e:?}")
        }
        other => panic!("not refused: {other:?}"),
    }
    // Changed while it is connected: the client is told the new lock.
    h.core.set_managed(policy("required"));
    c.until("the lock told to the client", |m| {
        channel_data(m, 1).is_some_and(|d| {
            d["type"] == "locks" && d["locks"]["locks"][ACCOUNT_RESERVATION]["value"] == "required"
        })
    })
    .await;
    // A setting of each project of a plugin imposed by the device (ESC-564): the client is told it as the window is.
    h.core.set_managed(crate::locks::Managed {
        values: [(
            escouade_policy::list::PLUGIN_PROJECT_SETTINGS.to_string(),
            (
                json!({ "dev.acme.ci": { "level": "strict" } }),
                "test".to_string(),
            ),
        )]
        .into(),
        warnings: Vec::new(),
    });
    c.until("the plugin's setting locked at the client", |m| {
        channel_data(m, 1).is_some_and(|d| {
            let l = &d["locks"]["locks"][escouade_policy::list::PLUGIN_PROJECT_SETTINGS];
            d["type"] == "locks"
                && l["value"]["dev.acme.ci"]["level"] == "strict"
                && l["by"]["kind"] == "device"
        })
    })
    .await;
    h.stop();
}

// ---------- who revokes, who pairs (SR1-02, SR1-10) ----------

/// A device paired with the code `code`, named `name`: it and its token (the server's answer to `Pair`), or the
/// refusal's code.
async fn pair(
    api: &RemoteApi,
    code: &str,
    name: &str,
) -> Result<(remoteapi::devices::Device, String), String> {
    let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(&ToServer::Pair {
        code: code.into(),
        name: name.into(),
        key: None,
        public_key: None,
        browser: None,
        desk: None,
        scope: None,
    })
    .await;
    match parse(&c.recv().await.expect("an answer to the pairing")) {
        Some(ToClient::Paired { device, token, .. }) => Ok((device, token)),
        Some(other) => Err(code_of(&other).unwrap_or("?").to_string()),
        None => Err("?".into()),
    }
}

fn id_of(api: &RemoteApi, name: &str) -> String {
    api.devices()
        .list()
        .into_iter()
        .find(|d| d.name == name)
        .unwrap_or_else(|| panic!("no device {name}"))
        .id
}

#[tokio::test(flavor = "multi_thread")]
async fn a_revocation_s_author_is_the_device_of_the_connection_never_a_name_it_gives() {
    let (_dir, h, api, token) = served("remote-revoker").await;
    let (owner, owner_token) = api.devices().add("PC du propriétaire").unwrap();
    let mut phone = Client::connect(&api, &token).await;
    // A name given besides the id is not read: the trace says the device that asked.
    let gone = phone
        .ok(
            "remote_device_revoke",
            json!({ "id": owner.id, "by": "Serveur (administrateur)" }),
        )
        .await;
    assert_eq!(gone, json!(true));
    let trace = api.devices().revoked(&owner_token).expect("a trace");
    assert_eq!(trace.by.as_deref(), Some("Téléphone"));
    let traces =
        std::fs::read_to_string(h.core.data.root().join(remoteapi::devices::REVOKED_FILE)).unwrap();
    assert!(!traces.contains("Serveur (administrateur)"), "{traces}");
    // The revoked one is told who it was.
    let (_, refused) = Client::hello(&api, VERSION, &owner_token).await;
    match refused {
        ToClient::Refused {
            revoked: Some(r), ..
        } => assert_eq!(r.by.as_deref(), Some("Téléphone")),
        other => panic!("{other:?}"),
    }
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_pairing_code_is_given_to_the_window_and_a_computer_and_refused_to_a_phone_by_its_scope()
{
    let (_dir, h, api, token) = served("remote-pair-code").await;
    // A phone (ESC-570): refused by its scope, before the command runs.
    let (_, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    let mut phone = Client::connect(&api, &phone_token).await;
    let refused = phone.call("remote_pair_code", json!({})).await;
    assert_eq!(code_of(&refused), Some(codes::SCOPE), "{refused:?}");
    assert!(remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_none());
    // A computer has one, and the device born of it was paired from it (a computer, as its code says).
    let mut laptop = Client::connect(&api, &token).await;
    let code = laptop.ok("remote_pair_code", json!({})).await;
    let (device, _) = pair(&api, code["code"].as_str().unwrap(), "Tablette")
        .await
        .unwrap();
    assert_eq!(
        device.paired_by.as_deref(),
        Some(id_of(&api, "Téléphone").as_str())
    );
    assert_eq!(device.scope, remoteapi::Scope::Computer);
    // The window has it, and the device born of it was paired from nothing but the window.
    let code = crate::commands::remote_pair_code(remoteapi::State::of_test(&h.core)).unwrap();
    let (device, _) = pair(&api, &code.code, "Portable").await.unwrap();
    assert_eq!(device.paired_by, None);
    h.stop();
}

/// The commands a phone may call (ESC-570, SR1-01): this list is the review of each; a command put in the scope
/// `phone` without it here fails, as one taken out.
const PHONE_COMMANDS: &[&str] = &[
    "agent_habits",
    "agent_launch",
    "answer_permission",
    "answer_question",
    "board_glance",
    "car_agents",
    // The call from the car (CAR-3): its voice session on the core, the phone's own device alone; hung up by it.
    "car_voice_close",
    // « Arrêter » under CarPlay (CAR-4): the reading of the phone's own call stops.
    "car_voice_interrupt",
    "car_voice_open",
    "clone_jobs",
    "clone_start",
    "conversation_page",
    "crash_resume",
    "device_car_state",
    "dismiss_crash",
    "folder_project",
    "fs_browse",
    "get_conversation",
    "inbox_answer",
    "inbox_delegate",
    "inbox_file",
    "inbox_file_bytes",
    "inbox_get",
    "inbox_list",
    "inbox_reopen",
    "inbox_seen",
    "inbox_snooze",
    "inbox_view_act",
    "inbox_view_reopen",
    "inbox_view_snooze",
    "inbox_views",
    "interrupt",
    "offline_state",
    // The notifications of the PWA (ESC-6): a browser's device alone, its own subscription, to a known service only.
    "push_web_state",
    "push_web_subscribe",
    "push_web_unsubscribe",
    "remote_image",
    // La relecture en direct (LR-6): the turn's list and a file's start, read only.
    "review_start",
    "review_turn",
    "search_conversations",
    "send_message",
    "sent_file_bytes",
    "space_glance",
    "subagent_transcript",
    "subscribe",
    "task_output",
    // The screen « Overseer d’équipe » (OE-4).
    "team_overseer_retry",
    "team_overseer_say",
    "team_overseer_thread",
    "team_overseer_undo",
    "team_overseer_withdraw",
    "ticket_approve",
    "ticket_create",
    "ticket_images",
    "ticket_reject",
    "ticket_resolve_conflict",
    "ticket_resume",
    "ticket_start",
];

#[test]
fn each_command_has_its_scope_and_a_phone_reaches_none_of_a_computer_s() {
    use remoteapi::Scope;
    let phone: BTreeSet<&str> = list::COMMANDS
        .iter()
        .filter(|c| c.scope == Scope::Phone)
        .map(|c| c.name)
        .collect();
    let wanted: BTreeSet<&str> = PHONE_COMMANDS.iter().copied().collect();
    assert_eq!(phone, wanted, "the commands of the scope `phone`");
    // A command refused at a distance is a computer's (the list's macro refuses it otherwise).
    for c in list::COMMANDS.iter().filter(|c| !c.class.served()) {
        assert_eq!(c.scope, Scope::Computer, "{}", c.name);
    }
    // The terminal, the files, the secrets, the plugins, the devices, the network, the settings: a computer's.
    for name in [
        "term_spawn",
        "term_write",
        "fs_write",
        "fs_read",
        "fs_tree",
        "fs_write_bytes",
        "plugin_set_secret",
        "plugin_secrets",
        "plugin_install",
        "plugin_remove",
        "remote_pair_code",
        "phone_pair_qr",
        "remote_devices",
        "remote_device_revoke",
        // The server's state and the end of its log (ESC-1).
        "server_overview",
        "server_logs",
        // The team's machine and its Overseer (ESC-34).
        "server_team_pair",
        "server_team_pair_answer",
        "server_team_pair_cancel",
        "server_team_overseer",
        "server_team_overseer_set",
        // The server's backup (ESC-35).
        "server_backup_start",
        "server_backup_read",
        "server_backup_end",
        // The server's restoration (ESC-78).
        "server_restore_check",
        "server_restore_start",
        "server_restore_write",
        "server_restore_finish",
        "server_restore_cancel",
        "server_restore_status",
        "phone_status",
        "phone_set",
        "phone_remove",
        "phone_rotate_key",
        // The private network (RP-4): the connectors, their codes, the lists of the projects.
        "private_network_status",
        "private_network_pair",
        "private_network_remove",
        "private_network_project",
        "private_network_set_project",
        "private_network_accept",
        "private_network_journal",
        "set_remote_control",
        "save_settings",
        "account_key",
        "create_project",
        "git_push",
    ] {
        let c = remoteapi::find(name).unwrap_or_else(|| panic!("no command {name}"));
        assert_eq!(c.scope, Scope::Computer, "{name}");
        assert!(!Scope::Phone.allows(c.scope), "{name}");
        assert!(Scope::Computer.allows(c.scope), "{name}");
    }
    // A device of before the scopes is a computer.
    let old: remoteapi::devices::Device =
        serde_json::from_value(json!({ "id": "a", "name": "Portable", "createdAt": 1 })).unwrap();
    assert_eq!(old.scope, Scope::Computer);
}

#[tokio::test(flavor = "multi_thread")]
async fn revoking_a_device_revokes_the_devices_paired_from_it_and_theirs_and_no_other() {
    let (_dir, h, api, token) = served("remote-cascade").await;
    let phone = id_of(&api, "Téléphone");
    let (_, owner_token) = api.devices().add("PC du propriétaire").unwrap();
    // A code asked by the phone (as a device « poste » will, MO-4): the tablet is paired from it, the laptop from the tablet.
    let code =
        remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), Some(&phone)).unwrap();
    let (tablet, tablet_token) = pair(&api, &code.text, "Tablette").await.unwrap();
    assert_eq!(tablet.paired_by.as_deref(), Some(phone.as_str()));
    let code =
        remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), Some(&tablet.id))
            .unwrap();
    let (laptop, laptop_token) = pair(&api, &code.text, "Portable").await.unwrap();
    assert_eq!(laptop.paired_by.as_deref(), Some(tablet.id.as_str()));
    let born: Vec<String> = api
        .devices()
        .born_of(&phone)
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(born, ["Tablette", "Portable"]);
    // Kept in the file, and shown: the window reads `pairedBy`.
    let mut owner = Client::connect(&api, &owner_token).await;
    let listed = owner.ok("remote_devices", json!({})).await;
    let of = |name: &str| {
        listed
            .as_array()
            .unwrap()
            .iter()
            .find(|d| d["name"] == name)
            .cloned()
            .unwrap()
    };
    assert_eq!(of("Portable")["pairedBy"], json!(tablet.id));
    assert!(of("Téléphone").get("pairedBy").is_none());

    // The phone revoked: the devices born of it go with it, their connections closed; the owner's stays.
    let mut connected = Client::connect(&api, &laptop_token).await;
    assert!(api.revoke(&phone).unwrap());
    assert!(
        connected.closed().await,
        "a device born of the revoked one stays connected"
    );
    for presented in [&token, &tablet_token, &laptop_token] {
        let (_, refused) = Client::hello(&api, VERSION, presented).await;
        assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    }
    let left: Vec<String> = api.devices().list().into_iter().map(|d| d.name).collect();
    assert_eq!(left, ["PC du propriétaire"]);
    assert!(owner.ok("closed_projects", json!({})).await.is_array());
    // Each has its trace: told « revoked » rather than « unknown ».
    for presented in [&tablet_token, &laptop_token] {
        assert!(api.devices().revoked(presented).is_some());
    }
    h.stop();
}

/// The phone paired the tablet, the tablet the laptop: their ids and tokens (`served`'s phone, its token).
async fn a_line_of_three(
    api: &RemoteApi,
    h: &Headless,
) -> (
    String,
    remoteapi::devices::Device,
    String,
    remoteapi::devices::Device,
    String,
) {
    let phone = id_of(api, "Téléphone");
    let code =
        remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), Some(&phone)).unwrap();
    let (tablet, tablet_token) = pair(api, &code.text, "Tablette").await.unwrap();
    let code =
        remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), Some(&tablet.id))
            .unwrap();
    let (laptop, laptop_token) = pair(api, &code.text, "Portable").await.unwrap();
    (phone, tablet, tablet_token, laptop, laptop_token)
}

/// ESC-892: a device that forgets the server of itself (`Unpair` with its own token, « Oublier ce serveur », an espace
/// removed in the app) goes alone: the devices paired from it stay paired, and the revoked journal holds it alone.
/// SR8G-01: they stay of its line: their `paired_by` still names it, and the list shows it, gone (`leftAt`).
#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_forgets_the_server_goes_alone_and_the_devices_paired_from_it_stay_of_its_line(
) {
    let (_dir, h, api, token) = served("remote-unpair-alone").await;
    let (phone, tablet, tablet_token, laptop, laptop_token) = a_line_of_three(&api, &h).await;
    let (_, owner_token) = api.devices().add("PC du propriétaire").unwrap();
    let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(&ToServer::Unpair {
        token: token.clone(),
    })
    .await;
    let a = parse(&c.recv().await.expect("an answer")).unwrap();
    assert!(matches!(a, ToClient::Unpaired {}), "{a:?}");

    assert!(!api.devices().holds(&phone));
    let left = api.devices().list();
    let names: Vec<&str> = left.iter().map(|d| d.name.as_str()).collect();
    assert_eq!(names, ["Tablette", "Portable", "PC du propriétaire"]);
    let of = |id: &str| left.iter().find(|d| d.id == id).unwrap().clone();
    assert_eq!(
        of(&tablet.id).paired_by.as_deref(),
        Some(phone.as_str()),
        "the tablet is still born of the phone gone"
    );
    assert_eq!(
        of(&laptop.id).paired_by.as_deref(),
        Some(tablet.id.as_str())
    );
    // The journal of the revoked: the phone alone, by itself.
    let trace = api.devices().revoked(&token).expect("the phone's trace");
    assert_eq!(trace.device, "Téléphone");
    assert_eq!(trace.by.as_deref(), Some("Téléphone"));
    for presented in [&tablet_token, &laptop_token] {
        assert!(api.devices().revoked(presented).is_none());
        let (_, welcome) = Client::hello(&api, VERSION, presented).await;
        assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    }
    let traces: Vec<serde_json::Value> = serde_json::from_slice(
        &std::fs::read(h.core.data.root().join(remoteapi::devices::REVOKED_FILE)).unwrap(),
    )
    .unwrap();
    assert_eq!(traces.len(), 1, "{traces:?}");
    // What the window lists: the phone gone too, said so, for the devices born of it.
    let mut owner = Client::connect(&api, &owner_token).await;
    let listed = owner.ok("remote_devices", json!({})).await;
    let gone = listed
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == json!(phone))
        .cloned()
        .expect("the phone gone is listed for the devices born of it");
    assert_eq!(gone["name"], json!("Téléphone"));
    assert!(gone["leftAt"].is_i64(), "{gone}");
    // Gone, it connects no more, whatever the list says.
    let (_, refused) = Client::hello(&api, VERSION, &token).await;
    assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    h.stop();
}

/// ESC-971 (SR8G-01): a device that leaves of itself is told to the other computers, by the events of the state every
/// client reads: its name, its id (what « Retirer ce qui est né de lui » removes) and the devices born of it that stay.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_that_leaves_of_itself_is_told_to_the_others_with_what_was_born_of_it() {
    let (_dir, h, api, token) = served("remote-leave-told").await;
    let (phone, _tablet, _, laptop, laptop_token) = a_line_of_three(&api, &h).await;
    let events = Arc::new(parking_lot::Mutex::new(Vec::<crate::model::UiEvent>::new()));
    let sink = events.clone();
    h.core.hub.subscribe(Box::new(move |e| sink.lock().push(e)));
    let told = || -> Vec<(String, String, Vec<String>)> {
        events
            .lock()
            .iter()
            .filter_map(|e| match e {
                crate::model::UiEvent::DeviceLeft { device, name, kept } => {
                    Some((device.clone(), name.clone(), kept.clone()))
                }
                _ => None,
            })
            .collect()
    };
    // « Oublier ce serveur » from the phone itself: told, with the two devices born of it.
    let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(&ToServer::Unpair { token }).await;
    let a = parse(&c.recv().await.expect("an answer")).unwrap();
    assert!(matches!(a, ToClient::Unpaired {}), "{a:?}");
    assert_eq!(
        told(),
        [(
            phone.clone(),
            "Téléphone".to_string(),
            vec!["Tablette".to_string(), "Portable".to_string()]
        )]
    );
    // As the window reads it: `deviceLeft`, its fields in camelCase.
    let json = serde_json::to_value(crate::model::UiEvent::DeviceLeft {
        device: phone,
        name: "Téléphone".into(),
        kept: vec!["Tablette".into()],
    })
    .unwrap();
    assert_eq!(json["type"], json!("deviceLeft"));
    assert_eq!(json["kept"], json!(["Tablette"]));
    // The last of the line leaves too: told, nothing born of it.
    let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(&ToServer::Unpair {
        token: laptop_token,
    })
    .await;
    let a = parse(&c.recv().await.expect("an answer")).unwrap();
    assert!(matches!(a, ToClient::Unpaired {}), "{a:?}");
    let all = told();
    assert_eq!(all.len(), 2, "{all:?}");
    assert_eq!(
        all[1],
        (laptop.id.clone(), "Portable".to_string(), Vec::new())
    );
    // Revoked by another, a device is not « gone of itself »: nothing told.
    let (other, _) = api.devices().add("Autre").unwrap();
    assert!(api.revoke(&other.id).unwrap());
    assert_eq!(told().len(), 2);
    h.stop();
}

/// SR8G-01: the cascade holds when a device leaves of itself first. Revoking it then (the window, the console) takes
/// the devices born of it, their connections closed; and so does revoking what paired it.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_gone_of_itself_still_takes_with_its_revocation_the_devices_born_of_it() {
    let (_dir, h, api, _token) = served("remote-leave-cascade").await;
    let (phone, tablet, tablet_token, laptop, laptop_token) = a_line_of_three(&api, &h).await;
    let (_, owner_token) = api.devices().add("PC du propriétaire").unwrap();
    // The tablet leaves of itself: the laptop stays, born of it.
    let gone = api.devices().leave(&tablet.id, Some("Tablette")).unwrap();
    assert_eq!(gone.map(|d| d.name).as_deref(), Some("Tablette"));
    assert_eq!(
        api.devices()
            .get(&laptop.id)
            .expect("the laptop stays")
            .paired_by
            .as_deref(),
        Some(tablet.id.as_str())
    );
    assert_eq!(
        api.devices()
            .born_of(&phone)
            .into_iter()
            .map(|d| d.name)
            .collect::<Vec<_>>(),
        ["Portable"],
        "the phone's line goes through the tablet gone"
    );
    assert!(api.devices().leave("nobody", None).unwrap().is_none());
    // The tablet revoked, gone already: the laptop goes, its connection closed.
    let mut connected = Client::connect(&api, &laptop_token).await;
    assert!(api.revoke(&tablet.id).unwrap());
    assert!(
        connected.closed().await,
        "a device born of one gone of itself stays connected"
    );
    let (_, refused) = Client::hello(&api, VERSION, &laptop_token).await;
    assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    assert!(api.devices().revoked(&laptop_token).is_some());
    assert!(api.devices().revoked(&tablet_token).is_some());
    // Its line is over: the tablet is listed no more.
    let mut owner = Client::connect(&api, &owner_token).await;
    let listed = owner.ok("remote_devices", json!({})).await;
    let names: Vec<&str> = listed
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|d| d["name"].as_str())
        .collect();
    assert_eq!(names, ["Téléphone", "PC du propriétaire"]);
    h.stop();
}

/// SR8G-01: revoked from above (what paired the device gone), the cascade goes through it.
#[tokio::test(flavor = "multi_thread")]
async fn revoking_what_paired_a_device_gone_of_itself_takes_the_devices_born_of_it() {
    let (_dir, h, api, token) = served("remote-leave-above").await;
    let (phone, tablet, _, laptop, laptop_token) = a_line_of_three(&api, &h).await;
    api.devices().leave(&tablet.id, Some("Tablette")).unwrap();
    assert!(api.devices().holds(&laptop.id));
    assert!(api.revoke(&phone).unwrap());
    for presented in [&token, &laptop_token] {
        let (_, refused) = Client::hello(&api, VERSION, presented).await;
        assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    }
    assert!(api.devices().list().is_empty());
    assert!(
        api.devices().shown().is_empty(),
        "no line left: nothing gone is listed"
    );
    h.stop();
}

/// SR8G-01: a device gone of itself with nothing born of it is not listed: only a line keeps it.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_gone_of_itself_with_nothing_born_of_it_is_not_listed() {
    let (_dir, h, api, _token) = served("remote-leave-alone").await;
    let (_phone, _tablet, _, laptop, _) = a_line_of_three(&api, &h).await;
    api.devices().leave(&laptop.id, Some("Portable")).unwrap();
    let shown: Vec<String> = api.devices().shown().into_iter().map(|d| d.name).collect();
    assert_eq!(shown, ["Téléphone", "Tablette"]);
    // Read again by another process: the same.
    let devices = remoteapi::devices::Devices::load(&h.core.data, h.core.secrets.clone());
    let shown: Vec<String> = devices.shown().into_iter().map(|d| d.name).collect();
    assert_eq!(shown, ["Téléphone", "Tablette"]);
    h.stop();
}

/// ESC-892: revoked by another device (Réglages › Appareils › Révoquer, `revoke_by`), a device still takes with it the
/// devices paired from it, each trace saying who revoked it.
#[tokio::test(flavor = "multi_thread")]
async fn revoked_by_another_device_a_device_still_takes_the_devices_paired_from_it() {
    let (_dir, h, api, token) = served("remote-revoke-by-cascade").await;
    let (phone, _, tablet_token, _, laptop_token) = a_line_of_three(&api, &h).await;
    let (_, owner_token) = api.devices().add("PC du propriétaire").unwrap();
    let born: Vec<String> = api
        .devices()
        .born_of(&phone)
        .into_iter()
        .map(|d| d.name)
        .collect();
    assert_eq!(born, ["Tablette", "Portable"]);
    assert!(api
        .devices()
        .revoke_by(&phone, Some("PC du propriétaire"))
        .unwrap());
    let left: Vec<String> = api.devices().list().into_iter().map(|d| d.name).collect();
    assert_eq!(left, ["PC du propriétaire"]);
    for presented in [&token, &tablet_token, &laptop_token] {
        let trace = api.devices().revoked(presented).expect("a trace");
        assert_eq!(trace.by.as_deref(), Some("PC du propriétaire"));
    }
    assert!(api.devices().revoked(&owner_token).is_none());
    h.stop();
}

/// ESC-892: a loop in `paired_by` (a file written by hand, or of before) does not stop a device leaving, nor its line
/// being revoked: the walk stops at the loop.
#[tokio::test(flavor = "multi_thread")]
async fn a_loop_in_paired_by_does_not_stop_a_device_leaving() {
    let (_dir, h, api, _token) = served("remote-leave-loop").await;
    let (phone, tablet, _, laptop, _) = a_line_of_three(&api, &h).await;
    // The phone said paired from the laptop: phone → tablet → laptop → phone.
    let file = h.core.data.root().join(remoteapi::devices::FILE);
    let mut all: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for d in all.iter_mut().filter(|d| d["id"] == json!(phone)) {
        d["pairedBy"] = json!(laptop.id);
    }
    std::fs::write(&file, serde_json::to_vec_pretty(&all).unwrap()).unwrap();
    let devices = remoteapi::devices::Devices::load(&h.core.data, h.core.secrets.clone());
    assert_eq!(
        devices.get(&phone).unwrap().paired_by.as_deref(),
        Some(laptop.id.as_str())
    );
    let gone = devices.leave(&phone, Some("Téléphone")).unwrap();
    assert_eq!(gone.map(|d| d.id), Some(phone.clone()));
    let tablet_now = devices.get(&tablet.id).expect("the tablet stays");
    assert_eq!(tablet_now.paired_by.as_deref(), Some(phone.as_str()));
    let laptop_now = devices.get(&laptop.id).expect("the laptop stays");
    assert_eq!(laptop_now.paired_by.as_deref(), Some(tablet.id.as_str()));
    // A device said paired from itself leaves as well.
    let mut all: Vec<serde_json::Value> =
        serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
    for d in all.iter_mut().filter(|d| d["id"] == json!(laptop.id)) {
        d["pairedBy"] = json!(laptop.id);
    }
    std::fs::write(&file, serde_json::to_vec_pretty(&all).unwrap()).unwrap();
    let devices = remoteapi::devices::Devices::load(&h.core.data, h.core.secrets.clone());
    assert!(devices.leave(&laptop.id, None).unwrap().is_some());
    assert_eq!(
        devices
            .list()
            .into_iter()
            .map(|d| d.name)
            .collect::<Vec<_>>(),
        ["Tablette"]
    );
    // The phone gone revoked: its line, through the loop, ends.
    assert!(devices.revoke(&phone).unwrap());
    assert!(devices.list().is_empty());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_code_asked_by_a_device_revoked_since_pairs_no_device() {
    let (_dir, h, api, _token) = served("remote-orphan-code").await;
    let phone = id_of(&api, "Téléphone");
    let code =
        remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), Some(&phone)).unwrap();
    assert!(api.revoke(&phone).unwrap());
    assert_eq!(
        pair(&api, &code.text, "Intrus").await.unwrap_err(),
        codes::PAIRING
    );
    assert!(api.devices().list().is_empty());
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_window_s_revocation_is_signed_by_the_window_and_takes_the_devices_born_of_it() {
    let (_dir, h, api, token) = served("remote-window-revoke").await;
    let phone = id_of(&api, "Téléphone");
    let code =
        remoteapi::pairing::create_by(&h.core.data, crate::model::now_ms(), Some(&phone)).unwrap();
    let (_, tablet_token) = pair(&api, &code.text, "Tablette").await.unwrap();
    assert!(crate::commands::remote_device_revoke(
        remoteapi::State::of_test(&h.core),
        phone.clone()
    )
    .unwrap());
    let window = tr!("la fenêtre d’Escouade", "Escouade’s window");
    for presented in [&token, &tablet_token] {
        let trace = api.devices().revoked(presented).expect("a trace");
        assert_eq!(trace.by.as_deref(), Some(window.as_str()));
    }
    // The API reads the file again: they are put out.
    wait("the devices revoked by the window put out", || {
        api.devices().refresh();
        api.devices().list().is_empty()
    })
    .await;
    h.stop();
}

// ---------- what the audit of OshOEz's server found, in ours (ESC-654) ----------

/// The server's answer to `Pair` with `code`, from the loopback.
async fn pair_answer(api: &RemoteApi, code: &str) -> ToClient {
    let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(&ToServer::Pair {
        code: code.into(),
        name: "Tablette".into(),
        key: None,
        public_key: None,
        browser: None,
        desk: None,
        scope: None,
    })
    .await;
    parse(&c.recv().await.expect("an answer to the pairing")).expect("a message of the protocol")
}

/// The server's answer to `Pair` with `code`, from the machine `from` of the tailnet (another source than the loopback).
async fn pair_from(api: &Arc<RemoteApi>, from: std::net::IpAddr, code: &str) -> ToClient {
    let host = "100.100.7.1";
    let (near, far) = tokio::io::duplex(1 << 16);
    assert!(api.serve_stream_from(
        Box::new(far),
        crate::remoteapi::server::Via::Tailscale(Arc::new(vec![host.to_string()])),
        Some(from),
    ));
    let req = format!("ws://{host}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    let (mut ws, _) = tokio_tungstenite::client_async(req, near).await.unwrap();
    ws.send(Message::text(
        serde_json::to_string(&ToServer::Pair {
            code: code.into(),
            name: "Tablette".into(),
            key: None,
            public_key: None,
            browser: None,
            desk: None,
            scope: None,
        })
        .unwrap(),
    ))
    .await
    .unwrap();
    loop {
        match tokio::time::timeout(Duration::from_secs(30), ws.next()).await {
            Ok(Some(Ok(m))) => {
                if let Some(answer) = parse(&m) {
                    return answer;
                }
            }
            other => panic!("no answer to the pairing: {other:?}"),
        }
    }
}

fn reason_of(answer: &ToClient) -> Option<&str> {
    match answer {
        ToClient::Refused { reason, .. } => reason.as_deref(),
        _ => None,
    }
}

/// A code that is not the one that waits.
fn wrong_for(code: &str) -> &'static str {
    if code.starts_with('A') {
        "BBBB-BBBB"
    } else {
        "AAAA-AAAA"
    }
}

/// Point 1 of the audit (« Pairing cancelled by five wrong codes from any unauthenticated peer »): five wrong codes,
/// from anyone who reaches the API, once ended the code that waited. A wrong code is refused, the code waits on.
#[tokio::test(flavor = "multi_thread")]
async fn wrong_pairing_codes_never_end_the_code_that_waits() {
    let (_dir, h, api, _token) = served("remote-pair-wrong").await;
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    for _ in 0..8 {
        let answer = pair_answer(&api, wrong_for(&code.text)).await;
        assert_eq!(code_of(&answer), Some(codes::PAIRING), "{answer:?}");
        assert_eq!(reason_of(&answer), Some("wrong"), "{answer:?}");
    }
    let answer = pair_answer(&api, &code.text).await;
    assert!(matches!(answer, ToClient::Paired { .. }), "{answer:?}");
    h.stop();
}

/// Past its failures of a minute, a source's codes are refused unread (no guessing from there), the code waiting on
/// for another source; past the wrong codes of a minute in all, any code is refused unread, and still waits.
#[tokio::test(flavor = "multi_thread")]
async fn past_its_failures_a_source_s_codes_are_refused_unread_and_the_code_waits_on() {
    let limits = crate::remoteapi::server::Limits {
        failures_per_minute: 3,
        ..Default::default()
    };
    let (_dir, h, api, _token) = served_within("remote-pair-source", limits).await;
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    for _ in 0..3 {
        let answer = pair_answer(&api, wrong_for(&code.text)).await;
        assert_eq!(reason_of(&answer), Some("wrong"), "{answer:?}");
    }
    // The right code, from the loopback: refused unread, « wait ».
    let answer = pair_answer(&api, &code.text).await;
    assert_eq!(code_of(&answer), Some(codes::PAIRING), "{answer:?}");
    assert_eq!(reason_of(&answer), Some("wait"), "{answer:?}");
    assert!(remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_some());
    // From a machine of the tailnet: its own count, the code paired.
    let answer = pair_from(&api, "100.100.7.9".parse().unwrap(), &code.text).await;
    assert!(matches!(answer, ToClient::Paired { .. }), "{answer:?}");
    h.stop();

    let limits = crate::remoteapi::server::Limits {
        pairing_per_minute: 2,
        ..Default::default()
    };
    let (_dir, h, api, _token) = served_within("remote-pair-all", limits).await;
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    for from in ["100.100.7.2", "100.100.7.3"] {
        let answer = pair_from(&api, from.parse().unwrap(), wrong_for(&code.text)).await;
        assert_eq!(reason_of(&answer), Some("wrong"), "{answer:?}");
    }
    let answer = pair_from(&api, "100.100.7.4".parse().unwrap(), &code.text).await;
    assert_eq!(reason_of(&answer), Some("wait"), "{answer:?}");
    assert!(remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_some());
    h.stop();
}

/// Point 2 (« connexions prises »), before the handshake: connections that say nothing once held every place of a
/// handshake under way, for 20 s each and again, and turned the owner away (and a pairing, and a revocation from another
/// device). The oldest is let go for the newest: one that says nothing never holds the door.
#[tokio::test(flavor = "multi_thread")]
async fn handshakes_that_say_nothing_never_keep_the_door_shut() {
    let (_dir, h, api, token) = served("remote-silent").await;
    let pending = crate::remoteapi::server::Limits::default().pending;
    let mut silent = Vec::new();
    for _ in 0..pending * 2 {
        silent.push(tokio::net::TcpStream::connect(api.addr()).await.unwrap());
    }
    tokio::time::sleep(Duration::from_millis(500)).await;
    let _owner = Client::connect(&api, &token).await;
    assert!(
        api.counts()
            .turned_away
            .load(std::sync::atomic::Ordering::Relaxed)
            >= pending as u64,
        "the silent ones were let go"
    );
    drop(silent);
    h.stop();
}

/// Point 2, after the handshake: when every place is taken, a device that has no connection still finds one of the
/// places kept for it, to revoke the device that took them; a second connection of its own has none.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_not_connected_finds_a_place_kept_for_it_and_revokes_the_one_that_took_them() {
    let limits = crate::remoteapi::server::Limits {
        per_device: 2,
        total: 2,
        ..Default::default()
    };
    let (_dir, h, api, token) = served_within("remote-reserve", limits).await;
    let phone = id_of(&api, "Téléphone");
    let mut a = Client::connect(&api, &token).await;
    let mut b = Client::connect(&api, &token).await;
    let (_, laptop) = api.devices().add("Portable").unwrap();
    let mut owner = Client::connect(&api, &laptop).await;
    let (mut second, refused) = Client::hello(&api, VERSION, &laptop).await;
    assert_eq!(code_of(&refused), Some(codes::TOO_MANY), "{refused:?}");
    assert!(second.closed().await);
    assert_eq!(
        owner
            .ok("remote_device_revoke", json!({ "id": phone }))
            .await,
        json!(true)
    );
    assert!(a.closed().await);
    assert!(b.closed().await);
    h.stop();
}

/// The call `cmd` of `key` sent, its answer not awaited.
async fn send_call(c: &mut Client, cmd: &str, key: &str) {
    let id = c.next;
    c.next += 1;
    c.send(&ToServer::Call {
        id,
        cmd: cmd.into(),
        args: json!({ "key": key }).as_object().unwrap().clone(),
        body: None,
        headers: Default::default(),
    })
    .await;
}

/// A call that never ends (`__test_hang`) and two blocking calls on one lane (`__test_hold`, the second waiting behind
/// the first), started.
async fn calls_that_never_end(c: &mut Client, key: &str) -> (String, String) {
    use crate::remoteapi::test_commands::seen;
    let (hang, hold) = (format!("{key}-hang"), format!("{key}-hold"));
    send_call(c, "__test_hang", &hang).await;
    send_call(c, "__test_hold", &hold).await;
    send_call(c, "__test_hold", &hold).await;
    wait("the calls started", || {
        seen(&hang).hang_started == 1 && seen(&hold).hold_ran == 1
    })
    .await;
    (hang, hold)
}

/// What became of them once their connection ended: the future let go, the call waiting behind the blocking one never
/// run, even once the blocking one ends.
async fn let_go(hang: &str, hold: &str) {
    use crate::remoteapi::test_commands::{release, seen};
    wait("the call that never ends let go", || {
        seen(hang).hang_dropped == 1
    })
    .await;
    release(hold);
    tokio::time::sleep(Duration::from_millis(800)).await;
    assert_eq!(seen(hold).hold_ran, 1, "a call of a connection gone ran");
}

/// Point 3 (« A call that never returns keeps its global call permit and lane for good »): in ours, the places of the
/// calls are the connection's and go with it, but a call that never ends ran on, and the calls that waited behind it on
/// its lane ran once it ended, for a client gone. Let go when the connection closes.
#[tokio::test(flavor = "multi_thread")]
async fn a_call_that_never_ends_is_let_go_when_its_connection_closes() {
    let (_dir, h, api, token) = served("remote-hang-close").await;
    let mut c = Client::connect(&api, &token).await;
    let (hang, hold) = calls_that_never_end(&mut c, "close").await;
    c.ws.close(None).await.unwrap();
    drop(c);
    wait("the client gone", || api.clients() == 0).await;
    let_go(&hang, &hold).await;
    h.stop();
}

/// Point 4 (« Revoking a device does not cut its in-flight or queued file transfers »): in ours the transfers are calls
/// of its connections (raw bodies, `fs_read_bytes`), closed with them; what they had under way and waiting is let go too.
#[tokio::test(flavor = "multi_thread")]
async fn revoking_a_device_lets_go_of_its_calls_under_way_and_waiting() {
    let (_dir, h, api, token) = served("remote-hang-revoke").await;
    let phone = id_of(&api, "Téléphone");
    let mut c = Client::connect(&api, &token).await;
    let mut idle = Client::connect(&api, &token).await;
    let (hang, hold) = calls_that_never_end(&mut c, "revoke").await;
    assert!(api.revoke(&phone).unwrap());
    assert!(c.closed().await);
    assert!(
        idle.closed().await,
        "an idle connection of the device revoked"
    );
    let_go(&hang, &hold).await;
    h.stop();
}

/// Point 5 (« Proxy password kept in proxy_password_in_file is serialized to every paired device in InitialState »):
/// the password of the proxy goes to a client at a distance in no field but the proxy's address, and there only while
/// the settings themselves write it in the address (before SEC-10, ESC-595, the window edited the address whole).
/// `proxyPasswordInFile` comes with ESC-595 (main): set by its name here, ignored before it, it must never be sent.
#[tokio::test(flavor = "multi_thread")]
async fn the_state_a_remote_client_gets_never_holds_the_proxy_s_password_apart_from_its_address() {
    let (_dir, h, api, token) = served("remote-proxy-secret").await;
    let secret = "S3cr3t-Corp-Pw";
    let url = format!("http://ada:{secret}@proxy.corp:3128");
    let mut v = serde_json::to_value(&*h.core.settings.read()).unwrap();
    v["proxyUrl"] = json!(url);
    v["proxyPasswordInFile"] = json!(secret);
    let settings = serde_json::from_value(v).unwrap();
    *h.core.settings.write() = settings;
    // What the settings write of their address, by themselves.
    let written = serde_json::to_value(&*h.core.settings.read()).unwrap()["proxyUrl"]
        .as_str()
        .unwrap_or("")
        .contains(secret);
    let mut c = Client::connect(&api, &token).await;
    let mut initial = c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let address = initial["settings"]["proxyUrl"].take();
    assert_eq!(
        address.as_str().unwrap_or("").contains(secret),
        written,
        "{address}"
    );
    assert!(
        !initial.to_string().contains(secret),
        "the proxy's password in the state of a client at a distance"
    );
    h.stop();
}

// ---------- the failures counted by source, the origins by way (SR1-04, SR1-09, ESC-631) ----------

type Handed = tokio_tungstenite::WebSocketStream<tokio::io::DuplexStream>;

/// A connection handed to the API from `via` and the address `from`, with the `Host` `host` and the headers `headers`:
/// the WebSocket opened, or the HTTP status that refused it.
async fn handed(
    api: &Arc<RemoteApi>,
    via: Via,
    from: Option<IpAddr>,
    host: &str,
    headers: &[(&'static str, &str)],
) -> Result<Handed, String> {
    let (near, far) = tokio::io::duplex(1 << 16);
    assert!(api.serve_stream_from(Box::new(far), via, from));
    let mut req = format!("ws://{host}{}", proto::PATH)
        .into_client_request()
        .unwrap();
    for (name, value) in headers {
        req.headers_mut().append(*name, value.parse().unwrap());
    }
    tokio_tungstenite::client_async(req, near)
        .await
        .map(|(ws, _)| ws)
        .map_err(|e| match e {
            tokio_tungstenite::tungstenite::Error::Http(resp) => {
                format!("HTTP {}", resp.status().as_u16())
            }
            other => other.to_string(),
        })
}

/// The server's first answer to `m` on `ws`.
async fn answer(ws: &mut Handed, m: &ToServer) -> ToClient {
    ws.send(Message::text(serde_json::to_string(m).unwrap()))
        .await
        .unwrap();
    loop {
        match tokio::time::timeout(Duration::from_secs(30), ws.next()).await {
            Ok(Some(Ok(m))) => {
                if let Some(answer) = parse(&m) {
                    return answer;
                }
            }
            other => panic!("no answer: {other:?}"),
        }
    }
}

fn pair_message(code: &str) -> ToServer {
    ToServer::Pair {
        code: code.into(),
        name: "Tablette".into(),
        key: None,
        public_key: None,
        browser: None,
        desk: None,
        scope: None,
    }
}

fn hello_message(token: &str) -> ToServer {
    ToServer::Hello {
        version: VERSION.into(),
        token: token.into(),
        session: None,
        protocol: None,
        min_protocol: None,
    }
}

fn tailscale() -> Via {
    Via::Tailscale(Arc::new(vec!["100.100.7.1".to_string()]))
}

fn ip(text: &str) -> Option<IpAddr> {
    Some(text.parse().unwrap())
}

/// A peer of the phone's tunnel, as the tests make one: bound to a device once paired.
struct FakePeer {
    name: &'static str,
    device: parking_lot::Mutex<Option<String>>,
}

impl FakePeer {
    fn via(name: &'static str) -> (Arc<FakePeer>, Via) {
        let peer = Arc::new(FakePeer {
            name,
            device: parking_lot::Mutex::new(None),
        });
        (peer.clone(), Via::Tunnel(peer))
    }
}

impl crate::remoteapi::server::TunnelPeer for FakePeer {
    fn hosts(&self) -> Vec<String> {
        vec!["10.77.0.1".to_string()]
    }
    fn device(&self) -> Option<String> {
        self.device.lock().clone()
    }
    fn paired(&self, device: &str) {
        *self.device.lock() = Some(device.to_string());
    }
    fn label(&self) -> String {
        self.name.to_string()
    }
}

/// SR1-04: the failures of others, through Tailscale, the network of `--listen` or another peer of the tunnel, never
/// shut the door on the owner's loopback nor on a peer of the tunnel bound to its device, whatever their number.
#[tokio::test(flavor = "multi_thread")]
async fn the_failures_of_others_never_shut_out_the_owner_nor_a_bound_peer() {
    let limits = crate::remoteapi::server::Limits {
        failures_per_minute: 3,
        pairing_per_minute: 4,
        ..Default::default()
    };
    let (_dir, h, api, token) = served_within("remote-others", limits).await;
    // A phone paired through its peer of the tunnel: the peer is bound to it.
    let (bound, through_bound) = FakePeer::via("pixel");
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let mut ws = handed(&api, through_bound.clone(), None, "10.77.0.1", &[])
        .await
        .unwrap();
    let ToClient::Paired { token: phone, .. } = answer(&mut ws, &pair_message(&code.text)).await
    else {
        panic!("paired through the tunnel")
    };
    assert!(bound.device.lock().is_some());
    // Strangers everywhere, past every bound: wrong tokens and wrong codes from Tailscale, the network of `--listen`
    // and another peer of the tunnel.
    let (_stranger, through_stranger) = FakePeer::via("stranger");
    remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    for i in 0..8u8 {
        let tailnet = format!("100.100.8.{i}");
        let ways = [
            (tailscale(), ip(&tailnet), "100.100.7.1"),
            (Via::Loopback, ip("172.18.0.9"), "127.0.0.1"),
            (through_stranger.clone(), None, "10.77.0.1"),
        ];
        for (via, from, host) in ways {
            let mut ws = handed(&api, via, from, host, &[]).await.unwrap();
            let m = if i % 2 == 0 {
                hello_message("not-a-token")
            } else {
                pair_message("AAAA-AAAA")
            };
            let a = answer(&mut ws, &m).await;
            assert!(matches!(a, ToClient::Refused { .. }), "{a:?}");
        }
    }
    // The owner on the loopback, and the bound peer with its own token: welcome.
    let _owner = Client::connect(&api, &token).await;
    let mut ws = handed(&api, through_bound, None, "10.77.0.1", &[])
        .await
        .unwrap();
    let welcome = answer(&mut ws, &hello_message(&phone)).await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    h.stop();
}

/// SR1-04: past the wrong codes of a minute from elsewhere in all (the bound that keeps a guess out of reach, whatever
/// the number of sources), the codes from elsewhere are refused unread, never this machine's: the user still pairs
/// from the server itself or through a tunnel, and the window is told.
#[tokio::test(flavor = "multi_thread")]
async fn wrong_codes_from_elsewhere_never_refuse_those_of_this_machine() {
    let limits = crate::remoteapi::server::Limits {
        pairing_per_minute: 3,
        ..Default::default()
    };
    let (_dir, h, api, _token) = served_within("remote-pair-here", limits).await;
    let events = Arc::new(parking_lot::Mutex::new(Vec::<crate::model::UiEvent>::new()));
    let sink = events.clone();
    h.core.hub.subscribe(Box::new(move |e| sink.lock().push(e)));
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    for from in ["100.100.9.1", "100.100.9.2", "100.100.9.3"] {
        let a = pair_from(&api, from.parse().unwrap(), wrong_for(&code.text)).await;
        assert_eq!(reason_of(&a), Some("wrong"), "{a:?}");
    }
    // The bound in all, from elsewhere: a new source's right code is refused unread, the code waiting on.
    let a = pair_from(&api, "100.100.9.4".parse().unwrap(), &code.text).await;
    assert_eq!(reason_of(&a), Some("wait"), "{a:?}");
    assert!(remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_some());
    // The window is told, never the code.
    let told: Vec<String> = events
        .lock()
        .iter()
        .filter_map(|e| match e {
            crate::model::UiEvent::Toast { text } => Some(text.clone()),
            _ => None,
        })
        .collect();
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(!told[0].contains(&code.text), "{told:?}");
    // From this machine: read, and paired.
    let a = pair_answer(&api, &code.text).await;
    assert!(matches!(a, ToClient::Paired { .. }), "{a:?}");
    h.stop();
}

/// SR1-04: behind a proxy declared (`--trust-proxy`), each client it forwards counts its failures apart (the last
/// address of `X-Forwarded-For`, the one the proxy wrote); of an address not declared, the header is never read: a
/// client cannot choose where its failures go.
#[tokio::test(flavor = "multi_thread")]
async fn behind_a_declared_proxy_each_client_counts_its_failures_apart() {
    let limits = crate::remoteapi::server::Limits {
        failures_per_minute: 3,
        ..Default::default()
    };
    let (_dir, h, api, _token) = served_within("remote-proxy", limits).await;
    api.trust_proxies(vec!["172.18.0.5".parse().unwrap()]);
    let through = |from: &'static str, forwarded: &'static str, code: String| {
        let api = api.clone();
        async move {
            let mut ws = handed(
                &api,
                Via::Loopback,
                ip(from),
                "127.0.0.1",
                &[("x-forwarded-for", forwarded)],
            )
            .await
            .unwrap();
            answer(&mut ws, &pair_message(&code)).await
        }
    };
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let wrong = wrong_for(&code.text).to_string();
    // A client behind the proxy past its failures (the address it wrote itself, before the proxy's, left aside).
    for _ in 0..3 {
        let a = through("172.18.0.5", "100.1.1.1, 203.0.113.7", wrong.clone()).await;
        assert_eq!(reason_of(&a), Some("wrong"), "{a:?}");
    }
    let a = through("172.18.0.5", "203.0.113.8, 203.0.113.7", code.text.clone()).await;
    assert_eq!(reason_of(&a), Some("wait"), "{a:?}");
    // Another client behind the same proxy: its own count, paired.
    let a = through("172.18.0.5", "203.0.113.7, 203.0.113.8", code.text.clone()).await;
    assert!(matches!(a, ToClient::Paired { .. }), "{a:?}");

    // An address not declared: whatever its header says, one source.
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let wrong = wrong_for(&code.text).to_string();
    for forwarded in ["198.51.100.1", "198.51.100.2", "198.51.100.3"] {
        let a = through("172.18.0.6", forwarded, wrong.clone()).await;
        assert_eq!(reason_of(&a), Some("wrong"), "{a:?}");
    }
    let a = through("172.18.0.6", "198.51.100.4", code.text.clone()).await;
    assert_eq!(reason_of(&a), Some("wait"), "{a:?}");
    h.stop();
}

/// SR1-09: the `Origin`s taken by way. Through Tailscale, the phone app's own alone (iOS's `capacitor://localhost`, the
/// Android app's name of its own), never a `localhost`, which a web page of another machine of the tailnet may be
/// served from; through the phone's tunnel, an app built before its own name too; on the loopback, none of them.
#[tokio::test(flavor = "multi_thread")]
async fn the_origins_taken_by_way() {
    let (_dir, h, api, _token) = served("remote-origins-way").await;
    let tunnel = || FakePeer::via("p").1;
    let (ts, lo) = (ip("100.100.9.9"), ip("127.0.0.1"));
    let cases = [
        (
            tailscale(),
            ts,
            "100.100.7.1",
            "capacitor://localhost",
            true,
        ),
        (tailscale(), ts, "100.100.7.1", proto::ANDROID_ORIGIN, true),
        (tailscale(), ts, "100.100.7.1", "tauri://localhost", true),
        (tailscale(), ts, "100.100.7.1", "http://localhost", false),
        (tailscale(), ts, "100.100.7.1", "https://localhost", false),
        (
            tailscale(),
            ts,
            "100.100.7.1",
            "http://localhost:5173",
            false,
        ),
        (
            tailscale(),
            ts,
            "100.100.7.1",
            "https://evil.example",
            false,
        ),
        (tunnel(), None, "10.77.0.1", "capacitor://localhost", true),
        (tunnel(), None, "10.77.0.1", proto::ANDROID_ORIGIN, true),
        (tunnel(), None, "10.77.0.1", "https://localhost", true),
        (tunnel(), None, "10.77.0.1", "https://evil.example", false),
        (
            Via::Loopback,
            lo,
            "127.0.0.1",
            "capacitor://localhost",
            false,
        ),
        (Via::Loopback, lo, "127.0.0.1", proto::ANDROID_ORIGIN, false),
        (Via::Loopback, lo, "127.0.0.1", "https://localhost", false),
        (Via::Loopback, lo, "127.0.0.1", "tauri://localhost", true),
    ];
    for (via, from, host, origin, taken) in cases {
        let way = match &via {
            Via::Loopback => "the loopback",
            Via::Tunnel(_) => "the tunnel",
            Via::Tailscale(_) => "Tailscale",
        };
        let opened = handed(&api, via, from, host, &[("origin", origin)]).await;
        if taken {
            assert!(opened.is_ok(), "{origin} through {way}: {:?}", opened.err());
        } else {
            assert_eq!(
                opened.err().as_deref(),
                Some("HTTP 403"),
                "{origin} through {way}"
            );
        }
    }
    h.stop();
}

/// The status of the server's answer to the raw request `head` (its request line and headers) handed from `via`: what
/// a client of test cannot write through tungstenite (an absolute URI, a header given twice as it likes).
async fn raw_status(api: &Arc<RemoteApi>, via: Via, from: Option<IpAddr>, head: &str) -> u16 {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut near, far) = tokio::io::duplex(1 << 16);
    assert!(api.serve_stream_from(Box::new(far), via, from));
    let upgrade = "Upgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Version: 13\r\n\
                   Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n";
    near.write_all(format!("{head}{upgrade}\r\n").as_bytes())
        .await
        .unwrap();
    let mut answer = Vec::new();
    let mut buf = [0u8; 1024];
    while !answer.windows(4).any(|w| w == b"\r\n\r\n") {
        let n = tokio::time::timeout(Duration::from_secs(30), near.read(&mut buf))
            .await
            .expect("an answer in 30 s")
            .unwrap();
        assert!(
            n > 0,
            "closed without an answer: {}",
            String::from_utf8_lossy(&answer)
        );
        answer.extend_from_slice(&buf[..n]);
    }
    let text = String::from_utf8_lossy(&answer);
    text.split(' ').nth(1).unwrap().parse().unwrap()
}

/// ESC-688: a `Host` or an `Origin` given twice, and an absolute URI whose authority is not the `Host`, are refused
/// (400) by every way, before the WebSocket; what was taken before still is (the loopback, a name of `--allow-host`,
/// the window's and the phone's origins, an absolute URI of the same authority).
#[tokio::test(flavor = "multi_thread")]
async fn a_host_or_an_origin_given_twice_and_an_absolute_uri_of_another_authority_are_refused() {
    let (_dir, h, api, _token) = served("remote-one-name").await;
    api.allow_hosts(vec!["escouade.example.org".to_string()]);
    let tunnel = || FakePeer::via("p").1;
    let lo = ip("127.0.0.1");
    let path = proto::PATH;
    // Through tungstenite's own client: a second Origin appended to the first (it writes one Host alone).
    for second in ["tauri://localhost", "https://evil.example"] {
        let headers = [("origin", "tauri://localhost"), ("origin", second)];
        let opened = handed(&api, Via::Loopback, lo, "127.0.0.1", &headers).await;
        assert_eq!(
            opened.err().as_deref(),
            Some("HTTP 400"),
            "a second Origin {second}"
        );
    }
    let opened = handed(
        &api,
        tunnel(),
        None,
        "10.77.0.1",
        &[
            ("origin", "capacitor://localhost"),
            ("origin", "capacitor://localhost"),
        ],
    )
    .await;
    assert_eq!(
        opened.err().as_deref(),
        Some("HTTP 400"),
        "two Origins through the tunnel"
    );

    // Raw requests: the absolute URI, and the headers twice as the client writes them.
    let cases: Vec<(Via, Option<IpAddr>, String, u16)> = vec![
        // Another authority than the Host, whatever the way.
        (Via::Loopback, lo, format!("GET http://evil.example{path} HTTP/1.1\r\nHost: 127.0.0.1\r\n"), 400),
        (Via::Loopback, lo, format!("GET ws://127.0.0.1:9{path} HTTP/1.1\r\nHost: 127.0.0.1\r\n"), 400),
        (
            Via::Loopback,
            lo,
            format!("GET https://escouade.example.org{path} HTTP/1.1\r\nHost: localhost\r\n"),
            400,
        ),
        (tunnel(), None, format!("GET http://10.77.0.2{path} HTTP/1.1\r\nHost: 10.77.0.1\r\n"), 400),
        (
            tailscale(),
            ip("100.100.9.9"),
            format!("GET http://evil.example{path} HTTP/1.1\r\nHost: 100.100.7.1\r\n"),
            400,
        ),
        // Two Hosts, the loopback's or the way's first (the same one twice too); two Origins.
        (
            Via::Loopback,
            lo,
            format!("GET {path} HTTP/1.1
Host: 127.0.0.1
Host: 127.0.0.1
"),
            400,
        ),
        (
            tunnel(),
            None,
            format!("GET {path} HTTP/1.1
Host: 10.77.0.1
Host: 10.77.0.1
"),
            400,
        ),
        (
            tailscale(),
            ip("100.100.9.9"),
            format!("GET {path} HTTP/1.1
Host: 100.100.7.1
Host: evil.example
"),
            400,
        ),
        (
            Via::Loopback,
            lo,
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nHost: evil.example\r\n"),
            400,
        ),
        (
            Via::Loopback,
            lo,
            format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: tauri://localhost\r\nOrigin: https://evil.example\r\n"
            ),
            400,
        ),
        // Taken as before: the loopback, a name asked for, the window's Origin, the same authority in an absolute URI.
        (Via::Loopback, lo, format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\n"), 101),
        (Via::Loopback, lo, format!("GET {path} HTTP/1.1\r\nHost: escouade.example.org\r\n"), 101),
        (
            Via::Loopback,
            lo,
            format!("GET {path} HTTP/1.1\r\nHost: localhost:4999\r\nOrigin: tauri://localhost\r\n"),
            101,
        ),
        (
            Via::Loopback,
            lo,
            format!("GET ws://LocalHost:4999{path} HTTP/1.1\r\nHost: localhost:4999\r\n"),
            101,
        ),
        (
            tunnel(),
            None,
            format!("GET {path} HTTP/1.1\r\nHost: 10.77.0.1\r\nOrigin: capacitor://localhost\r\n"),
            101,
        ),
        (
            tailscale(),
            ip("100.100.9.9"),
            format!("GET http://100.100.7.1{path} HTTP/1.1\r\nHost: 100.100.7.1\r\n"),
            101,
        ),
        // ESC-97: the Host of the phone app's local proxy (its WebView's, up to the app's 1.0), through the tunnel and
        // Tailscale, with the app's Origin or none.
        (
            tunnel(),
            None,
            format!(
                "GET {path} HTTP/1.1\r\nHost: 127.0.0.1:43601\r\nOrigin: {}\r\n",
                proto::ANDROID_ORIGIN
            ),
            101,
        ),
        (tunnel(), None, format!("GET {path} HTTP/1.1\r\nHost: localhost:40765\r\n"), 101),
        (
            tailscale(),
            ip("100.100.9.9"),
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:43517\r\nOrigin: capacitor://localhost\r\n"),
            101,
        ),
        (tailscale(), ip("100.100.9.9"), format!("GET {path} HTTP/1.1\r\nHost: [::1]:43517\r\n"), 101),
        // Still refused through the tunnel and Tailscale: a Host of elsewhere (DNS rebinding), and with the loopback's
        // Host, a web page's Origin, or one the way does not take (`http://localhost` is the tunnel's alone).
        (tunnel(), None, format!("GET {path} HTTP/1.1\r\nHost: evil.example\r\n"), 403),
        (tunnel(), None, format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1.evil.example:43601\r\n"), 403),
        (tailscale(), ip("100.100.9.9"), format!("GET {path} HTTP/1.1\r\nHost: evil.example:80\r\n"), 403),
        (tailscale(), ip("100.100.9.9"), format!("GET {path} HTTP/1.1\r\nHost: 100.100.7.2\r\n"), 403),
        (
            tunnel(),
            None,
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:43601\r\nOrigin: https://evil.example\r\n"),
            403,
        ),
        (
            tailscale(),
            ip("100.100.9.9"),
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:43601\r\nOrigin: http://127.0.0.1:43601\r\n"),
            403,
        ),
        (
            tailscale(),
            ip("100.100.9.9"),
            format!("GET {path} HTTP/1.1\r\nHost: localhost\r\nOrigin: http://localhost\r\n"),
            403,
        ),
        // Refused as before: a Host that is not the loopback, a web page's Origin (403), another path (404).
        (Via::Loopback, lo, format!("GET {path} HTTP/1.1\r\nHost: evil.example\r\n"), 403),
        (
            Via::Loopback,
            lo,
            format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1\r\nOrigin: https://evil.example\r\n"),
            403,
        ),
        (Via::Loopback, lo, "GET /mcp HTTP/1.1\r\nHost: 127.0.0.1\r\n".to_string(), 404),
    ];
    for (via, from, head, status) in cases {
        assert_eq!(raw_status(&api, via, from, &head).await, status, "{head}");
    }
    // On the listener itself, as a client over TCP sends it.
    {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let mut tcp = tokio::net::TcpStream::connect(api.addr()).await.unwrap();
        tcp.write_all(
            format!(
                "GET http://evil.example{path} HTTP/1.1\r\nHost: 127.0.0.1\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
                 Sec-WebSocket-Version: 13\r\nSec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
        let mut buf = [0u8; 64];
        let n = tcp.read(&mut buf).await.unwrap();
        assert!(
            buf[..n].starts_with(b"HTTP/1.1 400"),
            "{}",
            String::from_utf8_lossy(&buf[..n])
        );
    }
    h.stop();
}

/// A phone's token and pairing key (ESC-570): the core derives what `crates/escouade-mobile/src/tunnel/pairing.rs`
/// derives on the phone, the same vector checked there (the phone [1; 32], the core [2; 32]).
#[test]
fn the_core_derives_a_phone_s_token_and_key_as_the_phone_does() {
    use base64::Engine;
    let phone =
        boringtun::x25519::PublicKey::from(&boringtun::x25519::StaticSecret::from([1u8; 32]));
    let core = boringtun::x25519::StaticSecret::from([2u8; 32]);
    let (token, key) = remoteapi::pairing::derive_from(&core, phone.as_bytes()).unwrap();
    assert_eq!(token, "mX1HZhfIWYIZzkH1vuI6Ig8Ga_W-jTfxGzbHZeqlB5o");
    assert_eq!(key, "qZxFr/xX1SpwFdIjtQhNHT2R4TiuZur629pvqH4Aoq8=");
    // A key of none is refused; a fresh one gives the core's half and what it derived.
    assert!(remoteapi::pairing::derive_from(&core, &[0u8; 32]).is_none());
    let d = remoteapi::pairing::derive(
        &base64::engine::general_purpose::STANDARD.encode(phone.as_bytes()),
    )
    .unwrap();
    assert_eq!(d.public.len(), 44);
    assert_ne!(
        d.token, token,
        "a key pair of the core's own for each pairing"
    );
}

// ---------- BC-1 (ESC-704): the page of the browser's client, its headers, the origins it adds ----------

/// The bytes of `text`, compressed by gzip.
fn gz(text: &[u8]) -> std::borrow::Cow<'static, [u8]> {
    use std::io::Write as _;
    let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::default());
    e.write_all(text).unwrap();
    std::borrow::Cow::Owned(e.finish().unwrap())
}

const TEST_INDEX: &str = "<!doctype html><html><head><title>Escouade</title>\
    <style id=\"escouade-style-nonce\"></style>\
    <script type=\"module\" crossorigin src=\"/assets/app-1.js\"></script></head><body></body></html>";
const TEST_APP: &str = "console.log('escouade');";
const TEST_WHATS_UP: &str = "customElements.define('whats-up', class extends HTMLElement {});";
const TEST_VIEW: &str = "<html><head><style>a{}</style><script>start()</script></head></html>";

/// A page of three files: index.html, a script, an HTML of assets/ with an inline script.
fn test_page() -> Arc<remoteapi::page::Page> {
    Arc::new(
        remoteapi::page::Page::new([
            ("index.html".to_string(), gz(TEST_INDEX.as_bytes())),
            ("assets/app-1.js".to_string(), gz(TEST_APP.as_bytes())),
            ("assets/view-2.html".to_string(), gz(TEST_VIEW.as_bytes())),
            // What Vite copies of public/, at its path: What's up ? and its notes.
            (
                "whats-up/whats-up.js".to_string(),
                gz(TEST_WHATS_UP.as_bytes()),
            ),
            ("whats-up/en/index.json".to_string(), gz(b"{\"ids\":[]}")),
        ])
        .unwrap(),
    )
}

/// An answer read whole (the server closes after it): its status, its headers (names in lower case), its body.
struct Raw {
    status: u16,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Raw {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// `request` (a whole head, its end included) written raw to a connection handed to `api` from `via`; the answer, or
/// none when it closed without one.
async fn raw_answer(api: &Arc<RemoteApi>, via: Via, request: &str) -> Option<Raw> {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let (mut near, far) = tokio::io::duplex(1 << 20);
    assert!(api.serve_stream_from(Box::new(far), via, ip("127.0.0.1")));
    near.write_all(request.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(Duration::from_secs(30), near.read_to_end(&mut answer))
        .await
        .expect("an answer in 30 s")
        .unwrap();
    let end = answer.windows(4).position(|w| w == b"\r\n\r\n")?;
    let head = String::from_utf8_lossy(&answer[..end]).to_string();
    let mut lines = head.split("\r\n");
    let status = lines.next()?.split(' ').nth(1)?.parse().ok()?;
    let headers = lines
        .filter_map(|l| l.split_once(": "))
        .map(|(n, v)| (n.to_ascii_lowercase(), v.to_string()))
        .collect();
    Some(Raw {
        status,
        headers,
        body: answer[end + 4..].to_vec(),
    })
}

/// The nonce of a policy's `style-src`.
fn style_nonce(csp: &str) -> String {
    let at = csp.find("style-src 'self' 'nonce-").expect(csp) + "style-src 'self' 'nonce-".len();
    csp[at..].split('\'').next().unwrap().to_string()
}

/// Off (the default), nothing changes: `/` is no page (404 to a WebSocket's request, no answer to another), and no
/// `Origin` of a web page is taken, the loopback's own port's and a declared name's in https included.
#[tokio::test(flavor = "multi_thread")]
async fn off_no_page_is_served_and_no_web_origin_is_taken() {
    let (_dir, _h, api, _token) = served("remote-page-off").await;
    api.allow_hosts(vec!["escouade.example.org".to_string()]);
    let lo = ip("127.0.0.1");
    let status = raw_status(
        &api,
        Via::Loopback,
        lo,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n",
    )
    .await;
    assert_eq!(status, 404);
    let plain = raw_answer(
        &api,
        Via::Loopback,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await;
    assert!(plain.is_none_or(|a| a.status != 200), "no page off");
    let asset = raw_answer(
        &api,
        Via::Loopback,
        "GET /assets/app-1.js HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await;
    assert!(asset.is_none_or(|a| a.status != 200), "no asset off");
    for (host, origin) in [
        ("127.0.0.1:8765", "http://127.0.0.1:8765"),
        ("localhost:8765", "http://localhost:8765"),
        ("escouade.example.org", "https://escouade.example.org"),
    ] {
        let head = format!(
            "GET {} HTTP/1.1\r\nHost: {host}\r\nOrigin: {origin}\r\n",
            proto::PATH
        );
        assert_eq!(
            raw_status(&api, Via::Loopback, lo, &head).await,
            403,
            "{origin} off"
        );
    }
}

/// On (`--browser`): `/` and `/assets/<name>` with the window's policy, a nonce drawn for each answer (on the
/// `<style>` of the nonce and in `style-src`), the mark of a served page, the headers of each answer and the cache;
/// gzip when the client takes it; `HEAD` without its body; another method refused.
#[tokio::test(flavor = "multi_thread")]
async fn on_the_page_is_served_with_its_headers_and_a_nonce_of_its_own_each_time() {
    let (_dir, _h, api, _token) = served("remote-page-on").await;
    api.serve_page(Some(test_page()));
    let get = |path: &str, extra: &str| {
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8765\r\nAccept-Encoding: gzip, br\r\n{extra}\r\n")
    };
    let mut nonces = BTreeSet::new();
    for _ in 0..3 {
        let a = raw_answer(&api, Via::Loopback, &get("/", ""))
            .await
            .expect("an answer");
        assert_eq!(a.status, 200);
        assert_eq!(a.header("content-type"), Some("text/html; charset=utf-8"));
        assert_eq!(a.header("cache-control"), Some("no-cache"));
        assert_eq!(a.header("x-content-type-options"), Some("nosniff"));
        assert_eq!(a.header("referrer-policy"), Some("no-referrer"));
        assert_eq!(a.header("cross-origin-opener-policy"), Some("same-origin"));
        assert_eq!(
            a.header("cross-origin-resource-policy"),
            Some("same-origin")
        );
        assert_eq!(
            a.header("permissions-policy"),
            Some("microphone=(), camera=(), geolocation=()")
        );
        assert!(a.header("access-control-allow-origin").is_none());
        let csp = a.header("content-security-policy").expect("a policy");
        for part in [
            "style-src-attr 'unsafe-inline'",
            "script-src 'self' 'wasm-unsafe-eval';",
            "object-src 'none'",
            "base-uri 'none'",
            "form-action 'none'",
            "frame-ancestors 'none'",
            "ws://127.0.0.1:8765",
        ] {
            assert!(csp.contains(part), "{part} in {csp}");
        }
        assert!(!csp.contains("ipc") && !csp.contains("asset:"), "{csp}");
        let nonce = style_nonce(csp);
        let body = String::from_utf8(a.body).unwrap();
        assert!(
            body.contains(&format!(
                r#"<style nonce="{nonce}" id="escouade-style-nonce">"#
            )),
            "{body}"
        );
        assert!(body.contains(remoteapi::page::SERVED_MARK), "{body}");
        nonces.insert(nonce);
    }
    assert_eq!(nonces.len(), 3, "a nonce of its own for each answer");

    // A file of assets/: gzip when taken, immutable; its bytes as they are when not.
    let a = raw_answer(
        &api,
        Via::Loopback,
        &get("/assets/app-1.js", "Origin: http://127.0.0.1:8765\r\n"),
    )
    .await
    .unwrap();
    assert_eq!(a.status, 200);
    assert_eq!(a.header("content-encoding"), Some("gzip"));
    assert_eq!(
        a.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    assert_eq!(
        a.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(a.header("vary"), Some("Accept-Encoding"));
    assert!(a.header("content-security-policy").is_some());
    let mut text = String::new();
    std::io::Read::read_to_string(&mut flate2::read::GzDecoder::new(&a.body[..]), &mut text)
        .unwrap();
    assert_eq!(text, TEST_APP);
    let plain = raw_answer(
        &api,
        Via::Loopback,
        "GET /assets/app-1.js HTTP/1.1\r\nHost: 127.0.0.1:8765\r\nAccept-Encoding: gzip;q=0\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(plain.header("content-encoding"), None);
    assert_eq!(plain.body, TEST_APP.as_bytes());

    // An HTML of assets/: the nonce on its styles, the hash of its inline script in script-src.
    let view = raw_answer(&api, Via::Loopback, &get("/assets/view-2.html", ""))
        .await
        .unwrap();
    let csp = view.header("content-security-policy").unwrap().to_string();
    let nonce = style_nonce(&csp);
    {
        use base64::Engine as _;
        use sha2::Digest as _;
        let hash =
            base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(b"start()"));
        assert!(csp.contains(&format!("'sha256-{hash}'")), "{csp}");
    }
    assert!(String::from_utf8(view.body)
        .unwrap()
        .contains(&format!(r#"<style nonce="{nonce}">a{{}}</style>"#)));

    // HEAD: the headers alone; another method refused; a query of / is the page.
    let head = raw_answer(
        &api,
        Via::Loopback,
        "HEAD / HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(head.status, 200);
    assert!(head.body.is_empty() && head.header("content-length").is_some_and(|l| l != "0"));
    let post = raw_answer(
        &api,
        Via::Loopback,
        "POST / HTTP/1.1\r\nHost: 127.0.0.1:8765\r\nContent-Length: 0\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(post.status, 405);
    assert_eq!(post.header("x-content-type-options"), Some("nosniff"));
    let query = raw_answer(&api, Via::Loopback, &get("/?space=here", ""))
        .await
        .unwrap();
    assert_eq!(query.status, 200);
    // A head whose lines end in a bare \n is read to its end, as httparse reads it.
    let bare = raw_answer(
        &api,
        Via::Loopback,
        "GET / HTTP/1.1\nHost: 127.0.0.1:8765\n\n",
    )
    .await
    .unwrap();
    assert_eq!(bare.status, 200);
    // The WebSocket still opens on the same port.
    let ws = raw_status(
        &api,
        Via::Loopback,
        ip("127.0.0.1"),
        &format!("GET {} HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n", proto::PATH),
    )
    .await;
    assert_eq!(ws, 101);
}

/// On: the page's `Origin` is taken (`http://<Host>` of the loopback, `https://<name>` of `--allow-host`); refused, an
/// `Origin` of another port of the loopback, a `Host` that rebinds a name to the loopback, `http://` of a declared
/// name (an `X-Forwarded-Proto` changes nothing), another name in https, a `Host` or an `Origin` twice, an absolute
/// URI of another authority, a `Host` of another form; and through the phone's tunnel, no page's origin at all.
#[tokio::test(flavor = "multi_thread")]
async fn on_the_page_s_origins_are_taken_and_the_others_refused() {
    let (_dir, _h, api, _token) = served("remote-page-origins").await;
    api.allow_hosts(vec!["escouade.example.org".to_string()]);
    api.serve_page(Some(test_page()));
    let lo = ip("127.0.0.1");
    let path = proto::PATH;
    let cases: Vec<(&str, &str, u16)> = vec![
        ("127.0.0.1:8765", "Origin: http://127.0.0.1:8765\r\n", 101),
        ("localhost:8765", "Origin: http://localhost:8765\r\n", 101),
        ("LOCALHOST:8765", "Origin: http://localhost:8765\r\n", 101),
        ("[::1]:8765", "Origin: http://[::1]:8765\r\n", 101),
        (
            "escouade.example.org",
            "Origin: https://escouade.example.org\r\n",
            101,
        ),
        (
            "escouade.example.org:8443",
            "Origin: https://escouade.example.org:8443\r\n",
            101,
        ),
        // The window's, as before.
        ("127.0.0.1:8765", "Origin: tauri://localhost\r\n", 101),
        // Another port of the loopback: a server of development, another page.
        ("127.0.0.1:8765", "Origin: http://127.0.0.1:5173\r\n", 403),
        ("127.0.0.1:8765", "Origin: http://localhost:8765\r\n", 403),
        ("127.0.0.1:8765", "Origin: https://127.0.0.1:8765\r\n", 403),
        // DNS rebinding: a name of elsewhere pointed at 127.0.0.1.
        (
            "evil.example:8765",
            "Origin: http://evil.example:8765\r\n",
            403,
        ),
        // http:// of a declared name: a proxy without TLS.
        (
            "escouade.example.org",
            "Origin: http://escouade.example.org\r\n",
            403,
        ),
        (
            "escouade.example.org",
            "Origin: http://escouade.example.org\r\nX-Forwarded-Proto: https\r\n",
            403,
        ),
        // A name not declared, in https.
        (
            "escouade.example.org",
            "Origin: https://other.example.org\r\n",
            403,
        ),
        ("127.0.0.1:8765", "Origin: https://evil.example\r\n", 403),
        ("127.0.0.1:8765", "Origin: null\r\n", 403),
        // Twice.
        (
            "127.0.0.1:8765",
            "Origin: http://127.0.0.1:8765\r\nOrigin: http://127.0.0.1:5173\r\n",
            400,
        ),
        (
            "127.0.0.1:8765",
            "Host: evil.example:8765\r\nOrigin: http://127.0.0.1:8765\r\n",
            400,
        ),
    ];
    for (host, extra, want) in &cases {
        let head = format!("GET {path} HTTP/1.1\r\nHost: {host}\r\n{extra}");
        assert_eq!(
            raw_status(&api, Via::Loopback, lo, &head).await,
            *want,
            "WebSocket: {host} {extra}"
        );
        // The page's own requests are judged the same way.
        let page = raw_answer(
            &api,
            Via::Loopback,
            &format!("GET / HTTP/1.1\r\nHost: {host}\r\n{extra}\r\n"),
        )
        .await
        .expect("an answer");
        let want_page = if *want == 101 { 200 } else { *want };
        assert_eq!(page.status, want_page, "page: {host} {extra}");
        assert_eq!(
            page.header("referrer-policy"),
            Some("no-referrer"),
            "a refusal has the headers too"
        );
    }
    // An absolute URI of another authority than the Host.
    let head = format!(
        "GET http://evil.example{path} HTTP/1.1\r\nHost: 127.0.0.1:8765\r\nOrigin: http://127.0.0.1:8765\r\n"
    );
    assert_eq!(raw_status(&api, Via::Loopback, lo, &head).await, 400);
    let page = raw_answer(
        &api,
        Via::Loopback,
        "GET http://evil.example/ HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(page.status, 400);
    let same = raw_answer(
        &api,
        Via::Loopback,
        "GET http://127.0.0.1:8765/ HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(same.status, 200);
    // A Host of another form: what the policy writes is never more than a name and a port.
    let odd = raw_answer(
        &api,
        Via::Loopback,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:1; script-src *\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(odd.status, 400);
    // Through the phone's tunnel: no page, and no page's origin.
    let tunnel = FakePeer::via("p").1;
    let head = format!("GET {path} HTTP/1.1\r\nHost: 10.77.0.1\r\nOrigin: http://10.77.0.1\r\n");
    assert_eq!(raw_status(&api, tunnel, None, &head).await, 403);
}

/// On: what Vite copies of public/ (What's up ?, its notes in a folder of their own) is served at its path, as the
/// window has it, with the page's headers; its name does not change with its content, so it is revalidated (`no-cache`,
/// its `ETag`, a `304` without a body when the client has it); `assets/` stays immutable.
#[tokio::test(flavor = "multi_thread")]
async fn on_the_files_of_public_are_served_at_their_path_and_revalidated() {
    let (_dir, _h, api, _token) = served("remote-page-public").await;
    api.serve_page(Some(test_page()));
    let get = |path: &str, extra: &str| {
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8765\r\nOrigin: http://127.0.0.1:8765\r\n{extra}\r\n")
    };
    let a = raw_answer(&api, Via::Loopback, &get("/whats-up/whats-up.js", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 200);
    assert_eq!(
        a.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert_eq!(a.header("cache-control"), Some("no-cache"));
    assert_eq!(a.header("x-content-type-options"), Some("nosniff"));
    assert!(a
        .header("content-security-policy")
        .is_some_and(|c| c.contains("script-src 'self' 'wasm-unsafe-eval'")));
    assert_eq!(a.body, TEST_WHATS_UP.as_bytes());
    let etag = a.header("etag").expect("an ETag").to_string();
    assert!(etag.starts_with('"') && etag.ends_with('"'), "{etag}");
    // The client has it: 304, the headers, no body.
    let again = raw_answer(
        &api,
        Via::Loopback,
        &get(
            "/whats-up/whats-up.js",
            &format!("If-None-Match: {etag}\r\n"),
        ),
    )
    .await
    .unwrap();
    assert_eq!(again.status, 304);
    assert!(again.body.is_empty());
    assert_eq!(again.header("etag"), Some(etag.as_str()));
    assert_eq!(again.header("referrer-policy"), Some("no-referrer"));
    assert!(again.header("content-length").is_none());
    // Another version: the file.
    let other = raw_answer(
        &api,
        Via::Loopback,
        &get("/whats-up/whats-up.js", "If-None-Match: \"0000\"\r\n"),
    )
    .await
    .unwrap();
    assert_eq!(other.status, 200);
    // A folder of its own (a language's notes).
    let notes = raw_answer(&api, Via::Loopback, &get("/whats-up/en/index.json", ""))
        .await
        .unwrap();
    assert_eq!(notes.status, 200);
    assert_eq!(notes.header("content-type"), Some("application/json"));
    // assets/ stays immutable.
    let hashed = raw_answer(&api, Via::Loopback, &get("/assets/app-1.js", ""))
        .await
        .unwrap();
    assert_eq!(
        hashed.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
}

/// On: a path outside the page's files is refused (404), dots and encodings included; nothing of the disk is read.
#[tokio::test(flavor = "multi_thread")]
async fn on_a_path_outside_the_page_s_files_is_refused() {
    let (_dir, _h, api, _token) = served("remote-page-paths").await;
    api.serve_page(Some(test_page()));
    for path in [
        "/index.html",
        "/assets/",
        "/assets",
        "/assets/../index.html",
        "/assets/..%2findex.html",
        "/assets/%2e%2e/index.html",
        "/assets/app-1.js%00",
        "/assets/APP-1.JS",
        "/assets/sub/app-1.js",
        "/whats-up/../index.html",
        "/whats-up/%2e%2e/index.html",
        "/whats-up/./whats-up.js",
        "/WHATS-UP/whats-up.js",
        "/whats-up/",
        "/whats-up",
        "/whats-up/en/",
        "//assets/app-1.js",
        "/favicon.ico",
        "/logo.svg",
        "/remote",
        "/../Cargo.toml",
        "/src-tauri/Cargo.toml",
    ] {
        let a = raw_answer(
            &api,
            Via::Loopback,
            &format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n"),
        )
        .await;
        let status = a.as_ref().map(|a| a.status);
        assert!(
            matches!(status, Some(404) | Some(400)),
            "{path}: {status:?}"
        );
        if let Some(a) = a {
            assert_eq!(a.header("cache-control"), Some("no-store"), "{path}");
        }
    }
    let a = raw_answer(
        &api,
        Via::Loopback,
        "GET /assets/app-1.js HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(a.status, 200);
}

/// What the server answers a first message `message`, sent in place of the handshake.
async fn first_answer(api: &RemoteApi, message: &ToServer) -> ToClient {
    let ws = open(api.addr(), proto::PATH, None, None).await.unwrap();
    let mut c = Client {
        ws,
        next: 1,
        seen: Vec::new(),
    };
    c.send(message).await;
    let first = c.recv().await.expect("an answer");
    parse(&first).expect("a message of the protocol")
}

/// The server's update (ESC-702) for the tests: on a release that answers nothing, putting versions in place.
fn test_server_update(core: &crate::core::Core) -> Arc<crate::server::autoupdate::ServerUpdate> {
    use crate::server::autoupdate;
    let dir = crate::paths::test_dir("remote-update-program");
    std::fs::create_dir_all(&dir).unwrap();
    let u = autoupdate::ServerUpdate::with_periods(
        "2.3.0",
        core.data.clone(),
        autoupdate::Source {
            client: reqwest::Client::builder().no_proxy().build().unwrap(),
            base: "http://127.0.0.1:9/r".into(),
            key: crate::server::update::UPDATER_PUBLIC_KEY.into(),
            arch: "x64".into(),
        },
        autoupdate::target_in(&dir, Some(crate::server::status::Supervisor::Systemd), true),
        Duration::from_secs(3600),
        Duration::from_secs(3600),
    );
    let _ = core.server_update.set(u.clone());
    u
}

#[tokio::test(flavor = "multi_thread")]
async fn the_server_s_update_is_asked_by_a_computer_alone_and_refused_to_a_phone_or_an_unknown_token(
) {
    let (_dir, h, api, token) = served("remote-server-update").await;
    let (_, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    let ask = |token: &str, version: &str| ToServer::UpdateServer {
        token: token.into(),
        version: version.into(),
    };
    // A core that is not a server's: refused, said.
    let refused = first_answer(&api, &ask(&token, "9.9.9")).await;
    assert_eq!(code_of(&refused), Some(codes::UNAVAILABLE), "{refused:?}");
    let update = test_server_update(&h.core);
    // An unknown token, a phone's: refused, nothing asked.
    let refused = first_answer(&api, &ask("not-a-token", "9.9.9")).await;
    assert_eq!(code_of(&refused), Some(codes::TOKEN), "{refused:?}");
    let refused = first_answer(&api, &ask(&phone_token, "9.9.9")).await;
    assert_eq!(code_of(&refused), Some(codes::SCOPE), "{refused:?}");
    // A computer's, for an older version: refused with its reason.
    let refused = first_answer(&api, &ask(&token, "1.0.0")).await;
    assert_eq!(code_of(&refused), Some(codes::UPDATE), "{refused:?}");
    assert_eq!(
        update.state().phase,
        crate::server::autoupdate::Phase::Waiting
    );
    // A computer's, for a newer one: asked.
    let asked = first_answer(&api, &ask(&token, "9.9.9")).await;
    assert!(
        matches!(&asked, ToClient::UpdateAsked { to } if to == "9.9.9"),
        "{asked:?}"
    );
    // The served commands: a computer reads the state and asks; a phone is refused by its scope.
    let mut laptop = Client::connect(&api, &token).await;
    let state = laptop.ok("server_update_state", json!({})).await;
    assert_eq!(state["version"], json!("2.3.0"));
    assert_eq!(state["channel"], json!("stable"));
    assert_eq!(
        laptop
            .ok("server_update_start", json!({ "version": "9.9.9" }))
            .await,
        json!("9.9.9")
    );
    let mut phone = Client::connect(&api, &phone_token).await;
    for (cmd, args) in [
        ("server_update_state", json!({})),
        ("server_update_start", json!({ "version": "9.9.9" })),
    ] {
        let refused = phone.call(cmd, args).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
}

// ---------- BC-2 (ESC-711): a browser's device, a key of WebCrypto and a signed challenge ----------

use crate::remoteapi::proof::tests::TestKey;
use crate::remoteapi::proof::{self, Purpose};

/// The `Host` and the `Origin` of the browser's page, as a tunnel on the port 8765 gives them.
const PAGE_HOST: &str = "127.0.0.1:8765";
const PAGE_ORIGIN: &str = "http://127.0.0.1:8765";

/// A core whose API serves the browser's page (`--browser`), within `limits`.
async fn browser_api(
    name: &str,
    limits: crate::remoteapi::server::Limits,
) -> (PathBuf, Headless, Arc<RemoteApi>, String) {
    let (dir, h, api, token) = served_within(name, limits).await;
    api.serve_page(Some(test_page()));
    (dir, h, api, token)
}

/// A WebSocket of the page, from the loopback, with its `Origin` (`origin`) and the `headers` besides.
async fn page_ws(api: &Arc<RemoteApi>, origin: &str, headers: &[(&'static str, &str)]) -> Handed {
    let mut all = vec![("origin", origin)];
    all.extend_from_slice(headers);
    handed(api, Via::Loopback, ip("127.0.0.1"), PAGE_HOST, &all)
        .await
        .expect("the page's WebSocket opens")
}

fn browser_pair(code: &str, key: &TestKey) -> ToServer {
    ToServer::Pair {
        code: code.into(),
        name: "Le portable de Camille".into(),
        key: None,
        public_key: Some(key.spki()),
        browser: Some("Chromium".into()),
        scope: None,
        desk: None,
    }
}

/// The browser `key` paired with a new code of `h`: its device.
async fn paired_browser(
    api: &Arc<RemoteApi>,
    h: &Headless,
    key: &TestKey,
) -> remoteapi::devices::Device {
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let mut ws = page_ws(api, PAGE_ORIGIN, &[]).await;
    match answer(&mut ws, &browser_pair(&code.text, key)).await {
        ToClient::Paired { device, token, key } => {
            assert!(token.is_empty(), "no token for a browser: {token}");
            assert!(key.is_none());
            device
        }
        other => panic!("{other:?}"),
    }
}

fn prove_message(device: &str, forget: bool) -> ToServer {
    ToServer::Prove {
        version: VERSION.into(),
        device: device.into(),
        session: None,
        forget,
        protocol: None,
        min_protocol: None,
        address: None,
        update: None,
        rotate: false,
    }
}

/// The challenge the server sends to `Prove` for `device`.
async fn challenge_of(ws: &mut Handed, device: &str, forget: bool) -> String {
    match answer(ws, &prove_message(device, forget)).await {
        ToClient::Challenge { challenge } => challenge,
        other => panic!("no challenge: {other:?}"),
    }
}

/// The proof of `challenge` by `key` for `device`, signed for `origin`.
fn proof_of(
    key: &TestKey,
    purpose: Purpose,
    challenge: &str,
    origin: &str,
    device: &str,
) -> ToServer {
    let message = proof::message(purpose, challenge, origin, device, VERSION);
    ToServer::Proof {
        challenge: challenge.into(),
        signature: key.sign(&message),
    }
}

fn token_refused(a: &ToClient) -> bool {
    matches!(a, ToClient::Refused { code, .. } if code == codes::TOKEN)
}

/// A browser pairs by its public key, without a token given or kept; it connects by signing the challenge of its
/// connection, and is served; the list says it is a browser's and keeps its key, never a token.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_pairs_by_its_public_key_and_connects_by_a_signed_challenge() {
    let (_dir, h, api, _token) = browser_api("remote-browser-pair", Default::default()).await;
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    let browser = device.browser.clone().expect("a browser's device");
    assert_eq!(browser.public_key, key.spki());
    assert_eq!(browser.name, "Chromium");
    assert_eq!(browser.origin, PAGE_ORIGIN);
    assert_eq!(device.scope, remoteapi::Scope::Computer);
    assert_eq!(
        device.kind().as_deref(),
        Some("Navigateur · Chromium · 127.0.0.1:8765")
    );
    let list = std::fs::read_to_string(h.core.data.root().join(remoteapi::devices::FILE)).unwrap();
    assert!(list.contains("\"publicKey\""), "{list}");
    assert!(!list.contains("\"token\""), "{list}");
    // Its challenge signed: welcome, and it is served.
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let challenge = challenge_of(&mut ws, &device.id, false).await;
    let welcome = answer(
        &mut ws,
        &proof_of(&key, Purpose::Connect, &challenge, PAGE_ORIGIN, &device.id),
    )
    .await;
    let ToClient::Welcome { device: name, .. } = &welcome else {
        panic!("{welcome:?}")
    };
    assert_eq!(name, "Le portable de Camille");
    let pong = answer(&mut ws, &ToServer::Ping { id: 7 }).await;
    assert!(matches!(pong, ToClient::Pong { id: 7 }), "{pong:?}");
    // No token finds it.
    assert!(api.devices().find("").is_none());
}

/// A challenge serves once, for its connection, its origin and its life alone: a proof replayed on another
/// connection, signed for another origin, by another key or for another purpose, or answered late, is refused; late
/// apart (`challenge`), its device still good.
#[tokio::test(flavor = "multi_thread")]
async fn a_challenge_replayed_late_of_another_connection_or_another_origin_is_refused() {
    let limits = crate::remoteapi::server::Limits {
        challenge: Duration::from_millis(400),
        ..Default::default()
    };
    let (_dir, h, api, _token) = browser_api("remote-browser-refused", limits).await;
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    // A proof that passed, kept.
    let mut first = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let challenge = challenge_of(&mut first, &device.id, false).await;
    let kept = proof_of(&key, Purpose::Connect, &challenge, PAGE_ORIGIN, &device.id);
    let a = answer(&mut first, &kept).await;
    assert!(matches!(a, ToClient::Welcome { .. }), "{a:?}");
    // Replayed on another connection, whose challenge is another: refused.
    let mut again = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let _theirs = challenge_of(&mut again, &device.id, false).await;
    let a = answer(&mut again, &kept).await;
    assert!(token_refused(&a), "replayed: {a:?}");
    // Signed for another origin (the page of another port), by another key, for another purpose: refused.
    let other_key = TestKey::new();
    for (what, signer, purpose, origin) in [
        (
            "another origin",
            &key,
            Purpose::Connect,
            "http://127.0.0.1:5173",
        ),
        ("another key", &other_key, Purpose::Connect, PAGE_ORIGIN),
        ("another purpose", &key, Purpose::Forget, PAGE_ORIGIN),
    ] {
        let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
        let c = challenge_of(&mut ws, &device.id, false).await;
        let a = answer(&mut ws, &proof_of(signer, purpose, &c, origin, &device.id)).await;
        assert!(token_refused(&a), "{what}: {a:?}");
    }
    // Not from the page (the window's own origin): no challenge at all.
    let mut other = handed(
        &api,
        Via::Loopback,
        ip("127.0.0.1"),
        PAGE_HOST,
        &[("origin", "tauri://localhost")],
    )
    .await
    .unwrap();
    let a = answer(&mut other, &prove_message(&device.id, false)).await;
    assert!(token_refused(&a), "not the page: {a:?}");
    // Answered past its life: refused, said when the challenge ends.
    let mut late = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let c = challenge_of(&mut late, &device.id, false).await;
    tokio::time::sleep(Duration::from_millis(800)).await;
    let late_proof = proof_of(&key, Purpose::Connect, &c, PAGE_ORIGIN, &device.id);
    let _ = late
        .send(Message::text(serde_json::to_string(&late_proof).unwrap()))
        .await;
    let mut said = None;
    while let Ok(Some(Ok(m))) = tokio::time::timeout(Duration::from_secs(10), late.next()).await {
        if let Some(a) = parse(&m) {
            said = Some(a);
            break;
        }
    }
    let said = said.expect("the refusal of a late answer");
    // Refused apart: the key is still good, the client tries again with a new challenge.
    assert_eq!(code_of(&said), Some(codes::CHALLENGE), "late: {said:?}");
    assert!(
        api.devices().holds(&device.id),
        "a late answer revokes nothing"
    );
}

/// A wrong proof counts as a failed handshake of its source, as a wrong token does: past them, that source's pairing
/// codes are refused unread.
#[tokio::test(flavor = "multi_thread")]
async fn a_wrong_signature_counts_as_a_failed_handshake_of_its_source() {
    let limits = crate::remoteapi::server::Limits {
        failures_per_minute: 3,
        ..Default::default()
    };
    let (_dir, h, api, _token) = browser_api("remote-browser-failures", limits).await;
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    for _ in 0..3 {
        let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
        let c = challenge_of(&mut ws, &device.id, false).await;
        let a = answer(
            &mut ws,
            &proof_of(
                &TestKey::new(),
                Purpose::Connect,
                &c,
                PAGE_ORIGIN,
                &device.id,
            ),
        )
        .await;
        assert!(token_refused(&a), "{a:?}");
    }
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &browser_pair(&code.text, &TestKey::new())).await;
    assert_eq!(reason_of(&a), Some("wait"), "{a:?}");
}

/// The devices of a token keep it, unchanged; a browser's device never comes with a token, nor is found by one; a
/// device of a token never proves itself as a browser's; a browser's key pairs from the browser's page alone, never
/// with a phone's, never when the page is off.
#[tokio::test(flavor = "multi_thread")]
async fn a_device_of_a_key_never_comes_with_a_token_and_a_token_s_never_proves_itself() {
    let (_dir, h, api, token) = browser_api("remote-browser-token", Default::default()).await;
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    // The device of a token connects as before.
    let _phone = Client::connect(&api, &token).await;
    // An empty token, the device's id or its public key as a token: refused.
    let spki = key.spki();
    for presented in ["", device.id.as_str(), spki.as_str()] {
        let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
        let a = answer(&mut ws, &hello_message(presented)).await;
        assert!(token_refused(&a), "{presented}: {a:?}");
    }
    // With a token in the phone's header: no challenge.
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[(proto::DEVICE_HEADER, token.as_str())]).await;
    let a = answer(&mut ws, &prove_message(&device.id, false)).await;
    assert!(token_refused(&a), "{a:?}");
    // A device of a token, presented as a browser's: no challenge.
    let phone = id_of(&api, "Téléphone");
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &prove_message(&phone, false)).await;
    assert!(token_refused(&a), "{a:?}");
    // A browser's key from no page (no `Origin`), with a phone's key, or that is none: refused, the code waits.
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let mut no_page = handed(&api, Via::Loopback, ip("127.0.0.1"), PAGE_HOST, &[])
        .await
        .unwrap();
    let a = answer(&mut no_page, &browser_pair(&code.text, &key)).await;
    assert_eq!(reason_of(&a), Some("key"), "no page: {a:?}");
    let mut both = browser_pair(&code.text, &key);
    if let ToServer::Pair { key: k, .. } = &mut both {
        *k = Some("AAAA".into());
    }
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &both).await;
    assert_eq!(reason_of(&a), Some("key"), "with a phone's key: {a:?}");
    let mut none = browser_pair(&code.text, &key);
    if let ToServer::Pair { public_key, .. } = &mut none {
        *public_key = Some("bm90IGEga2V5".into());
    }
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &none).await;
    assert_eq!(reason_of(&a), Some("key"), "no key: {a:?}");
    assert!(remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_some());
    // The page off (no `--browser`): its `Origin` is refused before the WebSocket, and no key is taken without it.
    api.serve_page(None);
    let mut ws = handed(&api, Via::Loopback, ip("127.0.0.1"), PAGE_HOST, &[])
        .await
        .unwrap();
    let a = answer(&mut ws, &browser_pair(&code.text, &key)).await;
    assert_eq!(reason_of(&a), Some("key"), "page off: {a:?}");
}

/// A browser's device revoked: its connection closes, and its next try is told when and by whom (to pair again).
/// « Oublier ce serveur »: the device revoked at its own demand, by a proof made for it.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_s_device_revoked_is_put_out_and_one_that_forgets_the_server_revokes_itself() {
    let (_dir, h, api, _token) = browser_api("remote-browser-revoke", Default::default()).await;
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let c = challenge_of(&mut ws, &device.id, false).await;
    let welcome = answer(
        &mut ws,
        &proof_of(&key, Purpose::Connect, &c, PAGE_ORIGIN, &device.id),
    )
    .await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    assert!(api.revoke(&device.id).unwrap());
    let closed = tokio::time::timeout(Duration::from_secs(20), async {
        loop {
            match ws.next().await {
                Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                Some(Ok(_)) => continue,
            }
        }
    })
    .await;
    assert!(closed.is_ok(), "the revoked browser's connection is closed");
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &prove_message(&device.id, false)).await;
    let ToClient::Refused { code, revoked, .. } = &a else {
        panic!("{a:?}")
    };
    assert_eq!(code, codes::TOKEN);
    assert_eq!(
        revoked.as_ref().map(|r| r.device.as_str()),
        Some("Le portable de Camille")
    );
    // Paired again, then forgotten from the page: revoked, by itself.
    let device = paired_browser(&api, &h, &key).await;
    // A proof made to connect does not forget it.
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let c = challenge_of(&mut ws, &device.id, true).await;
    let a = answer(
        &mut ws,
        &proof_of(&key, Purpose::Connect, &c, PAGE_ORIGIN, &device.id),
    )
    .await;
    assert!(token_refused(&a), "{a:?}");
    assert!(api.devices().holds(&device.id));
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let c = challenge_of(&mut ws, &device.id, true).await;
    let a = answer(
        &mut ws,
        &proof_of(&key, Purpose::Forget, &c, PAGE_ORIGIN, &device.id),
    )
    .await;
    assert!(matches!(a, ToClient::Unpaired {}), "{a:?}");
    assert!(!api.devices().holds(&device.id));
    let revoked = api.devices().revoked_browser(&device.id).unwrap();
    assert_eq!(revoked.by.as_deref(), Some("Le portable de Camille"));
}

// ---------- BC-2, revue de sécurité (ESC-711) ----------

/// A browser's device proves itself from the origin it was paired from alone: from another page the server takes (a
/// name of `--allow-host` in https, `localhost` of the same port), it gets no challenge, whatever its key would sign
/// there; refused as a failed handshake. Its own origin still passes.
#[tokio::test(flavor = "multi_thread")]
async fn a_browser_s_proof_is_bound_to_the_origin_it_was_paired_from() {
    let (_dir, h, api, _token) = browser_api("remote-browser-origin", Default::default()).await;
    api.allow_hosts(vec!["escouade.example.org".to_string()]);
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    for (host, origin) in [
        ("escouade.example.org", "https://escouade.example.org"),
        ("localhost:8765", "http://localhost:8765"),
    ] {
        for forget in [false, true] {
            let mut ws = handed(
                &api,
                Via::Loopback,
                ip("127.0.0.1"),
                host,
                &[("origin", origin)],
            )
            .await
            .expect("the page's origin is taken before the WebSocket");
            let a = answer(&mut ws, &prove_message(&device.id, forget)).await;
            assert!(token_refused(&a), "{origin} (forget {forget}): {a:?}");
        }
    }
    assert!(api.devices().holds(&device.id), "a refusal revokes nothing");
    // From the origin of its pairing: proven.
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let c = challenge_of(&mut ws, &device.id, false).await;
    let a = answer(
        &mut ws,
        &proof_of(&key, Purpose::Connect, &c, PAGE_ORIGIN, &device.id),
    )
    .await;
    assert!(matches!(a, ToClient::Welcome { .. }), "{a:?}");
}

// ---------- BC9-04, revue de sécurité (ESC-720, ESC-74) ----------

/// BC9-04: through a tunnel every connection has one source (the loopback of its end). A page of another origin in the
/// same browser once opened 21 WebSockets to the page's port, refused for their `Origin`, and each counted as a
/// failed handshake: the pairing from the true page said « wait » for the rest of the minute. A refusal of `Origin`,
/// of `Host`, of form or of method guesses no secret: it is said in the log and counts for nothing; the pairing from
/// the page passes. Wrong codes are still bounded: past them, the right code is refused unread.
#[tokio::test(flavor = "multi_thread")]
async fn refusals_that_guess_no_secret_never_shut_the_pairing() {
    let (_dir, h, api, _token) = browser_api("remote-bc9-04", Default::default()).await;
    let past = crate::remoteapi::server::Limits::default().failures_per_minute + 1;
    for _ in 0..past {
        // Another port of the loopback: the page next door.
        let refused = handed(
            &api,
            Via::Loopback,
            ip("127.0.0.1"),
            PAGE_HOST,
            &[("origin", "http://127.0.0.1:5173")],
        )
        .await
        .err();
        assert_eq!(refused.as_deref(), Some("HTTP 403"));
        // A request of the page with a `Host` of elsewhere (DNS rebinding), of another form, not a request at all,
        // another method.
        for (request, status) in [
            ("GET / HTTP/1.1\r\nHost: evil.example:8765\r\n\r\n", 403),
            ("GET / HTTP/1.1\r\nHost: 127.0.0.1:8765:1\r\n\r\n", 400),
            ("NOT A REQUEST\r\n\r\n", 400),
            ("POST / HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n", 405),
        ] {
            let a = raw_answer(&api, Via::Loopback, request).await;
            assert_eq!(a.map(|a| a.status), Some(status), "{request}");
        }
        // The WebSocket of the page, opened, then a first message that is no handshake.
        let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
        ws.send(Message::text("{\"type\":\"nothing\"}"))
            .await
            .unwrap();
        let _ = tokio::time::timeout(Duration::from_secs(30), ws.next()).await;
    }
    // The pairing from the page passes.
    let key = TestKey::new();
    paired_browser(&api, &h, &key).await;

    // Wrong codes, as before: past them, the right code is refused unread, and still waits.
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    for _ in 0..past {
        let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
        let a = answer(
            &mut ws,
            &browser_pair(wrong_for(&code.text), &TestKey::new()),
        )
        .await;
        assert_eq!(code_of(&a), Some(codes::PAIRING), "{a:?}");
    }
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &browser_pair(&code.text, &TestKey::new())).await;
    assert_eq!(reason_of(&a), Some("wait"), "{a:?}");
    assert!(remoteapi::pairing::waiting_until(&h.core.data, crate::model::now_ms()).is_some());
}

/// A revoked browser's trace is hashed in a domain no token reaches: a `hello` with `browser-device:<id>` as its token
/// reads nothing of it; the device's own `prove` still says it was revoked.
#[tokio::test(flavor = "multi_thread")]
async fn no_token_reads_the_trace_of_a_revoked_browser() {
    let (_dir, h, api, _token) = browser_api("remote-browser-trace", Default::default()).await;
    let key = TestKey::new();
    let device = paired_browser(&api, &h, &key).await;
    assert!(api.revoke(&device.id).unwrap());
    for token in [
        format!("browser-device:{}", device.id),
        device.id.clone(),
        key.spki(),
    ] {
        let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
        let a = answer(&mut ws, &hello_message(&token)).await;
        let ToClient::Refused { code, revoked, .. } = &a else {
            panic!("{a:?}")
        };
        assert_eq!(code, codes::TOKEN);
        assert!(revoked.is_none(), "{token}: {a:?}");
    }
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let a = answer(&mut ws, &prove_message(&device.id, false)).await;
    let ToClient::Refused { revoked, .. } = &a else {
        panic!("{a:?}")
    };
    assert!(revoked.is_some(), "{a:?}");
}

/// The page has no service worker: a service worker's script asked of the server (`Service-Worker: script`), at any
/// path, gets the one that unregisters, kept nowhere; without the header, the same paths answer as before.
#[tokio::test(flavor = "multi_thread")]
async fn a_service_worker_s_script_is_always_the_one_that_unregisters() {
    let (_dir, _h, api, _token) = served("remote-page-sw").await;
    api.serve_page(Some(test_page()));
    let get = |path: &str, extra: &str| {
        format!("GET {path} HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n{extra}\r\n")
    };
    for path in ["/sw.js", "/assets/app-1.js", "/"] {
        let a = raw_answer(
            &api,
            Via::Loopback,
            &get(path, "Service-Worker: script\r\n"),
        )
        .await
        .expect("an answer");
        assert_eq!(a.status, 200, "{path}");
        assert_eq!(
            a.header("content-type"),
            Some("text/javascript; charset=utf-8"),
            "{path}"
        );
        assert_eq!(a.header("cache-control"), Some("no-store"), "{path}");
        let body = String::from_utf8(a.body.clone()).unwrap();
        assert_eq!(body, remoteapi::page::SERVICE_WORKER_GONE, "{path}");
        assert!(body.contains("unregister()"));
    }
    // Without it: the page's own answers.
    let a = raw_answer(&api, Via::Loopback, &get("/sw.js", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 404);
    let a = raw_answer(&api, Via::Loopback, &get("/assets/app-1.js", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 200);
    assert_ne!(
        String::from_utf8_lossy(&a.body),
        remoteapi::page::SERVICE_WORKER_GONE
    );
    // The names are checked first, as for any request of the page.
    let a = raw_answer(
        &api,
        Via::Loopback,
        "GET /sw.js HTTP/1.1\r\nHost: evil.example\r\nService-Worker: script\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(a.status, 403);
}

#[tokio::test(flavor = "multi_thread")]
async fn installing_a_harness_is_a_computer_s_and_refused_to_a_phone_by_its_scope() {
    let (_dir, h, api, token) = served("remote-harness-install").await;
    let (_, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    // A phone (ESC-733): refused by its scope, before the command runs, and nothing journaled.
    let mut phone = Client::connect(&api, &phone_token).await;
    for cmd in ["harness_install", "harness_install_status"] {
        let refused = phone.call(cmd, json!({ "engine": "claude" })).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    assert!(!crate::harnessinstall::journal_file(h.core.data.root()).exists());
    // A computer is served: no run yet; a harness no plugin brings is refused with its reason.
    let mut laptop = Client::connect(&api, &token).await;
    let none = laptop
        .ok(
            "harness_install_status",
            json!({ "engine": "plugin:dev.example.none:none" }),
        )
        .await;
    assert_eq!(none, serde_json::Value::Null);
    let refused = laptop
        .call(
            "harness_install",
            json!({ "engine": "plugin:dev.example.none:none" }),
        )
        .await;
    assert_eq!(code_of(&refused), None, "{refused:?}");
    assert!(format!("{refused:?}").contains("plugin"), "{refused:?}");
    h.stop();
}

// ---------- ESC-5: the phone's app as a PWA, at /m/ of the browser's page ----------

const TEST_APP_INDEX: &str = "<!doctype html><html><head><style id=\"escouade-style-nonce\"></style>\
    <link rel=\"manifest\" href=\"/m/manifest.webmanifest\" />\
    <script type=\"module\" crossorigin src=\"/m/assets/phone-1.js\"></script></head><body></body></html>";
const TEST_APP_WORKER: &str = "// escouade's shell\nself.addEventListener('fetch', () => {});";

/// The page of `test_page()`, with the phone's app: its index, a script, its manifest and its service worker.
fn test_page_with_app() -> Arc<remoteapi::page::Page> {
    Arc::new(
        remoteapi::page::Page::new([
            ("index.html".to_string(), gz(TEST_INDEX.as_bytes())),
            ("assets/app-1.js".to_string(), gz(TEST_APP.as_bytes())),
            ("m/index.html".to_string(), gz(TEST_APP_INDEX.as_bytes())),
            (
                "m/assets/phone-1.js".to_string(),
                gz(b"console.log('phone')"),
            ),
            (
                "m/manifest.webmanifest".to_string(),
                gz(b"{\"name\":\"Escouade\",\"scope\":\"/m/\"}"),
            ),
            ("m/sw.js".to_string(), gz(TEST_APP_WORKER.as_bytes())),
        ])
        .unwrap(),
    )
}

fn get_raw(path: &str, extra: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: {PAGE_HOST}\r\n{extra}\r\n")
}

/// The directive `name` of a policy, its values.
fn directive<'a>(csp: &'a str, name: &str) -> Vec<&'a str> {
    csp.split("; ")
        .find_map(|d| d.strip_prefix(name).and_then(|r| r.strip_prefix(' ')))
        .map(|v| v.split(' ').collect())
        .unwrap_or_default()
}

/// The phone's app is served at `/m/` alone (`/m` leads there, `/m/index.html` is no other address), with the page's
/// headers and a nonce of its own, without the mark of the browser's page; its manifest has its type. Its pages may
/// start its service worker and its `assets/` alone (`worker-src`), the browser's page keeps the window's.
#[tokio::test(flavor = "multi_thread")]
async fn the_phone_s_app_is_served_at_m_with_its_manifest_and_its_own_worker_src() {
    let (_dir, _h, api, _token) = served("remote-pwa-routes").await;
    api.serve_page(Some(test_page_with_app()));
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m/", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 200);
    assert_eq!(a.header("content-type"), Some("text/html; charset=utf-8"));
    assert_eq!(a.header("cache-control"), Some("no-cache"));
    let csp = a.header("content-security-policy").unwrap().to_string();
    let nonce = style_nonce(&csp);
    let body = String::from_utf8(a.body.clone()).unwrap();
    assert!(
        body.contains(&format!(
            "<style nonce=\"{nonce}\" id=\"escouade-style-nonce\">"
        )),
        "{body}"
    );
    assert!(!body.contains("escouade-served"), "{body}");
    assert_eq!(
        directive(&csp, "worker-src"),
        [
            "http://127.0.0.1:8765/m/sw.js",
            "http://127.0.0.1:8765/m/assets/"
        ]
    );
    assert_eq!(
        directive(&csp, "connect-src"),
        ["'self'", "blob:", "data:", "ws://127.0.0.1:8765"]
    );
    assert_eq!(
        a.header("permissions-policy"),
        Some(remoteapi::page::PERMISSIONS)
    );
    assert!(a.header("service-worker-allowed").is_none());
    // The browser's page keeps the window's workers.
    let a = raw_answer(&api, Via::Loopback, &get_raw("/", ""))
        .await
        .unwrap();
    let csp = a.header("content-security-policy").unwrap().to_string();
    assert_eq!(directive(&csp, "worker-src"), ["'self'", "blob:"]);
    // `/m` leads to `/m/`; its index has no other name.
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 308);
    assert_eq!(a.header("location"), Some("/m/"));
    for path in ["/m/index.html", "/m/nothing.js", "/M/"] {
        let a = raw_answer(&api, Via::Loopback, &get_raw(path, ""))
            .await
            .unwrap();
        assert_eq!(a.status, 404, "{path}");
    }
    // Its manifest and its files.
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m/manifest.webmanifest", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 200);
    assert_eq!(a.header("content-type"), Some("application/manifest+json"));
    let csp = a.header("content-security-policy").unwrap().to_string();
    assert_eq!(directive(&csp, "worker-src").len(), 2, "{csp}");
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m/assets/phone-1.js", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 200);
    assert_eq!(
        a.header("cache-control"),
        Some("public, max-age=31536000, immutable")
    );
    // Behind a proxy in https, the workers are the name's.
    assert_eq!(
        directive(
            &remoteapi::page::policy_for("N", "wss://escouade.example.org", &[], true),
            "worker-src"
        ),
        [
            "https://escouade.example.org/m/sw.js",
            "https://escouade.example.org/m/assets/"
        ]
    );
    // A page without the app: `/m/` is no page.
    api.serve_page(Some(test_page()));
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m/", ""))
        .await
        .unwrap();
    assert_eq!(a.status, 404);
}

/// The one service worker of the origin is Escouade's: `/m/sw.js` exactly, its bytes those of the binary, allowed
/// `/m/` and no wider, revalidated each time. Every other script asked as a service worker (another path, another
/// spelling of it, a query, a page without the app) gets the one that unregisters, kept nowhere.
#[tokio::test(flavor = "multi_thread")]
async fn only_escouade_s_service_worker_is_served_and_any_other_unregisters() {
    let (_dir, _h, api, _token) = served("remote-pwa-sw").await;
    api.serve_page(Some(test_page_with_app()));
    let script = "Service-Worker: script\r\n";
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m/sw.js", script))
        .await
        .unwrap();
    assert_eq!(a.status, 200);
    assert_eq!(String::from_utf8_lossy(&a.body), TEST_APP_WORKER);
    assert_eq!(a.header("service-worker-allowed"), Some("/m/"));
    assert_eq!(a.header("cache-control"), Some("no-cache"));
    assert_eq!(
        a.header("content-type"),
        Some("text/javascript; charset=utf-8")
    );
    assert!(a.header("content-security-policy").is_some());
    for path in [
        "/m/sw.js?v=2",
        "/sw.js",
        "/m/assets/phone-1.js",
        "/m//sw.js",
        "/M/sw.js",
        "/m/sw.js/",
        "/m/manifest.webmanifest",
        "/",
        "/m/",
    ] {
        let a = raw_answer(&api, Via::Loopback, &get_raw(path, script))
            .await
            .unwrap();
        assert_eq!(a.status, 200, "{path}");
        assert_eq!(
            String::from_utf8_lossy(&a.body),
            remoteapi::page::SERVICE_WORKER_GONE,
            "{path}"
        );
        assert!(a.header("service-worker-allowed").is_none(), "{path}");
        assert_eq!(a.header("cache-control"), Some("no-store"), "{path}");
    }
    // A page without the app has no service worker at all.
    api.serve_page(Some(test_page()));
    let a = raw_answer(&api, Via::Loopback, &get_raw("/m/sw.js", script))
        .await
        .unwrap();
    assert_eq!(
        String::from_utf8_lossy(&a.body),
        remoteapi::page::SERVICE_WORKER_GONE
    );
    // The names are checked first, as for any request of the page.
    api.serve_page(Some(test_page_with_app()));
    let a = raw_answer(
        &api,
        Via::Loopback,
        "GET /m/sw.js HTTP/1.1\r\nHost: evil.example\r\nService-Worker: script\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(a.status, 403);
}

/// The phone's app pairs its browser's key with a phone's scope (as the app of the stores): it connects by its signed
/// challenge, is served the phone's commands, and refused a computer's by its scope. Without a scope asked, a
/// browser's page stays a computer.
#[tokio::test(flavor = "multi_thread")]
async fn the_phone_s_app_pairs_its_browser_s_key_with_a_phone_s_scope() {
    let (_dir, h, api, _token) = browser_api("remote-pwa-scope", Default::default()).await;
    api.serve_page(Some(test_page_with_app()));
    let key = TestKey::new();
    let code = remoteapi::pairing::create(&h.core.data, crate::model::now_ms()).unwrap();
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let mut pair = browser_pair(&code.text, &key);
    if let ToServer::Pair { scope, .. } = &mut pair {
        *scope = Some(remoteapi::Scope::Phone);
    }
    let device = match answer(&mut ws, &pair).await {
        ToClient::Paired { device, token, .. } => {
            assert!(token.is_empty());
            device
        }
        other => panic!("{other:?}"),
    };
    assert_eq!(device.scope, remoteapi::Scope::Phone);
    assert!(device.browser.is_some());
    let mut ws = page_ws(&api, PAGE_ORIGIN, &[]).await;
    let challenge = challenge_of(&mut ws, &device.id, false).await;
    let welcome = answer(
        &mut ws,
        &proof_of(&key, Purpose::Connect, &challenge, PAGE_ORIGIN, &device.id),
    )
    .await;
    assert!(matches!(welcome, ToClient::Welcome { .. }), "{welcome:?}");
    let call = |id: u64, cmd: &str| ToServer::Call {
        id,
        cmd: cmd.into(),
        args: serde_json::Map::new(),
        body: None,
        headers: Default::default(),
    };
    let served = answer(&mut ws, &call(1, "space_glance")).await;
    assert_eq!(code_of(&served), None, "{served:?}");
    let refused = answer(&mut ws, &call(2, "server_update_state")).await;
    assert_eq!(code_of(&refused), Some(codes::SCOPE), "{refused:?}");
    // Without a scope asked, a browser's page is a computer.
    let other = paired_browser(&api, &h, &TestKey::new()).await;
    assert_eq!(other.scope, remoteapi::Scope::Computer);
}

#[tokio::test(flavor = "multi_thread")]
async fn the_ssh_keys_are_a_computer_s_and_refused_to_a_phone_by_their_scope() {
    let (_dir, h, api, token) = served("remote-ssh-keys").await;
    let (_, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    // A phone (ESC-4): every command of Réglages › Clés SSH refused by its scope, before it runs.
    let mut phone = Client::connect(&api, &phone_token).await;
    for (cmd, args) in [
        ("ssh_state", json!({})),
        ("ssh_key_generate", json!({ "name": "k", "comment": "" })),
        (
            "ssh_key_import",
            json!({ "name": "k", "key": "-----BEGIN OPENSSH PRIVATE KEY-----" }),
        ),
        ("ssh_key_delete", json!({ "name": "k" })),
        ("ssh_host_scan", json!({ "host": "github.com", "port": 22 })),
        ("ssh_host_accept", json!({ "id": "x" })),
        ("ssh_host_remove", json!({ "line": 0, "fingerprint": "x" })),
        (
            "ssh_config_save",
            json!({ "entry": { "alias": "a", "hostName": "h", "privateNetwork": false }, "previous": null }),
        ),
        ("ssh_config_remove", json!({ "alias": "a" })),
        ("ssh_test", json!({ "target": "git@github.com" })),
    ] {
        let refused = phone.call(cmd, args).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    assert!(!crate::sshkeys::journal_file(h.core.data.root()).exists());
    // A computer is served: its gestures reach the commands, which judge them (nothing is written on this machine).
    let mut laptop = Client::connect(&api, &token).await;
    let refused = laptop
        .call(
            "ssh_key_generate",
            json!({ "name": "../escape", "comment": "" }),
        )
        .await;
    assert_eq!(code_of(&refused), None, "{refused:?}");
    assert!(
        format!("{refused:?}").contains("Nom refusé")
            || format!("{refused:?}").contains("Name refused"),
        "{refused:?}"
    );
    let refused = laptop
        .call("ssh_test", json!({ "target": "-oProxyCommand=x" }))
        .await;
    assert_eq!(code_of(&refused), None, "{refused:?}");
    // Journaled, with who asked.
    let journal =
        std::fs::read_to_string(crate::sshkeys::journal_file(h.core.data.root())).unwrap();
    assert!(
        journal.contains("\"event\":\"generate\"") && journal.contains("\"event\":\"test\""),
        "{journal}"
    );
    h.stop();
}

// ---------- ESC-1: the server without a terminal ----------

#[tokio::test(flavor = "multi_thread")]
async fn the_server_s_state_and_log_are_a_computer_s_and_its_gestures_are_journaled() {
    let (_dir, h, api, token) = served("remote-server-admin").await;
    let root = h.core.data.root().to_path_buf();
    let journal = crate::server::admin::journal_file(&root);
    let (pixel, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    // A phone: refused by its scope, before the command runs.
    let mut phone = Client::connect(&api, &phone_token).await;
    for cmd in [
        "server_overview",
        "server_logs",
        "remote_devices",
        "remote_pair_code",
        "remote_device_revoke",
    ] {
        let refused = phone.call(cmd, json!({ "id": "x" })).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    // Should its scope be checked nowhere else, the command refuses it itself, and journals the refusal.
    let refused = remoteapi::as_caller(remoteapi::Client::Remote(9), pixel.id.clone(), || {
        crate::commands::server_logs(remoteapi::State::of_test(&h.core), None)
    });
    assert!(refused.is_err());
    let revoked = remoteapi::as_caller(remoteapi::Client::Remote(9), pixel.id.clone(), || {
        crate::commands::remote_device_revoke(remoteapi::State::of_test(&h.core), "x".into())
    });
    assert!(revoked.is_err());
    let lines = std::fs::read_to_string(&journal).unwrap();
    assert!(
        lines.contains("\"event\":\"refused\"")
            && lines.contains("\"who\":\"Pixel\"")
            && lines.contains("server_logs")
            && lines.contains("remote_device_revoke"),
        "{lines}"
    );

    // A computer: no state from a core that is not a server's; with one, its version and devices.
    let mut laptop = Client::connect(&api, &token).await;
    assert_eq!(laptop.ok("server_overview", json!({})).await, Value::Null);
    crate::server::status::write(
        &h.core.data,
        &crate::server::status::Status {
            pid: std::process::id(),
            version: "2.3.0".into(),
            api: "127.0.0.1:46480".into(),
            socket: None,
            started_at: 1_000,
            at: crate::model::now_ms(),
            busy: None,
            turns: 2,
            supervisor: Some(crate::server::status::Supervisor::Docker),
            update: None,
        },
    )
    .unwrap();
    let state = laptop.ok("server_overview", json!({})).await;
    assert_eq!(state["version"], "2.3.0");
    assert_eq!(state["supervisor"], "docker");
    assert_eq!(state["turns"], 2);
    assert_eq!(state["devices"], 2);
    // The end of its log, the oldest first.
    std::fs::write(root.join("server.log"), "one\ntwo\nthree\n").unwrap();
    let logs = laptop.ok("server_logs", json!({ "lines": 2 })).await;
    assert_eq!(logs["lines"], json!(["two", "three"]));
    assert_eq!(logs["more"], true);

    // A code made and a device removed: journaled with who asked, never the code.
    let code = laptop.ok("remote_pair_code", json!({})).await;
    let gone = laptop
        .ok("remote_device_revoke", json!({ "id": pixel.id }))
        .await;
    assert_eq!(gone, json!(true));
    let lines = std::fs::read_to_string(&journal).unwrap();
    assert!(!lines.contains(code["code"].as_str().unwrap()), "{lines}");
    let made = lines
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    assert!(
        made.iter()
            .any(|l| l["event"] == "pair-code" && l["who"] == "Téléphone"),
        "{lines}"
    );
    assert!(
        made.iter().any(|l| l["event"] == "revoke"
            && l["who"] == "Téléphone"
            && l["what"]["name"] == "Pixel"),
        "{lines}"
    );
    h.stop();
}

// ---------- ESC-34: the server enters the team as a machine, its team's Overseer, without a terminal ----------

fn a_running_server(core: &crate::core::Core) {
    crate::server::status::write(
        &core.data,
        &crate::server::status::Status {
            pid: std::process::id(),
            version: "2.3.0".into(),
            api: "127.0.0.1:46480".into(),
            socket: None,
            started_at: 1_000,
            at: crate::model::now_ms(),
            busy: None,
            turns: 0,
            supervisor: Some(crate::server::status::Supervisor::Docker),
            update: None,
        },
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn the_team_machine_s_gestures_are_a_computer_s_passed_to_the_server_and_journaled() {
    let (_dir, h, api, token) = served("remote-server-team").await;
    let root = h.core.data.root().to_path_buf();
    let journal = crate::server::admin::journal_file(&root);
    let teams = root.join("teams");
    let (pixel, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();

    // A phone: refused by its scope, before the command runs.
    let mut phone = Client::connect(&api, &phone_token).await;
    for cmd in [
        "server_team_pair",
        "server_team_pair_answer",
        "server_team_pair_cancel",
        "server_team_overseer",
        "server_team_overseer_set",
    ] {
        let refused = phone
            .call(
                cmd,
                json!({ "id": "x", "server": "s", "code": "c", "name": "n", "what": "on" }),
            )
            .await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    // Should its scope be checked nowhere else, the command refuses it itself, and journals the refusal: nothing left
    // for the server, nothing written of the Overseer.
    a_running_server(&h.core);
    let refused = remoteapi::as_caller(remoteapi::Client::Remote(9), pixel.id.clone(), || {
        crate::commands::server_team_pair(
            remoteapi::State::of_test(&h.core),
            "team.example".into(),
            "ABCD2345".into(),
            "Machine".into(),
        )
    });
    assert!(refused.is_err());
    let refused = remoteapi::as_caller(remoteapi::Client::Remote(9), pixel.id.clone(), || {
        crate::commands::server_team_overseer_set(
            remoteapi::State::of_test(&h.core),
            "on".into(),
            None,
            None,
        )
    });
    assert!(refused.is_err());
    assert!(!teams.join(crate::server::teampair::REQUEST).exists());
    assert!(!teams.join(crate::teamoverseer::CONFIG).exists());
    let lines = std::fs::read_to_string(&journal).unwrap();
    assert!(
        lines.contains("\"event\":\"refused\"")
            && lines.contains("\"who\":\"Pixel\"")
            && lines.contains("server_team_pair")
            && lines.contains("server_team_overseer_set"),
        "{lines}"
    );

    // A computer: the code and the name left for the server as `team pair` leaves them.
    let mut laptop = Client::connect(&api, &token).await;
    let id = laptop
        .ok(
            "server_team_pair",
            json!({ "server": " team.example ", "code": "ABCD2345", "name": "Machine A" }),
        )
        .await;
    let id = id.as_str().unwrap().to_string();
    let request: crate::server::teampair::Request = serde_json::from_slice(
        &std::fs::read(teams.join(crate::server::teampair::REQUEST)).unwrap(),
    )
    .unwrap();
    assert_eq!(request.server, "team.example");
    assert_eq!(request.code, "ABCD2345");
    assert_eq!(request.name, "Machine A");
    assert_eq!(request.id, id);
    // No answer yet: the window asks again.
    assert_eq!(
        laptop
            .ok("server_team_pair_answer", json!({ "id": id }))
            .await,
        Value::Null
    );
    // The server answers (`teampair::serve_once`): the team and the six words, taken once.
    let words: Vec<String> = ["un", "deux", "trois", "quatre", "cinq", "six"]
        .map(String::from)
        .to_vec();
    std::fs::write(
        teams.join(crate::server::teampair::ANSWER),
        serde_json::to_vec(&crate::server::teampair::Answer {
            id: id.clone(),
            team: Some("Acme".into()),
            words: words.clone(),
            error: None,
        })
        .unwrap(),
    )
    .unwrap();
    let answer = laptop
        .ok("server_team_pair_answer", json!({ "id": id }))
        .await;
    assert_eq!(answer["team"], "Acme");
    assert_eq!(answer["words"], json!(words));
    assert!(!teams.join(crate::server::teampair::ANSWER).exists());
    // A request given up while the server has not taken it: dropped.
    let other = laptop
        .ok(
            "server_team_pair",
            json!({ "server": "team.example", "code": "WXYZ6789", "name": "" }),
        )
        .await;
    laptop
        .ok("server_team_pair_cancel", json!({ "id": other }))
        .await;
    assert!(!teams.join(crate::server::teampair::REQUEST).exists());
    // An empty code is refused.
    let refused = laptop
        .call(
            "server_team_pair",
            json!({ "server": "team.example", "code": " ", "name": "" }),
        )
        .await;
    assert!(
        matches!(&refused, ToClient::Reply { error: Some(_), .. }),
        "{refused:?}"
    );

    // The team's Overseer: on with its harness and its model, stopped, off; what it does, in the window's words.
    let state = laptop.ok("server_team_overseer", json!({})).await;
    assert_eq!(state["enabled"], false);
    assert_eq!(state["model"], crate::teamoverseer::DEFAULT_MODEL);
    assert!(
        !state["text"].as_str().unwrap().contains("escouade-server"),
        "{state}"
    );
    let on = laptop
        .ok(
            "server_team_overseer_set",
            json!({ "what": "on", "engine": "codex", "model": "gpt-5.5" }),
        )
        .await;
    assert_eq!(on["enabled"], true);
    assert_eq!(on["engine"], "codex");
    assert_eq!(on["model"], "gpt-5.5");
    let config = crate::teamoverseer_core::read_config(&teams);
    assert!(config.enabled && !config.stopped);
    assert_eq!(config.engine().as_str(), "codex");
    let stopped = laptop
        .ok("server_team_overseer_set", json!({ "what": "stop" }))
        .await;
    assert_eq!(stopped["stopped"], true);
    assert_eq!(stopped["engine"], "codex");
    let off = laptop
        .ok("server_team_overseer_set", json!({ "what": "off" }))
        .await;
    assert_eq!(off["enabled"], false);
    // On again: no longer stopped, its harness kept.
    let on = laptop
        .ok("server_team_overseer_set", json!({ "what": "on" }))
        .await;
    assert_eq!(on["stopped"], false);
    assert_eq!(on["engine"], "codex");
    // Neither any text for a harness nor another gesture.
    for args in [
        json!({ "what": "on", "engine": "claude; rm -rf /" }),
        json!({ "what": "restart" }),
    ] {
        let refused = laptop.call("server_team_overseer_set", args).await;
        assert!(
            matches!(&refused, ToClient::Reply { error: Some(_), .. }),
            "{refused:?}"
        );
    }

    // Every gesture journaled with who asked; never the code nor the words.
    let lines = std::fs::read_to_string(&journal).unwrap();
    assert!(
        !lines.contains("ABCD2345") && !lines.contains("quatre"),
        "{lines}"
    );
    let made = lines
        .lines()
        .map(|l| serde_json::from_str::<Value>(l).unwrap())
        .collect::<Vec<_>>();
    let by_laptop = |event: &str| {
        made.iter()
            .filter(|l| l["event"] == event && l["who"] == "Téléphone")
            .count()
    };
    assert_eq!(by_laptop("team-pair"), 2, "{lines}");
    assert_eq!(by_laptop("team-pair-answer"), 1, "{lines}");
    assert_eq!(by_laptop("team-pair-cancel"), 1, "{lines}");
    assert_eq!(by_laptop("team-overseer"), 4, "{lines}");
    assert!(made
        .iter()
        .any(|l| l["event"] == "team-pair-answer" && l["what"]["team"] == "Acme"));
    h.stop();
}

// ---------- ESC-35: the server backed up from a computer ----------

#[tokio::test(flavor = "multi_thread")]
async fn the_server_s_backup_is_a_computer_s_streamed_whole_and_journaled() {
    let (_dir, h, api, token) = served("remote-server-backup").await;
    let root = h.core.data.root().to_path_buf();
    let journal = crate::server::admin::journal_file(&root);
    let (pixel, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    // A phone: refused by its scope; should it be checked nowhere else, by the command, its refusal journaled.
    let mut phone = Client::connect(&api, &phone_token).await;
    for cmd in [
        "server_backup_start",
        "server_backup_read",
        "server_backup_end",
    ] {
        let refused = phone.call(cmd, json!({ "id": "x", "saved": false })).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    let refused = remoteapi::as_caller(remoteapi::Client::Remote(9), pixel.id.clone(), || {
        crate::commands::server_backup_start(remoteapi::State::of_test(&h.core), None)
    });
    assert!(refused.is_err());
    // The computer's side (a file of this machine): never served at a distance.
    let mut laptop = Client::connect(&api, &token).await;
    for cmd in ["backup_seal_open", "backup_unseal"] {
        let refused = laptop
            .call(cmd, json!({ "path": "/tmp/x", "passphrase": "une phrase longue", "server": "s", "version": "v", "from": "a", "to": "b" }))
            .await;
        assert_eq!(
            code_of(&refused),
            Some(codes::DESK_ONLY),
            "{cmd}: {refused:?}"
        );
    }

    // A core that is not a server's: refused.
    let not = laptop.call("server_backup_start", json!({})).await;
    assert!(
        format!("{not:?}").contains("serveur") || format!("{not:?}").contains("server"),
        "{not:?}"
    );
    crate::server::status::write(
        &h.core.data,
        &crate::server::status::Status {
            pid: std::process::id(),
            version: "2.3.0".into(),
            api: "127.0.0.1:46480".into(),
            socket: None,
            started_at: 1_000,
            at: crate::model::now_ms(),
            busy: None,
            turns: 0,
            supervisor: Some(crate::server::status::Supervisor::Docker),
            update: None,
        },
    )
    .unwrap();
    std::fs::write(root.join("secrets.json"), "{\"k\":\"v\"}").unwrap();
    // The server's home, the test's own (never the user's): a harness's account in it.
    let home = _dir.join("home");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::write(home.join(".claude").join(".credentials.json"), "{}").unwrap();
    crate::server::backup::set_test_home(&root, &home);

    // A computer: the archive whole, by chunks, then its end journaled with who asked.
    let started = laptop
        .ok("server_backup_start", json!({ "projects": false }))
        .await;
    let id = started["id"].as_str().unwrap().to_string();
    assert!(started["parts"][0]
        .as_str()
        .unwrap()
        .ends_with(root.file_name().unwrap().to_str().unwrap()));
    let mut archive = Vec::new();
    loop {
        let (bytes, _) = laptop
            .call_bytes("server_backup_read", json!({ "id": id }))
            .await;
        if bytes.is_empty() {
            break;
        }
        archive.extend(bytes);
    }
    let mut names = Vec::new();
    let mut tar = tar::Archive::new(flate2::read::GzDecoder::new(archive.as_slice()));
    for e in tar.entries().unwrap() {
        names.push(
            e.unwrap()
                .path()
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/"),
        );
    }
    assert!(
        names.iter().any(|n| n.ends_with("/state.json")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|n| n.ends_with("/secrets.json")),
        "{names:?}"
    );
    assert!(
        names.iter().any(|n| n == "home/.claude/.credentials.json"),
        "{names:?}"
    );
    let summary = laptop
        .ok("server_backup_end", json!({ "id": id, "saved": true }))
        .await;
    assert!(summary["files"].as_u64().unwrap() >= 2, "{summary}");
    let lines = std::fs::read_to_string(&journal).unwrap();
    let all: Vec<Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        all.iter().any(|l| l["event"] == "refused"
            && l["who"] == "Pixel"
            && l["what"]["command"] == "server_backup_start"),
        "{lines}"
    );
    assert!(
        all.iter().any(|l| l["event"] == "backup-start"
            && l["who"] == "Téléphone"
            && l["what"]["projects"] == false),
        "{lines}"
    );
    assert!(
        all.iter().any(|l| l["event"] == "backup"
            && l["who"] == "Téléphone"
            && l["what"]["sent"].as_u64() == Some(archive.len() as u64)),
        "{lines}"
    );
    // Nothing of the archive left on the server.
    assert!(!root.join(crate::server::backup::TEMP).exists());
    h.stop();
}

// ---------- ESC-78: the server restored from a computer ----------

fn as_a_server(h: &Headless) {
    crate::server::status::write(
        &h.core.data,
        &crate::server::status::Status {
            pid: std::process::id(),
            version: "2.3.0".into(),
            api: "127.0.0.1:46480".into(),
            socket: None,
            started_at: 1_000,
            at: crate::model::now_ms(),
            busy: None,
            turns: 0,
            supervisor: Some(crate::server::status::Supervisor::Docker),
            update: None,
        },
    )
    .unwrap();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_backup_is_restored_on_a_new_server_by_a_computer_alone_checked_and_journaled() {
    let (dir, h, api, token) = served("remote-server-restore").await;
    let root = h.core.data.root().to_path_buf();
    let journal = crate::server::admin::journal_file(&root);
    let (pixel, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    // Should the scope be checked nowhere else, the command refuses a phone and journals it.
    let refused = remoteapi::as_caller(remoteapi::Client::Remote(9), pixel.id.clone(), || {
        crate::commands::server_restore_start(remoteapi::State::of_test(&h.core), 10)
    });
    assert!(refused.is_err());
    let mut phone = Client::connect(&api, &phone_token).await;
    for cmd in [
        "server_restore_check",
        "server_restore_start",
        "server_restore_write",
        "server_restore_finish",
        "server_restore_cancel",
        "server_restore_status",
    ] {
        let refused = phone.call(cmd, json!({ "id": "x", "size": 1 })).await;
        assert_eq!(code_of(&refused), Some(codes::SCOPE), "{cmd}: {refused:?}");
    }
    let mut laptop = Client::connect(&api, &token).await;
    for cmd in [
        "backup_restore_open",
        "backup_restore_read",
        "backup_restore_close",
    ] {
        let refused = laptop
            .call(
                cmd,
                json!({ "from": "/tmp/x", "passphrase": "une phrase longue", "handle": "h" }),
            )
            .await;
        assert_eq!(
            code_of(&refused),
            Some(codes::DESK_ONLY),
            "{cmd}: {refused:?}"
        );
    }
    // A core that is not a server's: refused.
    let not = laptop
        .call("server_restore_start", json!({ "size": 10 }))
        .await;
    assert!(
        format!("{not:?}").contains("serveur") || format!("{not:?}").contains("server"),
        "{not:?}"
    );
    as_a_server(&h);
    let home = dir.join("home");
    std::fs::create_dir_all(home.join(".claude")).unwrap();
    std::fs::write(home.join(".claude").join("fresh.txt"), "new").unwrap();
    crate::server::backup::set_test_home(&root, &home);

    // A backup of another server, its account in it.
    let before = dir.join("before");
    let bdata = before.join(".escouade");
    std::fs::create_dir_all(&bdata).unwrap();
    std::fs::write(bdata.join("state.json"), "{\"projects\":[]}").unwrap();
    std::fs::create_dir_all(before.join(".claude")).unwrap();
    std::fs::write(
        before.join(".claude").join(".credentials.json"),
        "{\"old\":1}",
    )
    .unwrap();
    let ps = crate::server::backup::parts(&before, &bdata, &[], false);
    let (_, gz) = crate::server::backup::archive(Vec::new(), &bdata, &ps, &[]).unwrap();

    let check = laptop.ok("server_restore_check", json!({})).await;
    assert_eq!(check["fresh"], true, "{check}");
    let id = laptop
        .ok("server_restore_start", json!({ "size": gz.len() + 10 }))
        .await;
    let id = id.as_str().unwrap().to_string();
    for part in gz.chunks(4096) {
        let r = laptop
            .call_body(
                "server_restore_write",
                json!({}),
                &[("x-restore", &id)],
                part,
            )
            .await;
        assert!(matches!(r, ToClient::Reply { error: None, .. }), "{r:?}");
    }
    let report = laptop
        .ok("server_restore_finish", json!({ "id": id }))
        .await;
    assert!(report["files"].as_u64().unwrap() >= 2, "{report}");
    assert_eq!(report["harnesses"][0], ".claude");
    // Written apart, nothing live touched, the switch ready for the restart.
    assert!(crate::server::restore::staging(&root).join("tree").exists());
    assert_eq!(
        std::fs::read_to_string(home.join(".claude").join("fresh.txt")).unwrap(),
        "new"
    );
    let again = laptop.ok("server_restore_check", json!({})).await;
    assert_eq!(again["pending"], true, "{again}");
    assert!(laptop
        .ok("server_restore_status", json!({}))
        .await
        .is_null());

    let lines = std::fs::read_to_string(&journal).unwrap();
    let all: Vec<Value> = lines
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert!(
        all.iter()
            .any(|l| l["event"] == "refused" && l["who"] == "Pixel"),
        "{lines}"
    );
    assert!(
        all.iter()
            .any(|l| l["event"] == "restore-start" && l["who"] == "Téléphone"),
        "{lines}"
    );
    assert!(
        all.iter().any(|l| l["event"] == "restore-ready"
            && l["who"] == "Téléphone"
            && l["what"]["harnesses"][0] == ".claude"),
        "{lines}"
    );
    let _ = std::fs::remove_dir_all(crate::server::restore::staging(&root));
    h.stop();
}

#[tokio::test(flavor = "multi_thread")]
async fn a_server_in_use_is_refused_a_restoration_and_the_refusal_journaled() {
    let (dir, h, api, token) = served("remote-server-restore-used").await;
    let root = h.core.data.root().to_path_buf();
    as_a_server(&h);
    let mut laptop = Client::connect(&api, &token).await;
    project(&mut laptop, &dir).await;
    let check = laptop.ok("server_restore_check", json!({})).await;
    assert_eq!(check["fresh"], false, "{check}");
    assert_eq!(check["projects"], 1, "{check}");
    let refused = laptop
        .call("server_restore_start", json!({ "size": 10 }))
        .await;
    let said = format!("{refused:?}");
    assert!(said.contains("neuf") || said.contains("new"), "{said}");
    assert!(!crate::server::restore::staging(&root).exists());
    let lines = std::fs::read_to_string(crate::server::admin::journal_file(&root)).unwrap();
    assert!(lines.contains("\"event\":\"restore-refused\""), "{lines}");
    h.stop();
}

// The harness of a ticket chosen by a client at a distance (ESC-38): the core judges it by the policies as it judges the
// window's and the MCP server's choice, refused with who imposes it; the one allowed is made.
#[tokio::test(flavor = "multi_thread")]
async fn a_client_at_a_distance_is_refused_a_ticket_on_a_harness_the_policies_take_out() {
    let (dir, h, api, token) = served("remote-harness-policy").await;
    let mut c = Client::connect(&api, &token).await;
    c.ok("subscribe", json!({"channel": "__CHANNEL__:1"})).await;
    let p = project(&mut c, &dir).await;
    h.core.set_managed(crate::locks::Managed {
        values: [(
            crate::locks::HARNESSES.to_string(),
            (json!(["claude"]), "test".to_string()),
        )]
        .into(),
        warnings: Vec::new(),
    });
    let draft = |engine: &str| json!({ "projectId": p["id"], "draft": { "title": "Sur un harness", "engine": engine } });
    match c.call("ticket_create", draft("codex")).await {
        ToClient::Reply { error: Some(e), .. } => {
            assert!(
                e.to_string().contains("par la stratégie de ce poste"),
                "{e:?}"
            )
        }
        other => panic!("not refused: {other:?}"),
    }
    assert!(h.core.tickets.read().is_empty(), "nothing made");
    let made = c.ok("ticket_create", draft("claude")).await;
    assert_eq!(made["engine"], "claude", "{made}");
    h.stop();
}

// ---------- an account removed at a distance (ESC-79, PR #69) ----------

// `account_remove` at a distance: `purge` present deletes (here refused, the folder out of the accounts' folder, and said
// in `problems`), absent (a client of before ESC-79) or false deletes nothing; `AccountRemoved` comes back whole.
#[tokio::test(flavor = "multi_thread")]
async fn an_account_removed_at_a_distance_is_purged_only_when_the_client_asks_and_says_what_failed()
{
    let (dir, h, api, token) = served("remote-account-remove").await;
    let root = h.core.data.accounts_of(crate::model::EngineId::CLAUDE);
    let inside = |id: &str| root.join(id);
    let outside = dir.join("ailleurs-pro");
    for d in [inside("absent"), inside("non"), outside.clone()] {
        std::fs::create_dir_all(&d).unwrap();
    }
    {
        let mut s = h.core.settings.read().clone();
        for (id, folder) in [
            ("absent", inside("absent")),
            ("non", inside("non")),
            ("dehors", outside.clone()),
        ] {
            s.accounts.push(crate::model::Account {
                id: id.into(),
                name: id.into(),
                engine: crate::model::EngineId::CLAUDE,
                config_dir: folder.to_string_lossy().into(),
                ..Default::default()
            });
        }
        h.core.save_settings(s).unwrap();
    }
    let mut c = Client::connect(&api, &token).await;
    let ids = |v: &Value| -> Vec<String> {
        v["accounts"]
            .as_array()
            .unwrap_or_else(|| panic!("{v:#}"))
            .iter()
            .map(|a| a["id"].as_str().unwrap().to_string())
            .collect()
    };
    // Absent: an older client; removed, its folder left on the disk.
    let done = c.ok("account_remove", json!({ "id": "absent" })).await;
    assert!(!ids(&done).contains(&"absent".to_string()), "{done:#}");
    assert_eq!(done["problems"], json!([]));
    assert!(inside("absent").is_dir());
    // False: the same.
    let done = c
        .ok("account_remove", json!({ "id": "non", "purge": false }))
        .await;
    assert!(!ids(&done).contains(&"non".to_string()), "{done:#}");
    assert_eq!(done["problems"], json!([]));
    assert!(inside("non").is_dir());
    // Present: the purge is asked; a folder out of the accounts' folder is never touched, and the client is told why.
    let done = c
        .ok("account_remove", json!({ "id": "dehors", "purge": true }))
        .await;
    assert!(!ids(&done).contains(&"dehors".to_string()), "{done:#}");
    let problems = done["problems"].as_array().unwrap();
    assert_eq!(problems.len(), 1, "{done:#}");
    assert!(outside.is_dir());
    assert!(h
        .core
        .settings
        .read()
        .accounts
        .iter()
        .all(|a| !["absent", "non", "dehors"].contains(&a.id.as_str())));
    h.stop();
}

// ---------- HSTS, a phone's folders (SR8G-07) ----------

/// On: the page served at a declared name (https, behind a proxy or by the server's own certificate) tells the browser
/// to come back in https alone (`Strict-Transport-Security`); on the loopback, in http, it does not.
#[tokio::test(flavor = "multi_thread")]
async fn on_the_page_of_a_declared_name_asks_https_from_now_on_and_the_loopback_s_does_not() {
    let (_dir, _h, api, _token) = served("remote-page-hsts").await;
    api.allow_hosts(vec!["escouade.example.org".to_string()]);
    api.serve_page(Some(test_page()));
    let named = raw_answer(
        &api,
        Via::Loopback,
        "GET / HTTP/1.1\r\nHost: escouade.example.org\r\n\r\n",
    )
    .await
    .expect("an answer");
    assert_eq!(named.status, 200);
    let hsts = named
        .header("strict-transport-security")
        .expect("HSTS on the declared name");
    assert!(hsts.starts_with("max-age="), "{hsts}");
    let age: u64 = hsts["max-age=".len()..]
        .split(';')
        .next()
        .unwrap()
        .parse()
        .unwrap();
    assert!(age >= 180 * 24 * 3600, "{hsts}");
    // Its refusals too: the browser learns it whatever it asked.
    let refused = raw_answer(
        &api,
        Via::Loopback,
        "POST / HTTP/1.1\r\nHost: escouade.example.org\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(refused.status, 405);
    assert!(refused.header("strict-transport-security").is_some());
    let local = raw_answer(
        &api,
        Via::Loopback,
        "GET / HTTP/1.1\r\nHost: 127.0.0.1:8765\r\n\r\n",
    )
    .await
    .unwrap();
    assert_eq!(local.status, 200);
    assert!(local.header("strict-transport-security").is_none());
}

/// A phone lists the folders of its home and of the projects alone (SR8G-07): the root of the machine is refused to it,
/// served to a computer.
#[tokio::test(flavor = "multi_thread")]
async fn a_phone_lists_the_folders_of_the_home_and_the_projects_alone() {
    let (_dir, h, api, token) = served("remote-phone-browse").await;
    let (_, phone_token) = api
        .devices()
        .add_as("Pixel", None, remoteapi::Scope::Phone, None)
        .unwrap();
    let root = if cfg!(windows) {
        // The disk of the data folder, whatever the letter.
        let data = h.core.data.root().to_string_lossy().to_string();
        format!("{}\\", &data[..2])
    } else {
        "/".to_string()
    };
    let mut phone = Client::connect(&api, &phone_token).await;
    let refused = phone.call("fs_browse", json!({ "path": root })).await;
    assert!(
        matches!(&refused, ToClient::Reply { error: Some(_), .. }),
        "the root served to a phone: {refused:?}"
    );
    // A project's folder outside the home is its, and what is inside it.
    let project = crate::paths::test_dir("remote-phone-browse-project");
    std::fs::create_dir_all(project.join("src")).unwrap();
    h.core
        .add_project(
            &project.to_string_lossy(),
            "Projet",
            "#336699",
            false,
            None,
            false,
            None,
        )
        .await
        .unwrap();
    let listed = phone
        .ok("fs_browse", json!({ "path": project.to_string_lossy() }))
        .await;
    assert_eq!(listed["entries"][0]["name"], json!("src"));
    phone
        .ok(
            "fs_browse",
            json!({ "path": project.join("src").to_string_lossy() }),
        )
        .await;
    // Above it, refused, `..` and all (unless the folder of the tests is in the home, as on some runners).
    let in_home = dirs::home_dir()
        .and_then(|home| std::fs::canonicalize(home).ok())
        .zip(std::fs::canonicalize(project.join("..")).ok())
        .is_some_and(|(home, above)| above.starts_with(home));
    if !in_home {
        let above = phone
            .call(
                "fs_browse",
                json!({ "path": project.join("..").to_string_lossy() }),
            )
            .await;
        assert!(
            matches!(&above, ToClient::Reply { error: Some(_), .. }),
            "{above:?}"
        );
    }
    // A computer lists the root.
    let mut laptop = Client::connect(&api, &token).await;
    let served = laptop.ok("fs_browse", json!({ "path": root })).await;
    assert!(served["entries"].is_array());
    h.stop();
}
