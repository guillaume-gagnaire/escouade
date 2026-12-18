//! « Projet privé » sous Windows natif, la barrière (WB-3, ESC-709 ; `docs/WINDOWS-ISOLATION.md` § 5.2 à 5.4) : ce
//! qu'Escouade pose sur le disque pour qu'un agent clôturé, lancé sous le jeton restreint à faible intégrité de son
//! ensemble (WB-2), ne touche pas aux autres projets.
//!
//! - **Les SID d'ensemble** (`set_sid`) : un par projet privé, `S-1-9-1163084612-1-<empreinte de son id>`, et un pour
//!   les agents des projets qui ne le sont pas (`PUBLIC_SID`). L'autorité 9 (« gestionnaire de ressources ») : aucun
//!   compte ne les porte, ils n'existent que dans les jetons des agents. `1163084612` est « ESCD » : ce qui en porte
//!   un est d'Escouade.
//! - **La liste de la barrière** (`derive`) : la clôture d'aujourd'hui (`fence::raw`), moins ce que le harness tient
//!   lui-même pour tous les projets (`.claude.json`, `history.jsonl`, `file-history`, `todos` de Claude Code ;
//!   `sessions`, `history.jsonl` de Codex… : ils restent un garde-fou), avec le dossier d'Escouade refusé à sa façon :
//!   ses fichiers (`state.json`, les jetons, `app.log`) par une règle que reçoit chaque fichier qui y naît (un état
//!   réécrit par un renommage la garde), chacun de ses dossiers (les conversations, les journaux, ce registre) en
//!   entier, sauf ceux qui sont rangés par propriétaire (les fichiers joints, les tickets, les dossiers temporaires des
//!   agents) et les dossiers de comptes des harness ; le fichier de réglages de l'agent et sa config MCP lui restent
//!   lisibles par une règle à eux (`Barrier::readable`).
//! - **Où il écrit** (W4) : l'étiquette « bas » sur son dossier et ses worktrees, son dossier temporaire
//!   (`<données>/agent-temp/<agent>`) et le dossier du compte de son harness ; jamais le dossier de l'utilisateur ni ses
//!   caches (`low_refusal`).
//! - **Quand elle ne peut pas tenir** (W3, `Refusal`) : un volume sans ACL, un partage réseau, une règle que Windows
//!   refuse, un dossier d'un autre propriétaire : l'agent n'est pas lancé, et la raison dit le dossier et le geste.
//!
//! Ce qui est posé est écrit dans un registre (`Register`, `DataDir::barrier_register`) pour être retiré (WB-5). La
//! pose elle-même, par l'API de Windows (`icacls` refuse un SID qu'il ne sait pas nommer), est dans `win` ; le reste
//! est pur, et se teste sur les trois systèmes.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

use crate::fence::{entries, key_of, mixed, mixed_db, under, Ground, DATA_KEPT};
use escouade_winfence::config::SET_AUTHORITY_PREFIX;

#[cfg(windows)]
pub mod win;

#[cfg(test)]
mod tests;

#[cfg(all(test, windows))]
mod retire_tests;

/// « ESCD » : la première sous-autorité des SID d'Escouade.
pub const SID_TAG: u32 = 0x4553_4344;

/// Le SID des agents des projets qui ne sont pas privés : un seul ensemble.
pub const PUBLIC_SID: &str = "S-1-9-1163084612-0";

/// Le SID de l'ensemble d'un agent du projet `project_id` : celui du projet s'il est privé (quatre mots de l'empreinte
/// SHA-256 de son id, la même sur chaque poste et à chaque version), le SID public sinon.
pub fn set_sid(project_id: &str, private: bool) -> String {
    if !private {
        return PUBLIC_SID.to_string();
    }
    let d = Sha256::digest(format!("escouade/projet-prive/{project_id}").as_bytes());
    let word = |i: usize| u32::from_be_bytes([d[i], d[i + 1], d[i + 2], d[i + 3]]);
    format!(
        "{SET_AUTHORITY_PREFIX}{SID_TAG}-1-{}-{}-{}-{}",
        word(0),
        word(4),
        word(8),
        word(12)
    )
}

/// Si `sid` est un SID d'ensemble qu'Escouade dérive (`set_sid`) : un SID d'ensemble pour le lanceur
/// (`escouade_winfence::config::is_set_sid`, `S-1-9-…`), et l'un des siens.
pub fn is_set_sid(sid: &str) -> bool {
    escouade_winfence::config::is_set_sid(sid)
        && (sid == PUBLIC_SID || sid.starts_with(&format!("{SET_AUTHORITY_PREFIX}{SID_TAG}-1-")))
}

