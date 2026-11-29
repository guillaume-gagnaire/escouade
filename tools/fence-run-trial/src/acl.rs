//! Les ACL des dossiers du projet d'essai : un DACL protégé, une ACE de refus héritée pour le SID d'un ensemble,
//! l'étiquette « bas » héritée, et leur lecture en SDDL pour vérifier.
//!
//! `icacls` refuse un SID qu'il ne sait pas nommer (`S-1-9-…`) : l'API le pose. Poser l'étiquette « bas » sur un
//! dossier à soi ne demande aucun privilège (le niveau posé n'est pas au-dessus de celui de l'appelant).

use std::io;
use std::path::Path;

use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW, GetNamedSecurityInfoW, SetEntriesInAclW,
    SetNamedSecurityInfoW, DENY_ACCESS, EXPLICIT_ACCESS_W, NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT,
    TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    GetSecurityDescriptorDacl, GetSecurityDescriptorSacl, ACL, DACL_SECURITY_INFORMATION,
    LABEL_SECURITY_INFORMATION, OBJECT_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION,
    PSECURITY_DESCRIPTOR, SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};

use crate::sid::Sid;
use crate::wide::{from_wide_ptr, last_error, wide, win32_error};

/// « Modifier » : lire, écrire, exécuter, supprimer (ce que refuse l'ACE d'un ensemble).
pub const MODIFY: u32 = 0x0013_01BF;

/// Un descripteur de sécurité lu d'un SDDL, libéré à la fin.
struct Sd(PSECURITY_DESCRIPTOR);

impl Sd {
    fn from_sddl(sddl: &str) -> io::Result<Sd> {
        let w = wide(sddl);
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        // SAFETY: `w` est terminé par un zéro.
        if unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                1,
                &mut sd,
                std::ptr::null_mut(),
            )
        } == 0
        {
            return Err(last_error(&format!("SDDL « {sddl} »")));
        }
        Ok(Sd(sd))
    }
}

impl Drop for Sd {
    fn drop(&mut self) {
        // SAFETY: rendu par LocalAlloc (SDDL ou GetNamedSecurityInfo).
        unsafe { LocalFree(self.0 as _) };
    }
}

/// Ne garde au dossier que l'utilisateur, SYSTEM et les administrateurs, sans héritage de son parent (le dossier
/// temporaire de ce poste accorde « Tous les packages d'application » : voir l'étude, § 3).
pub fn protect(path: &Path, user: &Sid) -> io::Result<()> {
    let sd = Sd::from_sddl(&format!(
        "D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"
    ))?;
    let w = wide(path);
    // SAFETY: le DACL vient d'un descripteur qui vit jusqu'à la fin de l'appel.
    unsafe {
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        GetSecurityDescriptorDacl(sd.0, &mut present, &mut dacl, &mut defaulted);
        let r = SetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            dacl,
            std::ptr::null(),
        );
        if r != ERROR_SUCCESS {
            return Err(win32_error(&format!("DACL de {}", path.display()), r));
        }
    }
    Ok(())
}

/// Ajoute une ACE de refus (`MODIFY`) pour `sid`, héritée par tout ce qui est dessous.
pub fn deny(path: &Path, sid: &Sid) -> io::Result<()> {
    let w = wide(path);
    // SAFETY: chaque mémoire rendue par Windows est libérée ; `sid` vit jusqu'à la fin des appels.
    unsafe {
        let mut old: *mut ACL = std::ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let r = GetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut old,
            std::ptr::null_mut(),
            &mut sd,
        );
        if r != ERROR_SUCCESS {
            return Err(win32_error(&format!("DACL de {}", path.display()), r));
        }
        let _sd = Sd(sd);
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: MODIFY,
            grfAccessMode: DENY_ACCESS,
            grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: sid.as_psid() as _,
            },
        };
        let mut new: *mut ACL = std::ptr::null_mut();
        let r = SetEntriesInAclW(1, &entry, old, &mut new);
        if r != ERROR_SUCCESS {
            return Err(win32_error("SetEntriesInAcl", r));
        }
        let r = SetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            new,
            std::ptr::null(),
        );
        LocalFree(new as _);
        if r != ERROR_SUCCESS {
            return Err(win32_error(
                &format!("ACE de refus sur {}", path.display()),
                r,
            ));
        }
    }
    Ok(())
}

/// Pose l'étiquette « bas » (pas d'écriture d'en dessous), héritée par tout ce qui est dessous.
pub fn label_low(path: &Path) -> io::Result<()> {
    let sd = Sd::from_sddl("S:(ML;OICI;NW;;;LW)")?;
    let w = wide(path);
    // SAFETY: le SACL vient d'un descripteur qui vit jusqu'à la fin de l'appel.
    unsafe {
        let (mut present, mut defaulted) = (0, 0);
        let mut sacl: *mut ACL = std::ptr::null_mut();
        GetSecurityDescriptorSacl(sd.0, &mut present, &mut sacl, &mut defaulted);
        let r = SetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            LABEL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null(),
            sacl,
        );
        if r != ERROR_SUCCESS {
            return Err(win32_error(
                &format!("étiquette « bas » de {}", path.display()),
                r,
            ));
        }
    }
    Ok(())
}

/// Le descripteur d'un chemin en SDDL : son DACL et son étiquette.
pub fn sddl(path: &Path) -> io::Result<String> {
    let info: OBJECT_SECURITY_INFORMATION = DACL_SECURITY_INFORMATION | LABEL_SECURITY_INFORMATION;
    let w = wide(path);
    // SAFETY: chaque mémoire rendue par Windows est libérée.
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let r = GetNamedSecurityInfoW(
            w.as_ptr(),
            SE_FILE_OBJECT,
            info,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut sd,
        );
        if r != ERROR_SUCCESS {
            return Err(win32_error(
                &format!("descripteur de {}", path.display()),
                r,
            ));
        }
        let sd = Sd(sd);
        let mut s = std::ptr::null_mut();
        if ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd.0,
            1,
            info,
            &mut s,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(last_error("SDDL d'un descripteur"));
        }
        let text = from_wide_ptr(s);
        LocalFree(s as _);
        Ok(text)
    }
}

/// Le chemin porte-t-il l'étiquette « bas » ?
pub fn is_low(path: &Path) -> io::Result<bool> {
    Ok(sddl(path)?.contains(";;;LW)"))
}

/// Le chemin porte-t-il une ACE de refus pour `sid` ?
pub fn denies(path: &Path, sid: &Sid) -> io::Result<bool> {
    let s = sddl(path)?;
    let sid = sid.to_string();
    Ok(s.split('(')
        .any(|ace| ace.starts_with("D;") && ace.trim_end_matches(')').ends_with(&sid)))
}
