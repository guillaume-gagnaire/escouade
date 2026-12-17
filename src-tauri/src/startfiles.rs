//! The start waits for the files another program holds for an instant (ESC-915): an antivirus, a backup, a
//! synchronisation. One that stays unreadable is never written over (`paths::refuse_unread`). When the app would lose or
//! upset something of the user without it (`needed`), nothing starts and the user reads what to do: on defaults, the app
//! would go without its accounts and its projects and note that in the files it does read. Without one of the others
//! (`others`), it starts all the same: the log says it.

use crate::i18n::Lang;
use crate::paths::DataDir;
use std::path::PathBuf;

/// The files the start does not do without: accounts, projects, tickets, plugins, secrets, servers, devices, teams. Those
/// of one team or of one project are read when they are needed: `paths::read_kept` alone keeps them.
pub fn needed(data: &DataDir) -> Vec<PathBuf> {
    let root = data.root();
    let teams = root.join("teams");
    vec![
        data.settings_file(),
        data.state_file(),
        data.integrations_file(),
        data.ticket_accounts_file(),
        data.sync_queue_file(),
        data.plugins_file(),
        // The plugins the user removed: without it, they would be installed again.
        data.plugins_dir().join(".seed.json"),
        data.plugin_secrets_file(),
        // The user's instructions, and which agent is the Overseer: without it, a second one is made and kept in the
        // state, and an instruction given meanwhile is lost at the next start.
        root.join("overseer").join("state.json"),
        // The same of the team's, with what it proposed already: the members would be asked twice.
        root.join("team-overseer").join("state.json"),
        #[cfg(feature = "desktop")]
        root.join(crate::servers::FILE),
        #[cfg(feature = "desktop")]
        root.join(crate::servers::TOKENS_FILE),
        root.join(crate::servertrust::KINDS_FILE),
        root.join(crate::remoteapi::devices::FILE),
        root.join(crate::remoteapi::devices::REVOKED_FILE),
        root.join(crate::phone::FILE),
        root.join(crate::server::secrets::FILE),
        root.join(crate::remoteapi::claim::ID_FILE),
        root.join(escouade_cert::own::DIR)
            .join(escouade_cert::own::ID_FILE),
        teams.join("device.id"),
        teams.join("teams.json"),
        teams.join("account-pairings.json"),
        teams.join("recoveries.json"),
        teams.join(crate::teamoverseer::CONFIG),
        teams.join(crate::teamauditor::CONFIG_FILE),
    ]
}

/// The files the start does without when they stay unreadable, with what that run lacks.
pub fn others(data: &DataDir) -> Vec<PathBuf> {
    let root = data.root();
    vec![
        // No statistic is sent.
        data.telemetry_id_file(),
        // A brutal stop all the same, what was under way told by the state (`crash::read_marker`).
        root.join(crate::crash::MARKER),
        // The processes a run before left are not stopped.
        root.join("agent-groups.json"),
        // The hooks of a repository are asked again before they run.
        data.git_hooks_file(),
        // Only there when the keychain refused the token, which is then read from the keychain or made.
        data.mcp_token_file(),
        // A warning of a budget may be told again.
        root.join("team-costs.json"),
        // A project sent again is known by its repository alone.
        root.join("received-projects.json"),
        // No extension for this run; their folders stay.
        root.join("extensions").join("installed.json"),
    ]
}

/// Files of the data folder that are there and cannot be read: the start's refusal.
#[derive(Debug)]
pub struct Unreadable {
    data: PathBuf,
    files: Vec<(PathBuf, std::io::Error)>,
}

impl Unreadable {
    /// What the user reads: the files, the system's word, what to do.
    pub fn text(&self, lang: Lang) -> String {
        let list: Vec<String> = self
            .files
            .iter()
            .map(|(p, e)| {
                let name = p.strip_prefix(&self.data).unwrap_or(p).display();
                tr_in!(lang, "• {name} : {e}", "• {name}: {e}")
            })
            .collect();
        tr_in!(
            lang,
            "Escouade ne peut pas lire une partie de ses données et n’a pas démarré. Rien n’a été modifié.\n\n\
             {list}\n\n\
             Un autre programme les tient sans doute ouvertes : antivirus, sauvegarde, synchronisation. Ferme-le, puis relance Escouade. Si rien ne les tient, vérifie que ton compte a le droit de les lire.\n\n\
             Dossier : {folder}",
            "Escouade cannot read part of its data and has not started. Nothing was changed.\n\n\
             {list}\n\n\
             Another program probably holds them open: an antivirus, a backup, a synchronisation. Close it, then start Escouade again. If nothing holds them, check that your account may read them.\n\n\
             Folder: {folder}",
            list = list.join("\n"),
            folder = self.data.display()
        )
    }
}

