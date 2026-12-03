//! What the tests share: a fence's folders in a temporary folder they remove, the configuration file, the launcher.
//!
//! The folders, under `%TEMP%\escouade-winfence-<pid>-<n>` (its DACL protected: the user, SYSTEM, the
//! administrators):
//! - `donnees`: Escouade's data folder, at medium integrity, where the configuration files are;
//! - `projet`: the agent's folder, labelled « low » (it writes there), the command's folder;
//! - `prive`: a private project, a deny ACE for the set's SID, with `secret.txt`;
//! - `ordinaire`: a folder of the user, at medium integrity.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::atomic::{AtomicU32, Ordering};

use escouade_winfence::config::FenceConfig;
use escouade_winfence::sid::own_token;
use windows_sys::Win32::Foundation::{LocalFree, ERROR_SUCCESS};
use windows_sys::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, ConvertStringSidToSidW,
    GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, DENY_ACCESS, EXPLICIT_ACCESS_W,
    NO_MULTIPLE_TRUSTEE, SE_FILE_OBJECT, TRUSTEE_IS_SID, TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::{
    GetSecurityDescriptorDacl, GetSecurityDescriptorSacl, ACL, DACL_SECURITY_INFORMATION,
    LABEL_SECURITY_INFORMATION, PROTECTED_DACL_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SUB_CONTAINERS_AND_OBJECTS_INHERIT,
};

pub const LAUNCHER: &str = env!("CARGO_BIN_EXE_winfence-launcher");
pub const PROBE: &str = env!("CARGO_BIN_EXE_winfence-probe");
pub const SET: &str = "S-1-9-708-2026-1";
pub const OTHER_SET: &str = "S-1-9-708-2026-2";
pub const SECRET: &str = "SECRET-WB2-708";

/// « Modify »: read, write, execute, delete (what a set's deny ACE refuses).
const MODIFY: u32 = 0x0013_01BF;

fn wide(s: impl AsRef<OsStr>) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    s.as_ref().encode_wide().chain(std::iter::once(0)).collect()
}

/// Sets the DACL, or the label, of an SDDL on `path`.
fn set_sddl(path: &Path, sddl: &str, label: bool) {
    let w = wide(sddl);
    let p = wide(path);
    // SAFETY: every memory Windows gives is freed; the ACLs come from a descriptor alive until the call's end.
    unsafe {
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        assert_ne!(
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                w.as_ptr(),
                1,
                &mut sd,
                std::ptr::null_mut()
            ),
            0,
            "SDDL {sddl}"
        );
        let (mut present, mut defaulted) = (0, 0);
        let mut acl: *mut ACL = std::ptr::null_mut();
        let r = if label {
            GetSecurityDescriptorSacl(sd, &mut present, &mut acl, &mut defaulted);
            SetNamedSecurityInfoW(
                p.as_ptr(),
                SE_FILE_OBJECT,
                LABEL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null(),
                acl,
            )
        } else {
            GetSecurityDescriptorDacl(sd, &mut present, &mut acl, &mut defaulted);
            SetNamedSecurityInfoW(
                p.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION | PROTECTED_DACL_SECURITY_INFORMATION,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                acl,
                std::ptr::null(),
            )
        };
        LocalFree(sd as _);
        assert_eq!(r, ERROR_SUCCESS, "{sddl} sur {}", path.display());
    }
}

/// Adds a deny ACE (`MODIFY`) for `sid` on `path`, inherited below (`icacls` will not name an `S-1-9-…`).
pub fn deny(path: &Path, sid: &str) {
    let p = wide(path);
    let s = wide(sid);
    // SAFETY: every memory Windows gives is freed; the SID lives until the calls' end.
    unsafe {
        let mut psid: PSID = std::ptr::null_mut();
        assert_ne!(ConvertStringSidToSidW(s.as_ptr(), &mut psid), 0, "{sid}");
        let mut old: *mut ACL = std::ptr::null_mut();
        let mut sd: PSECURITY_DESCRIPTOR = std::ptr::null_mut();
        let r = GetNamedSecurityInfoW(
            p.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            &mut old,
            std::ptr::null_mut(),
            &mut sd,
        );
        assert_eq!(r, ERROR_SUCCESS);
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: MODIFY,
            grfAccessMode: DENY_ACCESS,
            grfInheritance: SUB_CONTAINERS_AND_OBJECTS_INHERIT,
            Trustee: TRUSTEE_W {
                pMultipleTrustee: std::ptr::null_mut(),
                MultipleTrusteeOperation: NO_MULTIPLE_TRUSTEE,
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: psid as _,
            },
        };
        let mut new: *mut ACL = std::ptr::null_mut();
        assert_eq!(SetEntriesInAclW(1, &entry, old, &mut new), ERROR_SUCCESS);
        let r = SetNamedSecurityInfoW(
            p.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            new,
            std::ptr::null(),
        );
        LocalFree(new as _);
        LocalFree(sd as _);
        LocalFree(psid as _);
        assert_eq!(r, ERROR_SUCCESS);
    }
}

