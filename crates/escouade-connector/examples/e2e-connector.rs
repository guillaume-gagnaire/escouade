//! The connector of the end-to-end tests of the private network (RP-8, ESC-605, `docs/PRIVATE-NETWORK.md` § 4): the
//! service of `escouade-connector` itself (`commands::pair`, `run::run`), with two things a real one never has, so that
//! a fake private network on this machine stands for a company's without touching any real network:
//!
//! - **a resolver of the test** (`--hosts <file>`, JSON `{"gitlab.acme.internal": "127.0.0.1", …}`): the names of the
//!   fake network resolved to what the file says, any other name not found (no DNS is asked, ever);
//! - **the loopback allowed** (`Guards::loopback_for_tests`), since the fake hosts listen on 127.0.0.1. Every other check
//!   stays: a cloud's metadata (`169.254.169.254`), the link-local, an address out of the ceiling's ranges are refused.
//!
//! And, for the case of a connector too old, `--version X.Y.Z`: the version it says to the server.
//!
//! An example, never a binary of the crate: `cargo build -p escouade-connector --example e2e-connector`. The release
//! (`scripts/connector-release.sh`) builds the `escouade-connector` binary alone, which has none of this.
//!
//! `e2e-connector --config <connector.toml> --state <folder> --hosts <hosts.json> [--version X.Y.Z] (pair <address> <code> | run)`

use std::collections::BTreeMap;
use std::future::Future;
use std::io;
use std::net::IpAddr;
use std::path::PathBuf;
use std::pin::Pin;
use std::process::ExitCode;
use std::sync::Arc;

use escouade_connector::commands;
use escouade_connector::config;
use escouade_connector::guard::{Guards, Resolve};
use escouade_connector::journal::Journal;
use escouade_connector::keys::State;
use escouade_connector::run::{self, Options, Wss, RELOAD_EVERY};
use escouade_connector_proto::Version;

/// The names of the fake network and their addresses; nothing else resolves.
struct TestHosts(BTreeMap<String, IpAddr>);

impl Resolve for TestHosts {
    fn resolve<'a>(
        &'a self,
        host: &'a str,
        _port: u16,
    ) -> Pin<Box<dyn Future<Output = io::Result<Vec<IpAddr>>> + Send + 'a>> {
        Box::pin(async move {
            match self.0.get(&host.to_ascii_lowercase()) {
                Some(ip) => Ok(vec![*ip]),
                None => Err(io::Error::new(
                    io::ErrorKind::NotFound,
                    format!("{host}: unknown to the resolver of the test"),
                )),
            }
        })
    }
}

fn read_hosts(path: &PathBuf) -> Result<TestHosts, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let map: BTreeMap<String, String> =
        serde_json::from_str(&text).map_err(|e| format!("{}: {e}", path.display()))?;
    let mut out = BTreeMap::new();
    for (name, ip) in map {
        let ip: IpAddr = ip.parse().map_err(|e| format!("{name} = {ip}: {e}"))?;
        out.insert(name.to_ascii_lowercase(), ip);
    }
    Ok(TestHosts(out))
}

fn fail(message: impl std::fmt::Display) -> ExitCode {
    eprintln!("e2e-connector: {message}");
    ExitCode::FAILURE
}

fn main() -> ExitCode {
    let mut args = std::env::args().skip(1);
    let (mut config_path, mut state_dir, mut hosts) = (None, None, None);
    let mut version = escouade_connector::version();
    let mut rest = Vec::new();
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--config" => config_path = args.next().map(PathBuf::from),
            "--state" => state_dir = args.next().map(PathBuf::from),
            "--hosts" => hosts = args.next().map(PathBuf::from),
            "--version" => match args.next().as_deref().and_then(Version::parse) {
                Some(v) => version = v,
                None => return fail("--version wants X.Y.Z"),
            },
            _ => rest.push(arg),
        }
    }
    let (Some(config_path), Some(state_dir), Some(hosts)) = (config_path, state_dir, hosts) else {
        return fail("--config, --state and --hosts are needed");
    };
    let resolver = match read_hosts(&hosts) {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    let state = State::new(state_dir);
    let runtime = match tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
    {
        Ok(r) => r,
        Err(e) => return fail(e),
    };
    match rest
        .iter()
        .map(String::as_str)
        .collect::<Vec<_>>()
        .as_slice()
    {
        ["pair", address, code] => {
            let config = match config::load(&config_path) {
                Ok((c, _)) => c,
                Err(e) => return fail(e),
            };
            match runtime.block_on(commands::pair(
                address,
                code,
                Some(&config),
                &state,
                version,
                false,
                &Wss,
            )) {
                Ok(said) => {
                    println!("{said}");
                    ExitCode::SUCCESS
                }
                Err(e) => fail(e),
            }
        }
        ["run"] => {
            let (stop_tx, stop) = tokio::sync::watch::channel(false);
            runtime.spawn(async move {
                let _ = tokio::signal::ctrl_c().await;
                let _ = stop_tx.send(true);
            });
            let opts = Options {
                config_path,
                state,
                journal: Journal::stdout(),
                resolver: Arc::new(resolver),
                guards: Guards {
                    loopback_for_tests: true,
                },
                version,
                system_roots: false,
                reload_every: RELOAD_EVERY,
                auto: None,
            };
            match runtime.block_on(run::run(opts, Wss, stop)) {
                Ok(()) => ExitCode::SUCCESS,
                Err(e) => fail(e),
            }
        }
        _ => fail("pair <address> <code> | run"),
    }
}
