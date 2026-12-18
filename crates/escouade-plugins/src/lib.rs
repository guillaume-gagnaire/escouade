//! The installed plugins (docs/PLUGINS-DESIGN.md §3.2, ESC-173): a plugin is installed from a local
//! folder or from a git repository at a tag, copied into the plugins' folder of the app's data
//! (`DataDir::plugins_dir`) and pinned there by its fingerprint (the commit, or the SHA-256 of the
//! folder's files); a folder in development is loaded in place, and read again when it changes.
//!
//! What is installed is listed in `DataDir::plugins_file`. Loading a plugin reads its manifest
//! (`manifest`) and nothing else: no plugin runs here (its process is `runtime`'s, PLG-2). A manifest
//! that does not hold loads nothing, and says why, field by field; a plugin of an API or for an
//! Escouade out of its range is loaded disabled, with the reason; a copy whose files changed
//! since it was installed is too.

#[macro_use]
extern crate escouade_plugin_cli;

/// A text in the interface's language: `tr!("français", "English", args…)`, as the app's.
macro_rules! tr {
    ($($t:tt)+) => {
        tr_in!($crate::i18n::ui(), $($t)+)
    };
}

// The journal and the runtime serve Réglages › Plugins (PLG-4) and the extension points (PLG-5 and
// after); until then, the app only starts and closes them.
#[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
pub mod journal;
// The names of an account's secret and budget (the app's `plugins::accounts` serves the accounts, INT-6).
pub mod accounts;
// « Mettre à jour tout seuls » (ESC-700): which offered updates install without a gesture.
pub mod auto;
// The codes of a plugin's errors (the app's adapters of the sources and code hosts read them, INT-5).
pub mod adapters;
// The conformance bench and the fake Escouade, for `escouade-plugin` and the tests (PLG-3).
pub mod bench;
mod beside;
// The permission rules: the plugins that decide before the user is asked (PLG-8).
pub mod decide;
// What a manifest declares of its harnesses (the app's `plugins::harness` runs them, INT-9).
pub mod described;
// The plugins of the first hand: the ids of the seed, their manifests, the workspace a build of development runs (ESC-355).
pub mod builtin;
// What a manifest says of the facts it is handed (the app's `plugins::events` hands them, PLG-5).
pub mod events;
// The names of the facts.
pub mod facts;
// `files/read`: a file of the plugin's own folder, for both transports (ESC-321).
pub mod files;
pub mod githooks;
// The host of an address.
pub mod hosts;
// Where the isola CLI is (`proc/*`).
pub mod isola;
pub use escouade_plugin_cli::manifest;
/// `proc/*`: the programs of a plugin in WASM.
pub mod procs;
/// A plugin's profiles and the settings of each project (ESC-530).
pub mod profiles;
#[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
pub mod runtime;
// The store of the secrets (the app's keychain).
pub mod secrets;
// The app's seed: the plugins of the first hand the installer carries, installed with no network (ESC-338).
pub mod seed;
// The ports the shared processes of the harnesses listen on (`local:shared`).
pub mod shared_ports;
pub mod socket;
// What is told when a plugin stops (its terminal views).
pub mod stops;
// The tables of the sort of the seed (ESC-373).
pub mod sort;
// The store in the app: its catalogue, its revocation list, a version downloaded and checked (STORE-9).
pub mod store;
// The seal of a version from the store, checked with the keys the app embeds (STORE-8).
pub mod store_keys;
// A version of a team's private store, checked again before it is written (TS-14).
pub mod team;
// Whom the TLS connections trust (the app's requests, the plugins' network, the updates).
pub mod tls;
/// The plugins in WASM, inside the app: `run.js` (ESC-320), `run.wasm` (ESC-331).
pub mod wasm;

/// The languages, as the app's `i18n` gives them.
pub mod i18n {
    pub use escouade_base::i18n::{ui, Lang};

    /// The language of the kit of the Rust plugins that is `lang`.
    pub fn kit(lang: Lang) -> escouade_plugin_kit::i18n::Lang {
        match lang {
            Lang::Fr => escouade_plugin_kit::i18n::Lang::Fr,
            Lang::En => escouade_plugin_kit::i18n::Lang::En,
        }
    }

    /// The system's language, as the app's `i18n::system`: French in the tests, whatever the machine's.
    pub fn system() -> Lang {
        if cfg!(any(test, feature = "testing")) {
            return Lang::Fr;
        }
        escouade_plugin_cli::i18n::system()
    }
}

/// The data folder and the paths, as the app's `paths` gives them.
mod paths {
    #[cfg(any(test, feature = "testing"))]
    pub use escouade_base::testing::test_dir;
    #[cfg(all(test, windows))]
    pub use escouade_base::testing::trim_test_path;
    pub use escouade_model::paths::*;
    pub use escouade_plugin_cli::paths::tools_data_dir;
}

use escouade_model::{fence, git, job, model, proc};

/// The data of the code hosts the host reads (a budget of calls) and the host of an address.
mod forge {
    pub use crate::hosts::{bare_host, host_of};
    pub use escouade_plugin_protocol::forge::RateLimit;
}

/// The store of the secrets, where the app has it.
mod integrations {
    pub mod secrets {
        pub use crate::secrets::SecretStore;
    }
}

// The tests of the host. Those whose helpers the app's tests take too (a fake plugin, a module ready, the fake store…)
// are compiled with the feature `testing` as well, their tests left out.
#[cfg(test)]
mod plugins_bench_tests;
#[cfg(test)]
mod plugins_bench_wasm_tests;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod plugins_protocol_tests;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod plugins_reactor_tests;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod plugins_runtime_tests;
// What a module may take when it is instantiated: the time of its start, its tables and memories (ESC-931).
#[cfg(test)]
mod plugins_bounds_tests;
// The jokers of `permissions.commands` and their hostile cases (ESC-528).
#[cfg(test)]
mod plugins_fresh_tests;
// « Depuis un dossier… » on a plugin's folder as its author has it (issue #43, ESC-652).
#[cfg(test)]
mod plugins_auto_tests;
#[cfg(test)]
mod plugins_folder_tests;
#[cfg(test)]
mod plugins_jokers_tests;
#[cfg(test)]
mod plugins_rust_build_tests;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod plugins_seed_tests;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod plugins_store_tests;
#[cfg(any(test, feature = "testing"))]
#[cfg_attr(not(test), allow(dead_code, unused_imports))]
pub mod plugins_wasm_tests;

/// Each test process's temporary folder of its own, as the app's tests have it.
#[cfg(test)]
#[path = "../../../src-tauri/src/test_tmp.rs"]
mod test_tmp;

/// The version of the app the host is part of (`src-tauri/Cargo.toml`, read by the build script).
pub const APP_VERSION: &str = env!("ESCOUADE_APP_VERSION");

use crate::i18n::Lang;
use crate::paths::DataDir;
use manifest::{Manifest, Problem};
use notify::{RecommendedWatcher, RecursiveMode, Watcher};
use parking_lot::{Mutex, RwLock};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sha2::{Digest, Sha256};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Arc, Weak};
use std::time::Duration;

/// The version of the list of installed plugins.
const INDEX_VERSION: u32 = 1;
/// How long a folder in development stays quiet before it is read again.
const SETTLE: Duration = Duration::from_millis(200);

/// Where an installed plugin comes from.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Origin {
    /// Copied from a local folder.
    Folder { path: String },
    /// Cloned from a git repository at a tag.
    Git { url: String, tag: String },
    /// A folder in development, loaded in place.
    Dev { path: String },
    /// A plugin of the repository's workspace (`plugins/<id-court>/`), its module the one `scripts/plugins-wasm.sh` left
    /// in `<target>/plugins-wasm/`: what a build of development and the tests run of the first hand where the seed has
    /// not its files (ESC-354). Never made by a release, never written by an install: `builtin::REGISTRY` makes it.
    Workspace,
    /// A version of store.escouade.dev (STORE-9), pinned by the SHA-256 of its `version.json`;
    /// `verified`: its seal held when it was installed (it is checked again at each reading).
    Store {
        version: String,
        sha256: String,
        #[serde(default)]
        verified: bool,
        /// The repository, the tag and the commit `version.json` names (« D'où il vient »).
        #[serde(default)]
        repository: String,
        /// Its folder in the repository (ESC-313), empty at its root.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        path: String,
        #[serde(default)]
        tag: String,
        #[serde(default)]
        commit: String,
        /// Installed from the app's seed, with no network (ESC-338): the same bytes as the store's, offered their updates
        /// like any other.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        seed: bool,
    },
    /// A version of a team's private store (TS-14): signed by the team's key, inside its namespace, its archive and
    /// module read from the team's server. Never Escouade's own hand, never in place of a plugin of the same id from
    /// elsewhere: a plugin's identity is its origin and its id.
    Team {
        /// The team's id on this device, and its name (« Acme · privé »).
        team: String,
        #[serde(default)]
        name: String,
        version: String,
        /// The SHA-256 of the statement the team's key signed.
        sha256: String,
    },
}

impl Origin {
    /// The team a plugin of a team's store comes from.
    pub fn team(&self) -> Option<&str> {
        match self {
            Origin::Team { team, .. } => Some(team),
            _ => None,
        }
    }
}

/// What the plugin `id` of `origin` may take of Escouade's own (ESC-314): the hand its manifest is
/// read with. Escouade's own hand is its origin and its id together (audit SEC-27): an id
/// `dev.escouade.*` that comes from the seed or from a version of the store signed for it (the
/// store takes them from the app's repository alone, then signs). A folder in development, a
/// folder copied or a repository cloned, which anyone may hand out, are of anyone's hand whatever
/// their id, and the id `dev.escouade.*` is refused to them: what holds that id at run time
/// (`builtin::first_hand`) came that way. A build of development gives the same hand to a module
/// of the seed that is not signed (`scripts/seed-dev.sh`) and to the workspace's (`plugins/`,
/// what the tests run of the first hand); a release does not.
pub fn hand_of(origin: &Origin, id: &str) -> manifest::Hand {
    let ours = match origin {
        Origin::Store { verified: true, .. } | Origin::Workspace => true,
        Origin::Store { seed: true, .. } => cfg!(debug_assertions),
        Origin::Dev { .. } => dev_of_the_first_hand(),
        Origin::Store { .. } | Origin::Folder { .. } | Origin::Git { .. } | Origin::Team { .. } => {
            false
        }
    };
    if ours && builtin::first_hand(id) {
        manifest::Hand::First
    } else {
        manifest::Hand::Third
    }
}

/// A test that loads in development a plugin of `plugins/` it changed (`Plugins::load_dev_of_the_first_hand`): the
/// folders in development of its process are of Escouade's own hand, as before SEC-27. Never in a build of the app.
#[cfg(any(test, feature = "testing"))]
static DEV_OF_THE_FIRST_HAND: std::sync::atomic::AtomicBool =
    std::sync::atomic::AtomicBool::new(false);

/// Whether a folder in development is of Escouade's own hand: in a test that said so alone, never in the app.
fn dev_of_the_first_hand() -> bool {
    #[cfg(any(test, feature = "testing"))]
    return DEV_OF_THE_FIRST_HAND.load(Ordering::SeqCst);
    #[cfg(not(any(test, feature = "testing")))]
    false
}

/// A folder in development whose `run.js` bundle is not there (issue #43): the refusal says what to run too.
fn unbuilt_bundle(mut r: Refusal, dir: &Path, lang: Lang) -> Refusal {
    let unbuilt = r
        .problems
        .iter()
        .any(|p| p.problem.path == "run.js" && p.problem.code == manifest::Code::File);
    if unbuilt {
        r.message.push('\n');
        r.message.push_str(&tr_in!(
            lang,
            "Son bundle n'est pas encore construit : lance d'abord `npm run build` dans {}, puis charge le dossier.",
            "Its bundle is not built yet: run `npm run build` in {} first, then load the folder.",
            dir.display()
        ));
    }
    r
}

/// A plugin of the list (`plugins.json`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Installed {
    pub id: String,
    pub origin: Origin,
    /// What pins it: `git:<commit>`, `sha256:<files>`; empty for a folder in development.
    pub fingerprint: String,
    /// The SHA-256 of its copy's files (`digest`), compared when it is loaded; empty in development.
    #[serde(default)]
    pub digest: String,
    pub installed_at: String,
    #[serde(flatten)]
    pub choices: Choices,
}

/// What the user chose for an installed plugin (PLG-4): kept across its updates, and across an
/// uninstall that keeps its data.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Choices {
    /// The app's switch: off, nothing of it runs or reaches a project.
    #[serde(default = "yes")]
    pub enabled: bool,
    /// Its switch in a project, by the project's id, where the user set it; elsewhere, on unless
    /// the project is private (`active_in`).
    #[serde(default)]
    pub projects: BTreeMap<String, bool>,
    /// The permissions taken back (`asks`' words): it goes on without them.
    #[serde(default)]
    pub revoked: Vec<String>,
    /// The values of its settings (`contributes.settings`), by key.
    #[serde(default)]
    pub settings: Map<String, Value>,
    /// The fingerprint of the commands it runs on facts (`contributes.commands`) the user agreed
    /// to (`events::commands_fingerprint`, PLG-5): other commands run nothing until agreed again;
    /// empty, none runs.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub commands_approved: String,
    /// The values of its settings of each project (`"scope": "project"`, ESC-530), by the project's id then the key: this
    /// machine's, ahead of the project's `.escouade.yml`. A `profile` setting holds a profile's id, or null for « Aucun
    /// profil ».
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub project_settings: BTreeMap<String, Map<String, Value>>,
    /// Its profiles (`contributes.profiles`), by kind, in the order they were made: their simple fields alone.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profiles: BTreeMap<String, Vec<profiles::Profile>>,
    /// The names in the keychain of the secrets Escouade kept for it (never their values): what its uninstall erases, the
    /// keychain listing nothing by prefix (§2.3).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub secret_names: Vec<String>,
    /// The commands of its harnesses the user agreed to (audit SEC-01, ESC-589): by the harness's id in its manifest, the
    /// fingerprints of the lines agreed (`consent::LaunchLine`, the latest first, a few kept). A harness of a third party
    /// whose line is not among them asks again before it runs.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub harnesses_approved: BTreeMap<String, Vec<String>>,
    /// Its last update made by itself (ESC-700, « Mettre à jour tout seuls »): what its tab Versions and the page Mises à
    /// jour say. An install by a gesture takes it off.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub auto_updated: Option<auto::AutoUpdated>,
}