/// Ce que la règle de refus d'un chemin couvre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Scope {
    /// Le chemin et tout ce qui est dessous, qui y naîtra aussi (héritée : `OICI`).
    Tree,
    /// Les fichiers qui sont directement dans le dossier, et ceux qui y naîtront (`OI`, `NP`, `IO`) : ni le dossier
    /// lui-même, ni ses sous-dossiers. Le dossier d'Escouade, dont l'agent traverse les dossiers qui lui sont permis.
    Files,
}

/// Un chemin refusé à l'ensemble.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Deny {
    pub path: PathBuf,
    pub scope: Scope,
    /// Créé s'il manque, pour que la règle soit là avant lui (le dossier du registre).
    pub make: bool,
}

/// Ce que tient un agent, que la barrière lui laisse : de quoi la dériver (`derive`).
#[derive(Debug, Clone, Default)]
pub struct Places {
    /// Le SID de son ensemble (`set_sid`).
    pub sid: String,
    /// Son dossier et ses worktrees : jamais refusés, étiquetés « bas ».
    pub folders: Vec<PathBuf>,
    /// Son dossier temporaire (`DataDir::agent_temp`), étiqueté « bas ».
    pub temp: Option<PathBuf>,
    /// Le dossier du compte de son harness (`CLAUDE_CONFIG_DIR`, `CODEX_HOME`…), étiqueté « bas ».
    pub harness_homes: Vec<PathBuf>,
    /// Ce qu'il lit dans un dossier refusé : son fichier de réglages (`DataDir::fence_settings`), sa config MCP
    /// (`DataDir::mcp_agent_config`), le fichier des hooks de sa vue terminal.
    pub readable: Vec<PathBuf>,
    /// What serves other sets only: the accounts reserved to their projects, and the harness folder of each of their
    /// agents (`DataDir::agent_home`). Refused whole, the same for the whole set.
    pub elsewhere: Vec<PathBuf>,
    /// Ce qu'il lit sans l'écrire dans ses dossiers « bas » (`git_kept`) : ce par quoi git lancerait un programme d'après
    /// le dépôt (sa configuration, ses hooks…) ou lirait les objets d'un autre dépôt (`objects/info`).
    pub kept: Vec<PathBuf>,
}

/// La barrière d'un agent : ce qu'Escouade pose pour son ensemble. Vide sans projet privé.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Barrier {
    /// Le SID de l'ensemble.
    pub sid: String,
    /// Les chemins refusés à l'ensemble (une ACE de refus héritée, et `OWNER RIGHTS` : voir `win`).
    pub deny: Vec<Deny>,
    /// Les fichiers d'un dossier refusé que l'ensemble lit : une ACE d'accès en lecture à eux, avant celles héritées.
    pub readable: Vec<PathBuf>,
    /// Les dossiers étiquetés « bas » : où l'agent écrit.
    pub low: Vec<PathBuf>,
    /// Ce qui reste refusé en écriture à l'ensemble sous un dossier « bas » (`Places::kept`) : une règle explicite sur
    /// lui (écrire, effacer, changer ses droits) et sur son dossier (en effacer un enfant), jamais l'héritage seul.
    pub kept: Vec<PathBuf>,
}

impl Barrier {
    pub fn is_empty(&self) -> bool {
        self.deny.is_empty()
            && self.low.is_empty()
            && self.readable.is_empty()
            && self.kept.is_empty()
    }

    /// Si `path` est refusé à l'ensemble par cette barrière (sans compter `readable`).
    pub fn refuses(&self, path: &Path) -> bool {
        let key = key_of(path);
        self.deny.iter().any(|d| {
            let root = key_of(&d.path);
            match d.scope {
                Scope::Tree => under(&key, &root),
                Scope::Files => path.parent().is_some_and(|p| key_of(p) == root) && !path.is_dir(),
            }
        })
    }
}

