//! The accounts' secrets (API keys and tokens) in the system's keychain: Windows' Credential
//! Manager, macOS' Keychain, the desktop's Secret Service under Linux when there is one (SEC-10).
//! `integrations.json` keeps the rest of the accounts, and the secrets the keychain refuses stay
//! there, readable by their owner only.

use super::{source, Account, Accounts, VIA_GH};
use crate::model::Service;
use crate::paths::{self, DataDir};
use crate::plugins::accounts;
use anyhow::{bail, Context, Result};
use serde::{Deserialize, Serialize};
use std::sync::Arc;

// The store of the secrets the host of the plugins reads too, in `escouade-plugins`; the keychain's is here.
pub use escouade_plugins::secrets::{Chunked, SecretStore};

/// The keychain's service of the app's entries, its identifier; a sandboxed run's (end-to-end
/// tests, demos) are apart, so that its accounts never take the place of the user's.
pub fn keychain_service(sandboxed: bool) -> String {
    if sandboxed {
        format!("{}.sandbox", paths::IDENTIFIER)
    } else {
        paths::IDENTIFIER.to_string()
    }
}

/// The keychain's entry of an integration: "jira", "trello", "github".
pub fn entry(service: Service) -> String {
    service.label().to_lowercase()
}

/// What of an account is secret, as its entry holds it (JSON): Trello's key and token, the
/// token of the others. Never `Debug`: it would print them.
#[derive(Serialize, Deserialize, Default)]
#[serde(default)]
struct Secrets {
    key: String,
    token: String,
}

impl Secrets {
    fn of(a: &Account) -> Self {
        Self {
            key: a.key.clone(),
            token: a.token.clone(),
        }
    }

    fn is_empty(&self) -> bool {
        self.key.is_empty() && self.token.is_empty()
    }
}

/// The system's keychain: Windows' Credential Manager, macOS' Keychain (the user's), the desktop's Secret Service under
/// Linux (its default collection, the login keyring), an entry per integration under `service`.
/// Built in tests too, for the trial on the real keychain (`the_real_keychain_keeps_a_long_secret_in_pieces`, ignored by
/// default), which never touches the app's entries.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[cfg_attr(feature = "testing", allow(dead_code))]
struct Keychain {
    service: String,
    /// A sandboxed run's, on Windows: its entries under names of its own, taken back at its end (ESC-584).
    #[cfg_attr(not(windows), allow(dead_code))]
    run: Option<super::sandbox_keychain::Run>,
}

#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[cfg_attr(feature = "testing", allow(dead_code))]
impl Keychain {
    /// The entry `name`, in the platform's own store: never the in-memory one `keyring` falls
    /// back to without it, which would lose the secrets at the next start.
    fn entry(&self, name: &str) -> keyring::Result<keyring::Entry> {
        #[cfg(windows)]
        let credential = match &self.run {
            Some(run) => keyring::windows::WinCredential {
                username: name.to_string(),
                target_name: run.target(&self.service, name),
                target_alias: String::new(),
                comment: run.comment(),
            },
            None => keyring::windows::WinCredential::new_with_target(None, &self.service, name)?,
        };
        #[cfg(target_os = "macos")]
        let credential = keyring::macos::MacCredential::new_with_target(None, &self.service, name)?;
        #[cfg(target_os = "linux")]
        let credential =
            keyring::secret_service::SsCredential::new_with_target(None, &self.service, name)?;
        Ok(keyring::Entry::new_with_credential(Box::new(credential)))
    }
}

/// How long the start waits for the desktop's Secret Service to answer (Linux): a session bus with no service on it may
/// try to start one, and D-Bus' own wait is 25 seconds.
#[cfg(target_os = "linux")]
#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
const SECRET_SERVICE_WAIT: std::time::Duration = std::time::Duration::from_secs(3);

/// Whether the desktop's Secret Service answers (Linux): an entry that is not there read within `SECRET_SERVICE_WAIT`.
/// No session bus (WSL, a server, a CI runner), no service on it, or a locked keyring that is not opened: none, and the
/// secrets stay where they are without one (`Absent`), as the window says.
#[cfg(target_os = "linux")]
#[cfg_attr(any(test, feature = "testing"), allow(dead_code))]
fn secret_service_answers(service: &str) -> bool {
    let service = service.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let keychain = Keychain { service, run: None };
        let _ = tx.send(keychain.get("escouade-probe").is_ok());
    });
    let answered = rx.recv_timeout(SECRET_SERVICE_WAIT).unwrap_or(false);
    if !answered {
        log::info!("no Secret Service on this desktop: the secrets stay in their files");
    }
    answered
}

/// An access of the keychain: under Windows, while no other process of the app's makes one (the Credential Manager loses
/// a write made while another process writes, ESC-833).
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
#[cfg_attr(feature = "testing", allow(dead_code))]
fn in_turn<T>(f: impl FnOnce() -> T) -> T {
    #[cfg(windows)]
    return super::sandbox_keychain::one_at_a_time(f);
    #[cfg(not(windows))]
    f()
}

// Its errors say what failed (the platform's code, the attribute too long), never the secret.
#[cfg(any(windows, target_os = "macos", target_os = "linux"))]
impl SecretStore for Keychain {
    fn get(&self, name: &str) -> Result<Option<String>> {
        let entry = self.entry(name)?;
        match in_turn(|| entry.get_password()) {
            Ok(secret) => Ok(Some(secret)),
            Err(keyring::Error::NoEntry) => Ok(None),
            Err(e) => Err(e.into()),
        }
    }

    fn set(&self, name: &str, secret: &str) -> Result<()> {
        let entry = self.entry(name)?;
        Ok(in_turn(|| entry.set_password(secret))?)
    }

    fn delete(&self, name: &str) -> Result<()> {
        let entry = self.entry(name)?;
        match in_turn(|| entry.delete_credential()) {
            Ok(()) | Err(keyring::Error::NoEntry) => Ok(()),
            Err(e) => Err(e.into()),
        }
    }
}

