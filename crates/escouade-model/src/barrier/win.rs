//! La pose de la barrière sous Windows (WB-3) : les ACE de refus, les ACE de lecture et l'étiquette « bas », par l'API
//! (`icacls` refuse un SID qu'il ne sait pas nommer), avec ce qui la précède et ce qui la suit.
//!
//! - **Avant** (`pose`, rien n'est changé tant qu'un chemin ne passe pas) : le volume de chaque chemin garde des ACL et
//!   n'est pas un partage réseau, et le dossier est à l'utilisateur (W3, `check_volume`, `check_owner`).
//! - **L'ACE de refus** d'un chemin refusé (`deny`) : `FILE_ALL_ACCESS` refusé au SID de l'ensemble, héritée, **avec
//!   une ACE `OWNER RIGHTS` (`S-1-3-4`) qui accorde le contrôle total au propriétaire**. Sans elle, le propriétaire (le
//!   SID de l'utilisateur, que le jeton de l'agent garde dans ses deux passes) reçoit de Windows `READ_CONTROL` et
//!   `WRITE_DAC` avant toute ACE de refus : sur un dossier étiqueté « bas » (le worktree d'un agent d'un autre
//!   ensemble), l'agent retirerait l'ACE qui le vise, puis lirait tout (essayé le 2026-12-03 avec le lanceur de WB-1 :
//!   « RETIRE », puis le secret lu). Avec elle, les droits du propriétaire passent par les ACE, et le refus de
//!   l'ensemble vient avant : l'agent ne lit plus le descripteur ni ne l'écrit (erreur 5), l'utilisateur garde tout.
//!   Sur un dossier de niveau moyen, l'étiquette suffisait déjà (`WRITE_DAC` est une écriture vers le haut).
//! - **La propagation** à ce qui est dessous (`SetNamedSecurityInfoW`, jamais `TreeSetNamedSecurityInfoW` : voir
//!   `tree_set`) ; `progress` dit chaque chemin fait, avec ce qu'il comptait d'objets. Un sous-dossier dont l'héritage
//!   est coupé (`SE_DACL_PROTECTED`) ne la reçoit pas : il reçoit la sienne, et le registre le note.
//! - **Jamais l'utilisateur dehors** : avant de poser une ACE de refus, `AccessCheck` du jeton de l'utilisateur sur le
//!   descripteur qu'elle donnerait dit qu'il garde au moins ce qu'il a, et le SID refusé n'est pas dans son jeton ;
//!   sinon elle n'est pas posée. Après coup, ce serait trop tard : l'ACE refuse aussi `WRITE_DAC`, donc son retrait
//!   (essayé : un dossier de test fermé à son propre utilisateur ne s'ouvre plus qu'en administrateur).
//! - **Après** : avec un jeton comme celui de l'agent (restreint, faible intégrité, le SID de l'ensemble, comme WB-2),
//!   `AccessCheck` dit que le chemin lui est bien refusé ; sinon, c'est un refus.
//!
//! Idempotente : ce qui est déjà posé ne l'est pas deux fois, et le registre ne prend pas de ligne de plus.

use std::ffi::{c_void, OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};

use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertSidToStringSidW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SetEntriesInAclW,
    SetNamedSecurityInfoW, DENY_ACCESS, EXPLICIT_ACCESS_W, GRANT_ACCESS, NO_MULTIPLE_TRUSTEE,
    SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    AccessCheck, AclSizeInformation, DeleteAce, GetAce, GetAclInformation,
    GetSecurityDescriptorControl, GetSecurityDescriptorDacl, GetSecurityDescriptorGroup,
    GetSecurityDescriptorOwner, GetSecurityDescriptorSacl, InitializeAcl,
    InitializeSecurityDescriptor, SetSecurityDescriptorDacl, SetSecurityDescriptorGroup,
    SetSecurityDescriptorOwner, SetSecurityDescriptorSacl, ACE_HEADER, ACL, ACL_REVISION,
    ACL_SIZE_INFORMATION, DACL_SECURITY_INFORMATION, GENERIC_MAPPING, GROUP_SECURITY_INFORMATION,
    LABEL_SECURITY_INFORMATION, OBJECT_SECURITY_INFORMATION, OWNER_SECURITY_INFORMATION,
    PRIVILEGE_SET, PSECURITY_DESCRIPTOR, PSID, SECURITY_DESCRIPTOR, TOKEN_DUPLICATE, TOKEN_QUERY,
    UNPROTECTED_DACL_SECURITY_INFORMATION,
};
use windows_sys::Win32::Storage::FileSystem::{
    GetDriveTypeW, GetVolumeInformationW, GetVolumePathNameW,
};

use escouade_winfence::config::FenceConfig;
pub use escouade_winfence::sid::{Sid, Token};

use super::{Barrier, Posed, Reason, Refusal, Register, Scope, Wanted};

/// Ce qui est refusé à l'ensemble : tout (`FILE_ALL_ACCESS`), `Modify` et `WRITE_DAC`, `WRITE_OWNER` compris.
pub const DENY_MASK: u32 = FULL_CONTROL;
/// `FILE_ALL_ACCESS` : ce que `OWNER RIGHTS` accorde au propriétaire.
pub const FULL_CONTROL: u32 = 0x001F_01FF;
/// Ce qu'une ACE de lecture accorde : lire et exécuter (`FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`).
pub const READ_MASK: u32 = 0x0012_00A9;
/// `OWNER RIGHTS` : les droits du propriétaire, quand une ACE le nomme, au lieu de ceux que Windows lui donne seul.
pub const OWNER_RIGHTS: &str = "S-1-3-4";
/// Le niveau d'intégrité « bas ».
pub use escouade_winfence::token::LOW_INTEGRITY;
/// L'étiquette « bas » d'un dossier, héritée : pas d'écriture d'en dessous.
const LOW_LABEL_DIR: &str = "S:(ML;OICI;NW;;;LW)";
const LOW_LABEL_FILE: &str = "S:(ML;;NW;;;LW)";

const ACCESS_ALLOWED_ACE_TYPE: u8 = 0;
const ACCESS_DENIED_ACE_TYPE: u8 = 1;
const SYSTEM_MANDATORY_LABEL_ACE_TYPE: u8 = 0x11;
pub(crate) const OBJECT_INHERIT_ACE: u8 = 0x1;
pub(crate) const CONTAINER_INHERIT_ACE: u8 = 0x2;
const NO_PROPAGATE_INHERIT_ACE: u8 = 0x4;
const INHERIT_ONLY_ACE: u8 = 0x8;
const INHERITED_ACE: u8 = 0x10;
const SE_DACL_PROTECTED: u16 = 0x1000;
const SE_DACL_AUTO_INHERITED: u16 = 0x0400;
const SE_DACL_AUTO_INHERIT_REQ: u16 = 0x0100;
const MAXIMUM_ALLOWED: u32 = 0x0200_0000;
const FILE_PERSISTENT_ACLS: u32 = 0x8;
const DRIVE_REMOTE: u32 = 4;
/// `FILE_READ_DATA` (`FILE_LIST_DIRECTORY` d'un dossier).
pub const FILE_READ_DATA: u32 = 0x1;
/// `FILE_WRITE_DATA` (`FILE_ADD_FILE` d'un dossier).
pub const FILE_WRITE_DATA: u32 = 0x2;
/// `WRITE_DAC`.
pub const WRITE_DAC: u32 = 0x0004_0000;
const FILE_MAPPING: GENERIC_MAPPING = GENERIC_MAPPING {
    GenericRead: 0x0012_0089,
    GenericWrite: 0x0012_0116,
    GenericExecute: 0x0012_00A0,
    GenericAll: 0x001F_01FF,
};

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// # Safety
/// `p` est nul ou montre une chaîne terminée par un zéro.
unsafe fn from_wide_ptr(p: *const u16) -> String {
    if p.is_null() {
        return String::new();
    }
    let mut n = 0;
    while *p.add(n) != 0 {
        n += 1;
    }
    OsString::from_wide(std::slice::from_raw_parts(p, n))
        .to_string_lossy()
        .into_owned()
}

fn last_error(what: &str) -> io::Error {
    let e = io::Error::last_os_error();
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

fn win32_error(what: &str, code: u32) -> io::Error {
    let e = io::Error::from_raw_os_error(code as i32);
    io::Error::new(e.kind(), format!("{what}: {e}"))
}

/// Une mémoire rendue par `LocalAlloc` (un SDDL, un descripteur, une ACL), libérée à la fin.
pub(crate) struct Local(pub(crate) *mut c_void);

impl Drop for Local {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: rendue par Windows avec LocalAlloc.
            unsafe { LocalFree(self.0 as _) };
        }
    }
}

/// Le texte du SID que `p` montre.
///
/// # Safety
/// `p` montre un SID valide.
unsafe fn sid_text(p: PSID) -> String {
    let mut s = std::ptr::null_mut();
    if ConvertSidToStringSidW(p, &mut s) == 0 {
        return String::new();
    }
    let _s = Local(s as _);
    from_wide_ptr(s)
}

/// Une erreur de la crate du lanceur (WB-2), en `io::Error`.
fn of_winfence(e: impl std::fmt::Display) -> io::Error {
    io::Error::other(e.to_string())
}

/// Lit un SID de son texte.
fn parse_sid(text: &str) -> io::Result<Sid> {
    Sid::parse(text).map_err(of_winfence)
}

/// Le SID de l'utilisateur.
pub fn current_user() -> io::Result<Sid> {
    escouade_winfence::sid::own_token()
        .and_then(|t| t.user())
        .map_err(of_winfence)
}

/// Le jeton de l'utilisateur, pour `AccessCheck` (une copie d'emprunt du jeton du processus).
pub fn user_token() -> io::Result<Token> {
    Token::own(TOKEN_QUERY | TOKEN_DUPLICATE)
        .and_then(|t| t.impersonation())
        .map_err(of_winfence)
}

/// Le jeton d'un agent de l'ensemble `set`, tel que le lanceur de WB-2 le dérive (`escouade_winfence::token`, la
/// même configuration que celle qu'Escouade lui écrit), en copie d'emprunt pour `AccessCheck` : il ne lance rien.
pub fn agent_token(set: &Sid) -> io::Result<Token> {
    use escouade_winfence::token;
    let own = token::launcher_token().map_err(of_winfence)?;
    let user = own.user().map_err(of_winfence)?.to_string();
    let logon = own.logon().map_err(of_winfence)?.to_string();
    let config = FenceConfig::new(&user, &logon, &set.to_string());
    let (sids, set) = token::sids_of(&own, &config).map_err(of_winfence)?;
    token::derive(&own, &sids, &set)
        .map_err(of_winfence)?
        .impersonation()
        .map_err(of_winfence)
}

/// Le descripteur de sécurité d'un chemin.
pub(crate) struct Descriptor {
    pub(crate) sd: Local,
}

impl Descriptor {
    pub(crate) fn read(path: &Path, info: OBJECT_SECURITY_INFORMATION) -> io::Result<Descriptor> {
        let w = wide(path);
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `w` est terminé par un zéro ; `sd` est libéré par `Local`.
        let r = unsafe {
            GetNamedSecurityInfoW(
                w.as_ptr(),
                SE_FILE_OBJECT,
                info,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                &mut sd,
            )
        };
        if r != ERROR_SUCCESS {
            return Err(win32_error(&format!("security of {}", path.display()), r));
        }
        Ok(Descriptor { sd: Local(sd) })
    }

