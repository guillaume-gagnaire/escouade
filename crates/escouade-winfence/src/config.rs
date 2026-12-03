//! The launcher's configuration file, which Escouade writes in its data folder (WB-4) and gives by its path alone:
//! never a SID nor a path in the command's arguments.
//!
//! ```json
//! { "version": 1, "setSid": "S-1-9-…", "restrictingSids": ["S-1-5-21-…", "S-1-5-5-…", "S-1-1-0", …, "S-1-9-…"] }
//! ```
//!
//! The list of restricting SIDs is checked, not trusted: it must hold exactly the user, their logon session (both
//! those of the launcher's own token), the ordinary groups ([`ORDINARY_GROUPS`]) and the set's SID. A SID more would
//! widen the token's second pass (SYSTEM in it would open another set's processes, through the default DACL); a SID
//! less breaks the token (without the session, the process dies at its start, `0xC0000142`). Any other list is a
//! refusal.

use serde::{Deserialize, Serialize};

/// The configuration's version.
pub const VERSION: u32 = 1;

/// The longest file read, in bytes.
pub const MAX_LEN: u64 = 64 * 1024;

/// The ordinary groups the machine's ACLs grant, in every token's restricting list: Everyone, Authenticated Users,
/// Users, Interactive, RESTRICTED.
pub const ORDINARY_GROUPS: [&str; 5] =
    ["S-1-1-0", "S-1-5-11", "S-1-5-32-545", "S-1-5-4", "S-1-5-12"];

/// The authority of a set's SID (`S-1-9-…`, the resource manager's): no account bears it.
pub const SET_AUTHORITY_PREFIX: &str = "S-1-9-";

/// The configuration file's content.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct FenceConfig {
    pub version: u32,
    /// The SID of the agent's set (its project, or the public projects' one), `S-1-9-…`.
    pub set_sid: String,
    /// The token's restricting SIDs.
    pub restricting_sids: Vec<String>,
}

impl FenceConfig {
    /// The configuration of a set for the user and their logon session: what Escouade writes.
    pub fn new(user_sid: &str, logon_sid: &str, set_sid: &str) -> FenceConfig {
        let mut restricting_sids = vec![user_sid.to_owned(), logon_sid.to_owned()];
        restricting_sids.extend(ORDINARY_GROUPS.iter().map(|s| s.to_string()));
        restricting_sids.push(set_sid.to_owned());
        FenceConfig {
            version: VERSION,
            set_sid: set_sid.to_owned(),
            restricting_sids,
        }
    }

    /// Reads the file's text: its form, its version and the set's SID.
    pub fn parse(text: &str) -> Result<FenceConfig, String> {
        let c: FenceConfig =
            serde_json::from_str(text).map_err(|e| format!("fichier illisible ({e})"))?;
        if c.version != VERSION {
            return Err(format!(
                "version {} inconnue (le lanceur lit la version {VERSION})",
                c.version
            ));
        }
        if !is_set_sid(&c.set_sid) {
            return Err(format!(
                "le SID de l'ensemble « {} » n'est pas un SID S-1-9-…",
                c.set_sid
            ));
        }
        for s in &c.restricting_sids {
            if !is_sid_text(s) {
                return Err(format!("« {s} » n'est pas un SID"));
            }
        }
        Ok(c)
    }

    /// Checks the restricting list against the launcher's user and logon session: exactly the SIDs it must hold.
    pub fn check(&self, user_sid: &str, logon_sid: &str) -> Result<(), String> {
        if !logon_sid.to_ascii_uppercase().starts_with("S-1-5-5-") {
            return Err(format!(
                "« {logon_sid} » n'est pas un SID de session S-1-5-5-…"
            ));
        }
        let expected = FenceConfig::new(user_sid, logon_sid, &self.set_sid).restricting_sids;
        let norm = |s: &String| s.to_ascii_uppercase();
        let mut seen: Vec<String> = Vec::new();
        for s in &self.restricting_sids {
            let n = norm(s);
            if seen.contains(&n) {
                return Err(format!("le SID {s} est deux fois dans la liste"));
            }
            if !expected.iter().any(|e| norm(e) == n) {
                return Err(format!(
                    "le SID {s} n'a pas sa place dans la liste restrictive (une autre session, un autre utilisateur, \
                     un SID de plus ?)"
                ));
            }
            seen.push(n);
        }
        for e in &expected {
            if !seen.contains(&norm(e)) {
                return Err(format!("le SID {e} manque à la liste restrictive"));
            }
        }
        Ok(())
    }
}

/// `S-1-<authority>-<subauthority>…`, in digits.
pub fn is_sid_text(s: &str) -> bool {
    let mut parts = s.split('-');
    if !parts.next().is_some_and(|p| p.eq_ignore_ascii_case("S")) || parts.next() != Some("1") {
        return false;
    }
    let rest: Vec<&str> = parts.collect();
    rest.len() >= 2
        && rest.len() <= 16
        && rest[0].parse::<u64>().is_ok()
        && rest[1..].iter().all(|p| p.parse::<u32>().is_ok())
}

