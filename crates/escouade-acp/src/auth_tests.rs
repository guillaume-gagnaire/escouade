//! ESC-20 (Grok Build, GB-2): a harness whose manifest says `acp.authenticate` is signed in after `initialize`, by the
//! method of a key for an account by its key, else by the sign-in it keeps; none that fits, or a refusal, and the agent
//! says « Connecte ce compte » with no session and no turn. Without the field, nothing changes. The client alone, then on
//! the fake ACP agent (`tests/fixtures/fake-acp.mjs`, `FAKE_ACP_AUTH`) for real.

use super::*;
use std::io::{BufRead, BufReader, Write as _};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const AGENT: &str = "agent-20";

fn decl(authenticate: Option<Value>) -> HarnessDecl {
    let mut acp = json!({ "args": ["agent", "stdio"] });
    if let Some(a) = authenticate {
        acp["authenticate"] = a;
    }
    serde_json::from_value(json!({ "id": "grok", "name": "Grok Build", "acp": acp })).unwrap()
}

fn attach(lang: &str) -> Attach {
    Attach {
        agent: AGENT.into(),
        cwd: "/w".into(),
        lang: lang.into(),
        ..Attach::default()
    }
}

fn params(lang: &str, by_key: bool, start: StartAt) -> LaunchParams {
    LaunchParams {
        agent: AGENT.into(),
        cwd: "/w".into(),
        mode: "default".into(),
        lang: lang.into(),
        by_key,
        start,
        ..LaunchParams::default()
    }
}

/// The lines among `items`, as JSON.
fn lines(items: &[Item]) -> Vec<Value> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Write { line } => serde_json::from_str(line).ok(),
            _ => None,
        })
        .collect()
}

fn methods(lines: &[Value]) -> Vec<String> {
    lines
        .iter()
        .filter_map(|l| l["method"].as_str().map(str::to_string))
        .collect()
}

fn heard(a: &mut Agent, msg: Value) -> Vec<Item> {
    a.frames(&[msg.to_string()])
}