/// The keychain of a sandboxed run on the data folder `dir` (the tests of the real keychain, ESC-584): its entries under
/// names of their own, which `sandbox_keychain::clean` takes back.
#[cfg(all(test, windows))]
pub(crate) fn sandbox_store_of(dir: &std::path::Path) -> impl SecretStore {
    Keychain {
        service: keychain_service(true),
        run: Some(super::sandbox_keychain::Run::of(dir)),
    }
}

/// No keychain (Linux without a Secret Service, WSL): nothing is kept there (`NoKeychain`, which the window says), the
/// accounts' secrets stay in their file, a plugin's go to `kept`'s file once the user chose it (ESC-499).
#[cfg(not(any(test, feature = "testing")))]
struct Absent;

#[cfg(not(any(test, feature = "testing")))]
impl SecretStore for Absent {
    fn get(&self, _name: &str) -> Result<Option<String>> {
        Ok(None)
    }

    fn set(&self, _name: &str, _secret: &str) -> Result<()> {
        Err(escouade_plugins::secrets::NoKeychain.into())
    }

    fn delete(&self, _name: &str) -> Result<()> {
        Ok(())
    }

    fn present(&self) -> bool {
        false
    }
}

/// A sandboxed run (end-to-end tests, demos) told `ESCOUADE_TEST_KEYCHAIN=absent` plays a system without a keychain, on
/// every system: never the user's own run, whose keychain is the system's, nor a published app (SEC-13: a build of
/// development alone reads it).
#[cfg(not(any(test, feature = "testing")))]
fn sandbox_without_keychain() -> bool {
    cfg!(debug_assertions)
        && paths::sandbox_dir().is_some()
        && std::env::var("ESCOUADE_TEST_KEYCHAIN").is_ok_and(|v| v == "absent")
}

/// The store of the accounts of `data`: the system's keychain (the same for every folder, a
/// sandboxed run's service apart), its long secrets in pieces (`Chunked`, ESC-527). Every secret of the app goes
/// through it: a plugin's, an account's, a voice service's, the MCP token.
#[cfg(all(not(any(test, feature = "testing")), any(windows, target_os = "macos")))]
pub fn store_for(_data: &DataDir) -> Arc<dyn SecretStore> {
    if sandbox_without_keychain() {
        return Arc::new(Chunked::new(Arc::new(Absent)));
    }
    let sandbox = paths::sandbox_dir();
    Arc::new(Chunked::new(Arc::new(Keychain {
        service: keychain_service(sandbox.is_some()),
        run: sandbox.map(|d| super::sandbox_keychain::Run::of(&d)),
    })))
}

/// Linux: the desktop's Secret Service when it answers at the start (`secret_service_answers`), a sandboxed run's
/// service apart; none otherwise, as before (SEC-10).
#[cfg(all(not(any(test, feature = "testing")), target_os = "linux"))]
pub fn store_for(_data: &DataDir) -> Arc<dyn SecretStore> {
    let service = keychain_service(paths::sandbox_dir().is_some());
    if sandbox_without_keychain() || !secret_service_answers(&service) {
        return Arc::new(Chunked::new(Arc::new(Absent)));
    }
    Arc::new(Chunked::new(Arc::new(Keychain { service, run: None })))
}

#[cfg(all(
    not(any(test, feature = "testing")),
    not(any(windows, target_os = "macos", target_os = "linux"))
))]
pub fn store_for(_data: &DataDir) -> Arc<dyn SecretStore> {
    let _ = sandbox_without_keychain();
    Arc::new(Chunked::new(Arc::new(Absent)))
}

/// The secrets in memory (tests), in `escouade-plugins` (feature `testing`).
#[cfg(any(test, feature = "testing"))]
pub use escouade_plugins::secrets::MemoryStore;

/// The memory store of the data folder `data` (tests): one per folder, so that a core loaded again
/// on the same folder finds what the one before kept, as it would in the keychain.
#[cfg(any(test, feature = "testing"))]
pub fn memory_of(data: &DataDir) -> Arc<MemoryStore> {
    static STORES: std::sync::Mutex<
        std::collections::BTreeMap<std::path::PathBuf, Arc<MemoryStore>>,
    > = std::sync::Mutex::new(std::collections::BTreeMap::new());
    STORES
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .entry(data.integrations_file())
        .or_default()
        .clone()
}

/// The store of the accounts of `data`: its memory store, its long secrets in pieces as the keychain's.
#[cfg(any(test, feature = "testing"))]
pub fn store_for(data: &DataDir) -> Arc<dyn SecretStore> {
    Arc::new(Chunked::new(memory_of(data)))
}

/// Where the account's secrets go: into the store, read back to check, else they stay in the file
/// (`Account::in_file`). An account without any (GitHub through `gh`) leaves no entry: the one a
/// former account of the service left goes; false when it stays (to forget at the next start,
/// `Accounts::to_forget`).
pub fn place(store: &dyn SecretStore, service: Service, a: &mut Account) -> bool {
    place_of(store, service, "", a)
}

/// `place`, for the account `id` of `service` (`Accounts::account`).
pub fn place_of(store: &dyn SecretStore, service: Service, id: &str, a: &mut Account) -> bool {
    let secrets = Secrets::of(a);
    a.in_file = false;
    if secrets.is_empty() {
        return forget_account(store, service, id, "");
    }
    if let Err(e) = keep(store, service, id, a, &secrets) {
        log::warn!(
            "{}: secrets left in integrations.json, the system keychain refused them: {e:#}",
            service.label()
        );
        a.in_file = true;
    }
    true
}

/// Puts `secrets` under the account's plugin's name (`plugins::accounts`), and under the
/// service's former entry when Escouade's own hand serves it (a version from before reads it),
/// then reads them back: Ok once the store gives them as they were given.
fn keep(
    store: &dyn SecretStore,
    service: Service,
    id: &str,
    a: &Account,
    secrets: &Secrets,
) -> Result<()> {
    let text = serde_json::to_string(secrets)?;
    keep_secret(
        store,
        &accounts::source_vault_name_of(service, id, a),
        &text,
    )?;
    // The former entry is the first account's only: a version from before knows no other.
    if super::is_first(service, id) && accounts::is_first_hand(&a.plugin) {
        keep_secret(store, &entry(service), &text)?;
    }
    Ok(())
}

