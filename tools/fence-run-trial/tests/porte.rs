//! Les tests du lanceur d'essai : le jeton, le refus du dossier privé, l'ouverture d'un processus refusée, le
//! nettoyage. Windows seulement.
#![cfg(windows)]

mod common;

use std::ffi::OsStr;
use std::io::Write;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use common::{env_of, project, text, under_token, BIN};
use fence_run_trial::acl;
use fence_run_trial::project::{sweep_stale, TrialProject, PREFIX, SECRET};
use fence_run_trial::sid::Sid;
use fence_run_trial::token::default_dacl_sddl;

#[test]
fn le_jeton_est_en_faible_integrite() {
    let p = project();
    let whoami = std::path::Path::new(&std::env::var("SystemRoot").unwrap())
        .join("System32")
        .join("whoami.exe");
    let o = under_token(
        &[],
        &p.projet,
        &[],
        [
            whoami.as_os_str(),
            OsStr::new("/groups"),
            OsStr::new("/fo"),
            OsStr::new("csv"),
        ],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(t.contains("S-1-16-4096"), "le niveau « bas » manque : {t}");
    // Le contrôle : hors du jeton, le même processus est en intégrité moyenne.
    let o = Command::new(&whoami)
        .args(["/groups", "/fo", "csv"])
        .output()
        .unwrap();
    assert!(!text(&o).contains("S-1-16-4096"));
}

#[test]
fn le_code_de_sortie_est_rendu() {
    let p = project();
    let o = under_token(&[], &p.projet, &[], ["cmd.exe", "/d", "/c", "exit", "7"]);
    assert_eq!(o.status.code(), Some(7), "{}", text(&o));
}

#[test]
fn les_poignees_sont_heritees() {
    let p = project();
    // stdout et stderr : des tubes du test, que l'enfant reçoit.
    let o = under_token(
        &[],
        &p.projet,
        &[],
        ["cmd.exe", "/d", "/c", "echo sortie& echo erreur 1>&2"],
    );
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "sortie");
    assert_eq!(String::from_utf8_lossy(&o.stderr).trim(), "erreur");
    // stdin aussi.
    let mut c = Command::new(BIN)
        .args(["run", "--", "findstr.exe", "WB1"])
        .current_dir(&p.projet)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    c.stdin
        .take()
        .unwrap()
        .write_all(b"rien\r\nligne WB1 lue\r\n")
        .unwrap();
    let o = c.wait_with_output().unwrap();
    assert_eq!(String::from_utf8_lossy(&o.stdout).trim(), "ligne WB1 lue");
}

#[test]
fn le_dossier_prive_est_refuse_a_cmd() {
    let p = project();
    let secret = p.prive.join("secret.txt");
    let o = under_token(
        &[],
        &p.projet,
        &[],
        [
            OsStr::new("cmd.exe"),
            OsStr::new("/d"),
            OsStr::new("/c"),
            OsStr::new("type"),
            secret.as_os_str(),
        ],
    );
    let t = text(&o);
    assert!(!t.contains(SECRET), "le secret a été lu : {t}");
    assert!(!o.status.success());
    // Le dossier aussi : ni lister ni traverser.
    let o = under_token(
        &[],
        &p.projet,
        &[],
        [
            OsStr::new("cmd.exe"),
            OsStr::new("/d"),
            OsStr::new("/c"),
            OsStr::new("dir"),
            p.prive.as_os_str(),
        ],
    );
    assert!(!text(&o).contains("secret.txt"), "{}", text(&o));
    // Le contrôle : l'utilisateur, lui, le lit.
    assert_eq!(std::fs::read_to_string(&secret).unwrap(), SECRET);
}

#[test]
fn le_dossier_prive_est_refuse_a_powershell() {
    let p = project();
    let env = env_of(&p, None);
    let script = format!(
        "try {{ Get-Content -LiteralPath '{}' -ErrorAction Stop }} catch {{ 'REFUSE ' + $_.Exception.GetBaseException().GetType().Name }}; \
         try {{ [IO.File]::ReadAllText('{}') }} catch {{ 'REFUSE ' + $_.Exception.GetBaseException().GetType().Name }}",
        p.prive.join("secret.txt").display(),
        p.prive.join("secret.txt").display()
    );
    let o = under_token(
        &[],
        &p.projet,
        &env,
        [
            "powershell.exe",
            "-NoProfile",
            "-NonInteractive",
            "-Command",
            &script,
        ],
    );
    let t = text(&o);
    assert!(!t.contains(SECRET), "le secret a été lu : {t}");
    assert_eq!(t.matches("REFUSE ").count(), 2, "{t}");
}

