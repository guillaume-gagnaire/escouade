//! The protocol of the remote API (ESC-834, `docs/REMOTE.md`, « Le protocole et ses versions »): a client and a server
//! go together by it, never by their versions of Escouade; the rule of before for a client that says none; the side to
//! update; and the guard of its shape, frozen in `remoteapi/protocol-shape.txt`.
//!
//! **The shape** is read from the sources (`syn`): each command served at a distance (its scope, its class, its
//! arguments and its result), each message of `proto` (`ToServer`, `ToClient`, the binary frames, the codes of the
//! refusals) and the events (`subscribe`'s through its channel, the host's), each with the types they carry, followed
//! into their definitions in the workspace (their `serde` attributes kept, their docs not). Only a type that goes on
//! the wire is followed: one that derives or implements `Serialize` or `Deserialize` (ESC-853: the names are matched
//! alone, and a homonym of the core's own, never serialized, led the hash to `Core` and `AgentRt`). A type is found by
//! its path (ESC-881): the path written, else the type of that name in the module that cites it, else its `use` (or a
//! glob's); its name alone is the fallback (a `pub use` lost, a macro's). One line by command or message, with a hash
//! of all it carries.
//!
//! When it changes, [`the_shape_of_the_protocol_follows_its_number_or_its_note_additive`] fails until either:
//! - the number is raised (`PROTOCOL` in `remoteapi/proto.rs`, and `src/lib/protocol.ts`, `escouade-mobile`'s car), then
//!   the shape written again with `ESCOUADE_PROTOCOL_SHAPE=bump`;
//! - or the change is said additive, with its note: `ESCOUADE_PROTOCOL_SHAPE="additive:ESC-123 : la commande foo"`,
//!   refused when a command or a message is gone, or a command narrowed (to a computer's alone, no longer served).

use crate::remoteapi::proto::{
    self, client_verdict, compare_versions, to_update, verdict, Protocols, UPDATE_CLIENT,
    UPDATE_SERVER,
};
use crate::remoteapi::{list, server::served_to, Class, Scope};
use quote::ToTokens;
use sha2::Digest;
use std::cmp::Ordering;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

const OURS: Protocols = Protocols::OURS;

// ---------- the rule ----------

#[test]
fn a_client_and_a_server_go_together_by_their_protocols_never_by_their_versions() {
    let ours = Some((proto::PROTOCOL, proto::MIN_SERVER_PROTOCOL));
    // The fault of ESC-834: the same protocol, two betas apart.
    assert_eq!(verdict(OURS, "2.3.0-beta.13", "2.3.0-beta.11", ours), None);
    assert_eq!(verdict(OURS, "2.3.0", "9.0.0", ours), None);
    let server = Protocols {
        protocol: 3,
        min_client: 2,
    };
    // Its protocol older than the server serves: the client to update, whatever its version says.
    assert_eq!(
        verdict(server, "2.3.0", "9.0.0", Some((1, 1))),
        Some(UPDATE_CLIENT)
    );
    // The oldest server it speaks to newer than this one: the server.
    assert_eq!(
        verdict(server, "9.0.0", "2.3.0", Some((5, 4))),
        Some(UPDATE_SERVER)
    );
    // A newer client that still speaks down to it, an older one still served: taken.
    assert_eq!(verdict(server, "2.3.0", "2.4.0", Some((5, 3))), None);
    assert_eq!(verdict(server, "2.3.0", "2.2.0", Some((2, 1))), None);
    // A minimum past its own protocol is its own.
    assert_eq!(verdict(server, "2.3.0", "2.3.0", Some((3, 9))), None);
}

#[test]
fn a_client_without_a_protocol_keeps_the_same_version_exactly_and_is_the_one_to_update() {
    assert_eq!(verdict(OURS, "2.3.0-beta.13", "2.3.0-beta.13", None), None);
    for client in [
        "2.3.0-beta.11",
        "2.3.0-beta.14",
        "2.3.0",
        "2.3.0-beta.13+x",
        "9.9.9",
    ] {
        assert_eq!(
            verdict(OURS, "2.3.0-beta.13", client, None),
            Some(UPDATE_CLIENT),
            "{client}"
        );
    }
}

#[test]
fn a_client_refuses_a_server_too_old_for_it_and_takes_one_of_before_the_protocols() {
    assert_eq!(client_verdict(None), None);
    assert_eq!(client_verdict(Some(proto::PROTOCOL)), None);
    assert_eq!(client_verdict(Some(proto::PROTOCOL + 1)), None);
    if proto::MIN_SERVER_PROTOCOL > 1 {
        assert_eq!(
            client_verdict(Some(proto::MIN_SERVER_PROTOCOL - 1)),
            Some(UPDATE_SERVER)
        );
    }
}

#[test]
fn the_versions_compare_with_their_pre_release() {
    let order = [
        "2.2.9",
        "2.3.0-alpha.1",
        "2.3.0-beta.2",
        "2.3.0-beta.11",
        "2.3.0-beta.13",
        "2.3.0",
        "2.3.1",
        "2.10.0",
    ];
    for (i, a) in order.iter().enumerate() {
        for (j, b) in order.iter().enumerate() {
            assert_eq!(compare_versions(a, b), i.cmp(&j), "{a} {b}");
        }
    }
    // Between two betas, the older is the client (the rule of before said « the server »).
    assert_eq!(to_update("2.3.0-beta.13", "2.3.0-beta.11"), UPDATE_CLIENT);
    assert_eq!(to_update("2.3.0-beta.11", "2.3.0-beta.13"), UPDATE_SERVER);
    assert_eq!(to_update("2.3.0", "2.3.0-beta.13"), UPDATE_CLIENT);
    assert_eq!(to_update("2.3.0-beta.13", "2.3.0"), UPDATE_SERVER);
    // A version semver does not read: by its numbers, then its pre-release.
    assert_eq!(compare_versions("2.3", "2.3.0"), Ordering::Equal);
    assert_eq!(
        compare_versions("2.3-beta.2", "2.3-beta.10"),
        Ordering::Less
    );
    assert_eq!(compare_versions("2.3-beta", "2.3"), Ordering::Less);
}

