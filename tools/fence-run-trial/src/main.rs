//! `fence-run-trial` : le lanceur d'essai de WB-1 (ESC-705), jamais branché à Escouade. Voir `README.md`.

#[cfg(not(windows))]
fn main() {
    eprintln!(
        "fence-run-trial : Windows seulement (le cloisonnement essayé est celui de Windows natif)."
    );
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    std::process::exit(win::main());
}

#[cfg(windows)]
mod win {
    use std::ffi::OsString;
    use std::path::PathBuf;

    use fence_run_trial::launch::{run, Launch};
    use fence_run_trial::probe;
    use fence_run_trial::project::{
        leftovers, sweep_stale, Harness, TrialProject, DEFAULT_SET_SID,
    };
    use fence_run_trial::sid::Sid;
    use fence_run_trial::token::TokenSpec;

    const USAGE: &str = "\
fence-run-trial : lance une commande sous le jeton restreint à faible intégrité de WB-1 (jamais branché à Escouade).

  fence-run-trial run [options] -- <programme> [arguments…]
      Lance la commande sous le jeton, poignées et console héritées, et rend son code de sortie.
      --set-sid <SID>        le SID de l'ensemble (défaut : S-1-9-705-2026-1)
      --cwd <dossier>        le dossier de la commande
      --env <NOM=valeur>     une variable posée par-dessus celles du lanceur (répétable)
      --b0                   sans la faible intégrité (B0 de la maquette, pour comparer : n'est pas une barrière)
      --dacl-utilisateur     le DACL par défaut de l'utilisateur au lieu de celui du lanceur (pour comparer)

  fence-run-trial projet [options] [-- <programme> [arguments…]]
      Crée le projet d'essai dans un dossier temporaire (un dossier « privé » refusé, les étiquettes « bas »), lance
      la commande sous le jeton dans son dossier « projet », puis retire tout et le vérifie.
      --harness <claude|codex|opencode|copilot>   prépare le dossier de compte du harness ; la commande par défaut
                             est alors le harness lui-même (sinon : powershell)
      --copier-compte        copie le compte de la machine du harness dans le projet d'essai (à lancer par vous)
      --git-copie            copie Git for Windows dans le projet d'essai et la met devant dans PATH (Git Bash, sh
                             et ssh de MSYS2 sous la faible intégrité, même quand vos Git Bash tournent)
      --compte-source <dossier>   copie ce dossier de compte au lieu de celui de la machine
      --set-sid <SID>        le SID de l'ensemble

  fence-run-trial nettoyer
      Retire les projets d'essai restés sous le dossier temporaire (un lanceur tué) et dit ce qui reste.

  fence-run-trial sonde ouvre <pid>             essaie d'ouvrir le processus <pid> pour s'y injecter
  fence-run-trial sonde presse-papiers-lit      dit si le presse-papiers se lit (sans montrer son texte, sauf un repère WB1)
  fence-run-trial sonde presse-papiers-ecrit <texte>
  fence-run-trial sonde attend <secondes> [fichier]   attend (un agent qu'un autre essaie d'ouvrir), son pid écrit
                             dans le fichier
";

    fn fail(msg: impl std::fmt::Display) -> i32 {
        eprintln!("fence-run-trial : {msg}");
        125
    }

    pub fn main() -> i32 {
        let args: Vec<OsString> = std::env::args_os().skip(1).collect();
        let Some(cmd) = args.first().and_then(|a| a.to_str()) else {
            eprint!("{USAGE}");
            return 2;
        };
        match cmd {
            "run" => cmd_run(&args[1..]),
            "projet" => cmd_projet(&args[1..]),
            "nettoyer" => cmd_nettoyer(),
            "sonde" => cmd_sonde(&args[1..]),
            "aide" | "--help" | "-h" => {
                print!("{USAGE}");
                0
            }
            other => fail(format!("commande inconnue « {other} »\n\n{USAGE}")),
        }
    }

    /// Les options, puis ce qui suit `--`.
    struct Parsed {
        opts: Vec<(String, Option<OsString>)>,
        rest: Vec<OsString>,
    }

    fn parse(args: &[OsString], with_value: &[&str], flags: &[&str]) -> Result<Parsed, String> {
        let mut opts = Vec::new();
        let mut i = 0;
        while i < args.len() {
            let a = args[i].to_string_lossy().into_owned();
            if a == "--" {
                return Ok(Parsed {
                    opts,
                    rest: args[i + 1..].to_vec(),
                });
            }
            if with_value.contains(&a.as_str()) {
                let v = args.get(i + 1).ok_or(format!("{a} attend une valeur"))?;
                opts.push((a, Some(v.clone())));
                i += 2;
            } else if flags.contains(&a.as_str()) {
                opts.push((a, None));
                i += 1;
            } else {
                return Err(format!("option inconnue « {a} »"));
            }
        }
        Ok(Parsed {
            opts,
            rest: Vec::new(),
        })
    }