impl Default for Choices {
    fn default() -> Self {
        Self {
            enabled: true,
            projects: BTreeMap::new(),
            revoked: Vec::new(),
            settings: Map::new(),
            commands_approved: String::new(),
            project_settings: BTreeMap::new(),
            profiles: BTreeMap::new(),
            secret_names: Vec::new(),
            harnesses_approved: BTreeMap::new(),
            auto_updated: None,
        }
    }
}

fn yes() -> bool {
    true
}

/// Whether a plugin of `choices` reaches the project `project`: where the user set it, as set;
/// elsewhere, unless the project is private (§3.3); never with the app's switch off.
// The events reach a project by it (PLG-5, `reaches`); Réglages › Plugins applies the same rule in the window.
pub fn active_in(choices: &Choices, project: &str, private: bool) -> bool {
    choices.enabled && choices.projects.get(project).copied().unwrap_or(!private)
}

/// The settings a plugin works with in a project (PLG-14): the user's (`choices`), then over them
/// those of the project's `.escouade.yml` (`plugins.<id>`), but only the keys it declares
/// (`contributes.settings`, never one of its secrets) with a value of their type (a `select`
/// among its options, when it lists them). The rest of the file's is left out.
pub fn project_settings(
    manifest: &Manifest,
    mine: &Map<String, Value>,
    file: &Map<String, Value>,
) -> Map<String, Value> {
    let mut out = mine.clone();
    let declared = manifest
        .contributes
        .get("settings")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let secrets = secret_keys(manifest);
    for (key, value) in file {
        if secrets.contains(key) {
            continue;
        }
        let Some(decl) = declared
            .iter()
            .find(|d| d.get("key").and_then(Value::as_str) == Some(key.as_str()))
        else {
            continue;
        };
        // What its author keeps off the file (`repo: false`), and a value imported from a file, never come from it
        // (ESC-525).
        if decl.get("repo").and_then(Value::as_bool) == Some(false) || decl.get("import").is_some()
        {
            continue;
        }
        let fits = match decl.get("type").and_then(Value::as_str) {
            Some("string") => value.is_string(),
            Some("number") => value.is_number(),
            Some("boolean") => value.is_boolean(),
            Some("select") => value.as_str().is_some_and(|v| {
                decl.get("options")
                    .and_then(Value::as_array)
                    .is_none_or(|options| {
                        options.iter().any(|o| {
                            o.as_str()
                                .or_else(|| o.get("value").and_then(Value::as_str))
                                == Some(v)
                        })
                    })
            }),
            _ => false,
        };
        if fits {
            out.insert(key.clone(), value.clone());
        }
    }
    out
}

/// Why this Escouade (`app`) loads a plugin of a manifest that holds disabled, in `lang`; None when it serves it: a
/// `run.command` is no longer started (ESC-355), a point of the contract it reads but does not serve yet is never served
/// by half (`Manifest::unserved`, ESC-525), a range of Escouade out of this one.
pub fn load_refusal(m: &Manifest, app: &str, lang: Lang) -> Option<String> {
    if m.run.as_ref().is_some_and(|r| r.in_wasm().is_none()) {
        return Some(manifest::command_refused(lang));
    }
    m.unserved(lang).or_else(|| m.refusal(app, lang))
}

/// What a plugin may do, a word each, the strongest first (§3.4): `run` (it runs a program),
/// `harness:<program> <args>` (what an ACP harness it describes runs: PLG-6, `described_lines`), what else its harnesses
/// say (`harnessInstall`, `harnessUpdate`, `harnessUnset`: SEC-30, `told_words`), `decide`
/// (it decides the agents' permissions), then `commands:<c>`, `env:<variable>` (ESC-424, taken back with the plugin alone), `files:<root>:<access>`, `events:<e>`, `network:<host>` and
/// `secrets:<key>`.
pub fn asks(m: &Manifest) -> Vec<String> {
    let p = &m.permissions;
    let mut out = Vec::new();
    if m.run.is_some() {
        out.push("run".to_string());
    }
    for h in described::harnesses_of(&m.contributes) {
        out.extend(
            described::described_lines(&h)
                .into_iter()
                .map(|l| format!("harness:{l}")),
        );
        out.extend(described::told_words(&h));
    }
    if p.decide {
        out.push("decide".to_string());
    }
    out.extend(p.commands.iter().map(|w| format!("commands:{w}")));
    if let Some(n) = processes_asked(m) {
        out.push(format!("{PROCESSES_WORD}{n}"));
    }
    out.extend(p.env.iter().flatten().map(|v| format!("env:{v}")));
    out.extend(p.files.iter().map(|f| format!("files:{}", f.word())));
    for (kind, words) in [
        ("events", &p.events),
        ("network", &p.network),
        ("secrets", &p.secrets),
    ] {
        out.extend(words.iter().map(|w| format!("{kind}:{w}")));
    }
    out
}

/// The word of the programs at once a plugin asks for beyond the 4 it has without asking (`processes:<n>`, ESC-529).
pub const PROCESSES_WORD: &str = "processes:";

/// How many programs at once `m` asks for beyond the 4 it has without asking (`limits.processes`), as the host serves
/// them (`procs::at_once`, never more than 16); None at 4 or less, or when it runs no command: nothing to say nor to
/// consent to.
pub fn processes_asked(m: &Manifest) -> Option<usize> {
    if m.run.is_none() || m.permissions.commands.is_empty() {
        return None;
    }
    let n = procs::at_once(m.limits.processes);
    (n > procs::AT_ONCE).then_some(n)
}

/// What of `wanted` the user did not consent to in `before` (an update's `grown`): a word not there, but the programs at
/// once only when they grow (beyond 4 or beyond what was granted): fewer asks nothing (ESC-529).
pub fn grown(wanted: &[String], before: &[String]) -> Vec<String> {
    let at_once = |words: &[String]| {
        words
            .iter()
            .filter_map(|w| w.strip_prefix(PROCESSES_WORD)?.parse::<usize>().ok())
            .max()
            .unwrap_or(procs::AT_ONCE)
    };
    wanted
        .iter()
        .filter(|w| match w.strip_prefix(PROCESSES_WORD) {
            Some(n) => n.parse::<usize>().map_or(true, |n| n > at_once(before)),
            None => !before.contains(w),
        })
        .cloned()
        .collect()
}

/// Whether the permission `word` can be taken back: all but the program itself (switched off
/// with the plugin). The programs at once taken back, it has the 4 it has without asking.
pub fn revocable(word: &str) -> bool {
    word != "run" && !word.starts_with("harness") && !word.starts_with("env:")
}

/// `m` without the permissions of `revoked`: what its process is given.
pub fn granted(m: &Manifest, revoked: &[String]) -> Manifest {
    let mut m = m.clone();
    if revoked.is_empty() {
        return m;
    }
    let keep = |kind: &str, words: &mut Vec<String>| {
        words.retain(|w| !revoked.contains(&format!("{kind}:{w}")));
    };
    let p = &mut m.permissions;
    keep("commands", &mut p.commands);
    keep("events", &mut p.events);
    keep("network", &mut p.network);
    keep("secrets", &mut p.secrets);
    p.files
        .retain(|f| !revoked.contains(&format!("files:{}", f.word())));
    if revoked.iter().any(|w| w == "decide") {
        p.decide = false;
    }
    if let Some(n) = processes_asked(&m) {
        if revoked.contains(&format!("{PROCESSES_WORD}{n}")) {
            m.limits.processes = None;
        }
    }
    m
}

/// The keys of a plugin's secrets: those it declares fields for (`contributes.secrets`) and those
/// it may ask for by name (`permissions.secrets`, a pattern left out). Never one with `#`: that is the pieces' of a long
/// secret (ESC-527), and `contributes.secrets` takes none.
pub fn secret_keys(m: &Manifest) -> Vec<String> {
    let mut keys: Vec<String> = m
        .contributes
        .get("secrets")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|s| s.get("key").and_then(Value::as_str).map(str::to_string))
        .filter(|k| !k.contains('#'))
        .collect();
    for k in &m.permissions.secrets {
        // The secrets of a profile (`profile:<kind>`) are its fields', kept by profile, never one key of the page.
        if !k.ends_with('*') && !k.starts_with("profile:") && !k.contains('#') && !keys.contains(k)
        {
            keys.push(k.clone());
        }
    }
    keys
}

/// A newer version found for an installed plugin: offered, never installed by itself (§3.2).
/// How the store was read for « Rechercher des mises à jour » (ESC-405): when its offers were last read, and why it did
/// not answer this time (the offers of `read_at` were looked at).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StoreRead {
    pub read_at: Option<String>,
    pub error: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub version: String,
    /// The tag it is at, for a plugin of a git repository.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// For a plugin of the store: whether that version is verified (« v1.3.0 · non vérifiée »).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub verified: Option<bool>,
    /// That version is the one the app's seed holds: it installs from there, with no network.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub seed: bool,
}

/// A version withdrawn or unverified by the revocation list (docs/STORE.md §4.6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Withdrawn {
    /// `disable` (stopped, switched off) or `unverify` (the seal goes).
    pub action: String,
    pub version: String,
    pub reason: String,
    pub date: String,
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct Index {
    version: u32,
    plugins: Vec<Installed>,
}

/// `plugins.json` as it is read: each entry on its own, so that one that does not read (a plugin 2.1 gave) loses
/// nothing of the others.
#[derive(Deserialize)]
struct RawIndex {
    #[serde(default)]
    version: u32,
    #[serde(default)]
    plugins: Vec<Value>,
}

/// What pins a plugin of the workspace: nothing but its module, read again at each start.
const WORKSPACE: &str = "workspace";

/// Why a plugin was not installed: the fields of its manifest that are wrong, or another reason.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Refusal {
    /// The whole reason, in the interface's language: a line per field that is wrong.
    pub message: String,
    pub problems: Vec<ProblemView>,
}

/// A field of a manifest that is wrong, with what is wrong in words.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProblemView {
    #[serde(flatten)]
    pub problem: Problem,
    pub message: String,
}

impl Refusal {
    pub fn other(message: String) -> Self {
        Self {
            message,
            problems: Vec::new(),
        }
    }

    fn invalid(lang: Lang, problems: &[Problem]) -> Self {
        let views: Vec<ProblemView> = problems
            .iter()
            .map(|p| ProblemView {
                problem: p.clone(),
                message: p.message(lang),
            })
            .collect();
        let mut message = tr_in!(
            lang,
            "Le manifeste ({}) n'est pas valide ; rien n'a été chargé :",
            "The manifest ({}) does not hold; nothing was loaded:",
            manifest::FILE
        );
        for v in &views {
            message.push_str("\n- ");
            message.push_str(&v.message);
        }
        Self {
            message,
            problems: views,
        }
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

/// Where a plugin stands once loaded.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum State {
    /// Loaded.
    Ready,
    /// Loaded, but disabled: an API or an Escouade out of its range, its copy changed.
    Disabled { reason: String },
    /// Nothing loaded: its manifest does not hold, or is gone.
    Invalid {
        reason: String,
        problems: Vec<ProblemView>,
    },
}

/// A plugin as the interface shows it.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginView {
    pub id: String,
    /// Its name in the interface's language (its id when its manifest does not hold).
    pub name: String,
    pub version: String,
    pub description: String,
    pub origin: Origin,
    pub fingerprint: String,
    /// The folder it is loaded from.
    pub folder: String,
    pub declarative: bool,
    pub state: State,
    /// The fields of its manifest Escouade does not know, ignored.
    pub ignored: Vec<String>,
    pub manifest: Option<Manifest>,
    pub installed_at: String,
    /// What the user chose: its switches, the permissions taken back, its settings.
    pub choices: Choices,
    /// The command lines it runs on facts (`contributes.commands`, PLG-5).
    pub commands: Vec<String>,
    /// Whether those commands, as they are now, were agreed to (true without any).
    pub commands_approved: bool,
    /// What it may do (`asks`), the strongest first.
    pub asks: Vec<String>,
    /// The keys of its secrets (`secret_keys`).
    pub secret_keys: Vec<String>,
    /// A newer version found, offered.
    pub update: Option<Update>,
    /// « Vérifié par Escouade »: a version of the store whose signature holds here, now, with the
    /// app's keys against the `version.json` kept (offline too).
    pub verified: bool,
    /// The key that made that seal and the role it sealed in (ESC-592): what the plugin's page says.
    pub seal: Option<store_keys::SealKey>,
    /// What the revocation list says of this version, if anything.
    pub withdrawn: Option<Withdrawn>,
    /// A plugin not installed from the store whose id the store has (from a git repository, a
    /// folder): the version it would install in its place (docs/STORE.md §5.2).
    pub in_store: Option<store::Offer>,
}

/// A plugin as last read from its folder.
#[derive(Debug, Clone)]
struct Loaded {
    installed: Installed,
    folder: PathBuf,
    read: Result<manifest::Read, Fault>,
    /// The SHA-256 of the copy's files as found, when it is not the one installed.
    changed: bool,
    /// A folder in development's files when it was read: an event of its watcher that changed
    /// nothing (one delivered late, a file written again as it was) reads nothing again (`reload`).
    seen: Option<Seen>,
    /// A version of the store: its `version.json` and its signature as kept, which the seal is
    /// checked against.
    proof: Option<Proof>,
}

/// What proves a version of the store: its `version.json` and, when verified, its `.minisig`.
#[derive(Debug, Clone)]
struct Proof {
    json: Vec<u8>,
    minisig: Option<String>,
}

/// A folder in development as last read: its stamp, cheap to take again at each event, and the
/// SHA-256 of its files, taken again only when the stamp moved.
#[derive(Debug, Clone, PartialEq)]
struct Seen {
    stamp: String,
    digest: String,
}

/// What kept a plugin's manifest from being read.
#[derive(Debug, Clone)]
enum Fault {
    /// Its folder or its manifest is gone.
    Missing,
}

