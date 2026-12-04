//! SIDs: read from their text, kept in memory of our own, and those of a token.

use windows_sys::Win32::Foundation::{CloseHandle, LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{ConvertSidToStringSidW, ConvertStringSidToSidW};
use windows_sys::Win32::Security::{
    CopySid, DuplicateToken, EqualSid, GetLengthSid, GetTokenInformation, IsTokenRestricted,
    SecurityImpersonation, TokenGroups, TokenIntegrityLevel, TokenUser, PSID, TOKEN_GROUPS,
    TOKEN_INFORMATION_CLASS, TOKEN_MANDATORY_LABEL, TOKEN_QUERY, TOKEN_USER,
};
use windows_sys::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};

use crate::wide::{from_wide_ptr, last_error, wide};

/// A group's attribute that marks the logon session's SID (`S-1-5-5-…`).
const SE_GROUP_LOGON_ID: u32 = 0xC000_0000;

/// A SID, copied into memory of our own (aligned on 4 bytes, as Windows wants it).
#[derive(Clone)]
pub struct Sid(Vec<u32>);

impl Sid {
    /// Reads a SID from its text.
    pub fn parse(text: &str) -> Result<Sid, String> {
        let w = wide(text);
        let mut p: PSID = std::ptr::null_mut();
        // SAFETY: `w` is zero-ended; `p` receives LocalAlloc's memory, freed below.
        unsafe {
            if ConvertStringSidToSidW(w.as_ptr(), &mut p) == 0 {
                return Err(last_error(&format!("SID illisible « {text} »")));
            }
            let sid = Sid::copy(p);
            LocalFree(p as _);
            Ok(sid)
        }
    }

    /// Copies the SID `p` points to.
    ///
    /// # Safety
    /// `p` points to a valid SID.
    pub unsafe fn copy(p: PSID) -> Sid {
        let len = GetLengthSid(p);
        let mut buf = vec![0u32; (len as usize).div_ceil(4)];
        CopySid(len, buf.as_mut_ptr() as PSID, p);
        Sid(buf)
    }

    /// The SID, for a call that reads it (the memory lives as long as `self`).
    pub fn as_psid(&self) -> PSID {
        self.0.as_ptr() as PSID
    }

    /// Its length in bytes.
    pub fn byte_len(&self) -> u32 {
        // SAFETY: the SID is valid, copied by `copy`.
        unsafe { GetLengthSid(self.as_psid()) }
    }
}

impl std::fmt::Display for Sid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut s = std::ptr::null_mut();
        // SAFETY: the SID is valid; `s` receives LocalAlloc's memory, freed once read.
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

impl PartialEq for Sid {
    fn eq(&self, other: &Sid) -> bool {
        // SAFETY: two valid SIDs.
        unsafe { EqualSid(self.as_psid(), other.as_psid()) != 0 }
    }
}

impl Eq for Sid {}

impl std::fmt::Debug for Sid {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        std::fmt::Display::fmt(self, f)
    }
}

/// A token handle, closed when dropped.
pub struct Token(pub(crate) HANDLE);

impl Token {
    /// The current process's token, with `access`.
    pub fn own(access: u32) -> Result<Token, String> {
        let mut h: HANDLE = std::ptr::null_mut();
        // SAFETY: the current process's pseudo-handle; `h` is closed by Drop.
        if unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut h) } == 0 {
            return Err(last_error("OpenProcessToken"));
        }
        Ok(Token(h))
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }

    /// A copy of the token for impersonation, as `AccessCheck` wants it (the barrier's checks, WB-3): it runs
    /// nothing. The token must be open with `TOKEN_DUPLICATE`.
    pub fn impersonation(&self) -> Result<Token, String> {
        let mut dup: HANDLE = std::ptr::null_mut();
        // SAFETY: a token handle of ours; `dup` is closed by Drop.
        if unsafe { DuplicateToken(self.0, SecurityImpersonation, &mut dup) } == 0 {
            return Err(last_error("DuplicateToken"));
        }
        Ok(Token(dup))
    }

    /// Whether the token bears `sid`, as its user or as a group (a deny-only group too: a deny ACE aims at it).
    pub fn holds(&self, sid: &Sid) -> Result<bool, String> {
        if self.user()? == *sid {
            return Ok(true);
        }
        let buf = self.info(TokenGroups)?;
        // SAFETY: `buf` holds a TOKEN_GROUPS given by Windows, of `GroupCount` groups.
        unsafe {
            let groups = &*(buf.as_ptr() as *const TOKEN_GROUPS);
            let list =
                std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
            Ok(list.iter().any(|g| EqualSid(g.Sid, sid.as_psid()) != 0))
        }
    }

    /// One of the token's informations, in memory aligned on 8 bytes.
    pub(crate) fn info(&self, class: TOKEN_INFORMATION_CLASS) -> Result<Vec<u64>, String> {
        let mut len = 0u32;
        // SAFETY: the first call only asks the size.
        unsafe { GetTokenInformation(self.0, class, std::ptr::null_mut(), 0, &mut len) };
        if len == 0 {
            return Err(last_error("GetTokenInformation (taille)"));
        }
        let mut buf = vec![0u64; (len as usize).div_ceil(8)];
        // SAFETY: `buf` holds at least `len` bytes.
        if unsafe { GetTokenInformation(self.0, class, buf.as_mut_ptr() as _, len, &mut len) } == 0
        {
            return Err(last_error("GetTokenInformation"));
        }
        Ok(buf)
    }

    /// The token's user.
    pub fn user(&self) -> Result<Sid, String> {
        let buf = self.info(TokenUser)?;
        // SAFETY: `buf` holds a TOKEN_USER given by Windows.
        Ok(unsafe { Sid::copy((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid) })
    }

    /// The token's logon session SID (`S-1-5-5-…`).
    pub fn logon(&self) -> Result<Sid, String> {
        let buf = self.info(TokenGroups)?;
        // SAFETY: `buf` holds a TOKEN_GROUPS given by Windows, of `GroupCount` groups.
        unsafe {
            let groups = &*(buf.as_ptr() as *const TOKEN_GROUPS);
            let list =
                std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
            list.iter()
                .find(|g| g.Attributes & SE_GROUP_LOGON_ID == SE_GROUP_LOGON_ID)
                .map(|g| Sid::copy(g.Sid))
                .ok_or_else(|| "le jeton n'a pas de SID de session".to_string())
        }
    }

    /// The token's integrity level, as its RID (`0x1000` low, `0x2000` medium, `0x3000` high).
    pub fn integrity(&self) -> Result<u32, String> {
        let buf = self.info(TokenIntegrityLevel)?;
        // SAFETY: `buf` holds a TOKEN_MANDATORY_LABEL given by Windows.
        let sid = unsafe { Sid::copy((*(buf.as_ptr() as *const TOKEN_MANDATORY_LABEL)).Label.Sid) };
        let text = sid.to_string();
        text.strip_prefix("S-1-16-")
            .and_then(|r| r.parse().ok())
            .ok_or_else(|| format!("niveau d'intégrité illisible : {text}"))
    }

    /// Whether the token has restricting SIDs.
    pub fn is_restricted(&self) -> bool {
        // SAFETY: a token handle with TOKEN_QUERY.
        unsafe { IsTokenRestricted(self.0) != 0 }
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle is ours.
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// The current process's token, for reading.
pub fn own_token() -> Result<Token, String> {
    Token::own(TOKEN_QUERY)
}
