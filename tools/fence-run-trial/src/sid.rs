//! Les SID : lus depuis leur texte, gardés en mémoire à nous, et ceux du jeton de l'appelant.

use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows_sys::Win32::Security::{
    CopySid, GetLengthSid, GetTokenInformation, TokenGroups, TokenUser, PSID, TOKEN_GROUPS,
    TOKEN_INFORMATION_CLASS, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::wide::{from_wide_ptr, last_error, wide};

/// L'attribut d'un groupe qui est le SID de la session de connexion (`S-1-5-5-…`).
const SE_GROUP_LOGON_ID: u32 = 0xC000_0000;

/// Un SID, copié dans une mémoire à nous (alignée sur 4 octets, comme Windows le veut).
#[derive(Clone)]
pub struct Sid(Vec<u32>);

impl Sid {
    /// Lit un SID de son texte (`S-1-9-…`).
    pub fn parse(text: &str) -> io::Result<Sid> {
        let w = wide(text);
        let mut p: PSID = std::ptr::null_mut();
        // SAFETY: `w` est terminé par un zéro ; `p` reçoit une mémoire de LocalAlloc, libérée plus bas.
        unsafe {
            if ConvertStringSidToSidW(w.as_ptr(), &mut p) == 0 {
                return Err(last_error(&format!("SID illisible « {text} »")));
            }
            let sid = Sid::copy(p);
            LocalFree(p as _);
            Ok(sid)
        }
    }

    /// Copie le SID que `p` montre.
    ///
    /// # Safety
    /// `p` montre un SID valide.
    pub unsafe fn copy(p: PSID) -> Sid {
        let len = GetLengthSid(p);
        let mut buf = vec![0u32; (len as usize).div_ceil(4)];
        CopySid(len, buf.as_mut_ptr() as PSID, p);
        Sid(buf)
    }

    /// Le SID, pour un appel qui le lit (la mémoire vit autant que `self`).
    pub fn as_psid(&self) -> PSID {
        self.0.as_ptr() as PSID
    }

    /// Sa longueur en octets.
    pub fn len(&self) -> u32 {
        // SAFETY: le SID est valide, copié par `copy`.
        unsafe { GetLengthSid(self.as_psid()) }
    }

    /// Toujours faux : un SID n'est jamais vide (pour clippy, qui l'attend avec `len`).
    pub fn is_empty(&self) -> bool {
        false
    }
}

impl std::fmt::Display for Sid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = std::ptr::null_mut();
        // SAFETY: le SID est valide ; `s` reçoit une mémoire de LocalAlloc, libérée aussitôt lue.
        let text = unsafe {
            if ConvertSidToStringSidW(self.as_psid(), &mut s) == 0 {
                return Err(std::fmt::Error);
            }
            let t = from_wide_ptr(s);
            LocalFree(s as _);
            t
        };
        f.write_str(&text)
    }
}

impl std::fmt::Debug for Sid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

impl PartialEq for Sid {
    fn eq(&self, other: &Sid) -> bool {
        self.to_string() == other.to_string()
    }
}

/// Le jeton du processus courant, en lecture, fermé à la fin.
struct OwnToken(HANDLE);

impl OwnToken {
    fn open() -> io::Result<OwnToken> {
        let mut h: HANDLE = std::ptr::null_mut();
        // SAFETY: le pseudo-handle du processus courant ; `h` est fermé par Drop.
        if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut h) } == 0 {
            return Err(last_error("OpenProcessToken"));
        }
        Ok(OwnToken(h))
    }
}

impl Drop for OwnToken {
    fn drop(&mut self) {
        // SAFETY: ouvert par `open`.
        unsafe { CloseHandle(self.0) };
    }
}

/// Une information du jeton, dans une mémoire alignée sur 8 octets.
pub(crate) fn token_info(token: HANDLE, class: TOKEN_INFORMATION_CLASS) -> io::Result<Vec<u64>> {
    let mut len = 0u32;
    // SAFETY: le premier appel ne demande que la taille.
    unsafe { GetTokenInformation(token, class, std::ptr::null_mut(), 0, &mut len) };
    if len == 0 {
        return Err(last_error("GetTokenInformation (taille)"));
    }
    let mut buf = vec![0u64; (len as usize).div_ceil(8)];
    // SAFETY: `buf` a au moins `len` octets.
    if unsafe { GetTokenInformation(token, class, buf.as_mut_ptr() as _, len, &mut len) } == 0 {
        return Err(last_error("GetTokenInformation"));
    }
    Ok(buf)
}

/// Le SID de l'utilisateur, celui du jeton de ce processus.
pub fn current_user() -> io::Result<Sid> {
    let t = OwnToken::open()?;
    let buf = token_info(t.0, TokenUser)?;
    // SAFETY: `buf` tient un TOKEN_USER rendu par Windows.
    Ok(unsafe { Sid::copy((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid) })
}

/// Le SID de la session de connexion (`S-1-5-5-…`) : sans lui, le bureau refuse le processus (`0xC0000142`).
pub fn logon_sid() -> io::Result<Sid> {
    let t = OwnToken::open()?;
    let buf = token_info(t.0, TokenGroups)?;
    // SAFETY: `buf` tient un TOKEN_GROUPS rendu par Windows, de `GroupCount` groupes.
    unsafe {
        let groups = &*(buf.as_ptr() as *const TOKEN_GROUPS);
        let list = std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
        list.iter()
            .find(|g| g.Attributes & SE_GROUP_LOGON_ID == SE_GROUP_LOGON_ID)
            .map(|g| Sid::copy(g.Sid))
            .ok_or_else(|| {
                io::Error::new(
                    io::ErrorKind::NotFound,
                    "le jeton n'a pas de SID de session",
                )
            })
    }
}