impl std::fmt::Display for Unreadable {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.text(crate::i18n::ui()))
    }
}

impl std::error::Error for Unreadable {}

/// Every file of `needed` that is there reads, waited for an instant when it must be, those of `others` with them; a
/// first start has none and waits for nothing. Each one refused is in the log with the system's error.
pub fn check(data: &DataDir) -> Result<(), Unreadable> {
    let needed = needed(data);
    let others = others(data);
    let paths: Vec<&std::path::Path> = needed.iter().chain(&others).map(PathBuf::as_path).collect();
    let mut files = crate::paths::unreadable(&paths);
    files.retain(|(path, _)| needed.contains(path));
    if files.is_empty() {
        return Ok(());
    }
    Err(Unreadable {
        data: data.root().to_path_buf(),
        files,
    })
}

/// `check` for the desktop, before its window: a box of the system says what cannot be read, « Réessayer » looks again,
/// « Quitter » stops here. Out of sight (the end-to-end tests), it stops at once.
#[cfg(feature = "desktop")]
pub fn wait_for(data: &DataDir) {
    while let Err(e) = check(data) {
        if crate::paths::hidden_window() {
            std::process::exit(1);
        }
        let lang = language(data);
        let again = tr_in!(lang, "Réessayer", "Try again");
        let quit = tr_in!(lang, "Quitter", "Quit");
        if !asked_again(&e.text(lang), &again, &quit) {
            log::info!("the start given up by the user: files that cannot be read");
            std::process::exit(1);
        }
    }
}

/// The box, on the main thread: true for `again`, false for any other answer (`quit`, its cross, Escape).
#[cfg(all(feature = "desktop", any(windows, target_os = "macos")))]
fn asked_again(text: &str, again: &str, quit: &str) -> bool {
    let said = rfd::MessageDialog::new()
        .set_level(rfd::MessageLevel::Warning)
        .set_title("Escouade")
        .set_description(text)
        .set_buttons(rfd::MessageButtons::OkCancelCustom(
            again.to_string(),
            quit.to_string(),
        ))
        .show();
    said == rfd::MessageDialogResult::Custom(again.to_string())
}

/// GTK's own box, run here: `rfd` posts its box to the main loop and waits for it, which never ends when the main loop is
/// what waits (Tauri's `setup`).
#[cfg(all(feature = "desktop", target_os = "linux"))]
fn asked_again(text: &str, again: &str, quit: &str) -> bool {
    use gtk::prelude::*;
    let dialog = gtk::MessageDialog::new(
        None::<&gtk::Window>,
        gtk::DialogFlags::MODAL,
        gtk::MessageType::Warning,
        gtk::ButtonsType::None,
        text,
    );
    dialog.set_title("Escouade");
    dialog.add_button(quit, gtk::ResponseType::Cancel);
    dialog.add_button(again, gtk::ResponseType::Accept);
    dialog.set_default_response(gtk::ResponseType::Accept);
    let said = dialog.run();
    // SAFETY: nothing holds the box past this line.
    unsafe { dialog.destroy() };
    // Off the screen before the files are waited for.
    while gtk::events_pending() {
        gtk::main_iteration();
    }
    said == gtk::ResponseType::Accept
}

/// The language of the settings when they read, else the system's.
#[cfg(feature = "desktop")]
fn language(data: &DataDir) -> Lang {
    let chosen = std::fs::read(data.settings_file())
        .ok()
        .and_then(|b| serde_json::from_slice::<serde_json::Value>(&b).ok())
        .and_then(|v| v["language"].as_str().map(str::to_string))
        .unwrap_or_default();
    crate::i18n::resolve(&chosen, "").ui
}