/// The account's secrets under the service's former entry only (`plugins::accounts::revert`).
#[cfg_attr(not(any(test, feature = "testing")), allow(dead_code))]
pub fn keep_legacy(store: &dyn SecretStore, service: Service, a: &Account) -> Result<()> {
    let text = serde_json::to_string(&Secrets::of(a))?;
    keep_secret(store, &entry(service), &text)
}

/// The service's secrets leave the store (its account goes, or has none now), under every name
/// they may have: the former one, the name of Escouade's own hand, and `plugin`'s (the plugin
/// that served the account, when known); false when they could not (logged).
pub fn forget(store: &dyn SecretStore, service: Service) -> bool {
    forget_of(store, service, "")
}

/// `forget`, for an account `plugin` served (empty: Escouade's own hand).
pub fn forget_of(store: &dyn SecretStore, service: Service, plugin: &str) -> bool {
    let own = Account::default();
    let other = Account {
        plugin: plugin.to_string(),
        ..Account::default()
    };
    let names = [
        entry(service),
        accounts::source_vault_name(service, &own),
        accounts::source_vault_name(service, &other),
    ];
    if let Err(e) = names.iter().try_for_each(|n| store.delete(n)) {
        log::warn!(
            "{}: the system keychain did not forget its secrets: {e:#}",
            service.label()
        );
        return false;
    }
    true
}

/// The keychain's names of the secrets of the account `id` of `service` after its first
/// (Escouade's own hand's, and `plugin`'s).
pub fn names_of_more(service: Service, id: &str, plugin: &str) -> Vec<String> {
    let other = Account {
        plugin: plugin.to_string(),
        ..Account::default()
    };
    let mut names = vec![
        accounts::source_vault_name_of(service, id, &Account::default()),
        accounts::source_vault_name_of(service, id, &other),
    ];
    names.dedup();
    names
}

/// `forget_of`, for the account `id` of `service`: the first one's under all its names, another
/// one's under its own.
pub fn forget_account(store: &dyn SecretStore, service: Service, id: &str, plugin: &str) -> bool {
    if super::is_first(service, id) {
        return forget_of(store, service, plugin);
    }
    forget_names(store, &names_of_more(service, id, plugin))
}

/// The entries `names` leave the store; false when they could not (logged).
pub fn forget_names(store: &dyn SecretStore, names: &[String]) -> bool {
    if let Err(e) = names.iter().try_for_each(|n| store.delete(n)) {
        log::warn!("the system keychain did not forget an account's secrets: {e:#}");
        return false;
    }
    true
}

/// What an account's entry holds. Served by Escouade's own hand: under its former name while it
/// is kept (`former`; a version from before may have changed it since), copied under the plugin's
/// name (`name`) when that one holds something else (the migration of INT-6, and its way back
/// after a version from before). Served by another plugin: under that plugin's name alone.
pub fn read_entry(
    store: &dyn SecretStore,
    former: Option<&str>,
    name: &str,
    what: &str,
) -> Result<Option<String>> {
    let Some(former) = former else {
        return store.get(name);
    };
    let found = store.get(former)?.filter(|s| !s.is_empty());
    if let Some(s) = &found {
        if store.get(name).ok().flatten().as_deref() != Some(s.as_str()) {
            if let Err(e) = keep_secret(store, name, s) {
                log::warn!("{what}: the system keychain did not take its new name: {e:#}");
            }
        }
    }
    Ok(found)
}

/// A development build on the user's own data folder (not sandboxed) leaves the file a copy of
/// the secrets the keychain holds: the installed Escouade, maybe older, still reads them there (a
/// development build never moves the user's data). Never in tests (throwaway folders).
pub fn file_keeps_copy() -> bool {
    !cfg!(any(test, feature = "testing"))
        && cfg!(debug_assertions)
        && paths::sandbox_dir().is_none()
}

/// A GitHub account that uses the CLI's token: it has none of its own.
pub fn through_gh(service: Service, a: &Account) -> bool {
    service == Service::GITHUB && a.label.ends_with(VIA_GH)
}

/// The account's secrets, from the store. Missing (out of reach, refused, the entry gone or
/// unreadable), the account says so (`Account::unread`): a call without them would be refused,
/// or for GitHub go out with the CLI's token, as whoever it is logged in as.
fn fill(store: &dyn SecretStore, service: Service, id: &str, a: &mut Account) {
    let former = (super::is_first(service, id) && accounts::is_first_hand(&a.plugin))
        .then(|| entry(service));
    let name = accounts::source_vault_name_of(service, id, a);
    match read_entry(store, former.as_deref(), &name, service.label()) {
        Ok(Some(text)) => match serde_json::from_str::<Secrets>(&text) {
            Ok(s) => {
                a.key = s.key;
                a.token = s.token;
                return;
            }
            Err(_) => log::warn!(
                "{}: its entry in the system keychain is unreadable",
                service.label()
            ),
        },
        Ok(None) => log::warn!("{}: no secrets in the system keychain", service.label()),
        Err(e) => log::warn!(
            "{}: the system keychain did not give its secrets: {e:#}",
            service.label()
        ),
    }
    a.unread = true;
}