fn notices(items: &[Item]) -> Vec<String> {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Notice { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

/// Grok Build's methods, as its official example of ACP names them.
fn grok_methods() -> Value {
    json!([
        { "id": "xai.api_key", "name": "xAI API key", "description": "Uses XAI_API_KEY" },
        { "id": "cached_token", "name": "Cached sign-in" }
    ])
}

/// The agent of `d` launched, a message sent before its session, and its `initialize` answered with `auth`.
fn initialized(
    d: &HarnessDecl,
    lang: &str,
    by_key: bool,
    start: StartAt,
    auth: Value,
) -> (Agent, Vec<Item>) {
    let mut a = Agent::new(&attach(lang), d, "2.3.0");
    a.launch(&params(lang, by_key, start)).unwrap();
    assert!(
        a.send("bonjour").is_empty(),
        "a message waits for the session"
    );
    let items = heard(
        &mut a,
        json!({ "jsonrpc": "2.0", "id": 1, "result": {
            "protocolVersion": 1, "agentCapabilities": { "loadSession": true }, "authMethods": auth
        } }),
    );
    (a, items)
}

#[test]
fn an_account_by_its_key_is_signed_in_by_the_key_s_method_then_its_session_opens() {
    let d = decl(Some(json!(true)));
    let (mut a, items) = initialized(&d, "fr", true, StartAt::New, grok_methods());
    let asked = lines(&items);
    assert_eq!(methods(&asked), ["authenticate"], "{items:?}");
    assert_eq!(asked[0]["params"], json!({ "methodId": "xai.api_key" }));
    let id = asked[0]["id"].clone();
    let items = heard(&mut a, json!({ "jsonrpc": "2.0", "id": id, "result": {} }));
    assert_eq!(methods(&lines(&items)), ["session/new"], "{items:?}");
    let n = lines(&items)[0]["id"].clone();
    let items = heard(
        &mut a,
        json!({ "jsonrpc": "2.0", "id": n, "result": { "sessionId": "s-1" } }),
    );
    assert!(
        items
            .iter()
            .any(|i| matches!(i, Item::Start { session: Some(s) } if s == "s-1")),
        "{items:?}"
    );
    assert!(
        methods(&lines(&items)).contains(&"session/prompt".to_string()),
        "{items:?}"
    );
}

#[test]
fn an_account_signed_in_on_the_machine_keeps_its_sign_in() {
    let d = decl(Some(json!(true)));
    let (_, items) = initialized(&d, "fr", false, StartAt::New, grok_methods());
    let asked = lines(&items);
    assert_eq!(methods(&asked), ["authenticate"]);
    assert_eq!(asked[0]["params"]["methodId"], "cached_token");
}

#[test]
fn the_order_the_manifest_says_is_followed_and_a_method_it_does_not_name_is_never_chosen() {
    let offered = json!([
        { "id": "agent_login", "name": "Browser" },
        { "id": "cached_token", "name": "Cached" },
        { "id": "xai.api_key", "name": "Key" },
        { "id": "OPENAI_KEY", "name": "Other key", "type": "env_var" }
    ]);
    let d = decl(Some(json!(["cached_token", "xai.api_key"])));
    let (_, items) = initialized(&d, "fr", false, StartAt::New, offered.clone());
    assert_eq!(lines(&items)[0]["params"]["methodId"], "cached_token");
    let (_, items) = initialized(&d, "fr", true, StartAt::New, offered.clone());
    assert_eq!(lines(&items)[0]["params"]["methodId"], "xai.api_key");
    // `true`: the agent's own order, a key's method known by its type too.
    let d = decl(Some(json!(true)));
    let (_, items) = initialized(&d, "fr", false, StartAt::New, offered.clone());
    assert_eq!(lines(&items)[0]["params"]["methodId"], "agent_login");
    let mut by_type = offered;
    by_type.as_array_mut().unwrap().remove(2);
    let (_, items) = initialized(&d, "fr", true, StartAt::New, by_type);
    assert_eq!(lines(&items)[0]["params"]["methodId"], "OPENAI_KEY");
}

#[test]
fn a_session_to_resume_is_loaded_once_signed_in() {
    let d = decl(Some(json!(true)));
    let resume = StartAt::Resume {
        session: "s-old".into(),
    };
    let (mut a, items) = initialized(&d, "fr", false, resume, grok_methods());
    let asked = lines(&items);
    assert_eq!(methods(&asked), ["authenticate"]);
    let items = heard(
        &mut a,
        json!({ "jsonrpc": "2.0", "id": asked[0]["id"], "result": {} }),
    );
    let next = lines(&items);
    assert_eq!(methods(&next), ["session/load"], "{items:?}");
    assert_eq!(next[0]["params"]["sessionId"], "s-old");
}

/// No session asked, no prompt sent: the message waiting ends in error, the account to connect said.
fn no_turn(items: &[Item]) -> String {
    let asked = methods(&lines(items));
    assert!(
        !asked.iter().any(|m| m.starts_with("session/")),
        "no session nor turn: {asked:?}"
    );
    let said = notices(items);
    assert_eq!(said.len(), 1, "{items:?}");
    let turn_error = items.iter().find_map(|i| match i {
        Item::Turn { error, .. } => error.clone(),
        _ => None,
    });
    assert_eq!(turn_error.as_deref(), Some(said[0].as_str()), "{items:?}");
    said[0].clone()
}

#[test]
fn no_method_that_fits_says_connect_this_account_with_no_turn_in_both_languages() {
    // A key's account, and no key's method among those it offers.
    let d = decl(Some(json!(true)));
    let only_kept = json!([{ "id": "cached_token", "name": "Cached" }]);
    let (_, items) = initialized(&d, "fr", true, StartAt::New, only_kept.clone());
    let said = no_turn(&items);
    assert!(
        said.starts_with(
            "Connecte ce compte : Grok Build n’ouvre pas la session de l’agent sans connexion"
        ) && said
            .contains("il n’offre pas de connexion par clé d’API (ses méthodes : cached_token)")
            && said.contains("« Changer la clé… »"),
        "{said}"
    );
    let (_, items) = initialized(&d, "en", true, StartAt::New, only_kept);
    let said = no_turn(&items);
    assert!(
        said.starts_with(
            "Connect this account: Grok Build doesn’t open the agent’s session without a sign-in"
        ) && said.contains("it offers no sign-in by API key (its methods: cached_token)"),
        "{said}"
    );
    // A machine's account, and the manifest names none of what it offers.
    let d = decl(Some(json!(["cached_token"])));
    let (_, items) = initialized(
        &d,
        "fr",
        false,
        StartAt::New,
        json!([{ "id": "agent_login" }]),
    );
    let said = no_turn(&items);
    assert!(
        said.starts_with("Connecte ce compte")
            && said.contains(
                "il n’offre pas de connexion gardée sur cette machine (ses méthodes : agent_login)"
            )
            && said.contains("Connecte-le dans Réglages › Comptes"),
        "{said}"
    );
}

#[test]
fn a_refused_sign_in_says_connect_this_account_with_no_turn_in_both_languages() {
    let d = decl(Some(json!(true)));
    for (lang, start) in [
        ("fr", "Connecte ce compte : "),
        ("en", "Connect this account: "),
    ] {
        let (mut a, items) = initialized(&d, lang, false, StartAt::New, grok_methods());
        let id = lines(&items)[0]["id"].clone();
        let items = heard(
            &mut a,
            json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32000, "message": "token expired" } }),
        );
        let said = no_turn(&items);
        assert!(
            said.starts_with(start) && said.contains("token expired"),
            "{said}"
        );
        // The message that waited is not sent later.
        assert!(a.send("encore").is_empty());
    }
}

