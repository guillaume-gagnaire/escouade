//! The configuration file must stay out of the agents' reach: one they could write would let an agent choose its
//! next launch's set. The launcher checks it with the fence's own token, impersonated for a moment: the file, and
//! each folder above it, must refuse every access that would change it, replace it, move it or change its rights.
//! A real open by Windows answers, not a reading of the ACLs: the deny ACEs, the restricting list and the integrity
//! labels all count.

use std::path::Path;

use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Security::{ImpersonateLoggedOnUser, RevertToSelf};
use windows_sys::Win32::Storage::FileSystem::{
    CreateFileW, DELETE, FILE_ADD_FILE, FILE_ADD_SUBDIRECTORY, FILE_APPEND_DATA, FILE_DELETE_CHILD,
    FILE_FLAG_BACKUP_SEMANTICS, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE,
    FILE_WRITE_DATA, OPEN_EXISTING, WRITE_DAC, WRITE_OWNER,
};

use crate::refusal::{Refusal, Step};
use crate::sid::Token;
use crate::wide::{last_error, wide};

/// What must be refused on the file itself.
const ON_FILE: [(u32, &str); 5] = [
    (FILE_WRITE_DATA, "écrire"),
    (FILE_APPEND_DATA, "ajouter"),
    (DELETE, "supprimer ou renommer"),
    (WRITE_DAC, "changer ses droits"),
    (WRITE_OWNER, "changer son propriétaire"),
];

/// What must be refused on its folder.
const ON_PARENT: [(u32, &str); 3] = [
    (FILE_DELETE_CHILD, "y supprimer ou renommer"),
    (FILE_ADD_FILE, "y créer un fichier"),
    (FILE_ADD_SUBDIRECTORY, "y créer un dossier"),
];

/// What must be refused on every folder above (one moved away, another put in its place).
const ON_ANCESTOR: [(u32, &str); 4] = [
    (DELETE, "le supprimer ou le renommer"),
    (FILE_DELETE_CHILD, "y supprimer ou renommer"),
    (WRITE_DAC, "changer ses droits"),
    (WRITE_OWNER, "changer son propriétaire"),
];

/// The impersonation of the fence's token, undone when dropped.
struct Impersonation;

impl Impersonation {
    fn start(token: &Token) -> Result<Impersonation, String> {
        // SAFETY: a token handle with TOKEN_QUERY, TOKEN_DUPLICATE and TOKEN_IMPERSONATE (the launcher's own access).
        if unsafe { ImpersonateLoggedOnUser(token.handle()) } == 0 {
            return Err(last_error("ImpersonateLoggedOnUser"));
        }
        Ok(Impersonation)
    }
}

impl Drop for Impersonation {
    fn drop(&mut self) {
        // SAFETY: ends this thread's impersonation. If it failed, the thread would keep the fence's rights: the
        // launcher stops rather than go on so.
        if unsafe { RevertToSelf() } == 0 {
            eprintln!("escouade-fence-run : RevertToSelf a échoué");
            std::process::abort();
        }
    }
}

/// Whether the current thread opens `path` with `access`.
fn opens(path: &Path, access: u32) -> bool {
    let w = wide(path);
    // SAFETY: `w` is zero-ended; the handle, when there is one, is closed at once.
    unsafe {
        let h = CreateFileW(
            w.as_ptr(),
            access,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return false;
        }
        CloseHandle(h);
        true
    }
}

/// Refuses `config` if the fence's token could change it.
pub fn config_out_of_reach(token: &Token, config: &Path) -> Result<(), Refusal> {
    let refuse = |e: String| Refusal::new(Step::ConfigWritable, e);
    let found = {
        let _as_agent = Impersonation::start(token).map_err(refuse)?;
        let mut found = None;
        for (access, what) in ON_FILE {
            if opens(config, access) {
                found = Some((config.to_path_buf(), what));
                break;
            }
        }
        let mut ancestors = config.ancestors().skip(1);
        if found.is_none() {
            if let Some(parent) = ancestors.next() {
                for (access, what) in ON_PARENT.iter().chain(ON_ANCESTOR.iter()) {
                    if opens(parent, *access) {
                        found = Some((parent.to_path_buf(), *what));
                        break;
                    }
                }
            }
        }
        if found.is_none() {
            'up: for dir in ancestors {
                for (access, what) in ON_ANCESTOR {
                    if opens(dir, access) {
                        found = Some((dir.to_path_buf(), what));
                        break 'up;
                    }
                }
            }
        }
        found
    };
    match found {
        None => Ok(()),
        Some((path, what)) => Err(refuse(format!(
            "un agent sous la barrière pourrait {what} : {} (le fichier de configuration doit être dans le dossier \
             de données d'Escouade, fermé aux agents)",
            path.display()
        ))),
    }
}