/// The accounts of `data` (none when the file is missing or unreadable: logged, set aside),
/// with their secrets. Those the file holds (left by a version before 1.6, or refused by the
/// keychain last time) move into the store, and leave the file once the store gives them back,
/// unless it keeps a copy (`file_copy`, `file_keeps_copy`). The entries a « Déconnecter » could
/// not delete (`Accounts::to_forget`) go; no other, even of a service no account lists: a file
/// written again after a broken one, or by another version, would cost the others their tokens.
pub fn load_accounts(data: &DataDir, store: &dyn SecretStore, file_copy: bool) -> Accounts {
    let path = data.integrations_file();
    let more = load_more(data, store);
    let none = |more: super::MoreAccounts| {
        let mut a = Accounts {
            file_copy,
            more,
            ..Default::default()
        };
        // The accounts after the first are apart: they keep their secrets (ESC-397).
        for m in &mut a.more.accounts {
            fill(store, m.service, &m.id, &mut m.account);
        }
        a
    };
    let Ok(text) = std::fs::read_to_string(&path) else {
        return none(more);
    };
    let mut accounts: Accounts = match serde_json::from_str(&text) {
        Ok(a) => a,
        Err(e) => {
            log::error!("invalid {}: {e}", path.display());
            let _ = std::fs::copy(&path, path.with_extension("broken.json"));
            return none(more);
        }
    };
    accounts.file_copy = file_copy;
    accounts.more = more;
    let pending = std::mem::take(&mut accounts.to_forget);
    for &service in &pending {
        let done = match accounts.get(service) {
            // Connected again since with a token of its own: the entry is that account's.
            Some(a) if !through_gh(service, a) => true,
            _ => forget(store, service),
        };
        if !done {
            accounts.to_forget.push(service);
        }
    }
    let forgot = accounts.to_forget != pending;
    let mut moved = false;
    for service in source::registry().services() {
        match accounts.get_mut(service) {
            None => {}
            Some(a) if !Secrets::of(a).is_empty() => {
                place(store, service, a);
                moved |= !a.in_file;
            }
            // The CLI's token: an entry a former account left is never read.
            Some(a) if through_gh(service, a) => {}
            Some(a) => fill(store, service, "", a),
        }
    }
    for m in &mut accounts.more.accounts {
        if !Secrets::of(&m.account).is_empty() {
            place_of(store, m.service, &m.id, &mut m.account);
            moved |= !m.account.in_file;
        } else {
            fill(store, m.service, &m.id, &mut m.account);
        }
    }
    let forges = crate::forge::accounts::load(store, &mut accounts);
    // The secrets are under the plugins' names now too (`fill`, `place`): the file says so at its
    // next write (never written for that alone: a file left as it is stays so).
    accounts.vault = accounts::VAULT;
    // Written again once secrets or entries to forget left it, and while secrets stay: readable
    // by its owner only.
    let kept = accounts.views().iter().any(|v| v.in_file);
    if (moved && !file_copy) || forgot || kept || forges {
        if let Err(e) = save_accounts(data, &accounts) {
            log::error!("{e:#}");
        }
    }
    accounts
}

/// Writes the accounts to `integrations.json`, without the secrets the store holds (unless the
/// file keeps a copy of them).
pub fn save_accounts(data: &DataDir, accounts: &Accounts) -> Result<()> {
    let mut saved = accounts.clone();
    for service in source::registry().services() {
        if let Some(a) = saved
            .get_mut(service)
            .filter(|a| !a.in_file && !accounts.file_copy)
        {
            a.key.clear();
            a.token.clear();
        }
    }
    crate::forge::accounts::strip(&mut saved, accounts.file_copy);
    let bytes = serde_json::to_vec_pretty(&saved)?;
    paths::write_private(&data.integrations_file(), &bytes)
        .with_context(|| saving_accounts(crate::i18n::ui()))?;
    save_more(data, &accounts.more, accounts.file_copy)
}

/// Writes the accounts after the first of each service to `ticket-accounts.json`, without the
/// secrets the store holds; nothing while there are none and the file is not there.
fn save_more(data: &DataDir, more: &super::MoreAccounts, file_copy: bool) -> Result<()> {
    let path = data.ticket_accounts_file();
    if more == &super::MoreAccounts::default() && !path.exists() {
        return Ok(());
    }
    let mut saved = more.clone();
    for m in &mut saved.accounts {
        if !m.account.in_file && !file_copy {
            m.account.key.clear();
            m.account.token.clear();
        }
    }
    let bytes = serde_json::to_vec_pretty(&saved)?;
    paths::write_private(&path, &bytes).with_context(|| saving_accounts(crate::i18n::ui()))
}

/// The accounts after the first of each service (`ticket-accounts.json`; none when it is missing
/// or unreadable: logged, set aside), a service this version does not know left out. The entries
/// a « Déconnecter » could not delete go, unless an account has them again.
fn load_more(data: &DataDir, store: &dyn SecretStore) -> super::MoreAccounts {
    let path = data.ticket_accounts_file();
    let Ok(text) = std::fs::read_to_string(&path) else {
        return Default::default();
    };
    let mut more: super::MoreAccounts = match serde_json::from_str(&text) {
        Ok(m) => m,
        Err(e) => {
            log::error!("invalid {}: {e}", path.display());
            let _ = std::fs::copy(&path, path.with_extension("broken.json"));
            return Default::default();
        }
    };
    more.accounts
        .retain(|m| source::registry().get(m.service).is_some() && !m.id.is_empty());
    let mine: Vec<String> = more
        .accounts
        .iter()
        .flat_map(|m| names_of_more(m.service, &m.id, &m.account.plugin))
        .collect();
    more.to_forget
        .retain(|n| !mine.contains(n) && !forget_names(store, std::slice::from_ref(n)));
    more
}

/// The keychain's entry of the MCP server's token for Claude outside Escouade (« Claude et les
/// agents peuvent piloter Escouade »), beside the integrations' ones.
pub const MCP_ENTRY: &str = "mcp";

