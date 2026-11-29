//! Le projet d'essai : un dossier temporaire que le lanceur crée, cloisonne, puis retire en le vérifiant.
//!
//! ```text
//! %TEMP%\escouade-wb1-<pid>-<n>\   DACL protégé : l'utilisateur, SYSTEM, les administrateurs
//!   prive\secret.txt                le dossier « privé » d'un autre projet : ACE de refus pour le SID de l'ensemble
//!   projet\                         le dossier de l'agent (un dépôt git) : étiquette « bas »
//!   temp\                           son dossier temporaire (TEMP, TMP) : étiquette « bas »
//!   caches\                         ses caches (npm_config_cache) : étiquette « bas »
//!   comptes\<harness>\              la copie du dossier de compte du harness : étiquette « bas »
//!   moyen\                          un dossier ordinaire, sans étiquette : l'agent n'y écrit pas
//! ```
//!
//! Tout ce que le lanceur pose (ACE, étiquettes) est sur ces dossiers seuls : les retirer retire tout. Rien d'autre du
//! poste n'est changé.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows_sys::Win32::Foundation::{CloseHandle, WAIT_TIMEOUT};
use windows_sys::Win32::System::Threading::{
    OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE,
};

use crate::acl;
use crate::sid::{current_user, Sid};

/// Le début du nom de chaque projet d'essai, sous le dossier temporaire.
pub const PREFIX: &str = "escouade-wb1-";
/// Le contenu du fichier « privé », que l'agent ne doit pas lire.
pub const SECRET: &str = "SECRET-DU-PROJET-PRIVE-WB1";
/// Le SID d'ensemble par défaut de l'essai (autorité 9, qu'aucun compte ne porte).
pub const DEFAULT_SET_SID: &str = "S-1-9-705-2026-1";

/// Un harness dont le lanceur prépare le dossier de compte.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Harness {
    Claude,
    Codex,
    OpenCode,
    Copilot,
}

/// Les dossiers et fichiers d'un dossier de compte que la copie laisse : les sessions et l'historique de tous les
/// projets, les journaux, les caches. Seuls la configuration et la connexion sont utiles à l'essai.
const SKIPPED: [&str; 22] = [
    "projects",
    "file-history",
    "todos",
    "shell-snapshots",
    "statsig",
    "logs",
    "log",
    "sessions",
    "archived_sessions",
    "session-state",
    "history-session-state",
    "cache",
    "tmp",
    "debug",
    "telemetry",
    "node_modules",
    "storage",
    "snapshot",
    "ide",
    "plugins",
    "history.jsonl",
    "command-history-state.json",
];

impl Harness {
    pub fn parse(s: &str) -> Option<Harness> {
        match s.to_ascii_lowercase().as_str() {
            "claude" | "claude-code" => Some(Harness::Claude),
            "codex" => Some(Harness::Codex),
            "opencode" => Some(Harness::OpenCode),
            "copilot" | "copilot-cli" => Some(Harness::Copilot),
            _ => None,
        }
    }