    pub(crate) fn dacl(&self) -> *mut ACL {
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: un descripteur valide.
        unsafe { GetSecurityDescriptorDacl(self.sd.0, &mut present, &mut dacl, &mut defaulted) };
        if present == 0 {
            std::ptr::null_mut()
        } else {
            dacl
        }
    }

    fn sacl(&self) -> *mut ACL {
        let (mut present, mut defaulted) = (0, 0);
        let mut sacl: *mut ACL = std::ptr::null_mut();
        // SAFETY: un descripteur valide.
        unsafe { GetSecurityDescriptorSacl(self.sd.0, &mut present, &mut sacl, &mut defaulted) };
        if present == 0 {
            std::ptr::null_mut()
        } else {
            sacl
        }
    }

    pub(crate) fn owner(&self) -> Option<Sid> {
        let mut owner: PSID = std::ptr::null_mut();
        let mut defaulted = 0;
        // SAFETY: un descripteur valide ; le SID rendu vit avec lui, copié aussitôt.
        unsafe {
            GetSecurityDescriptorOwner(self.sd.0, &mut owner, &mut defaulted);
            (!owner.is_null()).then(|| Sid::copy(owner))
        }
    }

    fn protected(&self) -> bool {
        // SAFETY: un descripteur valide.
        unsafe { control_of(self.sd.0) & SE_DACL_PROTECTED != 0 }
    }

    fn sddl(&self, info: OBJECT_SECURITY_INFORMATION) -> String {
        // SAFETY: un descripteur valide.
        unsafe { sddl_of(self.sd.0, info) }
    }
}

/// Le descripteur `sd` en SDDL (`info`).
///
/// # Safety
/// `sd` montre un descripteur valide.
unsafe fn sddl_of(sd: PSECURITY_DESCRIPTOR, info: OBJECT_SECURITY_INFORMATION) -> String {
    let mut s = std::ptr::null_mut();
    if ConvertSecurityDescriptorToStringSecurityDescriptorW(
        sd,
        1,
        info,
        &mut s,
        std::ptr::null_mut(),
    ) == 0
    {
        return String::new();
    }
    let _s = Local(s as _);
    from_wide_ptr(s)
}

/// Une ACE d'une ACL, lue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Ace {
    pub kind: u8,
    pub flags: u8,
    pub mask: u32,
    pub sid: String,
}

impl Ace {
    pub fn inherited(&self) -> bool {
        self.flags & INHERITED_ACE != 0
    }
}

/// Les ACE de `acl` (une ACE d'accès, de refus ou d'étiquette : même forme, le masque puis le SID).
fn aces_of(acl: *mut ACL) -> Vec<Ace> {
    if acl.is_null() {
        return Vec::new();
    }
    let mut info = ACL_SIZE_INFORMATION {
        AceCount: 0,
        AclBytesInUse: 0,
        AclBytesFree: 0,
    };
    // SAFETY: une ACL valide ; chaque ACE lue est dans sa mémoire.
    unsafe {
        if GetAclInformation(
            acl,
            &mut info as *mut _ as _,
            std::mem::size_of::<ACL_SIZE_INFORMATION>() as u32,
            AclSizeInformation,
        ) == 0
        {
            return Vec::new();
        }
        (0..info.AceCount)
            .filter_map(|i| {
                let mut p: *mut c_void = std::ptr::null_mut();
                if GetAce(acl, i, &mut p) == 0 {
                    return None;
                }
                let header = &*(p as *const ACE_HEADER);
                let kind = header.AceType;
                if !matches!(
                    kind,
                    ACCESS_ALLOWED_ACE_TYPE
                        | ACCESS_DENIED_ACE_TYPE
                        | SYSTEM_MANDATORY_LABEL_ACE_TYPE
                ) {
                    return Some(Ace {
                        kind,
                        flags: header.AceFlags,
                        mask: 0,
                        sid: String::new(),
                    });
                }
                let body = (p as *const u8).add(std::mem::size_of::<ACE_HEADER>());
                let mask = std::ptr::read_unaligned(body as *const u32);
                let sid = body.add(4) as PSID;
                Some(Ace {
                    kind,
                    flags: header.AceFlags,
                    mask,
                    sid: sid_text(sid),
                })
            })
            .collect()
    }
}

/// Les ACE du DACL de `path`.
pub fn aces(path: &Path) -> io::Result<Vec<Ace>> {
    let d = Descriptor::read(path, DACL_SECURITY_INFORMATION)?;
    Ok(aces_of(d.dacl()))
}

/// L'étiquette d'intégrité de `path`, en SDDL (`S:(ML;OICI;NW;;;LW)`) ; None sans étiquette.
pub fn label(path: &Path) -> io::Result<Option<String>> {
    let d = Descriptor::read(path, LABEL_SECURITY_INFORMATION)?;
    let s = d.sddl(LABEL_SECURITY_INFORMATION);
    Ok((!s.trim().is_empty() && s.contains("(ML;")).then_some(s))
}

/// Si `path` est étiqueté « bas » (par une étiquette à lui ou héritée).
pub fn is_low(path: &Path) -> io::Result<bool> {
    let d = Descriptor::read(path, LABEL_SECURITY_INFORMATION)?;
    Ok(aces_of(d.sacl()).iter().any(|a| {
        a.kind == SYSTEM_MANDATORY_LABEL_ACE_TYPE && a.sid == LOW_INTEGRITY && a.mask & 1 != 0
    }))
}

/// Le DACL de `path` en SDDL, tel qu'il est stocké (`stored`) : ses drapeaux vrais (`D:`, `D:AI`, `D:P`), là où
/// `sddl` dit ceux que MARTA recompose.
pub fn stored_sddl(path: &Path) -> io::Result<String> {
    let mut buf = stored(path, DACL_SECURITY_INFORMATION)?;
    // SAFETY: un descripteur valide, dans `buf`.
    Ok(unsafe {
        sddl_of(
            buf.as_mut_ptr() as PSECURITY_DESCRIPTOR,
            DACL_SECURITY_INFORMATION,
        )
    })
}

/// Le descripteur de `path` en SDDL (DACL et étiquette), pour lire ou montrer.
pub fn sddl(path: &Path) -> io::Result<String> {
    let info = DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
    Ok(Descriptor::read(path, info)?.sddl(info))
}

/// Les drapeaux d'héritage d'une ACE posée sur `path` pour `scope`.
fn inheritance(scope: Scope, dir: bool) -> u8 {
    match (scope, dir) {
        (_, false) => 0,
        (Scope::Tree, true) => OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE,
        (Scope::Files, true) => OBJECT_INHERIT_ACE | NO_PROPAGATE_INHERIT_ACE | INHERIT_ONLY_ACE,
    }
}

/// Ce que Windows accorde à `token` sur `path` (`MAXIMUM_ALLOWED`), étiquette et deux passes d'un jeton restreint
/// comprises.
pub fn granted(path: &Path, token: &Token) -> io::Result<u32> {
    let d = Descriptor::read(path, FULL_INFO)?;
    granted_by(d.sd.0, token)
}

/// Ce qu'une ACE lit d'un descripteur pour `AccessCheck` : propriétaire, groupe, DACL, étiquette.
const FULL_INFO: OBJECT_SECURITY_INFORMATION = OWNER_SECURITY_INFORMATION
    | GROUP_SECURITY_INFORMATION
    | DACL_SECURITY_INFORMATION
    | LABEL_SECURITY_INFORMATION;

/// Ce que Windows accorderait à `token` sous le DACL `dacl` à la place de celui de `d` (le reste de `d` gardé) : de
/// quoi juger une règle avant de la poser.
pub(crate) fn granted_with(d: &Descriptor, dacl: *mut ACL, token: &Token) -> io::Result<u32> {
    // SAFETY: un descripteur absolu à nous, qui montre le propriétaire, le groupe et l'étiquette de `d` et `dacl`,
    // tous vivants jusqu'à la fin de l'appel.
    unsafe {
        let mut sd: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let psd = &mut sd as *mut SECURITY_DESCRIPTOR as PSECURITY_DESCRIPTOR;
        if InitializeSecurityDescriptor(psd, 1) == 0 {
            return Err(last_error("InitializeSecurityDescriptor"));
        }
        let (mut owner, mut group): (PSID, PSID) = (std::ptr::null_mut(), std::ptr::null_mut());
        let mut defaulted = 0;
        GetSecurityDescriptorOwner(d.sd.0, &mut owner, &mut defaulted);
        GetSecurityDescriptorGroup(d.sd.0, &mut group, &mut defaulted);
        SetSecurityDescriptorOwner(psd, owner, 0);
        SetSecurityDescriptorGroup(psd, group, 0);
        SetSecurityDescriptorDacl(psd, 1, dacl, 0);
        let sacl = d.sacl();
        if !sacl.is_null() {
            SetSecurityDescriptorSacl(psd, 1, sacl, 0);
        }
        granted_by(psd, token)
    }
}

/// Si `token` porte `sid`, comme utilisateur ou comme groupe (même « refus seulement » : une ACE de refus le vise).
pub fn token_holds(token: &Token, sid: &Sid) -> io::Result<bool> {
    token.holds(sid).map_err(of_winfence)
}

/// `AccessCheck` de `token` sur le descripteur `sd`, pour tout ce qu'il accorde.
fn granted_by(sd: PSECURITY_DESCRIPTOR, token: &Token) -> io::Result<u32> {
    let mut privileges = vec![0u64; 8];
    let mut privileges_len = (privileges.len() * 8) as u32;
    let mut granted = 0u32;
    let mut status = 0;
    // SAFETY: un descripteur et un jeton d'emprunt valides ; les tampons ont leur taille.
    let ok = unsafe {
        AccessCheck(
            sd,
            token.handle(),
            MAXIMUM_ALLOWED,
            &FILE_MAPPING,
            privileges.as_mut_ptr() as *mut PRIVILEGE_SET,
            &mut privileges_len,
            &mut granted,
            &mut status,
        )
    };
    if ok == 0 {
        return Err(last_error("AccessCheck"));
    }
    Ok(if status == 0 { 0 } else { granted })
}

/// Le plus proche chemin qui existe, de `path` vers sa racine.
fn existing(path: &Path) -> Option<&Path> {
    path.ancestors().find(|p| p.exists())
}