/// The MCP server's token for Claude outside Escouade: the one left in `mcp-token.json` when the
/// keychain refused it (moved into the keychain once it takes it), else the keychain's, else a
/// new one (`make`) kept in the keychain, or in the file (readable by its owner only) when it
/// refuses it.
pub fn mcp_token(
    store: &dyn SecretStore,
    data: &DataDir,
    make: impl FnOnce() -> String,
) -> Result<String> {
    let path = data.mcp_token_file();
    // Left by a start the keychain refused: newer than any entry, it takes its place.
    let left = std::fs::read(&path)
        .ok()
        .and_then(|bytes| serde_json::from_slice::<TokenFile>(&bytes).ok())
        .map(|f| f.token)
        .filter(|t| !t.is_empty());
    if let Some(token) = left {
        match keep_secret(store, MCP_ENTRY, &token) {
            Ok(()) => {
                let _ = std::fs::remove_file(&path);
            }
            Err(e) => {
                log::warn!("mcp: token left in its file, the system keychain refused it: {e:#}")
            }
        }
        return Ok(token);
    }
    match store.get(MCP_ENTRY) {
        Ok(Some(token)) if !token.is_empty() => return Ok(token),
        Ok(_) => {}
        Err(e) => log::warn!("mcp: the system keychain did not give the token: {e:#}"),
    }
    let token = make();
    keep_mcp_token(store, data, &token)?;
    Ok(token)
}

/// A new MCP token (`make`) in place of the one kept: the old one leaves the keychain and the
/// file, the new one is kept as `mcp_token` keeps one it makes.
pub fn renew_mcp_token(
    store: &dyn SecretStore,
    data: &DataDir,
    make: impl FnOnce() -> String,
) -> Result<String> {
    let path = data.mcp_token_file();
    match std::fs::remove_file(&path) {
        Ok(()) => {}
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => bail!("{}: {e}", path.display()),
    }
    // A keychain that refuses keeps the old entry: the new token's file is read before it.
    if let Err(e) = store.delete(MCP_ENTRY) {
        log::warn!("mcp: the system keychain did not forget the old token: {e:#}");
    }
    let token = make();
    keep_mcp_token(store, data, &token)?;
    Ok(token)
}

/// `token` kept in the keychain, or in `mcp-token.json` (readable by its owner only) when the
/// keychain refuses it.
fn keep_mcp_token(store: &dyn SecretStore, data: &DataDir, token: &str) -> Result<()> {
    if let Err(e) = keep_secret(store, MCP_ENTRY, token) {
        log::warn!("mcp: token kept in its file, the system keychain refused it: {e:#}");
        let bytes = serde_json::to_vec(&TokenFile {
            token: token.to_string(),
        })?;
        paths::write_private(&data.mcp_token_file(), &bytes)?;
    }
    Ok(())
}

/// `mcp-token.json`: the MCP server's token while the keychain refuses it. Never `Debug`.
#[derive(Serialize, Deserialize)]
struct TokenFile {
    token: String,
}

/// Puts `secret` under `name`, then reads it back: Ok once the store gives it as it was given.
pub fn keep_secret(store: &dyn SecretStore, name: &str, secret: &str) -> Result<()> {
    store.set(name, secret)?;
    if store.get(name)?.as_deref() != Some(secret) {
        bail!("it does not give it back as it was given");
    }
    Ok(())
}