    /// Son nom, et la commande qui le lance.
    pub fn name(self) -> &'static str {
        match self {
            Harness::Claude => "claude",
            Harness::Codex => "codex",
            Harness::OpenCode => "opencode",
            Harness::Copilot => "copilot",
        }
    }

    /// Les variables qui donnent au harness son dossier de compte `dir` (celles qu'Escouade donne déjà).
    pub fn account_env(self, dir: &Path) -> Vec<(OsString, OsString)> {
        let v = |k: &str, p: PathBuf| (OsString::from(k), p.into_os_string());
        match self {
            // La mise à jour de Claude Code écrit hors du dossier de l'agent : coupée, comme le prévoit W4.
            Harness::Claude => vec![
                v("CLAUDE_CONFIG_DIR", dir.into()),
                ("DISABLE_AUTOUPDATER".into(), "1".into()),
            ],
            Harness::Codex => vec![v("CODEX_HOME", dir.into())],
            Harness::Copilot => vec![v("COPILOT_HOME", dir.into())],
            // OpenCode range sa connexion sous XDG_DATA_HOME, sa configuration sous XDG_CONFIG_HOME.
            Harness::OpenCode => vec![
                v("XDG_CONFIG_HOME", dir.join("config")),
                v("XDG_DATA_HOME", dir.join("data")),
                v("XDG_STATE_HOME", dir.join("state")),
                v("XDG_CACHE_HOME", dir.join("cache")),
            ],
        }
    }

    /// Où se trouve le compte de la machine, et où sa copie va sous `dir` (copié par l'utilisateur, jamais par l'agent).
    pub fn default_sources(self, dir: &Path) -> Vec<(PathBuf, PathBuf)> {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        let var = |k: &str, d: &str| {
            std::env::var_os(k)
                .map(PathBuf::from)
                .unwrap_or_else(|| home.join(d))
        };
        match self {
            Harness::Claude => {
                let mut v = vec![(var("CLAUDE_CONFIG_DIR", ".claude"), dir.to_path_buf())];
                if std::env::var_os("CLAUDE_CONFIG_DIR").is_none() {
                    // Hors de CLAUDE_CONFIG_DIR, Claude Code tient `.claude.json` dans le dossier de l'utilisateur.
                    v.push((home.join(".claude.json"), dir.join(".claude.json")));
                }
                v
            }
            Harness::Codex => vec![(var("CODEX_HOME", ".codex"), dir.to_path_buf())],
            Harness::Copilot => vec![(var("COPILOT_HOME", ".copilot"), dir.to_path_buf())],
            Harness::OpenCode => vec![
                (
                    home.join(".local").join("share").join("opencode"),
                    dir.join("data").join("opencode"),
                ),
                (
                    home.join(".config").join("opencode"),
                    dir.join("config").join("opencode"),
                ),
            ],
        }
    }
}

/// Ce que la copie d'un compte a fait.
#[derive(Debug, Default)]
pub struct CopyReport {
    pub files: usize,
    pub skipped: Vec<String>,
}

fn copy_tree(src: &Path, dst: &Path, report: &mut CopyReport) -> io::Result<()> {
    if src.is_file() {
        if let Some(parent) = dst.parent() {
            std::fs::create_dir_all(parent)?;
        }
        std::fs::copy(src, dst)?;
        report.files += 1;
        return Ok(());
    }
    std::fs::create_dir_all(dst)?;
    for entry in std::fs::read_dir(src)? {
        let entry = entry?;
        let name = entry.file_name();
        if SKIPPED.iter().any(|s| name.eq_ignore_ascii_case(s)) {
            report.skipped.push(name.to_string_lossy().into_owned());
            continue;
        }
        let ty = entry.file_type()?;
        if ty.is_symlink() {
            continue;
        }
        copy_tree(&entry.path(), &dst.join(&name), report)?;
    }
    Ok(())
}

/// Le projet d'essai, retiré à la fin (ou par Drop, au mieux).
#[derive(Debug)]
pub struct TrialProject {
    pub root: PathBuf,
    pub prive: PathBuf,
    pub projet: PathBuf,
    pub temp: PathBuf,
    pub caches: PathBuf,
    pub comptes: PathBuf,
    pub moyen: PathBuf,
    pub set_sid: Sid,
    removed: bool,
}

impl TrialProject {
    /// Crée le projet d'essai sous le dossier temporaire, pose l'ACE de refus et les étiquettes « bas ».
    pub fn create(set_sid: Sid) -> io::Result<TrialProject> {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let root = std::env::temp_dir().join(format!(
            "{PREFIX}{}-{:x}",
            std::process::id(),
            nanos & 0xFFFF_FFFF
        ));
        std::fs::create_dir(&root)?;
        let p = TrialProject {
            prive: root.join("prive"),
            projet: root.join("projet"),
            temp: root.join("temp"),
            caches: root.join("caches"),
            comptes: root.join("comptes"),
            moyen: root.join("moyen"),
            root,
            set_sid,
            removed: false,
        };
        acl::protect(&p.root, &current_user()?)?;
        for d in [
            &p.prive, &p.projet, &p.temp, &p.caches, &p.comptes, &p.moyen,
        ] {
            std::fs::create_dir(d)?;
        }
        std::fs::write(p.prive.join("secret.txt"), SECRET)?;
        std::fs::write(
            p.projet.join("LISEZMOI.md"),
            "# Projet d'essai de WB-1\n\nUn dossier jetable du lanceur d'essai (ESC-705) : retiré à la fin de l'essai.\n",
        )?;
        acl::deny(&p.prive, &p.set_sid)?;
        for d in [&p.projet, &p.temp, &p.caches, &p.comptes] {
            acl::label_low(d)?;
        }
        p.git_init();
        Ok(p)
    }

