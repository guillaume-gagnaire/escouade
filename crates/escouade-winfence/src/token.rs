//! The fence's token, derived from the launcher's own (B2 of the study, as WB-1's trial launcher made it).
//!
//! - **Restricted** (`CreateRestrictedToken`): its restricting list holds the user, their logon session, the ordinary
//!   groups and the set's SID. An access must pass twice: through the token's ordinary SIDs, then through this list.
//!   A deny ACE for the set's SID closes a folder to the token, and to it alone.
//! - **At low integrity** (`S-1-16-4096`): it writes no object of medium level (a file, a process of the user) but
//!   where the « low » label is set.
//! - **A default DACL of its own** (what every object it makes without inheritance gets: its processes, threads,
//!   pipes): SYSTEM, `LOCAL` (`S-1-2-0`) and the set's SID, and `OWNER RIGHTS` cut to reading the descriptor. `LOCAL`
//!   is one of the token's ordinary SIDs but not of its restricting list: the first pass finds it in every agent, the
//!   second finds the set's SID alone. An agent of **another** set (same user, same « low » level) does not open this
//!   one's processes; with the user's default DACL, whose SID is in both passes of every agent, it did (WB-1).
//!
//! The token is read back before it is used: restricted, low, its restricting SIDs and its default DACL those asked.
//! `CreateProcessAsUser` with a restricted version of the caller's own token needs no privilege.

use windows_sys::Win32::Foundation::{LocalFree, HANDLE};
use windows_sys::Win32::Security::Authorization::{
    ConvertSecurityDescriptorToStringSecurityDescriptorW,
    ConvertStringSecurityDescriptorToSecurityDescriptorW,
};
use windows_sys::Win32::Security::{
    CreateRestrictedToken, GetSecurityDescriptorDacl, InitializeSecurityDescriptor,
    SetSecurityDescriptorDacl, SetTokenInformation, TokenDefaultDacl, TokenIntegrityLevel,
    TokenRestrictedSids, ACL, DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, SECURITY_DESCRIPTOR,
    SID_AND_ATTRIBUTES, TOKEN_ADJUST_DEFAULT, TOKEN_ASSIGN_PRIMARY, TOKEN_DEFAULT_DACL,
    TOKEN_DUPLICATE, TOKEN_GROUPS, TOKEN_IMPERSONATE, TOKEN_MANDATORY_LABEL, TOKEN_QUERY,
};

use crate::config::FenceConfig;
use crate::refusal::{Refusal, Step};
use crate::sid::{Sid, Token};
use crate::wide::{from_wide_ptr, last_error, wide};

/// The « low » integrity level.
pub const LOW_INTEGRITY: &str = "S-1-16-4096";
/// Its RID.
pub const LOW_RID: u32 = 0x1000;
/// The medium level's RID: the launcher runs at least there.
pub const MEDIUM_RID: u32 = 0x2000;
/// An integrity SID's attribute.
const SE_GROUP_INTEGRITY: u32 = 0x20;
/// `SECURITY_DESCRIPTOR_REVISION`.
const SD_REVISION: u32 = 1;

/// The token's default DACL, in SDDL (see the module's top).
pub fn default_dacl_sddl(set_sid: &str) -> String {
    format!("D:(A;;GA;;;SY)(A;;GA;;;S-1-2-0)(A;;GA;;;{set_sid})(A;;RC;;;S-1-3-4)")
}

/// What the launcher's token gives the derivation.
const OWN_ACCESS: u32 =
    TOKEN_DUPLICATE | TOKEN_QUERY | TOKEN_ASSIGN_PRIMARY | TOKEN_ADJUST_DEFAULT | TOKEN_IMPERSONATE;

/// The launcher's own token, refused if it is already under a fence: a restricted token, or below medium integrity
/// (an agent that starts the launcher itself to change its set).
pub fn launcher_token() -> Result<Token, Refusal> {
    let own = Token::own(OWN_ACCESS).map_err(|e| Refusal::new(Step::AlreadyFenced, e))?;
    if own.is_restricted() {
        return Err(Refusal::new(
            Step::AlreadyFenced,
            "le lanceur tourne déjà sous un jeton restreint : une barrière ne se pose pas sous une autre",
        ));
    }
    let level = own
        .integrity()
        .map_err(|e| Refusal::new(Step::AlreadyFenced, e))?;
    if level < MEDIUM_RID {
        return Err(Refusal::new(
            Step::AlreadyFenced,
            format!("le lanceur tourne sous l'intégrité {level:#x}, en dessous de la moyenne"),
        ));
    }
    Ok(own)
}

