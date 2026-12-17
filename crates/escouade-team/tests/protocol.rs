//! The protocol of the team server (ESC-856, `docs/TEAM-SERVER.md` §14): the numbers the client and the server say,
//! the list of the published servers the CI tries the client against, and the guard of its shape, frozen in
//! `tests/protocol-shape.txt`.
//!
//! **The shape** is read from the sources (`syn`), as `remoteapi_protocol_tests` reads the remote API's: each route of
//! `/v2` and its methods, with its handler's signature; each type of the client's `wire.rs`; the frames of the live
//! connection; the codes of the refusals; the headers of the handshake. A type is followed into the definitions of
//! the types it carries (their `serde` attributes kept, their docs not), and only a type that goes on the wire: one
//! that derives or implements `Serialize` or `Deserialize` (ESC-853: the names are matched alone, and a homonym never
//! serialized would follow the core's state). One line by route, type, frame, code or header.
//!
//! When it changes, [`the_shape_of_the_protocol_follows_its_number_or_its_note_additive`] fails until either:
//! - the number is raised (`PROTOCOL` in `escouade-team-server/src/lib.rs` and in `escouade-team/src/wire.rs`), then the
//!   shape written again with `ESCOUADE_TEAM_PROTOCOL_SHAPE=bump`;
//! - or the change is said additive, with its note:
//!   `ESCOUADE_TEAM_PROTOCOL_SHAPE="additive:ESC-123 : la route des baux"`, refused when a route, a method, a type, a
//!   frame, a code or a header is gone.

use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::path::{Path, PathBuf};

use escouade_team::wire::{self, Protocols};
use escouade_team_server::transport::handshake;
use quote::ToTokens;
use sha2::Digest;

// ---------- the numbers ----------

// Each minimum is a protocol of before, or this one: checked as it builds.
const _: () =
    assert!(wire::MIN_SERVER_PROTOCOL >= 1 && wire::MIN_SERVER_PROTOCOL <= wire::PROTOCOL);
const _: () = assert!(
    escouade_team_server::MIN_CLIENT_PROTOCOL >= 1
        && escouade_team_server::MIN_CLIENT_PROTOCOL <= escouade_team_server::PROTOCOL
);

#[test]
fn the_client_and_the_server_say_the_same_numbers() {
    // One tree: the client of this build speaks the protocol its server speaks.
    assert_eq!(wire::PROTOCOL, escouade_team_server::PROTOCOL);
    assert_eq!(handshake::Protocols::OURS.protocol, wire::PROTOCOL);
    assert_eq!(
        handshake::Protocols::OURS.min_client,
        escouade_team_server::MIN_CLIENT_PROTOCOL
    );
    // The same headers.
    assert_eq!(wire::PROTOCOL_HEADER, handshake::HEADER);
    assert_eq!(wire::MIN_PROTOCOL_HEADER, handshake::MIN_HEADER);
}

#[test]
fn a_client_speaks_the_highest_protocol_both_speak() {
    let ours = Protocols {
        protocol: 3,
        min_server: 2,
    };
    assert_eq!(ours.common(3), Some(3));
    // A newer server speaks ours (it refuses us in 426 when it no longer serves it).
    assert_eq!(ours.common(5), Some(3));
    // An older one that we still speak: its own.
    assert_eq!(ours.common(2), Some(2));
    // Older than every one we speak: too old.
    assert_eq!(ours.common(1), None);
    assert_eq!(Protocols::OURS.common(wire::PROTOCOL), Some(wire::PROTOCOL));
    // A minimum past its own protocol is its own.
    let odd = Protocols {
        protocol: 2,
        min_server: 9,
    };
    assert_eq!(odd.common(2), Some(2));
    assert_eq!(odd.common(1), None);
}

// ---------- the published servers the CI tries ----------

