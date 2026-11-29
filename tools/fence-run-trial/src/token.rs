//! Le jeton B2 de la maquette (`docs/windows-isolation/maquette.ps1`, `R3`), dérivé du jeton de l'appelant.
//!
//! - **Restreint** (`CreateRestrictedToken`) : sa liste de SID restrictifs porte l'utilisateur, sa session, les groupes
//!   ordinaires (Tout le monde, Utilisateurs authentifiés, Utilisateurs, Interactif, RESTRICTED) et le SID de son
//!   ensemble. Un accès doit passer deux fois : par les SID ordinaires du jeton, puis par cette liste. Une ACE de refus
//!   pour le SID de l'ensemble ferme donc un dossier au jeton, et à lui seul.
//! - **En faible intégrité** (`S-1-16-4096`) : il n'écrit plus dans un objet de niveau moyen (un fichier, un
//!   processus de l'utilisateur), sauf là où l'étiquette « bas » est posée.
//! - **Un DACL par défaut à lui** (ce que reçoit chaque objet sans héritage qu'il crée : ses processus, ses fils, ses
//!   tubes) : SYSTEM, `LOCAL` (`S-1-2-0`) et le SID de l'ensemble, et `OWNER RIGHTS` réduit à la lecture du
//!   descripteur. `LOCAL` est un SID ordinaire du jeton mais pas de la liste restrictive : la première passe le
//!   trouve chez tous, la seconde ne trouve que le SID de l'ensemble. Un agent d'un **autre** ensemble (même
//!   utilisateur, même niveau « bas ») ne s'ouvre donc pas les processus de celui-ci ; avec le DACL par défaut de
//!   l'utilisateur, qui accorde le SID de l'utilisateur présent dans les deux passes, il se les ouvre (voir les tests).
//!
//! `CreateProcessAsUser` avec une version restreinte du jeton de l'appelant ne demande aucun privilège.

use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::ConvertStringSecurityDescriptorToSecurityDescriptorW;
use windows_sys::Win32::Security::{
    CreateRestrictedToken, GetSecurityDescriptorDacl, SetTokenInformation, TokenDefaultDacl,
    TokenIntegrityLevel, ACL, PSECURITY_DESCRIPTOR, SID_AND_ATTRIBUTES, TOKEN_ADJUST_DEFAULT,
    TOKEN_ASSIGN_PRIMARY, TOKEN_DEFAULT_DACL, TOKEN_DUPLICATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::sid::{current_user, logon_sid, Sid};
use crate::wide::{last_error, wide};

/// Le niveau d'intégrité « bas ».
pub const LOW_INTEGRITY: &str = "S-1-16-4096";
/// L'attribut d'un SID d'intégrité.
const SE_GROUP_INTEGRITY: u32 = 0x20;
/// Les groupes ordinaires que les ACL du poste accordent : Tout le monde, Utilisateurs authentifiés, Utilisateurs,
/// Interactif, RESTRICTED.
pub const ORDINARY_GROUPS: [&str; 5] =
    ["S-1-1-0", "S-1-5-11", "S-1-5-32-545", "S-1-5-4", "S-1-5-12"];

/// Ce que le jeton porte.
#[derive(Clone, Debug)]
pub struct TokenSpec {
    /// Le SID de l'ensemble, dans la liste restrictive.
    pub set_sid: Sid,
    /// En faible intégrité (B2) ; faux : B0, pour comparer.
    pub low: bool,
    /// Le DACL par défaut de l'utilisateur au lieu du nôtre (pour montrer ce que le nôtre ferme).
    pub user_default_dacl: bool,
}

impl TokenSpec {
    /// B2 : faible intégrité et notre DACL par défaut.
    pub fn b2(set_sid: Sid) -> TokenSpec {
        TokenSpec {
            set_sid,
            low: true,
            user_default_dacl: false,
        }
    }
}

/// Un jeton, fermé à la fin.
pub struct Token(HANDLE);

impl Token {
    pub fn handle(&self) -> HANDLE {
        self.0
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: le jeton est à nous.
        unsafe { CloseHandle(self.0) };
    }
}

/// Le DACL par défaut du jeton, en SDDL (voir le haut du module).
pub fn default_dacl_sddl(set_sid: &Sid) -> String {
    format!("D:(A;;GA;;;SY)(A;;GA;;;S-1-2-0)(A;;GA;;;{set_sid})(A;;RC;;;S-1-3-4)")
}

/// Dérive le jeton de celui du processus courant.
pub fn derive(spec: &TokenSpec) -> io::Result<Token> {
    let mut own: HANDLE = std::ptr::null_mut();
    let access = TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT;
    // SAFETY: le pseudo-handle du processus courant ; `own` est fermé par Token.
    if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut own) } == 0 {
        return Err(last_error("OpenProcessToken"));
    }
    let own = Token(own);

    let mut sids = vec![current_user()?, logon_sid()?, spec.set_sid.clone()];
    for g in ORDINARY_GROUPS {
        sids.push(Sid::parse(g)?);
    }
    let list: Vec<SID_AND_ATTRIBUTES> = sids
        .iter()
        .map(|s| SID_AND_ATTRIBUTES {
            Sid: s.as_psid(),
            Attributes: 0,
        })
        .collect();
    let mut restricted: HANDLE = std::ptr::null_mut();
    // SAFETY: `list` et les SID qu'elle montre vivent jusqu'à la fin de l'appel.
    let ok = unsafe {
        CreateRestrictedToken(
            own.handle(),
            0,
            0,
            std::ptr::null(),
            0,
            std::ptr::null(),
            list.len() as u32,
            list.as_ptr(),
            &mut restricted,
        )
    };
    if ok == 0 {
        return Err(last_error("CreateRestrictedToken"));
    }
    let token = Token(restricted);

    if !spec.user_default_dacl {
        set_default_dacl(&token, &default_dacl_sddl(&spec.set_sid))?;
    }
    if spec.low {
        let low = Sid::parse(LOW_INTEGRITY)?;
        let label = TOKEN_MANDATORY_LABEL {
            Label: SID_AND_ATTRIBUTES {
                Sid: low.as_psid(),
                Attributes: SE_GROUP_INTEGRITY,
            },
        };
        let size = std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32 + low.len();
        // SAFETY: `label` et le SID qu'il montre vivent jusqu'à la fin de l'appel.
        if unsafe {
            SetTokenInformation(
                token.handle(),
                TokenIntegrityLevel,
                &label as *const _ as _,
                size,
            )
        } == 0
        {
            return Err(last_error("SetTokenInformation (TokenIntegrityLevel)"));
        }
    }
    Ok(token)
}

fn set_default_dacl(token: &Token, sddl: &str) -> io::Result<()> {
    let w = wide(sddl);
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `w` est terminé par un zéro ; `sd` est libéré par LocalFree après l'appel qui le lit.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w.as_ptr(),
            1,
            &mut sd,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(last_error("SDDL du DACL par défaut"));
        }
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted);
        let info = TOKEN_DEFAULT_DACL { DefaultDacl: dacl };
        let ok = SetTokenInformation(
            token.handle(),
            TokenDefaultDacl,
            &info as *const _ as _,
            std::mem::size_of::<TOKEN_DEFAULT_DACL>() as u32,
        );
        LocalFree(sd as _);
        if ok == 0 {
            return Err(last_error("SetTokenInformation (TokenDefaultDacl)"));
        }
    }
    Ok(())
}
