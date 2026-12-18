//! The files an agent sends to the user (ESC-171): Claude Code's `SendUserFile` tool, whose input
//! names them (`files`, with a `caption`, a `status`, a `display`). Its images are copied, when the
//! call comes, into the agent's folder of the data folder (`attachments/<agent>/sent-<call>/`),
//! for they often live in a temporary folder of its worktree that goes with it: the conversation
//! shows them still. The copies go with the agent, or with the history (`attach_keep_days`, as the
//! files joined to messages). Its other files stay where they are, by their path.
//!
//! The window never reads a path: it asks for the files of a call by its agent and its item, and
//! the core reads them, recognising an image by its bytes, never by its extension, under a size
//! (`MAX_IMAGE`, `MAX_CALL`), and never a file the agent's fence refuses (a private project's,
//! ESC-140). A file gone since is told as such.

use crate::attachfiles::safe_name;
use crate::fence::Fence;
use crate::projectlogo::data_url;
use escouade_base::paths::safe_origin;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Read;
use std::path::{Path, PathBuf};

/// The name of Claude Code's tool.
pub(crate) const TOOL: &str = "SendUserFile";

/// The heaviest image shown (and copied): a screenshot or a render, even in 4K, weighs less.
pub(crate) const MAX_IMAGE: u64 = 10 << 20;

/// The most a call's images may weigh together, copied: those after are shown from where they are.
pub(crate) const MAX_CALL: u64 = 50 << 20;

/// What the bytes are, of the images shown: PNG, JPEG, GIF, WebP, SVG (as an image, its scripts
/// never run).
pub(crate) fn image_kind(b: &[u8]) -> Option<&'static str> {
    if b.starts_with(b"\x89PNG\r\n\x1a\n") {
        return Some("image/png");
    }
    if b.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return Some("image/jpeg");
    }
    if b.starts_with(b"GIF87a") || b.starts_with(b"GIF89a") {
        return Some("image/gif");
    }
    if b.len() >= 12 && &b[..4] == b"RIFF" && &b[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    let head = &b[..b.len().min(4096)];
    let text = String::from_utf8_lossy(head.strip_prefix(b"\xEF\xBB\xBF").unwrap_or(head));
    let text = text.trim_start();
    (text.starts_with('<') && text.to_ascii_lowercase().contains("<svg")).then_some("image/svg+xml")
}

/// The path of a file the agent names, on this machine: as written (`C:/…` with its `/` under
/// Windows), under its folder `cwd` when relative, through the share of its distribution when its
/// folder is in WSL and the path is Linux's.
pub(crate) fn resolve(cwd: &str, file: &str) -> PathBuf {
    let file = file.trim();
    if cfg!(windows) && file.starts_with('/') && !file.starts_with("//") {
        if let Some((distro, _)) = crate::wsl::share_path(&cwd.replace('\\', "/")) {
            return PathBuf::from(crate::wsl::to_windows(file, distro, "/mnt/"));
        }
    }
    let path = Path::new(file);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        Path::new(cwd).join(path)
    }
}

/// Whether `path`, the file a call or a message names (`written`, as it is written there), may be asked of the disk:
/// never by a path to another machine (`safe_origin`), which Windows would join, with the user's credentials, at the
/// first question. The share of the agent's own distribution under WSL is this machine's when it is what `resolve`
/// makes of what is written; a path kept elsewhere (an item's) is never taken on trust.
fn this_machine(cwd: &str, written: Option<&str>, path: &Path) -> bool {
    let Some(written) = written.map(str::trim).filter(|w| safe_origin(w)) else {
        return false;
    };
    safe_origin(&path.to_string_lossy()) || resolve(cwd, written) == path
}

/// The name a file is known by: the last part of its path.
fn name_of(file: &str) -> String {
    file.trim()
        .trim_end_matches(['/', '\\'])
        .rsplit(['/', '\\'])
        .next()
        .filter(|n| !n.is_empty())
        .unwrap_or(file)
        .to_string()
}

/// The paths of the files a call names.
pub(crate) fn files_of(input: &Value) -> Vec<String> {
    input["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|f| f.as_str())
        .filter(|f| !f.trim().is_empty())
        .map(str::to_string)
        .collect()
}

/// How many of the files a call names are images, by their extension (its card says it before
/// they are read).
pub(crate) fn count_images(input: &Value) -> (usize, usize) {
    let files = files_of(input);
    let images = files
        .iter()
        .filter(|f| {
            let lower = f.to_ascii_lowercase();
            [".png", ".jpg", ".jpeg", ".gif", ".webp", ".svg"]
                .iter()
                .any(|e| lower.ends_with(e))
        })
        .count();
    (images, files.len() - images)
}

/// The first bytes of a file, enough to know its format.
fn head_of(path: &Path) -> Option<Vec<u8>> {
    let mut head = Vec::new();
    std::fs::File::open(path)
        .ok()?
        .take(4096)
        .read_to_end(&mut head)
        .ok()?;
    Some(head)
}

/// The files of the call `call` of an agent, as its item keeps them (`sent`): each image copied
/// under `folder` (the agent's, `DataDir::agent_files`) while the call's copies weigh `MAX_CALL`
/// at most, the other files by their path. A file the fence refuses keeps its name only; one not
/// there is said missing; an image heavier than `MAX_IMAGE` is a file.
pub(crate) fn deliver(folder: &Path, call: &str, cwd: &str, input: &Value, fence: &Fence) -> Value {
    let dir = folder.join(format!("sent-{}", safe_name(call)));
    let mut copied = 0u64;
    let entries: Vec<Value> = files_of(input)
        .iter()
        .enumerate()
        .map(|(i, file)| {
            let name = name_of(file);
            if !safe_origin(file.trim()) {
                // Not even its existence is asked (`this_machine`).
                return json!({ "name": name, "kind": "file", "state": "network" });
            }
            let path = resolve(cwd, file);
            let shown = path.to_string_lossy().to_string();
            if fence.covers(&shown) {
                return json!({ "name": name, "kind": "file", "state": "fenced" });
            }
            let file = format!("{i}-{}", safe_name(&name));
            let Some(meta) = std::fs::metadata(&path).ok().filter(|m| m.is_file()) else {
                // Delivered already (its frames read again), its file gone since: its copy.
                let copy = dir.join(&file);
                let media = head_of(&copy).as_deref().and_then(image_kind);
                return match (media, std::fs::metadata(&copy)) {
                    (Some(media), Ok(m)) => json!({
                        "name": name, "path": shown, "size": m.len(), "state": "ok", "kind": "image",
                        "mediaType": media, "copy": format!("{}/{file}", dir.file_name().unwrap_or_default().to_string_lossy()),
                    }),
                    _ => json!({ "name": name, "path": shown, "kind": "file", "state": "missing" }),
                };
            };
            let size = meta.len();
            let image = head_of(&path).as_deref().and_then(image_kind);
            let mut entry = json!({ "name": name, "path": shown, "size": size, "state": "ok" });
            match image {
                Some(media) if size <= MAX_IMAGE => {
                    entry["kind"] = json!("image");
                    entry["mediaType"] = json!(media);
                    if copied + size <= MAX_CALL {
                        let made = std::fs::create_dir_all(&dir)
                            .and_then(|_| std::fs::copy(&path, dir.join(&file)));
                        match made {
                            Ok(_) => {
                                // An image of elsewhere: Gatekeeper judges it on its opening.
                                crate::quarantine::mark(&dir.join(&file));
                                copied += size;
                                entry["copy"] = json!(format!(
                                    "{}/{file}",
                                    dir.file_name().unwrap_or_default().to_string_lossy()
                                ));
                            }
                            Err(e) => log::warn!("sent image {shown} not copied: {e}"),
                        }
                    }
                }
                Some(_) => {
                    entry["kind"] = json!("file");
                    entry["big"] = json!(true);
                }
                None => entry["kind"] = json!("file"),
            }
            entry
        })
        .collect();
    Value::Array(entries)
}

/// What the window shows of a file sent: its name, image or file, its size, whether it is there
/// (`ok`), gone (`missing`), refused (`fenced`), on another machine and never read (`network`),
/// and an image's `data:` URL.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SentView {
    pub name: String,
    pub kind: &'static str,
    pub state: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub size: Option<u64>,
    /// An image too heavy to be shown: a file.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub big: bool,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// A program or a script (`runnable`): never opened, only shown in its folder.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub runnable: bool,
}

/// An image's `data:` URL, read from `path` when it is one of the images shown and no heavier than
/// `MAX_IMAGE`.
fn image_url(path: &Path) -> Option<String> {
    let meta = std::fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() > MAX_IMAGE {
        return None;
    }
    let bytes = std::fs::read(path).ok()?;
    let media = image_kind(&bytes)?;
    Some(data_url(media, &bytes))
}

/// The copy `copy` of `folder`: a name the item keeps (`sent-<call>/<file>`), never one that
/// leads out of it.
fn copy_path(folder: &Path, copy: &str) -> Option<PathBuf> {
    let (dir, file) = copy.split_once('/')?;
    let plain = |s: &str| !s.is_empty() && s != "." && s != ".." && !s.contains(['/', '\\', ':']);
    (dir.starts_with("sent-") && plain(dir) && plain(file)).then(|| folder.join(dir).join(file))
}