#[test]
fn a_session_refused_as_unauthenticated_says_connect_this_account() {
    let d = decl(Some(json!(true)));
    // It offers no method, but asks for one when the session opens.
    let (mut a, items) = initialized(&d, "fr", false, StartAt::New, json!([]));
    let asked = lines(&items);
    assert_eq!(
        methods(&asked),
        ["session/new"],
        "a harness that offers no method needs none"
    );
    let items = heard(
        &mut a,
        json!({ "jsonrpc": "2.0", "id": asked[0]["id"], "error": { "code": -32000, "message": "Authentication required" } }),
    );
    let said = notices(&items);
    assert!(
        said[0].starts_with("Connecte ce compte") && said[0].contains("Authentication required"),
        "{said:?}"
    );
}

#[test]
fn without_the_field_nothing_is_sent_and_nothing_is_said_differently() {
    for field in [None, Some(json!(false))] {
        let d = decl(field);
        let (mut a, items) = initialized(&d, "fr", true, StartAt::New, grok_methods());
        let asked = lines(&items);
        assert_eq!(methods(&asked), ["session/new"], "{items:?}");
        let items = heard(
            &mut a,
            json!({ "jsonrpc": "2.0", "id": asked[0]["id"], "error": { "code": -32000, "message": "Authentication required" } }),
        );
        let said = notices(&items);
        assert!(
            said[0].starts_with("Grok Build n’a pas ouvert la session de l’agent"),
            "{said:?}"
        );
    }
}

#[test]
fn the_field_reads_true_or_an_order_and_is_written_back_only_when_set() {
    let a: AcpDecl = serde_json::from_value(json!({ "authenticate": true })).unwrap();
    assert!(a.authenticate.as_ref().unwrap().wanted());
    let a: AcpDecl = serde_json::from_value(json!({ "authenticate": ["cached_token"] })).unwrap();
    assert_eq!(a.authenticate.as_ref().unwrap().order(), ["cached_token"]);
    let a: AcpDecl = serde_json::from_value(json!({ "authenticate": false })).unwrap();
    assert!(!a.authenticate.as_ref().unwrap().wanted());
    let a: AcpDecl = serde_json::from_value(json!({})).unwrap();
    assert!(serde_json::to_value(&a)
        .unwrap()
        .get("authenticate")
        .is_none());
}

// ---- On the fake ACP agent, for real.

/// The fake ACP agent of the repository, driven by this client.
struct Live {
    child: Child,
    stdin: ChildStdin,
    from: mpsc::Receiver<String>,
    agent: Agent,
    items: Vec<Item>,
    log: std::path::PathBuf,
}

fn fixtures() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/fixtures")
}