/// Pourquoi la barrière ne peut pas tenir sur un chemin (W3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reason {
    /// Un volume dont le système de fichiers ne garde pas d'ACL (FAT32, exFAT…).
    NoAcl { fs: String },
    /// Un partage réseau : son serveur juge l'accès avec le jeton réseau de l'utilisateur, sans le SID de l'ensemble.
    Remote,
    /// Un dossier dont le propriétaire est un autre compte que l'utilisateur.
    OtherOwner { owner: String },
    /// Un dossier dont le propriétaire est le groupe Administrateurs (`ADMINS`, créé depuis une fenêtre élevée),
    /// qu'Escouade ne peut pas accepter (ESC-82) : `active` false, le groupe n'est pas actif dans son jeton (elle ne
    /// tourne pas en administrateur) ; true, il l'est, mais Escouade relancée sans élévation ne pourrait pas retirer
    /// sa règle.
    AdminsOwner { active: bool },
    /// Windows refuse la règle, ou elle ne tient pas une fois posée (vérifié).
    AceRefused { error: String },
    /// Le dossier de l'utilisateur, un de ses caches, la racine d'un volume ou un dossier du système : jamais
    /// étiqueté « bas » ni refusé en entier.
    TooWide,
    /// Le dossier d'un harness de l'utilisateur, qu'il lance aussi hors d'Escouade (`Guard::user_harness`) : jamais
    /// étiqueté « bas ».
    UserHarness,
    /// Le volume n'a pas pu être lu.
    Unreadable { error: String },
}

/// Un refus de la barrière : l'agent n'est pas lancé (W3), et le message dit le dossier, la raison et le geste.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Refusal {
    pub path: PathBuf,
    pub reason: Reason,
}

impl Refusal {
    pub fn new(path: impl Into<PathBuf>, reason: Reason) -> Self {
        Refusal {
            path: path.into(),
            reason,
        }
    }

    /// Le message du refus, dans la langue `lang`.
    pub fn message_in(&self, lang: crate::i18n::Lang) -> String {
        let path = self.path.display().to_string();
        let why = match &self.reason {
            Reason::NoAcl { fs } => tr_in!(
                lang,
                "son volume ({}) ne garde pas de droits d’accès",
                "its volume ({}) keeps no access rights",
                fs
            ),
            Reason::Remote => tr_in!(lang, "c’est un partage réseau", "it is a network share"),
            Reason::OtherOwner { owner } => tr_in!(
                lang,
                "il appartient à un autre compte ({})",
                "it belongs to another account ({})",
                owner
            ),
            Reason::AdminsOwner { active: false } => tr_in!(
                lang,
                "son propriétaire est le groupe Administrateurs (il a été créé depuis une fenêtre en administrateur), pas ton compte, et Escouade ne tourne pas en administrateur",
                "its owner is the Administrators group (it was created from a window run as administrator), not your account, and Escouade isn’t running as administrator"
            ),
            Reason::AdminsOwner { active: true } => tr_in!(
                lang,
                "son propriétaire est le groupe Administrateurs (il a été créé depuis une fenêtre en administrateur), pas ton compte, et Escouade, relancée sans être administrateur, ne pourrait pas en retirer la règle",
                "its owner is the Administrators group (it was created from a window run as administrator), not your account, and Escouade, started again without being administrator, couldn’t take the rule off"
            ),
            Reason::AceRefused { error } => tr_in!(
                lang,
                "Windows refuse d’y poser la règle ({})",
                "Windows refuses to set the rule there ({})",
                error
            ),
            Reason::TooWide => tr_in!(
                lang,
                "c’est ton dossier personnel, un de ses caches, la racine d’un volume ou un dossier du système",
                "it is your home folder, one of its caches, the root of a volume or a folder of the system"
            ),
            Reason::UserHarness => tr_in!(
                lang,
                "c’est le dossier de ton propre harness, que tu lances aussi hors d’Escouade : un agent pourrait y écrire ce qu’il lancerait hors de la barrière",
                "it is your own harness’s folder, which you also run outside Escouade: an agent could write there what it would run outside the barrier"
            ),
            Reason::Unreadable { error } => tr_in!(
                lang,
                "son volume ne se lit pas ({})",
                "its volume can’t be read ({})",
                error
            ),
        };
        let gesture = match &self.reason {
            Reason::OtherOwner { .. } => tr_in!(
                lang,
                "Prends-en la propriété (Propriétés › Sécurité › Avancé), ou retire « Projet privé ».",
                "Take ownership of it (Properties › Security › Advanced), or turn “Private project” off."
            ),
            Reason::AdminsOwner { .. } => tr_in!(
                lang,
                "« Prendre la propriété » (sous « Ses fichiers » du projet) te le rend, ou retire « Projet privé ».",
                "“Take ownership” (under the project’s “Its files”) gives it back to you, or turn “Private project” off."
            ),
            Reason::TooWide => tr_in!(
                lang,
                "Range le projet dans un dossier à lui, ou retire « Projet privé ».",
                "Keep the project in a folder of its own, or turn “Private project” off."
            ),
            Reason::UserHarness => tr_in!(
                lang,
                "Donne à l’agent un compte d’Escouade (Réglages › Comptes), ou retire « Projet privé ».",
                "Give the agent an Escouade account (Settings › Accounts), or turn “Private project” off."
            ),
            _ => tr_in!(
                lang,
                "Déplace le projet sur un volume NTFS, ou retire « Projet privé ».",
                "Move the project to an NTFS volume, or turn “Private project” off."
            ),
        };
        tr_in!(
            lang,
            "La barrière de « Projet privé » ne peut pas tenir sur {} : {}. L’agent n’est pas lancé. {}",
            "The “Private project” barrier can’t hold on {}: {}. The agent isn’t started. {}",
            path,
            why,
            gesture
        )
    }