#[test]
fn a_test_server_says_its_protocols_as_n_or_min_dash_n() {
    assert_eq!(
        Protocols::parse("0"),
        Some(Protocols {
            protocol: 0,
            min_client: 0
        })
    );
    assert_eq!(
        Protocols::parse(" 2-5 "),
        Some(Protocols {
            protocol: 5,
            min_client: 2
        })
    );
    assert_eq!(
        Protocols::parse("7"),
        Some(Protocols {
            protocol: 7,
            min_client: proto::MIN_CLIENT_PROTOCOL
        })
    );
    for wrong in ["", "x", "5-2", "-1", "1-"] {
        assert_eq!(Protocols::parse(wrong), None, "{wrong}");
    }
}

/// The step « Connexion » of a server not paired yet (ESC-537), on this computer: by the protocols the refusal of the
/// token says, else (a server of before them) by the same version.
#[test]
fn a_server_not_paired_yet_is_taken_by_its_protocols_else_by_its_version() {
    use crate::servers::paired_with;
    assert_eq!(
        paired_with("2.3.0-beta.13", Some(OURS), "2.3.0-beta.11"),
        None
    );
    let newer = Protocols {
        protocol: proto::PROTOCOL + 1,
        min_client: proto::PROTOCOL + 1,
    };
    assert_eq!(
        paired_with("9.0.0", Some(newer), "2.3.0"),
        Some(UPDATE_CLIENT)
    );
    // A server of before the protocols: the same version, else the server to update (ESC-855), never this computer,
    // which speaks them, even where its version reads older.
    assert_eq!(paired_with("2.3.0-beta.13", None, "2.3.0-beta.13"), None);
    assert_eq!(
        paired_with("2.3.0-beta.12", None, "2.3.0-beta.13"),
        Some(UPDATE_SERVER)
    );
    assert_eq!(
        paired_with("2.3.0-beta.13", None, "2.3.0-beta.12"),
        Some(UPDATE_SERVER)
    );
    assert_eq!(paired_with("", None, "2.3.0"), None);
}

#[test]
fn a_phone_is_told_the_commands_of_its_scope_alone_and_never_a_desktop_s() {
    let phone = served_to(Scope::Phone);
    let computer = served_to(Scope::Computer);
    assert!(!phone.is_empty() && phone.len() < computer.len());
    assert!(phone.iter().all(|c| computer.contains(c)));
    for c in list::COMMANDS {
        let told = computer.iter().any(|n| n == c.name);
        assert_eq!(told, c.class.served(), "{}", c.name);
        if c.class == Class::Desk {
            assert!(!told, "{}", c.name);
        }
        assert_eq!(
            phone.iter().any(|n| n == c.name),
            c.class.served() && c.scope == Scope::Phone,
            "{}",
            c.name
        );
    }
}

// ---------- the numbers the clients say ----------

/// The clients say the core's numbers: the window's, the browser's page's, the PWA's and the phone's app's
/// (`src/lib/protocol.ts`), and the phone's car's (`crates/escouade-mobile`, a package of its own).
#[test]
fn the_clients_say_the_same_protocol_numbers_as_the_core() {
    let root = repo_root();
    let ts = std::fs::read_to_string(root.join("src/lib/protocol.ts")).unwrap();
    let car = std::fs::read_to_string(root.join("crates/escouade-mobile/src/car/conn.rs")).unwrap();
    for (name, value) in [
        ("PROTOCOL", proto::PROTOCOL),
        ("MIN_SERVER_PROTOCOL", proto::MIN_SERVER_PROTOCOL),
    ] {
        assert_eq!(
            number_after(&ts, &format!("export const {name} = ")),
            Some(value),
            "src/lib/protocol.ts: {name}"
        );
        assert_eq!(
            number_after(&car, &format!("pub const {name}: u32 = ")),
            Some(value),
            "escouade-mobile's car: {name}"
        );
    }
}

fn number_after(text: &str, start: &str) -> Option<u32> {
    let at = text.find(start)? + start.len();
    text[at..]
        .chars()
        .take_while(char::is_ascii_digit)
        .collect::<String>()
        .parse()
        .ok()
}

// ---------- the shape ----------

/// The file the shape is frozen in.
fn shape_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("src/remoteapi/protocol-shape.txt")
}

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .to_path_buf()
}

/// What is frozen: the number, the notes « additive » of that number, and the lines.
#[derive(Debug, Default)]
struct Frozen {
    protocol: Option<u32>,
    notes: Vec<String>,
    lines: BTreeSet<String>,
}

fn read_frozen(text: &str) -> Frozen {
    let mut f = Frozen::default();
    for line in text.lines().map(str::trim) {
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        if let Some(n) = line.strip_prefix("protocol ") {
            f.protocol = n.trim().parse().ok();
        } else if let Some(note) = line.strip_prefix("additive ") {
            f.notes.push(note.trim().to_string());
        } else {
            f.lines.insert(line.to_string());
        }
    }
    f
}

fn write_frozen(protocol: u32, notes: &[String], lines: &BTreeSet<String>) -> String {
    let mut out = String::from(
        "# La forme de l'API distante (ESC-834, docs/REMOTE.md « Le protocole et ses versions »), lue dans les sources\n\
         # par remoteapi_protocol_tests : une ligne par commande servie, message et événement, avec l'empreinte de ce\n\
         # qu'il porte. Jamais écrite à la main : ESCOUADE_PROTOCOL_SHAPE=bump (le numéro monté) ou\n\
         # ESCOUADE_PROTOCOL_SHAPE=\"additive:<la note>\" (un changement qui ajoute seulement).\n",
    );
    out.push_str(&format!("protocol {protocol}\n"));
    for note in notes {
        out.push_str(&format!("additive {note}\n"));
    }
    for line in lines {
        out.push_str(line);
        out.push('\n');
    }
    out
}

/// What a line names: its kind and its name (`command subscribe`, `message ToServer::Hello`).
fn key_of(line: &str) -> String {
    line.split(' ').take(2).collect::<Vec<_>>().join(" ")
}

/// Why the change from `before` to `now` is no addition, if it is not one: a command or a message gone, or a command
/// no longer served, or served to a computer alone where a phone had it. A command of the computer's own window
/// (`desk`), never served, is not on the wire: its going breaks no client (ESC-876).
fn not_additive(before: &BTreeSet<String>, now: &BTreeSet<String>) -> Vec<String> {
    let now_by: BTreeMap<String, &String> = now.iter().map(|l| (key_of(l), l)).collect();
    let mut why = Vec::new();
    for old in before {
        let key = key_of(old);
        let Some(new) = now_by.get(&key) else {
            if !(key.starts_with("command ") && old.split(' ').nth(3) == Some("desk")) {
                why.push(format!("gone: {key}"));
            }
            continue;
        };
        if key.starts_with("command ") {
            let field = |l: &str, i: usize| l.split(' ').nth(i).unwrap_or_default().to_string();
            if field(old, 2) == "phone" && field(new, 2) != "phone" {
                why.push(format!("no longer a phone's: {key}"));
            }
            if field(old, 3) == "served" && field(new, 3) != "served" {
                why.push(format!("no longer served: {key}"));
            }
        }
    }
    why
}