/// W3 : le volume de `path` (ou du plus proche dossier au-dessus qui existe) garde-t-il des ACL, et n'est-il pas un
/// partage réseau ? Le chemin est suivi jusqu'à sa cible (une jonction vers un partage est un partage).
pub fn check_volume(path: &Path) -> Result<(), Reason> {
    let Some(at) = existing(path) else {
        return Err(Reason::Unreadable {
            error: "no folder".into(),
        });
    };
    let target = std::fs::canonicalize(at).unwrap_or_else(|_| at.to_path_buf());
    let w = wide(&target);
    let mut root = vec![0u16; 1024];
    // SAFETY: `w` est terminé par un zéro ; `root` a sa taille.
    if unsafe { GetVolumePathNameW(w.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
        return Err(Reason::Unreadable {
            error: io::Error::last_os_error().to_string(),
        });
    }
    // SAFETY: `root` est terminé par un zéro.
    let remote = unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE
        || target.to_string_lossy().starts_with(r"\\?\UNC\");
    let mut flags = 0u32;
    let mut fs = vec![0u16; 64];
    // SAFETY: `root` est terminé par un zéro ; les tampons ont leur taille.
    let ok = unsafe {
        GetVolumeInformationW(
            root.as_ptr(),
            std::ptr::null_mut(),
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut flags,
            fs.as_mut_ptr(),
            fs.len() as u32,
        )
    };
    if ok == 0 && !remote {
        return Err(Reason::Unreadable {
            error: io::Error::last_os_error().to_string(),
        });
    }
    // SAFETY: `fs` est terminé par un zéro.
    let fs = unsafe { from_wide_ptr(fs.as_ptr()) };
    #[cfg(feature = "testing")]
    let (flags, fs) = if pretended_without_acl(&target) {
        (0, "FAT32".to_string())
    } else {
        (flags, fs)
    };
    match super::volume_reason(remote, flags & FILE_PERSISTENT_ACLS != 0, &fs) {
        Some(r) => Err(r),
        None => Ok(()),
    }
}

/// Les dossiers que les tests font passer pour un volume sans ACL persistantes (un FAT32) : un tel volume ne se monte pas
/// sans droit d'administrateur, et le refus de W3 se joue alors de bout en bout sur un dossier temporaire (WB-7).
#[cfg(feature = "testing")]
static WITHOUT_ACL: std::sync::Mutex<Vec<PathBuf>> = std::sync::Mutex::new(Vec::new());

/// Pour les tests : `dir` et ce qui est dessous passent pour un volume FAT32 aux yeux de `check_volume`.
#[cfg(feature = "testing")]
pub fn pretend_without_acl(dir: &Path) {
    let d = std::fs::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    WITHOUT_ACL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .push(d);
}

#[cfg(feature = "testing")]
fn pretended_without_acl(target: &Path) -> bool {
    WITHOUT_ACL
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .iter()
        .any(|d| target.starts_with(d))
}

/// `WRITE_OWNER` : ce que demande une étiquette d'intégrité, à poser comme à retirer.
pub const WRITE_OWNER: u32 = 0x0008_0000;

/// W3 : la règle de `path` est-elle à l'utilisateur de poser et de retirer (`super::owner_reason`) ? Son propriétaire
/// est l'utilisateur ; ou le groupe Administrateurs, actif dans le jeton d'Escouade, et le jeton filtré du même
/// utilisateur (une Escouade lancée sans élévation, le désinstalleur) garde `WRITE_DAC` et `WRITE_OWNER` sur `path`
/// (ESC-82) : sans eux, le retrait de WB-5 ne pourrait pas défaire ce qu'une Escouade élevée aurait posé.
pub fn check_owner(path: &Path, user: &Sid) -> Result<(), Reason> {
    let d = Descriptor::read(path, OWNER_SECURITY_INFORMATION).map_err(|e| Reason::AceRefused {
        error: e.to_string(),
    })?;
    let owner = d.owner().map(|o| o.to_string()).unwrap_or_default();
    let user = user.to_string();
    let (active, undoable) = if owner == super::ADMINS {
        admins_hold(path)
    } else {
        (false, false)
    };
    match super::owner_reason(&owner, &user, active, undoable) {
        None => Ok(()),
        Some(r) => Err(r),
    }
}

/// Pour un chemin dont le groupe Administrateurs est le propriétaire : si ce groupe est actif dans le jeton
/// d'Escouade, et si le jeton filtré (le sien quand UAC ne le scinde pas) a `WRITE_DAC` et `WRITE_OWNER` dessus.
fn admins_hold(path: &Path) -> (bool, bool) {
    if !admins_active() {
        return (false, false);
    }
    let Ok(own) = Token::own(TOKEN_QUERY | TOKEN_DUPLICATE) else {
        return (true, false);
    };
    let filtered = match own.filtered() {
        Ok(Some(t)) => Some(t),
        Ok(None) => own.impersonation().ok(),
        Err(_) => None,
    };
    let undoable = filtered
        .and_then(|t| granted(path, &t).ok())
        .is_some_and(|g| g & (WRITE_DAC | WRITE_OWNER) == WRITE_DAC | WRITE_OWNER);
    (true, undoable)
}

/// « Prendre la propriété » (ESC-82) : l'utilisateur devient le propriétaire de `path`, le haut seulement (W3 ne
/// regarde que lui), si son propriétaire est le groupe Administrateurs ; rien d'autre ne change (le DACL reste). Un
/// autre propriétaire est refusé. Windows le permet à qui a `WRITE_OWNER` et `WRITE_DAC` sur le dossier (`set_owner`
/// réécrit le DACL tel quel, ESC-87) ; sinon, son refus est rendu.
pub fn take_ownership(path: &Path) -> io::Result<()> {
    let d = Descriptor::read(path, OWNER_SECURITY_INFORMATION)?;
    let owner = d.owner().map(|o| o.to_string()).unwrap_or_default();
    let user = current_user()?;
    if owner == user.to_string() {
        return Ok(());
    }
    if owner != super::ADMINS {
        return Err(io::Error::other(format!(
            "{} : son propriétaire est {owner}, pas le groupe Administrateurs",
            path.display()
        )));
    }
    set_owner(path, &user)
}

/// Le propriétaire de `path` devient `owner`, le haut seulement, **son DACL gardé tel quel** (ESC-87).
///
/// Quand on écrit le propriétaire d'un objet, même le même, Windows rend « héritage seul » ses ACE `OWNER RIGHTS` qui
/// ne sont pas héritées : `(A;OICI;FA;;;OW)` devient `(A;IO;FA;;;OW)`, et le propriétaire retrouve d'office
/// `READ_CONTROL` et `WRITE_DAC` (voir l'en-tête : l'agent, qui garde le SID de l'utilisateur, retirerait sa règle).
/// Le noyau le fait, par `SetFileSecurityW` comme par `SetNamedSecurityInfoW`, sauf quand le DACL est écrit dans le
/// même appel. Le propriétaire part donc avec le DACL stocké (`GetFileSecurityW`, pas MARTA : voir `stored_protected`),
/// d'un seul `SetFileSecurityW` : rien ne passe entre les deux, et rien n'est propagé dessous (les ACE `OWNER RIGHTS`
/// des enfants sont héritées, le changement ne les touche pas). `SE_DACL_PROTECTED` est gardé tel quel ;
/// `SE_DACL_AUTO_INHERITED` par `SE_DACL_AUTO_INHERIT_REQ`, sans quoi `SetFileSecurityW` l'efface. Il faut donc
/// `WRITE_DAC` en plus de `WRITE_OWNER`, comme pour poser la règle.
pub(crate) fn set_owner(path: &Path, owner: &Sid) -> io::Result<()> {
    use windows_sys::Win32::Security::{SetFileSecurityW, SetSecurityDescriptorControl};
    let mut stored = stored(path, DACL_SECURITY_INFORMATION)?;
    let from = stored.as_mut_ptr() as PSECURITY_DESCRIPTOR;
    let w = wide(path);
    // SAFETY: `stored` tient un descripteur valide, qui vit (avec son DACL, que `sd` montre) jusqu'à la fin ; `sd` est
    // un descripteur absolu à nous ; le SID vit jusqu'à la fin de l'appel ; `w` est terminé par un zéro.
    unsafe {
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        if GetSecurityDescriptorDacl(from, &mut present, &mut dacl, &mut defaulted) == 0 {
            return Err(last_error("GetSecurityDescriptorDacl"));
        }
        let control = control_of(from);
        let mut sd: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let psd = &mut sd as *mut SECURITY_DESCRIPTOR as PSECURITY_DESCRIPTOR;
        if InitializeSecurityDescriptor(psd, 1) == 0
            || SetSecurityDescriptorOwner(psd, owner.as_psid(), 0) == 0
            || SetSecurityDescriptorDacl(psd, present, dacl, 0) == 0
        {
            return Err(last_error("security descriptor"));
        }
        let kept = control & (SE_DACL_AUTO_INHERITED | SE_DACL_PROTECTED);
        let req = if kept & SE_DACL_AUTO_INHERITED != 0 {
            SE_DACL_AUTO_INHERIT_REQ
        } else {
            0
        };
        let bits = SE_DACL_AUTO_INHERITED | SE_DACL_PROTECTED | SE_DACL_AUTO_INHERIT_REQ;
        if SetSecurityDescriptorControl(psd, bits, kept | req) == 0 {
            return Err(last_error("SetSecurityDescriptorControl"));
        }
        if SetFileSecurityW(
            w.as_ptr(),
            OWNER_SECURITY_INFORMATION | DACL_SECURITY_INFORMATION,
            psd,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
    }
    Ok(())
}

/// Si le groupe Administrateurs est actif dans le jeton d'Escouade (elle tourne élevée, ou UAC ne le filtre pas).
pub fn admins_active() -> bool {
    let Ok(a) = parse_sid(super::ADMINS) else {
        return false;
    };
    escouade_winfence::sid::own_token()
        .and_then(|t| t.enabled(&a))
        .unwrap_or(false)
}

/// L'avancée d'une pose : `done` objets sur `total` (compté avant) sous `path`.
#[derive(Debug, Clone)]
pub struct Progress<'a> {
    pub path: &'a Path,
    pub done: u64,
    pub total: u64,
}

/// Ce que compte la marche d'un dossier avant sa pose : ses objets, ses sous-dossiers à l'héritage coupé, et un
/// fichier dessous, que la pose sonde avec le dossier.
struct Walk {
    total: u64,
    protected: Vec<PathBuf>,
    file: Option<PathBuf>,
}

/// Compte ce qui est sous `root` (sans suivre les liens ni les jonctions), et relève les sous-dossiers dont le DACL ne
/// reçoit pas l'héritage.
fn walk(root: &Path) -> Walk {
    let mut w = Walk {
        total: 1,
        protected: Vec::new(),
        file: None,
    };
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(it) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in it.flatten() {
            w.total += 1;
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !t.is_symlink() {
                let p = e.path();
                if Descriptor::read(&p, DACL_SECURITY_INFORMATION).is_ok_and(|d| d.protected()) {
                    w.protected.push(p.clone());
                }
                stack.push(p);
            } else if t.is_file() && w.file.is_none() {
                w.file = Some(e.path());
            }
        }
    }
    w
}

/// Pose le DACL `dacl` ou le SACL `sacl` (`info`) sur `path` et propage l'héritage à ce qui est dessous, puis dit
/// l'avancée : `total` objets (comptés avant) faits.
///
/// Par `SetNamedSecurityInfoW`, qui recalcule les ACE héritées de chaque objet dessous d'après leur drapeau
/// `INHERITED_ACE`, dans l'ordre canonique (refus avant accords). Jamais par `TreeSetNamedSecurityInfoW` (ESC-72) : quand
/// les ACE dont un dossier hérite sont scindées en une ACE effective et une ACE « héritage seul » aux droits génériques
/// (`GA`, `GXGR` : la racine d'un disque, `D:\`, ou le `%TEMP%` des runners de GitHub), elle ne reconnaît plus les ACE
/// héritées d'un fichier dessous, les garde devant (en explicites, parfois) et met le refus de l'ensemble après elles :
/// un accord des « Utilisateurs » passait avant, et l'agent lisait les fichiers d'un dossier refusé, alors que la sonde
/// du dossier lui-même disait « refusé ». Aucun de ses modes n'y échappait (`SET`, `RESET_KEEP_EXPLICIT`, avec ou sans
/// les ACE héritées dans le DACL donné).
pub(crate) fn tree_set(
    path: &Path,
    info: OBJECT_SECURITY_INFORMATION,
    dacl: *const ACL,
    sacl: *const ACL,
    total: u64,
    progress: &mut dyn FnMut(&Progress<'_>),
) -> Result<(), String> {
    let w = wide(path);
    // SAFETY: les ACL vivent jusqu'à la fin de l'appel.
    let r = unsafe {
        SetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            info,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            dacl,
            sacl,
        )
    };
    if r != ERROR_SUCCESS {
        return Err(io::Error::from_raw_os_error(r as i32).to_string());
    }
    let total = total.max(1);
    progress(&Progress {
        path,
        done: total,
        total,
    });
    Ok(())
}

/// Une ACE à ajouter par `SetEntriesInAclW`.
pub(crate) fn entry(sid: &Sid, mask: u32, mode: i32, flags: u8) -> EXPLICIT_ACCESS_W {
    EXPLICIT_ACCESS_W {
        grfAccessPermissions: mask,
        grfAccessMode: mode,
        grfInheritance: flags as u32,
        Trustee: TRUSTEE_W {
            pMultipleTrustee: std::ptr::null_mut(),
            MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
            TrusteeForm: TRUSTEE_IS_SID,
            TrusteeType: TRUSTEE_IS_UNKNOWN,
            ptstrName: sid.as_psid() as _,
        },
    }
}

/// `old` avec `entries` ajoutées, dans l'ordre que Windows veut.
pub(crate) fn with_entries(old: *mut ACL, entries: &[EXPLICIT_ACCESS_W]) -> io::Result<Local> {
    let mut new: *mut ACL = std::ptr::null_mut();
    // SAFETY: `entries` et les SID qu'elles montrent vivent jusqu'à la fin de l'appel ; `new` est libéré par `Local`.
    let r = unsafe { SetEntriesInAclW(entries.len() as u32, entries.as_ptr(), old, &mut new) };
    if r != ERROR_SUCCESS {
        return Err(win32_error("SetEntriesInAcl", r));
    }
    Ok(Local(new as _))
}

/// Ce qu'une pose a fait sur un chemin.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Applied {
    /// Le descripteur a changé (faux : c'était déjà posé).
    pub changed: bool,
    /// L'ACE `OWNER RIGHTS` est d'Escouade (posée maintenant) : le retrait l'ôtera.
    pub owner_rights: bool,
    /// Les sous-dossiers à l'héritage coupé qui ont reçu leur propre refus, et si leur `OWNER RIGHTS` est d'Escouade.
    pub protected: Vec<(PathBuf, bool)>,
}