/// `tests/compat/team-servers.json`, the CI's: the versions from the first one published in protocol 2 on (its
/// `first`, 2.3.0-beta.23: MT-11), never empty again: the oldest still allowed and the latest. Each version once, each of a protocol this client speaks (else the job fails on it: take it out once
/// `MIN_SERVER_PROTOCOL` passes it), every protocol between its oldest and its newest. The servers of protocol 1 are
/// gone from the lists with `MIN_SERVER_PROTOCOL = 2`: the client refuses them (`ClientError::ServerProtocol1`).
#[test]
fn the_lists_of_the_published_servers_hold() {
    let ci = list("tests/compat/team-servers.json");
    let first = ci["first"].as_str().expect("first");
    let versions = servers(&ci);
    assert!(
        !versions.is_empty(),
        "the job would run nothing: a version published in protocol {} at least",
        wire::MIN_SERVER_PROTOCOL
    );
    for v in versions {
        assert!(
            release(v) >= release(first),
            "{v} is before {first}, the first server of protocol 2"
        );
    }
    assert!(
        !repo_root()
            .join("tests/compat/team-servers-before.json")
            .exists(),
        "the servers of protocol 1 are refused since MIN_SERVER_PROTOCOL = 2: no list holds them"
    );
}

fn list(path: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(repo_root().join(path)).unwrap();
    serde_json::from_str(&text).unwrap()
}

/// The versions of a list, its rules checked.
fn servers(list: &serde_json::Value) -> Vec<&str> {
    assert!(list["repository"].as_str().is_some_and(|r| r.contains('/')));
    let servers = list["servers"].as_array().expect("servers");
    let mut versions = BTreeSet::new();
    let mut protocols = BTreeSet::new();
    for s in servers {
        let version = s["version"].as_str().expect("a version");
        release(version);
        assert!(versions.insert(version), "{version} twice");
        let protocol = s["protocol"].as_u64().expect("a protocol") as u32;
        assert!(
            (wire::MIN_SERVER_PROTOCOL..=wire::PROTOCOL).contains(&protocol),
            "{version} speaks protocol {protocol}, outside what this client speaks"
        );
        assert!(
            s["why"].as_str().is_some_and(|w| !w.trim().is_empty()),
            "{version}: say why"
        );
        // What it lacks, among the functions the compatibility test knows (`compat.rs`).
        for w in s["without"].as_array().into_iter().flatten() {
            assert!(
                KNOWN_WITHOUT.contains(&w.as_str().unwrap_or_default()),
                "{version}: without {w}, which compat.rs does not know"
            );
        }
        protocols.insert(protocol);
    }
    if let (Some(first), Some(last)) = (protocols.first(), protocols.last()) {
        assert_eq!(
            protocols.len() as u32,
            last - first + 1,
            "a protocol of the range has no server in the list"
        );
    }
    versions.into_iter().collect()
}

/// A version of Escouade, to compare: `X.Y.Z` comes after its betas `X.Y.Z-beta.N`.
fn release(version: &str) -> (u32, u32, u32, u32) {
    let (core, beta) = match version.split_once("-beta.") {
        Some((core, n)) => (core, n.parse::<u32>().expect(version)),
        None => (version, u32::MAX),
    };
    let n: Vec<u32> = core.split('.').map(|x| x.parse().expect(version)).collect();
    assert_eq!(n.len(), 3, "{version}");
    (n[0], n[1], n[2], beta)
}

#[test]
fn a_release_comes_after_its_betas() {
    assert!(release("2.3.0") > release("2.3.0-beta.18"));
    assert!(release("2.3.0-beta.19") > release("2.3.0-beta.18"));
    assert!(release("2.3.0-beta.10") > release("2.3.0-beta.9"));
    assert!(release("2.4.0-beta.1") > release("2.3.9"));
}

/// The functions `compat.rs` expects « not served » from a server the list says is without them.
const KNOWN_WITHOUT: &[&str] = &["leases", "manage", "teams"];

// ---------- the shape ----------

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .canonicalize()
        .unwrap()
}