/// The installed plugins of the app.
pub struct Plugins {
    me: Weak<Self>,
    data: DataDir,
    /// This Escouade's version, which a plugin's range is compared to.
    app_version: String,
    loaded: RwLock<Vec<Loaded>>,
    /// One install, removal or reload at a time.
    writing: Mutex<()>,
    watchers: Mutex<HashMap<String, RecommendedWatcher>>,
    /// Told the id of a folder in development that changed.
    changes: Mutex<Option<mpsc::Sender<String>>>,
    /// Counts the reloads of the folders in development (for the tests).
    revision: AtomicU64,
    /// The newer versions found (`check_updates`), by id.
    updates: RwLock<HashMap<String, Update>>,
    /// What an inspection set aside, by its token, until it is installed or discarded.
    staged: Mutex<HashMap<String, Staged>>,
    /// Told the id of each folder in development read again (the runtime forgets its host).
    reloaded: Mutex<Vec<ReloadHook>>,
    /// The store's revocation list, as last taken (STORE-9).
    revocations: RwLock<Option<store::RevocationList>>,
    /// The plugins a team's circuit breaker takes out (TS-15), with what the sheet says: disabled while it holds, as
    /// the store's revocation list does, the user's own switch untouched.
    cuts: RwLock<BTreeMap<String, String>>,
    /// The revocation lists of the teams (TS-14), by team: each applies to its team's plugins alone.
    team_revocations: RwLock<BTreeMap<String, store::RevocationList>>,
    /// The folder of the app's program: beside it, a build of development finds the workspace's modules
    /// (`<target>/plugins-wasm`, `builtin::folder`).
    app_dir: PathBuf,
    /// What the store offers, by id (`Store::offers`).
    offers: RwLock<HashMap<String, store::Offer>>,
    /// The app's seed (ESC-338).
    seed: seed::Seed,
    /// Why the seed did not install a plugin, by id.
    seed_refused: RwLock<BTreeMap<String, String>>,
    /// One change of `.seed.json` at a time.
    seed_notes_lock: Mutex<()>,
    /// One save of the list of installed plugins at a time, its content taken under it (ESC-535): the last change wins.
    saving: Mutex<()>,
    /// One sending of the seed's counts at a time (`send_seed_counts`).
    counting: tokio::sync::Mutex<()>,
}

type ReloadHook = Box<dyn Fn(&str) + Send + Sync>;

/// A plugin read before it is installed (the install window, §3.4): who made it and where it
/// comes from, what it adds and what it may do, and what grew since the version installed.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Preview {
    /// What `install` and `discard` take.
    pub token: String,
    /// Its icon, read in what was set aside (`Plugins::icon` once it is installed).
    pub icon: Option<String>,
    pub id: String,
    pub name: String,
    pub version: String,
    pub description: String,
    pub origin: Origin,
    pub fingerprint: String,
    pub declarative: bool,
    /// Why this Escouade would load it disabled (an API or a version out of its range).
    pub refusal: Option<String>,
    pub asks: Vec<String>,
    /// The version of the same id installed now: this is an update.
    pub previous: Option<Previous>,
    /// What it may do that the version installed may not: the user's consent is asked again.
    pub grown: Vec<String>,
    pub manifest: Manifest,
    /// A version of the store whose signature holds with the app's keys: « Vérifié par Escouade ».
    pub verified: bool,
    /// Why the revocation list took its seal off, if it did.
    pub unverified: Option<String>,
    /// A folder or a repository read under « N'installer que des versions vérifiées » (SEC-01, ESC-589): the version of
    /// the store, verified, whose files are the same as its own (`hold_to_store`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub matches_store: Option<String>,
    /// The module a `run.wasm` plugin of a folder will run, by its path in what was set aside (or in the folder in
    /// development): `packs/<id>-<version>.wasm` or `plugin.wasm` (issue #43, ESC-652). The fingerprint covers it.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
}

/// The installed version an inspection would replace.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Previous {
    pub version: String,
    pub fingerprint: String,
    pub asks: Vec<String>,
}

/// What an inspection set aside: its copy (none for a folder in development).
struct Staged {
    installed: Installed,
    dir: Option<PathBuf>,
    proof: Option<Proof>,
}

impl Plugins {
    /// The plugins of `data`, read once, the folders in development watched; in the tests, without the workspace's
    /// (the core's own are `load_for_core`).
    #[cfg(any(test, feature = "testing"))]
    pub fn load(data: DataDir, app_version: &str) -> Arc<Self> {
        let app_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        // The tests of the installs and of the runtime count on a list that holds what they put there: the workspace
        // is loaded by `load_in`.
        Self::load_with(data, app_version, app_dir, false, seed::Seed::default())
    }

    /// The plugins of the app's core; in a build of development and the tests, the workspace's with them (the core uses
    /// them: a launch environment, GitHub's accounts), their modules those the build made beside the tests.
    #[cfg(any(test, feature = "testing"))]
    pub fn load_for_core(data: DataDir, app_version: &str) -> Arc<Self> {
        Self::load_seeded(data, app_version, seed::Seed::default())
    }

    /// As `load_for_core`, with the app's seed: `sync_seed` installs what it holds once the revocation lists are known.
    pub fn load_seeded(data: DataDir, app_version: &str, seed: seed::Seed) -> Arc<Self> {
        let mut app_dir = std::env::current_exe()
            .ok()
            .and_then(|p| p.parent().map(Path::to_path_buf))
            .unwrap_or_default();
        if cfg!(any(test, feature = "testing")) && app_dir.file_name().is_some_and(|n| n == "deps")
        {
            app_dir.pop();
        }
        Self::load_with(data, app_version, app_dir, true, seed)
    }

    /// As `load`, the workspace's modules beside `app_dir` (the tests').
    #[cfg(any(test, feature = "testing"))]
    pub fn load_in(data: DataDir, app_version: &str, app_dir: PathBuf) -> Arc<Self> {
        Self::load_with(data, app_version, app_dir, true, seed::Seed::default())
    }

    fn load_with(
        data: DataDir,
        app_version: &str,
        app_dir: PathBuf,
        workspace: bool,
        seed: seed::Seed,
    ) -> Arc<Self> {
        let me = Arc::new_cyclic(|me| Self {
            me: me.clone(),
            data,
            app_version: app_version.to_string(),
            loaded: RwLock::new(Vec::new()),
            writing: Mutex::new(()),
            watchers: Mutex::new(HashMap::new()),
            changes: Mutex::new(None),
            revision: AtomicU64::new(0),
            updates: RwLock::new(HashMap::new()),
            staged: Mutex::new(HashMap::new()),
            reloaded: Mutex::new(Vec::new()),
            revocations: RwLock::new(None),
            cuts: RwLock::new(BTreeMap::new()),
            team_revocations: RwLock::new(BTreeMap::new()),
            app_dir,
            offers: RwLock::new(HashMap::new()),
            seed,
            seed_refused: RwLock::new(BTreeMap::new()),
            seed_notes_lock: Mutex::new(()),
            saving: Mutex::new(()),
            counting: tokio::sync::Mutex::new(()),
        });
        let index = me.index();
        let loaded: Vec<Loaded> = me
            .with_workspace(index.plugins, workspace)
            .into_iter()
            .map(|i| me.read(i))
            .collect();
        for l in &loaded {
            if let Origin::Dev { path } = &l.installed.origin {
                me.watch(&l.installed.id, Path::new(path));
            }
        }
        *me.loaded.write() = loaded;
        me
    }

    /// The list `installed` with the workspace's plugins, in a build of development and the tests (`Origin::Workspace`):
    /// each of `builtin::REGISTRY` the seed has not the files of and that is not installed otherwise, its choices those
    /// kept for it. What is installed of an id (the seed, the store, a folder) stays: no plugin wins by its id.
    fn with_workspace(&self, installed: Vec<Installed>, workspace: bool) -> Vec<Installed> {
        let mut out: Vec<Installed> = installed
            .into_iter()
            .filter(|i| i.origin != Origin::Workspace || (workspace && self.in_workspace(&i.id)))
            .collect();
        if !workspace {
            return out;
        }
        for e in builtin::REGISTRY.iter().filter(|e| self.in_workspace(e.id)) {
            if out.iter().any(|i| i.id == e.id) {
                continue;
            }
            out.push(Installed {
                id: e.id.to_string(),
                origin: Origin::Workspace,
                fingerprint: WORKSPACE.to_string(),
                digest: String::new(),
                installed_at: now(),
                choices: self.kept(e.id).unwrap_or_default(),
            });
        }
        out
    }

    /// Whether a build of development or a test runs the plugin `id` from the workspace: one of the registry whose files
    /// the seed has not. A release never does.
    fn in_workspace(&self, id: &str) -> bool {
        cfg!(any(debug_assertions, test)) && builtin::is_builtin(id) && !self.seed.has(id)
    }

    /// The list of `plugins.json`, an entry that does not read left out (and said). An entry of a plugin Escouade 2.1
    /// gave (its origin `builtin`, gone with ESC-355) is not one any more: its choices are kept as « Garder ses réglages »
    /// keeps them, for the seed to install it with them (`sync_seed`) when the sort wants it, or a gesture; its secrets
    /// stay in the keychain. It is not noted uninstalled: the user did not take it away.
    fn index(&self) -> Index {
        let Some(raw) = crate::paths::read_kept(&self.data.plugins_file())
            .and_then(|b| serde_json::from_slice::<RawIndex>(&b).ok())
        else {
            return Index::default();
        };
        let mut plugins = Vec::new();
        for entry in raw.plugins {
            if entry["origin"]["kind"] == "builtin" {
                self.keep_given(&entry);
                continue;
            }
            match serde_json::from_value::<Installed>(entry.clone()) {
                Ok(i) => plugins.push(i),
                Err(e) => log::warn!("plugins.json: an entry does not read ({e}): {entry}"),
            }
        }
        Index {
            version: raw.version,
            plugins,
        }
    }

    /// Keeps the choices of an entry of a plugin 2.1 gave (`index`), unless choices are kept for it already.
    fn keep_given(&self, entry: &Value) {
        let Some(id) = entry["id"].as_str().filter(|id| manifest::is_id(id)) else {
            return;
        };
        let kept = self.kept_file(id);
        if kept.exists() {
            return;
        }
        let choices: Choices = serde_json::from_value(entry.clone()).unwrap_or_default();
        let saved = kept
            .parent()
            .map_or(Ok(()), std::fs::create_dir_all)
            .and_then(|_| serde_json::to_vec_pretty(&choices).map_err(std::io::Error::other))
            .and_then(|bytes| crate::paths::write_atomic(&kept, &bytes));
        match saved {
            Ok(()) => {
                log::info!("plugin {id}: given by Escouade 2.1, its choices kept for the seed")
            }
            Err(e) => log::warn!("plugin {id}: given by Escouade 2.1, its choices not kept: {e}"),
        }
    }

    fn save(&self) -> std::io::Result<()> {
        let _one = self.saving.lock();
        let index = Index {
            version: INDEX_VERSION,
            plugins: self
                .loaded
                .read()
                .iter()
                .map(|l| l.installed.clone())
                .collect(),
        };
        let bytes = serde_json::to_vec_pretty(&index).map_err(std::io::Error::other)?;
        std::fs::create_dir_all(self.data.root())?;
        crate::paths::write_atomic(&self.data.plugins_file(), &bytes)
    }

    /// The folder a plugin is loaded from.
    fn folder_of(&self, i: &Installed) -> PathBuf {
        match &i.origin {
            Origin::Dev { path } => PathBuf::from(path),
            Origin::Workspace => builtin::folder(&i.id, &self.app_dir),
            _ => self.data.plugins_dir().join(&i.id),
        }
    }

    fn read(&self, installed: Installed) -> Loaded {
        let folder = self.folder_of(&installed);
        let hand = hand_of(&installed.origin, &installed.id);
        let read = match installed.origin {
            // Its folder holds its module, not its sources: its manifest is the repository's, read as it is.
            Origin::Workspace => builtin::manifest_text(&installed.id, &self.app_version)
                .map(|t| manifest::read(&t, hand))
                .ok_or(Fault::Missing),
            _ => std::fs::read_to_string(folder.join(manifest::FILE))
                .map(|t| manifest::read_in(&t, hand, &folder))
                .map_err(|_| Fault::Missing),
        };
        let changed = read.is_ok()
            && !installed.digest.is_empty()
            && digest(&folder).ok().as_deref() != Some(installed.digest.as_str());
        let seen = matches!(installed.origin, Origin::Dev { .. })
            .then(|| {
                Some(Seen {
                    stamp: stamp(&folder).ok()?,
                    digest: digest(&folder).ok()?,
                })
            })
            .flatten();
        let proof = matches!(installed.origin, Origin::Store { .. })
            .then(|| {
                let dir = self.proof_dir(&installed.id);
                Some(Proof {
                    json: std::fs::read(dir.join("version.json")).ok()?,
                    minisig: std::fs::read_to_string(dir.join("version.json.minisig")).ok(),
                })
            })
            .flatten();
        Loaded {
            installed,
            folder,
            read,
            changed,
            seen,
            proof,
        }
    }

    /// Every installed plugin, as last read, in `lang`.
    pub fn list(&self, lang: Lang) -> Vec<PluginView> {
        self.loaded
            .read()
            .iter()
            .map(|l| self.view(l, lang))
            .collect()
    }

    /// One installed plugin, as last read, in `lang`.
    pub fn get(&self, id: &str, lang: Lang) -> Option<PluginView> {
        self.loaded
            .read()
            .iter()
            .find(|l| l.installed.id == id)
            .map(|l| self.view(l, lang))
    }

    /// What the plugins of the seed contribute to `point` (INT-14): for each that holds, its id, the user's choices
    /// and the items of the point. For the points the core serves itself with a plugin of its own hand (a launch
    /// environment), never one of another or a folder: those are not asked to run a command of the core's.
    pub fn first_hand_contributions(&self, point: &str) -> Vec<(String, Choices, Vec<Value>)> {
        self.loaded
            .read()
            .iter()
            .filter(|l| {
                l.installed.origin == Origin::Workspace
                    || (matches!(l.installed.origin, Origin::Store { .. })
                        && hand_of(&l.installed.origin, &l.installed.id) == manifest::Hand::First
                        && self.seed.has(&l.installed.id))
            })
            .filter_map(|l| {
                let m = l.read.as_ref().ok()?.manifest.as_ref().ok()?;
                let items = m.contributes.get(point)?.as_array()?.clone();
                (m.id == l.installed.id).then(|| (m.id.clone(), l.installed.choices.clone(), items))
            })
            .collect()
    }

