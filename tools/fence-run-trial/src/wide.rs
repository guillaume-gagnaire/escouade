//! Les chaînes UTF-16 des appels de Windows, et l'erreur du dernier appel.

use std::ffi::{OsStr, OsString};
use std::io;
use std::os::windows::ffi::{OsStrExt, OsStringExt};

/// `s` en UTF-16, terminé par un zéro.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// La chaîne UTF-16 terminée par un zéro que `p` montre.
///
/// # Safety
/// `p` est nul ou montre une chaîne terminée par un zéro.
pub unsafe fn from_wide_ptr(p: *const u16) -> String {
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

/// L'erreur du dernier appel, précédée de ce qui a échoué.
pub fn last_error(what: &str) -> io::Error {
    let e = io::Error::last_os_error();
    io::Error::new(e.kind(), format!("{what} : {e}"))
}

/// Une erreur rendue par la fonction elle-même (`WIN32_ERROR`).
pub fn win32_error(what: &str, code: u32) -> io::Error {
    let e = io::Error::from_raw_os_error(code as i32);
    io::Error::new(e.kind(), format!("{what} : {e}"))
}
