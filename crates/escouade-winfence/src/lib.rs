//! The fence of a private project under native Windows (WB-2 of `docs/WINDOWS-ISOLATION.md`, § 5.1; spec « Projets ›
//! Cloisonnement sous Windows natif »): the crate of `escouade-fence-run.exe`, which the app ships and signs beside
//! itself (`src-tauri/src/bin/escouade-fence-run.rs`).
//!
//! ```text
//! escouade-fence-run --config <file> -- <program> [arguments…]
//! ```
//!
//! - [`config`]: the file Escouade writes in its data folder, the only place the SIDs come from;
//! - `token` derives the fence's token from the launcher's own: restricted (the user, their session, the ordinary
//!   groups and the set's SID `S-1-9-…`), at low integrity (`S-1-16-4096`), with a default DACL of its own (SYSTEM,
//!   `LOCAL`, the set's SID, and `OWNER RIGHTS` cut to reading the descriptor); then reads it back;
//! - `guard` refuses a configuration file the fenced token could write, replace or re-permission;
//! - `launch` starts the command by `CreateProcessAsUser`, its standard handles (and they alone) and its console
//!   inherited (a terminal view's pseudo-console included), its tree in a Job killed with the launcher, and relays
//!   its exit code;
//! - [`refusal`]: each step that fails is said by an exit code and a line on the standard error, never by a launch
//!   without the fence.
//!
//! Elsewhere than Windows the crate holds the configuration and the refusals alone, and the program refuses.
//!
//! What it does not do (WB-3 to WB-5): the deny ACEs and the « low » labels on the folders, the agents' variables,
//! the wiring into the app.

pub mod config;
pub mod refusal;

#[cfg(windows)]
mod guard;
#[cfg(windows)]
pub mod launch;
#[cfg(windows)]
pub mod sid;
#[cfg(windows)]
pub mod token;
#[cfg(windows)]
mod wide;

use std::ffi::OsString;
use std::path::PathBuf;

use refusal::{Refusal, Step};

/// What the launcher is asked to run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Invocation {
    /// The configuration file, an absolute path.
    pub config: PathBuf,
    /// The program: a path, or a name looked for in `PATH` (with `PATHEXT`).
    pub program: OsString,
    pub args: Vec<OsString>,
}

pub const USAGE: &str = "\
escouade-fence-run --config <fichier> -- <programme> [arguments…]

Lance la commande sous la barrière d'un projet privé d'Escouade (Windows) : un jeton restreint à faible intégrité,
dérivé de celui du lanceur, d'après le fichier de configuration qu'Escouade écrit dans son dossier de données. Rend le
code de sortie de la commande ; un refus se dit par un code à lui et une ligne sur la sortie d'erreur, jamais par un
lancement sans la barrière.";

/// Reads the arguments (without the program's own name).
pub fn parse_args(args: &[OsString]) -> Result<Invocation, Refusal> {
    let usage = |why: &str| Refusal::new(Step::Usage, format!("{why}\n\n{USAGE}"));
    let mut config = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].to_str() {
            Some("--config") => {
                let v = args
                    .get(i + 1)
                    .ok_or_else(|| usage("--config attend un fichier"))?;
                if config.replace(PathBuf::from(v)).is_some() {
                    return Err(usage("--config est donné deux fois"));
                }
                i += 2;
            }
            Some("--") => {
                let config = config.ok_or_else(|| usage("--config manque"))?;
                if !config.is_absolute() {
                    return Err(usage(&format!(
                        "le fichier de configuration doit être un chemin absolu : {}",
                        config.display()
                    )));
                }
                let program = args
                    .get(i + 1)
                    .filter(|p| !p.is_empty())
                    .ok_or_else(|| usage("la commande manque après --"))?
                    .clone();
                return Ok(Invocation {
                    config,
                    program,
                    args: args[i + 2..].to_vec(),
                });
            }
            _ => {
                return Err(usage(&format!(
                    "argument inattendu « {} »",
                    args[i].to_string_lossy()
                )))
            }
        }
    }
    Err(usage("la commande manque (après --)"))
}

/// The program's `main`: the exit code of the command, or of the refusal.
pub fn main_with(args: &[OsString]) -> i32 {
    if matches!(
        args.first().and_then(|a| a.to_str()),
        Some("--help" | "-h" | "aide")
    ) {
        println!("{USAGE}");
        return 0;
    }
    let inv = match parse_args(args) {
        Ok(inv) => inv,
        Err(r) => return r.report(),
    };
    #[cfg(windows)]
    {
        match launch::run(&inv) {
            Ok(code) => code as i32,
            Err(r) => r.report(),
        }
    }
    #[cfg(not(windows))]
    {
        let _ = inv;
        Refusal::new(
            Step::NotWindows,
            "escouade-fence-run ne tourne que sous Windows",
        )
        .report()
    }
}

/// `main_with` on the process's own arguments.
pub fn main() -> i32 {
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    main_with(&args)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn os(v: &[&str]) -> Vec<OsString> {
        v.iter().map(OsString::from).collect()
    }

    #[cfg(windows)]
    const ABS: &str = r"C:\Users\x\.escouade\fence\a.json";
    #[cfg(not(windows))]
    const ABS: &str = "/home/x/.escouade/fence/a.json";

    #[test]
    fn the_arguments_read() {
        let inv = parse_args(&os(&["--config", ABS, "--", "cmd.exe", "/c", "exit 3"])).unwrap();
        assert_eq!(inv.config, PathBuf::from(ABS));
        assert_eq!(inv.program, OsString::from("cmd.exe"));
        assert_eq!(inv.args, os(&["/c", "exit 3"]));
        // What follows `--` is the command's, even what looks like an option.
        let inv = parse_args(&os(&["--config", ABS, "--", "x", "--config", "--"])).unwrap();
        assert_eq!(inv.args, os(&["--config", "--"]));
    }

    #[test]
    fn wrong_arguments_are_refused() {
        for a in [
            vec![],
            vec!["--", "cmd"],
            vec!["--config", ABS],
            vec!["--config", ABS, "--"],
            vec!["--config", ABS, "--", ""],
            vec!["--config"],
            vec!["--config", "rel.json", "--", "cmd"],
            vec!["--config", ABS, "--config", ABS, "--", "cmd"],
            vec!["--set-sid", "S-1-9-1", "--config", ABS, "--", "cmd"],
            vec!["cmd"],
        ] {
            let r = parse_args(&os(&a)).unwrap_err();
            assert_eq!(r.step, Step::Usage, "{a:?}");
        }
    }
}