/// Si `aces` porte déjà le refus de `sid` pour `flags`, et une ACE `OWNER RIGHTS` à lui (pas héritée).
fn deny_state(aces: &[Ace], sid: &str, flags: u8) -> (bool, bool) {
    let denied = aces.iter().any(|a| {
        a.kind == ACCESS_DENIED_ACE_TYPE
            && !a.inherited()
            && a.sid == sid
            && a.flags & !INHERITED_ACE == flags
            && a.mask & DENY_MASK == DENY_MASK
    });
    let owner = aces
        .iter()
        .any(|a| a.kind == ACCESS_ALLOWED_ACE_TYPE && !a.inherited() && a.sid == OWNER_RIGHTS);
    (denied, owner)
}

/// Pose le refus de `set` sur `path` pour `scope`, et `OWNER RIGHTS` avec lui s'il n'y en a pas, propagés à ce qui
/// est dessous ; puis vérifie que l'ensemble est refusé. **Jamais une règle qui fermerait le dossier à l'utilisateur**
/// : elle est jugée avant d'être posée (`AccessCheck` du jeton de l'utilisateur sur le descripteur qu'elle donnerait,
/// et `set` absent de son jeton), car une fois posée, son refus de `WRITE_DAC` empêcherait de la retirer. Ne vérifie
/// pas que `set` est un SID d'ensemble : `pose` le fait.
pub fn deny(
    path: &Path,
    set: &Sid,
    scope: Scope,
    user: &Token,
    agent: Option<&Token>,
    progress: &mut dyn FnMut(&Progress<'_>),
) -> Result<Applied, Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    let dir = path.is_dir();
    let flags = inheritance(scope, dir);
    let d = Descriptor::read(path, FULL_INFO).map_err(|e| refused(e.to_string()))?;
    let list = aces_of(d.dacl());
    let sid = set.to_string();
    let (denied, owner_before) = deny_state(&list, &sid, flags);
    if denied {
        return Ok(Applied {
            changed: false,
            owner_rights: false,
            protected: Vec::new(),
        });
    }
    if token_holds(user, set).map_err(|e| refused(e.to_string()))? {
        return Err(refused(format!(
            "the user's token holds {sid}: the rule would close the folder to the user, not set"
        )));
    }
    let owner = Sid::parse(OWNER_RIGHTS).map_err(refused)?;
    let mut entries = vec![entry(set, DENY_MASK, DENY_ACCESS, flags)];
    if !owner_before {
        entries.push(entry(&owner, FULL_CONTROL, GRANT_ACCESS, flags));
    }
    let new = with_entries(d.dacl(), &entries).map_err(|e| refused(e.to_string()))?;
    // Avant de poser : l'utilisateur garde au moins ce qu'il a.
    let before = granted_by(d.sd.0, user).map_err(|e| refused(e.to_string()))?;
    // Une règle que l'utilisateur ne pourrait pas retirer lui-même n'est pas posée : sans `WRITE_DAC` à lui, seul un
    // privilège d'administrateur la passerait (un lanceur élevé, comme ceux de la CI : ESC-72), et elle resterait.
    if before & WRITE_DAC == 0 {
        return Err(refused(format!(
            "the user can't change the folder's rights ({before:#x}): rule not set"
        )));
    }
    let after = granted_with(&d, new.0 as *mut ACL, user).map_err(|e| refused(e.to_string()))?;
    if after & before != before {
        return Err(refused(format!(
            "the user would lose access ({before:#x} → {after:#x}): rule not set"
        )));
    }
    let walked = if dir && scope == Scope::Tree {
        walk(path)
    } else {
        Walk {
            total: 1,
            protected: Vec::new(),
            file: None,
        }
    };
    tree_set(
        path,
        DACL_SECURITY_INFORMATION,
        new.0 as *const ACL,
        std::ptr::null(),
        walked.total,
        progress,
    )
    .map_err(refused)?;
    // Les sous-dossiers à l'héritage coupé reçoivent leur propre refus.
    let mut protected = Vec::new();
    for p in &walked.protected {
        let a = deny(p, set, Scope::Tree, user, agent, &mut |_| {})?;
        protected.push((p.clone(), a.owner_rights));
        protected.extend(a.protected);
    }
    if let Some(agent) = agent {
        let probes = match scope {
            // Le dossier, et un fichier dessous : l'héritage propagé, pas seulement l'ACE posée (ESC-72).
            Scope::Tree => std::iter::once(path.to_path_buf())
                .chain(walked.file.clone())
                .collect(),
            // Un fichier du dossier, s'il y en a un.
            Scope::Files => std::fs::read_dir(path)
                .ok()
                .and_then(|it| it.flatten().map(|e| e.path()).find(|p| p.is_file()))
                .into_iter()
                .collect::<Vec<_>>(),
        };
        for probe in probes {
            let g = granted(&probe, agent).map_err(|e| refused(e.to_string()))?;
            if g & (FILE_READ_DATA | FILE_WRITE_DATA | WRITE_DAC) != 0 {
                return Err(refused(format!(
                    "the rule doesn't hold on {} ({g:#x})",
                    probe.display()
                )));
            }
        }
    }
    Ok(Applied {
        changed: true,
        owner_rights: !owner_before,
        protected,
    })
}

/// Ce que la règle d'un chemin gardé (`Barrier::kept`) refuse à l'ensemble sur lui : écrire ses données, y ajouter, ses
/// attributs, en effacer un enfant, l'effacer (le renommer, le remplacer), changer ses droits ou son propriétaire. La
/// lecture reste : git lit sa configuration.
pub const KEEP_MASK: u32 =
    0x0002 | 0x0004 | 0x0010 | 0x0040 | 0x0100 | 0x0001_0000 | WRITE_DAC | 0x0008_0000;
/// Ce que la règle de son dossier lui refuse : en effacer un enfant (un chemin gardé, remplacé par un autre qui
/// hériterait de l'étiquette « bas »), changer ses droits ou son propriétaire.
pub const KEEP_PARENT_MASK: u32 = 0x0040 | WRITE_DAC | 0x0008_0000;

/// Les drapeaux d'héritage de la règle d'un chemin gardé : ce qui est dessous pour un dossier gardé ; le dossier seul
/// pour la règle d'un parent (`parent`).
fn keep_flags(dir: bool, parent: bool) -> u8 {
    if dir && !parent {
        OBJECT_INHERIT_ACE | CONTAINER_INHERIT_ACE
    } else {
        0
    }
}

/// Si `aces` porte déjà la règle gardée de `sid` (`mask`, `flags`), et une ACE `OWNER RIGHTS` à lui.
fn keep_state(aces: &[Ace], sid: &str, mask: u32, flags: u8) -> (bool, bool) {
    let held = aces.iter().any(|a| {
        a.kind == ACCESS_DENIED_ACE_TYPE
            && !a.inherited()
            && a.sid == sid
            && a.flags & !INHERITED_ACE == flags
            && a.mask == mask
    });
    let owner = aces
        .iter()
        .any(|a| a.kind == ACCESS_ALLOWED_ACE_TYPE && !a.inherited() && a.sid == OWNER_RIGHTS);
    (held, owner)
}

