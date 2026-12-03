//! Windows's UTF-16 strings, and the last call's error.

use std::ffi::{OsStr, OsString};
use std::os::windows::ffi::{OsStrExt, OsStringExt};

/// `s` in UTF-16, ended by a zero.
pub fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// The zero-ended UTF-16 string `p` points to.
///
/// # Safety
/// `p` is null or points to a zero-ended string.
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

/// The last call's error, after what failed.
pub fn last_error(what: &str) -> String {
    format!("{what} : {}", std::io::Error::last_os_error())
}
