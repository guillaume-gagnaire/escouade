//! Grok Build (GB-4, docs/GROK-BUILD.md §3.3, §3.4, §3.6): what the core keeps of the harness `grok` its plugin
//! `dev.escouade.grok` describes and serves (`plugins::harness::ProcessEngine::described`). The conversation of its agents
//! is its plugin's; here are its accounts and its terminal view, which only a plugin of Escouade's own hand gets from the
//! core:
//!
//! - **An account is a folder** (`GROK_HOME`: « Home for config, auth, sessions, skills, plugins, and logs »), its
//!   sessions with it. Its Principal is the machine's (`~/.grok`, or the app's `GROK_HOME`).
//! - **It signs in** by `grok login` in that folder (the browser), or `grok login --device-auth` on a server (a code to
//!   type elsewhere); signed out by `grok logout`. Whether it is signed in is the file its sign-in keeps there
//!   (`auth.json` [à vérifier, GB-7]), looked for and never read.
//! - **Or it goes by its key** (`XAI_API_KEY`, `xai-…`, in the keychain), chosen when it is added (as Gemini CLI's,
//!   `KeyUse::Chosen`): missing or malformed, said in the app's language.
//! - **Its models**: what ACP tells at the start of a session (`configOptions`), else `grok models` by its plugin
//!   (`account/read` of `models`).
//! - **Its usage** (GB-9): its plan's usage limit, by `grok usage --json` (its plugin's `account/read` of `quota`): the
//!   share used and its reset, a gauge of the month (`QuotaKind::Credits`) in the place of the link to grok.com; an
//!   account signed in nowhere is not asked. What its agents' context holds is what ACP tells (its plugin, `context`).

pub(crate) mod terminal;

use crate::accounts::{account_key, config_dir, is_principal, key_hint, own_dir, Store};
use crate::model::{Account, Settings};
use anyhow::Result;
use std::path::{Path, PathBuf};

/// Its harness's id, as its manifest declares it (a plugin of the first hand keeps it bare).
pub(crate) const ID: &str = "grok";

/// The variable of an account's folder.
pub(crate) const HOME_VAR: &str = "GROK_HOME";

/// The variable of an account's key.
pub(crate) const KEY_VAR: &str = "XAI_API_KEY";

/// How an xAI key starts.
pub(crate) const KEY_PREFIX: &str = "xai-";

/// Where an xAI key is made.
pub(crate) const KEY_PAGE: &str = "console.x.ai";

/// The arguments of « Se connecter… » on a computer (the browser), and on a server (a code to type elsewhere).
pub(crate) const LOGIN: &[&str] = &["login"];
pub(crate) const DEVICE_LOGIN: &[&str] = &["login", "--device-auth"];

/// The arguments that sign an account out.
pub(crate) const LOGOUT: &[&str] = &["logout"];

/// Whether `account` goes by its key: chosen when it was added (`KeyUse::Chosen`), never the machine's. Said here, not by
/// `accounts::by_key`, which asks the registry of harnesses its plugin fills.
pub(crate) fn by_key(account: &Account) -> bool {
    account.api_key && !is_principal(account)
}

/// The file its sign-in keeps in an account's folder: looked for, never read [à vérifier, GB-7].
pub(crate) const SIGN_IN_FILE: &str = "auth.json";

/// Its accounts' folders: `GROK_HOME`, `~/.grok` for its Principal.
pub(crate) const STORE: Store = Store {
    home: ".grok",
    var: HOME_VAR,
    files: &[],
    dirs: &[],
    login: LOGIN,
    xdg: None,
};

/// The sign-in its account's folder `dir` keeps (`grok login`), looked for, never read.
pub(crate) fn sign_in_file(dir: &Path) -> PathBuf {
    dir.join(SIGN_IN_FILE)
}

/// Whether a reading of the quota of the account of folder `dir`, its processes given `env`, may be asked of `grok usage`:
/// its key given, or its sign-in kept there (looked for, never read); the app's key for the machine's.
pub(crate) fn signed_in_for_quota(dir: &Path, env: &[(String, String)]) -> bool {
    let key = env
        .iter()
        .find(|(k, _)| k == KEY_VAR)
        .map(|(_, v)| v.as_str());
    let app_key = || !cfg!(test) && std::env::var_os(KEY_VAR).is_some_and(|v| !v.is_empty());
    match key {
        Some(k) if !k.is_empty() => true,
        // The key of the app's emptied for this account: its sign-in alone.
        Some(_) => sign_in_file(dir).is_file(),
        None => sign_in_file(dir).is_file() || app_key(),
    }
}

