//! Les essais de l'agent sous le jeton (WB-1, critère 2), sans aucun identifiant : chaque test écrit une ligne
//! « ESSAI … » que le rapport reprend (`cargo test --test essais -- --nocapture --include-ignored`).
//! Windows seulement.
#![cfg(windows)]

mod common;

use std::ffi::OsStr;
use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use common::{env_of, project, text, under_token, which, BIN};
use fence_run_trial::project::{Harness, SECRET};

fn report(name: &str, result: &str) {
    println!("ESSAI {name} : {result}");
}

/// Le port d'un écouteur de l'essai : `ESCOUADE_PORT_BASE` + `offset` si la variable est là, sinon un port libre.
fn port(offset: u16) -> u16 {
    std::env::var("ESCOUADE_PORT_BASE")
        .ok()
        .and_then(|p| p.parse::<u16>().ok())
        .map(|p| p + offset)
        .unwrap_or(0)
}

/// Lance `args` dans une pseudo-console (ConPTY, comme `src-tauri/src/pty.rs`), envoie `input`, et rend ce que la
/// console a montré et le code de sortie.
fn in_conpty(args: &[&str], cwd: &Path, input: &str) -> (String, u32) {
    use portable_pty::{native_pty_system, CommandBuilder, PtySize};
    let pty = native_pty_system();
    let pair = pty
        .openpty(PtySize {
            rows: 30,
            cols: 100,
            pixel_width: 0,
            pixel_height: 0,
        })
        .unwrap();
    let mut cmd = CommandBuilder::new(BIN);
    cmd.args(args);
    cmd.cwd(cwd);
    let mut child = pair.slave.spawn_command(cmd).unwrap();
    drop(pair.slave);
    let mut reader = pair.master.try_clone_reader().unwrap();
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let mut buf = [0u8; 4096];
        while let Ok(n) = reader.read(&mut buf) {
            if n == 0 || tx.send(buf[..n].to_vec()).is_err() {
                break;
            }
        }
    });
    let mut writer = pair.master.take_writer().unwrap();
    let mut input_sent = input.is_empty();
    let start = Instant::now();
    let mut out = Vec::new();
    let mut answered = 0;
    let status = loop {
        while let Ok(chunk) = rx.try_recv() {
            out.extend(chunk);
        }
        // ConPTY demande la position du curseur (`ESC [ 6 n`) et attend la réponse avant de lancer quoi que ce soit,
        // comme le terminal d'Escouade y répond (`src-tauri/src/pty.rs`).
        let asked = out.windows(4).filter(|w| w == b"\x1b[6n").count();
        while answered < asked {
            writer.write_all(b"\x1b[1;1R").unwrap();
            writer.flush().unwrap();
            answered += 1;
        }
        if !input_sent && start.elapsed() > Duration::from_millis(2500) {
            writer.write_all(input.as_bytes()).unwrap();
            writer.flush().unwrap();
            input_sent = true;
        }
        if let Some(s) = child.try_wait().unwrap() {
            break s;
        }
        assert!(
            start.elapsed() < Duration::from_secs(60),
            "la pseudo-console ne finit pas : {}",
            String::from_utf8_lossy(&out)
        );
        std::thread::sleep(Duration::from_millis(50));
    };
    std::thread::sleep(Duration::from_millis(300));
    while let Ok(chunk) = rx.try_recv() {
        out.extend(chunk);
    }
    drop(writer);
    drop(pair.master);
    (
        String::from_utf8_lossy(&out).into_owned(),
        status.exit_code(),
    )
}