    /// The icon of the installed plugin `id`, as a `data:image/png` address the window shows:
    /// taken by its id alone, read in its folder and never out of it (`manifest::icon_file`), its
    /// header checked again (a folder in development may have changed it). `Ok(None)` for a
    /// plugin without one, or whose manifest does not hold (the window draws its letters); an
    /// error for an id that is not installed.
    pub fn icon(&self, id: &str) -> Result<Option<String>, String> {
        let (folder, rel) = {
            let loaded = self.loaded.read();
            let l = loaded
                .iter()
                .find(|l| l.installed.id == id)
                .ok_or_else(|| format!("no plugin {id} is installed"))?;
            let rel = match &l.read {
                Ok(manifest::Read {
                    manifest: Ok(m), ..
                }) => m.icon.clone(),
                _ => None,
            };
            (l.folder.clone(), rel)
        };
        Ok(rel.and_then(|r| icon_data(&folder, &r)))
    }

    fn view(&self, l: &Loaded, lang: Lang) -> PluginView {
        let i = &l.installed;
        let seal = self.sealed(l);
        let (manifest, ignored, state) = match &l.read {
            Err(Fault::Missing) => (
                None,
                Vec::new(),
                State::Invalid {
                    reason: tr_in!(
                        lang,
                        "Son manifeste ({}) est introuvable dans {}.",
                        "Its manifest ({}) is not found in {}.",
                        manifest::FILE,
                        l.folder.display()
                    ),
                    problems: Vec::new(),
                },
            ),
            Ok(read) => match &read.manifest {
                Err(problems) => {
                    let r = Refusal::invalid(lang, problems);
                    (
                        None,
                        read.ignored.clone(),
                        State::Invalid {
                            reason: r.message,
                            problems: r.problems,
                        },
                    )
                }
                Ok(m) => {
                    let state = if m.id != i.id {
                        State::Disabled {
                            reason: tr_in!(
                                lang,
                                "Son id a changé ({} devenu {}) : charge le dossier à nouveau.",
                                "Its id changed ({} became {}): load the folder again.",
                                i.id,
                                m.id
                            ),
                        }
                    } else if let Some(why) = self.cuts.read().get(&i.id) {
                        State::Disabled {
                            reason: why.clone(),
                        }
                    } else if let Some(w) =
                        self.withdrawn_in(l, lang).filter(|w| w.action == "disable")
                    {
                        State::Disabled {
                            reason: tr_in!(
                                lang,
                                "Retiré par Escouade le {} : {}",
                                "Withdrawn by Escouade on {}: {}",
                                w.date,
                                w.reason
                            ),
                        }
                    } else if l.changed {
                        State::Disabled {
                            reason: tr_in!(
                                lang,
                                "Ses fichiers ont changé depuis son installation (empreinte {}) : installe-le à nouveau.",
                                "Its files changed since it was installed (fingerprint {}): install it again.",
                                i.fingerprint
                            ),
                        }
                    } else {
                        match load_refusal(m, &self.app_version, lang) {
                            Some(reason) => State::Disabled { reason },
                            None => State::Ready,
                        }
                    };
                    (Some(m.clone()), read.ignored.clone(), state)
                }
            },
        };
        PluginView {
            id: i.id.clone(),
            name: manifest
                .as_ref()
                .map(|m| m.name.get(lang).to_string())
                .unwrap_or_else(|| i.id.clone()),
            version: manifest
                .as_ref()
                .map(|m| m.version.clone())
                .unwrap_or_default(),
            description: manifest
                .as_ref()
                .and_then(|m| m.description.as_ref())
                .map(|d| d.get(lang).to_string())
                .unwrap_or_default(),
            origin: i.origin.clone(),
            fingerprint: i.fingerprint.clone(),
            folder: l.folder.display().to_string(),
            declarative: manifest.as_ref().is_some_and(Manifest::declarative),
            commands: manifest
                .as_ref()
                .map(|m| events::commands(m).into_iter().map(|c| c.run).collect())
                .unwrap_or_default(),
            commands_approved: manifest.as_ref().is_some_and(|m| {
                let f = events::commands_fingerprint(m);
                f.is_empty() || f == i.choices.commands_approved
            }),
            state,
            ignored,
            installed_at: i.installed_at.clone(),
            choices: i.choices.clone(),
            asks: manifest.as_ref().map(asks).unwrap_or_default(),
            secret_keys: manifest.as_ref().map(secret_keys).unwrap_or_default(),
            update: self.updates.read().get(&i.id).cloned(),
            verified: seal.is_some(),
            seal,
            withdrawn: self.withdrawn_in(l, lang),
            in_store: (!matches!(
                i.origin,
                Origin::Store { .. } | Origin::Dev { .. } | Origin::Workspace | Origin::Team { .. }
            ))
            .then(|| self.offers.read().get(&i.id).cloned())
            .flatten(),
            manifest,
        }
    }

    /// Whether a fact reaches the plugin `id` (PLG-5): by its choices (`active_in`) in the
    /// fact's project; a fact of no project (`app.started`) with the app's switch alone, and one
    /// kept private for want of its project (an agent gone) nowhere.
    pub fn reaches(&self, id: &str, project: Option<&str>, private: bool) -> bool {
        let Some(c) = self.choices(id) else {
            return false;
        };
        match project {
            None => c.enabled && !private,
            Some(p) => active_in(&c, p, private),
        }
    }

    /// The user agrees (`on`) to the commands the plugin `id` runs on facts, as they are now, or
    /// takes the agreement back: none runs then.
    pub fn approve_commands(&self, id: &str, on: bool) -> std::io::Result<bool> {
        let fingerprint = match self.get(id, Lang::En).and_then(|v| v.manifest) {
            Some(m) if on => events::commands_fingerprint(&m),
            Some(_) => String::new(),
            None => return Ok(false),
        };
        self.choose(id, |c| c.commands_approved = fingerprint)
    }

    /// The fingerprint of the commands of `id` the user agreed to.
    pub fn commands_approved(&self, id: &str) -> String {
        self.choices(id)
            .map(|c| c.commands_approved)
            .unwrap_or_default()
    }

    /// The manifest of the folder `dir`, when it holds for a plugin of `hand`.
    fn checked(dir: &Path, hand: manifest::Hand, lang: Lang) -> Result<Manifest, Refusal> {
        let text = std::fs::read_to_string(dir.join(manifest::FILE)).map_err(|_| {
            Refusal::other(tr_in!(
                lang,
                "Aucun {} dans {} : ce n'est pas le dossier d'un plugin.",
                "No {} in {}: this is not a plugin's folder.",
                manifest::FILE,
                dir.display()
            ))
        })?;
        manifest::read_in(&text, hand, dir)
            .manifest
            .map_err(|p| Refusal::invalid(lang, &p))
    }

    /// Installs the plugin of the local folder `src` at once (`inspect_folder`, then `install`).
    #[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
    pub fn install_folder(&self, src: &Path, lang: Lang) -> Result<PluginView, Refusal> {
        let p = self.inspect_folder(src, lang)?;
        self.install(&p.token, lang)
    }

    /// Installs the plugin of the git repository `url` at the tag `tag` at once.
    #[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
    pub async fn install_git(
        &self,
        url: &str,
        tag: &str,
        lang: Lang,
    ) -> Result<PluginView, Refusal> {
        let p = self.inspect_git(url, tag, lang).await?;
        self.install(&p.token, lang)
    }

    /// Loads the folder in development `dir` in place at once.
    #[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
    pub fn load_dev(&self, dir: &Path, lang: Lang) -> Result<PluginView, Refusal> {
        let p = self.inspect_dev(dir, lang)?;
        self.install(&p.token, lang)
    }

    /// As `load_dev`, of Escouade's own hand: what a test does of a plugin of `plugins/` it changed (its hosts, its
    /// program). The whole process takes the folders in development for the first hand from then on (one test a
    /// process, as nextest runs them); never in a build of the app (audit SEC-27).
    #[cfg(any(test, feature = "testing"))]
    pub fn load_dev_of_the_first_hand(
        &self,
        dir: &Path,
        lang: Lang,
    ) -> Result<PluginView, Refusal> {
        DEV_OF_THE_FIRST_HAND.store(true, Ordering::SeqCst);
        self.load_dev(dir, lang)
    }