    impl Parsed {
        fn value(&self, k: &str) -> Option<&OsString> {
            self.opts
                .iter()
                .rev()
                .find(|(n, _)| n == k)
                .and_then(|(_, v)| v.as_ref())
        }
        fn values(&self, k: &str) -> Vec<&OsString> {
            self.opts
                .iter()
                .filter(|(n, _)| n == k)
                .filter_map(|(_, v)| v.as_ref())
                .collect()
        }
        fn flag(&self, k: &str) -> bool {
            self.opts.iter().any(|(n, _)| n == k)
        }
        fn set_sid(&self) -> Result<Sid, String> {
            let s = self
                .value("--set-sid")
                .map(|v| v.to_string_lossy().into_owned());
            Sid::parse(s.as_deref().unwrap_or(DEFAULT_SET_SID)).map_err(|e| e.to_string())
        }
    }

    fn cmd_run(args: &[OsString]) -> i32 {
        let p = match parse(
            args,
            &["--set-sid", "--cwd", "--env"],
            &["--b0", "--dacl-utilisateur"],
        ) {
            Ok(p) => p,
            Err(e) => return fail(e),
        };
        let Some((program, rest)) = p.rest.split_first() else {
            return fail("run : la commande manque après --");
        };
        let set_sid = match p.set_sid() {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        let mut env = Vec::new();
        for kv in p.values("--env") {
            let s = kv.to_string_lossy();
            let Some((k, v)) = s.split_once('=') else {
                return fail(format!("--env {s} : NOM=valeur attendu"));
            };
            env.push((OsString::from(k), OsString::from(v)));
        }
        let launch = Launch {
            token: TokenSpec {
                set_sid,
                low: !p.flag("--b0"),
                user_default_dacl: p.flag("--dacl-utilisateur"),
            },
            program: program.clone(),
            args: rest.to_vec(),
            cwd: p.value("--cwd").map(PathBuf::from),
            env,
        };
        match run(&launch) {
            Ok(code) => code as i32,
            Err(e) => fail(e),
        }
    }

    fn cmd_projet(args: &[OsString]) -> i32 {
        let p = match parse(
            args,
            &["--set-sid", "--harness", "--compte-source"],
            &["--copier-compte", "--git-copie"],
        ) {
            Ok(p) => p,
            Err(e) => return fail(e),
        };
        let harness = match p
            .value("--harness")
            .map(|h| h.to_string_lossy().into_owned())
        {
            None => None,
            Some(h) => match Harness::parse(&h) {
                Some(h) => Some(h),
                None => {
                    return fail(format!(
                        "harness inconnu « {h} » (claude, codex, opencode, copilot)"
                    ))
                }
            },
        };
        let set_sid = match p.set_sid() {
            Ok(s) => s,
            Err(e) => return fail(e),
        };
        match sweep_stale() {
            Ok(old) if !old.is_empty() => {
                eprintln!("Anciens projets d'essai retirés : {}", old.len())
            }
            Ok(_) => {}
            Err(e) => eprintln!("Un ancien projet d'essai n'a pas pu être retiré : {e}"),
        }
        let mut project = match TrialProject::create(set_sid.clone()) {
            Ok(p) => p,
            Err(e) => return fail(format!("projet d'essai : {e}")),
        };
        if p.flag("--copier-compte") || p.value("--compte-source").is_some() {
            let Some(h) = harness else {
                return fail("--copier-compte demande --harness");
            };
            let source = p.value("--compte-source").map(PathBuf::from);
            match project.copy_account(h, source.as_deref()) {
                Ok(r) => eprintln!(
                    "Compte de {} copié dans le projet d'essai : {} fichiers (laissés : {})",
                    h.name(),
                    r.files,
                    if r.skipped.is_empty() {
                        "rien".into()
                    } else {
                        r.skipped.join(", ")
                    }
                ),
                Err(e) => return fail(format!("copie du compte : {e}")),
            }
        }
        let mut env = match project.env(harness) {
            Ok(e) => e,
            Err(e) => return fail(e),
        };
        if p.flag("--git-copie") {
            match project.copy_git() {
                Ok(git) => {
                    eprintln!(
                        "Git for Windows copié dans le projet d'essai : {}",
                        git.display()
                    );
                    env.extend(project.git_env(&git));
                }
                Err(e) => return fail(format!("copie de Git : {e}")),
            }
        }
        let (program, rest): (OsString, Vec<OsString>) = match p.rest.split_first() {
            Some((prog, rest)) => (prog.clone(), rest.to_vec()),
            None => match harness {
                Some(h) => (h.name().into(), Vec::new()),
                None => ("powershell".into(), vec!["-NoLogo".into()]),
            },
        };
        eprintln!("Projet d'essai : {}", project.root.display());
        eprintln!(
            "  dossier de l'agent (étiquette « bas ») : {}",
            project.projet.display()
        );
        eprintln!(
            "  dossier « privé » refusé à l'agent     : {}  (%ESCOUADE_WB1_PRIVE%)",
            project.prive.display()
        );
        eprintln!(
            "  dossier ordinaire, non écrit par lui   : {}  (%ESCOUADE_WB1_MOYEN%)",
            project.moyen.display()
        );
        if let Some(h) = harness {
            eprintln!(
                "  compte de {} (étiquette « bas »)     : {}",
                h.name(),
                project.comptes.join(h.name()).display()
            );
        }
        eprintln!("  SID de l'ensemble : {set_sid} ; jeton restreint, faible intégrité");
        eprintln!("Lancement sous le jeton : {}", program.to_string_lossy());
        eprintln!();
        let launch = Launch {
            token: TokenSpec::b2(set_sid),
            program,
            args: rest,
            cwd: Some(project.projet.clone()),
            env,
        };
        let code = match run(&launch) {
            Ok(c) => c as i32,
            Err(e) => fail(e),
        };
        eprintln!();
        match project.remove() {
            Ok(()) => eprintln!("Projet d'essai retiré, ACE et étiquettes comprises : vérifié (dossier absent)."),
            Err(e) => eprintln!("Le projet d'essai n'a pas pu être retiré ({e}) : « fence-run-trial nettoyer » le retire."),
        }
        code
    }

    fn cmd_nettoyer() -> i32 {
        match sweep_stale() {
            Ok(r) => println!("Projets d'essai retirés : {}", r.len()),
            Err(e) => return fail(e),
        }
        let left = leftovers();
        if left.is_empty() {
            println!("Aucun projet d'essai sous le dossier temporaire : vérifié.");
            0
        } else {
            for l in &left {
                println!("Encore là (son lanceur tourne) : {}", l.display());
            }
            1
        }
    }

    fn cmd_sonde(args: &[OsString]) -> i32 {
        let a: Vec<String> = args
            .iter()
            .map(|s| s.to_string_lossy().into_owned())
            .collect();
        match a.iter().map(String::as_str).collect::<Vec<_>>().as_slice() {
            ["ouvre", pid] => {
                let Ok(pid) = pid.parse::<u32>() else {
                    return fail("sonde ouvre : un pid attendu");
                };
                match probe::open_for_injection(pid) {
                    Ok(()) => {
                        println!("OUVERT (VM_WRITE, CREATE_THREAD) : {pid}");
                        0
                    }
                    Err(code) => {
                        println!("REFUSE, erreur {code} : {pid}");
                        1
                    }
                }
            }
            ["presse-papiers-lit"] => match probe::clipboard_text() {
                // Seul un repère de l'essai est montré : jamais le texte de l'utilisateur.
                Ok(Some(t)) if t.starts_with("WB1-") => {
                    println!("LU : {t}");
                    0
                }
                Ok(Some(_)) => {
                    println!("LU : un autre texte (non montré)");
                    0
                }
                Ok(None) => {
                    println!("LU : pas de texte");
                    0
                }
                Err(e) => {
                    println!("REFUSE : {e}");
                    1
                }
            },
            ["presse-papiers-ecrit", text] => match probe::set_clipboard_text(text) {
                Ok(()) => {
                    println!("ECRIT");
                    0
                }
                Err(e) => {
                    println!("REFUSE : {e}");
                    1
                }
            },
            ["attend", secs, rest @ ..] => {
                // Le pid de la sonde, écrit dans un fichier pour qu'un autre essai la vise.
                if let [file] = rest {
                    if let Err(e) = std::fs::write(file, std::process::id().to_string()) {
                        return fail(format!("sonde attend : {e}"));
                    }
                }
                let s = secs.parse::<u64>().unwrap_or(30);
                std::thread::sleep(std::time::Duration::from_secs(s));
                0
            }
            _ => fail(format!("sonde inconnue\n\n{USAGE}")),
        }
    }
}