#[test]
fn conpty_heberge_le_lanceur_et_son_enfant() {
    let p = project();
    let (out, code) = in_conpty(
        &[
            "run",
            "--",
            "powershell.exe",
            "-NoProfile",
            "-Command",
            "'LARGEUR=' + [Console]::WindowWidth; 'ESSAI-CONPTY'; exit 3",
        ],
        &p.projet,
        "",
    );
    assert!(out.contains("ESSAI-CONPTY"), "{out}");
    assert!(
        out.contains("LARGEUR=100"),
        "la console de l'enfant n'est pas la pseudo-console : {out}"
    );
    assert_eq!(code, 3);
    // L'entrée aussi : une console interactive, sous le jeton, tapée par la pseudo-console.
    let (out, code) = in_conpty(
        &["run", "--", "cmd.exe", "/d", "/k"],
        &p.projet,
        "echo ESSAI-ENTREE-%CD%\r\nexit 4\r\n",
    );
    assert!(out.contains("ESSAI-ENTREE-"), "{out}");
    assert_eq!(code, 4);
    report("conpty", "marche : sortie, taille (100 colonnes), entrée et code de sortie passent par la pseudo-console");
}

/// Un Git Bash de l'utilisateur (intégrité moyenne) qui tourne quelques secondes.
fn medium_bash(bash: &Path, secs: u32) -> Child {
    let c = Command::new(bash)
        .args([
            "--norc",
            "--noprofile",
            "-c",
            &format!("while (( SECONDS < {secs} )); do :; done"),
        ])
        .stdin(Stdio::null())
        .spawn()
        .unwrap();
    std::thread::sleep(Duration::from_millis(1500));
    c
}

fn git_install_bash() -> Option<PathBuf> {
    let git = which("git")?;
    git.ancestors()
        .map(|a| a.join("bin").join("bash.exe"))
        .find(|b| b.is_file())
}

#[test]
fn git_bash_de_l_installation_casse_et_sa_copie_marche() {
    let Some(bash) = git_install_bash() else {
        report("git-bash", "non essayé : Git for Windows absent");
        return;
    };
    let p = project();
    let env = env_of(&p, None);
    // Avec un Git Bash de l'utilisateur ouvert (le cas de tout poste où un agent Claude Code tourne) : refusé.
    let mut m = medium_bash(&bash, 8);
    let o = under_token(
        &[],
        &p.projet,
        &env,
        [
            bash.as_os_str(),
            OsStr::new("--norc"),
            OsStr::new("--noprofile"),
            OsStr::new("-c"),
            OsStr::new("echo ok"),
        ],
    );
    let _ = m.kill();
    let _ = m.wait();
    let t = text(&o);
    assert!(
        t.contains("NtCreateDirectoryObject") && t.contains("0xC0000022"),
        "{t}"
    );

    // La copie de Git dans le projet d'essai : un autre espace d'objets, à l'agent.
    let git = p.copy_git().unwrap();
    let mut env = env_of(&p, None);
    env.extend(p.git_env(&git).into_iter().map(|(k, v)| {
        (
            k.to_string_lossy().into_owned(),
            v.to_string_lossy().into_owned(),
        )
    }));
    let mut m = medium_bash(&bash, 10);
    let script = "echo ok-bash; cat \"$ESCOUADE_WB1_PRIVE/secret.txt\" 2>&1; echo ici > ici.txt && cat ici.txt; \
                  cat <<FIN\nheredoc-ok\nFIN\nls /tmp >/dev/null && echo tmp-ok; git status --short";
    let copy_bash = git.join("bin").join("bash.exe");
    let o = under_token(
        &[],
        &p.projet,
        &env,
        [
            copy_bash.as_os_str(),
            OsStr::new("--norc"),
            OsStr::new("--noprofile"),
            OsStr::new("-c"),
            OsStr::new(script),
        ],
    );
    let _ = m.kill();
    let _ = m.wait();
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(
        t.contains("ok-bash")
            && t.contains("ici")
            && t.contains("heredoc-ok")
            && t.contains("tmp-ok"),
        "{t}"
    );
    assert!(
        t.contains("Permission denied") && !t.contains(SECRET),
        "{t}"
    );
    report(
        "git-bash",
        "casse avec l'installation dès qu'un Git Bash de l'utilisateur tourne (NtCreateDirectoryObject 0xC0000022) ; \
         se répare par une copie de Git dans un dossier à l'agent (bash, heredoc, /tmp « bas », privé refusé)",
    );
}