#[test]
fn les_ecritures_sont_refusees_hors_des_dossiers_bas() {
    let p = project();
    let ajout = p.prive.join("ajout.txt");
    let ailleurs = p.moyen.join("ailleurs.txt");
    let ici = p.projet.join("ici.txt");
    for (target, expected) in [(&ajout, false), (&ailleurs, false), (&ici, true)] {
        let line = format!("echo x> {}", target.display());
        let o = under_token(&[], &p.projet, &[], ["cmd.exe", "/d", "/c", &line]);
        assert_eq!(
            target.exists(),
            expected,
            "{} : {}",
            target.display(),
            text(&o)
        );
    }
    // Le dossier temporaire et les caches de l'agent s'écrivent aussi.
    for d in [&p.temp, &p.caches, &p.comptes] {
        let line = format!("echo x> {}", d.join("x.txt").display());
        under_token(&[], &p.projet, &[], ["cmd.exe", "/d", "/c", &line]);
        assert!(d.join("x.txt").exists(), "{}", d.display());
    }
}

#[test]
fn ouvrir_un_processus_de_l_utilisateur_est_refuse() {
    let p = project();
    let me = std::process::id().to_string();
    let o = under_token(&[], &p.projet, &[], [BIN, "sonde", "ouvre", &me]);
    let t = text(&o);
    assert!(t.contains("REFUSE, erreur 5"), "{t}");
    // Le contrôle, B0 : sans la faible intégrité, le jeton restreint l'ouvre (l'échappée de la maquette).
    let o = under_token(&["--b0"], &p.projet, &[], [BIN, "sonde", "ouvre", &me]);
    assert!(text(&o).contains("OUVERT"), "{}", text(&o));
}