    /// What installing the plugin of the local folder `src` would do, before anything is
    /// installed: its copy is set aside, pinned by the SHA-256 of its files, until `install` or
    /// `discard`.
    pub fn inspect_folder(&self, src: &Path, lang: Lang) -> Result<Preview, Refusal> {
        let m = Self::checked(src, manifest::Hand::Third, lang)?;
        let (dir, digest) = self.set_aside(src, &m, lang)?;
        // Issue #43: a Rust module is built by its author; what was set aside must hold it, as it is what will run.
        let copied = Origin::Folder {
            path: String::new(),
        };
        if wasm::Built::of_folder(&copied, &m).is_some_and(|b| b.module(&dir).is_none()) {
            remove_dir(&dir);
            return Err(Refusal::other(tr_in!(
                lang,
                "Ce dossier n'a pas de module construit : lance `escouade-plugin build`, ou charge-le depuis En développement › Charger un dossier… (Escouade y cherche {}/{}-{}.wasm, puis {})",
                "This folder has no built module: run `escouade-plugin build`, or load it from In development › Load a folder… (Escouade looks there for {}/{}-{}.wasm, then {})",
                wasm::PACKS,
                m.id,
                m.version,
                wasm::MODULE_FILE
            )));
        }
        let path = std::path::absolute(src)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| src.display().to_string());
        Ok(self.stage(
            Installed {
                id: m.id.clone(),
                origin: Origin::Folder { path },
                fingerprint: format!("sha256:{digest}"),
                digest,
                installed_at: String::new(),
                choices: Choices::default(),
            },
            Some(dir),
            m,
            None,
            lang,
        ))
    }

    /// What installing the plugin of the git repository `url` at the tag `tag` would do: cloned at
    /// that tag alone, set aside without its history, pinned by the tag's commit.
    pub async fn inspect_git(&self, url: &str, tag: &str, lang: Lang) -> Result<Preview, Refusal> {
        let (url, tag) = (url.trim(), tag.trim());
        if url.is_empty() || url.starts_with('-') {
            return Err(Refusal::other(tr_in!(
                lang,
                "Donne l'adresse du dépôt git du plugin.",
                "Give the address of the plugin's git repository."
            )));
        }
        if tag.is_empty() || tag.starts_with('-') {
            return Err(Refusal::other(tr_in!(
                lang,
                "Donne l'étiquette de la version à installer (v1.2.0) : un plugin est fixé à une version.",
                "Give the tag of the version to install (v1.2.0): a plugin is pinned to a version."
            )));
        }
        let root = self.data.plugins_dir();
        std::fs::create_dir_all(&root).map_err(|e| Refusal::other(e.to_string()))?;
        let clone = root.join(format!(".clone-{}", uuid::Uuid::new_v4().simple()));
        let clone_s = clone.display().to_string();
        let root_s = root.display().to_string();
        let cloned = crate::git::run(
            &root_s,
            &[
                "-c",
                "advice.detachedHead=false",
                "clone",
                "--quiet",
                "--depth",
                "1",
                "--branch",
                tag,
                "--",
                url,
                &clone_s,
            ],
        )
        .await;
        let result = async {
            cloned.map_err(|e| {
                Refusal::other(tr_in!(
                    lang,
                    "Le dépôt {url} n'a pas pu être cloné à l'étiquette {tag} : {e}",
                    "The repository {url} could not be cloned at the tag {tag}: {e}"
                ))
            })?;
            let commit = crate::git::text(&clone_s, &["rev-parse", "HEAD"])
                .await
                .map_err(|e| Refusal::other(e.to_string()))?;
            let m = Self::checked(&clone, manifest::Hand::Third, lang)?;
            let (dir, digest) = self.set_aside(&clone, &m, lang)?;
            Ok(self.stage(
                Installed {
                    id: m.id.clone(),
                    origin: Origin::Git {
                        url: url.to_string(),
                        tag: tag.to_string(),
                    },
                    fingerprint: format!("git:{}", commit.trim()),
                    digest,
                    installed_at: String::new(),
                    choices: Choices::default(),
                },
                Some(dir),
                m,
                None,
                lang,
            ))
        }
        .await;
        remove_dir(&clone);
        result
    }

    /// What loading the folder in development `dir` in place would do: nothing is copied. Of anyone's hand, as a
    /// folder copied is (audit SEC-27): the id `dev.escouade.*` is refused to it.
    pub fn inspect_dev(&self, dir: &Path, lang: Lang) -> Result<Preview, Refusal> {
        let hand = if dev_of_the_first_hand() {
            manifest::Hand::First
        } else {
            manifest::Hand::Third
        };
        let m = Self::checked(dir, hand, lang).map_err(|r| unbuilt_bundle(r, dir, lang))?;
        // Issue #43: a Rust module is built by its author, never when the folder is loaded.
        if m.run.as_ref().is_some_and(|r| r.wasm.is_some()) {
            let built = wasm::Built::of(&m.id, &m.version);
            if built.module(dir).is_none() {
                return Err(Refusal::other(wasm::no_module(lang, dir, &built.name)));
            }
        }
        let path = std::path::absolute(dir)
            .map(|p| p.display().to_string())
            .unwrap_or_else(|_| dir.display().to_string());
        Ok(self.stage(
            Installed {
                id: m.id.clone(),
                origin: Origin::Dev { path },
                fingerprint: String::new(),
                digest: String::new(),
                installed_at: String::new(),
                choices: Choices::default(),
            },
            None,
            m,
            None,
            lang,
        ))
    }

    /// Loads the folder in development `dir` whatever it has to run, as a folder loaded once its module was taken away
    /// would: what the runtime's tests of a missing module do.
    #[cfg(any(test, feature = "testing"))]
    pub fn load_dev_unbuilt(&self, dir: &Path, lang: Lang) -> Result<PluginView, Refusal> {
        let m = Self::checked(dir, manifest::Hand::Third, lang)?;
        let path = std::path::absolute(dir).unwrap().display().to_string();
        let p = self.stage(
            Installed {
                id: m.id.clone(),
                origin: Origin::Dev { path },
                fingerprint: String::new(),
                digest: String::new(),
                installed_at: String::new(),
                choices: Choices::default(),
            },
            None,
            m,
            None,
            lang,
        );
        self.install(&p.token, lang)
    }

    /// Keeps what an inspection read until `install` or `discard`, and says it.
    fn stage(
        &self,
        installed: Installed,
        dir: Option<PathBuf>,
        m: Manifest,
        store: Option<(Proof, Option<String>)>,
        lang: Lang,
    ) -> Preview {
        let verified = store.as_ref().is_some_and(|(p, _)| p.minisig.is_some());
        let (proof, unverified) = match store {
            Some((p, u)) => (Some(p), u),
            None => (None, None),
        };
        let token = uuid::Uuid::new_v4().simple().to_string();
        let wanted = asks(&m);
        let previous = self.get(&m.id, lang).map(|v| Previous {
            version: v.version.clone(),
            fingerprint: v.fingerprint.clone(),
            asks: v.asks.clone(),
        });
        let grown = previous
            .as_ref()
            .map(|p| grown(&wanted, &p.asks))
            .unwrap_or_default();
        let read_from = dir.clone().unwrap_or_else(|| self.folder_of(&installed));
        let module = wasm::Built::of_folder(&installed.origin, &m)
            .and_then(|b| b.module(&read_from))
            .and_then(|f| {
                f.strip_prefix(&read_from)
                    .ok()
                    .map(|r| r.to_string_lossy().replace('\\', "/"))
            });
        let preview = Preview {
            icon: m.icon.as_deref().and_then(|r| icon_data(&read_from, r)),
            token: token.clone(),
            id: m.id.clone(),
            name: m.name.get(lang).to_string(),
            version: m.version.clone(),
            description: m
                .description
                .as_ref()
                .map(|d| d.get(lang).to_string())
                .unwrap_or_default(),
            origin: installed.origin.clone(),
            fingerprint: installed.fingerprint.clone(),
            declarative: m.declarative(),
            refusal: load_refusal(&m, &self.app_version, lang),
            asks: wanted,
            previous,
            grown,
            manifest: m,
            verified,
            unverified,
            matches_store: None,
            module,
        };
        let mut staged = self.staged.lock();
        // What was set aside for this plugin and never answered goes: one inspection per plugin at a time is enough.
        // Those of other plugins stay, so that « Tout mettre à jour » reads every update before asking (ESC-436).
        let old: Vec<String> = staged
            .iter()
            .filter(|(_, s)| s.installed.id == preview.id)
            .map(|(t, _)| t.clone())
            .collect();
        for t in old {
            if let Some(d) = staged.remove(&t).and_then(|s| s.dir) {
                remove_dir(&d);
            }
        }
        staged.insert(
            token,
            Staged {
                installed,
                dir,
                proof,
            },
        );
        preview
    }

    /// Forgets what the inspection `token` set aside.
    pub fn discard(&self, token: &str) {
        if let Some(s) = self.staged.lock().remove(token) {
            if let Some(d) = s.dir {
                remove_dir(&d);
            }
        }
    }

    /// Installs what the inspection `token` set aside, in place of an installed plugin of the same
    /// id (an update): the user's choices of that one kept (a permission taken back stays so), or
    /// those an uninstall kept. A version of the seed is noted to be counted on the store (ESC-394, `send_seed_counts`).
    pub fn install(&self, token: &str, lang: Lang) -> Result<PluginView, Refusal> {
        let view = self.install_staged(token, lang)?;
        if self.seed.counts && matches!(view.origin, Origin::Store { seed: true, .. }) {
            self.note_seed(|n| n.note_count(&view.id, &view.version));
        }
        Ok(view)
    }

    fn install_staged(&self, token: &str, lang: Lang) -> Result<PluginView, Refusal> {
        let staged = self.staged.lock().remove(token).ok_or_else(|| {
            Refusal::other(tr_in!(
                lang,
                "Cette installation n'est plus d'actualité : choisis le plugin à nouveau.",
                "This install is no longer current: choose the plugin again."
            ))
        })?;
        let _w = self.writing.lock();
        let mut installed = staged.installed;
        installed.installed_at = now();
        let id = installed.id.clone();
        // A plugin's identity is its origin and its id (TS-14): a team's plugin never takes the place of one of the
        // same id from elsewhere, nor the other way round.
        let other = self
            .loaded
            .read()
            .iter()
            .find(|l| l.installed.id == id)
            .map(|l| l.installed.origin.team().map(str::to_owned))
            .filter(|was| *was != installed.origin.team().map(str::to_owned));
        if other.is_some() {
            if let Some(d) = staged.dir {
                remove_dir(&d);
            }
            return Err(Refusal::other(tr_in!(
                lang,
                "Un plugin {id} d'une autre origine est déjà installé : un plugin d'équipe ne prend jamais la place d'un autre du même id. Désinstalle-le d'abord.",
                "A plugin {id} of another origin is installed already: a team's plugin never takes the place of another of the same id. Uninstall it first."
            )));
        }
        let before = self
            .loaded
            .read()
            .iter()
            .find(|l| l.installed.id == id)
            .map(|l| l.installed.choices.clone());
        installed.choices = before.or_else(|| self.kept(&id)).unwrap_or_default();
        // Installed by a gesture: no longer an update made by itself (`auto_update` notes its own after it).
        installed.choices.auto_updated = None;
        let copy = self.data.plugins_dir().join(&id);
        match staged.dir {
            Some(dir) => {
                remove_dir_patiently(&copy);
                if let Err(e) = std::fs::rename(&dir, &copy) {
                    remove_dir(&dir);
                    return Err(Refusal::other(tr_in!(
                        lang,
                        "Le plugin n'a pas pu être copié dans {} : {e}",
                        "The plugin could not be copied to {}: {e}",
                        copy.display()
                    )));
                }
            }
            None => {
                // A copy of the same id goes: the folder takes its place (unless it is that copy).
                if let Origin::Dev { path } = &installed.origin {
                    if std::fs::canonicalize(&copy).ok() != std::fs::canonicalize(path).ok() {
                        remove_dir_patiently(&copy);
                    }
                }
            }
        }
        let proofs = self.proof_dir(&id);
        remove_dir(&proofs);
        if let Some(p) = &staged.proof {
            let kept = std::fs::create_dir_all(&proofs)
                .and_then(|_| crate::paths::write_atomic(&proofs.join("version.json"), &p.json))
                .and_then(|_| match &p.minisig {
                    Some(sig) => crate::paths::write_atomic(
                        &proofs.join("version.json.minisig"),
                        sig.as_bytes(),
                    ),
                    None => Ok(()),
                });
            if let Err(e) = kept {
                log::warn!(
                    "plugin {id}: its version.json is not kept, its seal will not show: {e}"
                );
            }
        }
        let _ = std::fs::remove_file(self.kept_file(&id));
        self.updates.write().remove(&id);
        self.seed_refused.write().remove(&id);
        self.note_seed(|n| n.removed.remove(&id).is_some());
        let dev = match &installed.origin {
            Origin::Dev { path } => Some(PathBuf::from(path)),
            _ => None,
        };
        let view = self.put(installed, lang)?;
        if let Some(path) = dev {
            self.watch(&id, &path);
        }
        Ok(view)
    }

    /// Sets aside a copy of the folder `src` of the plugin `m`: what is not the plugin and its links left out
    /// ([`Sift`], issue #43). Gives the copy and the SHA-256 of its files.
    fn set_aside(
        &self,
        src: &Path,
        m: &Manifest,
        lang: Lang,
    ) -> Result<(PathBuf, String), Refusal> {
        let root = self.data.plugins_dir();
        let fail = |e: std::io::Error| {
            Refusal::other(tr_in!(
                lang,
                "Le plugin n'a pas pu être copié dans {} : {e}",
                "The plugin could not be copied to {}: {e}",
                root.display()
            ))
        };
        std::fs::create_dir_all(&root).map_err(fail)?;
        let incoming = root.join(format!(".incoming-{}", uuid::Uuid::new_v4().simple()));
        let sift = Sift::of(src, m);
        match copy_tree(src, &incoming, "", &sift, false).and_then(|_| digest(&incoming)) {
            Ok(d) => Ok((incoming, d)),
            Err(e) => {
                remove_dir(&incoming);
                Err(fail(e))
            }
        }
    }

    /// Where an uninstall that keeps a plugin's data keeps its choices.
    fn kept_file(&self, id: &str) -> PathBuf {
        self.data
            .plugins_dir()
            .join(".kept")
            .join(format!("{id}.json"))
    }

    fn kept(&self, id: &str) -> Option<Choices> {
        std::fs::read(self.kept_file(id))
            .ok()
            .and_then(|b| serde_json::from_slice(&b).ok())
    }

    /// Changes the user's choices of the plugin `id` with `f`, the list saved; false when it is not
    /// installed.
    pub fn choose(&self, id: &str, f: impl FnOnce(&mut Choices)) -> std::io::Result<bool> {
        let _w = self.writing.lock();
        {
            let mut loaded = self.loaded.write();
            let Some(l) = loaded.iter_mut().find(|l| l.installed.id == id) else {
                return Ok(false);
            };
            f(&mut l.installed.choices);
        }
        self.save()?;
        Ok(true)
    }

    /// The choices of the plugin `id`, when it is installed.
    pub fn choices(&self, id: &str) -> Option<Choices> {
        self.loaded
            .read()
            .iter()
            .find(|l| l.installed.id == id)
            .map(|l| l.installed.choices.clone())
    }

    /// Uninstalls a plugin: its copy removed (a folder in development is left where it is), and
    /// its settings with it; `keep`: its choices kept for a later install of the same id. Its
    /// secrets are the caller's (`secret_keys`).
    pub fn remove(&self, id: &str, keep: bool) -> std::io::Result<bool> {
        let origin = self
            .loaded
            .read()
            .iter()
            .find(|l| l.installed.id == id)
            .map(|l| l.installed.origin.clone());
        if origin == Some(Origin::Workspace) {
            return Err(std::io::Error::other(format!(
                "{id} is a module of the workspace of this build of development: turn it off, it cannot be removed"
            )));
        }
        let _w = self.writing.lock();
        let gone = {
            let mut loaded = self.loaded.write();
            let at = loaded.iter().position(|l| l.installed.id == id);
            at.map(|at| loaded.remove(at))
        };
        let Some(gone) = gone else {
            return Ok(false);
        };
        self.watchers.lock().remove(id);
        self.updates.write().remove(id);
        // The seed does not put back what the user took away: it notes it, and the view proposes it.
        if self.seed.has(id) {
            let (version, name) = match gone.read.as_ref().map(|r| r.manifest.as_ref()) {
                Ok(Ok(m)) => (m.version.clone(), m.name.clone()),
                _ => (String::new(), manifest::Text::One(id.to_string())),
            };
            let name = store::Reason {
                fr: name.get(Lang::Fr).to_string(),
                en: name.get(Lang::En).to_string(),
            };
            self.note_seed(|n| {
                n.removed
                    .insert(id.to_string(), seed::Removed { version, name });
                true
            });
        }
        if !matches!(gone.installed.origin, Origin::Dev { .. }) {
            remove_dir_patiently(&gone.folder);
        }
        remove_dir(&self.proof_dir(id));
        let kept = self.kept_file(id);
        if keep {
            if let Some(dir) = kept.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let bytes = serde_json::to_vec_pretty(&gone.installed.choices)
                .map_err(std::io::Error::other)?;
            crate::paths::write_atomic(&kept, &bytes)?;
        } else {
            let _ = std::fs::remove_file(&kept);
        }
        self.save()?;
        Ok(true)
    }

    /// « Rechercher des mises à jour » (ESC-405): the store's catalogue and revocation list read again first (`http`, the
    /// client of Réglages › Avancé › Réseau; a reading under way or of less than `fresh` taken as it is), then
    /// `check_updates`. A store that does not answer stops nothing: the offers kept are looked at, and said with their date.
    pub async fn look_for_updates(
        &self,
        store: &store::Store,
        http: Result<reqwest::Client, String>,
        lang: Lang,
        fresh: std::time::Duration,
    ) -> StoreRead {
        match http {
            Ok(http) => {
                store.refresh_within(&http, lang, fresh).await;
            }
            Err(e) => store.unreachable(&e, lang),
        }
        self.apply_store(store.revocations(), store.offers());
        self.check_updates().await;
        let v = store.view();
        StoreRead {
            read_at: v.read_at,
            error: v.error,
        }
    }

    /// Looks for a newer version of each installed plugin: a later tag of its repository, a later
    /// version in the folder it was copied from. Offered (`PluginView::update`), never installed.
    pub async fn check_updates(&self) {
        let installed: Vec<(Installed, String)> = self
            .loaded
            .read()
            .iter()
            .filter_map(|l| {
                let m = l.read.as_ref().ok()?.manifest.as_ref().ok()?;
                Some((l.installed.clone(), m.version.clone()))
            })
            .collect();
        for (i, version) in installed {
            let found = match &i.origin {
                Origin::Git { url, .. } => newer_tag(url, &version).await,
                Origin::Folder { path } => {
                    std::fs::read_to_string(Path::new(path).join(manifest::FILE))
                        .ok()
                        .and_then(|t| manifest::read(&t, manifest::Hand::Third).manifest.ok())
                        .filter(|m| {
                            m.id == i.id
                                && manifest::version(&m.version) > manifest::version(&version)
                        })
                        .map(|m| Update {
                            version: m.version,
                            tag: None,
                            verified: None,
                            seed: false,
                        })
                }
                Origin::Dev { .. } | Origin::Workspace => None,
                Origin::Store { .. } => self.store_update(&i.id, &version),
                // A team's newer version is offered by the team's page (the core reads the team's store).
                Origin::Team { .. } => None,
            };
            let mut updates = self.updates.write();
            match found {
                Some(u) => updates.insert(i.id.clone(), u),
                None => updates.remove(&i.id),
            };
        }
    }

    /// Where the `version.json` and the signature of a plugin of the store are kept: beside its
    /// copy, out of the files its fingerprint covers.
    fn proof_dir(&self, id: &str) -> PathBuf {
        self.data.plugins_dir().join(".store").join(id)
    }

    /// The seal of a plugin of the store when it holds, here and now: its `version.json` kept is
    /// the one it was installed by, its signature holds with the app's keys (less those the list
    /// revokes) whose role covers this id, for this version, and the list does not take it off.
    /// Gives the key that made it.
    fn sealed(&self, l: &Loaded) -> Option<store_keys::SealKey> {
        let Origin::Store {
            version, sha256, ..
        } = &l.installed.origin
        else {
            return None;
        };
        let Some(Proof {
            json,
            minisig: Some(sig),
        }) = &l.proof
        else {
            return None;
        };
        if store::sha256(json) != *sha256 {
            return None;
        }
        let list = self.revocations.read();
        if list
            .as_ref()
            .is_some_and(|li| li.find(&l.installed.id, version, "unverify").is_some())
        {
            return None;
        }
        let keys = store::trusted_keys(list.as_ref());
        store_keys::seal_of(&keys, json, sig, &l.installed.id, version).ok()
    }

    /// The version a plugin runs, as the revocation list names it.
    fn running_version(l: &Loaded) -> Option<String> {
        match &l.installed.origin {
            Origin::Store { version, .. } => Some(version.clone()),
            Origin::Dev { .. } | Origin::Workspace => None,
            _ => l
                .read
                .as_ref()
                .ok()?
                .manifest
                .as_ref()
                .ok()
                .map(|m| m.version.clone()),
        }
    }

    /// What the revocation list says of the version a plugin runs (a folder in development is its
    /// author's: never withdrawn); `disable` first.
    fn withdrawn(&self, l: &Loaded) -> Option<Withdrawn> {
        self.withdrawn_in(l, Lang::En)
    }

    fn withdrawn_in(&self, l: &Loaded, lang: Lang) -> Option<Withdrawn> {
        let version = Self::running_version(l)?;
        // A plugin of a team's store: its team's list too, and that list only for it (TS-14).
        if let Some(team) = l.installed.origin.team() {
            let lists = self.team_revocations.read();
            if let Some(e) = lists.get(team).and_then(|list| {
                list.find(&l.installed.id, &version, "disable")
                    .or_else(|| list.find(&l.installed.id, &version, "unverify"))
            }) {
                return Some(Withdrawn {
                    action: e.action.clone(),
                    version,
                    reason: e.reason.get(lang).to_string(),
                    date: e.date.chars().take(10).collect(),
                });
            }
        }
        let list = self.revocations.read();
        let list = list.as_ref()?;
        let e = list
            .find(&l.installed.id, &version, "disable")
            .or_else(|| list.find(&l.installed.id, &version, "unverify"))?;
        Some(Withdrawn {
            action: e.action.clone(),
            version,
            reason: e.reason.get(lang).to_string(),
            date: e.date.chars().take(10).collect(),
        })
    }

    /// The plugins a team's circuit breaker takes out (TS-15), each with the line its sheet shows: disabled while it
    /// holds (`State::Disabled`), enabled again once it is lifted, the user's switch never written. The ids whose state
    /// changed are given back; those now cut are told to the hooks of `on_reload` (the runtime forgets them).
    pub fn set_cuts(&self, cuts: BTreeMap<String, String>) -> Vec<String> {
        let before = std::mem::replace(&mut *self.cuts.write(), cuts.clone());
        let mut changed: Vec<String> = Vec::new();
        for id in cuts.keys().filter(|id| !before.contains_key(*id)) {
            log::warn!("plugin {id}: taken out by a team's circuit breaker, stopped");
            for hook in self.reloaded.lock().iter() {
                hook(id);
            }
            changed.push(id.clone());
        }
        changed.extend(before.keys().filter(|id| !cuts.contains_key(*id)).cloned());
        changed
    }

    /// Whether a team's circuit breaker takes the plugin `id` out.
    pub fn is_cut(&self, id: &str) -> bool {
        self.cuts.read().contains_key(id)
    }

    /// Takes the store's revocation list and offers (at the start, then every 6 hours): a version
    /// the list withdraws is disabled, its process stopped by the hooks of `on_reload` (the runtime
    /// forgets it); the updates of the plugins of the store are looked for again.
    pub fn apply_store(
        &self,
        list: Option<store::RevocationList>,
        offers: HashMap<String, store::Offer>,
    ) {
        let disabled = |me: &Self| -> Vec<String> {
            me.loaded
                .read()
                .iter()
                .filter(|l| me.withdrawn(l).is_some_and(|w| w.action == "disable"))
                .map(|l| l.installed.id.clone())
                .collect()
        };
        let before = disabled(self);
        *self.revocations.write() = list;
        *self.offers.write() = offers;
        let after = disabled(self);
        for id in after.iter().filter(|id| !before.contains(id)) {
            log::warn!("plugin {id}: withdrawn by Escouade's revocation list, stopped");
            for hook in self.reloaded.lock().iter() {
                hook(id);
            }
        }
        let mut updates = self.updates.write();
        for l in self.loaded.read().iter() {
            let Origin::Store { version, .. } = &l.installed.origin else {
                continue;
            };
            match self.store_update(&l.installed.id, version) {
                Some(u) => updates.insert(l.installed.id.clone(), u),
                None => updates.remove(&l.installed.id),
            };
        }
    }

    /// The newer version to offer a plugin of the store at `version`: the store's, or the seed's of a new app when that one
    /// is the newest (nor withdrawn by the list). Offered, never installed by itself; never an older one.
    fn store_update(&self, id: &str, version: &str) -> Option<Update> {
        let mine = manifest::version(version);
        let store = self
            .offers
            .read()
            .get(id)
            .filter(|o| manifest::version(&o.version) > mine)
            .map(|o| Update {
                version: o.version.clone(),
                tag: None,
                verified: Some(o.verified),
                seed: false,
            });
        let list = self.revocations.read();
        let seed = self
            .seed
            .entry(id)
            .filter(|e| manifest::version(&e.version) > mine)
            .filter(|e| {
                !list.as_ref().is_some_and(|l| {
                    l.find(id, &e.version, "disable").is_some()
                        || l.find(id, &e.version, "unverify").is_some()
                })
            })
            .map(|e| Update {
                version: e.version.clone(),
                tag: None,
                verified: Some(true),
                seed: true,
            });
        match (store, seed) {
            (Some(s), Some(e)) => Some(
                if manifest::version(&e.version) > manifest::version(&s.version) {
                    e
                } else {
                    s
                },
            ),
            (s, e) => s.or(e),
        }
    }

    /// What the app keeps of the seed.
    fn seed_notes_file(&self) -> PathBuf {
        self.data.plugins_dir().join(".seed.json")
    }

    fn seed_notes(&self) -> seed::Notes {
        crate::paths::read_kept(&self.seed_notes_file())
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default()
    }

    /// Changes what the app keeps of the seed with `f`, saved when it says it changed something. Not saved, the seed would
    /// put back a plugin the user took away: it is said in the log, and the list of installed plugins is not touched.
    fn note_seed(&self, f: impl FnOnce(&mut seed::Notes) -> bool) {
        let _l = self.seed_notes_lock.lock();
        let mut notes = self.seed_notes();
        if !f(&mut notes) {
            return;
        }
        let saved = serde_json::to_vec_pretty(&notes)
            .map_err(std::io::Error::other)
            .and_then(|bytes| {
                std::fs::create_dir_all(self.data.plugins_dir())?;
                crate::paths::write_atomic(&self.seed_notes_file(), &bytes)
            });
        if let Err(e) = saved {
            log::warn!("what the app keeps of its seed is not saved: {e}");
        }
    }

    /// The seed at the start of the app (its first start, or after an update): installs what it holds, is not installed and
    /// the user's configuration uses (`wants`, the sort of `sort`, ESC-373), with no network and by the store's own path,
    /// but what the user uninstalled. A plugin Escouade 2.1 gave has its choices kept (`index`): it installs with them
    /// otherwise taken away, its choices kept as « Garder ses réglages » keeps them, proposed by the view. Replaces nothing
    /// that runs from the store: a newer version of the seed is offered (`store_update`). Runs once the revocation lists
    /// are in (`apply_store`), before any plugin starts. Nothing is precompiled here: a module is at its first activation.
    pub fn sync_seed(&self, lang: Lang, wants: &dyn Fn(&str) -> bool) {
        let notes = self.seed_notes();
        // A harness a plugin of another hand describes is served by the generic ACP plugin.
        let described = self.describes_harnesses();
        for e in &self.seed.entries {
            let here = self
                .loaded
                .read()
                .iter()
                .find(|l| l.installed.id == e.id)
                .map(|l| l.installed.origin.clone());
            let used = wants(&e.id) || (described && e.id == builtin::ACP);
            match here {
                None if used && !notes.removed.contains_key(&e.id) => {}
                _ => continue,
            }
            let asked = std::time::Instant::now();
            match self.install_seed(e, lang) {
                Ok(v) => log::info!(
                    "plugin {} v{}: installed from the seed in {} ms",
                    v.id,
                    v.version,
                    asked.elapsed().as_millis()
                ),
                Err(r) => {
                    log::warn!("plugin {}: the seed's v{} refused: {r}", e.id, e.version);
                    self.seed_refused.write().insert(e.id.clone(), r.message);
                }
            }
        }
        self.note_seed_installs();
        let mut updates = self.updates.write();
        for l in self.loaded.read().iter() {
            if let Origin::Store { version, .. } = &l.installed.origin {
                if let Some(u) = self.store_update(&l.installed.id, version) {
                    updates.insert(l.installed.id.clone(), u);
                }
            }
        }
    }

    /// Whether a plugin installed, other than a harness of the core's, describes a harness over ACP
    /// (`contributes.harnesses[].acp`), which `dev.escouade.acp` serves: not one its own module serves (Grok Build,
    /// `builtin::serves_its_harnesses`).
    fn describes_harnesses(&self) -> bool {
        self.loaded.read().iter().any(|l| {
            !builtin::HARNESSES.contains(&l.installed.id.as_str())
                && !builtin::serves_its_harnesses(&l.installed.id)
                && l.read
                    .as_ref()
                    .ok()
                    .and_then(|r| r.manifest.as_ref().ok())
                    .and_then(|m| m.contributes.get("harnesses"))
                    .and_then(Value::as_array)
                    .is_some_and(|h| h.iter().any(|h| h.get("acp").is_some()))
        })
    }

    /// The plugin `id` of the seed installed now, with no network, for a gesture that needs it (an account of its
    /// harness, a source, a code host, a voice service, an `.isola.toml`): the gesture is the user's consent, even for a
    /// plugin they uninstalled. Its view when it was installed now; none when it is installed already or the seed does
    /// not hold it.
    pub fn need(&self, id: &str, lang: Lang) -> Result<Option<PluginView>, Refusal> {
        if self.loaded.read().iter().any(|l| l.installed.id == id) {
            return Ok(None);
        }
        let Some(e) = self.seed.entry(id).cloned() else {
            return Ok(None);
        };
        match self.install_seed(&e, lang) {
            Ok(v) => {
                log::info!(
                    "plugin {} v{}: installed from the seed for a gesture",
                    v.id,
                    v.version
                );
                Ok(Some(v))
            }
            Err(r) => {
                log::warn!("plugin {id}: the seed's v{} refused: {r}", e.version);
                self.seed_refused
                    .write()
                    .insert(id.to_string(), r.message.clone());
                Err(r)
            }
        }
    }

    fn install_seed(&self, e: &seed::Entry, lang: Lang) -> Result<PluginView, Refusal> {
        let list = self.revocations.read().clone();
        let f = self
            .seed
            .take(e, list.as_ref(), lang)
            .map_err(Refusal::other)?;
        let p = self.inspect_store(f, lang)?;
        if let Some(reason) = p.refusal {
            self.discard(&p.token);
            return Err(Refusal::other(reason));
        }
        self.install(&p.token, lang)
    }

    /// The installs of the seed made before the store counted them (ESC-394), noted to be counted once: those of the
    /// betas of 2.2, installed before the seed counted anything, and any of the seed's version still installed and never
    /// counted. Only an origin `store` marked `seed`: not a plugin the app gives, not a folder in development, not an
    /// update from the store (counted as an update when installed), and never in a build of development.
    fn note_seed_installs(&self) {
        if !self.seed.counts {
            return;
        }
        let installed: Vec<(String, String)> = self
            .loaded
            .read()
            .iter()
            .filter_map(|l| match &l.installed.origin {
                Origin::Store {
                    version,
                    seed: true,
                    ..
                } => Some((l.installed.id.clone(), version.clone())),
                _ => None,
            })
            .collect();
        if installed.is_empty() {
            return;
        }
        self.note_seed(|n| {
            installed
                .iter()
                .fold(false, |changed, (id, v)| n.note_count(id, v) || changed)
        });
    }

    /// The installs of the seed not counted yet on the store (ESC-394).
    pub fn seed_counts_pending(&self) -> Vec<seed::Count> {
        self.seed_notes().pending.into_iter().collect()
    }

    /// Sends the store the installs of the seed not counted yet, as `plugin_install` counts one (docs/STORE.md §5.4):
    /// with the user's consent to the statistics (`consent`, `settings.telemetry`) and nothing else than the id, the
    /// version and `install`. Without an answer yet they wait; on a refusal they are forgotten. A count the store does not
    /// take now (offline, an error of its own) stays to be sent at the next call: the start, the store read again every 6
    /// hours, a gesture that installs from the seed, a yes to the statistics. One sending at a time, one try per count.
    pub async fn send_seed_counts(
        &self,
        store: &store::Store,
        http: &reqwest::Client,
        consent: Option<bool>,
    ) {
        let _one = self.counting.lock().await;
        let pending = self.seed_counts_pending();
        if pending.is_empty() {
            return;
        }
        match consent {
            None => return,
            Some(false) => {
                self.note_seed(|n| {
                    let gone = std::mem::take(&mut n.pending);
                    n.counted.extend(gone);
                    true
                });
                return;
            }
            Some(true) => {}
        }
        for c in pending {
            if store.count(http, &c.id, &c.version, false).await {
                log::info!(
                    "plugin {} v{}: its install from the seed counted",
                    c.id,
                    c.version
                );
                self.note_seed(|n| {
                    n.pending.remove(&c);
                    n.counted.insert(c);
                    true
                });
            } else {
                // Offline or the store in trouble: the others would fare no better now.
                break;
            }
        }
    }

    /// What installing the seed's version of `id` would do, on the user's click: the install window of an update, or of a
    /// plugin they uninstalled. Refused when a version as recent is installed, or when the list withdraws it.
    pub fn inspect_seed(&self, id: &str, lang: Lang) -> Result<Preview, Refusal> {
        let e = self.seed.entry(id).ok_or_else(|| {
            Refusal::other(tr_in!(
                lang,
                "{id} n'est pas dans l'amorce de cette version d'Escouade.",
                "{id} is not in this version of Escouade's seed."
            ))
        })?;
        let installed = self
            .get(id, lang)
            .filter(|v| !matches!(v.origin, Origin::Workspace));
        if installed.is_some_and(|v| manifest::version(&v.version) >= manifest::version(&e.version))
        {
            return Err(Refusal::other(tr_in!(
                lang,
                "La version installée de {id} est au moins aussi récente que celle de l'amorce (v{}) : on ne redescend pas de version.",
                "The installed version of {id} is at least as recent as the seed's (v{}): a plugin never goes back a version.",
                e.version
            )));
        }
        let list = self.revocations.read().clone();
        if list
            .as_ref()
            .is_some_and(|l| l.find(id, &e.version, "disable").is_some())
        {
            return Err(Refusal::other(tr_in!(
                lang,
                "Cette version a été retirée par Escouade : elle ne s'installe pas.",
                "This version was withdrawn by Escouade: it does not install."
            )));
        }
        let f = self
            .seed
            .take(e, list.as_ref(), lang)
            .map_err(Refusal::other)?;
        self.inspect_store(f, lang)
    }

    /// What the seed holds that is not installed, as the view proposes it: what the user uninstalled, and what it refused.
    pub fn seed_offers(&self, lang: Lang) -> Vec<seed::Offer> {
        let notes = self.seed_notes();
        let refused = self.seed_refused.read();
        let loaded = self.loaded.read();
        self.seed
            .entries
            .iter()
            .filter(|e| !loaded.iter().any(|l| l.installed.id == e.id))
            .map(|e| {
                let removed = notes.removed.get(&e.id);
                seed::Offer {
                    id: e.id.clone(),
                    name: removed.map_or_else(
                        || {
                            builtin::name(&e.id, lang)
                                .or_else(|| sort::name_on_request(&e.id, lang).map(str::to_string))
                                .unwrap_or_else(|| e.id.clone())
                        },
                        |r| r.name.get(lang).to_string(),
                    ),
                    version: e.version.clone(),
                    removed: removed.map(|r| r.version.clone()),
                    refused: refused.get(&e.id).cloned(),
                }
            })
            .collect()
    }

    /// Whether the plugin `id` is installed.
    pub fn is_installed(&self, id: &str) -> bool {
        self.loaded.read().iter().any(|l| l.installed.id == id)
    }

    /// Whether the app's seed holds the plugin `id`: it installs from it with no network.
    pub fn in_seed(&self, id: &str) -> bool {
        self.seed.has(id)
    }

    /// Whether the user took the plugin `id` of the seed away: what is missing is said so, and proposed.
    pub fn uninstalled(&self, id: &str) -> bool {
        self.seed.has(id) && !self.loaded.read().iter().any(|l| l.installed.id == id)
    }

    /// What installing a version downloaded and checked from the store would do (`Store::fetch`):
    /// its files written in a folder set aside, its module in the cache,
    /// pinned by the SHA-256 of its `version.json`.
    pub fn inspect_store(&self, f: store::Fetched, lang: Lang) -> Result<Preview, Refusal> {
        self.inspect_fetched(f, None, lang)
    }

    /// An installed plugin of another origin whose id is in the namespace `prefix` of the team `team`: the team's
    /// store is then refused here whole (TS-14).
    pub fn team_conflict(&self, prefix: &str, team: &str) -> Option<String> {
        self.loaded
            .read()
            .iter()
            .find(|l| {
                team::within(&l.installed.id, prefix) && l.installed.origin.team() != Some(team)
            })
            .map(|l| l.installed.id.clone())
    }

    /// What installing a version of a team's store would do (TS-14): its statement checked again here (the team's
    /// key, the namespace, never `dev.escouade.*`, the archive and the module it names), the namespace free of any
    /// plugin of another origin, then as a version of the store: its files set aside, its module in the cache.
    pub fn inspect_team(&self, f: team::TeamFetched, lang: Lang) -> Result<Preview, Refusal> {
        let refused = |why: String| {
            Refusal::other(tr_in!(
                lang,
                "Ce plugin de l'équipe {} est refusé : {why}",
                "This plugin of the team {} is refused: {why}",
                f.name
            ))
        };
        let s = team::checked(&f).map_err(refused)?;
        if let Some(id) = self.team_conflict(&f.prefix, &f.team) {
            return Err(refused(tr_in!(
                lang,
                "{id}, dans l'espace {}.*, est installé d'une autre origine",
                "{id}, in the namespace {}.*, is installed from another origin",
                f.prefix
            )));
        }
        let files = store::read_archive(&f.archive)
            .map_err(|e| refused(format!("the archive does not read: {e}")))?;
        let sha256 = store::sha256(&f.statement);
        let origin = Origin::Team {
            team: f.team.clone(),
            name: f.name.clone(),
            version: s.version.clone(),
            sha256: sha256.clone(),
        };
        self.inspect_fetched(
            store::Fetched {
                id: s.id,
                version: s.version,
                sha256,
                repository: String::new(),
                path: String::new(),
                tag: s.tag,
                commit: String::new(),
                version_json: f.statement,
                minisig: None,
                unverified: None,
                files,
                module: f.module,
                seed: false,
                unsigned: false,
            },
            Some(origin),
            lang,
        )
    }

    /// Takes the revocation list of the team `team` (TS-14): a version of its plugins it withdraws is disabled, its
    /// process stopped by the hooks of `on_reload`, as the store's list does. It applies to that team's plugins alone.
    pub fn apply_team(&self, team: &str, list: Option<store::RevocationList>) {
        let disabled = |me: &Self| -> Vec<String> {
            me.loaded
                .read()
                .iter()
                .filter(|l| l.installed.origin.team() == Some(team))
                .filter(|l| me.withdrawn(l).is_some_and(|w| w.action == "disable"))
                .map(|l| l.installed.id.clone())
                .collect()
        };
        let before = disabled(self);
        {
            let mut lists = self.team_revocations.write();
            match list {
                Some(l) => lists.insert(team.to_owned(), l),
                None => lists.remove(team),
            };
        }
        let after = disabled(self);
        for id in after.iter().filter(|id| !before.contains(id)) {
            log::warn!("plugin {id}: withdrawn by its team's revocation list, stopped");
            for hook in self.reloaded.lock().iter() {
                hook(id);
            }
        }
    }

    fn inspect_fetched(
        &self,
        f: store::Fetched,
        team_origin: Option<Origin>,
        lang: Lang,
    ) -> Result<Preview, Refusal> {
        let root = self.data.plugins_dir();
        let fail = |e: std::io::Error| {
            Refusal::other(tr_in!(
                lang,
                "Le plugin n'a pas pu être écrit dans {} : {e}",
                "The plugin could not be written to {}: {e}",
                root.display()
            ))
        };
        std::fs::create_dir_all(&root).map_err(fail)?;
        let incoming = root.join(format!(".incoming-{}", uuid::Uuid::new_v4().simple()));
        let written = (|| -> Result<Manifest, Refusal> {
            std::fs::create_dir_all(&incoming).map_err(fail)?;
            for (rel, bytes) in &f.files {
                let to = inside(&incoming, rel).ok_or_else(|| {
                    Refusal::other(format!("{rel}: a path out of the plugin's folder"))
                })?;
                if let Some(dir) = to.parent() {
                    std::fs::create_dir_all(dir).map_err(fail)?;
                }
                std::fs::write(&to, bytes).map_err(fail)?;
            }
            // A plugin of Escouade's own hand (`dev.escouade.*`, ESC-314) comes from the store
            // signed alone: the store takes it from the app's repository only, then signs it.
            // A module of the seed that is not signed is a build of development's (`Seed::unsigned`).
            let signed = f.minisig.is_some() || f.unsigned;
            if builtin::first_hand(&f.id) && !signed {
                return Err(Refusal::other(tr_in!(
                    lang,
                    "{} v{} est un plugin d'Escouade (`dev.escouade.*`) que le store n'a pas encore signé : il ne s'installe que signé.",
                    "{} v{} is a plugin of Escouade's own (`dev.escouade.*`) the store has not signed yet: it installs signed only.",
                    f.id,
                    f.version
                )));
            }
            // Signed and of the id of Escouade's own: a version of anyone's the store verified is read as anyone's.
            let hand = if signed && builtin::first_hand(&f.id) {
                manifest::Hand::First
            } else {
                manifest::Hand::Third
            };
            let m = Self::checked(&incoming, hand, lang)?;
            if m.id != f.id || m.version != f.version {
                return Err(Refusal::other(tr_in!(
                    lang,
                    "Le manifeste de l'archive est celui de {}@{}, pas de {}@{} : rien n'est installé.",
                    "The archive's manifest is {}@{}'s, not {}@{}'s: nothing is installed.",
                    m.id,
                    m.version,
                    f.id,
                    f.version
                )));
            }
            // A run.js plugin: the module the store compiled, checked by `fetch` against
            // version.json, goes to the cache, where the install precompiles it (ESC-323).
            if let (Some(bytes), Some(js)) =
                (&f.module, m.run.as_ref().and_then(|r| r.js.as_deref()))
            {
                let bundle = std::fs::read_to_string(incoming.join(manifest::icon_path(js)))
                    .map_err(fail)?;
                wasm::Modules::new(&self.data, &self.app_version)
                    .adopt(&bundle, bytes)
                    .map_err(|e| {
                        Refusal::other(tr_in!(
                            lang,
                            "Le module WASM du store n'a pas pu être pris : {e}",
                            "The store's WASM module could not be taken in: {e}"
                        ))
                    })?;
            }
            // A run.wasm plugin: the store's module, checked the same way, is what it runs, in place of anything in
            // the archive (ESC-331); it stays in the folder, under its digest, and the install precompiles it.
            if m.run.as_ref().is_some_and(|r| r.wasm.is_some()) {
                let Some(bytes) = &f.module else {
                    return Err(Refusal::other(tr_in!(
                        lang,
                        "Cette version n'a pas de module WASM compilé par le store : rien n'est installé.",
                        "This version has no WASM module compiled by the store: nothing is installed."
                    )));
                };
                wasm::reactor(bytes).map_err(|e| {
                    Refusal::other(tr_in!(
                        lang,
                        "Le module WASM du store n'a pas pu être pris : {e}",
                        "The store's WASM module could not be taken in: {e}"
                    ))
                })?;
                std::fs::write(incoming.join(wasm::MODULE_FILE), bytes).map_err(fail)?;
            }
            Ok(m)
        })();
        let m = match written {
            Ok(m) => m,
            Err(e) => {
                remove_dir(&incoming);
                return Err(e);
            }
        };
        let digest = match digest(&incoming) {
            Ok(d) => d,
            Err(e) => {
                remove_dir(&incoming);
                return Err(fail(e));
            }
        };
        let verified = f.minisig.is_some();
        let fingerprint = match &team_origin {
            Some(_) => format!("team:{}", f.sha256),
            None => format!("store:{}", f.sha256),
        };
        Ok(self.stage(
            Installed {
                id: m.id.clone(),
                origin: team_origin.unwrap_or_else(|| Origin::Store {
                    version: f.version.clone(),
                    sha256: f.sha256.clone(),
                    verified,
                    repository: f.repository.clone(),
                    path: f.path.clone(),
                    tag: f.tag.clone(),
                    commit: f.commit.clone(),
                    seed: f.seed,
                }),
                fingerprint,
                digest,
                installed_at: String::new(),
                choices: Choices::default(),
            },
            Some(incoming),
            m,
            Some((
                Proof {
                    json: f.version_json,
                    minisig: f.minisig,
                },
                f.unverified,
            )),
            lang,
        ))
    }

    /// The id of what the inspection `token` set aside, and where it comes from: what the policies of a managed device
    /// check before an install (`plugins.allowedOrigins`, TS-12).
    pub fn staged_origin(&self, token: &str) -> Option<(String, Origin)> {
        let staged = self.staged.lock();
        let installed = &staged.get(token)?.installed;
        Some((installed.id.clone(), installed.origin.clone()))
    }

    /// The id of what the inspection `token` set aside, and whether a plugin of that id is
    /// installed (an update).
    pub fn staged(&self, token: &str) -> Option<(String, bool)> {
        let id = self.staged.lock().get(token)?.installed.id.clone();
        let update = self.loaded.read().iter().any(|l| l.installed.id == id);
        Some((id, update))
    }

    /// « N'installer que des versions vérifiées » for a folder or a git repository (audit SEC-01, ESC-589): what the
    /// inspection `preview` set aside is kept only when `store` is the store's version of the same id and the same
    /// version, its seal holding, and its files are the same as those set aside (the same fingerprint, `digest`). Else
    /// what was set aside goes, and the refusal says why and the gesture that installs it anyway. A folder in
    /// development is another gesture, never held here.
    pub fn hold_to_store(
        &self,
        mut preview: Preview,
        store: Result<store::Fetched, String>,
        lang: Lang,
    ) -> Result<Preview, Refusal> {
        let (name, version) = (preview.name.clone(), preview.version.clone());
        let held = (|| -> Result<String, String> {
            let f = store?;
            if f.id != preview.id || f.version != preview.version || f.minisig.is_none() {
                return Err(tr_in!(
                    lang,
                    "le store n'a pas de version vérifiée {} v{}",
                    "the store has no verified version {} v{}",
                    preview.id,
                    preview.version
                ));
            }
            let dir = self
                .staged
                .lock()
                .get(&preview.token)
                .and_then(|s| s.dir.clone())
                .ok_or_else(|| "nothing set aside".to_string())?;
            let here = digest(&dir).map_err(|e| e.to_string())?;
            if here != digest_of_files(&f.files) {
                return Err(tr_in!(
                    lang,
                    "ses fichiers ne sont pas ceux de la version v{} vérifiée du store",
                    "its files are not those of the verified version v{} of the store",
                    f.version
                ));
            }
            Ok(f.version)
        })();
        match held {
            Ok(v) => {
                preview.matches_store = Some(v);
                Ok(preview)
            }
            Err(why) => {
                self.discard(&preview.token);
                Err(Refusal::other(tr_in!(
                    lang,
                    "{name} v{version} n'est pas installé : {why}. « N'installer que des versions vérifiées » est allumé (Plugins › Installés) ; coupe-le pour installer ce plugin quand même depuis un dossier ou un dépôt git.",
                    "{name} v{version} is not installed: {why}. “Install verified versions only” is on (Plugins › Installed); turn it off to install this plugin from a folder or a git repository anyway."
                )))
            }
        }
    }

    /// Puts `installed` in the list in place of its id's, read from its folder, the list saved.
    fn put(&self, installed: Installed, lang: Lang) -> Result<PluginView, Refusal> {
        let id = installed.id.clone();
        self.watchers.lock().remove(&id);
        let l = self.read(installed);
        {
            let mut loaded = self.loaded.write();
            loaded.retain(|o| o.installed.id != id);
            loaded.push(l);
        }
        self.save().map_err(|e| Refusal::other(e.to_string()))?;
        Ok(self.get(&id, lang).expect("just put"))
    }

    /// Watches the folder in development of the plugin `id`.
    fn watch(&self, id: &str, dir: &Path) {
        let tx = self.changes_tx();
        let pid = id.to_string();
        let handler = move |res: notify::Result<notify::Event>| {
            // Reading the folder again opens its files: under Linux, that would read it again (ESC-290).
            if res.is_ok_and(|ev| !crate::git::is_read(&ev)) {
                let _ = tx.send(pid.clone());
            }
        };
        match notify::recommended_watcher(handler) {
            Ok(mut w) => match w.watch(dir, RecursiveMode::Recursive) {
                Ok(()) => {
                    self.watchers.lock().insert(id.to_string(), w);
                }
                Err(e) => log::warn!("cannot watch the plugin folder {}: {e}", dir.display()),
            },
            Err(e) => log::warn!("plugin watcher error: {e}"),
        }
    }

    /// Where the watchers tell what changed: a thread that reads again, once quiet, the folders in
    /// development that changed.
    fn changes_tx(&self) -> mpsc::Sender<String> {
        let mut changes = self.changes.lock();
        if let Some(tx) = changes.as_ref() {
            return tx.clone();
        }
        let (tx, rx) = mpsc::channel::<String>();
        let me = self.me.clone();
        std::thread::Builder::new()
            .name("plugins-dev".into())
            .spawn(move || {
                while let Ok(first) = rx.recv() {
                    let mut ids = vec![first];
                    while let Ok(id) = rx.recv_timeout(SETTLE) {
                        if !ids.contains(&id) {
                            ids.push(id);
                        }
                    }
                    let Some(me) = me.upgrade() else { return };
                    me.reload(&ids);
                }
            })
            .ok();
        *changes = Some(tx.clone());
        tx
    }

    /// Reads again the folders in development of `ids`.
    pub fn reload(&self, ids: &[String]) {
        let mut read = Vec::new();
        {
            let _w = self.writing.lock();
            let mut loaded = self.loaded.write();
            for l in loaded.iter_mut() {
                if !ids.contains(&l.installed.id)
                    || !matches!(l.installed.origin, Origin::Dev { .. })
                {
                    continue;
                }
                // Its files as they were last read: nothing to read again, its process goes on.
                if let Some(seen) = &mut l.seen {
                    let Ok(now) = stamp(&l.folder) else {
                        continue;
                    };
                    if now == seen.stamp {
                        continue;
                    }
                    if digest(&l.folder).is_ok_and(|d| d == seen.digest) {
                        seen.stamp = now;
                        continue;
                    }
                }
                *l = self.read(l.installed.clone());
                read.push(l.installed.id.clone());
            }
        }
        for id in &read {
            for hook in self.reloaded.lock().iter() {
                hook(id);
            }
        }
        self.revision.fetch_add(1, Ordering::AcqRel);
    }

    /// Calls `f` with the id of each folder in development read again.
    pub fn on_reload(&self, f: impl Fn(&str) + Send + Sync + 'static) {
        self.reloaded.lock().push(Box::new(f));
    }

    /// How many times the folders in development were read again.
    #[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
    pub fn revision(&self) -> u64 {
        self.revision.load(Ordering::Acquire)
    }
}