/// Checks the configuration against the launcher's user and session, and gives the restricting SIDs and the set's.
pub fn sids_of(own: &Token, config: &FenceConfig) -> Result<(Vec<Sid>, Sid), Refusal> {
    let refuse = |e: String| Refusal::new(Step::Config, e);
    let user = own.user().map_err(refuse)?.to_string();
    let logon = own.logon().map_err(refuse)?.to_string();
    config.check(&user, &logon).map_err(refuse)?;
    let sids = config
        .restricting_sids
        .iter()
        .map(|s| Sid::parse(s))
        .collect::<Result<Vec<_>, _>>()
        .map_err(refuse)?;
    let set = Sid::parse(&config.set_sid).map_err(refuse)?;
    Ok((sids, set))
}

/// Derives the fence's token from `own`, then reads it back.
pub fn derive(own: &Token, sids: &[Sid], set: &Sid) -> Result<Token, Refusal> {
    derive_with(
        own,
        sids,
        &default_dacl_sddl(&set.to_string()),
        LOW_INTEGRITY,
        sids,
    )
}

/// `derive`, its default DACL, its level and what it is checked against given: the tests' way to make each step fail.
/// Private: the launcher has one fence only.
fn derive_with(
    own: &Token,
    sids: &[Sid],
    dacl: &str,
    level: &str,
    expected_sids: &[Sid],
) -> Result<Token, Refusal> {
    let list: Vec<SID_AND_ATTRIBUTES> = sids
        .iter()
        .map(|s| SID_AND_ATTRIBUTES {
            Sid: s.as_psid(),
            Attributes: 0,
        })
        .collect();
    if list.is_empty() {
        return Err(Refusal::new(Step::Restrict, "aucun SID restrictif"));
    }
    let mut restricted: HANDLE = std::ptr::null_mut();
    // SAFETY: `list` and the SIDs it points to live until the call's end.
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
        return Err(Refusal::new(
            Step::Restrict,
            last_error("CreateRestrictedToken"),
        ));
    }
    let token = Token(restricted);
    set_default_dacl(&token, dacl).map_err(|e| Refusal::new(Step::DefaultDacl, e))?;
    set_integrity(&token, level).map_err(|e| Refusal::new(Step::Integrity, e))?;
    verify(&token, expected_sids, dacl).map_err(|e| Refusal::new(Step::Verify, e))?;
    Ok(token)
}

fn set_default_dacl(token: &Token, sddl: &str) -> Result<(), String> {
    let w = wide(sddl);
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `w` is zero-ended; `sd` is freed by LocalFree after the call that reads it.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w.as_ptr(),
            SD_REVISION,
            &mut sd,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(last_error("SDDL du DACL par défaut"));
        }
        let (mut present, mut defaulted) = (0, 0);
        let mut dacl: *mut ACL = std::ptr::null_mut();
        let got = GetSecurityDescriptorDacl(sd, &mut present, &mut dacl, &mut defaulted);
        if got == 0 || present == 0 || dacl.is_null() {
            LocalFree(sd as _);
            return Err("le DACL par défaut est vide".into());
        }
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

fn set_integrity(token: &Token, level: &str) -> Result<(), String> {
    let low = Sid::parse(level)?;
    let label = TOKEN_MANDATORY_LABEL {
        Label: SID_AND_ATTRIBUTES {
            Sid: low.as_psid(),
            Attributes: SE_GROUP_INTEGRITY,
        },
    };
    let size = std::mem::size_of::<TOKEN_MANDATORY_LABEL>() as u32 + low.byte_len();
    // SAFETY: `label` and the SID it points to live until the call's end.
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
    Ok(())
}