    /// Le message du refus, dans la langue de l'interface.
    pub fn message(&self) -> String {
        self.message_in(crate::i18n::ui())
    }
}

impl std::fmt::Display for Refusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message())
    }
}

impl std::error::Error for Refusal {}

/// `BUILTIN\Administrators` : le propriétaire de ce qu'une fenêtre élevée crée (ESC-82).
pub const ADMINS: &str = "S-1-5-32-544";

/// W3, le propriétaire (ESC-82, `docs/WINDOWS-ISOLATION.md` § 5.10) : None si la règle d'un chemin dont `owner` est le
/// propriétaire est à l'utilisateur `user` de poser et de retirer. Son propriétaire est l'utilisateur ; ou le groupe
/// Administrateurs, quand ce groupe est actif dans le jeton d'Escouade (`admins_active`) et que le jeton filtré du même
/// utilisateur, celui d'une Escouade lancée sans élévation et du désinstalleur, pourra retirer la règle (`undoable`).
/// Pour un agent, ce propriétaire ne change rien : la liste restrictive de son jeton ne porte jamais ce groupe.
/// `owner` vide : illisible.
pub fn owner_reason(
    owner: &str,
    user: &str,
    admins_active: bool,
    undoable: bool,
) -> Option<Reason> {
    if !owner.is_empty() && owner == user {
        return None;
    }
    if owner == ADMINS {
        return (!(admins_active && undoable)).then_some(Reason::AdminsOwner {
            active: admins_active,
        });
    }
    Some(Reason::OtherOwner {
        owner: owner.to_string(),
    })
}

/// Ce que dit un volume de la barrière (W3) : `remote`, un partage réseau ; `persistent_acls`, son système de fichiers
/// garde des ACL (`FILE_PERSISTENT_ACLS`) ; `fs`, son nom (NTFS, FAT32, exFAT…). None : elle y tient.
pub fn volume_reason(remote: bool, persistent_acls: bool, fs: &str) -> Option<Reason> {
    if remote {
        Some(Reason::Remote)
    } else if !persistent_acls {
        Some(Reason::NoAcl { fs: fs.to_string() })
    } else {
        None
    }
}

/// Les caches et les dossiers de programmes de l'utilisateur, sous son dossier personnel, que la barrière n'étiquette
/// jamais « bas » (W4) : eux, et ce qui est dessous. Un dossier « bas » s'ouvre en écriture à tout processus de faible
/// intégrité du poste ; un programme que l'utilisateur lance de là (`npm` global, `cargo install`, `claude.exe` de
/// `.local/bin`) tournerait en intégrité moyenne avec ce qu'un agent y aurait écrit.
const USER_CACHES: [&str; 14] = [
    "AppData",
    ".cache",
    ".npm",
    ".cargo",
    ".rustup",
    ".gradle",
    ".m2",
    ".nuget",
    ".pnpm-store",
    ".bun",
    ".deno",
    "go",
    "scoop",
    ".local/bin",
];

/// Ce que la barrière n'étiquette jamais « bas » ni ne refuse en entier, hors du dossier d'Escouade.
#[derive(Debug, Clone, Default)]
pub struct Guard {
    /// Le dossier de l'utilisateur.
    pub home: PathBuf,
    /// Les dossiers du système (`Windows`, `Program Files`…) et ceux du `PATH` de l'utilisateur : un programme qu'il
    /// lance de là ne doit pas venir d'un agent.
    pub system: Vec<PathBuf>,
    /// Les dossiers de ses propres harness (`~/.claude`, `~/.codex`, `~/.copilot`, la config d'OpenCode), qu'il lance
    /// aussi hors d'Escouade : « bas », un agent y écrirait un hook ou un serveur MCP que son harness lancerait hors de
    /// la barrière. Un agent clôturé prend un compte d'Escouade (`<données>/claude/<nom>`…).
    pub user_harness: Vec<PathBuf>,
}