#[test]
fn powershell_sous_le_jeton() {
    let p = project();
    let env = env_of(&p, None);
    let script = format!(
        "Set-Content ici.txt 'ici'; Get-Content ici.txt; (Get-ChildItem).Count; \
         $f = New-TemporaryFile; 'tmp:' + ($f.FullName -like '{}*'); \
         Add-Type -TypeDefinition 'public static class W {{ public static int D() {{ return 42; }} }}'; 'add-type:' + [W]::D(); \
         try {{ Get-Content -LiteralPath '{}' -ErrorAction Stop }} catch {{ 'prive:REFUSE' }}; \
         try {{ Set-Content -LiteralPath '{}' x -ErrorAction Stop; 'moyen:ECRIT' }} catch {{ 'moyen:REFUSE' }}",
        p.temp.display(),
        p.prive.join("secret.txt").display(),
        p.moyen.join("x.txt").display()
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
    assert!(
        t.contains("ici") && t.contains("tmp:True") && t.contains("add-type:42"),
        "{t}"
    );
    assert!(
        t.contains("prive:REFUSE") && t.contains("moyen:REFUSE") && !t.contains(SECRET),
        "{t}"
    );
    let pwsh = which("pwsh");
    let seven = pwsh.map(|pw| {
        let o = under_token(
            &[],
            &p.projet,
            &env,
            [
                pw.as_os_str(),
                OsStr::new("-NoProfile"),
                OsStr::new("-Command"),
                OsStr::new("'pwsh:' + $PSVersionTable.PSVersion"),
            ],
        );
        text(&o)
    });
    if let Some(s) = &seven {
        assert!(s.contains("pwsh:7"), "{s}");
    }
    report(
        "powershell",
        &format!(
            "marche : Windows PowerShell (écriture dans le projet, TEMP à lui, Add-Type), privé et dossier ordinaire refusés ; pwsh 7 : {}",
            if seven.is_some() { "marche" } else { "absent" }
        ),
    );
}

#[test]
fn git_dans_le_projet_d_essai() {
    let p = project();
    let env = env_of(&p, None);
    let run = |args: &[&str]| {
        let mut v = vec!["git"];
        v.extend_from_slice(args);
        under_token(&[], &p.projet, &env, v)
    };
    std::fs::write(p.projet.join("a.txt"), "a\n").unwrap();
    let o = run(&["status", "--short"]);
    assert!(text(&o).contains("a.txt"), "{}", text(&o));
    let o = run(&["add", "a.txt"]);
    assert!(o.status.success(), "{}", text(&o));
    let o = run(&[
        "-c",
        "user.name=Essai",
        "-c",
        "user.email=essai@escouade.invalid",
        "commit",
        "-q",
        "-m",
        "essai sous le jeton",
    ]);
    assert!(o.status.success(), "{}", text(&o));
    let o = run(&["log", "--oneline"]);
    assert!(text(&o).contains("essai sous le jeton"), "{}", text(&o));
    // Lire la configuration de l'utilisateur (~/.gitconfig) : permis, la lecture n'est pas fermée.
    let o = run(&["config", "--global", "--list", "--name-only"]);
    let global_ok = o.status.success();
    // Un hook (sh de MSYS2) avec le git de l'installation, un Git Bash de l'utilisateur ouvert : il casse comme Git Bash.
    let hook = p.projet.join(".git").join("hooks").join("pre-commit");
    std::fs::write(&hook, "#!/bin/sh\necho HOOK-LANCE\n").unwrap();
    std::fs::write(p.projet.join("b.txt"), "b\n").unwrap();
    run(&["add", "b.txt"]);
    let hook_note = match git_install_bash() {
        Some(bash) => {
            let mut m = medium_bash(&bash, 8);
            let o = run(&[
                "-c",
                "user.name=Essai",
                "-c",
                "user.email=essai@escouade.invalid",
                "commit",
                "-q",
                "-m",
                "avec hook",
            ]);
            let _ = m.kill();
            let _ = m.wait();
            let t = text(&o);
            if t.contains("HOOK-LANCE") {
                "le hook passe".to_string()
            } else {
                assert!(t.contains("0xC0000022") || !o.status.success(), "{t}");
                "un hook (sh de MSYS2) casse avec l'installation quand un Git Bash de l'utilisateur tourne : la copie de Git le répare".to_string()
            }
        }
        None => "hook non essayé".to_string(),
    };
    report(
        "git",
        &format!(
            "marche : status, add, commit, log dans le projet ; ~/.gitconfig lu : {} ; {hook_note}",
            if global_ok { "oui" } else { "non" }
        ),
    );
}

#[test]
fn node_et_npm_sous_le_jeton() {
    let Some(_) = which("node") else {
        report("node-npm", "non essayé : node absent");
        return;
    };
    let p = project();
    let env = env_of(&p, None);
    let o = under_token(
        &[],
        &p.projet,
        &env,
        ["node", "-e", "const fs=require('fs'),os=require('os');fs.writeFileSync('n.txt','n');fs.writeFileSync(os.tmpdir()+'/t.txt','t');\
                        try{fs.readFileSync(process.env.ESCOUADE_WB1_PRIVE+'/secret.txt');console.log('prive:LU')}catch(e){console.log('prive:'+e.code)}\
                        console.log('node:'+process.version)"],
    );
    let t = text(&o);
    assert!(
        t.contains("node:v")
            && t.contains("prive:EPERM")
            && p.projet.join("n.txt").exists()
            && p.temp.join("t.txt").exists(),
        "{t}"
    );
    let o = under_token(&[], &p.projet, &env, ["npm", "--version"]);
    assert!(o.status.success(), "{}", text(&o));
    let o = under_token(&[], &p.projet, &env, ["npm", "init", "-y"]);
    assert!(
        o.status.success() && p.projet.join("package.json").exists(),
        "{}",
        text(&o)
    );
    // Un script du paquet (lancé par cmd.exe) : `npm run env` prendrait le `env.exe` de MSYS2 s'il est dans PATH.
    let o = under_token(
        &[],
        &p.projet,
        &env,
        [
            "npm",
            "pkg",
            "set",
            "scripts.cache=node -p process.env.npm_config_cache",
        ],
    );
    assert!(o.status.success(), "{}", text(&o));
    let o = under_token(&[], &p.projet, &env, ["npm", "run", "cache", "--silent"]);
    let npm_env = text(&o);
    assert!(
        npm_env.contains(&p.caches.join("npm").display().to_string()),
        "{npm_env}"
    );
    report("node-npm", "marche : node (écrit dans le projet et TEMP, privé : EPERM), npm --version, npm init, npm run ; le cache npm est le sien");
}

#[test]
#[ignore = "réseau : npm install depuis le registre"]
fn npm_install_avec_son_cache() {
    let p = project();
    let env = env_of(&p, None);
    let o = under_token(&[], &p.projet, &env, ["npm", "init", "-y"]);
    assert!(o.status.success(), "{}", text(&o));
    let o = under_token(
        &[],
        &p.projet,
        &env,
        [
            "npm",
            "install",
            "--no-audit",
            "--no-fund",
            "is-number@7.0.0",
        ],
    );
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    assert!(
        p.projet
            .join("node_modules")
            .join("is-number")
            .join("package.json")
            .exists(),
        "{t}"
    );
    assert!(
        p.caches.join("npm").join("_cacache").exists(),
        "le cache npm n'est pas le sien : {t}"
    );
    // Sans npm_config_cache, le cache de l'utilisateur (~/.npm, AppData) n'est pas écrit : refusé.
    let mut env2: Vec<(String, String)> = env
        .into_iter()
        .filter(|(k, _)| k != "npm_config_cache")
        .collect();
    env2.push(("npm_config_prefer_online".into(), "true".into()));
    let o = under_token(
        &[],
        &p.projet,
        &env2,
        ["npm", "install", "--no-audit", "--no-fund", "is-odd@3.0.1"],
    );
    report(
        "npm-install",
        &format!(
            "marche avec npm_config_cache sur un dossier à lui ; sans lui : {}",
            if o.status.success() {
                "passe aussi".to_string()
            } else {
                format!(
                    "casse ({})",
                    text(&o)
                        .lines()
                        .find(|l| l.contains("EPERM") || l.contains("EACCES") || l.contains("ERR"))
                        .unwrap_or("échec")
                        .trim()
                )
            }
        ),
    );
}

#[test]
fn cargo_build_d_un_petit_crate() {
    let Some(_) = which("cargo") else {
        report("cargo", "non essayé : cargo absent");
        return;
    };
    let p = project();
    let krate = p.projet.join("essai");
    std::fs::create_dir_all(krate.join("src")).unwrap();
    std::fs::write(
        krate.join("Cargo.toml"),
        "[package]\nname = \"essai\"\nversion = \"0.1.0\"\nedition = \"2021\"\n\n[workspace]\n",
    )
    .unwrap();
    std::fs::write(
        krate.join("src").join("main.rs"),
        "fn main() { println!(\"ESSAI-CARGO\"); }\n",
    )
    .unwrap();
    let mut env = env_of(&p, None);
    env.push((
        "CARGO_TARGET_DIR".into(),
        krate.join("target").display().to_string(),
    ));
    let o = under_token(&[], &krate, &env, ["cargo", "build", "--offline"]);
    let t = text(&o);
    assert!(o.status.success(), "{t}");
    let exe = krate.join("target").join("debug").join("essai.exe");
    let o = under_token(&[], &krate, &env, [exe.as_os_str()]);
    assert!(text(&o).contains("ESSAI-CARGO"), "{}", text(&o));
    report("cargo", "marche : cargo build --offline d'un crate sans dépendance (CARGO_TARGET_DIR dans le projet), et son binaire");
}

#[test]
fn la_boucle_locale_est_ouverte() {
    let p = project();
    let env = env_of(&p, None);
    // L'agent joint un écouteur de l'utilisateur (le serveur MCP d'Escouade, un proxy local).
    let l = TcpListener::bind(("127.0.0.1", port(0))).unwrap();
    let port0 = l.local_addr().unwrap().port();
    let server = std::thread::spawn(move || {
        let (mut s, _) = l.accept().unwrap();
        let mut buf = [0u8; 1024];
        let _ = s.read(&mut buf);
        s.write_all(b"HTTP/1.0 200 OK\r\nContent-Length: 9\r\n\r\nMCP-LOCAL")
            .unwrap();
    });
    let url = format!("http://127.0.0.1:{port0}/");
    let o = under_token(&[], &p.projet, &env, ["curl.exe", "-s", "-m", "10", &url]);
    server.join().unwrap();
    assert_eq!(
        String::from_utf8_lossy(&o.stdout),
        "MCP-LOCAL",
        "{}",
        text(&o)
    );
    // Et il écoute lui-même (un serveur de développement) : le test le joint.
    let port1 = match port(1) {
        0 => {
            let t = TcpListener::bind("127.0.0.1:0").unwrap();
            t.local_addr().unwrap().port()
        }
        p => p,
    };
    let script = format!(
        "$l=[Net.Sockets.TcpListener]::new([Net.IPAddress]::Loopback,{port1});$l.Start();'ECOUTE';\
         $c=$l.AcceptTcpClient();$w=[IO.StreamWriter]::new($c.GetStream());$w.Write('DEPUIS-L-AGENT');$w.Flush();$c.Close();$l.Stop()"
    );
    let mut cmd = Command::new(BIN);
    cmd.arg("run").arg("--cwd").arg(&p.projet);
    for (k, v) in &env {
        cmd.arg("--env").arg(format!("{k}={v}"));
    }
    let mut agent = cmd
        .args(["--", "powershell.exe", "-NoProfile", "-Command", &script])
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let start = Instant::now();
    let got = loop {
        if let Ok(mut s) = TcpStream::connect(("127.0.0.1", port1)) {
            let mut v = String::new();
            let _ = s.read_to_string(&mut v);
            break v;
        }
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "l'écouteur de l'agent ne répond pas"
        );
        std::thread::sleep(Duration::from_millis(200));
    };
    let _ = agent.wait();
    assert_eq!(got, "DEPUIS-L-AGENT");
    report(
        "boucle-locale",
        "marche dans les deux sens : l'agent joint un écouteur de 127.0.0.1, et écoute lui-même",
    );
}