/// The file the shape is frozen in.
fn shape_file() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/protocol-shape.txt")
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
        "# La forme du protocole du serveur d'équipe (ESC-856, docs/TEAM-SERVER.md §14), lue dans les sources par\n\
         # crates/escouade-team/tests/protocol.rs : une ligne par route et méthode, type du client, trame du direct,\n\
         # code de refus et en-tête, avec l'empreinte de ce qu'il porte. Jamais écrite à la main :\n\
         # ESCOUADE_TEAM_PROTOCOL_SHAPE=bump (le numéro monté) ou ESCOUADE_TEAM_PROTOCOL_SHAPE=\"additive:<la note>\".\n",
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

/// What a line names: all of it but its hash (`route GET /v1/devices`, `code not_found`).
fn key_of(line: &str) -> String {
    let mut words: Vec<&str> = line.split(' ').collect();
    words.pop();
    words.join(" ")
}

/// Why the change from `before` to `now` is no addition, if it is not one: something gone.
fn not_additive(before: &BTreeSet<String>, now: &BTreeSet<String>) -> Vec<String> {
    let keys: BTreeSet<String> = now.iter().map(|l| key_of(l)).collect();
    before
        .iter()
        .map(|l| key_of(l))
        .filter(|k| !keys.contains(k))
        .map(|k| format!("gone: {k}"))
        .collect()
}

#[test]
fn the_shape_of_the_protocol_follows_its_number_or_its_note_additive() {
    let now = shape();
    let path = shape_file();
    let frozen = read_frozen(&std::fs::read_to_string(&path).unwrap_or_default());
    let asked = std::env::var("ESCOUADE_TEAM_PROTOCOL_SHAPE").unwrap_or_default();
    let asked = asked.trim();
    if asked == "bump" {
        assert!(
            frozen.protocol.is_none_or(|p| wire::PROTOCOL > p),
            "ESCOUADE_TEAM_PROTOCOL_SHAPE=bump: raise PROTOCOL (escouade-team-server/src/lib.rs, escouade-team/src/wire.rs) first, it is still {}",
            wire::PROTOCOL
        );
        std::fs::write(&path, write_frozen(wire::PROTOCOL, &[], &now)).unwrap();
        return;
    }
    if let Some(note) = asked.strip_prefix("additive:") {
        let note = note.trim();
        assert!(
            !note.is_empty(),
            "ESCOUADE_TEAM_PROTOCOL_SHAPE=additive:<a note that says what was added>"
        );
        assert_eq!(
            frozen.protocol,
            Some(wire::PROTOCOL),
            "the number changed: write the shape with ESCOUADE_TEAM_PROTOCOL_SHAPE=bump"
        );
        let why = not_additive(&frozen.lines, &now);
        assert!(
            why.is_empty(),
            "not an addition, raise PROTOCOL (and MIN_CLIENT_PROTOCOL once the server no longer serves the one before):\n{}",
            why.join("\n")
        );
        let mut notes = frozen.notes.clone();
        notes.push(note.to_string());
        std::fs::write(&path, write_frozen(wire::PROTOCOL, &notes, &now)).unwrap();
        return;
    }
    assert_eq!(
        frozen.protocol,
        Some(wire::PROTOCOL),
        "PROTOCOL is {} and the shape was frozen for {:?}: write it again with ESCOUADE_TEAM_PROTOCOL_SHAPE=bump",
        wire::PROTOCOL,
        frozen.protocol
    );
    let gone: Vec<_> = frozen.lines.difference(&now).collect();
    let came: Vec<_> = now.difference(&frozen.lines).collect();
    assert!(
        gone.is_empty() && came.is_empty(),
        "The shape of the team server's protocol changed (docs/TEAM-SERVER.md §14):\n\
         - before: {gone:#?}\n- now: {came:#?}\n\
         A change that only adds (a route, an optional field or argument, an event of the live connection, a code): \
         ESCOUADE_TEAM_PROTOCOL_SHAPE=\"additive:<ticket> : <what was added>\". \
         A change that breaks: raise PROTOCOL (escouade-team-server/src/lib.rs and escouade-team/src/wire.rs), then \
         ESCOUADE_TEAM_PROTOCOL_SHAPE=bump."
    );
}