/// Pourquoi `path` ne peut pas être étiqueté « bas », ou None (voir `Guard`). `data_root` : le dossier d'Escouade, dont
/// ce qui est dessous est permis (le dossier temporaire et les comptes des agents), lui et ce qui est au-dessus non.
pub fn low_refusal(path: &Path, data_root: &Path, guard: &Guard) -> Option<Reason> {
    let key = key_of(path);
    let data_key = key_of(data_root);
    if under(&data_key, &key) {
        return Some(Reason::TooWide);
    }
    if under(&key, &data_key) {
        return None;
    }
    if guard.user_harness.iter().any(|h| under(&key, &key_of(h))) {
        return Some(Reason::UserHarness);
    }
    let too_wide = is_root(path)
        // Le dossier de l'utilisateur, et ce qui est au-dessus.
        || under(&key_of(&guard.home), &key)
        || USER_CACHES
            .iter()
            .any(|c| under(&key, &key_of(&guard.home.join(c))))
        || guard.system.iter().any(|s| under(&key, &key_of(s)));
    too_wide.then_some(Reason::TooWide)
}

/// Si `path` est la racine d'un volume (`C:\`, `\\serveur\partage\`, `/`).
fn is_root(path: &Path) -> bool {
    path.parent().is_none()
}

/// La barrière d'un agent de `g.own`, de l'ensemble `p.sid` : la clôture (`fence::raw`) prise à part (voir le haut du
/// module). Vide sans projet privé. Un refus quand un chemin à étiqueter est gardé (`low_refusal`), ou quand un chemin
/// à refuser est trop large (la racine d'un volume, le dossier de l'utilisateur).
pub fn derive(g: &Ground, p: &Places, guard: &Guard) -> Result<Barrier, Refusal> {
    derive_with(g, p, guard, true)
}

/// `derive` sans refus : ce que la barrière d'un agent tiendrait, ce qu'elle ne peut pas tenir laissé de côté (un
/// chemin trop large, un dossier à ne pas étiqueter). De quoi dire ce que le registre doit garder (`Wanted`, WB-5) :
/// un agent sur le compte de l'utilisateur, qui ne se lance pas sous la barrière, garde tout de même la règle posée
/// pour son ensemble sur les autres projets.
pub fn derive_lenient(g: &Ground, p: &Places, guard: &Guard) -> Barrier {
    derive_with(g, p, guard, false).unwrap_or_default()
}