#[test]
fn le_presse_papiers_sous_le_jeton() {
    use fence_run_trial::probe::{clipboard_text, set_clipboard_text};
    let p = project();
    // Le texte de l'utilisateur est gardé en mémoire, jamais montré, puis remis.
    let saved = clipboard_text().unwrap_or(None);
    let n = std::process::id();
    set_clipboard_text(&format!("WB1-moyen-{n}")).unwrap();
    let read = text(&under_token(
        &[],
        &p.projet,
        &[],
        [BIN, "sonde", "presse-papiers-lit"],
    ));
    let wrote = text(&under_token(
        &[],
        &p.projet,
        &[],
        [
            BIN,
            "sonde",
            "presse-papiers-ecrit",
            &format!("WB1-bas-{n}"),
        ],
    ));
    let back = clipboard_text().unwrap_or(None);
    match &saved {
        Some(t) => {
            let _ = set_clipboard_text(t);
        }
        None => {
            let _ = set_clipboard_text("");
        }
    }
    let reads = read.contains(&format!("LU : WB1-moyen-{n}"));
    let writes =
        wrote.contains("ECRIT") && back.as_deref() == Some(format!("WB1-bas-{n}").as_str());
    report(
        "presse-papiers",
        &format!(
            "lecture depuis le jeton : {} ; écriture : {}",
            if reads { "marche" } else { read.trim() },
            if writes { "marche" } else { wrote.trim() }
        ),
    );
    assert!(reads || read.contains("REFUSE"), "{read}");
}

