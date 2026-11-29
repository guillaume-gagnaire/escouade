//! Ce que les tests partagent : lancer le binaire, sous le jeton ou non.
#![allow(dead_code)]

use std::ffi::OsStr;
use std::path::Path;
use std::process::{Command, Output, Stdio};

pub const BIN: &str = env!("CARGO_BIN_EXE_fence-run-trial");

/// Le texte d'une sortie, stdout puis stderr.
pub fn text(o: &Output) -> String {
    format!(
        "{}{}",
        String::from_utf8_lossy(&o.stdout),
        String::from_utf8_lossy(&o.stderr)
    )
}

/// `fence-run-trial run [opts] -- args` dans `cwd`, avec `env` posées par le lanceur.
pub fn under_token<I, S>(opts: &[&str], cwd: &Path, env: &[(String, String)], args: I) -> Output
where
    I: IntoIterator<Item = S>,
    S: AsRef<OsStr>,
{
    let mut c = Command::new(BIN);
    c.arg("run").args(opts).arg("--cwd").arg(cwd);
    for (k, v) in env {
        c.arg("--env").arg(format!("{k}={v}"));
    }
    c.arg("--").args(args).stdin(Stdio::null());
    c.output().expect("le lanceur démarre")
}

/// Les variables de l'agent d'un projet d'essai, en texte pour `--env`.
pub fn env_of(
    p: &fence_run_trial::project::TrialProject,
    h: Option<fence_run_trial::project::Harness>,
) -> Vec<(String, String)> {
    p.env(h)
        .expect("variables")
        .into_iter()
        .map(|(k, v)| {
            (
                k.to_string_lossy().into_owned(),
                v.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

/// Un nouveau projet d'essai, le SID de l'ensemble par défaut.
pub fn project() -> fence_run_trial::project::TrialProject {
    let sid = fence_run_trial::sid::Sid::parse(fence_run_trial::project::DEFAULT_SET_SID).unwrap();
    fence_run_trial::project::TrialProject::create(sid).expect("projet d'essai")
}

/// Un programme de PATH, s'il est là.
pub fn which(name: &str) -> Option<std::path::PathBuf> {
    fence_run_trial::launch::resolve(OsStr::new(name)).ok()
}