fn derive_with(g: &Ground, p: &Places, guard: &Guard, strict: bool) -> Result<Barrier, Refusal> {
    let home = guard.home.as_path();
    let raw = crate::fence::raw(g);
    if raw.is_empty() {
        return Ok(Barrier::default());
    }
    let data = &g.data_root;
    let data_key = key_of(data);

    // Ce que le harness tient lui-même pour tous les projets : un garde-fou seulement.
    let mut held: Vec<String> = g.files.iter().map(|f| key_of(f)).collect();
    for h in &g.homes {
        held.extend(mixed(h.kind).iter().map(|n| key_of(&h.dir.join(n))));
        held.extend(
            entries(&h.dir)
                .into_iter()
                .filter(|n| mixed_db(h.kind, n))
                .map(|n| key_of(&h.dir.join(n))),
        );
    }

    // Ce que l'agent tient : jamais refusé, ni rien au-dessus.
    let own: Vec<String> = p
        .folders
        .iter()
        .chain(p.temp.iter())
        .chain(p.harness_homes.iter())
        .map(|f| key_of(f))
        .collect();
    let holds = |key: &str| own.iter().any(|o| under(o, key));

    let mut deny: Vec<Deny> = Vec::new();
    for path in raw {
        let key = key_of(&path);
        // Le dossier d'Escouade a sa propre règle, plus bas.
        let in_data_root = path.parent().is_some_and(|d| key_of(d) == data_key);
        if in_data_root
            && !path
                .file_name()
                .is_some_and(|n| DATA_KEPT.iter().any(|k| n == *k))
        {
            continue;
        }
        if held.iter().any(|h| under(&key, h)) || holds(&key) {
            continue;
        }
        if key == data_key || is_root(&path) || under(&key_of(home), &key) {
            if !strict {
                continue;
            }
            return Err(Refusal::new(path, Reason::TooWide));
        }
        deny.push(Deny {
            path,
            scope: Scope::Tree,
            make: false,
        });
    }

    // The accounts and the harness folders of the other sets, which the folder that holds them (left, it holds this
    // agent's) does not refuse: their sessions, their sign-in, and the hooks their harness would run.
    for path in &p.elsewhere {
        let key = key_of(path);
        if holds(&key) || key == data_key || is_root(path) || under(&key_of(home), &key) {
            continue;
        }
        deny.push(Deny {
            path: path.clone(),
            scope: Scope::Tree,
            make: false,
        });
    }

    // Le dossier d'Escouade : ses fichiers, et chacun de ses dossiers, sauf ceux qui sont rangés par propriétaire
    // (leurs entrées des autres ensembles viennent de la clôture) et ceux qui tiennent les comptes des harness.
    deny.push(Deny {
        path: data.clone(),
        scope: Scope::Files,
        make: false,
    });
    let homes: Vec<String> = g
        .homes
        .iter()
        .map(|h| &h.dir)
        .chain(p.harness_homes.iter())
        .map(|d| key_of(d))
        .collect();
    let register = crate::paths::DataDir::new(data.clone()).barrier_register();
    let register_dir = register.parent().map(Path::to_path_buf);
    let mut names = entries(data);
    if let Some(n) = register_dir.as_ref().and_then(|d| d.file_name()) {
        names.push(n.to_string_lossy().into_owned());
    }
    names.sort();
    names.dedup();
    for name in names {
        let dir = data.join(&name);
        let is_register = register_dir.as_ref().is_some_and(|r| *r == dir);
        if !is_register && !dir.is_dir() {
            continue;
        }
        let key = key_of(&dir);
        if DATA_KEPT.contains(&name.as_str()) || homes.iter().any(|h| under(h, &key)) || holds(&key)
        {
            continue;
        }
        deny.push(Deny {
            path: dir,
            scope: Scope::Tree,
            make: is_register,
        });
    }

    // Chaque chemin une fois, ceux sous un autre refusé en entier laissés (refusés avec lui).
    let trees: Vec<String> = deny
        .iter()
        .filter(|d| d.scope == Scope::Tree)
        .map(|d| key_of(&d.path))
        .collect();
    let mut seen: Vec<(String, Scope)> = Vec::new();
    deny.retain(|d| {
        let key = key_of(&d.path);
        if seen.iter().any(|(k, s)| *k == key && *s == d.scope) {
            return false;
        }
        seen.push((key.clone(), d.scope));
        d.scope == Scope::Files || !trees.iter().any(|t| *t != key && under(&key, t))
    });

    let mut barrier = Barrier {
        sid: p.sid.clone(),
        deny,
        readable: Vec::new(),
        low: Vec::new(),
        kept: Vec::new(),
    };
    barrier.readable = p
        .readable
        .iter()
        .filter(|r| barrier.refuses(r))
        .cloned()
        .collect();
    for f in p
        .folders
        .iter()
        .chain(p.temp.iter())
        .chain(p.harness_homes.iter())
    {
        if let Some(reason) = low_refusal(f, data, guard) {
            if !strict {
                continue;
            }
            return Err(Refusal::new(f.clone(), reason));
        }
        if !barrier.low.iter().any(|l| key_of(l) == key_of(f)) {
            barrier.low.push(f.clone());
        }
    }
    for k in &p.kept {
        if !barrier.kept.iter().any(|x| key_of(x) == key_of(k)) {
            barrier.kept.push(k.clone());
        }
    }
    Ok(barrier)
}

/// Ce qu'un agent dont le dossier tient le dossier git `git_dir` (celui d'un dépôt, ou le dossier commun de ses
/// worktrees) lit sans l'écrire (`Places::kept`) : sa configuration et celle de son worktree principal, ses hooks,
/// `info` (`exclude`, `attributes`), `packed-refs`, ses sous-modules (`modules`), et `objects/info` (`alternates` :
/// les objets d'un autre dépôt, qu'un git hors de la barrière lirait).
pub fn git_kept(git_dir: &Path) -> Vec<PathBuf> {
    let mut kept: Vec<PathBuf> = [
        "config",
        "config.worktree",
        "hooks",
        "info",
        "packed-refs",
        "modules",
    ]
    .iter()
    .map(|n| git_dir.join(n))
    .collect();
    kept.push(git_dir.join("objects").join("info"));
    kept
}