/// The files of a call as the window shows them now. `sent` is what its item keeps (`deliver`);
/// a call that has none (shown before it was delivered, or of a conversation older than this) is
/// read from its `input`, the files where they are.
pub(crate) fn view(
    folder: &Path,
    cwd: &str,
    input: &Value,
    sent: Option<&Value>,
    fence: &Fence,
) -> Vec<SentView> {
    let live;
    let written = files_of(input);
    let entries = match sent.and_then(Value::as_array) {
        Some(entries) => entries,
        None => {
            live = written
                .iter()
                .map(|file| {
                    let path = resolve(cwd, file).to_string_lossy().to_string();
                    json!({ "name": name_of(file), "path": path, "kind": "pending" })
                })
                .collect::<Vec<_>>();
            &live
        }
    };
    entries
        .iter()
        .enumerate()
        .map(|(i, e)| {
            let name = e["name"].as_str().unwrap_or_default().to_string();
            let path = e["path"].as_str().map(PathBuf::from);
            if elsewhere(cwd, e, written.get(i), path.as_deref()) {
                return SentView {
                    runnable: runnable_name(&name),
                    name,
                    kind: "file",
                    state: "network",
                    size: None,
                    big: false,
                    url: None,
                };
            }
            let runs = runnable_name(&name) || path.as_deref().is_some_and(runnable);
            let refused = SentView {
                name: name.clone(),
                kind: "file",
                state: "fenced",
                size: None,
                big: false,
                url: None,
                runnable: runs,
            };
            if e["state"] == "fenced"
                || path
                    .as_ref()
                    .is_some_and(|p| fence.covers(&p.to_string_lossy()))
            {
                return refused;
            }
            let big = e["big"] == true;
            if e["kind"] == "image" || e["kind"] == "pending" {
                // The copy first, else the file where it is.
                let from_copy = e["copy"]
                    .as_str()
                    .and_then(|c| copy_path(folder, c))
                    .and_then(|p| image_url(&p));
                let url = from_copy.or_else(|| {
                    (e["copy"].is_null())
                        .then(|| path.as_deref().and_then(image_url))
                        .flatten()
                });
                if let Some(url) = url {
                    return SentView {
                        name,
                        kind: "image",
                        state: "ok",
                        size: e["size"].as_u64(),
                        big: false,
                        url: Some(url),
                        runnable: runs,
                    };
                }
            }
            // A file, or an image no longer there: what its path holds now.
            let meta = path
                .as_deref()
                .and_then(|p| std::fs::metadata(p).ok())
                .filter(|m| m.is_file());
            let image = e["kind"] == "image";
            SentView {
                name,
                kind: if image { "image" } else { "file" },
                state: if meta.is_some() && !image {
                    "ok"
                } else {
                    "missing"
                },
                size: meta.as_ref().map(|m| m.len()),
                big: big
                    || (e["kind"] == "pending"
                        && meta.is_some()
                        && path
                            .as_deref()
                            .and_then(head_of)
                            .as_deref()
                            .and_then(image_kind)
                            .is_some()),
                url: None,
                runnable: runs,
            }
        })
        .collect()
}

/// The path of the file `index` of a call, to open or show in its folder: refused when the fence
/// refuses it, or when it is no longer there. An image is its copy when it has one.
#[allow(clippy::too_many_arguments)]
pub(crate) fn target(
    folder: &Path,
    cwd: &str,
    input: &Value,
    sent: Option<&Value>,
    index: usize,
    reveal: bool,
    fence: &Fence,
    lang: crate::i18n::Lang,
) -> anyhow::Result<PathBuf> {
    let written = files_of(input);
    let entry = match sent.and_then(Value::as_array) {
        Some(entries) => entries.get(index).cloned(),
        None => written
            .get(index)
            .map(|f| json!({ "name": name_of(f), "path": resolve(cwd, f).to_string_lossy() })),
    };
    let Some(entry) = entry else {
        anyhow::bail!("no file {index}");
    };
    let path = entry["path"].as_str().map(PathBuf::from);
    if elsewhere(cwd, &entry, written.get(index), path.as_deref()) {
        anyhow::bail!(tr_in!(
            lang,
            "Ce fichier est sur une autre machine : Escouade ne le lit pas",
            "This file is on another machine: Escouade doesn’t read it"
        ));
    }
    if entry["state"] == "fenced"
        || path
            .as_ref()
            .is_some_and(|p| fence.covers(&p.to_string_lossy()))
    {
        anyhow::bail!(tr_in!(
            lang,
            "Ce fichier est d’un projet privé",
            "This file belongs to a private project"
        ));
    }
    let name = entry["name"].as_str().unwrap_or_default();
    let copy = entry["copy"].as_str().and_then(|c| copy_path(folder, c));
    let Some(found) = [path, copy].into_iter().flatten().find(|p| p.is_file()) else {
        anyhow::bail!(tr_in!(
            lang,
            "Fichier introuvable : {name}",
            "File not found: {name}"
        ));
    };
    // A program the agent sent is never run, whatever the window asks: shown in its folder only.
    if let Some(why) = runnable_why(name).or_else(|| runnable_path_why(&found)) {
        if !reveal {
            return Err(not_run(lang, name, why));
        }
    }
    Ok(found)
}

/// Whether the file `entry` of a call names is on another machine (`this_machine`): said so when it was delivered, or
/// a path its call does not write (`written`, the call's file at the same rank).
fn elsewhere(cwd: &str, entry: &Value, written: Option<&String>, path: Option<&Path>) -> bool {
    entry["state"] == "network"
        || path.is_some_and(|p| !this_machine(cwd, written.map(String::as_str), p))
}

/// A refusal to open a file: the window offers « Afficher dans le dossier » with it
/// (`commands::err` marks it `not-opened|`).
#[derive(Debug)]
pub(crate) struct NotOpened(pub String);