/// Pose sur `path` la règle d'un chemin gardé pour `set` (`KEEP_MASK`), ou, `parent`, celle de son dossier
/// (`KEEP_PARENT_MASK`), avec `OWNER RIGHTS` s'il n'y en a pas : sans elle, le propriétaire (l'utilisateur, dont le SID
/// est dans le jeton de l'agent) garde le droit de changer l'ACL. Jamais une règle qui retirerait à l'utilisateur ce
/// qu'il a. Rend (changé, `OWNER RIGHTS` posée maintenant).
pub fn keep(path: &Path, set: &Sid, parent: bool, user: &Token) -> Result<(bool, bool), Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    let flags = keep_flags(path.is_dir(), parent);
    let mask = if parent { KEEP_PARENT_MASK } else { KEEP_MASK };
    let d = Descriptor::read(path, FULL_INFO).map_err(|e| refused(e.to_string()))?;
    let (held, owner_before) = keep_state(&aces_of(d.dacl()), &set.to_string(), mask, flags);
    if held {
        return Ok((false, false));
    }
    if token_holds(user, set).map_err(|e| refused(e.to_string()))? {
        return Err(refused(format!(
            "the user's token holds {set}: the rule would close the path to the user, not set"
        )));
    }
    let owner = Sid::parse(OWNER_RIGHTS).map_err(refused)?;
    let mut entries = vec![entry(set, mask, DENY_ACCESS, flags)];
    if !owner_before {
        entries.push(entry(&owner, FULL_CONTROL, GRANT_ACCESS, flags));
    }
    let new = with_entries(d.dacl(), &entries).map_err(|e| refused(e.to_string()))?;
    let before = granted_by(d.sd.0, user).map_err(|e| refused(e.to_string()))?;
    let after = granted_with(&d, new.0 as *mut ACL, user).map_err(|e| refused(e.to_string()))?;
    if after & before != before {
        return Err(refused(format!(
            "the user would lose access ({before:#x} → {after:#x}): rule not set"
        )));
    }
    let total = if flags != 0 { walk(path).total } else { 1 };
    tree_set(
        path,
        DACL_SECURITY_INFORMATION,
        new.0 as *const ACL,
        std::ptr::null(),
        total,
        &mut |_| {},
    )
    .map_err(refused)?;
    Ok((true, !owner_before))
}

/// Accorde la lecture de `path` (un fichier d'un dossier refusé) à `set`, par une ACE à lui, avant celles héritées.
pub fn allow_read(path: &Path, set: &Sid) -> Result<bool, Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    let d =
        Descriptor::read(path, DACL_SECURITY_INFORMATION).map_err(|e| refused(e.to_string()))?;
    let sid = set.to_string();
    let has = aces_of(d.dacl()).iter().any(|a| {
        a.kind == ACCESS_ALLOWED_ACE_TYPE
            && !a.inherited()
            && a.sid == sid
            && a.mask & READ_MASK == READ_MASK
    });
    if has {
        return Ok(false);
    }
    let new = with_entries(d.dacl(), &[entry(set, READ_MASK, GRANT_ACCESS, 0)])
        .map_err(|e| refused(e.to_string()))?;
    tree_set(
        path,
        DACL_SECURITY_INFORMATION,
        new.0 as *const ACL,
        std::ptr::null(),
        1,
        &mut |_| {},
    )
    .map_err(refused)?;
    Ok(true)
}

/// Pose l'étiquette « bas » sur `path` et ce qui est dessous. Rend l'étiquette d'avant (son SDDL) quand il change ;
/// None quand il était déjà « bas ».
pub fn label_low(
    path: &Path,
    progress: &mut dyn FnMut(&Progress<'_>),
) -> Result<Option<Option<String>>, Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    if is_low(path).map_err(|e| refused(e.to_string()))? {
        return Ok(None);
    }
    let was = label(path).map_err(|e| refused(e.to_string()))?;
    let dir = path.is_dir();
    let w = wide(if dir { LOW_LABEL_DIR } else { LOW_LABEL_FILE });
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `w` est terminé par un zéro ; `sd` est libéré par `Local`.
    if unsafe {
        ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w.as_ptr(),
            1,
            &mut sd,
            std::ptr::null_mut(),
        )
    } == 0
    {
        return Err(refused(io::Error::last_os_error().to_string()));
    }
    let sd = Descriptor { sd: Local(sd) };
    let total = if dir { walk(path).total } else { 1 };
    tree_set(
        path,
        LABEL_SECURITY_INFORMATION,
        std::ptr::null(),
        sd.sacl() as *const ACL,
        total,
        progress,
    )
    .map_err(refused)?;
    Ok(Some(was))
}

/// Ce qu'a fait une pose (`pose`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Report {
    /// Les chemins dont le descripteur a changé.
    pub changed: Vec<PathBuf>,
    /// Ceux qui l'avaient déjà.
    pub kept: Vec<PathBuf>,
    /// Les chemins refusés qui n'existent pas encore : la prochaine pose les prendra (un dossier né sous un chemin
    /// refusé reçoit l'héritage).
    pub absent: Vec<PathBuf>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// Le nombre de liens durs du fichier `p` ; 1 quand on ne peut pas le lire.
fn links(p: &Path) -> u32 {
    use std::os::windows::fs::OpenOptionsExt;
    use std::os::windows::io::AsRawHandle;
    use windows_sys::Win32::Storage::FileSystem::{
        GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION,
    };
    // FILE_READ_ATTRIBUTES seulement : ni le contenu ni un partage refusé.
    let Ok(f) = std::fs::OpenOptions::new().access_mode(0x80).open(p) else {
        return 1;
    };
    // SAFETY: une structure de données simples, remplie par l'appel.
    let mut info: BY_HANDLE_FILE_INFORMATION = unsafe { std::mem::zeroed() };
    // SAFETY: la poignée vit avec `f` ; `info` a sa taille.
    if unsafe { GetFileInformationByHandle(f.as_raw_handle() as _, &mut info) } == 0 {
        return 1;
    }
    info.nNumberOfLinks
}

/// Les chemins de chaque lien dur du fichier `p`, lui compris (son volume devant).
fn link_paths(p: &Path) -> Vec<PathBuf> {
    use windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE;
    use windows_sys::Win32::Storage::FileSystem::{
        FindClose, FindFirstFileNameW, FindNextFileNameW,
    };
    let w = wide(p);
    let mut root = vec![0u16; 1024];
    // SAFETY: `w` est terminé par un zéro ; `root` a sa taille.
    if unsafe { GetVolumePathNameW(w.as_ptr(), root.as_mut_ptr(), root.len() as u32) } == 0 {
        return vec![p.to_path_buf()];
    }
    // SAFETY: `root` est terminé par un zéro.
    let root = unsafe { from_wide_ptr(root.as_ptr()) };
    let volume = root.trim_end_matches('\\').to_string();
    let mut out = Vec::new();
    let mut buf = vec![0u16; 32768];
    let mut len = buf.len() as u32;
    // SAFETY: `w` est terminé par un zéro ; `buf` a la taille dite dans `len`.
    let h = unsafe { FindFirstFileNameW(w.as_ptr(), 0, &mut len, buf.as_mut_ptr()) };
    if h == INVALID_HANDLE_VALUE {
        return vec![p.to_path_buf()];
    }
    loop {
        // SAFETY: `buf` est terminé par un zéro par l'appel.
        let name = unsafe { from_wide_ptr(buf.as_ptr()) };
        out.push(PathBuf::from(format!("{volume}{name}")));
        len = buf.len() as u32;
        // SAFETY: `h` est la recherche ouverte ; `buf` a la taille dite dans `len`.
        if unsafe { FindNextFileNameW(h, &mut len, buf.as_mut_ptr()) } == 0 {
            break;
        }
    }
    // SAFETY: `h` est la recherche ouverte, fermée une fois.
    unsafe { FindClose(h) };
    out
}

/// Un fichier à plusieurs liens durs n'a qu'un descripteur pour tous ses dossiers : ses ACE héritées sont recalculées
/// d'après le dossier où l'on propage en dernier, et le refus d'un ensemble, hérité de son autre dossier, partirait
/// (WB-7, ESC-718 : l'agent public lisait le secret d'un projet privé lié en dur dans un projet public dès que la
/// barrière d'un agent privé se posait sur le public). Chaque refus d'un ensemble qu'il porte, hérité ou non, plus celui
/// de `also`, y devient une ACE explicite, qu'aucune propagation ne recalcule ; chacune est notée dans `reg` au lien qui
/// est sous une règle de son ensemble (sinon `p`), pour que le retrait la garde et l'ôte avec elle. Avant toute
/// propagation qui recalcule son héritage : la pose d'une règle, le démarrage d'un agent, « Réparer la barrière ».
fn hold_links(
    p: &Path,
    also: Option<&str>,
    user: &Token,
    reg: &mut Register,
    register: &Path,
) -> Result<(), Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    let present = aces(p).map_err(|e| refused(e.to_string()))?;
    let mut sids: Vec<String> = present
        .iter()
        .filter(|a| a.kind == ACCESS_DENIED_ACE_TYPE && super::is_set_sid(&a.sid))
        .map(|a| a.sid.clone())
        .chain(also.map(str::to_string))
        .collect();
    sids.sort();
    sids.dedup();
    if sids.is_empty() {
        return Ok(());
    }
    let paths = link_paths(p);
    let trees: Vec<(String, String)> = reg
        .posed
        .iter()
        .filter_map(|x| match x {
            Posed::Deny {
                path,
                sid,
                scope: Scope::Tree,
                ..
            } if path.is_dir() => Some((super::key_of(path), sid.clone())),
            _ => None,
        })
        .collect();
    for sid in sids {
        let (held, owner_before) = deny_state(&present, &sid, 0);
        if held {
            continue;
        }
        let set = parse_sid(&sid).map_err(|e| refused(e.to_string()))?;
        let at = paths
            .iter()
            .find(|l| {
                let k = super::key_of(l);
                trees.iter().any(|(t, s)| *s == sid && super::under(&k, t))
            })
            .cloned()
            .unwrap_or_else(|| p.to_path_buf());
        reg.record(Posed::Deny {
            path: at,
            sid: sid.clone(),
            scope: Scope::Tree,
            owner_rights: !owner_before,
            at: now_ms(),
        });
        reg.save(register).map_err(|e| refused(e.to_string()))?;
        deny(p, &set, Scope::Tree, user, None, &mut |_| {})?;
    }
    Ok(())
}

/// Les fichiers à plusieurs liens durs sous `root` (sans suivre les liens ni les jonctions).
fn linked_files(root: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(it) = std::fs::read_dir(&dir) else {
            continue;
        };
        for e in it.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_dir() && !t.is_symlink() {
                stack.push(e.path());
            } else if t.is_file() && links(&e.path()) > 1 {
                out.push(e.path());
            }
        }
    }
    out
}