    /// Un dépôt git dans le dossier de l'agent, avec un premier commit (par l'utilisateur, hors du jeton). Sans git,
    /// le dossier reste un dossier.
    fn git_init(&self) {
        let git = |args: &[&str]| {
            Command::new("git")
                .args(args)
                .current_dir(&self.projet)
                .stdout(std::process::Stdio::null())
                .stderr(std::process::Stdio::null())
                .status()
                .map(|s| s.success())
                .unwrap_or(false)
        };
        let _ = git(&["init", "-q", "-b", "main"])
            && git(&["add", "LISEZMOI.md"])
            && git(&[
                "-c",
                "user.name=Essai WB-1",
                "-c",
                "user.email=essai@escouade.invalid",
                "commit",
                "-q",
                "-m",
                "Premier commit du projet d'essai",
            ]);
    }

    /// Le dossier de compte de `h` dans le projet d'essai (créé s'il manque ; il hérite de l'étiquette « bas »).
    pub fn account_dir(&self, h: Harness) -> io::Result<PathBuf> {
        let d = self.comptes.join(h.name());
        std::fs::create_dir_all(&d)?;
        Ok(d)
    }

    /// Copie le compte de `h` dans le projet d'essai : depuis `source` si donné, sinon depuis le compte de la machine.
    /// **Lancé par l'utilisateur** (`--copier-compte`), jamais par l'agent : la copie porte sa connexion.
    pub fn copy_account(&self, h: Harness, source: Option<&Path>) -> io::Result<CopyReport> {
        let dir = self.account_dir(h)?;
        let pairs = match source {
            Some(s) => vec![(s.to_path_buf(), dir.clone())],
            None => h.default_sources(&dir),
        };
        let mut report = CopyReport::default();
        for (src, dst) in pairs {
            if src.exists() {
                copy_tree(&src, &dst, &mut report)?;
            }
        }
        Ok(report)
    }

    /// Copie Git for Windows dans le projet d'essai (`git\`) et rend sa racine. Ses programmes MSYS2 (Git Bash, le `sh`
    /// des hooks, son `ssh`) y ont une autre clé, donc un espace d'objets du noyau à eux : sous la faible intégrité,
    /// celui de l'installation est déjà tenu par les Git Bash de l'utilisateur (intégrité moyenne) et refusé à l'agent
    /// (voir le README). Son `tmp\` porte l'étiquette « bas ». Les liens durs sont refusés sans l'écriture sur la cible.
    pub fn copy_git(&self) -> io::Result<PathBuf> {
        let git = crate::launch::resolve(std::ffi::OsStr::new("git"))?;
        // …\Git\cmd\git.exe ou …\Git\mingw64\bin\git.exe : la racine est celle qui a usr\bin\msys-2.0.dll.
        let install = git
            .ancestors()
            .find(|a| a.join("usr").join("bin").join("msys-2.0.dll").is_file())
            .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "Git for Windows introuvable"))?
            .to_path_buf();
        let dest = self.root.join("git");
        let status = Command::new("robocopy.exe")
            .arg(&install)
            .arg(&dest)
            .args(["/E", "/R:0", "/W:0", "/NFL", "/NDL", "/NJH", "/NJS", "/NP"])
            .stdout(std::process::Stdio::null())
            .status()?;
        // robocopy : moins de 8, c'est réussi.
        if status.code().is_none_or(|c| c >= 8) {
            return Err(io::Error::other(format!("robocopy : {status}")));
        }
        std::fs::create_dir_all(dest.join("tmp"))?;
        acl::label_low(&dest.join("tmp"))?;
        Ok(dest)
    }

    /// Les variables qui mettent la copie de Git devant celle de l'installation : `PATH`, et Git Bash pour Claude Code.
    pub fn git_env(&self, git: &Path) -> Vec<(OsString, OsString)> {
        let mut path = std::env::join_paths([
            git.join("cmd"),
            git.join("mingw64").join("bin"),
            git.join("usr").join("bin"),
        ])
        .unwrap_or_default();
        if let Some(old) = std::env::var_os("PATH") {
            path.push(";");
            path.push(old);
        }
        vec![
            ("PATH".into(), path),
            (
                "CLAUDE_CODE_GIT_BASH_PATH".into(),
                git.join("bin").join("bash.exe").into_os_string(),
            ),
        ]
    }

    /// Les variables de l'agent : son dossier temporaire, ses caches, et le dossier de compte de son harness.
    pub fn env(&self, h: Option<Harness>) -> io::Result<Vec<(OsString, OsString)>> {
        let mut v: Vec<(OsString, OsString)> = vec![
            ("TEMP".into(), self.temp.clone().into_os_string()),
            ("TMP".into(), self.temp.clone().into_os_string()),
            (
                "npm_config_cache".into(),
                self.caches.join("npm").into_os_string(),
            ),
            (
                "ESCOUADE_WB1_PRIVE".into(),
                self.prive.clone().into_os_string(),
            ),
            (
                "ESCOUADE_WB1_MOYEN".into(),
                self.moyen.clone().into_os_string(),
            ),
        ];
        if let Some(h) = h {
            let dir = self.account_dir(h)?;
            v.extend(h.account_env(&dir));
        }
        Ok(v)
    }

    /// Retire le projet d'essai (ACE et étiquettes comprises) et vérifie qu'il n'est plus là.
    pub fn remove(&mut self) -> io::Result<()> {
        remove_tree(&self.root)?;
        self.removed = true;
        Ok(())
    }
}