impl std::fmt::Display for NotOpened {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for NotOpened {}

/// The refusal to open `name`, which the system would run, install, mount or follow (`why`):
/// it says why, and that Escouade only shows it in its folder.
pub(crate) fn not_run(lang: crate::i18n::Lang, name: &str, why: Why) -> anyhow::Error {
    let text = match why {
        Why::Program => tr_in!(
            lang,
            "« {name} » est un programme ou un script : l’ouvrir le lancerait. Escouade ne l’ouvre pas ; « Afficher dans le dossier » le montre sans le lancer.",
            "“{name}” is a program or a script: opening it would run it. Escouade doesn’t open it; “Show in folder” shows it without running it."
        ),
        Why::Install => tr_in!(
            lang,
            "« {name} » est un installeur : l’ouvrir installerait une application ou un composant. Escouade ne l’ouvre pas ; « Afficher dans le dossier » le montre sans l’ouvrir.",
            "“{name}” is an installer: opening it would install an application or a component. Escouade doesn’t open it; “Show in folder” shows it without opening it."
        ),
        Why::Disk => tr_in!(
            lang,
            "« {name} » est une image de disque : l’ouvrir monterait le disque et ses fichiers. Escouade ne l’ouvre pas ; « Afficher dans le dossier » la montre sans l’ouvrir.",
            "“{name}” is a disk image: opening it would mount the disk and its files. Escouade doesn’t open it; “Show in folder” shows it without opening it."
        ),
        Why::Link => tr_in!(
            lang,
            "« {name} » est un raccourci : l’ouvrir suivrait ce qu’il désigne, un programme ou le dossier d’un autre ordinateur aussi. Escouade ne l’ouvre pas ; « Afficher dans le dossier » le montre sans l’ouvrir.",
            "“{name}” is a shortcut: opening it would follow what it names, a program or another computer’s folder as well. Escouade doesn’t open it; “Show in folder” shows it without opening it."
        ),
        Why::Page => tr_in!(
            lang,
            "« {name} » est une page : l’ouvrir ferait lancer ses scripts par le navigateur. Escouade ne l’ouvre pas ; « Afficher dans le dossier » la montre sans l’ouvrir.",
            "“{name}” is a page: opening it would have the browser run its scripts. Escouade doesn’t open it; “Show in folder” shows it without opening it."
        ),
    };
    anyhow::Error::new(NotOpened(text))
}

/// The heaviest file a client downloads from a server (ESC-538): a report, an export, a build; not a disk image.
pub(crate) const MAX_DOWNLOAD: u64 = 512 << 20;

/// The bytes of `path`, refused past [`MAX_DOWNLOAD`] before they are read; a regular file only, never waited on
/// (`paths::read_regular`).
pub(crate) fn read_bounded(path: &Path, lang: crate::i18n::Lang) -> anyhow::Result<Vec<u8>> {
    let size = std::fs::metadata(path)?.len();
    if size > MAX_DOWNLOAD {
        let (mb, max) = (size >> 20, MAX_DOWNLOAD >> 20);
        anyhow::bail!(tr_in!(
            lang,
            "Ce fichier pèse {mb} Mo : un fichier se télécharge jusqu’à {max} Mo. Il reste sur le serveur.",
            "This file weighs {mb} MB: a file downloads up to {max} MB. It stays on the server."
        ));
    }
    Ok(crate::paths::read_regular(path, MAX_DOWNLOAD)?)
}

/// `path` opened with its application, or shown in its folder (`reveal`), on the host's machine: only inside `roots`,
/// the folders of the projects, their worktrees and the data folder (`opening`, audit SEC-12), which the host judges.
pub(crate) fn open_or_reveal(
    host: &dyn crate::host::Host,
    roots: Vec<PathBuf>,
    path: PathBuf,
    reveal: bool,
) -> anyhow::Result<()> {
    let what = if reveal {
        crate::host::Opened::Reveal(path)
    } else {
        crate::host::Opened::Path(path)
    };
    host.open(what, &roots)
}

/// The extensions of what the system runs, installs, mounts or follows when it opens it, on
/// Windows, macOS and Linux alike (a file of one is sent to any of them). Each one says why.
const RUNNABLE: &[(&str, Why)] = &[
    // Windows: programs and installers.
    ("exe", Why::Program),          // a program
    ("com", Why::Program),          // a program (MS-DOS)
    ("scr", Why::Program),          // a screen saver: a program
    ("pif", Why::Program),          // a program's shortcut: runs it
    ("cpl", Why::Program),          // a Control Panel item: a library loaded and run
    ("msi", Why::Install),          // an installer
    ("msp", Why::Install),          // an installer's patch
    ("msu", Why::Install),          // an update's installer
    ("appinstaller", Why::Install), // installs an app from where it says (App Installer)
    ("msix", Why::Install),         // an app's package: installed on opening
    ("msixbundle", Why::Install),   // packages of an app: installed on opening
    ("appx", Why::Install),         // an app's package: installed on opening
    ("appxbundle", Why::Install),   // packages of an app: installed on opening
    ("application", Why::Install),  // a ClickOnce application: installed and run
    ("appref-ms", Why::Program),    // a ClickOnce application's shortcut: runs it
    ("xbap", Why::Program),         // a XAML application run in the browser
    ("gadget", Why::Install),       // a desktop gadget: installed on opening
    ("jar", Why::Program),          // a Java program (Windows, macOS, Linux)
    ("jnlp", Why::Program),         // a Java Web Start program: fetched and run
    // Windows: scripts.
    ("bat", Why::Program),    // a batch script
    ("cmd", Why::Program),    // a batch script
    ("ps1", Why::Program),    // a PowerShell script
    ("psm1", Why::Program),   // a PowerShell module: a script
    ("psd1", Why::Program),   // a PowerShell manifest: loads its modules
    ("ps1xml", Why::Program), // PowerShell's formatting: runs script blocks
    ("vbs", Why::Program),    // a VBScript
    ("vbe", Why::Program),    // an encoded VBScript
    ("js", Why::Program),     // a JScript (Windows Script Host)
    ("jse", Why::Program),    // an encoded JScript
    ("ws", Why::Program),     // a Windows Script
    ("wsf", Why::Program),    // a Windows Script
    ("wsh", Why::Program),    // Windows Script Host settings: run the script they name
    ("hta", Why::Program),    // an HTML application: runs with the user's rights
    ("py", Why::Program),     // a Python script, run by Windows' Python launcher
    ("pyw", Why::Program),    // a Python script without its window
    ("pyz", Why::Program),    // a Python program (zip)
    ("pyzw", Why::Program),   // a Python program without its window
    ("reg", Why::Install),    // registry entries: written on opening
    // Windows: shortcuts and files that run what they name, or reach out with the user's
    // authentication (a remote folder, an icon on a share).
    ("lnk", Why::Link),                // a shortcut: runs what it names
    ("url", Why::Link),                // an Internet shortcut: opens its target, a program as well
    ("website", Why::Link),            // a pinned site: opens its address
    ("scf", Why::Link),                // an Explorer command: reaches the share its icon names
    ("library-ms", Why::Link), // a library: reaches the folders it names, remote ones as well
    ("search-ms", Why::Link),  // a saved search: shows the files of a remote folder as local ones
    ("searchconnector-ms", Why::Link), // a search connector: reaches the place it names
    ("settingcontent-ms", Why::Link), // a Settings shortcut: runs the command it names
    ("theme", Why::Link),      // a theme: fetches its images where it says, remote ones as well
    ("themepack", Why::Link),  // themes: fetch their images where they say
    ("wsb", Why::Program),     // a Windows Sandbox: runs the command it names
    ("msc", Why::Program),     // a management console: can run scripts
    ("chm", Why::Program),     // compiled HTML help: runs its scripts
    ("hlp", Why::Program),     // WinHelp: can run macros
    ("diagcab", Why::Program), // a troubleshooter: runs its scripts
    ("xll", Why::Program),     // an Excel add-in: a library loaded and run
    ("mht", Why::Program),     // a web archive opened outside the browser's protections
    ("mhtml", Why::Program),   // a web archive opened outside the browser's protections
    // Disks (Windows, macOS, Linux): mounted on opening, their files then free of the mark of the
    // web.
    ("iso", Why::Disk),  // a disk image
    ("img", Why::Disk),  // a disk image
    ("vhd", Why::Disk),  // a virtual disk
    ("vhdx", Why::Disk), // a virtual disk
    ("dmg", Why::Disk),  // a macOS disk image
    // macOS.
    ("app", Why::Program),         // an application
    ("command", Why::Program),     // a shell script run in Terminal
    ("tool", Why::Program),        // a shell script run in Terminal
    ("terminal", Why::Program),    // Terminal settings: run the command they hold
    ("workflow", Why::Program), // an Automator workflow: runs its actions, installed as a quick action
    ("scpt", Why::Program),     // an AppleScript (compiled)
    ("scptd", Why::Program),    // an AppleScript (bundle)
    ("applescript", Why::Program), // an AppleScript (text)
    ("webloc", Why::Link),      // a link: opens its address
    ("inetloc", Why::Link),     // a link: opens its address
    ("fileloc", Why::Link),     // a link to a file: opens it, a program as well
    ("pkg", Why::Install),      // an installer
    ("mpkg", Why::Install),     // installers
    ("kext", Why::Install),     // a kernel extension: installed
    ("prefpane", Why::Install), // a System Settings pane: installed, its code loaded
    ("saver", Why::Install),    // a screen saver: installed, its code loaded
    // Linux.
    ("sh", Why::Program),         // a shell script
    ("desktop", Why::Program),    // a launcher: runs the command it names
    ("appimage", Why::Program),   // a program
    ("run", Why::Install),        // a self-extracting installer
    ("bin", Why::Program),        // a self-extracting installer, a program
    ("deb", Why::Install),        // a package: installed with its scripts
    ("rpm", Why::Install),        // a package: installed with its scripts
    ("snap", Why::Install),       // a package: installed
    ("flatpakref", Why::Install), // an application: installed from where it says
];

/// What a file the system would run, install, mount or follow does on opening: the reason
/// Escouade gives for not opening it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Why {
    /// A program or a script: run.
    Program,
    /// An installer or a package: installs an application or a component.
    Install,
    /// A disk image: mounted.
    Disk,
    /// A shortcut or a link: opens what it names, a program or a folder of another computer
    /// (with the user's authentication) as well.
    Link,
    /// A page (HTML, SVG): its scripts run by the browser.
    Page,
}

/// Why the name `name` is one of a file the system runs, installs, mounts or follows
/// (`RUNNABLE`), whatever its case, its final dots and spaces (that Windows drops), and its
/// stream (`a.msc::$DATA`, `a.txt:b.msc`). None for any other.
pub(crate) fn runnable_why(name: &str) -> Option<Why> {
    let name = name.trim().trim_end_matches(['.', ' ', '/', '\\']);
    let last = name.rsplit(['/', '\\']).next().unwrap_or(name);
    last.split(':').find_map(|part| {
        let part = part.trim().trim_end_matches(['.', ' ']);
        let (_, ext) = part.rsplit_once('.')?;
        let ext = ext.to_ascii_lowercase();
        RUNNABLE
            .iter()
            .find(|(e, _)| *e == ext)
            .map(|&(_, why)| why)
    })
}

/// Whether the name `name` is one of a file the system runs, installs, mounts or follows
/// (`runnable_why`).
pub(crate) fn runnable_name(name: &str) -> bool {
    runnable_why(name).is_some()
}

/// Why the file `path` is one the system runs, installs, mounts or follows: by its name, or,
/// under macOS and Linux, marked executable (a program).
pub(crate) fn runnable_path_why(path: &Path) -> Option<Why> {
    if let Some(why) = runnable_why(&path.to_string_lossy()) {
        return Some(why);
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if std::fs::metadata(path).is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
        {
            return Some(Why::Program);
        }
    }
    None
}

/// Whether the file `path` is one the system runs, installs, mounts or follows
/// (`runnable_path_why`).
pub(crate) fn runnable(path: &Path) -> bool {
    runnable_path_why(path).is_some()
}

/// The image a message of the agent shows in Markdown by a local path (`![…](C:/…/a.png)`,
/// `file:///…`): its `data:` URL, read as a file sent is, its fence kept. None for what is no
/// image of the formats shown, heavier than `MAX_IMAGE`, gone, or refused.
pub(crate) fn local_image(cwd: &str, src: &str, fence: &Fence) -> Option<String> {
    image_url(&local_path(cwd, src, fence)?)
}