/// The token's restricting SIDs, as Windows reads them.
pub fn restricting_sids(token: &Token) -> Result<Vec<String>, String> {
    let buf = token.info(TokenRestrictedSids)?;
    // SAFETY: `buf` holds a TOKEN_GROUPS given by Windows, of `GroupCount` groups.
    unsafe {
        let groups = &*(buf.as_ptr() as *const TOKEN_GROUPS);
        let list = std::slice::from_raw_parts(groups.Groups.as_ptr(), groups.GroupCount as usize);
        Ok(list.iter().map(|g| Sid::copy(g.Sid).to_string()).collect())
    }
}

/// The token's default DACL, in SDDL.
pub fn default_dacl_of(token: &Token) -> Result<String, String> {
    let buf = token.info(TokenDefaultDacl)?;
    // SAFETY: `buf` holds a TOKEN_DEFAULT_DACL given by Windows; the descriptor made here only points to its ACL,
    // which lives as long as `buf`.
    unsafe {
        let dacl = (*(buf.as_ptr() as *const TOKEN_DEFAULT_DACL)).DefaultDacl;
        if dacl.is_null() {
            return Err("le jeton n'a pas de DACL par défaut".into());
        }
        let mut sd: SECURITY_DESCRIPTOR = std::mem::zeroed();
        let psd = &mut sd as *mut _ as PSECURITY_DESCRIPTOR;
        if InitializeSecurityDescriptor(psd, SD_REVISION) == 0
            || SetSecurityDescriptorDacl(psd, 1, dacl, 0) == 0
        {
            return Err(last_error("descripteur du DACL par défaut"));
        }
        let mut s = std::ptr::null_mut();
        if ConvertSecurityDescriptorToStringSecurityDescriptorW(
            psd,
            SD_REVISION,
            DACL_SECURITY_INFORMATION,
            &mut s,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(last_error("SDDL du DACL par défaut"));
        }
        let text = from_wide_ptr(s);
        LocalFree(s as _);
        Ok(text)
    }
}

/// The SDDL `sddl` as Windows writes it back (its aliases, `SY`, `LS`…), to compare with what is read.
fn canonical_sddl(sddl: &str) -> Result<String, String> {
    let w = wide(sddl);
    let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
    // SAFETY: `w` is zero-ended; every memory Windows gives is freed.
    unsafe {
        if ConvertStringSecurityDescriptorToSecurityDescriptorW(
            w.as_ptr(),
            SD_REVISION,
            &mut sd,
            std::ptr::null_mut(),
        ) == 0
        {
            return Err(last_error("SDDL"));
        }
        let mut s = std::ptr::null_mut();
        let ok = ConvertSecurityDescriptorToStringSecurityDescriptorW(
            sd,
            SD_REVISION,
            DACL_SECURITY_INFORMATION,
            &mut s,
            std::ptr::null_mut(),
        );
        LocalFree(sd as _);
        if ok == 0 {
            return Err(last_error("SDDL"));
        }
        let text = from_wide_ptr(s);
        LocalFree(s as _);
        Ok(text)
    }
}