/// Labels `path` « low », inherited below: a token at low integrity writes there.
pub fn label_low(path: &Path) {
    set_sddl(path, "S:(ML;OICI;NW;;;LW)", true);
}

/// The user's SID and their logon session's, from the test's own token.
pub fn user_and_logon() -> (String, String) {
    let t = own_token().unwrap();
    (
        t.user().unwrap().to_string(),
        t.logon().unwrap().to_string(),
    )
}

static N: AtomicU32 = AtomicU32::new(0);

/// A fence's folders, removed when dropped.
pub struct Fence {
    pub root: PathBuf,
    pub donnees: PathBuf,
    pub projet: PathBuf,
    pub prive: PathBuf,
    pub ordinaire: PathBuf,
    pub secret: PathBuf,
}

impl Fence {
    pub fn new() -> Fence {
        let root = std::env::temp_dir().join(format!(
            "escouade-winfence-{}-{}",
            std::process::id(),
            N.fetch_add(1, Ordering::SeqCst)
        ));
        let _ = std::fs::remove_dir_all(&root);
        std::fs::create_dir_all(&root).unwrap();
        let (user, _) = user_and_logon();
        set_sddl(
            &root,
            &format!("D:P(A;OICI;FA;;;{user})(A;OICI;FA;;;SY)(A;OICI;FA;;;BA)"),
            false,
        );
        let f = Fence {
            donnees: root.join("donnees"),
            projet: root.join("projet"),
            prive: root.join("prive"),
            ordinaire: root.join("ordinaire"),
            secret: root.join("prive").join("secret.txt"),
            root,
        };
        for d in [&f.donnees, &f.projet, &f.prive, &f.ordinaire] {
            std::fs::create_dir(d).unwrap();
        }
        std::fs::write(&f.secret, SECRET).unwrap();
        deny(&f.prive, SET);
        label_low(&f.projet);
        f.config("fence.json", SET);
        f
    }

    /// Writes the configuration of `set` in `donnees/<name>`, and gives its path.
    pub fn config(&self, name: &str, set: &str) -> PathBuf {
        let (user, logon) = user_and_logon();
        let path = self.donnees.join(name);
        let c = FenceConfig::new(&user, &logon, set);
        std::fs::write(&path, serde_json::to_string_pretty(&c).unwrap()).unwrap();
        path
    }

    /// The default configuration file.
    pub fn default_config(&self) -> PathBuf {
        self.donnees.join("fence.json")
    }

    /// The launcher with `config`, in `projet`, its input closed.
    pub fn command_with<I, S>(&self, config: &Path, args: I) -> Command
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        let mut c = Command::new(LAUNCHER);
        c.arg("--config")
            .arg(config)
            .arg("--")
            .args(args)
            .current_dir(&self.projet)
            .stdin(Stdio::null());
        c
    }

    /// Runs `args` under the fence of the default configuration.
    pub fn run<I, S>(&self, args: I) -> Output
    where
        I: IntoIterator<Item = S>,
        S: AsRef<OsStr>,
    {
        self.command_with(&self.default_config(), args)
            .output()
            .expect("le lanceur démarre")
    }
}

impl Drop for Fence {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.root);
        if !std::thread::panicking() {
            assert!(!self.root.exists(), "{} reste", self.root.display());
        }
    }
}

/// An output's text, stdout then stderr.
pub fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// `%SystemRoot%\System32\<name>`: never a program of MSYS2 found first in PATH.
pub fn system32(name: &str) -> PathBuf {
    PathBuf::from(std::env::var("SystemRoot").unwrap())
        .join("System32")
        .join(name)
}

/// Windows PowerShell.
pub fn powershell() -> PathBuf {
    system32(r"WindowsPowerShell\v1.0\powershell.exe")
}