#[test]
fn an_addition_is_told_from_a_change_that_breaks() {
    let set = |lines: &[&str]| lines.iter().map(|l| l.to_string()).collect::<BTreeSet<_>>();
    let before = set(&[
        "route GET /v1/devices 01",
        "type Entry 02",
        "code not_found -",
    ]);
    // A route, a method, a code more, a type whose shape grew: additions (said so by a note).
    let grown = set(&[
        "route GET /v1/devices 0f",
        "route POST /v1/devices 03",
        "route GET /v1/leases 04",
        "type Entry 0e",
        "code not_found -",
        "code taken -",
    ]);
    assert!(not_additive(&before, &grown).is_empty());
    // A method, a type, a code gone: no.
    let broken = set(&["route POST /v1/devices 01"]);
    assert_eq!(
        not_additive(&before, &broken),
        [
            "gone: code not_found",
            "gone: route GET /v1/devices",
            "gone: type Entry"
        ]
    );
}

#[test]
fn a_type_never_serialized_is_never_followed_whatever_its_name() {
    // A route gives a `Summary`: the crate defines two, the wire's and a homonym never serialized (ESC-853).
    let sources = |core: &str, wire: &str| {
        let text = format!(
            "#[derive(Debug, serde::Serialize)] pub struct Summary {{ a: {wire} }}\n\
             mod core {{ pub struct Summary {{ rt: {core} }} }}"
        );
        let file = syn::parse_file(&text).unwrap();
        let mut s = Sources::default();
        collect(&file.items, "server", &mut s.types, &mut s.serialized);
        s
    };
    let hash = |s: &Sources| hash_of("fn route() -> Summary", names_in("Summary"), "server", s);
    let before = hash(&sources("u32", "u32"));
    assert_eq!(hash(&sources("u64", "u32")), before);
    assert_ne!(hash(&sources("u32", "u64")), before);
}

/// A definition: its crate, its text as the wire sees it, the names it refers to.
#[derive(Debug, Clone)]
struct Def {
    krate: String,
    public: bool,
    /// Derives `Serialize` or `Deserialize`, or an alias: else only an `impl` of them by hand puts it on the wire.
    wire: bool,
    text: String,
    refs: BTreeSet<String>,
}

#[derive(Default)]
struct Sources {
    types: HashMap<String, Vec<Def>>,
    serialized: BTreeSet<String>,
    files: HashMap<String, syn::File>,
}

/// The crates of the protocol: the client, its cryptography (what the streams carry), the server.
const CRATES: &[(&str, &str)] = &[
    ("crates/escouade-team/src", "client"),
    ("crates/escouade-team-crypto/src", "crypto"),
    ("crates/escouade-team-server/src", "server"),
];