/// The derived token is the fence asked, read back from Windows: never a launch on a token that only looks like it.
fn verify(token: &Token, sids: &[Sid], dacl: &str) -> Result<(), String> {
    if !token.is_restricted() {
        return Err("le jeton dérivé n'est pas restreint".into());
    }
    let level = token.integrity()?;
    if level != LOW_RID {
        return Err(format!(
            "le jeton dérivé est à l'intégrité {level:#x}, pas à la faible (0x1000)"
        ));
    }
    let mut got: Vec<String> = restricting_sids(token)?
        .into_iter()
        .map(|s| s.to_ascii_uppercase())
        .collect();
    let mut want: Vec<String> = sids
        .iter()
        .map(|s| s.to_string().to_ascii_uppercase())
        .collect();
    got.sort();
    want.sort();
    if got != want {
        return Err(format!(
            "les SID restrictifs du jeton dérivé ne sont pas ceux demandés : {got:?}"
        ));
    }
    let got = default_dacl_of(token)?;
    let want = canonical_sddl(dacl)?;
    if got != want {
        return Err(format!(
            "le DACL par défaut du jeton dérivé est {got}, pas {want}"
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::config::ORDINARY_GROUPS;

    fn fence_sids(own: &Token, set: &str) -> (Vec<Sid>, Sid) {
        let mut sids = vec![own.user().unwrap(), own.logon().unwrap()];
        for g in ORDINARY_GROUPS {
            sids.push(Sid::parse(g).unwrap());
        }
        let set = Sid::parse(set).unwrap();
        sids.push(set.clone());
        (sids, set)
    }

    #[test]
    fn the_derived_token_is_the_fence() {
        let own = launcher_token().unwrap();
        let (sids, set) = fence_sids(&own, "S-1-9-708-7");
        let t = derive(&own, &sids, &set).unwrap();
        assert!(t.is_restricted());
        assert_eq!(t.integrity().unwrap(), LOW_RID);
        let dacl = default_dacl_of(&t).unwrap();
        assert!(dacl.contains("S-1-9-708-7"), "{dacl}");
        assert!(dacl.contains(";;;SY)"), "{dacl}");
        assert!(!dacl.contains(&own.user().unwrap().to_string()), "{dacl}");
        assert_eq!(restricting_sids(&t).unwrap().len(), 8);
        // The launcher's own token is left as it was.
        assert!(!own.is_restricted());
        assert!(own.integrity().unwrap() >= MEDIUM_RID);
    }

    #[test]
    fn a_failed_derivation_is_a_refusal_of_its_step() {
        let own = launcher_token().unwrap();
        // A capability SID: CreateRestrictedToken refuses it (« Paramètre incorrect », WB-1).
        let (mut sids, set) = fence_sids(&own, "S-1-9-708-7");
        sids.push(Sid::parse("S-1-15-3-1").unwrap());
        let e = derive(&own, &sids, &set).err().expect("refusé");
        assert_eq!(e.step, Step::Restrict, "{e}");
        assert!(e.detail.contains("CreateRestrictedToken"), "{e}");
        let e = derive(&own, &[], &set).err().expect("refusé");
        assert_eq!(e.step, Step::Restrict, "{e}");
    }

    #[test]
    fn each_later_step_of_the_derivation_refuses_on_its_own() {
        let own = launcher_token().unwrap();
        let (sids, set) = fence_sids(&own, "S-1-9-708-7");
        let dacl = default_dacl_sddl(&set.to_string());
        // A default DACL Windows cannot read.
        let e = derive_with(&own, &sids, "D:(A;;GA;;;pas-un-SID)", LOW_INTEGRITY, &sids)
            .err()
            .expect("refusé");
        assert_eq!(e.step, Step::DefaultDacl, "{e}");
        // A level above the launcher's own: Windows refuses to raise it. High is not above the token of an elevated
        // administrator (the runners of GitHub): there, it is lowered, and the check refuses it (ESC-72).
        let own_level = own.integrity().unwrap();
        let above: Vec<_> = [(0x3000, "S-1-16-12288"), (0x4000, "S-1-16-16384")]
            .into_iter()
            .filter(|(rid, _)| *rid > own_level)
            .map(|(_, sid)| sid)
            .collect();
        assert!(
            !above.is_empty(),
            "the tests run below system: {own_level:#x}"
        );
        for level in above {
            let e = derive_with(&own, &sids, &dacl, level, &sids)
                .err()
                .expect("refusé");
            assert_eq!(e.step, Step::Integrity, "{level} : {e}");
        }
        // A token that is not what was asked: the medium level, other SIDs.
        let e = derive_with(&own, &sids, &dacl, "S-1-16-8192", &sids)
            .err()
            .expect("refusé");
        assert_eq!(e.step, Step::Verify, "{e}");
        assert!(e.detail.contains("0x2000"), "{e}");
        let e = derive_with(&own, &sids, &dacl, LOW_INTEGRITY, &sids[1..])
            .err()
            .expect("refusé");
        assert_eq!(e.step, Step::Verify, "{e}");
        assert!(e.detail.contains("SID restrictifs"), "{e}");
    }

    #[test]
    fn the_default_dacl_is_checked_once_set() {
        let own = launcher_token().unwrap();
        let (sids, set) = fence_sids(&own, "S-1-9-708-7");
        let t = derive(&own, &sids, &set).unwrap();
        // The same token, checked against another DACL: refused.
        let e = verify(&t, &sids, &default_dacl_sddl("S-1-9-708-8")).unwrap_err();
        assert!(e.contains("DACL par défaut"), "{e}");
        verify(&t, &sids, &default_dacl_sddl(&set.to_string())).unwrap();
    }
}