/// What a failed write of the accounts' file was doing, before the system's reason.
fn saving_accounts(lang: crate::i18n::Lang) -> String {
    tr_in!(lang, "enregistrement des comptes", "saving the accounts")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::test_dir;
    use std::sync::atomic::Ordering;

    #[test]
    fn a_save_of_the_accounts_that_fails_says_so_in_english() {
        assert_eq!(
            saving_accounts(crate::i18n::Lang::En),
            "saving the accounts"
        );
    }

    #[test]
    fn the_memory_store_keeps_gives_back_and_forgets_a_secret() {
        let s = MemoryStore::default();
        assert_eq!(s.get("jira").unwrap(), None);
        s.set("jira", "t1").unwrap();
        s.set("jira", "t2").unwrap();
        assert_eq!(s.get("jira").unwrap().as_deref(), Some("t2"));
        assert_eq!(s.get("trello").unwrap(), None);
        s.delete("jira").unwrap();
        assert_eq!(s.get("jira").unwrap(), None);
        // None there: nothing to do.
        s.delete("jira").unwrap();
        s.refuse.store(true, Ordering::SeqCst);
        assert!(s.set("jira", "t3").is_err());
        assert!(s.get("jira").is_err() && s.delete("jira").is_err());
        assert_eq!(s.entry("jira"), None);
    }

    #[test]
    fn the_apps_entries_are_under_its_identifier_and_a_sandboxs_apart() {
        assert_eq!(keychain_service(false), "dev.gagnaire.escouade");
        assert_eq!(keychain_service(true), "dev.gagnaire.escouade.sandbox");
        assert_eq!(
            source::registry()
                .services()
                .into_iter()
                .map(entry)
                .collect::<Vec<_>>(),
            [
                "jira",
                "trello",
                "github",
                "linear",
                "clickup",
                "gitlab",
                "azure boards"
            ]
        );
    }

    /// `integrations.json` as a version before 1.6 wrote it: the secrets with the rest.
    const OLD_FILE: &str = r#"{
  "jira": {
    "site": "https://atlas.atlassian.net",
    "email": "ada@atlas.dev",
    "key": "",
    "token": "jira-secret",
    "label": "ada@atlas.dev · atlas.atlassian.net",
    "user": "557058"
  },
  "trello": {
    "site": "",
    "email": "",
    "key": "trello-key",
    "token": "trello-secret",
    "label": "@ada",
    "user": "m1"
  },
  "github": {
    "site": "",
    "email": "",
    "key": "",
    "token": "",
    "label": "@ada · via gh",
    "user": "ada"
  }
}"#;

    const SECRETS: [&str; 3] = ["jira-secret", "trello-key", "trello-secret"];

    /// A data folder whose `integrations.json` is `OLD_FILE`.
    fn older(name: &str) -> DataDir {
        let d = DataDir::new(test_dir(name));
        std::fs::write(d.integrations_file(), OLD_FILE).unwrap();
        d
    }

    fn file(d: &DataDir) -> String {
        std::fs::read_to_string(d.integrations_file()).unwrap()
    }

    fn in_file(a: &Accounts) -> Vec<bool> {
        a.views().iter().map(|v| v.in_file).collect()
    }

    #[test]
    fn the_secrets_of_an_older_file_move_to_the_keychain_and_leave_the_file() {
        let d = older("secrets-move");
        let store = MemoryStore::default();
        let a = load_accounts(&d, &store, false);
        // In use as before.
        let jira = a.jira.as_ref().unwrap();
        assert_eq!(
            (jira.token.as_str(), jira.email.as_str()),
            ("jira-secret", "ada@atlas.dev")
        );
        let trello = a.trello.as_ref().unwrap();
        assert_eq!(
            (trello.key.as_str(), trello.token.as_str()),
            ("trello-key", "trello-secret")
        );
        // One entry per integration, none for GitHub through gh.
        assert_eq!(
            store.entry("jira").as_deref(),
            Some(r#"{"key":"","token":"jira-secret"}"#)
        );
        assert_eq!(
            store.entry("trello").as_deref(),
            Some(r#"{"key":"trello-key","token":"trello-secret"}"#)
        );
        assert_eq!(store.entry("github"), None);
        // Gone from the file, which keeps the rest.
        let text = file(&d);
        for s in SECRETS {
            assert!(!text.contains(s), "{text}");
        }
        let saved: Accounts = serde_json::from_str(&text).unwrap();
        assert_eq!(
            saved.jira.as_ref().unwrap().label,
            "ada@atlas.dev · atlas.atlassian.net"
        );
        assert_eq!(saved.trello.as_ref().unwrap().user, "m1");
        assert_eq!(saved.github.as_ref().unwrap().label, "@ada · via gh");
        assert_eq!(
            in_file(&a),
            [false, false, false, false, false, false, false]
        );
        // No entry to delete in a file of before.
        assert!(a.to_forget.is_empty() && saved.to_forget.is_empty());
        // The next start finds them in the keychain, and leaves the file as it is.
        assert_eq!(load_accounts(&d, &store, false), a);
        assert_eq!(file(&d), text);
    }

    #[test]
    fn a_file_without_secrets_is_left_as_it_is() {
        let d = DataDir::new(test_dir("secrets-none"));
        let text = r#"{ "github": { "label": "@ada · via gh", "user": "ada" } }"#;
        std::fs::write(d.integrations_file(), text).unwrap();
        let store = MemoryStore::default();
        let a = load_accounts(&d, &store, false);
        assert_eq!(a.github.as_ref().unwrap().label, "@ada · via gh");
        assert!(a.jira.is_none() && a.trello.is_none());
        assert_eq!(file(&d), text);
        assert_eq!(store.entry("github"), None);
        // Nor is one that cannot be read.
        let broken = r#"{ "jira": { "token": "jira-secret" "#;
        std::fs::write(d.integrations_file(), broken).unwrap();
        assert_eq!(load_accounts(&d, &store, false), Accounts::default());
        assert_eq!(file(&d), broken);
        assert_eq!(store.entry("jira"), None);
    }

    #[test]
    fn a_secret_the_keychain_refuses_stays_in_the_file_until_it_takes_it() {
        let d = older("secrets-refused");
        let store = MemoryStore::default();
        store.refuse.store(true, Ordering::SeqCst);
        let a = load_accounts(&d, &store, false);
        assert_eq!(a.jira.as_ref().unwrap().token, "jira-secret");
        let text = file(&d);
        for s in SECRETS {
            assert!(text.contains(s), "{text}");
        }
        // The window is told, for the accounts that have one.
        assert_eq!(in_file(&a), [true, true, false, false, false, false, false]);
        // Back: the next start moves them.
        store.refuse.store(false, Ordering::SeqCst);
        let a = load_accounts(&d, &store, false);
        assert_eq!(
            in_file(&a),
            [false, false, false, false, false, false, false]
        );
        assert_eq!(a.jira.as_ref().unwrap().token, "jira-secret");
        let text = file(&d);
        for s in SECRETS {
            assert!(!text.contains(s), "{text}");
        }
    }

    #[test]
    fn a_secret_the_keychain_does_not_give_back_stays_in_the_file() {
        let d = older("secrets-lost");
        let store = MemoryStore::default();
        store.lose.store(true, Ordering::SeqCst);
        let a = load_accounts(&d, &store, false);
        let text = file(&d);
        for s in SECRETS {
            assert!(text.contains(s), "{text}");
        }
        assert_eq!(in_file(&a), [true, true, false, false, false, false, false]);
        assert_eq!(a.trello.as_ref().unwrap().token, "trello-secret");
    }

    fn unread(a: &Accounts) -> Vec<bool> {
        a.views().iter().map(|v| v.unread).collect()
    }

    #[test]
    fn secrets_the_keychain_does_not_give_at_a_start_are_said_missing_and_left_where_they_are() {
        let d = older("secrets-unread");
        let store = MemoryStore::default();
        load_accounts(&d, &store, false);
        let text = file(&d);
        let entries = || (store.entry("jira"), store.entry("trello"));
        let kept = entries();
        // Out of reach at the next start: GitHub through gh has none to read.
        store.refuse.store(true, Ordering::SeqCst);
        let a = load_accounts(&d, &store, false);
        assert_eq!(unread(&a), [true, true, false, false, false, false, false]);
        assert_eq!(a.jira.as_ref().unwrap().token, "");
        assert_eq!(
            in_file(&a),
            [false, false, false, false, false, false, false]
        );
        // Nothing lost: the file and the entries as they were.
        assert_eq!(file(&d), text);
        assert_eq!(entries(), kept);
        // Back, without the Jira entry (removed by hand): only Jira's are missing.
        store.refuse.store(false, Ordering::SeqCst);
        store.delete("jira").unwrap();
        let a = load_accounts(&d, &store, false);
        assert_eq!(unread(&a), [true, false, false, false, false, false, false]);
        assert_eq!(a.trello.as_ref().unwrap().token, "trello-secret");
        // A GitHub token of its own that is missing is never the CLI's.
        let mine = r#"{ "github": { "label": "@work", "user": "work" } }"#;
        std::fs::write(d.integrations_file(), mine).unwrap();
        assert_eq!(
            unread(&load_accounts(&d, &store, false)),
            [false, false, true, false, false, false, false]
        );
        store.set("github", "not json").unwrap();
        assert_eq!(
            unread(&load_accounts(&d, &store, false)),
            [false, false, true, false, false, false, false]
        );
        assert_eq!(file(&d), mine);
    }

    #[test]
    fn an_entry_goes_at_a_start_only_when_a_disconnect_left_it() {
        let d = DataDir::new(test_dir("secrets-leftover"));
        let store = MemoryStore::default();
        let jira = r#"{"key":"","token":"jira-secret"}"#;
        let trello = r#"{"key":"trello-key","token":"trello-secret"}"#;
        store.set("jira", jira).unwrap();
        store.set("trello", trello).unwrap();
        store
            .set("github", r#"{"key":"","token":"ghp-former"}"#)
            .unwrap();
        // No account lists them (a file written again after a broken one, another version's):
        // they may be the only copy of their tokens, and stay.
        let text = r#"{ "github": { "label": "@ada · via gh", "user": "ada" } }"#;
        std::fs::write(d.integrations_file(), text).unwrap();
        let a = load_accounts(&d, &store, false);
        assert_eq!(store.entry("jira").as_deref(), Some(jira));
        assert_eq!(store.entry("trello").as_deref(), Some(trello));
        // Through gh, a former token is never read.
        assert!(store.entry("github").is_some());
        let github = a.github.as_ref().unwrap();
        assert_eq!((github.token.as_str(), github.unread), ("", false));
        assert_eq!(file(&d), text);
        // Those a « Déconnecter » left go; one whose service has an account again stays.
        let text =
            r#"{ "trello": { "label": "@ada", "user": "m1" }, "toForget": ["jira", "trello"] }"#;
        std::fs::write(d.integrations_file(), text).unwrap();
        let a = load_accounts(&d, &store, false);
        assert_eq!(store.entry("jira"), None);
        assert_eq!(store.entry("trello").as_deref(), Some(trello));
        assert_eq!(a.trello.as_ref().unwrap().token, "trello-secret");
        assert!(store.entry("github").is_some());
        let saved: Accounts = serde_json::from_str(&file(&d)).unwrap();
        assert!(a.to_forget.is_empty() && saved.to_forget.is_empty());
        assert!(!file(&d).contains("trello-secret"));
        // Still refused: kept for the start after.
        store.set("jira", jira).unwrap();
        std::fs::write(d.integrations_file(), r#"{ "toForget": ["jira"] }"#).unwrap();
        store.refuse.store(true, Ordering::SeqCst);
        let a = load_accounts(&d, &store, false);
        assert_eq!(a.to_forget, [Service::JIRA]);
        let saved: Accounts = serde_json::from_str(&file(&d)).unwrap();
        assert_eq!(saved.to_forget, [Service::JIRA]);
        store.refuse.store(false, Ordering::SeqCst);
        assert!(load_accounts(&d, &store, false).to_forget.is_empty());
        assert_eq!(store.entry("jira"), None);
    }

    #[test]
    fn a_service_a_later_version_left_to_forget_does_not_cost_the_accounts_their_place() {
        let d = DataDir::new(test_dir("secrets-later-service"));
        let store = MemoryStore::default();
        let trello = r#"{"key":"trello-key","token":"trello-secret"}"#;
        store
            .set("jira", r#"{"key":"","token":"jira-secret"}"#)
            .unwrap();
        store.set("trello", trello).unwrap();
        // Written by a later version (then rolled back): a service this one does not know.
        let text =
            r#"{ "trello": { "label": "@ada", "user": "m1" }, "toForget": ["linear", "jira"] }"#;
        std::fs::write(d.integrations_file(), text).unwrap();
        let a = load_accounts(&d, &store, false);
        assert_eq!(a.trello.as_ref().unwrap().token, "trello-secret");
        assert!(!d.integrations_file().with_extension("broken.json").exists());
        // The ones it knows go as before; the unknown one is left out.
        assert_eq!(store.entry("jira"), None);
        assert_eq!(store.entry("trello").as_deref(), Some(trello));
        assert!(a.to_forget.is_empty());
        let saved: Accounts = serde_json::from_str(&file(&d)).unwrap();
        assert_eq!(saved.trello.as_ref().unwrap().label, "@ada");
    }

    #[test]
    fn a_development_build_leaves_the_file_a_copy_of_the_secrets() {
        let d = older("secrets-dev-copy");
        let store = MemoryStore::default();
        let mut a = load_accounts(&d, &store, true);
        // In the keychain, and still where an installed Escouade reads them.
        assert_eq!(
            store.entry("trello").as_deref(),
            Some(r#"{"key":"trello-key","token":"trello-secret"}"#)
        );
        assert!(store.entry("jira").is_some());
        assert_eq!(file(&d), OLD_FILE);
        assert_eq!(
            in_file(&a),
            [false, false, false, false, false, false, false]
        );
        // Saved again (an account connected): they stay.
        a.set(Service::GITHUB, None);
        save_accounts(&d, &a).unwrap();
        let text = file(&d);
        for s in SECRETS {
            assert!(text.contains(s), "{text}");
        }
        // A release build moves them.
        load_accounts(&d, &store, false);
        let text = file(&d);
        for s in SECRETS {
            assert!(!text.contains(s), "{text}");
        }
    }

    #[test]
    fn the_mcp_token_is_made_at_the_first_need_and_kept_in_its_keychain_entry() {
        let d = DataDir::new(test_dir("secrets-mcp-token"));
        let store = MemoryStore::default();
        let token = mcp_token(&store, &d, || "token-1".into()).unwrap();
        assert_eq!(token, "token-1");
        assert_eq!(MCP_ENTRY, "mcp");
        assert_eq!(store.entry("mcp").as_deref(), Some("token-1"));
        // Found there from then on: never made again, and no file.
        assert_eq!(
            mcp_token(&store, &d, || unreachable!("made again")).unwrap(),
            "token-1"
        );
        assert!(!d.mcp_token_file().exists());
        // The integrations' entries are left as they are.
        assert_eq!(store.entry("jira"), None);
    }

    #[test]
    fn an_mcp_token_the_keychain_refuses_waits_in_a_private_file_until_it_takes_it() {
        let d = DataDir::new(test_dir("secrets-mcp-refused"));
        let store = MemoryStore::default();
        store.refuse.store(true, Ordering::SeqCst);
        let token = mcp_token(&store, &d, || "token-2".into()).unwrap();
        assert_eq!(token, "token-2");
        let file = std::fs::read_to_string(d.mcp_token_file()).unwrap();
        assert!(file.contains("token-2"), "{file}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.mcp_token_file())
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o777, 0o600);
        }
        // Still refused: the file's, not a new one.
        assert_eq!(
            mcp_token(&store, &d, || unreachable!("made again")).unwrap(),
            "token-2"
        );
        // Back: it moves into the keychain and leaves the file, even over an older entry.
        store.refuse.store(false, Ordering::SeqCst);
        store.set("mcp", "older").unwrap();
        assert_eq!(
            mcp_token(&store, &d, || unreachable!("made again")).unwrap(),
            "token-2"
        );
        assert_eq!(store.entry("mcp").as_deref(), Some("token-2"));
        assert!(!d.mcp_token_file().exists());
        // A keychain that says it kept it and does not: the file keeps it.
        let d = DataDir::new(test_dir("secrets-mcp-lost"));
        let store = MemoryStore::default();
        store.lose.store(true, Ordering::SeqCst);
        assert_eq!(
            mcp_token(&store, &d, || "token-3".into()).unwrap(),
            "token-3"
        );
        assert!(std::fs::read_to_string(d.mcp_token_file())
            .unwrap()
            .contains("token-3"));
    }

    #[cfg(unix)]
    #[test]
    fn a_file_that_keeps_a_secret_is_readable_by_its_owner_only() {
        use std::os::unix::fs::PermissionsExt;
        let d = older("secrets-mode");
        let path = d.integrations_file();
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644)).unwrap();
        let store = MemoryStore::default();
        store.refuse.store(true, Ordering::SeqCst);
        load_accounts(&d, &store, false);
        assert!(file(&d).contains("jira-secret"));
        let mode = std::fs::metadata(&path).unwrap().permissions().mode();
        assert_eq!(mode & 0o777, 0o600);
    }
}

/// The trial on the real keychain (ESC-527), never run by itself: `cargo test -p escouade-forge --lib real_keychain --
/// --ignored`. It works as a sandboxed run of its own on Windows (under a service of its own on macOS), reads and writes
/// no other entry, and leaves none; a trial cut short leaves entries the next sweep takes back (ESC-584).
#[cfg(all(test, any(windows, target_os = "macos")))]
mod real_keychain {
    use super::*;

    #[cfg(target_os = "macos")]
    const SERVICE: &str = "dev.gagnaire.escouade.trial-esc527";
    const NAME: &str = "plugin:dev.test.trial:config";

    /// Its entries: the header, and the pieces of both slots a 6 KB secret may take (with room).
    fn names() -> Vec<String> {
        let mut names = vec![NAME.to_string()];
        for slot in ['a', 'b'] {
            names.extend((1..=10).map(|i| format!("{NAME}#{slot}{i}")));
        }
        names
    }

    /// Whatever happens, the trial's entries go.
    struct Clean(Arc<Keychain>);

    impl Drop for Clean {
        fn drop(&mut self) {
            for n in names() {
                let _ = self.0.delete(&n);
            }
        }
    }

    #[test]
    #[ignore = "the real keychain of this machine: run by hand"]
    fn the_real_keychain_keeps_a_long_secret_in_pieces() {
        #[cfg(windows)]
        let raw = Arc::new(Keychain {
            service: keychain_service(true),
            run: Some(super::super::sandbox_keychain::Run::of(
                &crate::paths::test_dir("real-keychain-trial"),
            )),
        });
        #[cfg(target_os = "macos")]
        let raw = Arc::new(Keychain {
            service: SERVICE.to_string(),
            run: None,
        });
        let clean = Clean(raw.clone());
        for n in names() {
            assert_eq!(raw.get(&n).unwrap(), None, "{n} was there before the trial");
        }
        let line = "MIIDdzCCAl+gAwIBAgIUP1c2xQ8-fictitious-test-value-0123456789\n";
        let config = line.repeat(6 * 1024 / line.len() + 1)[..6 * 1024].to_string();
        // Whole, Windows refuses it: more than 1,280 characters.
        #[cfg(windows)]
        {
            assert!(raw.set(NAME, &config).is_err());
            assert_eq!(raw.get(NAME).unwrap(), None);
        }
        let store = Chunked::new(raw.clone());
        keep_secret(&store, NAME, &config).unwrap();
        let header = raw.get(NAME).unwrap().unwrap();
        assert!(header.starts_with("escouade-pieces:v1:a:6:"), "{header}");
        for i in 1..=6 {
            assert!(raw.get(&format!("{NAME}#a{i}")).unwrap().is_some());
        }
        assert_eq!(raw.get(&format!("{NAME}#a7")).unwrap(), None);
        assert_eq!(store.get(NAME).unwrap().as_deref(), Some(config.as_str()));
        // Kept again (the other slot), short, then forgotten: nothing left.
        let other = config.replace("fictitious", "imaginary!");
        keep_secret(&store, NAME, &other).unwrap();
        assert!(raw
            .get(NAME)
            .unwrap()
            .unwrap()
            .starts_with("escouade-pieces:v1:b:6:"));
        assert_eq!(raw.get(&format!("{NAME}#a1")).unwrap(), None);
        keep_secret(&store, NAME, "short-trial-value").unwrap();
        assert_eq!(raw.get(&format!("{NAME}#b1")).unwrap(), None);
        keep_secret(&store, NAME, &config).unwrap();
        store.delete(NAME).unwrap();
        assert_eq!(store.get(NAME).unwrap(), None);
        for n in names() {
            assert_eq!(raw.get(&n).unwrap(), None, "{n} left in the keychain");
        }
        drop(clean);
    }
}