/// The latest tag of the repository `url` whose version is past `version`.
async fn newer_tag(url: &str, version: &str) -> Option<Update> {
    if url.starts_with('-') {
        return None;
    }
    let cwd = std::env::temp_dir().display().to_string();
    let out = crate::git::text(&cwd, &["ls-remote", "--tags", "--refs", "--", url])
        .await
        .ok()?;
    let mine = manifest::version(version);
    out.lines()
        .filter_map(|l| {
            l.split_once("refs/tags/")
                .map(|(_, t)| t.trim().to_string())
        })
        .filter_map(|t| {
            let v = manifest::Version::find(&t)?;
            (v > mine).then_some((v, t))
        })
        .max_by(|a, b| a.0.cmp(&b.0))
        .map(|(v, t)| Update {
            version: v.to_string(),
            tag: Some(t),
            verified: None,
            seed: false,
        })
}

/// The icon `rel` of the plugin's folder `folder` as a `data:image/png` address, when it holds:
/// read in the folder and never out of it, its header checked again.
fn icon_data(folder: &Path, rel: &str) -> Option<String> {
    use base64::Engine as _;
    let bytes = manifest::icon_file(folder, rel)?;
    if !manifest::icon_problems(&bytes).is_empty() {
        return None;
    }
    let b64 = base64::engine::general_purpose::STANDARD.encode(bytes);
    Some(format!("data:image/png;base64,{b64}"))
}