/// A set's SID: `S-1-9-` and at least one subauthority.
pub fn is_set_sid(s: &str) -> bool {
    is_sid_text(s) && s.to_ascii_uppercase().starts_with(SET_AUTHORITY_PREFIX)
}

#[cfg(test)]
mod tests {
    use super::*;

    const USER: &str = "S-1-5-21-1-2-3-1001";
    const LOGON: &str = "S-1-5-5-0-12345";
    const SET: &str = "S-1-9-708-1";

    #[test]
    fn what_escouade_writes_reads_back_and_passes() {
        let c = FenceConfig::new(USER, LOGON, SET);
        let text = serde_json::to_string(&c).unwrap();
        assert!(text.contains("\"setSid\":\"S-1-9-708-1\""), "{text}");
        let back = FenceConfig::parse(&text).unwrap();
        assert_eq!(back, c);
        back.check(USER, LOGON).unwrap();
        assert_eq!(back.restricting_sids.len(), 8);
    }

    #[test]
    fn a_malformed_file_is_refused() {
        for (text, why) in [
            ("", "illisible"),
            ("{", "illisible"),
            ("{\"version\":1,\"setSid\":\"S-1-9-1\"}", "illisible"),
            (
                "{\"version\":1,\"setSid\":\"S-1-9-1\",\"restrictingSids\":[],\"program\":\"x\"}",
                "illisible",
            ),
            (
                "{\"version\":2,\"setSid\":\"S-1-9-1\",\"restrictingSids\":[]}",
                "version 2",
            ),
            (
                "{\"version\":1,\"setSid\":\"S-1-5-21-1\",\"restrictingSids\":[]}",
                "S-1-9-",
            ),
            (
                "{\"version\":1,\"setSid\":\"S-1-15-3-1\",\"restrictingSids\":[]}",
                "S-1-9-",
            ),
            (
                "{\"version\":1,\"setSid\":\"S-1-9\",\"restrictingSids\":[]}",
                "S-1-9-",
            ),
            (
                "{\"version\":1,\"setSid\":\"S-1-9-1\",\"restrictingSids\":[\"tout le monde\"]}",
                "n'est pas un SID",
            ),
        ] {
            let e = FenceConfig::parse(text).unwrap_err();
            assert!(e.contains(why), "{text} : {e}");
        }
    }

    #[test]
    fn a_list_other_than_the_expected_one_is_refused() {
        let ok = FenceConfig::new(USER, LOGON, SET);
        let with = |f: &dyn Fn(&mut Vec<String>)| {
            let mut c = ok.clone();
            f(&mut c.restricting_sids);
            c
        };
        // A SID more: SYSTEM would open another set's processes.
        let e = with(&|l| l.push("S-1-5-18".into()))
            .check(USER, LOGON)
            .unwrap_err();
        assert!(e.contains("S-1-5-18"), "{e}");
        // The set's SID missing: the deny ACEs would not hold.
        let e = with(&|l| l.retain(|s| s != SET))
            .check(USER, LOGON)
            .unwrap_err();
        assert!(e.contains("manque") && e.contains(SET), "{e}");
        // Another set's SID beside its own.
        let e = with(&|l| l.push("S-1-9-708-2".into()))
            .check(USER, LOGON)
            .unwrap_err();
        assert!(e.contains("S-1-9-708-2"), "{e}");
        // Twice the same.
        let e = with(&|l| l.push("S-1-1-0".into()))
            .check(USER, LOGON)
            .unwrap_err();
        assert!(e.contains("deux fois"), "{e}");
        // Another logon session (a file left from a previous one), another user.
        assert!(ok.check(USER, "S-1-5-5-0-999").is_err());
        assert!(ok.check("S-1-5-21-1-2-3-1002", LOGON).is_err());
        assert!(ok.check(USER, "S-1-5-21-9").is_err());
        // The case of a SID does not matter.
        let lower = with(&|l| l[0] = USER.to_ascii_lowercase());
        lower.check(USER, LOGON).unwrap();
    }

    #[test]
    fn sid_texts() {
        assert!(is_sid_text("S-1-5-21-1-2-3-1001"));
        assert!(is_sid_text("S-1-1-0"));
        assert!(!is_sid_text("S-1-5"));
        assert!(!is_sid_text("S-2-5-1"));
        assert!(!is_sid_text("S-1-5-x"));
        assert!(!is_sid_text("S-1-5-4294967296"));
        assert!(is_set_sid("S-1-9-1-2"));
        assert!(!is_set_sid("S-1-9"));
        assert!(!is_set_sid("S-1-90-1"));
    }
}