#[test]
fn the_shape_of_the_protocol_follows_its_number_or_its_note_additive() {
    let now = shape();
    let path = shape_file();
    let frozen = read_frozen(&std::fs::read_to_string(&path).unwrap_or_default());
    let asked = std::env::var("ESCOUADE_PROTOCOL_SHAPE").unwrap_or_default();
    let asked = asked.trim();
    if asked == "bump" {
        // A change that breaks: the number raised, the notes of the one before dropped.
        assert!(
            frozen.protocol.is_none_or(|p| proto::PROTOCOL > p),
            "ESCOUADE_PROTOCOL_SHAPE=bump: raise PROTOCOL (remoteapi/proto.rs) first, it is still {}",
            proto::PROTOCOL
        );
        std::fs::write(&path, write_frozen(proto::PROTOCOL, &[], &now)).unwrap();
        return;
    }
    if let Some(note) = asked.strip_prefix("additive:") {
        let note = note.trim();
        assert!(
            !note.is_empty(),
            "ESCOUADE_PROTOCOL_SHAPE=additive:<a note that says what was added>"
        );
        assert_eq!(
            frozen.protocol,
            Some(proto::PROTOCOL),
            "the number changed: write the shape with ESCOUADE_PROTOCOL_SHAPE=bump"
        );
        let why = not_additive(&frozen.lines, &now);
        assert!(
            why.is_empty(),
            "not an addition, raise PROTOCOL (and MIN_CLIENT_PROTOCOL if the server no longer serves the one before):\n{}",
            why.join("\n")
        );
        let mut notes = frozen.notes.clone();
        notes.push(note.to_string());
        std::fs::write(&path, write_frozen(proto::PROTOCOL, &notes, &now)).unwrap();
        return;
    }
    assert_eq!(
        frozen.protocol,
        Some(proto::PROTOCOL),
        "PROTOCOL is {} and the shape was frozen for {:?}: write it again with ESCOUADE_PROTOCOL_SHAPE=bump",
        proto::PROTOCOL,
        frozen.protocol
    );
    let gone: Vec<_> = frozen.lines.difference(&now).collect();
    let came: Vec<_> = now.difference(&frozen.lines).collect();
    assert!(
        gone.is_empty() && came.is_empty(),
        "The shape of the remote API changed (docs/REMOTE.md, « Le protocole et ses versions »):\n\
         - before: {gone:#?}\n- now: {came:#?}\n\
         A change that only adds (a new command, an optional argument or field, an event): \
         ESCOUADE_PROTOCOL_SHAPE=\"additive:<ticket> : <what was added>\". \
         A change that breaks: raise PROTOCOL (remoteapi/proto.rs, src/lib/protocol.ts, escouade-mobile's car), then \
         ESCOUADE_PROTOCOL_SHAPE=bump."
    );
}

#[test]
fn an_addition_is_told_from_a_change_that_breaks() {
    let set = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<BTreeSet<_>>();
    let before = set(&[
        "command a phone served 01",
        "command b computer served 02",
        "message ToServer::Hello 03",
    ]);
    // A new command, a command whose shape grew, a message whose shape grew, a command a phone gets: additions.
    let grown = set(&[
        "command a phone served 0f",
        "command b phone served 02",
        "command c computer served 04",
        "message ToServer::Hello 0e",
    ]);
    assert!(not_additive(&before, &grown).is_empty());
    // Gone, narrowed, no longer served: no.
    let broken = set(&["command a computer served 01", "command b computer desk"]);
    assert_eq!(
        not_additive(&before, &broken),
        [
            "no longer a phone's: command a",
            "no longer served: command b",
            "gone: message ToServer::Hello"
        ]
    );
    // A command of the window alone, gone: nothing of the wire.
    let desk = set(&["command a phone served 01", "command d computer desk"]);
    assert!(not_additive(&desk, &set(&["command a phone served 01"])).is_empty());
}

#[test]
fn a_name_another_crate_defines_is_followed_to_its_public_types_only() {
    // A command of the app cites `Wire` and `Inner`, which it does not define: another crate does, `Wire` in public,
    // `Inner` in private (the plugins' runtime's own, ESC-850).
    let def = |public: bool, text: &str| Def {
        krate: "other".into(),
        module: "other".into(),
        public,
        wire: true,
        text: text.into(),
        refs: BTreeSet::new(),
    };
    let sources = |wire: &str, inner: &str| Sources {
        types: HashMap::from([
            ("Wire".to_string(), vec![def(true, wire)]),
            ("Inner".to_string(), vec![def(false, inner)]),
        ]),
        ..Sources::default()
    };
    let refs = || BTreeSet::from(["Wire".to_string(), "Inner".to_string()]);
    let hash = |s: &Sources| hash_of("fn command(a: Wire, b: Inner)", refs(), "escouade", s);
    let before = hash(&sources(
        "struct Wire { a: u32 }",
        "struct Inner { q: u32 }",
    ));
    // Its private type changed: nothing of the wire did.
    assert_eq!(
        hash(&sources(
            "struct Wire { a: u32 }",
            "struct Inner { q: u64 }"
        )),
        before
    );
    // Its public type changed: the wire may have.
    assert_ne!(
        hash(&sources(
            "struct Wire { a: u64 }",
            "struct Inner { q: u32 }"
        )),
        before
    );
}