fn sources() -> Sources {
    let root = repo_root();
    let mut out = Sources::default();
    for (dir, krate) in CRATES {
        let mut files = Vec::new();
        rust_files(&root.join(dir), &mut files);
        files.sort();
        for path in files {
            let rel = path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/");
            let Ok(text) = std::fs::read_to_string(&path) else {
                continue;
            };
            let Ok(file) = syn::parse_file(&text) else {
                continue;
            };
            collect(&file.items, krate, &mut out.types, &mut out.serialized);
            out.files.insert(rel, file);
        }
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
            // The fuzzing's bodies and the tests are no part of the wire.
            if p.file_name().is_some_and(|n| n == "fuzzing") {
                continue;
            }
            rust_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs")
            && !p.to_string_lossy().ends_with("_tests.rs")
            && !p.file_name().is_some_and(|n| n == "fuzzing.rs")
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

fn names_of_fields<'a>(fields: impl IntoIterator<Item = &'a syn::Field>) -> BTreeSet<String> {
    fields
        .into_iter()
        .flat_map(|f| names_in(&f.ty.to_token_stream().to_string()))
        .collect()
}

fn derives_serde(attrs: &[syn::Attribute]) -> bool {
    attrs.iter().any(|a| {
        a.path().is_ident("derive")
            && names_in(&a.to_token_stream().to_string())
                .iter()
                .any(|n| n == "Serialize" || n == "Deserialize")
    })
}

fn collect(
    items: &[syn::Item],
    krate: &str,
    types: &mut HashMap<String, Vec<Def>>,
    serialized: &mut BTreeSet<String>,
) {
    for item in items {
        let (name, public, wire, text, refs) = match item {
            syn::Item::Mod(m) if !is_test(&m.attrs) => {
                if let Some((_, inner)) = &m.content {
                    collect(inner, krate, types, serialized);
                }
                continue;
            }
            syn::Item::Impl(i) if !is_test(&i.attrs) => {
                let by_serde = i.trait_.as_ref().is_some_and(|(_, path, _)| {
                    path.segments
                        .last()
                        .is_some_and(|s| s.ident == "Serialize" || s.ident == "Deserialize")
                });
                if let (true, syn::Type::Path(p)) = (by_serde, &*i.self_ty) {
                    if let Some(last) = p.path.segments.last() {
                        serialized.insert(last.ident.to_string());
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
                let refs = names_of_fields(s.fields.iter());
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
                let refs = names_of_fields(e.variants.iter().flat_map(|v| v.fields.iter()));
                (
                    e.ident.to_string(),
                    public,
                    wire,
                    e.to_token_stream().to_string(),
                    refs,
                )
            }
            syn::Item::Type(t) if !is_test(&t.attrs) => {
                let public = matches!(t.vis, syn::Visibility::Public(_));
                let mut t = t.clone();
                t.attrs.clear();
                t.vis = syn::Visibility::Inherited;
                let refs = names_in(&t.ty.to_token_stream().to_string());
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
        types.entry(name).or_default().push(Def {
            krate: krate.to_string(),
            public,
            wire,
            text,
            refs,
        });
    }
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

/// The names of the standard library and of the frameworks: never followed.
const STD: &[&str] = &[
    "Self",
    "Option",
    "Some",
    "None",
    "Vec",
    "String",
    "Result",
    "Ok",
    "Err",
    "Box",
    "Arc",
    "Rc",
    "HashMap",
    "HashSet",
    "BTreeMap",
    "BTreeSet",
    "VecDeque",
    "PathBuf",
    "Path",
    "Value",
    "Map",
    "Duration",
    "Cow",
    "Mutex",
    "RwLock",
    "State",
    "Shared",
    "Response",
    "Request",
    "Extension",
];

/// `text`, then the definitions of the types `refs` it carries, followed: one hash of it all.
fn hash_of(text: &str, refs: BTreeSet<String>, krate: &str, sources: &Sources) -> String {
    let mut seen = BTreeSet::new();
    let mut carried = BTreeSet::new();
    let mut todo: Vec<(String, String)> =
        refs.into_iter().map(|n| (n, krate.to_string())).collect();
    while let Some((name, from)) = todo.pop() {
        if !seen.insert(name.clone()) {
            continue;
        }
        let Some(defs) = sources.types.get(&name) else {
            continue;
        };
        let by_hand = sources.serialized.contains(&name);
        let defs: Vec<&Def> = defs.iter().filter(|d| d.wire || by_hand).collect();
        let own: Vec<&Def> = defs.iter().copied().filter(|d| d.krate == from).collect();
        let chosen: Vec<&Def> = if own.is_empty() {
            defs.iter().copied().filter(|d| d.public).collect()
        } else {
            own
        };
        for d in chosen {
            carried.insert(format!("{name}: {}", d.text));
            for r in &d.refs {
                todo.push((r.clone(), d.krate.clone()));
            }
        }
    }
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

/// A handler's signature as the wire sees it: its arguments (the extractors and what they read) and its result.
fn signature(f: &syn::ItemFn) -> (String, BTreeSet<String>) {
    let mut refs = BTreeSet::new();
    let args: Vec<String> = f
        .sig
        .inputs
        .iter()
        .filter_map(|i| match i {
            syn::FnArg::Typed(t) => {
                let ty = t.ty.to_token_stream().to_string();
                refs.extend(names_in(&ty));
                Some(ty)
            }
            syn::FnArg::Receiver(_) => None,
        })
        .collect();
    let output = f.sig.output.to_token_stream().to_string();
    refs.extend(names_in(&output));
    (format!("fn({}) {output}", args.join(", ")), refs)
}

/// The routes of `router()`: each path with its methods and their handlers (`api::read_team`).
fn routes(lib: &syn::File) -> Vec<(String, String, String)> {
    struct Find(Vec<(String, String, String)>);
    /// The `get(api::x)` and `.post(api::y)` of an expression, outside its layers.
    fn methods(e: &syn::Expr, out: &mut Vec<(String, String)>) {
        match e {
            syn::Expr::Call(c) => {
                if let syn::Expr::Path(p) = &*c.func {
                    let name = p.path.segments.last().unwrap().ident.to_string();
                    if let (true, Some(syn::Expr::Path(h))) = (
                        ["get", "post", "put", "delete"].contains(&name.as_str()),
                        c.args.first(),
                    ) {
                        out.push((
                            name.to_uppercase(),
                            h.path.to_token_stream().to_string().replace(' ', ""),
                        ));
                    }
                }
            }
            syn::Expr::MethodCall(m) => {
                let name = m.method.to_string();
                if let (true, Some(syn::Expr::Path(h))) = (
                    ["get", "post", "put", "delete"].contains(&name.as_str()),
                    m.args.first(),
                ) {
                    out.push((
                        name.to_uppercase(),
                        h.path.to_token_stream().to_string().replace(' ', ""),
                    ));
                }
                methods(&m.receiver, out);
            }
            _ => {}
        }
    }
    impl<'a> syn::visit::Visit<'a> for Find {
        fn visit_expr_method_call(&mut self, m: &'a syn::ExprMethodCall) {
            if m.method == "route" && m.args.len() == 2 {
                if let syn::Expr::Lit(syn::ExprLit {
                    lit: syn::Lit::Str(path),
                    ..
                }) = &m.args[0]
                {
                    let mut found = Vec::new();
                    methods(&m.args[1], &mut found);
                    for (method, handler) in found {
                        self.0.push((method, path.value(), handler));
                    }
                }
            }
            syn::visit::visit_expr_method_call(self, m);
        }
    }
    let router = lib
        .items
        .iter()
        .find_map(|i| match i {
            syn::Item::Impl(imp) => imp.items.iter().find_map(|ii| match ii {
                syn::ImplItem::Fn(f) if f.sig.ident == "router" => Some(f.clone()),
                _ => None,
            }),
            _ => None,
        })
        .expect("Server::router");
    let mut find = Find(Vec::new());
    syn::visit::Visit::visit_impl_item_fn(&mut find, &router);
    find.0
}

/// The codes of the refusals: each string the server gives a `Problem` as its code.
fn codes(sources: &Sources) -> BTreeSet<String> {
    struct Find(BTreeSet<String>, bool);
    impl<'a> syn::visit::Visit<'a> for Find {
        fn visit_expr_call(&mut self, c: &'a syn::ExprCall) {
            if let syn::Expr::Path(p) = &*c.func {
                let path = p.path.to_token_stream().to_string().replace(' ', "");
                let problem = path.ends_with("Problem::new")
                    || path.ends_with("Problem::bad_request")
                    || (self.1 && path == "Self::new");
                if problem {
                    for a in &c.args {
                        if let syn::Expr::Lit(syn::ExprLit {
                            lit: syn::Lit::Str(s),
                            ..
                        }) = a
                        {
                            let v = s.value();
                            if !v.is_empty()
                                && v.chars().all(|c| c.is_ascii_lowercase() || c == '_')
                            {
                                self.0.insert(v);
                                break;
                            }
                        }
                    }
                }
            }
            syn::visit::visit_expr_call(self, c);
        }
    }
    let mut out = BTreeSet::new();
    for (rel, file) in &sources.files {
        if !rel.starts_with("crates/escouade-team-server/") {
            continue;
        }
        let mut find = Find(BTreeSet::new(), rel.ends_with("transport/cbor.rs"));
        syn::visit::Visit::visit_file(&mut find, file);
        out.extend(find.0);
    }
    out
}

fn function<'a>(file: &'a syn::File, name: &str) -> Option<&'a syn::ItemFn> {
    file.items.iter().find_map(|i| match i {
        syn::Item::Fn(f) if f.sig.ident == name => Some(f),
        _ => None,
    })
}

/// The shape of the protocol now: its lines.
fn shape() -> BTreeSet<String> {
    let sources = sources();
    let server = |f: &str| &sources.files[&format!("crates/escouade-team-server/src/{f}")];
    let mut lines = BTreeSet::new();

    // The routes of /v2 (protocol 2, ESC-859), each method with its handler's signature.
    let handlers: BTreeMap<&str, &syn::File> = [
        ("api", server("api.rs")),
        ("live", server("live.rs")),
        ("claim", server("claim.rs")),
        ("server", server("server.rs")),
        ("operate", server("operate.rs")),
        ("backup", server("backup.rs")),
        ("update", server("update.rs")),
        ("requests", server("requests.rs")),
    ]
    .into_iter()
    .collect();
    let routes = routes(server("lib.rs"));
    assert!(
        routes.len() > 30,
        "the routes of router() are read: {routes:?}"
    );
    for (method, path, handler) in routes {
        if !path.starts_with("/v2/") {
            continue;
        }
        let (module, name) = handler
            .rsplit_once("::")
            .unwrap_or(("api", handler.as_str()));
        let f = handlers
            .get(module)
            .and_then(|file| function(file, name))
            .unwrap_or_else(|| panic!("the handler {handler} of {method} {path} not found"));
        let (text, refs) = signature(f);
        lines.insert(format!(
            "route {method} {path} {}",
            hash_of(&text, refs, "server", &sources)
        ));
    }

    // The client's types, each with what it carries.
    for item in &sources.files["crates/escouade-team/src/wire.rs"].items {
        let name = match item {
            syn::Item::Struct(s) if derives_serde(&s.attrs) => s.ident.to_string(),
            syn::Item::Enum(e) if derives_serde(&e.attrs) => e.ident.to_string(),
            _ => continue,
        };
        lines.insert(format!(
            "type {name} {}",
            hash_of(&name, BTreeSet::from([name.clone()]), "client", &sources)
        ));
    }

    // The frames of the live connection, as the server sends them.
    for item in &server("live.rs").items {
        let name = match item {
            syn::Item::Struct(s) if derives_serde(&s.attrs) => s.ident.to_string(),
            syn::Item::Enum(e) if derives_serde(&e.attrs) => e.ident.to_string(),
            _ => continue,
        };
        lines.insert(format!(
            "live {name} {}",
            hash_of(&name, BTreeSet::from([name.clone()]), "server", &sources)
        ));
    }

    // The codes of the refusals, one line each: a code gone breaks a client that reads it.
    for code in codes(&sources) {
        lines.insert(format!("code {code} -"));
    }

    // The headers of the handshake.
    for header in [handshake::HEADER, handshake::MIN_HEADER] {
        lines.insert(format!("header {header} -"));
    }
    lines
}