/// Si le chemin gardé `p` (`git_kept`) est un dossier : fait comme tel quand il manque.
pub fn kept_is_dir(p: &Path) -> bool {
    p.file_name()
        .is_some_and(|n| ["hooks", "info", "modules"].iter().any(|d| n == *d))
}

/// Ce que la barrière a posé sur un chemin (`Register`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Posed {
    /// Une ACE de refus pour `sid` ; `owner_rights` : l'ACE `OWNER RIGHTS` posée avec elle (pas une qui y était).
    #[serde(rename_all = "camelCase")]
    Deny {
        path: PathBuf,
        sid: String,
        scope: Scope,
        owner_rights: bool,
        at: i64,
    },
    /// Une ACE d'accès en lecture pour `sid`, sur un fichier d'un dossier refusé.
    #[serde(rename_all = "camelCase")]
    Read { path: PathBuf, sid: String, at: i64 },
    /// L'étiquette « bas » ; `was` : celle qu'il avait (son SDDL), None sans étiquette.
    #[serde(rename_all = "camelCase")]
    Low {
        path: PathBuf,
        was: Option<String>,
        at: i64,
    },
    /// Le refus d'écrire pour `sid` sur un chemin gardé (`Barrier::kept`), ou, `parent`, celui d'en effacer un enfant
    /// sur son dossier ; `owner_rights` : l'ACE `OWNER RIGHTS` posée avec lui.
    #[serde(rename_all = "camelCase")]
    Kept {
        path: PathBuf,
        sid: String,
        parent: bool,
        owner_rights: bool,
        at: i64,
    },
}

impl Posed {
    pub fn path(&self) -> &Path {
        match self {
            Posed::Deny { path, .. }
            | Posed::Read { path, .. }
            | Posed::Low { path, .. }
            | Posed::Kept { path, .. } => path,
        }
    }

    /// Ce qui le désigne dans le registre : son genre, son chemin, son SID.
    fn key(&self) -> (u8, String, String, Option<Scope>) {
        match self {
            Posed::Deny {
                path, sid, scope, ..
            } => (0, key_of(path), sid.clone(), Some(*scope)),
            Posed::Read { path, sid, .. } => (1, key_of(path), sid.clone(), None),
            Posed::Low { path, .. } => (2, key_of(path), String::new(), None),
            Posed::Kept {
                path, sid, parent, ..
            } => (3 + *parent as u8, key_of(path), sid.clone(), None),
        }
    }
}

/// Le registre de ce que la barrière a posé (`DataDir::barrier_register`), pour le retirer (WB-5). Il est écrit
/// avant chaque pose (une pose interrompue y est donc), dans un dossier refusé à chaque ensemble et que le niveau
/// « bas » n'écrit pas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Register {
    pub version: u32,
    pub posed: Vec<Posed>,
}

impl Register {
    pub const VERSION: u32 = 1;

    /// Le registre de `file` ; vide s'il n'y est pas. Une erreur s'il ne se lit pas : la pose s'arrête plutôt que de
    /// perdre ce qu'il tenait.
    pub fn load(file: &Path) -> std::io::Result<Register> {
        match std::fs::read(file) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map_err(|e| std::io::Error::new(std::io::ErrorKind::InvalidData, e)),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Register {
                version: Register::VERSION,
                posed: Vec::new(),
            }),
            Err(e) => Err(e),
        }
    }

    /// L'écrit dans `file`, entier ou pas du tout.
    pub fn save(&self, file: &Path) -> std::io::Result<()> {
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let bytes = serde_json::to_vec_pretty(self).map_err(std::io::Error::other)?;
        crate::paths::write_atomic(file, &bytes)
    }

    /// Ajoute `p`, ou remplace ce qu'il désigne déjà (son heure, `owner_rights`) : une pose de plus n'ajoute pas de
    /// ligne. Une `owner_rights` déjà vraie le reste (l'ACE est à Escouade, même si la pose d'après l'a trouvée là).
    pub fn record(&mut self, p: Posed) {
        self.version = Register::VERSION;
        let key = p.key();
        match self.posed.iter_mut().find(|q| q.key() == key) {
            Some(q) => {
                let kept_rights = matches!(
                    q,
                    Posed::Deny {
                        owner_rights: true,
                        ..
                    }
                );
                let kept_was = match q {
                    Posed::Low { was, .. } => Some(was.clone()),
                    _ => None,
                };
                *q = p;
                if let Posed::Deny { owner_rights, .. } = q {
                    *owner_rights |= kept_rights;
                }
                if let (Posed::Low { was, .. }, Some(first)) = (q, kept_was) {
                    // L'étiquette d'avant la première pose : celle que le retrait remettra.
                    *was = first;
                }
            }
            None => self.posed.push(p),
        }
    }

    /// Ce que le registre tient et que `wanted` ne veut plus (WB-5) : à retirer.
    pub fn stale(&self, wanted: &Wanted) -> Vec<Posed> {
        self.posed
            .iter()
            .filter(|p| !wanted.keeps(p))
            .cloned()
            .collect()
    }

    /// Ôte `p` du registre (ce qui le désigne).
    pub fn forget(&mut self, p: &Posed) {
        let key = p.key();
        self.posed.retain(|q| q.key() != key);
    }

    /// Une autre règle de refus que `p` encore notée sur son chemin : celle qui garde l'ACE `OWNER RIGHTS` qu'il a
    /// posée.
    pub fn other_deny_on(&self, p: &Posed) -> Option<usize> {
        let (key, path) = (p.key(), key_of(p.path()));
        self.posed.iter().position(|q| {
            matches!(q, Posed::Deny { .. }) && q.key() != key && key_of(q.path()) == path
        })
    }
}