#[test]
fn a_type_never_serialized_is_never_followed_whatever_its_name() {
    // A command gives a `Summary`: the crate defines two, the wire's and a homonym of its core that holds the core's
    // own state, never serialized; the wire's carries a `Stamp`, serialized by hand (ESC-853).
    let sources = |core: &str, wire: &str, stamp: &str| {
        let text = format!(
            "#[derive(Debug, Clone, serde::Serialize)] pub struct Summary {{ a: {wire}, at: Stamp }}\n\
             mod core {{ pub struct Summary {{ rt: {core} }} }}\n\
             pub struct Stamp {{ s: {stamp} }}\n\
             impl serde::Serialize for Stamp {{}}"
        );
        let file = syn::parse_file(&text).unwrap();
        let mut s = Sources::default();
        collect(&file.items, "escouade", &mut s);
        s
    };
    let hash = |s: &Sources| {
        hash_of(
            "fn command() -> Summary",
            BTreeSet::from(["Summary".to_string()]),
            "escouade",
            s,
        )
    };
    let before = hash(&sources("u32", "u32", "u32"));
    // The core's homonym changed: nothing of the wire did.
    assert_eq!(hash(&sources("u64", "u32", "u32")), before);
    // The wire's own changed, or what it carries serialized by hand: the wire may have.
    assert_ne!(hash(&sources("u32", "u64", "u32")), before);
    assert_ne!(hash(&sources("u32", "u32", "u64")), before);
}

#[test]
fn a_serialized_homonym_never_changes_a_command_that_does_not_carry_it() {
    // A command gives a `Workflow`, whose steps are the `Step` of its module; another module defines a `Step` of its
    // own, serialized too (ESC-881: `servers::recognize::Step` of ESC-873 changed 97 commands that carry a workflow).
    let sources = |workflow: &str, recognize: &str| {
        let text = format!(
            "mod workflow {{\n\
               #[derive(serde::Serialize)] pub struct Workflow {{ steps: Vec<Step> }}\n\
               #[derive(serde::Serialize)] pub struct Step {{ a: {workflow} }}\n\
             }}\n\
             mod servers {{ pub mod recognize {{ #[derive(serde::Serialize)] pub enum Step {{ Reach({recognize}) }} }} }}\n\
             mod commands {{ use crate::workflow::Workflow; use crate::servers::recognize; }}"
        );
        let file = syn::parse_file(&text).unwrap();
        let mut s = Sources::default();
        collect(&file.items, "escouade", &mut s);
        s
    };
    let hash = |s: &Sources, text: &str, refs: &[&str]| {
        hash_of(
            text,
            refs.iter().map(|r| r.to_string()).collect(),
            "escouade::commands",
            s,
        )
    };
    let workflow = |s: &Sources| hash(s, "fn command() -> Workflow", &["Workflow"]);
    let before = workflow(&sources("u32", "u32"));
    // The homonym changed: nothing of the workflow did.
    assert_eq!(workflow(&sources("u32", "u64")), before);
    // Its own step changed: the wire may have.
    assert_ne!(workflow(&sources("u64", "u32")), before);
    // A path written in full leads to the one it names, by the `use` of the command's module.
    let recognized = |s: &Sources| hash(s, "fn command() -> recognize::Step", &["recognize::Step"]);
    let before = recognized(&sources("u32", "u32"));
    assert_eq!(recognized(&sources("u64", "u32")), before);
    assert_ne!(recognized(&sources("u32", "u64")), before);
}

#[test]
fn a_module_re_exported_by_a_glob_leads_to_its_own_type_never_to_a_homonym() {
    // `plugins` re-exports another crate (`pub use escouade_plugins::*`): `crate::plugins::runtime::Status` is that
    // crate's, never the `Status` of the private network (ESC-877: a field added to it changed `plugin_run`).
    let sources = |runtime: &str, private: &str| {
        let core = format!(
            "mod plugins {{ pub use escouade_plugins::*; }}\n\
             mod privateentry {{ #[derive(serde::Serialize)] pub struct Status {{ a: {private} }} }}\n\
             mod commands {{ #[derive(serde::Serialize)] pub struct PluginRun {{ status: crate::plugins::runtime::Status }} }}"
        );
        let plugins = format!(
            "pub mod runtime {{ #[derive(serde::Serialize)] pub struct Status {{ phase: {runtime} }} }}"
        );
        let mut s = Sources::default();
        collect(&syn::parse_file(&core).unwrap().items, "escouade", &mut s);
        collect(
            &syn::parse_file(&plugins).unwrap().items,
            "escouade-plugins",
            &mut s,
        );
        s
    };
    let run = |s: &Sources| {
        hash_of(
            "fn plugin_run() -> PluginRun",
            ["PluginRun".to_string()].into_iter().collect(),
            "escouade::commands",
            s,
        )
    };
    let before = run(&sources("u32", "u32"));
    assert_eq!(run(&sources("u32", "u64")), before, "the homonym changed");
    assert_ne!(run(&sources("u64", "u32")), before, "its own type changed");
}

/// A definition of the workspace: its crate, its text as the wire sees it, the names it refers to.
#[derive(Debug, Clone)]
struct Def {
    krate: String,
    /// Its module: its crate, then the modules down to it (`escouade::servers::recognize`).
    module: String,
    /// Whether it is `pub` (its visibility is taken out of `text`): only such a one can be what another crate cites.
    public: bool,
    /// Whether it derives `Serialize` or `Deserialize`, or is an alias: else only an `impl` of them by hand
    /// (`Sources::serialized`) puts it on the wire (ESC-853).
    wire: bool,
    text: String,
    /// The types it refers to, as its text writes them (`Step`, `recognize::Step`, `crate::workflow::Step`).
    refs: BTreeSet<String>,
}

/// What a module brings in by its `use`: by the name it is known by there, the path written; and its globs.
#[derive(Debug, Default)]
struct Uses {
    uses: HashMap<String, Vec<String>>,
    globs: Vec<Vec<String>>,
}

/// The types of the workspace by name, and the items of the files the commands and the messages are in.
#[derive(Default)]
struct Sources {
    types: HashMap<String, Vec<Def>>,
    /// The names of the types that implement `Serialize` or `Deserialize` by hand.
    serialized: BTreeSet<String>,
    /// Each module of the workspace (`escouade::servers::recognize`), with its `use`.
    scopes: HashMap<String, Uses>,
    files: HashMap<String, syn::File>,
}

/// The module of a file of the workspace, by its path from the root (`src-tauri/src/servers/recognize.rs`):
/// `escouade::servers::recognize`.
fn module_of_file(rel: &str, krate: &str) -> String {
    let inner = match rel.strip_prefix("crates/") {
        Some(rest) => rest.split_once("/src/").map(|(_, r)| r).unwrap_or_default(),
        None => rel.strip_prefix("src-tauri/src/").unwrap_or(rel),
    };
    let mut segs: Vec<&str> = inner.trim_end_matches(".rs").split('/').collect();
    if matches!(segs.last(), Some(&("mod" | "lib" | "main"))) {
        segs.pop();
    }
    std::iter::once(krate)
        .chain(segs.into_iter().filter(|s| !s.is_empty()))
        .collect::<Vec<_>>()
        .join("::")
}