/// Une pose à la fois, dans ce processus : le registre est lu, complété et écrit sous ce verrou.
static POSING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// Pose la barrière `b` (W8 : à l'allumage de « Projet privé », sans accord à part ; WB-4 l'appelle avant chaque
/// lancement), et note ce qu'elle pose dans le registre `register` avant de le poser. Rien n'est posé tant qu'un chemin
/// ne passe pas les contrôles de W3. `progress` dit l'avancée de chaque chemin.
pub fn pose(
    b: &Barrier,
    register: &Path,
    progress: &mut dyn FnMut(&Progress<'_>),
) -> Result<Report, Refusal> {
    let mut report = Report::default();
    if b.is_empty() {
        return Ok(report);
    }
    let fail = |path: &Path, e: io::Error| {
        Refusal::new(
            path,
            Reason::AceRefused {
                error: e.to_string(),
            },
        )
    };
    // Jamais un SID que porterait un compte, ou le jeton de l'utilisateur : seul un SID d'ensemble est refusé.
    if !super::is_set_sid(&b.sid) {
        return Err(Refusal::new(
            PathBuf::new(),
            Reason::AceRefused {
                error: format!("{} is not a set's SID", b.sid),
            },
        ));
    }
    let set = parse_sid(&b.sid).map_err(|e| fail(Path::new(""), e))?;
    let user_sid = current_user().map_err(|e| fail(Path::new(""), e))?;

    // W3 d'abord, sur tout : rien n'est posé si un chemin ne peut pas la tenir.
    let all = b
        .deny
        .iter()
        .map(|d| &d.path)
        .chain(b.readable.iter())
        .chain(b.low.iter());
    for p in all {
        check_volume(p).map_err(|r| Refusal::new(p.clone(), r))?;
        if p.exists() {
            check_owner(p, &user_sid).map_err(|r| Refusal::new(p.clone(), r))?;
        }
    }

    let _one = POSING.lock();
    let mut reg = Register::load(register).map_err(|e| fail(register, e))?;
    let user = user_token().map_err(|e| fail(Path::new(""), e))?;
    let agent = agent_token(&set).map_err(|e| fail(Path::new(""), e))?;

    for d in &b.deny {
        if !d.path.exists() {
            if d.make {
                std::fs::create_dir_all(&d.path).map_err(|e| fail(&d.path, e))?;
            } else {
                report.absent.push(d.path.clone());
                continue;
            }
        }
        // Noté avant d'être posé : une pose interrompue est dans le registre.
        let owner_before = aces(&d.path)
            .map(|a| deny_state(&a, &b.sid, inheritance(d.scope, d.path.is_dir())).1)
            .unwrap_or(true);
        reg.record(Posed::Deny {
            path: d.path.clone(),
            sid: b.sid.clone(),
            scope: d.scope,
            owner_rights: !owner_before,
            at: now_ms(),
        });
        reg.save(register).map_err(|e| fail(register, e))?;
        // Avant que la règle se propage : les fichiers liés en dur gardent en explicite les refus qu'ils portent.
        if d.scope == Scope::Tree && d.path.is_dir() {
            let posed_already = aces(&d.path)
                .map(|a| deny_state(&a, &b.sid, inheritance(d.scope, true)).0)
                .unwrap_or(false);
            if !posed_already {
                for f in linked_files(&d.path) {
                    hold_links(&f, Some(&b.sid), &user, &mut reg, register)
                        .map_err(|r| Refusal::new(f.clone(), r))?;
                }
            }
        }
        let applied = deny(&d.path, &set, d.scope, &user, Some(&agent), progress)
            .map_err(|r| Refusal::new(d.path.clone(), r))?;
        for (p, owner_rights) in &applied.protected {
            reg.record(Posed::Deny {
                path: p.clone(),
                sid: b.sid.clone(),
                scope: Scope::Tree,
                owner_rights: *owner_rights,
                at: now_ms(),
            });
        }
        if !applied.protected.is_empty() {
            reg.save(register).map_err(|e| fail(register, e))?;
        }
        if applied.changed {
            report.changed.push(d.path.clone());
        } else {
            report.kept.push(d.path.clone());
        }
    }
    for r in &b.readable {
        if !r.exists() {
            report.absent.push(r.clone());
            continue;
        }
        reg.record(Posed::Read {
            path: r.clone(),
            sid: b.sid.clone(),
            at: now_ms(),
        });
        reg.save(register).map_err(|e| fail(register, e))?;
        let changed = allow_read(r, &set).map_err(|why| Refusal::new(r.clone(), why))?;
        if changed {
            report.changed.push(r.clone());
        } else {
            report.kept.push(r.clone());
        }
    }
    for l in &b.low {
        std::fs::create_dir_all(l).map_err(|e| fail(l, e))?;
        let low_before = is_low(l).map_err(|e| fail(l, e))?;
        if !low_before {
            let was = label(l).map_err(|e| fail(l, e))?;
            reg.record(Posed::Low {
                path: l.clone(),
                was,
                at: now_ms(),
            });
            reg.save(register).map_err(|e| fail(register, e))?;
        }
        match label_low(l, progress).map_err(|r| Refusal::new(l.clone(), r))? {
            Some(_) => report.changed.push(l.clone()),
            None => report.kept.push(l.clone()),
        }
    }
    // Les chemins gardés, après l'étiquette « bas » de leur dossier : faits s'ils manquent (un agent ne les fera pas à
    // sa façon), puis refusés en écriture, et leur dossier refuse qu'on les efface.
    for k in &b.kept {
        let Some(dir) = k.parent().map(Path::to_path_buf) else {
            continue;
        };
        if !dir.is_dir() {
            report.absent.push(k.clone());
            continue;
        }
        if !k.exists() {
            let made = if super::kept_is_dir(k) {
                std::fs::create_dir_all(k)
            } else {
                std::fs::OpenOptions::new()
                    .write(true)
                    .create_new(true)
                    .open(k)
                    .map(|_| ())
            };
            if let Err(e) = made {
                if !k.exists() {
                    return Err(fail(k, e));
                }
            }
        }
        for (path, parent) in [(dir, true), (k.clone(), false)] {
            let flags = keep_flags(path.is_dir(), parent);
            let mask = if parent { KEEP_PARENT_MASK } else { KEEP_MASK };
            let (held, owner_before) = aces(&path)
                .map(|a| keep_state(&a, &b.sid, mask, flags))
                .unwrap_or((false, true));
            if held {
                continue;
            }
            reg.record(Posed::Kept {
                path: path.clone(),
                sid: b.sid.clone(),
                parent,
                owner_rights: !owner_before,
                at: now_ms(),
            });
            reg.save(register).map_err(|e| fail(register, e))?;
            keep(&path, &set, parent, &user).map_err(|r| Refusal::new(path.clone(), r))?;
        }
        let g = granted(k, &agent).map_err(|e| fail(k, e))?;
        if g & (FILE_WRITE_DATA | 0x0001_0000 | WRITE_DAC) != 0 {
            return Err(Refusal::new(
                k.clone(),
                Reason::AceRefused {
                    error: format!("the rule doesn't hold on {} ({g:#x})", k.display()),
                },
            ));
        }
        report.changed.push(k.clone());
    }
    Ok(report)
}

// ——— Le retrait (WB-5, ESC-713) ———

/// Ce qu'un retrait a fait d'une ligne du registre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unposed {
    /// Retirée.
    Removed,
    /// Plus là (retirée à la main, ou changée depuis) : rien n'est touché.
    Absent,
    /// Le chemin n'existe plus (un dossier retiré ou déplacé).
    Gone,
}

/// `acl` sans les ACE d'index `drop`, en une copie à nous (alignée).
fn without(acl: *mut ACL, drop: &[u32]) -> io::Result<Vec<u32>> {
    // SAFETY: une ACL valide, de `AclSize` octets ; la copie a sa taille, et `DeleteAce` y travaille seule.
    unsafe {
        let size = (*acl).AclSize as usize;
        let mut buf = vec![0u32; size.div_ceil(4)];
        std::ptr::copy_nonoverlapping(acl as *const u8, buf.as_mut_ptr() as *mut u8, size);
        let p = buf.as_mut_ptr() as *mut ACL;
        let mut drop = drop.to_vec();
        drop.sort_unstable();
        drop.dedup();
        for i in drop.into_iter().rev() {
            if DeleteAce(p, i) == 0 {
                return Err(last_error("DeleteAce"));
            }
        }
        Ok(buf)
    }
}

/// Une ACL vide (un SACL sans étiquette).
fn empty_acl() -> io::Result<Vec<u32>> {
    let mut buf = vec![0u32; 4];
    // SAFETY: un tampon de 16 octets, assez pour l'en-tête d'une ACL.
    if unsafe { InitializeAcl(buf.as_mut_ptr() as *mut ACL, 16, ACL_REVISION) } == 0 {
        return Err(last_error("InitializeAcl"));
    }
    Ok(buf)
}

/// Le nombre d'objets sous `path`, pour l'avancée (1 pour un fichier).
fn count(path: &Path) -> u64 {
    if path.is_dir() {
        walk(path).total
    } else {
        1
    }
}