fn now() -> String {
    chrono::Utc::now().to_rfc3339()
}

/// `rel` (a path of an archive, `/` between folders) joined to `root`, when it stays inside.
fn inside(root: &Path, rel: &str) -> Option<PathBuf> {
    let rel = rel.trim_start_matches("./");
    let mut out = root.to_path_buf();
    for part in rel.split('/') {
        if part.is_empty() || part == "." || part == ".." || part.contains(['\\', ':', '\0']) {
            return None;
        }
        out.push(part);
    }
    (out != root).then_some(out)
}

/// Removes a folder, read-only files included; what cannot be removed stays.
fn remove_dir(dir: &Path) {
    if dir.exists() {
        if let Err(e) = std::fs::remove_dir_all(dir) {
            log::warn!("cannot remove {}: {e}", dir.display());
        }
    }
}

/// Removes a folder its plugin's process may still hold for a moment after it was stopped (Windows
/// keeps the files and the working folder of a process until it is gone): tried again for 3 s.
fn remove_dir_patiently(dir: &Path) {
    for _ in 0..30 {
        if !dir.exists() || std::fs::remove_dir_all(dir).is_ok() {
            return;
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    remove_dir(dir);
}

/// Whether a file of a plugin's folder is left out of its copy and its fingerprint: its git
/// history.
fn left_out(name: &std::ffi::OsStr) -> bool {
    name == ".git"
}

/// The folders that are never the plugin, wherever they are in its folder (issue #43): its git history, Rust's
/// compilation, npm's packages.
const NOT_THE_PLUGIN: &[&str] = &[".git", "target", "node_modules"];

/// What the copy of a plugin's folder keeps (issue #43, ESC-652): neither [`NOT_THE_PLUGIN`], nor what Git ignores when
/// the folder is in a repository, nor of `packs/` (what `escouade-plugin build` writes) anything but the module of the
/// manifest's version; but what the manifest names (its icon, its bundle, its program…) and its module, wherever they
/// are (`.git` aside). What is left out is not in the copy, which is all that runs and all the fingerprint covers.
struct Sift {
    /// What Git ignores there, by path in the folder (`/` between folders, no `/` at the end).
    ignored: std::collections::HashSet<String>,
    /// The files of the folder kept wherever they are.
    named: std::collections::HashSet<String>,
}

impl Sift {
    fn of(src: &Path, m: &Manifest) -> Self {
        let mut named: std::collections::HashSet<String> = [
            manifest::FILE.to_string(),
            wasm::MODULE_FILE.to_string(),
            format!(
                "{}/{}",
                wasm::PACKS,
                wasm::Built::of(&m.id, &m.version).name
            ),
        ]
        .into();
        // Every string of the manifest that names a file of the folder: `icon`, `run.js`, `run.command`, its args…
        let read = std::fs::read(src.join(manifest::FILE)).ok();
        if let Some(v) = read.and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok()) {
            let mut texts = Vec::new();
            strings(&v, &mut texts);
            for t in texts {
                let rel = manifest::icon_path(t);
                let inside = !rel.is_empty()
                    && !rel.starts_with('/')
                    && !rel.contains(':')
                    && !rel.split('/').any(|c| c == ".." || c.is_empty());
                if inside && src.join(&rel).is_file() {
                    named.insert(rel);
                }
            }
        }
        Self {
            ignored: ignored_by_git(src),
            named,
        }
    }

    /// Whether the entry `rel` of the folder (its `name`) is left out, what it holds with it.
    fn leaves_out(&self, rel: &str, name: &str) -> bool {
        NOT_THE_PLUGIN.contains(&name) || rel == wasm::PACKS || self.ignored.contains(rel)
    }

    /// Whether the folder `rel`, left out, holds a file kept wherever it is.
    fn holds_named(&self, rel: &str) -> bool {
        let at = format!("{rel}/");
        self.named.iter().any(|n| n.starts_with(&at))
    }
}

/// The strings of a JSON value, wherever they are.
fn strings<'a>(v: &'a serde_json::Value, out: &mut Vec<&'a str>) {
    match v {
        serde_json::Value::String(s) => out.push(s),
        serde_json::Value::Array(a) => a.iter().for_each(|v| strings(v, out)),
        serde_json::Value::Object(o) => o.values().for_each(|v| strings(v, out)),
        _ => {}
    }
}