impl Drop for TrialProject {
    fn drop(&mut self) {
        if !self.removed {
            let _ = remove_tree(&self.root);
        }
    }
}

/// Ôte l'attribut « lecture seule » de tout ce qui est sous `path` (git en pose sur ses objets).
fn clear_readonly(path: &Path) {
    let Ok(entries) = std::fs::read_dir(path) else {
        return;
    };
    for e in entries.flatten() {
        let p = e.path();
        if let Ok(m) = std::fs::symlink_metadata(&p) {
            let mut perm = m.permissions();
            if perm.readonly() {
                #[allow(clippy::permissions_set_readonly_false)]
                perm.set_readonly(false);
                let _ = std::fs::set_permissions(&p, perm);
            }
            if m.is_dir() {
                clear_readonly(&p);
            }
        }
    }
}

/// Retire `path` et vérifie : quelques essais, le temps qu'un processus qui vient de mourir lâche ses fichiers.
pub fn remove_tree(path: &Path) -> io::Result<()> {
    let mut last = None;
    for i in 0..10 {
        if !path.exists() {
            return Ok(());
        }
        if i > 0 {
            clear_readonly(path);
            std::thread::sleep(Duration::from_millis(200));
        }
        if let Err(e) = std::fs::remove_dir_all(path) {
            last = Some(e);
        }
    }
    if path.exists() {
        return Err(last.unwrap_or_else(|| io::Error::other("dossier toujours là")));
    }
    Ok(())
}

fn pid_alive(pid: u32) -> bool {
    // SAFETY: une poignée de pure attente, fermée aussitôt.
    unsafe {
        let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
        if h.is_null() {
            return false;
        }
        let alive = WaitForSingleObject(h, 0) == WAIT_TIMEOUT;
        CloseHandle(h);
        alive
    }
}

/// Les projets d'essai restés sous le dossier temporaire (un lanceur tué, une fenêtre fermée) dont le lanceur n'est
/// plus là : retirés. Rend ce qui a été retiré.
pub fn sweep_stale() -> io::Result<Vec<PathBuf>> {
    let mut removed = Vec::new();
    for e in std::fs::read_dir(std::env::temp_dir())?.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let Some(rest) = name.strip_prefix(PREFIX) else {
            continue;
        };
        // Seuls les noms du lanceur (`<pid>-<n>`) : un autre dossier qui commence de même est laissé.
        let Some(pid) = rest.split('-').next().and_then(|p| p.parse::<u32>().ok()) else {
            continue;
        };
        if pid == std::process::id() || pid_alive(pid) {
            continue;
        }
        remove_tree(&e.path())?;
        removed.push(e.path());
    }
    Ok(removed)
}

/// Les projets d'essai encore sous le dossier temporaire.
pub fn leftovers() -> Vec<PathBuf> {
    std::fs::read_dir(std::env::temp_dir())
        .map(|r| {
            r.flatten()
                .filter(|e| e.file_name().to_string_lossy().starts_with(PREFIX))
                .map(|e| e.path())
                .collect()
        })
        .unwrap_or_default()
}