/// Every file of `src-tauri/src` and of the workspace's crates, read once.
fn sources() -> Sources {
    sources_at(&repo_root())
}

/// The same, of the tree at `root` (a tag's sources, for [`what_the_protocol_added_since`]).
fn sources_at(root: &Path) -> Sources {
    let root = root.to_path_buf();
    let mut files = Vec::new();
    rust_files(&root.join("src-tauri/src"), &mut files);
    for entry in std::fs::read_dir(root.join("crates")).unwrap().flatten() {
        rust_files(&entry.path().join("src"), &mut files);
    }
    files.sort();
    let mut out = Sources::default();
    for path in files {
        let rel = path
            .strip_prefix(&root)
            .unwrap()
            .to_string_lossy()
            .replace('\\', "/");
        let krate = match rel.strip_prefix("crates/") {
            Some(rest) => rest.split('/').next().unwrap_or_default().to_string(),
            None => "escouade".to_string(),
        };
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(file) = syn::parse_file(&text) else {
            continue;
        };
        collect(&file.items, &module_of_file(&rel, &krate), &mut out);
        out.files.insert(rel, file);
    }
    out
}

fn rust_files(dir: &Path, out: &mut Vec<PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if p.is_dir() {
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs")
            && !p.to_string_lossy().ends_with("_tests.rs")
        {
            out.push(p);
        }
    }
}

fn is_test(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("cfg")
            && a.to_token_stream()
                .to_string()
                .replace(' ', "")
                .contains("cfg(test)")
    })
}

fn serde_only(attrs: &mut Vec<syn::Attribute>) {
    attrs.retain(|a| a.path().is_ident("serde"));
}

/// The types of `fields`, as they are written.
fn paths_of_fields<'a>(fields: impl IntoIterator<Item = &'a syn::Field>) -> BTreeSet<String> {
    fields
        .into_iter()
        .flat_map(|f| paths_in(&f.ty.to_token_stream().to_string()))
        .collect()
}

/// What a `use` brings in: by the name it is known by, its path; and its globs.
fn uses_of(tree: &syn::UseTree, prefix: &mut Vec<String>, scope: &mut Uses) {
    match tree {
        syn::UseTree::Path(p) => {
            prefix.push(p.ident.to_string());
            uses_of(&p.tree, prefix, scope);
            prefix.pop();
        }
        syn::UseTree::Name(n) if n.ident == "self" => {
            if let Some(last) = prefix.last() {
                scope.uses.entry(last.clone()).or_insert(prefix.clone());
            }
        }
        syn::UseTree::Name(n) => {
            let mut path = prefix.clone();
            path.push(n.ident.to_string());
            scope.uses.entry(n.ident.to_string()).or_insert(path);
        }
        syn::UseTree::Rename(r) => {
            let mut path = prefix.clone();
            if r.ident != "self" {
                path.push(r.ident.to_string());
            }
            scope.uses.entry(r.rename.to_string()).or_insert(path);
        }
        syn::UseTree::Glob(_) => scope.globs.push(prefix.clone()),
        syn::UseTree::Group(g) => {
            for t in &g.items {
                uses_of(t, prefix, scope);
            }
        }
    }
}

/// The definitions, the `use` and the impls of serde of `items`, in the module `module` (`escouade::servers`).
fn collect(items: &[syn::Item], module: &str, out: &mut Sources) {
    let krate = module.split("::").next().unwrap_or_default().to_string();
    out.scopes.entry(module.to_string()).or_default();
    for item in items {
        let (name, public, wire, text, refs) = match item {
            syn::Item::Mod(m) if !is_test(&m.attrs) => {
                if let Some((_, inner)) = &m.content {
                    collect(inner, &format!("{module}::{}", m.ident), out);
                }
                continue;
            }
            syn::Item::Use(u) if !is_test(&u.attrs) => {
                let scope = out.scopes.entry(module.to_string()).or_default();
                uses_of(&u.tree, &mut Vec::new(), scope);
                continue;
            }
            // `impl Serialize for Foo`, `impl<'de> Deserialize<'de> for Foo`: `Foo` goes on the wire.
            syn::Item::Impl(i) if !is_test(&i.attrs) => {
                let by_serde = i.trait_.as_ref().is_some_and(|(_, path, _)| {
                    path.segments
                        .last()
                        .is_some_and(|s| s.ident == "Serialize" || s.ident == "Deserialize")
                });
                if let (true, syn::Type::Path(p)) = (by_serde, &*i.self_ty) {
                    if let Some(last) = p.path.segments.last() {
                        out.serialized.insert(last.ident.to_string());
                    }
                }
                continue;
            }
            syn::Item::Struct(s) if !is_test(&s.attrs) => {
                let public = matches!(s.vis, syn::Visibility::Public(_));
                let wire = derives_serde(&s.attrs);
                let mut s = s.clone();
                serde_only(&mut s.attrs);
                s.vis = syn::Visibility::Inherited;
                for f in s.fields.iter_mut() {
                    serde_only(&mut f.attrs);
                    f.vis = syn::Visibility::Inherited;
                }
                let refs = paths_of_fields(s.fields.iter());
                (
                    s.ident.to_string(),
                    public,
                    wire,
                    s.to_token_stream().to_string(),
                    refs,
                )
            }
            syn::Item::Enum(e) if !is_test(&e.attrs) => {
                let public = matches!(e.vis, syn::Visibility::Public(_));
                let wire = derives_serde(&e.attrs);
                let mut e = e.clone();
                serde_only(&mut e.attrs);
                e.vis = syn::Visibility::Inherited;
                for v in e.variants.iter_mut() {
                    serde_only(&mut v.attrs);
                    for f in v.fields.iter_mut() {
                        serde_only(&mut f.attrs);
                    }
                }
                let refs = paths_of_fields(e.variants.iter().flat_map(|v| v.fields.iter()));
                (
                    e.ident.to_string(),
                    public,
                    wire,
                    e.to_token_stream().to_string(),
                    refs,
                )
            }
            // An alias is what it names: followed, the names it carries tell the rest.
            syn::Item::Type(t) if !is_test(&t.attrs) => {
                let public = matches!(t.vis, syn::Visibility::Public(_));
                let mut t = t.clone();
                t.attrs.clear();
                t.vis = syn::Visibility::Inherited;
                let refs = paths_in(&t.ty.to_token_stream().to_string());
                (
                    t.ident.to_string(),
                    public,
                    true,
                    t.to_token_stream().to_string(),
                    refs,
                )
            }
            _ => continue,
        };
        let refs = refs.into_iter().filter(|n| *n != name).collect();
        out.types.entry(name).or_default().push(Def {
            krate: krate.clone(),
            module: module.to_string(),
            public,
            wire,
            text,
            refs,
        });
    }
}