impl Live {
    fn start(name: &str, d: &HarnessDecl, by_key: bool, env: &[(&str, &str)]) -> Live {
        let dir =
            std::env::temp_dir().join(format!("escouade-acp-esc20-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let log = dir.join("fake-acp.jsonl");
        let mut agent = Agent::new(&attach("fr"), d, "2.3.0");
        let launch = agent
            .launch(&LaunchParams {
                cwd: dir.to_string_lossy().into_owned(),
                ..params("fr", by_key, StartAt::New)
            })
            .unwrap();
        let mut cmd = Command::new("node");
        cmd.arg(fixtures().join("fake-acp.mjs"))
            .args(&launch.args)
            .current_dir(&dir)
            .env("FAKE_ACP_HOME", dir.join("home"))
            .env("FAKE_ACP_LOG", &log)
            .env_remove("FAKE_ACP_KEY")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null());
        for (k, v) in env {
            cmd.env(k, v);
        }
        let mut child = cmd.spawn().expect("node runs the fake ACP agent");
        let stdout = child.stdout.take().unwrap();
        let (tx, from) = mpsc::channel();
        std::thread::spawn(move || {
            for l in BufReader::new(stdout).lines().map_while(Result::ok) {
                if tx.send(l).is_err() {
                    break;
                }
            }
        });
        let stdin = child.stdin.take().unwrap();
        let mut live = Live {
            child,
            stdin,
            from,
            agent,
            items: Vec::new(),
            log,
        };
        live.write(&launch.writes);
        live
    }

    fn write(&mut self, lines: &[String]) {
        for l in lines {
            writeln!(self.stdin, "{l}").unwrap();
        }
        self.stdin.flush().unwrap();
    }

    fn send(&mut self, text: &str) {
        let lines = self.agent.send(text);
        self.write(&lines);
    }

    /// Reads the agent and writes back what the client answers, until `done` holds of the items so far.
    fn until(&mut self, what: &str, done: impl Fn(&[Item]) -> bool) {
        while !done(&self.items) {
            let l = self
                .from
                .recv_timeout(Duration::from_secs(20))
                .unwrap_or_else(|_| panic!("no {what}: {:#?}", self.items));
            let items = self.agent.frames(&[l]);
            let back: Vec<String> = items
                .iter()
                .filter_map(|i| match i {
                    Item::Write { line } => Some(line.clone()),
                    _ => None,
                })
                .collect();
            self.write(&back);
            self.items.extend(items);
        }
    }

    /// What the client sent the fake, by its log.
    fn sent(&self) -> Vec<Value> {
        std::fs::read_to_string(&self.log)
            .unwrap_or_default()
            .lines()
            .filter_map(|l| serde_json::from_str::<Value>(l).ok())
            .filter(|l| l["dir"] == "c2s")
            .map(|l| l["msg"].clone())
            .collect()
    }
}

impl Drop for Live {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

fn turn_ended(items: &[Item]) -> bool {
    items.iter().any(|i| matches!(i, Item::Turn { .. }))
}

fn texts(items: &[Item]) -> String {
    items
        .iter()
        .filter_map(|i| match i {
            Item::Text { text, .. } => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn authenticated_by(sent: &[Value]) -> Vec<String> {
    sent.iter()
        .filter(|m| m["method"] == "authenticate")
        .map(|m| {
            m["params"]["methodId"]
                .as_str()
                .unwrap_or_default()
                .to_string()
        })
        .collect()
}

#[test]
fn on_the_fake_agent_that_asks_for_it_the_key_s_method_or_the_kept_sign_in_opens_the_session() {
    let d = decl(Some(json!(true)));
    for (name, by_key, env, method) in [
        (
            "key",
            true,
            vec![("FAKE_ACP_AUTH", "1"), ("FAKE_ACP_KEY", "xai-test")],
            "xai.api_key",
        ),
        ("kept", false, vec![("FAKE_ACP_AUTH", "1")], "cached_token"),
    ] {
        let mut live = Live::start(name, &d, by_key, &env);
        live.send("bonjour");
        live.until("the end of the turn", turn_ended);
        let said = texts(&live.items);
        assert!(
            said.contains("Faux ACP a reçu : bonjour"),
            "{name}: {:#?}",
            live.items
        );
        assert!(notices(&live.items).is_empty(), "{name}: {:#?}", live.items);
        let sent = live.sent();
        assert_eq!(authenticated_by(&sent), [method], "{name}");
        let order: Vec<&str> = sent.iter().filter_map(|m| m["method"].as_str()).collect();
        assert_eq!(
            &order[..3],
            ["initialize", "authenticate", "session/new"],
            "{name}: {order:?}"
        );
    }
}

#[test]
fn on_the_fake_agent_a_refused_sign_in_or_none_that_fits_says_connect_this_account_and_runs_no_turn(
) {
    let d = decl(Some(json!(true)));
    for (name, by_key, env, method) in [
        // Its key's method, but no key given: refused.
        (
            "no-key",
            true,
            vec![("FAKE_ACP_AUTH", "1")],
            Some("xai.api_key"),
        ),
        (
            "refused",
            false,
            vec![
                ("FAKE_ACP_AUTH", "1"),
                ("FAKE_ACP_AUTH_REFUSE", "cached_token"),
            ],
            Some("cached_token"),
        ),
        // It offers no key's method to an account by its key.
        (
            "none-fits",
            true,
            vec![("FAKE_ACP_AUTH", "cached_token")],
            None,
        ),
    ] {
        let mut live = Live::start(name, &d, by_key, &env);
        live.send("bonjour");
        live.until("the end of the turn", turn_ended);
        let said = notices(&live.items);
        assert_eq!(said.len(), 1, "{name}: {:#?}", live.items);
        assert!(
            said[0].starts_with("Connecte ce compte : Faux")
                || said[0].starts_with("Connecte ce compte : Grok Build"),
            "{name}: {said:?}"
        );
        let sent = live.sent();
        let asked: Vec<&str> = sent.iter().filter_map(|m| m["method"].as_str()).collect();
        assert!(
            !asked.iter().any(|m| m.starts_with("session/")),
            "{name}: no session nor turn: {asked:?}"
        );
        assert_eq!(
            authenticated_by(&sent),
            method.into_iter().collect::<Vec<_>>(),
            "{name}"
        );
    }
}

#[test]
fn on_the_fake_agent_that_asks_nothing_the_field_sends_nothing() {
    let d = decl(Some(json!(true)));
    let mut live = Live::start("nothing-asked", &d, false, &[]);
    live.send("bonjour");
    live.until("the end of the turn", turn_ended);
    assert!(
        texts(&live.items).contains("Faux ACP a reçu : bonjour"),
        "{:#?}",
        live.items
    );
    assert!(authenticated_by(&live.sent()).is_empty());
}
