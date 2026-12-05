//! What the Windows barrier reads without writing it (WB-4), in `Core::fence_tools`: the file of roots for the TLS out
//! of SChannel, and a copy of Git for Windows for each set.

use anyhow::{anyhow, Context, Result};
use base64::Engine as _;
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

/// One copy of Git at a time, in this process: two agents of a set that start together make one.
static COPYING: parking_lot::Mutex<()> = parking_lot::Mutex::new(());

/// The file of roots (`<tools>/roots.pem`), written again when what it holds changed: the certificates of Git for
/// Windows's bundle, then the machine's and the user's roots of Windows (a proxy that inspects TLS, Zscaler's, is
/// there and not in Git's bundle). OpenSSL, Node and Codex read it in place of SChannel, which LSA refuses to a
/// restricted token.
pub(super) fn roots(tools: &Path) -> Result<PathBuf> {
    let mut pem = String::new();
    if let Some(bundle) = git_install().map(|g| {
        g.join("mingw64")
            .join("etc")
            .join("ssl")
            .join("certs")
            .join("ca-bundle.crt")
    }) {
        if let Ok(text) = std::fs::read_to_string(&bundle) {
            pem.push_str(text.trim_end());
            pem.push('\n');
        }
    }
    for der in windows_roots()? {
        pem.push_str(&to_pem(&der));
    }
    if pem.is_empty() {
        return Err(anyhow!("no certificate found"));
    }
    std::fs::create_dir_all(tools)?;
    let file = tools.join("roots.pem");
    if std::fs::read_to_string(&file).ok().as_deref() != Some(pem.as_str()) {
        crate::paths::write_atomic(&file, pem.as_bytes())?;
    }
    Ok(file)
}

/// A certificate in DER as PEM.
pub(super) fn to_pem(der: &[u8]) -> String {
    let b64 = base64::engine::general_purpose::STANDARD.encode(der);
    let mut out = String::from("-----BEGIN CERTIFICATE-----\n");
    for line in b64.as_bytes().chunks(64) {
        out.push_str(&String::from_utf8_lossy(line));
        out.push('\n');
    }
    out.push_str("-----END CERTIFICATE-----\n");
    out
}

/// The certificates of the store « ROOT » of Windows, as the user sees it (the machine's and theirs).
fn windows_roots() -> Result<Vec<Vec<u8>>> {
    use windows_sys::Win32::Security::Cryptography::{
        CertCloseStore, CertEnumCertificatesInStore, CertOpenSystemStoreW,
    };
    let name: Vec<u16> = "ROOT\0".encode_utf16().collect();
    // SAFETY: `name` ends by a zero; the store is closed below; each context is read before the next is asked (the
    // enumeration frees the previous one).
    unsafe {
        let store = CertOpenSystemStoreW(0, name.as_ptr());
        if store.is_null() {
            return Err(anyhow!(std::io::Error::last_os_error())).context("CertOpenSystemStore");
        }
        let mut out = Vec::new();
        let mut ctx = CertEnumCertificatesInStore(store, std::ptr::null());
        while !ctx.is_null() {
            let c = &*ctx;
            if !c.pbCertEncoded.is_null() && c.cbCertEncoded > 0 {
                out.push(
                    std::slice::from_raw_parts(c.pbCertEncoded, c.cbCertEncoded as usize).to_vec(),
                );
            }
            ctx = CertEnumCertificatesInStore(store, ctx);
        }
        CertCloseStore(store, 0);
        Ok(out)
    }
}

/// The installation of Git for Windows: the folder of `git` on the `PATH` that holds `usr\bin\msys-2.0.dll`.
pub(super) fn git_install() -> Option<PathBuf> {
    let git = escouade_engines::which::find("git")?;
    git.ancestors()
        .find(|a| a.join("usr").join("bin").join("msys-2.0.dll").is_file())
        .map(Path::to_path_buf)
}

/// The key of a set in the names of its folders: 16 hexadecimal digits of the SHA-256 of its SID.
pub(super) fn set_key(set: &str) -> String {
    let d = Sha256::digest(set.as_bytes());
    d.iter().take(8).map(|b| format!("{b:02x}")).collect()
}

/// What a copy of Git was made from: the installation's path, and the time and size of its `git.exe`.
fn source_of(install: &Path) -> String {
    let exe = install.join("cmd").join("git.exe");
    let m = std::fs::metadata(&exe).ok();
    let modified = m
        .as_ref()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0);
    format!(
        "{}\n{modified}\n{}\n",
        install.display(),
        m.map(|m| m.len()).unwrap_or(0)
    )
}

/// The copy of Git for Windows of the set `set` (`<tools>/git/<key>`), made when it is missing or its installation
/// changed: its programs of MSYS2 (Git Bash, the `sh` of git's hooks, its `ssh`) have another key there, so a space of
/// the kernel's objects of their own (under the low integrity, the installation's is the user's Git Bash's, and refused
/// to the agent: `NtCreateDirectoryObject … 0xC0000022`), shared by the set's agents alone. None without Git for
/// Windows. Its `/tmp` is the agent's `TEMP` (Git for Windows mounts it so).
pub(super) fn git_copy(tools: &Path, set: &str) -> Result<Option<PathBuf>> {
    let Some(install) = git_install() else {
        return Ok(None);
    };
    let _one = COPYING.lock();
    let root = tools.join("git");
    let dest = root.join(set_key(set));
    let marker = dest.join(".escouade-source");
    let source = source_of(&install);
    if std::fs::read_to_string(&marker).ok().as_deref() == Some(source.as_str()) {
        return Ok(Some(dest));
    }
    std::fs::create_dir_all(&root)?;
    let part = root.join(format!("{}.part", set_key(set)));
    let _ = std::fs::remove_dir_all(&part);
    log::info!(
        "barrier: copying Git for Windows ({}) for the set {set}",
        install.display()
    );
    let mut cmd = std::process::Command::new("robocopy.exe");
    cmd.arg(&install)
        .arg(&part)
        .args(["/E", "/R:0", "/W:0", "/NFL", "/NDL", "/NJH", "/NJS", "/NP"])
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(crate::proc::CREATE_NO_WINDOW);
    }
    let status = cmd.status().context("robocopy")?;
    // robocopy: under 8, it succeeded.
    if status.code().is_none_or(|c| c >= 8) {
        let _ = std::fs::remove_dir_all(&part);
        return Err(anyhow!("robocopy: {status}"));
    }
    std::fs::write(part.join(".escouade-source"), &source)?;
    if dest.exists() {
        // An older copy: set aside (an agent of the set may still run its bash), then removed when it can be.
        let old = root.join(format!("{}.old-{}", set_key(set), crate::model::now_ms()));
        std::fs::rename(&dest, &old)?;
        let _ = std::fs::remove_dir_all(&old);
    }
    std::fs::rename(&part, &dest)?;
    Ok(Some(dest))
}