/// The file a message names by a local path (`C:/…/a.png`, `file:///…`, `%20` decoded), on this
/// machine: None when the fence refuses it, or for a path to another machine (`this_machine`), refused
/// as the message writes it, before the disk is asked anything.
fn local_path(cwd: &str, src: &str, fence: &Fence) -> Option<PathBuf> {
    let written = percent_decode(&file_url_path(src.trim()));
    let path = resolve(cwd, &written);
    (this_machine(cwd, Some(&written), &path) && !fence.covers(&path.to_string_lossy()))
        .then_some(path)
}

/// The path a `file:` address names, as written: `file:///C:/a.png` is `C:/a.png`; outside Windows, the third slash
/// is the root (`file:///tmp/a.png` is `/tmp/a.png`). A fourth separator or more stays as written, for `this_machine`
/// to refuse. Anything that is no `file:` address, as it is.
fn file_url_path(src: &str) -> String {
    match src.strip_prefix("file:///") {
        Some(rest) if !cfg!(windows) && !rest.starts_with(['/', '\\']) => format!("/{rest}"),
        Some(rest) => rest.to_string(),
        None => src.strip_prefix("file://").unwrap_or(src).to_string(),
    }
}

/// The image a message shows by a local path, to open or show in its folder (the image viewer):
/// only an image it shows (`local_image`), never a program opened.
pub(crate) fn local_target(
    cwd: &str,
    src: &str,
    reveal: bool,
    fence: &Fence,
    lang: crate::i18n::Lang,
) -> anyhow::Result<PathBuf> {
    let Some(path) = local_path(cwd, src, fence).filter(|p| image_url(p).is_some()) else {
        anyhow::bail!(tr_in!(
            lang,
            "Image introuvable : {src}",
            "Image not found: {src}"
        ));
    };
    if let Some(why) = runnable_path_why(&path).filter(|_| !reveal) {
        return Err(not_run(lang, &name_of(src), why));
    }
    Ok(path)
}

/// The bytes of an image the window shows (a `data:` URL the core made) and the name to save it
/// under (« Enregistrer sous… » of the image viewer): refused when they are no image of the formats
/// shown. The name made safe (`safe_name`), its format's extension added when it has none.
pub(crate) fn image_to_save(data_url: &str, name: &str) -> anyhow::Result<(Vec<u8>, String)> {
    use base64::Engine;
    let bytes = data_url
        .strip_prefix("data:image/")
        .and_then(|rest| rest.split_once(";base64,"))
        .and_then(|(_, b)| base64::engine::general_purpose::STANDARD.decode(b).ok())
        .unwrap_or_default();
    let Some(media) = image_kind(&bytes) else {
        anyhow::bail!("not an image");
    };
    let mut name = safe_name(name);
    if Path::new(&name).extension().is_none() {
        name.push('.');
        name.push_str(match media {
            "image/jpeg" => "jpg",
            "image/svg+xml" => "svg",
            m => m.trim_start_matches("image/"),
        });
    }
    Ok((bytes, name))
}