/// Ce que la barrière doit tenir aujourd'hui (WB-5) : l'union des barrières des agents (`derive_lenient`). Ce que le
/// registre tient d'autre est retiré : quand un projet n'est plus privé, quand il est retiré, quand plus aucun projet
/// privé n'existe (alors `Wanted` est vide, et tout part), et au démarrage d'Escouade pour ce qui a changé pendant
/// qu'elle était fermée.
#[derive(Debug, Clone, Default)]
pub struct Wanted {
    deny: Vec<(String, String, Scope)>,
    sids: Vec<String>,
    low: Vec<String>,
    /// Les chemins gardés (`Barrier::kept`) et leurs dossiers (`true`), par ensemble.
    kept: Vec<(String, String, bool)>,
    /// Les ensembles dont la barrière d'un agent n'a pas pu se dériver : tout ce qui est noté pour eux reste.
    unsure: Vec<String>,
}

impl Wanted {
    /// Rien : tout ce que le registre tient est retiré (plus aucun projet privé, la désinstallation).
    pub fn nothing() -> Wanted {
        Wanted::default()
    }

    /// Ajoute la barrière `b` d'un agent.
    pub fn add(&mut self, b: &Barrier) {
        if b.is_empty() {
            return;
        }
        if !self.sids.contains(&b.sid) {
            self.sids.push(b.sid.clone());
        }
        for d in &b.deny {
            self.deny.push((key_of(&d.path), b.sid.clone(), d.scope));
        }
        self.low.extend(b.low.iter().map(|l| key_of(l)));
        for k in &b.kept {
            self.kept.push((key_of(k), b.sid.clone(), false));
            if let Some(dir) = k.parent() {
                self.kept.push((key_of(dir), b.sid.clone(), true));
            }
        }
    }

    /// La barrière d'un agent de l'ensemble `sid` ne s'est pas dérivée : rien de ce qui est noté pour lui ni des
    /// étiquettes n'est retiré (un retrait de trop ouvrirait un projet privé ; il se ferait au rattrapage suivant).
    pub fn unsure(&mut self, sid: &str) {
        if !self.unsure.iter().any(|s| s == sid) {
            self.unsure.push(sid.to_string());
        }
    }

    /// Si ce qui est noté `p` doit rester. Une règle posée sur un sous-dossier à l'héritage coupé (`win::deny`) reste
    /// avec celle du dossier au-dessus.
    pub fn keeps(&self, p: &Posed) -> bool {
        match p {
            Posed::Deny {
                path, sid, scope, ..
            } => {
                let key = key_of(path);
                self.unsure.contains(sid)
                    || self.deny.iter().any(|(k, s, sc)| {
                        s == sid
                            && if *k == key {
                                sc == scope
                            } else {
                                *sc == Scope::Tree && under(&key, k)
                            }
                    })
            }
            Posed::Read { sid, .. } => self.unsure.contains(sid) || self.sids.contains(sid),
            Posed::Low { path, .. } => !self.unsure.is_empty() || self.low.contains(&key_of(path)),
            Posed::Kept {
                path, sid, parent, ..
            } => {
                let key = key_of(path);
                self.unsure.contains(sid)
                    || self
                        .kept
                        .iter()
                        .any(|(k, s, p)| *k == key && s == sid && p == parent)
            }
        }
    }
}