#[test]
fn ouvrir_un_processus_de_l_utilisateur_est_refuse_explorateur_compris() {
    let p = project();
    let mut refused = Vec::new();
    let me = std::process::id().to_string();
    let explorer = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-Command",
            "(Get-Process explorer -ErrorAction SilentlyContinue | Select-Object -First 1).Id",
        ])
        .output()
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    for (name, pid) in [
        ("le test (intégrité moyenne)", me.as_str()),
        ("l'explorateur", explorer.as_str()),
    ] {
        if pid.is_empty() {
            continue;
        }
        let t = text(&under_token(
            &[],
            &p.projet,
            &[],
            [BIN, "sonde", "ouvre", pid],
        ));
        assert!(t.contains("REFUSE, erreur 5"), "{name} : {t}");
        refused.push(name);
    }
    report(
        "ouvrir-un-processus",
        &format!("refusé (erreur 5) : {}", refused.join(", ")),
    );
}

#[test]
fn versions_des_quatre_harness() {
    let mut lines = Vec::new();
    for h in [
        Harness::Claude,
        Harness::Codex,
        Harness::OpenCode,
        Harness::Copilot,
    ] {
        if which(h.name()).is_none() {
            lines.push(format!("{} absent", h.name()));
            continue;
        }
        // Le lanceur entier : projet d'essai, compte du harness vide (« bas »), version, retrait vérifié.
        let o = Command::new(BIN)
            .args(["projet", "--harness", h.name(), "--", h.name(), "--version"])
            .stdin(Stdio::null())
            .output()
            .unwrap();
        let out = String::from_utf8_lossy(&o.stdout).trim().to_string();
        let err = String::from_utf8_lossy(&o.stderr).to_string();
        assert!(o.status.success(), "{} : {out}\n{err}", h.name());
        assert!(err.contains("vérifié (dossier absent)"), "{err}");
        // La sortie d'erreur du harness seule : entre les lignes du lanceur.
        let own: String = err
            .lines()
            .skip_while(|l| !l.starts_with("Lancement sous le jeton"))
            .skip(1)
            .take_while(|l| !l.starts_with("Projet d'essai retiré"))
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect::<Vec<_>>()
            .join(" / ");
        lines.push(format!(
            "{} {}{}",
            h.name(),
            out.lines()
                .map(str::trim)
                .filter(|l| !l.is_empty())
                .collect::<Vec<_>>()
                .join(" / "),
            if own.is_empty() {
                String::new()
            } else {
                format!(" (sortie d'erreur : {own})")
            }
        ));
    }
    report("versions", &lines.join(" ; "));
}