/// Retire ce que dit `p`, et l'ACE `OWNER RIGHTS` posée avec sa règle quand `with_owner` (aucune autre règle d'Escouade
/// ne reste sur le chemin). **Seulement ce qu'Escouade a posé** : une ACE de refus ou de lecture pour un SID d'ensemble
/// d'Escouade (`is_set_sid`), non héritée, avec les drapeaux de sa pose ; l'ACE `OWNER RIGHTS` qu'elle a ajoutée ;
/// l'étiquette « bas » à lui du chemin, remise comme elle était. Une ACE étrangère, même pour un SID `S-1-9-…`, reste.
/// Le retrait se propage à ce qui est dessous (les ACE et l'étiquette héritées partent avec).
pub fn unpose(
    p: &Posed,
    with_owner: bool,
    progress: &mut dyn FnMut(&Progress<'_>),
) -> Result<Unposed, String> {
    let path = p.path();
    if std::fs::symlink_metadata(path).is_err() {
        return Ok(Unposed::Gone);
    }
    match p {
        Posed::Deny { sid, .. } | Posed::Read { sid, .. } if !super::is_set_sid(sid) => {
            Ok(Unposed::Absent)
        }
        Posed::Deny { sid, scope, .. } => {
            let flags = inheritance(*scope, path.is_dir());
            let d = Descriptor::read(path, DACL_SECURITY_INFORMATION).map_err(|e| e.to_string())?;
            let list = aces_of(d.dacl());
            let mut drop = Vec::new();
            for (i, a) in list.iter().enumerate() {
                let rule = a.kind == ACCESS_DENIED_ACE_TYPE
                    && !a.inherited()
                    && a.sid == *sid
                    && a.flags == flags
                    && a.mask & DENY_MASK == DENY_MASK;
                let owner = with_owner
                    && a.kind == ACCESS_ALLOWED_ACE_TYPE
                    && !a.inherited()
                    && a.sid == OWNER_RIGHTS
                    && a.mask == FULL_CONTROL;
                if rule || owner {
                    drop.push(i as u32);
                }
            }
            let has_rule = list
                .iter()
                .enumerate()
                .any(|(i, a)| drop.contains(&(i as u32)) && a.kind == ACCESS_DENIED_ACE_TYPE);
            if !has_rule {
                // Un retrait interrompu a pu ôter la règle du dossier sans la propager : ce qui est dessous garde
                // l'ACE héritée tant que l'héritage n'est pas reposé.
                if *scope == Scope::Tree && path.is_dir() {
                    tree_set(
                        path,
                        DACL_SECURITY_INFORMATION,
                        d.dacl(),
                        std::ptr::null(),
                        count(path),
                        progress,
                    )?;
                }
                return Ok(Unposed::Absent);
            }
            let new = without(d.dacl(), &drop).map_err(|e| e.to_string())?;
            let total = if *scope == Scope::Tree {
                count(path)
            } else {
                1
            };
            tree_set(
                path,
                DACL_SECURITY_INFORMATION,
                new.as_ptr() as *const ACL,
                std::ptr::null(),
                total,
                progress,
            )?;
            Ok(Unposed::Removed)
        }
        Posed::Read { sid, .. } => {
            let d = Descriptor::read(path, DACL_SECURITY_INFORMATION).map_err(|e| e.to_string())?;
            let drop: Vec<u32> = aces_of(d.dacl())
                .iter()
                .enumerate()
                .filter(|(_, a)| {
                    a.kind == ACCESS_ALLOWED_ACE_TYPE
                        && !a.inherited()
                        && a.sid == *sid
                        && a.flags == 0
                        && a.mask == READ_MASK
                })
                .map(|(i, _)| i as u32)
                .collect();
            if drop.is_empty() {
                return Ok(Unposed::Absent);
            }
            let new = without(d.dacl(), &drop).map_err(|e| e.to_string())?;
            tree_set(
                path,
                DACL_SECURITY_INFORMATION,
                new.as_ptr() as *const ACL,
                std::ptr::null(),
                1,
                progress,
            )?;
            Ok(Unposed::Removed)
        }
        Posed::Kept { sid, .. } if !super::is_set_sid(sid) => Ok(Unposed::Absent),
        Posed::Kept {
            sid,
            parent,
            owner_rights,
            ..
        } => {
            let flags = keep_flags(path.is_dir(), *parent);
            let mask = if *parent { KEEP_PARENT_MASK } else { KEEP_MASK };
            let d = Descriptor::read(path, DACL_SECURITY_INFORMATION).map_err(|e| e.to_string())?;
            let list = aces_of(d.dacl());
            let rule = |a: &Ace| {
                a.kind == ACCESS_DENIED_ACE_TYPE
                    && !a.inherited()
                    && a.sid == *sid
                    && a.flags == flags
                    && a.mask == mask
            };
            if !list.iter().any(rule) {
                return Ok(Unposed::Absent);
            }
            let drop: Vec<u32> = list
                .iter()
                .enumerate()
                .filter(|(_, a)| {
                    rule(a)
                        || (*owner_rights
                            && a.kind == ACCESS_ALLOWED_ACE_TYPE
                            && !a.inherited()
                            && a.sid == OWNER_RIGHTS
                            && a.flags == flags
                            && a.mask == FULL_CONTROL)
                })
                .map(|(i, _)| i as u32)
                .collect();
            let new = without(d.dacl(), &drop).map_err(|e| e.to_string())?;
            let total = if flags != 0 { count(path) } else { 1 };
            tree_set(
                path,
                DACL_SECURITY_INFORMATION,
                new.as_ptr() as *const ACL,
                std::ptr::null(),
                total,
                progress,
            )?;
            Ok(Unposed::Removed)
        }
        Posed::Low { was, .. } => {
            let d =
                Descriptor::read(path, LABEL_SECURITY_INFORMATION).map_err(|e| e.to_string())?;
            let ours = aces_of(d.sacl()).iter().any(|a| {
                a.kind == SYSTEM_MANDATORY_LABEL_ACE_TYPE
                    && !a.inherited()
                    && a.sid == LOW_INTEGRITY
            });
            if !ours {
                return Ok(Unposed::Absent);
            }
            // L'étiquette d'avant, ou aucune.
            let before = match was {
                Some(sddl) => {
                    let w = wide(sddl);
                    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
                    // SAFETY: `w` est terminé par un zéro ; `sd` est libéré par `Local`.
                    if unsafe {
                        ConvertStringSecurityDescriptorToSecurityDescriptorW(
                            w.as_ptr(),
                            1,
                            &mut sd,
                            std::ptr::null_mut(),
                        )
                    } == 0
                    {
                        return Err(io::Error::last_os_error().to_string());
                    }
                    Some(Descriptor { sd: Local(sd) })
                }
                None => None,
            };
            let empty = empty_acl().map_err(|e| e.to_string())?;
            let sacl = match before.as_ref().map(|b| b.sacl()) {
                Some(s) if !s.is_null() => s as *const ACL,
                _ => empty.as_ptr() as *const ACL,
            };
            tree_set(
                path,
                LABEL_SECURITY_INFORMATION,
                std::ptr::null(),
                sacl,
                count(path),
                progress,
            )?;
            Ok(Unposed::Removed)
        }
    }
}

/// Ce qu'a fait un retrait (`retire`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Retired {
    /// Les chemins dont une règle ou une étiquette a été retirée.
    pub removed: Vec<PathBuf>,
    /// Ceux qui n'avaient plus ce qui était noté (rien touché).
    pub absent: Vec<PathBuf>,
    /// Ceux qui n'existent plus : leur ligne est ôtée du registre.
    pub gone: Vec<PathBuf>,
    /// Ceux dont le retrait a échoué : leur ligne reste, le rattrapage suivant les reprend.
    pub failed: Vec<(PathBuf, String)>,
}