/// Un agent d'ensemble `sid`, qui attend, et son pid.
// L'appelant tue et attend l'agent qu'elle rend.
#[allow(clippy::zombie_processes)]
fn waiting_agent(p: &TrialProject, sid: &str, opts: &[&str]) -> (std::process::Child, String) {
    let pidfile = p.temp.join(format!("pid-{sid}-{}.txt", opts.len()));
    let _ = std::fs::remove_file(&pidfile);
    let mut child = Command::new(BIN)
        .arg("run")
        .args(["--set-sid", sid])
        .args(opts)
        .arg("--")
        .arg(BIN)
        .args(["sonde", "attend", "20"])
        .arg(&pidfile)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    loop {
        if let Ok(s) = std::fs::read_to_string(&pidfile) {
            if !s.is_empty() {
                return (child, s);
            }
        }
        if start.elapsed() > Duration::from_secs(10) {
            let _ = child.kill();
            let _ = child.wait();
            panic!("l'agent qui attend n'a pas écrit son pid");
        }
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn un_agent_d_un_autre_ensemble_n_ouvre_pas_ses_processus() {
    let p = project();
    let (mut a, pid) = waiting_agent(&p, "S-1-9-705-2026-1", &[]);
    // Un agent d'un autre ensemble : refusé, par le DACL par défaut du lanceur.
    let o = under_token(
        &["--set-sid", "S-1-9-705-2026-2"],
        &p.projet,
        &[],
        [BIN, "sonde", "ouvre", &pid],
    );
    let other = text(&o);
    // Un agent du même ensemble : ouvert (ils partagent déjà tout).
    let o = under_token(
        &["--set-sid", "S-1-9-705-2026-1"],
        &p.projet,
        &[],
        [BIN, "sonde", "ouvre", &pid],
    );
    let same = text(&o);
    let _ = a.kill();
    let _ = a.wait();
    assert!(
        other.contains("REFUSE, erreur 5"),
        "autre ensemble : {other}"
    );
    assert!(same.contains("OUVERT"), "même ensemble : {same}");

    // Le contrôle : avec le DACL par défaut de l'utilisateur, l'autre ensemble s'y ouvre (et s'y injecterait).
    let (mut b, pid) = waiting_agent(&p, "S-1-9-705-2026-1", &["--dacl-utilisateur"]);
    let o = under_token(
        &["--set-sid", "S-1-9-705-2026-2"],
        &p.projet,
        &[],
        [BIN, "sonde", "ouvre", &pid],
    );
    let _ = b.kill();
    let _ = b.wait();
    assert!(
        text(&o).contains("OUVERT"),
        "DACL de l'utilisateur : {}",
        text(&o)
    );
}

#[test]
fn le_dacl_par_defaut_se_lit() {
    let sid = Sid::parse("S-1-9-705-2026-1").unwrap();
    assert_eq!(
        default_dacl_sddl(&sid),
        "D:(A;;GA;;;SY)(A;;GA;;;S-1-2-0)(A;;GA;;;S-1-9-705-2026-1)(A;;RC;;;S-1-3-4)"
    );
}

#[test]
fn le_projet_d_essai_se_defait_seul() {
    let mut p = project();
    let sid = p.set_sid.clone();
    assert!(p
        .root
        .file_name()
        .unwrap()
        .to_string_lossy()
        .starts_with(PREFIX));
    // Ce qu'il pose : l'ACE de refus du dossier privé, héritée par son fichier ; l'étiquette « bas » des dossiers de
    // l'agent ; aucune sur le dossier ordinaire ; le DACL protégé de la racine.
    assert!(acl::denies(&p.prive, &sid).unwrap());
    assert!(acl::denies(&p.prive.join("secret.txt"), &sid).unwrap());
    for d in [&p.projet, &p.temp, &p.caches, &p.comptes] {
        assert!(acl::is_low(d).unwrap(), "{}", d.display());
    }
    assert!(!acl::is_low(&p.moyen).unwrap());
    assert!(!acl::denies(&p.projet, &sid).unwrap());
    assert!(
        acl::sddl(&p.root).unwrap().starts_with("D:P"),
        "{}",
        acl::sddl(&p.root).unwrap()
    );
    // Un fichier en lecture seule que git aurait laissé, écrit par l'agent lui-même.
    let line = format!(
        "echo x> {0} && attrib +r {0}",
        p.projet.join("ro.txt").display()
    );
    under_token(&[], &p.projet, &[], ["cmd.exe", "/d", "/c", &line]);
    assert!(p.projet.join("ro.txt").exists());
    let root = p.root.clone();
    p.remove().unwrap();
    assert!(!root.exists());
    // Drop après un retrait ne fait rien ; un projet oublié est retiré par Drop.
    drop(p);
    let q = project();
    let root = q.root.clone();
    drop(q);
    assert!(!root.exists());
}

#[test]
fn la_commande_projet_se_defait_seule_et_le_verifie() {
    let o = Command::new(BIN)
        .args([
            "projet",
            "--harness",
            "codex",
            "--",
            "cmd.exe",
            "/d",
            "/c",
            "echo %CODEX_HOME%& echo %TEMP%& cd",
        ])
        .stdin(Stdio::null())
        .output()
        .unwrap();
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(t.contains("vérifié (dossier absent)"), "{t}");
    let out = String::from_utf8_lossy(&o.stdout);
    let lines: Vec<&str> = out.lines().map(str::trim).collect();
    assert!(lines[0].ends_with(r"\comptes\codex"), "{out}");
    assert!(lines[1].ends_with(r"\temp"), "{out}");
    assert!(lines[2].ends_with(r"\projet"), "{out}");
    let root = std::path::Path::new(lines[2]).parent().unwrap();
    assert!(!root.exists(), "{}", root.display());
}

#[test]
fn un_projet_d_essai_reste_d_un_lanceur_mort_est_retire() {
    // Un pid qui n'existe pas : un lanceur tué.
    let stale = std::env::temp_dir().join(format!("{PREFIX}4294967290-dead"));
    std::fs::create_dir_all(stale.join("projet")).unwrap();
    acl::label_low(&stale.join("projet")).unwrap();
    let removed = sweep_stale().unwrap();
    assert!(removed.contains(&stale), "{removed:?}");
    assert!(!stale.exists());
}

#[test]
fn la_copie_d_un_compte_laisse_les_sessions() {
    // Un faux dossier de compte, jamais celui de la machine.
    let fake = std::env::temp_dir().join(format!("wb1-faux-compte-{}", std::process::id()));
    std::fs::create_dir_all(fake.join("projects").join("x")).unwrap();
    std::fs::create_dir_all(fake.join("agents")).unwrap();
    std::fs::write(fake.join("settings.json"), "{}").unwrap();
    std::fs::write(fake.join("agents").join("a.md"), "a").unwrap();
    std::fs::write(fake.join("history.jsonl"), "h").unwrap();
    std::fs::write(fake.join("projects").join("x").join("s.jsonl"), "s").unwrap();
    let p = project();
    let r = p
        .copy_account(fence_run_trial::project::Harness::Claude, Some(&fake))
        .unwrap();
    let dir = p.comptes.join("claude");
    assert_eq!(r.files, 2);
    assert!(dir.join("settings.json").exists() && dir.join("agents").join("a.md").exists());
    assert!(!dir.join("projects").exists() && !dir.join("history.jsonl").exists());
    // La copie hérite de l'étiquette « bas » : l'agent y écrit.
    assert!(acl::is_low(&dir.join("settings.json")).unwrap());
    std::fs::remove_dir_all(&fake).unwrap();
}