/// What the processes of `account` get besides its folder (`launch_env`): its key for one that goes by it; for the
/// others, the key of the app's emptied (`inherited`), so that their own sign-in is the one they go by. The machine's
/// account keeps what the machine has.
pub(crate) fn account_env(
    account: &Account,
    inherited: &dyn Fn(&str) -> bool,
) -> Vec<(String, String)> {
    if is_principal(account) {
        return Vec::new();
    }
    match account_key(account).filter(|_| by_key(account)) {
        Some(key) => vec![(KEY_VAR.to_string(), key)],
        None if inherited(KEY_VAR) => vec![(KEY_VAR.to_string(), String::new())],
        None => Vec::new(),
    }
}

/// Refused: its account `name`, which goes by its key, has none.
pub(crate) fn key_missing(name: &str) -> String {
    key_missing_in(crate::i18n::ui(), name)
}

/// `key_missing` in `lang`.
pub(crate) fn key_missing_in(lang: crate::i18n::Lang, name: &str) -> String {
    tr_in!(
        lang,
        "Le compte Grok Build « {name} » n’a pas de clé d’API xAI : donne-la dans Réglages › Comptes et harness, « Changer la clé… » (une clé « {prefix}… » de {page}).",
        "The Grok Build account “{name}” has no xAI API key: give it in Settings › Accounts and harnesses, “Change the key…” (an “{prefix}…” key from {page}).",
        prefix = KEY_PREFIX,
        page = KEY_PAGE
    )
}

/// Refused: a key given that is no xAI key.
pub(crate) fn key_malformed() -> String {
    key_malformed_in(crate::i18n::ui())
}

/// `key_malformed` in `lang`.
pub(crate) fn key_malformed_in(lang: crate::i18n::Lang) -> String {
    tr_in!(
        lang,
        "Ce n’est pas une clé d’API xAI : elle commence par « {prefix} ». Copie-la entière depuis {page}, API Keys.",
        "That isn’t an xAI API key: it starts with “{prefix}”. Copy it whole from {page}, API Keys.",
        prefix = KEY_PREFIX,
        page = KEY_PAGE
    )
}

/// Whether `key` (trimmed) has the form of an xAI key: `xai-`, then something.
pub(crate) fn key_fits(key: &str) -> bool {
    key.strip_prefix(KEY_PREFIX)
        .is_some_and(|rest| !rest.is_empty())
}

/// Its account signed in in its folder (`grok login`): without it, its agent would ask its sign-in where nobody sees it.
/// None for the machine's, and for one that goes by its key.
pub(crate) fn sign_in_ready(account: &Account) -> Option<Result<()>> {
    if is_principal(account) || by_key(account) {
        return None;
    }
    let signed = own_dir(account).is_some_and(|d| sign_in_file(Path::new(d)).is_file());
    if signed {
        return Some(Ok(()));
    }
    Some(Err(anyhow::anyhow!(tr!(
        "Le compte Grok Build « {name} » n’est pas connecté : connecte-le dans Réglages › Comptes et harness, « Se connecter… ».",
        "The Grok Build account “{name}” isn’t signed in: sign it in in Settings › Accounts and harnesses, “Sign in…”.",
        name = account.name
    ))))
}

/// Whether `account` is signed in: its key, shown by its end, for one that goes by it; else its folder's sign-in, looked
/// for and never read (the machine's too, or the key of the app's).
pub(crate) fn account_status(
    account: &Account,
    settings: &Settings,
) -> crate::accounts::AccountStatus {
    let dir = config_dir(account, settings);
    let (connected, email, stamp) = if by_key(account) {
        let key = account_key(account);
        (key.is_some(), key.as_deref().map(key_hint), None)
    } else {
        let stamp = std::fs::metadata(sign_in_file(&dir))
            .and_then(|m| m.modified())
            .ok()
            .map(|t| format!("{t:?}"));
        let app_key = is_principal(account)
            && !cfg!(test)
            && std::env::var_os(KEY_VAR).is_some_and(|v| !v.is_empty());
        (stamp.is_some() || app_key, None, stamp)
    };
    crate::accounts::AccountStatus {
        connected,
        email,
        stamp,
        dir: dir.to_string_lossy().into_owned(),
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