/// Retire ce que le registre `register` tient et que `wanted` ne veut plus (WB-5) : quand un projet n'est plus privé,
/// est retiré, quand plus aucun projet privé n'existe (`Wanted::nothing`, la désinstallation aussi), et au démarrage
/// d'Escouade. `wanted` est lu sous le verrou des poses : une pose qui la précède y est vue, une qui la suit repose ce
/// qu'il lui faut. Chaque ligne est ôtée du registre une fois retirée, pas avant : un retrait interrompu reprend au
/// rattrapage suivant. Ne retire jamais ce que le registre ne tient pas (`unpose`).
pub fn retire(
    register: &Path,
    wanted: impl FnOnce() -> Wanted,
    progress: &mut dyn FnMut(&Progress<'_>),
) -> io::Result<Retired> {
    let mut out = Retired::default();
    let _one = POSING.lock();
    let mut reg = Register::load(register)?;
    if reg.posed.is_empty() {
        return Ok(out);
    }
    let wanted = wanted();
    let mut tried: Vec<Posed> = Vec::new();
    while let Some(p) = reg
        .posed
        .iter()
        .find(|p| !wanted.keeps(p) && !tried.contains(p))
        .cloned()
    {
        tried.push(p.clone());
        // L'ACE `OWNER RIGHTS` part avec la dernière règle d'Escouade sur le chemin : une autre la garde.
        let mut with_owner = matches!(
            p,
            Posed::Deny {
                owner_rights: true,
                ..
            }
        );
        if with_owner {
            if let Some(i) = reg.other_deny_on(&p) {
                if let Posed::Deny { owner_rights, .. } = &mut reg.posed[i] {
                    *owner_rights = true;
                }
                with_owner = false;
            }
        }
        let path = p.path().to_path_buf();
        match unpose(&p, with_owner, progress) {
            Ok(done) => {
                reg.forget(&p);
                match done {
                    Unposed::Removed => out.removed.push(path),
                    Unposed::Absent => out.absent.push(path),
                    Unposed::Gone => out.gone.push(path),
                }
            }
            Err(e) => out.failed.push((path, e)),
        }
        reg.save(register)?;
    }
    Ok(out)
}

/// Les ACE que `path` a héritées d'ailleurs remplacées par celles de son dossier (les siennes gardées), et ce qui est
/// dessous de même : un fichier ou un dossier déplacé dans un dossier refusé depuis le même volume y garde son ACL, sans
/// la règle (WB-5).
fn inherit_again(path: &Path, d: &Descriptor) -> Result<(), String> {
    let inherited: Vec<u32> = aces_of(d.dacl())
        .iter()
        .enumerate()
        .filter(|(_, a)| a.inherited())
        .map(|(i, _)| i as u32)
        .collect();
    let empty;
    let acl = if d.dacl().is_null() {
        empty = empty_acl().map_err(|e| e.to_string())?;
        empty.as_ptr() as *const ACL
    } else {
        empty = without(d.dacl(), &inherited).map_err(|e| e.to_string())?;
        empty.as_ptr() as *const ACL
    };
    tree_set(
        path,
        DACL_SECURITY_INFORMATION | UNPROTECTED_DACL_SECURITY_INFORMATION,
        acl,
        std::ptr::null(),
        count(path),
        &mut |_| {},
    )
}

/// Si le DACL de `path` est **vraiment** protégé (l'héritage coupé, `SE_DACL_PROTECTED` dans ce qui est stocké).
///
/// Pas par `GetNamedSecurityInfoW` : pour un objet dont le DACL n'est pas « auto-hérité » (né dans un dossier comme le
/// `TEMP` des runners de GitHub, dont le DACL n'a pas `SE_DACL_AUTO_INHERITED`), le fournisseur de Windows (MARTA)
/// compare ses ACE à celles de son dossier et, dès qu'elles diffèrent (l'objet a été déplacé), le dit protégé sans
/// qu'il le soit. `GetFileSecurityW` rend le descripteur tel qu'il est (WB-7, ESC-718).
fn stored_protected(path: &Path) -> io::Result<bool> {
    let mut buf = stored(path, DACL_SECURITY_INFORMATION)?;
    // SAFETY: un descripteur valide, dans `buf`.
    let control = unsafe { control_of(buf.as_mut_ptr() as PSECURITY_DESCRIPTOR) };
    Ok(control & SE_DACL_PROTECTED != 0)
}

/// Le descripteur de `path` (`info`) tel qu'il est stocké, par `GetFileSecurityW` : pas recomposé par MARTA (voir
/// `stored_protected`). Un descripteur « auto-relatif », dans le tampon rendu.
pub(crate) fn stored(path: &Path, info: OBJECT_SECURITY_INFORMATION) -> io::Result<Vec<u8>> {
    use windows_sys::Win32::Security::GetFileSecurityW;
    let w = wide(path);
    let mut needed = 0u32;
    // SAFETY: `w` est terminé par un zéro ; un tampon nul demande sa taille.
    unsafe { GetFileSecurityW(w.as_ptr(), info, std::ptr::null_mut(), 0, &mut needed) };
    if needed == 0 {
        return Err(io::Error::last_os_error());
    }
    let mut buf = vec![0u8; needed as usize];
    // SAFETY: `buf` a la taille demandée.
    if unsafe {
        GetFileSecurityW(
            w.as_ptr(),
            info,
            buf.as_mut_ptr() as PSECURITY_DESCRIPTOR,
            needed,
            &mut needed,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(buf)
}

/// Les drapeaux de contrôle du descripteur `sd`.
///
/// # Safety
/// `sd` montre un descripteur valide.
unsafe fn control_of(sd: PSECURITY_DESCRIPTOR) -> u16 {
    let mut control = 0u16;
    let mut revision = 0u32;
    GetSecurityDescriptorControl(sd, &mut control, &mut revision);
    control
}

/// Si `d` tient la règle de refus de `sid` : à lui, ou héritée sans accord à lui, qui passerait avant elle (l'ordre
/// canonique met les ACE propres à l'objet devant celles qu'il hérite). Un accord à lui pour `sid` même (un fichier
/// donné en lecture à son ensemble, `Posed::Read`) est voulu : l'objet est laissé.
fn holds_rule(d: &Descriptor, sid: &str) -> bool {
    let aces = aces_of(d.dacl());
    let own_read = aces
        .iter()
        .any(|a| a.kind == ACCESS_ALLOWED_ACE_TYPE && !a.inherited() && a.sid == sid);
    let deny = |own: bool| {
        aces.iter().any(|a| {
            a.kind == ACCESS_DENIED_ACE_TYPE
                && a.inherited() != own
                && a.sid == sid
                && a.mask & DENY_MASK == DENY_MASK
        })
    };
    own_read || deny(true) || (deny(false) && !own_grants(&aces))
}

/// Si `aces` porte un accord propre à l'objet (pas hérité) qui ouvrirait à l'agent d'un ensemble : pas celui d'un
/// SID d'ensemble (une lecture donnée par Escouade à un ensemble n'ouvre rien aux autres).
fn own_grants(aces: &[Ace]) -> bool {
    aces.iter()
        .any(|a| a.kind == ACCESS_ALLOWED_ACE_TYPE && !a.inherited() && !super::is_set_sid(&a.sid))
}

/// Ce qui est dans un dossier refusé à `sid` et ne tient pas sa règle (déplacé là depuis le même volume) la reprend :
/// l'héritage de son dossier, sauf s'il le coupe vraiment (`stored_protected`) ou s'il porte des accords à lui :
/// alors sa propre règle, notée dans `reg`, comme un sous-dossier à l'héritage coupé à la pose. Un accord à lui
/// passerait avant le refus hérité : c'est ce que deviennent, une fois déplacées, les ACE d'un objet né sous un DACL
/// qui n'est pas « auto-hérité » (le `TEMP` des runners de GitHub, la racine d'un disque) : rien ne les dit héritées.
/// Un fichier lié en dur garde d'abord ses refus (`hold_links`). Avec `deep`, ce qui est sous un dossier repris est vu
/// aussi. Rend s'il a été repris.
fn take_rule_again(
    p: &Path,
    sid: &str,
    user: &Token,
    reg: &mut Register,
    register: &Path,
    deep: bool,
) -> Result<bool, Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    let dir = p.is_dir();
    let desc =
        Descriptor::read(p, DACL_SECURITY_INFORMATION).map_err(|e| refused(e.to_string()))?;
    let taken = if holds_rule(&desc, sid) {
        false
    } else {
        take_rule(p, &desc, dir, sid, user, reg, register)?;
        true
    };
    // Ce qui est sous un dossier repris a pu venir avec lui, sous le même DACL.
    if deep && dir && taken {
        for e in std::fs::read_dir(p)
            .map_err(|e| refused(e.to_string()))?
            .flatten()
        {
            let Ok(t) = e.file_type() else { continue };
            if !t.is_symlink() {
                take_rule_again(&e.path(), sid, user, reg, register, true)?;
            }
        }
    }
    Ok(taken)
}

/// La règle reprise par `p` (`take_rule_again`).
fn take_rule(
    p: &Path,
    desc: &Descriptor,
    dir: bool,
    sid: &str,
    user: &Token,
    reg: &mut Register,
    register: &Path,
) -> Result<(), Reason> {
    let refused = |e: String| Reason::AceRefused { error: e };
    if stored_protected(p).map_err(|e| refused(e.to_string()))? || own_grants(&aces_of(desc.dacl()))
    {
        let set = parse_sid(sid).map_err(|e| refused(e.to_string()))?;
        let owner_before = deny_state(&aces_of(desc.dacl()), sid, inheritance(Scope::Tree, dir)).1;
        reg.record(Posed::Deny {
            path: p.to_path_buf(),
            sid: sid.to_string(),
            scope: Scope::Tree,
            owner_rights: !owner_before,
            at: now_ms(),
        });
        reg.save(register).map_err(|e| refused(e.to_string()))?;
        let a = deny(p, &set, Scope::Tree, user, None, &mut |_| {})?;
        for (q, owner_rights) in a.protected {
            reg.record(Posed::Deny {
                path: q,
                sid: sid.to_string(),
                scope: Scope::Tree,
                owner_rights,
                at: now_ms(),
            });
        }
        reg.save(register).map_err(|e| refused(e.to_string()))?;
        return Ok(());
    }
    let linked = if dir {
        linked_files(p)
    } else if links(p) > 1 {
        vec![p.to_path_buf()]
    } else {
        Vec::new()
    };
    for f in linked {
        hold_links(&f, Some(sid), user, reg, register)?;
    }
    // Relu : ce que `hold_links` y a ajouté reste (seules les ACE héritées sont recalculées).
    let desc =
        Descriptor::read(p, DACL_SECURITY_INFORMATION).map_err(|e| refused(e.to_string()))?;
    inherit_again(p, &desc).map_err(refused)
}

/// Au démarrage d'un agent clôturé (WB-5) : le haut de chaque chemin refusé de sa barrière `b` (ce qui est directement
/// dedans) porte-t-il la règle héritée ? Ce qui ne la porte pas (déplacé là depuis le même volume) la reçoit, avec ce
/// qui est dessous ; s'il coupe vraiment l'héritage (lu tel qu'il est stocké, `stored_protected`), sa propre règle. Un
/// sous-dossier qui a déjà sa règle (`deny` à la pose) est laissé. Rend ce qui a été repris.
///
/// Un fichier lié en dur, ou un dossier qui en tient, garde d'abord en explicite les refus qu'il porte (`hold_links`),
/// notés dans le registre `register`.
pub fn reinherit(b: &Barrier, register: &Path) -> Result<Vec<PathBuf>, Refusal> {
    let _one = POSING.lock();
    let mut reg = Register::load(register).map_err(|e| {
        Refusal::new(
            register,
            Reason::AceRefused {
                error: e.to_string(),
            },
        )
    })?;
    reinherit_in(b, &mut reg, register)
}

/// `reinherit`, le verrou des poses tenu et le registre lu.
fn reinherit_in(b: &Barrier, reg: &mut Register, register: &Path) -> Result<Vec<PathBuf>, Refusal> {
    let mut fixed = Vec::new();
    let mut user: Option<Token> = None;
    for d in &b.deny {
        if !d.path.is_dir() {
            continue;
        }
        let Ok(it) = std::fs::read_dir(&d.path) else {
            continue;
        };
        for e in it.flatten() {
            let Ok(t) = e.file_type() else { continue };
            if t.is_symlink() || (d.scope == Scope::Files && t.is_dir()) {
                continue;
            }
            let p = e.path();
            if user.is_none() {
                user = Some(user_token().map_err(|e| {
                    Refusal::new(
                        p.clone(),
                        Reason::AceRefused {
                            error: e.to_string(),
                        },
                    )
                })?);
            }
            let u = user.as_ref().expect("the user's token");
            if take_rule_again(&p, &b.sid, u, reg, register, true)
                .map_err(|r| Refusal::new(p.clone(), r))?
            {
                fixed.push(p);
            }
        }
    }
    Ok(fixed)
}

/// Ce qu'a fait « Réparer la barrière » (`repair`).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Repaired {
    /// Les chemins refusés repris en entier.
    pub paths: Vec<PathBuf>,
    /// Les objets parcourus.
    pub objects: u64,
    /// Ceux qui n'ont pas pu l'être, et pourquoi.
    pub failed: Vec<(PathBuf, String)>,
}

/// « Réparer la barrière » (WB-5) : l'héritage de chaque règle de refus du registre reposé sur tout le dossier, avec
/// l'avancée ; ce qui y a été déplacé depuis le même volume reprend la règle. Rien n'est ajouté : seules les règles
/// déjà notées se propagent.
pub fn repair(register: &Path, progress: &mut dyn FnMut(&Progress<'_>)) -> io::Result<Repaired> {
    let _one = POSING.lock();
    let mut reg = Register::load(register)?;
    let mut out = Repaired::default();
    let user = user_token()?;
    let denies: Vec<(PathBuf, Scope, String)> = reg
        .posed
        .iter()
        .filter_map(|p| match p {
            Posed::Deny {
                path, scope, sid, ..
            } if path.is_dir() && super::is_set_sid(sid) => {
                Some((path.clone(), *scope, sid.clone()))
            }
            _ => None,
        })
        .collect();
    let keys: Vec<String> = denies
        .iter()
        .filter(|d| d.1 == Scope::Tree)
        .map(|d| super::key_of(&d.0))
        .collect();
    let mut done: Vec<String> = Vec::new();
    for (path, scope, sid) in denies {
        let key = super::key_of(&path);
        if done.contains(&key) {
            continue;
        }
        let Ok(d) = Descriptor::read(&path, DACL_SECURITY_INFORMATION) else {
            continue;
        };
        if scope == Scope::Files {
            // Les fichiers directement dedans.
            let one = Barrier {
                sid,
                deny: vec![super::Deny {
                    path: path.clone(),
                    scope,
                    make: false,
                }],
                ..Barrier::default()
            };
            if let Err(r) = reinherit_in(&one, &mut reg, register) {
                out.failed.push((r.path, format!("{:?}", r.reason)));
            }
            continue;
        }
        // Sous une autre règle reprise en entier, il l'est avec elle, sauf s'il coupe l'héritage.
        if !d.protected() && keys.iter().any(|k| *k != key && super::under(&key, k)) {
            continue;
        }
        done.push(key);
        let w = walk(&path);
        out.objects += w.total;
        // Ses fichiers liés en dur gardent d'abord en explicite les refus qu'ils portent (`hold_links`).
        let mut held = true;
        for f in linked_files(&path) {
            if let Err(r) = hold_links(&f, Some(&sid), &user, &mut reg, register) {
                out.failed.push((f, format!("{r:?}")));
                held = false;
            }
        }
        if !held {
            continue;
        }
        match tree_set(
            &path,
            DACL_SECURITY_INFORMATION,
            d.dacl(),
            std::ptr::null(),
            w.total,
            progress,
        ) {
            Ok(()) => {
                // Ce que la propagation saute ou ne suffit pas à refuser : un objet vraiment protégé, et un objet né
                // sous un DACL qui n'est pas « auto-hérité », que Windows dit protégé une fois déplacé et dont les ACE
                // passent pour des accords à lui. Chacun reprend la règle (`take_rule_again`).
                let mut stack = vec![path.clone()];
                while let Some(dir) = stack.pop() {
                    let Ok(it) = std::fs::read_dir(&dir) else {
                        continue;
                    };
                    for e in it.flatten() {
                        let Ok(t) = e.file_type() else { continue };
                        if t.is_symlink() {
                            continue;
                        }
                        let q = e.path();
                        if let Err(r) = take_rule_again(&q, &sid, &user, &mut reg, register, false)
                        {
                            out.failed.push((q.clone(), format!("{r:?}")));
                        }
                        if t.is_dir() {
                            stack.push(q);
                        }
                    }
                }
                out.paths.push(path)
            }
            Err(e) => out.failed.push((path, e)),
        }
    }
    Ok(out)
}

/// `allow_read`, noté d'abord dans le registre `register` pour être retiré (WB-5) : un fichier qu'Escouade écrit pour
/// un agent dans un dossier refusé à son ensemble une fois sa barrière posée (une image collée dans sa vue terminal).
pub fn allow_read_noted(path: &Path, sid: &str, register: &Path) -> Result<bool, Refusal> {
    let fail = |e: io::Error| {
        Refusal::new(
            path,
            Reason::AceRefused {
                error: e.to_string(),
            },
        )
    };
    if !super::is_set_sid(sid) {
        return Err(fail(io::Error::other(format!("{sid} is not a set's SID"))));
    }
    let set = parse_sid(sid).map_err(fail)?;
    let _one = POSING.lock();
    let mut reg = Register::load(register).map_err(fail)?;
    reg.record(Posed::Read {
        path: path.to_path_buf(),
        sid: sid.to_string(),
        at: now_ms(),
    });
    reg.save(register).map_err(fail)?;
    allow_read(path, &set).map_err(|r| Refusal::new(path, r))
}