/// Whether `attrs` derive `Serialize` or `Deserialize` (`serde::` or not).
fn derives_serde(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("derive") && {
            let text = a.to_token_stream().to_string();
            names_in(&text)
                .iter()
                .any(|n| n == "Serialize" || n == "Deserialize")
        }
    })
}

/// The names of types a text refers to: its words that begin with a capital, outside its strings.
fn names_in(text: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    let mut in_string = false;
    let mut word = String::new();
    let mut prev = '\0';
    for c in text.chars().chain(std::iter::once(' ')) {
        if in_string {
            if c == '"' && prev != '\\' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c.is_ascii_alphanumeric() || c == '_' {
            word.push(c);
        } else {
            if word.starts_with(|w: char| w.is_ascii_uppercase()) && !STD.contains(&word.as_str()) {
                out.insert(std::mem::take(&mut word));
            }
            word.clear();
        }
        prev = c;
    }
    out
}

/// The types a text refers to, as it writes them (`Step`, `recognize::Step`, `crate::workflow::Step`): its paths whose
/// last word begins with a capital, outside its strings.
fn paths_in(text: &str) -> BTreeSet<String> {
    let text = text.replace(" :: ", "::").replace(":: ", "::");
    let mut out = BTreeSet::new();
    let mut in_string = false;
    let mut path = String::new();
    let mut prev = '\0';
    let chars: Vec<char> = text.chars().chain(std::iter::once(' ')).collect();
    let mut i = 0;
    while i < chars.len() {
        let c = chars[i];
        if in_string {
            if c == '"' && prev != '\\' {
                in_string = false;
            }
        } else if c == '"' {
            in_string = true;
        } else if c.is_ascii_alphanumeric() || c == '_' {
            path.push(c);
        } else if c == ':' && chars.get(i + 1) == Some(&':') && !path.is_empty() {
            path.push_str("::");
            i += 1;
        } else {
            let last = path.rsplit("::").next().unwrap_or_default();
            if last.starts_with(|w: char| w.is_ascii_uppercase()) && !STD.contains(&last) {
                out.insert(path.clone());
            }
            path.clear();
        }
        prev = c;
        i += 1;
    }
    out
}

/// The names of the standard library and of the wire's own crates: never followed.
const STD: &[&str] = &[
    "Self", "Option", "Some", "None", "Vec", "String", "Result", "Ok", "Err", "Box", "Arc", "Rc",
    "HashMap", "HashSet", "BTreeMap", "BTreeSet", "VecDeque", "PathBuf", "Path", "Value", "Map",
    "Duration", "Cow", "Mutex", "RwLock",
];

/// `text`, written in the module `from` (`escouade::commands`), then the definitions of the types `refs` it carries,
/// followed: one hash of it all.
fn hash_of(text: &str, refs: BTreeSet<String>, from: &str, sources: &Sources) -> String {
    let carried = carried_of(refs, from, sources);
    let mut hasher = sha2::Sha256::new();
    hasher.update(text.as_bytes());
    for c in &carried {
        hasher.update(b"\n");
        hasher.update(c.as_bytes());
    }
    hasher
        .finalize()
        .iter()
        .take(8)
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// The definitions of the types `refs` carries from the module `from`, followed (`Name: its text`), as [`hash_of`]
/// hashes them.
fn carried_of(refs: BTreeSet<String>, from: &str, sources: &Sources) -> BTreeSet<String> {
    let mut seen = BTreeSet::new();
    let mut carried = BTreeSet::new();
    let mut todo: Vec<(String, String)> = refs.into_iter().map(|n| (n, from.to_string())).collect();
    while let Some((path, from)) = todo.pop() {
        let name = path.rsplit("::").next().unwrap_or_default().to_string();
        let Some(defs) = sources.types.get(&name) else {
            continue;
        };
        // Those that go on the wire alone: a type never serialized is no command's, whatever its name (ESC-853: a
        // `Summary`, an `Outcome`, a `Run` of the core led to `Core` and `AgentRt`).
        let by_hand = sources.serialized.contains(&name);
        let on_wire = |d: &&Def| d.wire || by_hand;
        let (key, chosen): (String, Vec<&Def>) = match resolve(&path, &from, sources, 0) {
            // By its path: the one it names, never a homonym of another module (ESC-881: the `Step` of
            // `servers::recognize` changed 97 commands that carry a workflow's).
            Some(module) => (
                format!("{module}::{name}"),
                defs.iter()
                    .filter(|d| d.module == module)
                    .filter(on_wire)
                    .collect(),
            ),
            // By its name alone, the fallback: the referrer's crate's own first; else every public one of that
            // name in another crate: a private type of another crate cannot be the one it cites (ESC-850: the
            // `Inner` of the plugins' runtime is no command's).
            None => {
                let krate = from.split("::").next().unwrap_or_default();
                let defs: Vec<&Def> = defs.iter().filter(on_wire).collect();
                let own: Vec<&Def> = defs.iter().copied().filter(|d| d.krate == krate).collect();
                let chosen = if own.is_empty() {
                    defs.iter().copied().filter(|d| d.public).collect()
                } else {
                    own
                };
                (format!("?{krate}::{name}"), chosen)
            }
        };
        if !seen.insert(key) {
            continue;
        }
        for d in chosen {
            carried.insert(format!("{name}: {}", d.text));
            for r in &d.refs {
                todo.push((r.clone(), d.module.clone()));
            }
        }
    }
    carried
}

/// The module that defines the type `path` (`Step`, `recognize::Step`) written in the module `from`: the path
/// written, else that name in `from`, else its `use` there, else a glob's. `None`: not found by its path (a type of
/// another crate's dependency, a `pub use` lost), the name alone tells.
fn resolve(path: &str, from: &str, sources: &Sources, depth: usize) -> Option<String> {
    if depth > 8 {
        return None;
    }
    let segs: Vec<String> = path.split("::").map(str::to_string).collect();
    let (name, prefix) = segs.split_last()?;
    if prefix.is_empty() {
        return defined_in(from, name, sources, depth);
    }
    let module = module_at(prefix, from, sources, depth)?;
    defined_in(&module, name, sources, depth)
}

/// The module where `name`, seen from the module `module`, is defined: there, else by its `use`, else by a glob.
fn defined_in(module: &str, name: &str, sources: &Sources, depth: usize) -> Option<String> {
    let here = sources
        .types
        .get(name)
        .is_some_and(|defs| defs.iter().any(|d| d.module == module));
    if here {
        return Some(module.to_string());
    }
    let scope = sources.scopes.get(module)?;
    if let Some(path) = scope.uses.get(name) {
        let (last, prefix) = path.split_last()?;
        let at = module_at(prefix, module, sources, depth + 1)?;
        return defined_in(&at, last, sources, depth + 1);
    }
    scope.globs.iter().find_map(|glob| {
        let at = module_at(glob, module, sources, depth + 1)?;
        let found = sources
            .types
            .get(name)
            .is_some_and(|defs| defs.iter().any(|d| d.module == at));
        found.then_some(at)
    })
}

/// The module a path of modules (`crate::servers`, `super`, `recognize`, `escouade_cert::client`) names from the
/// module `from`; `None` outside the workspace (`std`, `serde`).
fn module_at(segs: &[String], from: &str, sources: &Sources, depth: usize) -> Option<String> {
    if depth > 8 {
        return None;
    }
    let (first, rest) = segs.split_first()?;
    let parent = |m: &str| m.rsplit_once("::").map(|(p, _)| p.to_string());
    let krate = from.split("::").next().unwrap_or_default();
    let mut module = match first.as_str() {
        "crate" => krate.to_string(),
        "self" => from.to_string(),
        "super" => parent(from)?,
        _ => {
            let child = format!("{from}::{first}");
            let other = first.replace('_', "-");
            if sources.scopes.contains_key(&child) {
                child
            } else if let Some(path) = sources.scopes.get(from).and_then(|s| s.uses.get(first)) {
                module_at(path, from, sources, depth + 1)?
            } else if other != krate && sources.scopes.contains_key(&other) {
                other
            } else {
                return None;
            }
        }
    };
    for seg in rest {
        module = if seg == "super" {
            parent(&module)?
        } else {
            child_of(&module, seg, sources, depth)
        };
    }
    Some(module)
}

/// The module `seg` of the module `module`: its own child, else one of a crate it re-exports by a glob (`pub use
/// escouade_plugins::*` in `plugins`: `crate::plugins::runtime` is `escouade-plugins::runtime`). ESC-877: unresolved, the
/// `Status` of `plugin_run` fell back to every `Status` of the crate, and a field added to the private network's
/// changed it.
fn child_of(module: &str, seg: &str, sources: &Sources, depth: usize) -> String {
    let child = format!("{module}::{seg}");
    if sources.scopes.contains_key(&child) || depth > 8 {
        return child;
    }
    sources
        .scopes
        .get(module)
        .and_then(|scope| {
            scope.globs.iter().find_map(|glob| {
                let mut path = glob.clone();
                path.push(seg.to_string());
                module_at(&path, module, sources, depth + 1)
                    .filter(|m| sources.scopes.contains_key(m))
            })
        })
        .unwrap_or(child)
}

/// The arguments the remote call gives from what it holds, never from the client (`remoteapi::FromCall`).
const INJECTED: &[&str] = &[
    "State",
    "CoreState",
    "Maybe",
    "AppHandle",
    "Request",
    "Window",
    "WebviewWindow",
    "Webview",
];

/// A command's function, as the wire sees it: its attribute (the names of its arguments), the arguments the client
/// gives, its result; and the names of the types they carry.
fn command_text(f: &syn::ItemFn) -> (String, BTreeSet<String>) {
    let attrs: Vec<String> = f
        .attrs
        .iter()
        .filter(|a| {
            a.path()
                .segments
                .last()
                .is_some_and(|s| s.ident == "command")
        })
        .map(|a| a.to_token_stream().to_string())
        .collect();
    let mut refs = BTreeSet::new();
    let args: Vec<String> = f
        .sig
        .inputs
        .iter()
        .filter_map(|i| match i {
            syn::FnArg::Typed(t) => {
                let ty = t.ty.to_token_stream().to_string();
                let flat = ty.replace(' ', "");
                let head = flat
                    .trim_start_matches('&')
                    .split('<')
                    .next()
                    .unwrap_or_default();
                let base = head.rsplit("::").next().unwrap_or(head);
                if INJECTED.contains(&base) {
                    return None;
                }
                refs.extend(paths_in(&ty));
                Some(format!("{}: {ty}", t.pat.to_token_stream()))
            }
            syn::FnArg::Receiver(_) => None,
        })
        .collect();
    let output = f.sig.output.to_token_stream().to_string();
    refs.extend(paths_in(&output));
    (
        format!("{} fn({}) {output}", attrs.join(" "), args.join(", ")),
        refs,
    )
}

/// The module of the messages (`ToServer`, `ToClient`), whose `use` tells what their types are.
const PROTO: &str = "escouade::remoteapi::proto";

/// The shape of the protocol now: its lines.
fn shape() -> BTreeSet<String> {
    let sources = sources();
    shape_of(
        &sources,
        &|text, refs, from| hash_of(text, refs, from, &sources),
        false,
    )
}

/// The shape of the protocol in `sources`, each line ended by what `sign` makes of the text it carries and of the
/// paths of its types, written in a module (a hash for the frozen shape). `lenient`: a tag's sources, where a command of today's list may
/// have no function yet (its line ends with `absent`), and a file of today may be missing.
fn shape_of(
    sources: &Sources,
    sign: &dyn Fn(&str, BTreeSet<String>, &str) -> String,
    lenient: bool,
) -> BTreeSet<String> {
    let mut lines = BTreeSet::new();
    // The commands: those served, with what they carry; the others by their name alone (refused at a distance).
    let fns: HashMap<String, (&syn::ItemFn, String)> = [
        "src-tauri/src/commands.rs",
        "src-tauri/src/vsx.rs",
        "src-tauri/src/fileorigin.rs",
    ]
    .iter()
    .filter_map(|f| {
        let file = sources.files.get(*f);
        assert!(lenient || file.is_some(), "{f} not read");
        file.map(|file| (file, module_of_file(f, "escouade")))
    })
    .flat_map(|(file, module)| {
        file.items.iter().filter_map(move |i| match i {
            syn::Item::Fn(f) => Some((f.sig.ident.to_string(), (f, module.clone()))),
            _ => None,
        })
    })
    .collect();
    for c in list::COMMANDS {
        let class = match c.class {
            Class::Served | Class::Moves { served: true } => "served",
            Class::Desk => "desk",
            Class::Moves { served: false } => "not-served-yet",
        };
        let mut line = format!("command {} {} {class}", c.name, c.scope.as_str());
        if c.class.served() {
            line.push(' ');
            match fns.get(c.name) {
                Some((f, module)) => {
                    let (text, refs) = command_text(f);
                    line.push_str(&sign(&text, refs, module));
                }
                None if lenient => line.push_str("absent"),
                None => panic!("the function of the command {} not found", c.name),
            }
        }
        lines.insert(line);
    }
    // The messages, each variant with what it carries; the binary frames; the codes of the refusals.
    let proto_file = &sources.files["src-tauri/src/remoteapi/proto.rs"];
    for item in &proto_file.items {
        match item {
            syn::Item::Enum(e) if e.ident == "ToServer" || e.ident == "ToClient" => {
                let mut whole = e.clone();
                serde_only(&mut whole.attrs);
                let head: Vec<String> = whole
                    .attrs
                    .iter()
                    .map(|a| a.to_token_stream().to_string())
                    .collect();
                for v in &e.variants {
                    let mut v = v.clone();
                    serde_only(&mut v.attrs);
                    for f in v.fields.iter_mut() {
                        serde_only(&mut f.attrs);
                    }
                    let text = format!("{} {}", head.join(" "), v.to_token_stream());
                    let refs = paths_of_fields(v.fields.iter());
                    lines.insert(format!(
                        "message {}::{} {}",
                        e.ident,
                        v.ident,
                        sign(&text, refs, PROTO)
                    ));
                }
            }
            syn::Item::Enum(e) if e.ident == "Frame" => {
                let mut e = e.clone();
                e.attrs.clear();
                for v in e.variants.iter_mut() {
                    v.attrs.clear();
                }
                let text = e.to_token_stream().to_string();
                lines.insert(format!(
                    "message Frame {}",
                    sign(&text, BTreeSet::new(), PROTO)
                ));
            }
            _ => {}
        }
    }
    let codes = sources.files["src-tauri/src/remoteapi/mod.rs"]
        .items
        .iter()
        .find_map(|i| match i {
            syn::Item::Mod(m) if m.ident == "codes" => {
                m.content.as_ref().map(|(_, items)| items.clone())
            }
            _ => None,
        })
        .expect("remoteapi::codes");
    let codes: Vec<String> = codes
        .iter()
        .filter_map(|i| match i {
            syn::Item::Const(c) => Some(format!("{} = {}", c.ident, c.expr.to_token_stream())),
            _ => None,
        })
        .collect();
    lines.insert(format!(
        "message codes {}",
        sign(&codes.join("\n"), BTreeSet::new(), PROTO)
    ));
    // The events: the host's (`ToClient::Host`); the state's come through \`subscribe\`'s channel, in its line.
    lines.insert(format!(
        "event HostEvent {}",
        sign("HostEvent", paths_in("HostEvent"), PROTO)
    ));
    lines
}

// ---------- what the protocol added since a tag (ESC-855) ----------

/// What the protocol of today has that a tag's server had not (ESC-855, `docs/REMOTE.md`, « Le protocole et ses
/// versions »): each command, message or event it did not have, or whose types changed, with the definitions that
/// differ. What a client of today must do without against a server of that tag: a default for a field, a gesture hidden
/// for a command. The shape of both is read by today's rules, so that only the wire's changes show. By hand:
///
/// ```text
/// mkdir <dir> && git archive v2.3.0-beta.14 src-tauri/src crates | tar -x -C <dir>
/// ESCOUADE_PROTOCOL_SINCE=<dir> cargo nextest run -p escouade --lib --run-ignored only --no-capture \
///   -E 'test(what_the_protocol_added_since)'
/// ```
#[test]
#[ignore = "by hand, on a tag's sources (ESCOUADE_PROTOCOL_SINCE)"]
fn what_the_protocol_added_since() {
    let Ok(dir) = std::env::var("ESCOUADE_PROTOCOL_SINCE") else {
        return;
    };
    let then = read_shape(&sources_at(Path::new(&dir)));
    let now = read_shape(&sources());
    let mut out = Vec::new();
    for (key, (sign, texts)) in &now.lines {
        match then.lines.get(key) {
            None => out.push(format!("+ {key} (new)")),
            Some((before, _)) if before == "absent" => out.push(format!("+ {key} (new)")),
            Some((before, old)) if before != sign => {
                out.push(format!("~ {key}"));
                // Each definition carried then and not now, and now and not then (a homonym of another crate apart).
                for gone in old.difference(texts) {
                    out.push(format!("    - {gone}"));
                }
                for added in texts.difference(old) {
                    out.push(format!("    + {added}"));
                }
            }
            _ => {}
        }
    }
    println!("{}", out.join("\n"));
}

/// A shape read for [`what_the_protocol_added_since`]: by key (`command foo`), its hash and what it carries (its text,
/// then each type followed, `Name: its definition`).
struct ReadShape {
    lines: BTreeMap<String, (String, BTreeSet<String>)>,
}

fn read_shape(sources: &Sources) -> ReadShape {
    let texts = std::cell::RefCell::new(HashMap::<String, BTreeSet<String>>::new());
    let sign = |text: &str, refs: BTreeSet<String>, from: &str| {
        let mut carried = carried_of(refs.clone(), from, sources);
        carried.insert(format!("(itself): {text}"));
        let hash = hash_of(text, refs, from, sources);
        texts.borrow_mut().insert(hash.clone(), carried);
        hash
    };
    let lines = shape_of(sources, &sign, true);
    let texts = texts.into_inner();
    ReadShape {
        lines: lines
            .iter()
            .map(|l| {
                let (key, sign) = match l.rsplit_once(' ') {
                    Some((head, last))
                        if l.starts_with("command ") && head.split(' ').count() == 4 =>
                    {
                        (key_of(l), last.to_string())
                    }
                    Some((_, last)) if !l.starts_with("command ") => (key_of(l), last.to_string()),
                    _ => (key_of(l), String::new()),
                };
                let carried = texts.get(&sign).cloned().unwrap_or_default();
                (key, (sign, carried))
            })
            .collect(),
    }
}