/// `%20` and the like of a path written as a URL, as bytes; the rest as it is.
fn percent_decode(s: &str) -> String {
    let b = s.as_bytes();
    let mut out = Vec::with_capacity(b.len());
    let mut i = 0;
    while i < b.len() {
        let hex = |c: u8| (c as char).to_digit(16);
        if b[i] == b'%' && i + 2 < b.len() {
            if let (Some(h), Some(l)) = (hex(b[i + 1]), hex(b[i + 2])) {
                out.push((h * 16 + l) as u8);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// The heaviest image of the web downloaded, as a local one.
pub(crate) const MAX_REMOTE: u64 = MAX_IMAGE;

/// The address of an image of the web a message shows, checked: https, with a host, without a
/// name or a password in it. Anything else is refused before any request.
pub(crate) fn remote_url(lang: crate::i18n::Lang, src: &str) -> anyhow::Result<reqwest::Url> {
    let refused = || {
        anyhow::anyhow!(tr_in!(
            lang,
            "Seule une image en https s’affiche",
            "Only an https image is shown"
        ))
    };
    let url = reqwest::Url::parse(src.trim()).map_err(|_| refused())?;
    let plain = url.scheme() == "https"
        && url.host_str().is_some_and(|h| !h.is_empty())
        && url.username().is_empty()
        && url.password().is_none();
    if !plain {
        return Err(refused());
    }
    Ok(url)
}

fn remote_too_big(lang: crate::i18n::Lang) -> anyhow::Error {
    let max = crate::core::size_label(lang, MAX_REMOTE as usize);
    anyhow::anyhow!(tr_in!(
        lang,
        "L’image pèse plus de {max}",
        "The image weighs more than {max}"
    ))
}

/// `chunk` added to what was downloaded, `buf`: refused past `MAX_REMOTE`, the download stops.
pub(crate) fn take_chunk(
    lang: crate::i18n::Lang,
    buf: &mut Vec<u8>,
    chunk: &[u8],
) -> anyhow::Result<()> {
    if (buf.len() + chunk.len()) as u64 > MAX_REMOTE {
        return Err(remote_too_big(lang));
    }
    buf.extend_from_slice(chunk);
    Ok(())
}

/// What was downloaded as a `data:` URL, when its bytes are an image of the formats shown.
pub(crate) fn remote_data_url(lang: crate::i18n::Lang, bytes: &[u8]) -> anyhow::Result<String> {
    let Some(media) = image_kind(bytes) else {
        anyhow::bail!(tr_in!(
            lang,
            "Ce n’est pas une image PNG, JPEG, GIF, WebP ou SVG",
            "It isn’t a PNG, JPEG, GIF, WebP or SVG image"
        ));
    };
    Ok(data_url(media, bytes))
}

/// The addresses of a name, as this machine resolves them; none when it does not.
pub(crate) type Lookup = std::sync::Arc<dyn Fn(&str) -> Vec<std::net::IpAddr> + Send + Sync>;

/// The system's resolver, off the async workers.
fn system_lookup() -> Lookup {
    std::sync::Arc::new(|name: &str| {
        use std::net::ToSocketAddrs;
        (name, 443)
            .to_socket_addrs()
            .map(|a| a.map(|a| a.ip()).collect())
            .unwrap_or_default()
    })
}

/// Why the image at `url` is not downloaded (audit SEC-18): an address of this machine or of the local network, written
/// in it (`127.0.0.1`, `[::1]`, `10.0.0.5`), a name of the machine (`localhost`), or a name that resolves here to one
/// of them, even through a proxy, which would resolve it itself. A name this machine does not resolve is the proxy's.
pub(crate) fn private_image(
    lang: crate::i18n::Lang,
    url: &reqwest::Url,
    lookup: &Lookup,
) -> Option<anyhow::Error> {
    let host = url
        .host_str()?
        .trim_matches(['[', ']'])
        .to_ascii_lowercase();
    let host = host.trim_end_matches('.');
    let local = match host.parse::<std::net::IpAddr>() {
        Ok(ip) => escouade_plugins::wasm::forbidden(ip),
        Err(_) => {
            host == "localhost"
                || host.ends_with(".localhost")
                || lookup(host)
                    .into_iter()
                    .any(escouade_plugins::wasm::forbidden)
        }
    };
    local.then(|| {
        anyhow::anyhow!(tr_in!(
            lang,
            "Une image de cette machine ou du réseau local ne s’affiche pas",
            "An image of this machine or of the local network is not shown"
        ))
    })
}

/// The resolver of the image's connection: the system's, the addresses of the machine and of the local network left out
/// (a name that changes its answer between the check and the connection reaches nothing local).
struct NoLocal(Lookup);

impl reqwest::dns::Resolve for NoLocal {
    fn resolve(&self, name: reqwest::dns::Name) -> reqwest::dns::Resolving {
        let lookup = self.0.clone();
        let name = name.as_str().to_string();
        Box::pin(async move {
            let all = tokio::task::spawn_blocking(move || lookup(&name))
                .await
                .unwrap_or_default();
            let good: Vec<std::net::SocketAddr> = all
                .into_iter()
                .filter(|ip| !escouade_plugins::wasm::forbidden(*ip))
                .map(|ip| std::net::SocketAddr::new(ip, 0))
                .collect();
            if good.is_empty() {
                return Err("an address of this machine or of the local network".into());
            }
            let addrs: reqwest::dns::Addrs = Box::new(good.into_iter());
            Ok(addrs)
        })
    }
}

/// The image of the web `src`, downloaded by the core on the user's click (never by the window,
/// which would load any address an agent wrote, a secret in it): https only, redirects too,
/// `MAX_REMOTE` at most, recognised by its bytes; through the proxy of the settings, without a
/// cookie, a referrer or a user agent that would tell who asks; never from this machine nor from the local network, nor
/// redirected there (`private_image`, audit SEC-18).
pub(crate) async fn fetch_image(
    settings: &crate::model::Settings,
    lang: crate::i18n::Lang,
    src: &str,
) -> anyhow::Result<String> {
    fetch_image_with(settings, lang, src, system_lookup()).await
}

pub(crate) async fn fetch_image_with(
    settings: &crate::model::Settings,
    lang: crate::i18n::Lang,
    src: &str,
    lookup: Lookup,
) -> anyhow::Result<String> {
    let mut url = remote_url(lang, src)?;
    let client = crate::tls::app_builder(settings)?
        .timeout(std::time::Duration::from_secs(20))
        .referer(false)
        .dns_resolver(std::sync::Arc::new(NoLocal(lookup.clone())))
        // Each redirect is judged here as the first address is.
        .redirect(reqwest::redirect::Policy::none())
        .build()?;
    let mut redirects = 0;
    let mut res = loop {
        let check = (url.clone(), lookup.clone());
        let local = tokio::task::spawn_blocking(move || private_image(lang, &check.0, &check.1))
            .await
            .unwrap_or(None);
        if let Some(e) = local {
            return Err(e);
        }
        let res = client.get(url.clone()).send().await?;
        if !res.status().is_redirection() {
            break res.error_for_status()?;
        }
        redirects += 1;
        let next = res
            .headers()
            .get(reqwest::header::LOCATION)
            .and_then(|l| l.to_str().ok())
            .and_then(|l| url.join(l).ok());
        match next {
            Some(next) if next.scheme() == "https" && redirects <= 5 => url = next,
            Some(next) if next.scheme() != "https" => anyhow::bail!("redirected out of https"),
            _ => anyhow::bail!("a redirect without an address, or more than 5"),
        }
    };
    if res.content_length().is_some_and(|l| l > MAX_REMOTE) {
        return Err(remote_too_big(lang));
    }
    let mut buf = Vec::new();
    while let Some(chunk) = res.chunk().await? {
        take_chunk(lang, &mut buf, &chunk)?;
    }
    remote_data_url(lang, &buf)
}

impl crate::core::Core {
    /// An image of the web a message shows, downloaded at the user's click (`fetch_image`).
    pub async fn remote_image(&self, src: &str) -> anyhow::Result<String> {
        let settings = self.settings.read().clone();
        fetch_image(&settings, crate::i18n::ui(), src).await
    }

    /// The files of the agent `id`'s call `item` copied and said on its item (`deliver`), off
    /// the async workers. A call delivered already (its conversation read again) is left as it is.
    pub(crate) fn deliver_sent(self: &std::sync::Arc<Self>, id: &str, item: String, input: Value) {
        let Ok(agent) = self.agent(id) else {
            return;
        };
        let cwd = {
            let mut rt = agent.lock();
            if rt.conv.get(&item).is_none_or(|v| v.get("sent").is_some()) {
                return;
            }
            rt.meta.cwd.clone()
        };
        let (folder, fence) = (self.data.agent_files(id), self.agent_fence(id));
        let (core, id) = (self.clone(), id.to_string());
        tauri::async_runtime::spawn(async move {
            let call = item.clone();
            let sent =
                tokio::task::spawn_blocking(move || deliver(&folder, &call, &cwd, &input, &fence))
                    .await;
            let Ok(sent) = sent else {
                return;
            };
            let mut fx = crate::agent::Effects::default();
            let (pid, name) = {
                let mut rt = agent.lock();
                if rt.conv.get(&item).is_none() {
                    return;
                }
                rt.patch(&item, json!({ "sent": sent }), &mut fx);
                fx.save = true;
                (rt.meta.project_id.clone(), rt.meta.name.clone())
            };
            core.apply(&id, &pid, &name, fx, None);
        });
    }

    /// What the window needs of the call `item` of the agent `id`: its folder of copies, its
    /// working folder, the call's input, what its item keeps of its files, the agent's fence.
    fn sent_call(
        &self,
        id: &str,
        item: &str,
    ) -> anyhow::Result<(PathBuf, String, Value, Option<Value>, Fence)> {
        let agent = self.agent(id)?;
        let (cwd, input, sent) = {
            let mut rt = agent.lock();
            let cwd = rt.meta.cwd.clone();
            let Some(v) = rt
                .conv
                .get(item)
                .filter(|v| v["kind"] == "tool" && v["name"] == TOOL)
            else {
                anyhow::bail!("no call {item}");
            };
            (cwd, v["input"].clone(), v.get("sent").cloned())
        };
        Ok((
            self.data.agent_files(id),
            cwd,
            input,
            sent,
            self.agent_fence(id),
        ))
    }

    /// The files of a call as the window shows them now (`view`).
    pub async fn sent_files(&self, id: &str, item: &str) -> anyhow::Result<Vec<SentView>> {
        let (folder, cwd, input, sent, fence) = self.sent_call(id, item)?;
        Ok(
            tokio::task::spawn_blocking(move || view(&folder, &cwd, &input, sent.as_ref(), &fence))
                .await?,
        )
    }

    /// The file `index` of a call opened with its application, or shown in its folder (`reveal`).
    pub async fn open_sent_file(
        &self,
        id: &str,
        item: &str,
        index: usize,
        reveal: bool,
    ) -> anyhow::Result<()> {
        let (folder, cwd, input, sent, fence) = self.sent_call(id, item)?;
        let (lang, roots, host) = (crate::i18n::ui(), self.open_roots(), self.host.clone());
        tokio::task::spawn_blocking(move || {
            let path = target(
                &folder,
                &cwd,
                &input,
                sent.as_ref(),
                index,
                reveal,
                &fence,
                lang,
            )?;
            // Opened where the agent left it: Gatekeeper judges it all the same (macOS).
            if !reveal {
                crate::quarantine::mark(&path);
            }
            open_or_reveal(&*host, roots, path, reveal)
        })
        .await?
    }

    /// The bytes of the file `index` of a call (ESC-538): what a client on a server downloads to its own computer,
    /// rather than opening it on the server. Read as `target` finds it (its fence kept), a program or a script too:
    /// the client keeps it, never opens it. Refused past [`MAX_DOWNLOAD`].
    pub async fn sent_file_bytes(
        &self,
        id: &str,
        item: &str,
        index: usize,
    ) -> anyhow::Result<Vec<u8>> {
        let (folder, cwd, input, sent, fence) = self.sent_call(id, item)?;
        let lang = crate::i18n::ui();
        tokio::task::spawn_blocking(move || {
            let path = target(
                &folder,
                &cwd,
                &input,
                sent.as_ref(),
                index,
                true,
                &fence,
                lang,
            )?;
            read_bounded(&path, lang)
        })
        .await?
    }

    /// The bytes of the image a message of the agent `id` shows by a local path (ESC-538), for a client on a server.
    pub async fn agent_local_bytes(&self, id: &str, src: &str) -> anyhow::Result<Vec<u8>> {
        let cwd = self.agent(id)?.lock().meta.cwd.clone();
        let (fence, src, lang) = (self.agent_fence(id), src.to_string(), crate::i18n::ui());
        tokio::task::spawn_blocking(move || {
            read_bounded(&local_target(&cwd, &src, true, &fence, lang)?, lang)
        })
        .await?
    }

    /// An image a message of the agent `id` shows by a local path (`local_image`).
    pub async fn agent_local_image(&self, id: &str, src: &str) -> anyhow::Result<Option<String>> {
        let cwd = self.agent(id)?.lock().meta.cwd.clone();
        let (fence, src) = (self.agent_fence(id), src.to_string());
        Ok(tokio::task::spawn_blocking(move || local_image(&cwd, &src, &fence)).await?)
    }

    /// That image opened with its application, or shown in its folder (`reveal`): `local_target`.
    pub async fn open_local_image(&self, id: &str, src: &str, reveal: bool) -> anyhow::Result<()> {
        let cwd = self.agent(id)?.lock().meta.cwd.clone();
        let (fence, src, lang) = (self.agent_fence(id), src.to_string(), crate::i18n::ui());
        let (roots, host) = (self.open_roots(), self.host.clone());
        tokio::task::spawn_blocking(move || {
            open_or_reveal(
                &*host,
                roots,
                local_target(&cwd, &src, reveal, &fence, lang)?,
                reveal,
            )
        })
        .await?
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::test_dir;

    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR";
    const GIF: &[u8] = b"GIF89a\x01\0\x01\0";
    const PDF: &[u8] = b"%PDF-1.7\n%\xE2\xE3";

    fn file(dir: &Path, name: &str, bytes: &[u8]) -> String {
        let path = dir.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(&path, bytes).unwrap();
        path.to_string_lossy().replace('\\', "/")
    }

    #[test]
    fn the_five_formats_are_known_by_their_bytes_not_their_extension() {
        assert_eq!(image_kind(PNG), Some("image/png"));
        assert_eq!(image_kind(&[0xFF, 0xD8, 0xFF, 0xE0]), Some("image/jpeg"));
        assert_eq!(image_kind(GIF), Some("image/gif"));
        assert_eq!(image_kind(b"RIFF\0\0\0\0WEBPVP8 "), Some("image/webp"));
        assert_eq!(
            image_kind(b"\xEF\xBB\xBF<?xml?>\n<svg xmlns='x'/>"),
            Some("image/svg+xml")
        );
        assert_eq!(image_kind(PDF), None);
        assert_eq!(image_kind(b"<html><body>no image</body></html>"), None);
        assert_eq!(image_kind(b""), None);
    }

    #[test]
    fn images_are_copied_and_outlive_their_files_the_others_stay_by_their_path() {
        let root = test_dir("sent-deliver");
        let (work, folder) = (root.join("wt"), root.join("data").join("agent"));
        // Paths as Claude Code writes them under Windows, with `/`; one relative to its folder.
        let a = file(&work, ".impeccable/tmp/a.png", PNG);
        let b = file(&work, "b.gif", GIF);
        let pdf = file(&work, "contract.pdf", PDF);
        // An image by its extension, a text by its bytes: a file.
        let fake = file(&work, "fake.png", b"not an image");
        let input = json!({ "files": [a, "b.gif", pdf, fake, "gone.png"], "caption": "c" });
        let cwd = work.to_string_lossy().to_string();
        let sent = deliver(&folder, "toolu_01", &cwd, &input, &Fence::default());
        let kinds: Vec<_> = sent
            .as_array()
            .unwrap()
            .iter()
            .map(|e| {
                (
                    e["name"].as_str().unwrap(),
                    e["kind"].as_str().unwrap(),
                    e["state"].as_str().unwrap(),
                )
            })
            .collect();
        assert_eq!(
            kinds,
            vec![
                ("a.png", "image", "ok"),
                ("b.gif", "image", "ok"),
                ("contract.pdf", "file", "ok"),
                ("fake.png", "file", "ok"),
                ("gone.png", "file", "missing"),
            ]
        );
        assert_eq!(sent[0]["copy"], "sent-toolu_01/0-a.png");
        assert_eq!(sent[2]["size"], PDF.len());
        assert!(sent[2].get("copy").is_none());
        let _ = b;
        // The worktree goes: the images show still, the other files are said gone.
        std::fs::remove_dir_all(&work).unwrap();
        let shown = view(&folder, &cwd, &input, Some(&sent), &Fence::default());
        assert_eq!(shown[0].kind, "image");
        assert_eq!(shown[0].state, "ok");
        assert!(shown[0]
            .url
            .as_deref()
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(shown[1]
            .url
            .as_deref()
            .unwrap()
            .starts_with("data:image/gif;base64,"));
        assert_eq!((shown[2].kind, shown[2].state), ("file", "missing"));
        assert_eq!((shown[4].kind, shown[4].state), ("file", "missing"));
        // Its copy gone too (the agent's folder erased), an image is said gone.
        std::fs::remove_dir_all(&folder).unwrap();
        let shown = view(&folder, &cwd, &input, Some(&sent), &Fence::default());
        assert_eq!(
            (shown[0].kind, shown[0].state, shown[0].url.is_none()),
            ("image", "missing", true)
        );
        let e = target(
            &folder,
            &cwd,
            &input,
            Some(&sent),
            2,
            false,
            &Fence::default(),
            crate::i18n::Lang::Fr,
        )
        .unwrap_err();
        assert_eq!(e.to_string(), "Fichier introuvable : contract.pdf");
    }

    #[test]
    fn an_image_too_heavy_is_a_file_and_a_call_copies_up_to_its_maximum() {
        let root = test_dir("sent-heavy");
        let (work, folder) = (root.join("wt"), root.join("agent"));
        let mut heavy = PNG.to_vec();
        heavy.resize(MAX_IMAGE as usize + 1, 0);
        let big = file(&work, "big.png", &heavy);
        let input = json!({ "files": [big] });
        let cwd = work.to_string_lossy().to_string();
        let sent = deliver(&folder, "t2", &cwd, &input, &Fence::default());
        assert_eq!(
            (sent[0]["kind"].as_str(), sent[0]["big"].as_bool()),
            (Some("file"), Some(true))
        );
        assert!(!folder.join("sent-t2").exists());
        let shown = view(&folder, &cwd, &input, Some(&sent), &Fence::default());
        assert_eq!(
            (shown[0].kind, shown[0].state, shown[0].big),
            ("file", "ok", true)
        );
        assert!(shown[0].url.is_none());
        // Images of 4 MB, 13 of them: the twelfth would pass 50 MB, it and the next are not copied
        // and show from where they are.
        let mut four = PNG.to_vec();
        four.resize(4 << 20, 0);
        let files: Vec<String> = (0..13)
            .map(|i| file(&work, &format!("p{i}.png"), &four))
            .collect();
        let input = json!({ "files": files });
        let sent = deliver(&folder, "t3", &cwd, &input, &Fence::default());
        let copied = sent
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e.get("copy").is_some())
            .count();
        assert_eq!(copied, 12);
        assert!(sent[12].get("copy").is_none());
        let shown = view(&folder, &cwd, &input, Some(&sent), &Fence::default());
        assert!(shown.iter().all(|s| s.kind == "image" && s.url.is_some()));
    }

    #[test]
    fn the_viewer_opens_only_an_image_a_message_shows_and_saves_only_an_image() {
        let root = test_dir("sent-viewer");
        let (mine, private) = (root.join("mine"), root.join("private"));
        let secret = file(&private, "secret.png", PNG);
        file(&mine, "a b.png", PNG);
        file(&mine, "notes.pdf", PDF);
        let (fence, cwd) = (
            Fence::new(vec![private.clone()]),
            mine.to_string_lossy().to_string(),
        );
        let open = |src: &str| local_target(&cwd, src, false, &fence, crate::i18n::Lang::En);
        assert_eq!(open("a%20b.png").unwrap(), mine.join("a b.png"));
        assert!(open("notes.pdf").is_err());
        assert!(open(secret.as_str()).is_err());
        assert!(open("gone.png").is_err());

        let url = data_url("image/png", PNG);
        assert_eq!(
            image_to_save(&url, "plan").unwrap(),
            (PNG.to_vec(), "plan.png".into())
        );
        assert_eq!(image_to_save(&url, "a/b.png").unwrap().1, "a_b.png");
        assert!(image_to_save(&data_url("image/png", PDF), "x.png").is_err());
        assert!(image_to_save(&data_url("application/pdf", PNG), "x").is_err());
        assert!(image_to_save("https://example.com/a.png", "a.png").is_err());
    }

    #[test]
    fn a_file_the_fence_refuses_is_never_read_copied_nor_opened() {
        let root = test_dir("sent-fence");
        let (mine, private, folder) = (root.join("mine"), root.join("private"), root.join("agent"));
        let secret = file(&private, "secret.png", PNG);
        let ok = file(&mine, "ok.png", PNG);
        let fence = Fence::new(vec![private.clone()]);
        let input = json!({ "files": [secret, ok] });
        let cwd = mine.to_string_lossy().to_string();
        let sent = deliver(&folder, "t4", &cwd, &input, &fence);
        assert_eq!(
            sent[0],
            json!({ "name": "secret.png", "kind": "file", "state": "fenced" })
        );
        assert_eq!(sent[1]["kind"], "image");
        let shown = view(&folder, &cwd, &input, Some(&sent), &fence);
        assert_eq!((shown[0].state, shown[0].url.is_none()), ("fenced", true));
        assert!(target(
            &folder,
            &cwd,
            &input,
            Some(&sent),
            0,
            false,
            &fence,
            crate::i18n::Lang::En
        )
        .is_err());
        // A call read from its input alone (an older conversation): the same.
        let shown = view(&folder, &cwd, &input, None, &fence);
        assert_eq!((shown[0].state, shown[0].url.is_none()), ("fenced", true));
        assert_eq!((shown[1].kind, shown[1].state), ("image", "ok"));
        let e = target(
            &folder,
            &cwd,
            &input,
            None,
            0,
            false,
            &fence,
            crate::i18n::Lang::En,
        )
        .unwrap_err();
        assert_eq!(e.to_string(), "This file belongs to a private project");
    }

    #[test]
    fn a_call_without_its_copies_is_read_where_its_files_are() {
        let root = test_dir("sent-live");
        let work = root.join("wt");
        let png = file(&work, "a.png", PNG);
        let pdf = file(&work, "b.pdf", PDF);
        let input = json!({ "files": [png, pdf, "nowhere.txt"] });
        let cwd = work.to_string_lossy().to_string();
        let shown = view(&root.join("agent"), &cwd, &input, None, &Fence::default());
        assert_eq!((shown[0].kind, shown[0].state), ("image", "ok"));
        assert_eq!(
            (shown[1].kind, shown[1].state, shown[1].size),
            ("file", "ok", Some(PDF.len() as u64))
        );
        assert_eq!((shown[2].kind, shown[2].state), ("file", "missing"));
        let path = target(
            &root,
            &cwd,
            &input,
            None,
            1,
            false,
            &Fence::default(),
            crate::i18n::Lang::Fr,
        )
        .unwrap();
        assert_eq!(path, work.join("b.pdf"));
    }

    #[test]
    fn a_program_or_a_script_is_never_opened_only_shown_in_its_folder() {
        for name in [
            "setup.EXE",
            "a.cmd",
            "a.bat",
            "run.ps1",
            "x.vbs",
            "x.js",
            "x.msi",
            "x.lnk",
            "x.url",
            "x.hta",
            "x.reg",
            "x.jar",
            "x.appref-ms",
            "Tool.app",
            "go.command",
            "go.sh",
            "x.pkg",
            "x.dmg",
            "x.desktop",
            "x.AppImage",
            "x.scr",
            "x.cpl",
        ] {
            assert!(runnable_name(name), "{name}");
        }
        for name in [
            "a.pdf",
            "a.png",
            "notes.txt",
            "page.html",
            "a.zip",
            "exe",
            "json.json",
        ] {
            assert!(!runnable_name(name), "{name}");
        }
        let root = test_dir("sent-runnable");
        let work = root.join("wt");
        let script = file(&work, "deploy.ps1", b"Remove-Item -Recurse C:/");
        let pdf = file(&work, "doc.pdf", PDF);
        let cwd = work.to_string_lossy().to_string();
        let input = json!({ "files": [script, pdf] });
        let sent = deliver(&root.join("agent"), "t9", &cwd, &input, &Fence::default());
        let shown = view(
            &root.join("agent"),
            &cwd,
            &input,
            Some(&sent),
            &Fence::default(),
        );
        assert!(shown[0].runnable && !shown[1].runnable);
        let lang = crate::i18n::Lang::Fr;
        // Opened: refused by the core, whatever the window asks; shown in its folder: yes.
        let e = target(
            &root,
            &cwd,
            &input,
            Some(&sent),
            0,
            false,
            &Fence::default(),
            lang,
        )
        .unwrap_err();
        assert!(e.to_string().contains("programme ou un script"), "{e}");
        assert!(target(
            &root,
            &cwd,
            &input,
            Some(&sent),
            0,
            true,
            &Fence::default(),
            lang
        )
        .is_ok());
        assert!(target(
            &root,
            &cwd,
            &input,
            Some(&sent),
            1,
            false,
            &Fence::default(),
            lang
        )
        .is_ok());
        // A program whose name says nothing, marked executable (macOS, Linux).
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let bin = work.join("tool");
            std::fs::write(&bin, b"\x7fELF").unwrap();
            std::fs::set_permissions(&bin, std::fs::Permissions::from_mode(0o755)).unwrap();
            assert!(runnable(&bin));
        }
    }

    /// Each name refused with its reason, whatever its case, its final dots and spaces, its stream.
    fn refused(names: &[(&str, Why)]) {
        for &(name, why) in names {
            for shown in [
                name.to_string(),
                name.to_ascii_uppercase(),
                format!("{name}."),
                format!("{name} "),
                format!("{name}. ."),
                format!("C:\\work\\{name}"),
                format!("/work/{name}"),
                format!("{name}::$DATA"),
                format!("notes.txt:{name}"),
            ] {
                assert_eq!(runnable_why(&shown), Some(why), "{shown}");
            }
        }
    }

    #[test]
    fn what_windows_runs_installs_mounts_or_follows_on_opening_is_never_opened() {
        use Why::*;
        refused(&[
            ("a.exe", Program),
            ("a.scr", Program),
            ("a.cpl", Program),
            ("a.msc", Program),
            ("a.chm", Program),
            ("a.hlp", Program),
            ("a.hta", Program),
            ("a.xll", Program),
            ("a.diagcab", Program),
            ("a.xbap", Program),
            ("a.application", Install),
            ("a.appref-ms", Program),
            ("a.ps1", Program),
            ("a.psm1", Program),
            ("a.psd1", Program),
            ("a.ps1xml", Program),
            ("a.ws", Program),
            ("a.wsf", Program),
            ("a.py", Program),
            ("a.pyw", Program),
            ("a.wsb", Program),
            ("a.mht", Program),
            ("a.mhtml", Program),
            ("a.msi", Install),
            ("a.msu", Install),
            ("a.appinstaller", Install),
            ("a.msix", Install),
            ("a.msixbundle", Install),
            ("a.appx", Install),
            ("a.appxbundle", Install),
            ("a.gadget", Install),
            ("a.reg", Install),
            ("a.iso", Disk),
            ("a.img", Disk),
            ("a.vhd", Disk),
            ("a.vhdx", Disk),
            ("a.lnk", Link),
            ("a.url", Link),
            ("a.website", Link),
            ("a.scf", Link),
            ("a.library-ms", Link),
            ("a.search-ms", Link),
            ("a.searchconnector-ms", Link),
            ("a.settingcontent-ms", Link),
            ("a.theme", Link),
            ("a.themepack", Link),
        ]);
    }

    #[test]
    fn what_macos_runs_installs_mounts_or_follows_on_opening_is_never_opened() {
        use Why::*;
        refused(&[
            ("Tool.app", Program),
            ("go.command", Program),
            ("go.tool", Program),
            ("a.terminal", Program),
            ("a.workflow", Program),
            ("a.scpt", Program),
            ("a.scptd", Program),
            ("a.applescript", Program),
            ("a.jar", Program),
            ("a.pkg", Install),
            ("a.mpkg", Install),
            ("a.kext", Install),
            ("a.prefpane", Install),
            ("a.saver", Install),
            ("a.dmg", Disk),
            ("a.iso", Disk),
            ("a.webloc", Link),
            ("a.inetloc", Link),
            ("a.fileloc", Link),
        ]);
    }

    #[test]
    fn what_linux_runs_installs_mounts_or_follows_on_opening_is_never_opened() {
        use Why::*;
        refused(&[
            ("go.sh", Program),
            ("a.desktop", Program),
            ("a.AppImage", Program),
            ("a.bin", Program),
            ("a.run", Install),
            ("a.deb", Install),
            ("a.rpm", Install),
            ("a.snap", Install),
            ("a.flatpakref", Install),
            ("a.img", Disk),
        ]);
    }

    #[test]
    fn a_document_is_opened_whatever_its_name_looks_like() {
        for name in [
            "a.pdf",
            "a.docx",
            "notes.txt",
            "a.zip",
            "a.png",
            "exe",
            "msc",
            "a.exe.pdf",
            "binary.md",
            "a.terminal.txt",
            "C:\\work.exe\\a.txt",
            "/work.app/notes.md",
            "",
            ".",
            "a.",
        ] {
            assert_eq!(runnable_why(name), None, "{name}");
        }
    }

    #[test]
    fn the_refusal_says_why_and_offers_the_folder() {
        let lang = crate::i18n::Lang::Fr;
        for (why, word) in [
            (Why::Program, "programme ou un script"),
            (Why::Install, "installeur"),
            (Why::Disk, "image de disque"),
            (Why::Link, "raccourci"),
            (Why::Page, "page"),
        ] {
            let e = not_run(lang, "a", why);
            assert!(e.downcast_ref::<NotOpened>().is_some());
            let text = e.to_string();
            assert!(text.contains(word), "{text}");
            assert!(text.contains("« Afficher dans le dossier »"), "{text}");
        }
        let e = not_run(crate::i18n::Lang::En, "a.iso", Why::Disk).to_string();
        assert!(
            e.contains("disk image") && e.contains("“Show in folder”"),
            "{e}"
        );
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn an_image_an_agent_sends_is_copied_in_quarantine() {
        let root = test_dir("sent-quarantine");
        let work = root.join("wt");
        let png = file(&work, "a.png", PNG);
        let cwd = work.to_string_lossy().to_string();
        let sent = deliver(
            &root.join("agent"),
            "q1",
            &cwd,
            &json!({ "files": [png] }),
            &Fence::default(),
        );
        let copy = root
            .join("agent")
            .join(sent[0]["copy"].as_str().expect("copied"));
        let v = crate::quarantine::read(&copy).expect("quarantined");
        assert!(v.ends_with(";Escouade;"), "{v}");
    }

    #[test]
    fn an_image_of_the_web_is_https_an_image_and_not_too_heavy() {
        let lang = crate::i18n::Lang::Fr;
        assert!(remote_url(lang, "https://example.com/a.png?x=1").is_ok());
        for bad in [
            "http://example.com/a.png",
            "ftp://example.com/a.png",
            "file:///C:/a.png",
            "https://user:pw@example.com/a.png",
            "data:image/png;base64,AA==",
            "nothing",
        ] {
            let e = remote_url(lang, bad).unwrap_err();
            assert_eq!(e.to_string(), "Seule une image en https s’affiche", "{bad}");
        }
        // Its bytes, not its address, say it is an image.
        assert!(remote_data_url(lang, PNG)
            .unwrap()
            .starts_with("data:image/png;base64,"));
        assert!(remote_data_url(lang, PDF).is_err());
        assert!(remote_data_url(lang, b"<html>no</html>").is_err());
        // Too heavy: the download stops at the chunk that passes the maximum.
        let mut buf = vec![0; MAX_REMOTE as usize - 2];
        assert!(take_chunk(lang, &mut buf, b"ab").is_ok());
        let e = take_chunk(lang, &mut buf, b"c").unwrap_err();
        assert_eq!(e.to_string(), "L’image pèse plus de 10 Mo");
        assert_eq!(buf.len() as u64, MAX_REMOTE);
    }

    #[tokio::test]
    async fn an_image_of_the_web_not_in_https_is_refused_before_any_request() {
        let settings = crate::model::Settings::default();
        let e = fetch_image(&settings, crate::i18n::Lang::En, "http://127.0.0.1:9/a.png")
            .await
            .unwrap_err();
        assert_eq!(e.to_string(), "Only an https image is shown");
    }

    fn lookup(names: &'static [(&'static str, &'static str)]) -> Lookup {
        std::sync::Arc::new(move |name: &str| {
            names
                .iter()
                .filter(|(n, _)| *n == name)
                .map(|(_, a)| a.parse().unwrap())
                .collect()
        })
    }

    /// Audit SEC-18: an image of this machine or of the local network is never downloaded, written as an address, as
    /// a name of the machine, or as a name that resolves here to one of them; a public one, or a name this machine does
    /// not know, is.
    #[test]
    fn an_image_of_the_machine_or_of_the_local_network_is_refused() {
        let lang = crate::i18n::Lang::Fr;
        let names = lookup(&[
            ("intranet.exemple.dev", "10.0.0.5"),
            ("both.exemple.dev", "93.184.215.14"),
            ("both.exemple.dev", "192.168.1.4"),
            ("v6.exemple.dev", "fd00::1"),
            ("teredo.exemple.dev", "2002:7f00:1::"),
            ("img.exemple.dev", "93.184.215.14"),
        ]);
        for src in [
            "https://127.0.0.1/a.png",
            "https://127.1.2.3:8443/a.png",
            "https://[::1]/a.png",
            "https://[::ffff:10.0.0.1]/a.png",
            "https://10.1.2.3/a.png",
            "https://172.16.0.1/a.png",
            "https://192.168.0.10/a.png",
            "https://169.254.169.254/latest/meta-data",
            "https://localhost/a.png",
            "https://printer.localhost./a.png",
            "https://intranet.exemple.dev/a.png",
            "https://both.exemple.dev/a.png",
            "https://v6.exemple.dev/a.png",
            "https://teredo.exemple.dev/a.png",
        ] {
            let url = remote_url(lang, src).unwrap();
            let e =
                private_image(lang, &url, &names).unwrap_or_else(|| panic!("{src} is downloaded"));
            assert_eq!(
                e.to_string(),
                "Une image de cette machine ou du réseau local ne s’affiche pas"
            );
        }
        for src in [
            "https://img.exemple.dev/a.png",
            "https://unknown.exemple.dev/a.png",
            "https://93.184.215.14/a.png",
        ] {
            let url = remote_url(lang, src).unwrap();
            assert!(private_image(lang, &url, &names).is_none(), "{src}");
        }
    }

    /// Through a proxy too: refused before the proxy is asked, which would resolve the name itself.
    #[tokio::test]
    async fn an_image_of_the_local_network_is_refused_through_a_proxy_before_any_request() {
        let proxy = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        proxy.set_nonblocking(true).unwrap();
        let settings = crate::model::Settings {
            proxy_url: format!("http://127.0.0.1:{}", proxy.local_addr().unwrap().port()),
            ..crate::model::Settings::default()
        };
        let names = lookup(&[("intranet.exemple.dev", "10.0.0.5")]);
        for src in [
            "https://intranet.exemple.dev/a.png",
            "https://127.0.0.1/a.png",
        ] {
            let e = fetch_image_with(&settings, crate::i18n::Lang::En, src, names.clone())
                .await
                .unwrap_err();
            assert_eq!(
                e.to_string(),
                "An image of this machine or of the local network is not shown"
            );
        }
        assert!(proxy.accept().is_err(), "the proxy was asked");
    }

    #[test]
    fn a_copy_named_by_hand_never_leads_out_of_the_agents_folder() {
        let folder = Path::new("/data/agent");
        assert!(copy_path(folder, "sent-t/0-a.png").is_some());
        for bad in [
            "../x/a.png",
            "sent-t/../../a.png",
            "sent-t/..",
            "other/a.png",
            "sent-t/C:a",
            "sent-t",
        ] {
            assert!(copy_path(folder, bad).is_none(), "{bad}");
        }
    }

    /// The paths that lead to another machine, as a message or a call may write them: Windows would join their host,
    /// with the user's credentials, before the file is even found.
    const OTHER_MACHINE: [&str; 7] = [
        "//server/share/a.png",
        r"\\server\share\a.png",
        "file://///server/share/a.png",
        "%2F%2Fserver/share/a.png",
        r"\\?\UNC\server\share\a.png",
        "//./pipe/a.png",
        r"\??\UNC\server\share\a.png",
    ];

    #[test]
    fn an_image_a_message_shows_is_never_asked_of_another_machine() {
        let root = test_dir("sent-other-machine");
        let (work, elsewhere) = (root.join("wt"), root.join("attachments"));
        file(&work, "shots/a.png", PNG);
        // An image joined by the user, out of the agent's folder: by its full path.
        let joined = file(&elsewhere, "b.png", PNG);
        let (fence, cwd) = (Fence::default(), work.to_string_lossy().to_string());
        for src in OTHER_MACHINE {
            // Refused as written, before the disk is asked anything.
            assert_eq!(local_path(&cwd, src, &fence), None, "{src}");
            assert_eq!(local_image(&cwd, src, &fence), None, "{src}");
            let e = local_target(&cwd, src, true, &fence, crate::i18n::Lang::En).unwrap_err();
            assert_eq!(e.to_string(), format!("Image not found: {src}"));
        }
        assert!(local_image(&cwd, "shots/a.png", &fence).is_some());
        assert!(local_image(&cwd, &joined, &fence).is_some());
        assert!(local_image(
            &cwd,
            &format!("file:///{}", joined.trim_start_matches('/')),
            &fence
        )
        .is_some());
    }

    #[test]
    fn a_file_an_agent_sends_from_another_machine_is_never_read_copied_nor_opened() {
        let root = test_dir("sent-other-machine-call");
        let (work, folder) = (root.join("wt"), root.join("agent"));
        let ok = file(&work, "ok.png", PNG);
        let (fence, cwd) = (Fence::default(), work.to_string_lossy().to_string());
        // A call names files by their paths, never by an address (`file://`, `%2F`): those are names of its folder.
        let paths: Vec<&str> = OTHER_MACHINE
            .into_iter()
            .filter(|s| !s.starts_with("file:") && !s.starts_with('%'))
            .collect();
        let mut files: Vec<String> = paths.iter().map(|s| s.to_string()).collect();
        files.push(ok);
        let input = json!({ "files": files });
        let sent = deliver(&folder, "t9", &cwd, &input, &fence);
        let last = paths.len();
        for (i, src) in paths.iter().enumerate() {
            assert_eq!(sent[i]["state"], "network", "{src}");
            assert!(sent[i].get("path").is_none(), "{src}");
        }
        assert_eq!(
            (sent[last]["kind"].as_str(), sent[last]["state"].as_str()),
            (Some("image"), Some("ok"))
        );
        for stored in [Some(&sent), None] {
            let shown = view(&folder, &cwd, &input, stored, &fence);
            for (i, src) in paths.iter().enumerate() {
                assert_eq!(
                    (shown[i].state, shown[i].url.is_none()),
                    ("network", true),
                    "{src}"
                );
                let e = target(
                    &folder,
                    &cwd,
                    &input,
                    stored,
                    i,
                    true,
                    &fence,
                    crate::i18n::Lang::En,
                )
                .unwrap_err();
                assert_eq!(
                    e.to_string(),
                    "This file is on another machine: Escouade doesn’t read it",
                    "{src}"
                );
            }
            assert_eq!((shown[last].kind, shown[last].state), ("image", "ok"));
        }
        // What an item keeps is read again as it was written: a path to another machine there is not read either,
        // whatever its call said.
        let forged = json!([{ "name": "a.png", "path": r"\\server\share\a.png", "kind": "image", "state": "ok" }]);
        let input = json!({ "files": ["a.png"] });
        let shown = view(&folder, &cwd, &input, Some(&forged), &fence);
        assert_eq!(shown[0].state, "network");
        assert!(target(
            &folder,
            &cwd,
            &input,
            Some(&forged),
            0,
            true,
            &fence,
            crate::i18n::Lang::En
        )
        .is_err());
    }

    #[test]
    fn the_share_of_the_agents_own_distribution_is_this_machine() {
        // What `resolve` makes of a path written for an agent in WSL, or of one relative to its folder there, leads
        // to its distribution's share, which is this machine's; the same share kept elsewhere is not taken on trust.
        let cwd = r"\\wsl.localhost\Ubuntu\home\me\p";
        let wsl = PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\p\a.png");
        if cfg!(windows) {
            assert!(this_machine(cwd, Some("/home/me/p/a.png"), &wsl));
            assert!(this_machine(cwd, Some("a.png"), &wsl));
        }
        assert!(!this_machine(
            cwd,
            Some(r"\\wsl.localhost\Ubuntu\home\me\p\a.png"),
            &wsl
        ));
        assert!(!this_machine(cwd, None, &wsl));
        assert!(!this_machine(cwd, Some("b.png"), &wsl));
        assert!(this_machine("/w", Some("a.png"), Path::new("/w/a.png")));
    }

    #[test]
    fn the_cards_count_says_images_and_files() {
        let input = json!({ "files": ["a.PNG", "b.jpeg", "c.pdf"] });
        assert_eq!(count_images(&input), (2, 1));
        assert_eq!(count_images(&json!({})), (0, 0));
    }

    #[test]
    fn a_relative_path_is_under_the_agents_folder() {
        let cwd = if cfg!(windows) { "C:/w" } else { "/w" };
        assert_eq!(resolve(cwd, "x/a.png"), Path::new(cwd).join("x/a.png"));
        let abs = if cfg!(windows) {
            "D:/z/a.png"
        } else {
            "/z/a.png"
        };
        assert_eq!(resolve(cwd, abs), PathBuf::from(abs));
        #[cfg(windows)]
        assert_eq!(
            resolve(r"\\wsl.localhost\Ubuntu\home\me\p", "/home/me/p/a.png"),
            PathBuf::from(r"\\wsl.localhost\Ubuntu\home\me\p\a.png")
        );
    }
}