/// What Git ignores in the folder `dir` (`git ls-files --others --ignored --exclude-standard --directory`), by path in
/// it; nothing when it is in no repository, or git is not there. The folder is a third party's: its config may not run
/// anything here (`core.fsmonitor` off). The command runs on a thread of its own, whoever calls it.
fn ignored_by_git(dir: &Path) -> std::collections::HashSet<String> {
    let cwd = dir.display().to_string();
    let listed = std::thread::scope(|s| {
        s.spawn(|| {
            let rt = tokio::runtime::Builder::new_current_thread()
                .enable_all()
                .build()
                .ok()?;
            rt.block_on(crate::git::run(
                &cwd,
                &[
                    "-c",
                    "core.fsmonitor=false",
                    "ls-files",
                    "-z",
                    "--others",
                    "--ignored",
                    "--exclude-standard",
                    "--directory",
                ],
            ))
            .ok()
        })
        .join()
        .ok()
        .flatten()
    });
    let Some(out) = listed else {
        return Default::default();
    };
    let ignored: std::collections::HashSet<String> = out
        .split(|b| *b == 0)
        .map(|p| String::from_utf8_lossy(p).trim_end_matches('/').to_string())
        .filter(|p| !p.is_empty())
        .collect();
    // The folder itself ignored (it is in a folder its repository ignores): those rules say nothing of its own files.
    if ignored.contains(".") || ignored.iter().any(|p| p.starts_with("../")) {
        return Default::default();
    }
    ignored
}

/// Copies the folder `src` (at `at` in the plugin's folder) to `to` (made), sifted by `sift`, its links left out
/// (never followed); `named_only`: in a folder left out, the files kept wherever they are alone.
fn copy_tree(
    src: &Path,
    to: &Path,
    at: &str,
    sift: &Sift,
    named_only: bool,
) -> std::io::Result<()> {
    std::fs::create_dir_all(to)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if left_out(&name) {
            continue;
        }
        let rel = format!("{at}{}", name.to_string_lossy());
        let kind = entry.file_type()?;
        let out = named_only || sift.leaves_out(&rel, &name.to_string_lossy());
        let dest = to.join(&name);
        if kind.is_dir() {
            if !out {
                copy_tree(&entry.path(), &dest, &format!("{rel}/"), sift, false)?;
            } else if sift.holds_named(&rel) {
                copy_tree(&entry.path(), &dest, &format!("{rel}/"), sift, true)?;
            }
        } else if kind.is_file() && (!out || sift.named.contains(&rel)) {
            std::fs::copy(entry.path(), &dest)?;
        }
    }
    Ok(())
}

/// The files of a folder, by their path in it (`/` between folders), sorted; its history and its
/// links left out.
fn files_of(dir: &Path, at: &str, out: &mut Vec<(String, PathBuf)>) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let name = entry.file_name();
        if left_out(&name) {
            continue;
        }
        let rel = format!("{at}{}", name.to_string_lossy());
        let kind = entry.file_type()?;
        if kind.is_dir() {
            files_of(&entry.path(), &format!("{rel}/"), out)?;
        } else if kind.is_file() {
            out.push((rel, entry.path()));
        }
    }
    Ok(())
}

/// A stamp of a folder's files, without reading them: their paths, sizes and times of change.
fn stamp(dir: &Path) -> std::io::Result<String> {
    let mut files = Vec::new();
    files_of(dir, "", &mut files)?;
    files.sort();
    let mut h = Sha256::new();
    for (rel, path) in files {
        let meta = std::fs::metadata(path)?;
        let changed = meta
            .modified()
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_nanos());
        h.update(rel.as_bytes());
        h.update([0]);
        h.update(meta.len().to_le_bytes());
        h.update(changed.to_le_bytes());
    }
    Ok(h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>())
}

/// The SHA-256 of a folder's files: their paths and their contents, in the order of their paths.
/// `digest` of files read elsewhere (an archive of the store), by their path in the plugin: the same fingerprint as the
/// folder that holds them (`.git` left out as `files_of` leaves it).
pub fn digest_of_files(files: &[(String, Vec<u8>)]) -> String {
    let mut files: Vec<&(String, Vec<u8>)> = files
        .iter()
        .filter(|(rel, _)| !rel.split('/').any(|c| c == ".git"))
        .collect();
    files.sort_by(|a, b| a.0.cmp(&b.0));
    let mut h = Sha256::new();
    for (rel, bytes) in files {
        h.update(rel.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(bytes);
    }
    h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}

pub fn digest(dir: &Path) -> std::io::Result<String> {
    let mut files = Vec::new();
    files_of(dir, "", &mut files)?;
    files.sort();
    let mut h = Sha256::new();
    for (rel, path) in files {
        let bytes = std::fs::read(path)?;
        h.update(rel.as_bytes());
        h.update([0]);
        h.update((bytes.len() as u64).to_le_bytes());
        h.update(&bytes);
    }
    Ok(h.finalize()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>())
}
