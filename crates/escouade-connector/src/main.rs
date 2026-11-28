//! `escouade-connector [--config <file>] [--state <folder>] <pair | unpair | run | check | update | apply-update | install | uninstall | version>`

use std::io::BufRead;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::Arc;

use escouade_connector::commands;
use escouade_connector::config;
use escouade_connector::fetch::{Https, Way};
use escouade_connector::guard::{Guards, SystemResolver, CONNECT_TIMEOUT};
use escouade_connector::journal::Journal;
use escouade_connector::keys::{default_state_dir, State};
use escouade_connector::run::{self, Options, Wss, RELOAD_EVERY};
use escouade_connector::update;
use zeroize::Zeroizing;

const USAGE: &str = "escouade-connector, the connector of a private network for escouade-server

Usage: escouade-connector [--config <file>] [--state <folder>] <command>

Commands:
  pair <address> <code>  pair with the server (the address and the code from Space settings › Private network;
                         « - » as the code reads it from the standard input)
  unpair                 forget the keys
  run                    the service: the channel to the server, the journal in JSON on the standard output
  check                  check that each host of the ceiling resolves and answers
  update [--to X.Y.Z] [--check]
                         put this program at the latest version (or X.Y.Z), its signature checked, the old one kept
                         as escouade-connector.old, the service started again; --check says it, changes nothing
  apply-update           put in place what the automatic update staged (systemd's ExecStartPre=+)
  install                (Windows) the service escouade-connector under LocalService, its journal in the event viewer
  uninstall [--purge]    (Windows) the service removed; --purge removes the key and connector.toml too
  version                this program's version

Options:
  --config <file>   connector.toml (ESCOUADE_CONNECTOR_CONFIG; by default /etc/escouade-connector/connector.toml,
                    %ProgramData%\\escouade-connector\\connector.toml under Windows)
  --state <folder>  where the keys are kept ($STATE_DIRECTORY; by default /var/lib/escouade-connector,
                    %ProgramData%\\escouade-connector under Windows)";

fn default_config() -> PathBuf {
    if let Some(p) = std::env::var_os("ESCOUADE_CONNECTOR_CONFIG").filter(|p| !p.is_empty()) {
        return PathBuf::from(p);
    }
    if cfg!(windows) {
        let base = std::env::var_os("ProgramData").unwrap_or_else(|| "C:\\ProgramData".into());
        PathBuf::from(base)
            .join("escouade-connector")
            .join("connector.toml")
    } else {
        PathBuf::from("/etc/escouade-connector/connector.toml")
    }
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("escouade-connector: {message}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let mut config_path = default_config();
    let mut state_dir = default_state_dir();
    let mut rest = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => match args.next() {
                Some(p) => config_path = PathBuf::from(p),
                None => return fail("--config wants a file"),
            },
            "--state" => match args.next() {
                Some(p) => state_dir = PathBuf::from(p),
                None => return fail("--state wants a folder"),
            },
            "-h" | "--help" | "help" => {
                println!("{USAGE}");
                return ExitCode::SUCCESS;
            }
            "-V" | "--version" => rest.push("version".to_string()),
            _ => rest.push(arg),
        }
    }
    let state = State::new(state_dir);
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let version = escouade_connector::version();
    match rest.first().map(String::as_str) {
        Some("version") if rest.len() == 1 => {
            println!("escouade-connector {version}");
            ExitCode::SUCCESS
        }
        Some("pair") if rest.len() == 3 => {
            let code = Zeroizing::new(if rest[2] == "-" {
                let mut line = String::new();
                if std::io::stdin().lock().read_line(&mut line).is_err() {
                    return fail("no code on the standard input");
                }
                line.trim().to_string()
            } else {
                rest[2].clone()
            });
            let config = if config_path.exists() {
                match config::load(&config_path) {
                    Ok((c, _)) => Some(c),
                    Err(e) => return fail(e),
                }
            } else {
                None
            };
            match runtime.block_on(commands::pair(
                &rest[1],
                &code,
                config.as_ref(),
                &state,
                version,
                true,
                &Wss,
            )) {
                Ok(said) => {
                    println!("{said}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        Some("unpair") if rest.len() == 1 => match commands::unpair(&state) {
            Ok(said) => {
                println!("{said}");
                ExitCode::SUCCESS
            }
            Err(e) => fail(e),
        },
        Some("check") if rest.len() == 1 => {
            let config = match config::load(&config_path) {
                Ok((c, _)) => c,
                Err(e) => return fail(e),
            };
            println!("connector.toml: {}", config_path.display());
            match state.load() {
                Ok(Some((p, _))) => println!("paired with {}", p.server),
                Ok(None) => println!("not paired (escouade-connector pair <address> <code>)"),
                Err(e) => println!("the pairing does not read: {e}"),
            }
            if config.ceiling.rules.is_empty() {
                println!("the ceiling is empty: nothing passes");
            }
            let lines = runtime.block_on(commands::check(
                &config,
                &SystemResolver,
                &Guards::default(),
                CONNECT_TIMEOUT,
            ));
            let failed = lines.iter().filter(|l| !l.ok).count();
            for line in &lines {
                println!(
                    "{} {}: {}",
                    if line.ok { "ok  " } else { "FAIL" },
                    line.rule,
                    line.text
                );
            }
            if failed == 0 {
                ExitCode::SUCCESS
            } else {
                eprintln!("escouade-connector: {failed} host(s) of the ceiling do not answer");
                ExitCode::FAILURE
            }
        }
        Some("update") => {
            let mut asked = update::Asked::default();
            let mut words = rest[1..].iter();
            while let Some(w) = words.next() {
                match w.as_str() {
                    "--check" => asked.check = true,
                    "--to" => match words.next() {
                        Some(v) => asked.to = Some(v.clone()),
                        None => return fail("--to wants a version (X.Y.Z)"),
                    },
                    other => {
                        return fail(format!("update: {other}? (update [--to X.Y.Z] [--check])"))
                    }
                }
            }
            runtime.block_on(update_command(&config_path, &asked))
        }
        Some("apply-update") if rest.len() == 1 => {
            // systemd's ExecStartPre=+ (root, out of the sandbox): never fails the start.
            if let Some(said) = apply_staged(&state) {
                eprintln!("escouade-connector: {said}");
            }
            ExitCode::SUCCESS
        }
        #[cfg(windows)]
        Some("install") if rest.len() == 1 => {
            let example = include_str!("../connector.example.toml");
            match escouade_connector::service::install(&config_path, &state.dir, example) {
                Ok(said) => {
                    println!("{said}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        #[cfg(windows)]
        Some("uninstall") if rest.len() <= 2 => {
            let purge = rest.get(1).map(String::as_str) == Some("--purge");
            if rest.len() == 2 && !purge {
                return fail("uninstall [--purge]");
            }
            match escouade_connector::service::uninstall(&config_path, &state.dir, purge) {
                Ok(said) => {
                    println!("{said}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        #[cfg(windows)]
        Some("service") if rest.len() == 1 => {
            drop(runtime);
            let body = move |stop: tokio::sync::watch::Receiver<bool>, journal: Journal| -> u32 {
                match tokio::runtime::Builder::new_multi_thread()
                    .enable_all()
                    .build()
                {
                    Ok(runtime) => {
                        serve(&runtime, config_path.clone(), state.clone(), journal, stop)
                    }
                    Err(_) => 1,
                }
            };
            match escouade_connector::service::dispatch(Box::new(body)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            }
        }
        Some("run") if rest.len() == 1 => {
            let (stop_tx, stop) = tokio::sync::watch::channel(false);
            // Ctrl+C, and under Unix SIGTERM (what systemd and a container send to stop).
            runtime.spawn(async move {
                #[cfg(unix)]
                {
                    use tokio::signal::unix::{signal, SignalKind};
                    match signal(SignalKind::terminate()) {
                        Ok(mut term) => {
                            tokio::select! {
                                _ = tokio::signal::ctrl_c() => {}
                                _ = term.recv() => {}
                            }
                        }
                        Err(_) => {
                            let _ = tokio::signal::ctrl_c().await;
                        }
                    }
                }
                #[cfg(not(unix))]
                {
                    let _ = tokio::signal::ctrl_c().await;
                }
                let _ = stop_tx.send(true);
            });
            match serve(&runtime, config_path, state, Journal::stdout(), stop) {
                0 => ExitCode::SUCCESS,
                code => ExitCode::from(code as u8),
            }
        }
        _ => {
            eprintln!("{USAGE}");
            ExitCode::from(2)
        }
    }
}

/// The releases as this program reads them.
fn release() -> Result<update::Release, update::UpdateError> {
    Ok(update::Release {
        fetch: Arc::new(Https),
        base: update::base(),
        key: update::key(),
        platform: update::Platform::this()?,
    })
}

/// The service until it is stopped, or stops for an update: its exit code (75 for an update, which systemd and the
/// failure actions of the Windows service start again on the new program).
fn serve(
    runtime: &tokio::runtime::Runtime,
    config_path: PathBuf,
    state: State,
    journal: Journal,
    stop: tokio::sync::watch::Receiver<bool>,
) -> u32 {
    let auto = match (update::in_image(), release()) {
        (false, Ok(release)) => Some(Arc::new(update::Auto::new(release, state.dir.clone()))),
        _ => None,
    };
    // A file staged before (the Windows service puts it in place itself; under systemd, apply-update did).
    if auto.is_some() {
        if let Some(said) = apply_staged(&state) {
            journal.write("update-applied", serde_json::json!({"message": said}));
            if said.starts_with("put in place") {
                return UPDATE_EXIT;
            }
        }
    }
    let opts = Options {
        config_path,
        state: state.clone(),
        journal: journal.clone(),
        resolver: Arc::new(SystemResolver),
        guards: Guards::default(),
        version: escouade_connector::version(),
        system_roots: true,
        reload_every: RELOAD_EVERY,
        auto: auto.clone(),
    };
    if let Err(e) = runtime.block_on(run::run(opts, Wss, stop)) {
        eprintln!("escouade-connector: {e}");
        return 1;
    }
    let Some(version) = auto.and_then(|a| a.restart_for()) else {
        return 0;
    };
    // Put in place now when this process may (a service of its own, a console); else by systemd's ExecStartPre=+.
    let said = apply_staged(&state)
        .unwrap_or_else(|| format!("{version} staged, put in place at the next start"));
    let supervised = cfg!(windows) || std::env::var_os("INVOCATION_ID").is_some();
    journal.write(
        "update-applied",
        serde_json::json!({
            "version": version,
            "message": if supervised { said } else { format!("{said}; start the service again (no supervisor seen)") },
        }),
    );
    UPDATE_EXIT
}

const UPDATE_EXIT: u32 = 75;

/// The staged file of the automatic update put in place of this program, its signature checked again: what was done,
/// or `None` when nothing was staged.
fn apply_staged(state: &State) -> Option<String> {
    let platform = update::Platform::this().ok()?;
    let program = std::env::current_exe().ok()?;
    match update::apply_staged(
        &state.dir,
        &update::key(),
        platform,
        env!("CARGO_PKG_VERSION"),
        &program,
    ) {
        update::Applied::Nothing => None,
        update::Applied::Installed { to, old } => Some(format!(
            "put in place: {to} (signature checked again), the old program kept as {}",
            old.display()
        )),
        update::Applied::Refused(why) => {
            Some(format!("the staged update is refused and removed: {why}"))
        }
        update::Applied::Kept(why) => Some(format!(
            "the staged update is kept for the next start: {why}"
        )),
    }
}

/// `escouade-connector update [--to X.Y.Z] [--check]`.
async fn update_command(config_path: &std::path::Path, asked: &update::Asked) -> ExitCode {
    let release = match release() {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    // Through the proxy and with the authorities of connector.toml, when it reads.
    let config = config::load(config_path).ok().map(|(c, _)| c);
    let way = Way {
        proxy: config.as_ref().and_then(|c| c.proxy.clone()),
        authorities: config.as_ref().and_then(|c| c.authorities.clone()),
        system_roots: true,
    };
    let program = match std::env::current_exe() {
        Ok(p) => p,
        Err(e) => return fail(e),
    };
    let current = env!("CARGO_PKG_VERSION");
    match update::update(&release, &way, current, asked, &program).await {
        Ok(update::Done::UpToDate(v)) => {
            println!("escouade-connector {v} is up to date");
            ExitCode::SUCCESS
        }
        Ok(update::Done::Available { current, target }) => {
            println!("escouade-connector {target} is available (this one: {current}); escouade-connector update --to {target}");
            ExitCode::SUCCESS
        }
        Ok(update::Done::Installed { from, to, old }) => {
            println!("Signature checked: {}", release.platform.file_name(&to));
            println!(
                "escouade-connector {from} → {to}: {} (the old one kept as {})",
                program.display(),
                old.display()
            );
            match restart_service() {
                Ok(Some(said)) => println!("{said}"),
                Ok(None) => println!(
                    "no service of escouade-connector runs here: start it again to run {to}"
                ),
                Err(e) => {
                    return fail(format!(
                        "{e} (the new program is in place: start the service again)"
                    ))
                }
            }
            ExitCode::SUCCESS
        }
        Err(e) => fail(e),
    }
}

/// The service started again on the new program, when it runs: systemd's, or Windows'.
fn restart_service() -> Result<Option<String>, String> {
    #[cfg(windows)]
    {
        escouade_connector::service::restart()
    }
    #[cfg(not(windows))]
    {
        let unit = "escouade-connector.service";
        if !std::path::Path::new("/run/systemd/system").exists() {
            return Ok(None);
        }
        let active = std::process::Command::new("systemctl")
            .args(["is-active", "--quiet", unit])
            .status()
            .is_ok_and(|s| s.success());
        if !active {
            return Ok(None);
        }
        let ok = std::process::Command::new("systemctl")
            .args(["restart", unit])
            .status()
            .map_err(|e| format!("systemctl restart {unit}: {e}"))?
            .success();
        if ok {
            Ok(Some(format!("{unit} started again by systemd")))
        } else {
            Err(format!("systemctl restart {unit} failed"))
        }
    }
}
