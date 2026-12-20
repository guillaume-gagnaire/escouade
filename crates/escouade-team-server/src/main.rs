//! `escouade-team-server serve` serves (the base made at its first start). Each option also reads an environment
//! variable (`--help`). There is no `init` any more (protocol 2, ESC-859): teams are made from Escouade, and the
//! server is taken from Escouade too (MT-2).

use std::net::SocketAddr;
use std::path::PathBuf;
use std::process::ExitCode;

use escouade_team_server::audit::{self, AuditConfig, IpMode};
use escouade_team_server::config::{ClaimConfig, Config, DatabaseConfig, FilesConfig, S3Config};
use escouade_team_server::db::{entry_digest, Kind, Page, Stream};
use escouade_team_server::Server;

macro_rules! storage_options {
    () => {
        "    --data <DIR>              ESCOUADE_TEAM_DATA            the folder of team.db and files/ [./data]
    --database <URL>          ESCOUADE_TEAM_DATABASE_URL    postgres://… instead of SQLite
    --files <DIR>             ESCOUADE_TEAM_FILES           the files' folder [<data>/files]
    --s3-endpoint <URL>       ESCOUADE_TEAM_S3_ENDPOINT     the files in S3 (MinIO, Garage, AWS), path-style
    --s3-bucket <NAME>        ESCOUADE_TEAM_S3_BUCKET
    --s3-region <NAME>        ESCOUADE_TEAM_S3_REGION       [us-east-1]
    --s3-prefix <TEXT>        ESCOUADE_TEAM_S3_PREFIX       []
                              ESCOUADE_TEAM_S3_ACCESS_KEY, ESCOUADE_TEAM_S3_SECRET_KEY (environment only)
    --max-file <BYTES>        ESCOUADE_TEAM_MAX_FILE        [26214400]
    --team-quota <BYTES>      ESCOUADE_TEAM_QUOTA           [2147483648]
"
    };
}

macro_rules! serve_options {
    () => {
        "    --listen <ADDR>           ESCOUADE_TEAM_LISTEN          [127.0.0.1:8443]; http on the loopback alone, https
                                                            elsewhere: by its own certificate, drawn at the first
                                                            start in <data>/tls (ECDSA P-256, 20 years), unless a
                                                            certificate is given or it is behind a proxy
                              ESCOUADE_TLS_NAMES            the names and addresses of its own certificate,
                                                            separated by commas [the machine's name and addresses]
    --owner <KEY>             ESCOUADE_OWNER                the owner's key (escouade-owner:ed25519:…, no secret):
                                                            it alone takes the new server from Escouade; changed,
                                                            then a restart, it takes it again (the owner's recovery).
                                                            Without it, the log shows a claim code at each start
                              ESCOUADE_CLAIM_KEY            32 bytes Escouade gives (environment only): the claim
                                                            proves the server's own certificate by it, then forgets it
                              ESCOUADE_SETUP_KEY            a UUID v4 of the user's (environment only, without
                                                            --owner): it takes the new server from Escouade, proved
                                                            and never sent; forgotten once the server is taken
    --tls-cert <PEM>          ESCOUADE_TEAM_TLS_CERT        a certificate given, in place of its own
    --tls-key <PEM>           ESCOUADE_TEAM_TLS_KEY
    --behind-proxy            ESCOUADE_TEAM_BEHIND_PROXY=1  http on the deployment's network, for a TLS proxy alone
    --trust-proxy             ESCOUADE_TEAM_TRUST_PROXY=1   behind a proxy too: the client is the last hop of
                                                            X-Forwarded-For
    --accounts-per-hour <N>   ESCOUADE_TEAM_ACCOUNTS_PER_HOUR  accounts made with a team code from one address (an
                                                            office counts as one), 1 to 10000 [5]
    --requests-per-hour <N>   ESCOUADE_TEAM_REQUESTS_PER_HOUR  requests to enter from one address [10]
    --teams-per-day <N>       ESCOUADE_TEAM_TEAMS_PER_DAY   teams made by one account [3]
    --memory-budget <BYTES>   ESCOUADE_TEAM_MEMORY_BUDGET   what it holds in memory for the clients, a share for each
                                                            team: half of the memory it is given [268435456]
    --metrics-listen <ADDR>   ESCOUADE_TEAM_METRICS_LISTEN  Prometheus on /metrics, on its own address [off]
    --audit-file <PATH>       ESCOUADE_TEAM_AUDIT_FILE      the server's audit in JSON lines, <dir>/<name>.jsonl,
                                                            turned by size (100 MiB) and by day [off]
    --audit-stdout            ESCOUADE_TEAM_AUDIT_STDOUT=1  the audit in JSON lines on the standard output (the log
                                                            then goes to the standard error) [off]
    --audit-syslog <URL>      ESCOUADE_TEAM_AUDIT_SYSLOG    the audit to syslog, tls://host:port (RFC 5425) or
                                                            tcp://host:port, never UDP [off]
    --audit-syslog-ca <PEM>   ESCOUADE_TEAM_AUDIT_SYSLOG_CA the certificates syslog's TLS trusts [the system's]
    --audit-cef               ESCOUADE_TEAM_AUDIT_CEF=1     the audit in CEF in syslog's message, not its JSON
    --audit-ip <MODE>         ESCOUADE_TEAM_AUDIT_IP        full, truncated (/24, /48) or off [full]
                              The audit is signed by the server's key (escouade-team-server audit-key) and waits on
                              the disk (<data>/audit, 7 days or 1 GiB) while an output does not answer.
"
    };
}

macro_rules! tail_options {
    () => {
        "    RUST_LOG                  the log's level [info]
    -h, --help                print this help and exit: nothing is created, nothing listens
    -V, --version             print the version and exit
"
    };
}

const HELP: &str = concat!(
    "\
escouade-team-server: Escouade's team server. It keeps only encrypted bytes and runs nothing.

USAGE:
    escouade-team-server serve [OPTIONS]   serve (the base is made at the first start)
    escouade-team-server recovery-token --team <ID> [OPTIONS]
                                           print a one-use token for the holder of a team's recovery key, the
                                           day every administrator lost their devices: it enrols one device as
                                           an administrator of the server (the 24 words give the keys, not it)
    escouade-team-server drop-entry --team <ID> (--stream <NAME> | --project <ID>) --seq <N> [--yes]
                                           remove one entry that blocks a team or a project (a commit the
                                           devices cannot read past), after a confirmation; the base keeps the
                                           line of the audit (who, when, what, its digest), never its bytes
    escouade-team-server apply-update [--data <DIR>]
                                           before the service starts (systemd's ExecStartPre=+): put in place the
                                           update staged from Escouade, its signature checked again
    escouade-team-server audit-key [OPTIONS]
                                           print the public half of the server's audit key, for the roster and
                                           escouade-audit verify (drawn at the first serve, kept in --data)
    escouade-team-server help [COMMAND]    this help, or a command's

`escouade-team-server <COMMAND> --help` lists the options of one command.

OPTIONS (and their environment variables):
",
    storage_options!(),
    serve_options!(),
    "    --team <ID>               ESCOUADE_TEAM_ID              recovery-token, drop-entry: the team's id\n",
    tail_options!(),
);

const HELP_SERVE: &str = concat!(
    "\
escouade-team-server serve: serve the team server until it is stopped (Ctrl-C or SIGTERM).

USAGE:
    escouade-team-server serve [OPTIONS]

OPTIONS (and their environment variables):
",
    storage_options!(),
    serve_options!(),
    tail_options!(),
);

const HELP_RECOVERY: &str = concat!(
    "\
escouade-team-server recovery-token: print a one-use token (7 days at most) for the holder of a team's
recovery key, the day every administrator lost their devices: it enrols one device as an administrator of
the server (the 24 words give the keys, not it).

USAGE:
    escouade-team-server recovery-token --team <ID> [OPTIONS]

OPTIONS (and their environment variables):
    --team <ID>               ESCOUADE_TEAM_ID              the team's id (32 hexadecimal digits) [required]
",
    storage_options!(),
    tail_options!(),
);

const HELP_DROP: &str = concat!(
    "\
escouade-team-server drop-entry: remove one entry of a team's stream or of a project's, the day an entry blocks it
(a commit no device can read past: the team, or the project, no longer moves on). It shows the entry, asks for a
confirmation (or --yes), removes it and keeps in the base the line of the audit: who (--by), when, which stream,
which number, its kind and epoch, its digest (SHA-256), never its bytes. The stream keeps its numbering: the devices
see the hole, tell their administrators, and read on. A commit must be the last of its stream (remove the later
ones first): its epoch is then free again for a commit the devices can read. It neither reads an entry nor brings
one back: the server holds only encrypted bytes. Never remove a commit the devices already read.

USAGE:
    escouade-team-server drop-entry --team <ID> --stream team --seq <N> [OPTIONS]
    escouade-team-server drop-entry --team <ID> --project <ID> --seq <N> [OPTIONS]
    escouade-team-server drop-entry --team <ID> --list [OPTIONS]

OPTIONS (and their environment variables):
    --team <ID>               ESCOUADE_TEAM_ID              the team's id (32 hexadecimal digits) [required]
    --stream <NAME>                                         team (the team's stream), or one of the team's own
                                                            streams (escouade/project, escouade/setting, ...)
    --project <ID>                                          a project's stream (32 hexadecimal digits)
    --seq <N>                                               the number of the entry to remove [required]
    --by <NAME>               ESCOUADE_TEAM_OPERATOR        who removes it, for the audit [the account's name]
    --yes                                                   remove it without asking
    --list                                                  print the base's audit of what was removed from the
                                                            team, and remove nothing
",
    storage_options!(),
    tail_options!(),
);

const HELP_AUDIT_KEY: &str = concat!(
    "\
escouade-team-server audit-key: print the public half of the server's audit key (Ed25519), its emitter's id in the
audit, and the file of keys that escouade-audit verify --keys reads. The key is drawn at the first serve, kept in the data
folder (audit-key, never to share), and signs the audit alone. An
administrator writes its public half in the team's roster (« la clé d'audit du serveur »). It draws one when there is
none.

USAGE:
    escouade-team-server audit-key [OPTIONS]

OPTIONS (and their environment variables):
    --data <DIR>              ESCOUADE_TEAM_DATA            the folder of the key [./data]
",
    tail_options!(),
);

const HELP_APPLY_UPDATE: &str = concat!(
    "\
escouade-team-server apply-update: put in place the update staged from « Gérer le serveur » (<data>/update), its
signature checked again by the key of Escouade's updater. systemd's unit runs it before each start, with the rights of
root (ExecStartPre=+), since the service itself may not write its program. Nothing staged: nothing done.

USAGE:
    escouade-team-server apply-update [OPTIONS]

OPTIONS (and their environment variables):
    --data <DIR>              ESCOUADE_TEAM_DATA            the server's data folder [./data]
",
    tail_options!(),
);

struct Args {
    command: String,
    flags: Vec<(String, Option<String>)>,
}

/// What the command line asks for.
enum Action {
    /// Print this text on stdout and exit 0, having done nothing else.
    Print(String),
    Run(Args),
}

/// The options that take a value, for every command that opens the base.
const STORAGE: &[&str] = &[
    "--data",
    "--database",
    "--files",
    "--s3-endpoint",
    "--s3-bucket",
    "--s3-region",
    "--s3-prefix",
    "--max-file",
    "--team-quota",
];
const SERVE: &[&str] = &[
    "--listen",
    "--tls-cert",
    "--tls-key",
    "--metrics-listen",
    "--audit-file",
    "--audit-syslog",
    "--audit-syslog-ca",
    "--audit-ip",
    "--owner",
    "--accounts-per-hour",
    "--requests-per-hour",
    "--teams-per-day",
    "--memory-budget",
];

/// The hidden command of a binary built for the tests (feature `test-support`): a team and the token of its first
/// administrator, as `init` gave before protocol 2. Never in the binary published.
#[cfg(feature = "test-support")]
const HELP_TEST_TEAM: &str = "\
escouade-team-server test-team: for the tests alone, make a team and print the token of its first administrator.

Usage:
    escouade-team-server test-team [--data <DIR>] [--database <URL>]
";

/// The other one: the policy opened to every account (`Creators::Anyone`), before the server starts. A device's app that
/// is not the owner's creates its team then (`POST /v2/teams`), as on an open server.
#[cfg(feature = "test-support")]
const HELP_TEST_OPEN: &str = "\
escouade-team-server test-open: for the tests alone, let every account create a team.

Usage:
    escouade-team-server test-open [--data <DIR>] [--database <URL>]
";

fn command_help(command: &str) -> Option<&'static str> {
    match command {
        "serve" => Some(HELP_SERVE),
        "recovery-token" => Some(HELP_RECOVERY),
        "drop-entry" => Some(HELP_DROP),
        "audit-key" => Some(HELP_AUDIT_KEY),
        "apply-update" => Some(HELP_APPLY_UPDATE),
        #[cfg(feature = "test-support")]
        "test-team" => Some(HELP_TEST_TEAM),
        #[cfg(feature = "test-support")]
        "test-open" => Some(HELP_TEST_OPEN),
        _ => None,
    }
}

/// The options a command takes: (with a value, switches).
fn command_options(command: &str) -> (Vec<&'static str>, &'static [&'static str]) {
    let mut valued = STORAGE.to_vec();
    let mut switches: &[&str] = &[];
    match command {
        "serve" => {
            valued.extend(SERVE);
            switches = &[
                "--trust-proxy",
                "--behind-proxy",
                "--audit-stdout",
                "--audit-cef",
            ];
        }
        "audit-key" | "apply-update" => valued = vec!["--data"],
        "recovery-token" => valued.push("--team"),
        "drop-entry" => {
            valued.extend(["--team", "--stream", "--project", "--seq", "--by"]);
            switches = &["--yes", "--list"];
        }
        _ => {}
    }
    (valued, switches)
}

fn version_line() -> String {
    format!("escouade-team-server {}\n", env!("CARGO_PKG_VERSION"))
}

/// A command it does not have; `init`, gone with protocol 1, says where it went.
fn unknown_command(command: &str, help: bool) -> String {
    if command == "init" {
        return "init is gone (team protocol 2): serve makes the base, and the teams are made from Escouade".into();
    }
    let list = if help {
        "serve, recovery-token, drop-entry, audit-key, apply-update, help"
    } else {
        "serve, recovery-token, drop-entry, audit-key, apply-update"
    };
    format!("unknown command: {command} ({list})")
}

fn parse_from(argv: Vec<String>) -> Result<Action, String> {
    let mut it = argv.into_iter();
    let command = it.next().unwrap_or_else(|| "--help".into());
    match command.as_str() {
        "--help" | "-h" => return Ok(Action::Print(HELP.into())),
        "--version" | "-V" => return Ok(Action::Print(version_line())),
        "help" => {
            return match it.next() {
                None => Ok(Action::Print(HELP.into())),
                Some(c) => match command_help(&c) {
                    Some(h) if it.next().is_none() => Ok(Action::Print(h.into())),
                    Some(_) => Err("help takes one command at most".into()),
                    None => Err(unknown_command(&c, false)),
                },
            }
        }
        _ => {}
    }
    let Some(help) = command_help(&command) else {
        return Err(unknown_command(&command, true));
    };
    let rest: Vec<String> = it.collect();
    // Help and version win over everything, so asking for them never runs the command.
    if rest.iter().any(|a| a == "--help" || a == "-h") {
        return Ok(Action::Print(help.into()));
    }
    if rest.iter().any(|a| a == "--version" || a == "-V") {
        return Ok(Action::Print(version_line()));
    }
    let (valued, switches) = command_options(&command);
    let mut flags = Vec::new();
    let mut it = rest.into_iter();
    while let Some(a) = it.next() {
        if !a.starts_with('-') {
            return Err(format!("unexpected argument for {command}: {a}"));
        }
        let (name, inline) = match a.split_once('=') {
            Some((k, v)) => (k.to_string(), Some(v.to_string())),
            None => (a.clone(), None),
        };
        if switches.contains(&name.as_str()) {
            if inline.is_some() {
                return Err(format!("{name} takes no value"));
            }
            flags.push((name, None));
        } else if valued.contains(&name.as_str()) {
            let v = match inline {
                Some(v) => v,
                None => it.next().ok_or_else(|| format!("{name} needs a value"))?,
            };
            flags.push((name, Some(v)));
        } else {
            return Err(format!("unknown option for {command}: {name}"));
        }
    }
    Ok(Action::Run(Args { command, flags }))
}

fn parse() -> Result<Action, String> {
    parse_from(std::env::args().skip(1).collect())
}

impl Args {
    fn get(&self, flag: &str, env: &str) -> Option<String> {
        self.flags
            .iter()
            .rev()
            .find(|(k, _)| k == flag)
            .and_then(|(_, v)| v.clone())
            .or_else(|| {
                // An option without its variable (`""`) reads none.
                (!env.is_empty())
                    .then(|| std::env::var(env).ok())
                    .flatten()
                    .filter(|v| !v.is_empty())
            })
    }

    fn has(&self, flag: &str, env: &str) -> bool {
        self.flags.iter().any(|(k, _)| k == flag)
            || !env.is_empty()
                && std::env::var(env).is_ok_and(|v| v == "1" || v.eq_ignore_ascii_case("true"))
    }

    fn number(&self, flag: &str, env: &str) -> Result<Option<u64>, String> {
        self.get(flag, env)
            .map(|v| {
                v.parse::<u64>()
                    .map_err(|_| format!("{flag}: not a number"))
            })
            .transpose()
    }

    fn config(&self) -> Result<Config, String> {
        let data = PathBuf::from(
            self.get("--data", "ESCOUADE_TEAM_DATA")
                .unwrap_or_else(|| "data".into()),
        );
        let mut config = Config::in_folder(&data);
        if let Some(url) = self.get("--database", "ESCOUADE_TEAM_DATABASE_URL") {
            if !url.starts_with("postgres://") && !url.starts_with("postgresql://") {
                return Err(
                    "--database takes a postgres:// address (SQLite is the default, in --data)"
                        .into(),
                );
            }
            config.database = DatabaseConfig::Postgres { url, schema: None };
        }
        if let Some(dir) = self.get("--files", "ESCOUADE_TEAM_FILES") {
            config.files = FilesConfig::Disk(dir.into());
        }
        if let Some(endpoint) = self.get("--s3-endpoint", "ESCOUADE_TEAM_S3_ENDPOINT") {
            let need =
                |name: &str| std::env::var(name).map_err(|_| format!("{name} is needed with S3"));
            config.files = FilesConfig::S3(S3Config {
                endpoint,
                bucket: self
                    .get("--s3-bucket", "ESCOUADE_TEAM_S3_BUCKET")
                    .ok_or("--s3-bucket is needed with S3")?,
                region: self
                    .get("--s3-region", "ESCOUADE_TEAM_S3_REGION")
                    .unwrap_or_else(|| "us-east-1".into()),
                prefix: self
                    .get("--s3-prefix", "ESCOUADE_TEAM_S3_PREFIX")
                    .unwrap_or_default(),
                access_key: need("ESCOUADE_TEAM_S3_ACCESS_KEY")?,
                secret_key: need("ESCOUADE_TEAM_S3_SECRET_KEY")?,
            });
        }
        // The end-to-end tests run two apps on one address and read their teams 19 times as often as the app
        // (`ESCOUADE_TEAMS_EVERY_MS`): their server's rate by address, scaled as their cadence, in a build of
        // development alone (ESC-650; as SEC-13 does for the app's cadence). Never in a published server.
        if let Some(rate) = std::env::var("ESCOUADE_TEAM_TEST_ADDRESS_RATE")
            .ok()
            .filter(|_| cfg!(debug_assertions))
        {
            let (per_second, burst) = rate
                .split_once('/')
                .and_then(|(p, b)| Some((p.trim().parse().ok()?, b.trim().parse().ok()?)))
                .ok_or("ESCOUADE_TEAM_TEST_ADDRESS_RATE: <per second>/<burst>")?;
            config.rates.per_address = escouade_team_server::config::Rate { per_second, burst };
        }
        // The end-to-end tests of the team's Overseer (OE-3): a claim that runs out in seconds, not ten minutes, so that a
        // ticket is « interrompu » within the test. In a build of development alone; never in a published server.
        if let Some(secs) = std::env::var("ESCOUADE_TEAM_TEST_CLAIM_LEASE_S")
            .ok()
            .filter(|_| cfg!(debug_assertions))
        {
            let secs: u64 = secs
                .trim()
                .parse()
                .map_err(|_| "ESCOUADE_TEAM_TEST_CLAIM_LEASE_S: <seconds>")?;
            config.limits.claim_lease = std::time::Duration::from_secs(secs.max(1));
        }
        // The end-to-end test of the Overseers side by side (OE-6): the lease of the team runs out in seconds, so that a
        // waiting machine takes it from a machine cut within the test. In a build of development alone.
        if let Some(secs) = std::env::var("ESCOUADE_TEAM_TEST_TEAM_LEASE_S")
            .ok()
            .filter(|_| cfg!(debug_assertions))
        {
            let secs: u64 = secs
                .trim()
                .parse()
                .map_err(|_| "ESCOUADE_TEAM_TEST_TEAM_LEASE_S: <seconds>")?;
            config.limits.team_lease = std::time::Duration::from_secs(secs.max(1));
        }
        if let Some(n) = self.number("--max-file", "ESCOUADE_TEAM_MAX_FILE")? {
            config.limits.max_file = n as usize;
        }
        if let Some(n) = self.number("--team-quota", "ESCOUADE_TEAM_QUOTA")? {
            config.limits.team_quota = n;
        }
        if let Some(n) = self.number("--memory-budget", "ESCOUADE_TEAM_MEMORY_BUDGET")? {
            config.limits.memory_budget = n as usize;
        }
        config.trust_proxy = self.has("--trust-proxy", "ESCOUADE_TEAM_TRUST_PROXY");
        // Several people behind one address, the morning a team arrives (MT-9): the host widens these bounds.
        let rates = &mut config.rates;
        for (flag, env, bound) in [
            (
                "--accounts-per-hour",
                "ESCOUADE_TEAM_ACCOUNTS_PER_HOUR",
                &mut rates.accounts,
            ),
            (
                "--requests-per-hour",
                "ESCOUADE_TEAM_REQUESTS_PER_HOUR",
                &mut rates.requests,
            ),
            (
                "--teams-per-day",
                "ESCOUADE_TEAM_TEAMS_PER_DAY",
                &mut rates.teams,
            ),
        ] {
            if let Some(n) = self.number(flag, env)? {
                if !(1..=10_000).contains(&n) {
                    return Err(format!("{flag}: 1 to 10000"));
                }
                bound.count = n as u32;
            }
        }
        Ok(config)
    }

    /// The data folder (`--data`).
    fn data(&self) -> PathBuf {
        PathBuf::from(
            self.get("--data", "ESCOUADE_TEAM_DATA")
                .unwrap_or_else(|| "data".into()),
        )
    }

    /// Whether the audit goes to the standard output (`serve` then logs to the standard error).
    fn audit_stdout(&self) -> bool {
        self.command == "serve" && self.has("--audit-stdout", "ESCOUADE_TEAM_AUDIT_STDOUT")
    }

    /// How a new server is taken (MT-2): `--owner` / `ESCOUADE_OWNER`, refused when it is no owner's key;
    /// `ESCOUADE_CLAIM_KEY` (the environment alone: a secret), said in the log and left aside when it is no key;
    /// `ESCOUADE_SETUP_KEY` (ESC-977, the environment alone), left aside when it is no UUID v4 or `ESCOUADE_OWNER` is
    /// set, said in the log without its value.
    fn claim(&self) -> Result<ClaimConfig, String> {
        let owner = match self.get("--owner", escouade_cert::claim::OWNER_VAR) {
            Some(text) => Some(escouade_cert::claim::OwnerKey::parse(&text).ok_or(
                "--owner (ESCOUADE_OWNER) takes an owner's key, escouade-owner:ed25519:…, as Escouade gives it",
            )?),
            None => None,
        };
        let claim_key = std::env::var(escouade_cert::claim::CLAIM_KEY_VAR)
            .ok()
            .filter(|v| !v.trim().is_empty())
            .and_then(|v| {
                let key = escouade_cert::proof::read_claim_key(&v);
                if key.is_none() {
                    eprintln!(
                        "ESCOUADE_CLAIM_KEY is no key of 32 bytes (64 hexadecimal digits, or base64): left aside"
                    );
                }
                key
            });
        let setup = match escouade_cert::setup::read(
            std::env::var(escouade_cert::setup::VAR).ok().as_deref(),
            owner.is_some(),
        ) {
            None => None,
            Some(Ok(key)) => Some(key),
            Some(Err(ignored)) => {
                eprintln!("{}", ignored.line());
                None
            }
        };
        Ok(ClaimConfig {
            owner,
            claim_key,
            setup,
        })
    }

    /// The server's audit (`serve`), off without an output.
    fn audit(&self) -> Result<AuditConfig, String> {
        let config = AuditConfig {
            file: self
                .get("--audit-file", "ESCOUADE_TEAM_AUDIT_FILE")
                .map(PathBuf::from),
            stdout: self.audit_stdout(),
            syslog: self.get("--audit-syslog", "ESCOUADE_TEAM_AUDIT_SYSLOG"),
            syslog_ca: self
                .get("--audit-syslog-ca", "ESCOUADE_TEAM_AUDIT_SYSLOG_CA")
                .map(PathBuf::from),
            cef: self.has("--audit-cef", "ESCOUADE_TEAM_AUDIT_CEF"),
            ip: match self.get("--audit-ip", "ESCOUADE_TEAM_AUDIT_IP") {
                Some(mode) => IpMode::parse(&mode)?,
                None => IpMode::Full,
            },
            limits: None,
        };
        if let Some(url) = &config.syslog {
            escouade_audit::syslog::Target::parse(url)
                .map_err(|e| format!("--audit-syslog: {e}"))?;
        }
        if config.syslog.is_none() && (config.cef || config.syslog_ca.is_some()) {
            return Err("--audit-cef and --audit-syslog-ca go with --audit-syslog".into());
        }
        if !config.is_on() && config.ip != IpMode::Full {
            return Err("--audit-ip goes with an output of the audit (--audit-file, --audit-stdout, --audit-syslog)".into());
        }
        Ok(config)
    }
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let term = async {
        if let Ok(mut s) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate())
        {
            s.recv().await;
        }
    };
    #[cfg(not(unix))]
    let term = std::future::pending::<()>();
    tokio::select! { _ = ctrl_c => {}, _ = term => {} }
}

async fn run(args: Args) -> Result<(), String> {
    match args.command.as_str() {
        #[cfg(feature = "test-support")]
        "test-team" => {
            let server = Server::open(args.config()?)
                .await
                .map_err(|e| e.to_string())?;
            let token = server.new_team_token().await.map_err(|e| e.to_string())?;
            println!("A new team, for the tests: the token of its first administrator (one use):");
            println!();
            println!("    {token}");
            println!();
            Ok(())
        }
        #[cfg(feature = "test-support")]
        "test-open" => {
            let server = Server::open(args.config()?)
                .await
                .map_err(|e| e.to_string())?;
            let mut policy = server.app().server.policy();
            policy.creators = escouade_team_server::db::Creators::Anyone;
            server
                .app()
                .store
                .set_policy(&policy)
                .await
                .map_err(|e| e.to_string())
        }
        "recovery-token" => {
            let team = args
                .get("--team", "ESCOUADE_TEAM_ID")
                .and_then(|t| escouade_team_server::util::id_from_hex(t.trim()))
                .ok_or(
                    "--team takes the team's id (32 hexadecimal digits, as Escouade shows it)",
                )?;
            let server = Server::open(args.config()?)
                .await
                .map_err(|e| e.to_string())?;
            let token = server
                .new_recovery_token(team)
                .await
                .map_err(|e| e.to_string())?;
            println!(
                "The token for the holder of the team's recovery key (one use, 7 days at most):"
            );
            println!();
            println!("    {token}");
            println!();
            println!("Escouade asks for it with the server's address and the 24 words, in « Récupérer une équipe ».");
            Ok(())
        }
        "drop-entry" => drop_entry(&args).await,
        "audit-key" => {
            let (key, drawn) =
                audit::ensure_key(&args.data()).map_err(|e| format!("the audit key: {e}"))?;
            if drawn {
                eprintln!("No audit key was kept: one is drawn now.");
            }
            println!("emitter:    {}", audit::emitter_id(&key));
            println!("public key: {}", audit::public_key(&key));
            println!();
            println!("The keys' file of escouade-audit verify --keys:");
            println!("{}", audit::keys_json(&key));
            Ok(())
        }
        // An update refused never keeps the service from starting on the program it has: said, and gone.
        "apply-update" => {
            match escouade_team_server::update::apply_staged_here(&args.data()) {
                Ok(Some(version)) => {
                    println!("The update to {version} is in place, its signature checked.")
                }
                Ok(None) => {}
                Err(e) => eprintln!("escouade-team-server: the staged update is left aside: {e}"),
            }
            Ok(())
        }
        "serve" => {
            let listen: SocketAddr = args
                .get("--listen", "ESCOUADE_TEAM_LISTEN")
                .unwrap_or_else(|| "127.0.0.1:8443".into())
                .parse()
                .map_err(|_| "--listen takes an address and a port (0.0.0.0:8443)")?;
            let mut config = args.config()?;
            config.audit = args.audit()?;
            config.claim = args.claim()?;
            let behind_proxy = args.has("--behind-proxy", "ESCOUADE_TEAM_BEHIND_PROXY")
                || args.has("--trust-proxy", "ESCOUADE_TEAM_TRUST_PROXY");
            config.deployment = escouade_team_server::config::Deployment {
                listen: Some(listen.to_string()),
                behind_proxy,
            };
            config.update = escouade_team_server::update::UpdateConfig::from_env();
            let cert = args.get("--tls-cert", "ESCOUADE_TEAM_TLS_CERT");
            let key = args.get("--tls-key", "ESCOUADE_TEAM_TLS_KEY");
            // The end-to-end tests (`test-support`): its own certificate on the loopback too, as on a host, without
            // listening elsewhere (`ESCOUADE_TEAM_TEST_OWN_TLS=1`).
            let own_on_loopback = cfg!(debug_assertions)
                && cfg!(feature = "test-support")
                && std::env::var("ESCOUADE_TEAM_TEST_OWN_TLS").is_ok_and(|v| v == "1");
            let serving = escouade_team_server::tls::serving(
                cert.as_deref().map(std::path::Path::new),
                key.as_deref().map(std::path::Path::new),
                behind_proxy,
                listen.ip().is_loopback() && !own_on_loopback,
                &config.data,
                &escouade_cert::own::names_from_env(),
            )?;
            // The server draws its audit key at its first start.
            let (key, drawn) =
                audit::ensure_key(&config.data).map_err(|e| format!("the audit key: {e}"))?;
            if drawn {
                tracing::info!(
                    emitter = %audit::emitter_id(&key),
                    "the server's audit key is drawn: escouade-team-server audit-key prints it"
                );
            }
            let server = Server::open(config).await.map_err(|e| e.to_string())?;
            server.set_tls(serving.mode, serving.own.clone());
            // The line pasted whole from the log while the server waits for its owner (MT-2): its claim code with the short
            // fingerprint of its certificate, or the key it waits for. At each start, until it is taken.
            if let Some(line) = server.setup_line() {
                tracing::warn!("{line}");
            }
            if let Some(line) = server.claim_line() {
                tracing::warn!("{line}");
            }
            server.spawn_sweeper();
            if let Some(addr) = args.get("--metrics-listen", "ESCOUADE_TEAM_METRICS_LISTEN") {
                let addr: SocketAddr = addr
                    .parse()
                    .map_err(|_| "--metrics-listen takes an address and a port")?;
                let listener = tokio::net::TcpListener::bind(addr)
                    .await
                    .map_err(|e| format!("{addr}: {e}"))?;
                let router = server.metrics_router();
                tokio::spawn(async move {
                    let _ = axum::serve(listener, router).await;
                });
                tracing::info!(%addr, "metrics");
            }
            let listener = tokio::net::TcpListener::bind(listen)
                .await
                .map_err(|e| format!("{listen}: {e}"))?;
            tracing::info!(addr = %listen, tls = serving.label(), "serving");
            let stop = async {
                tokio::select! {
                    _ = shutdown_signal() => {}
                    // Updated from Escouade (MT-10): stopped, to serve on its new program.
                    _ = server.app().update.stopped() => {}
                }
            };
            let served = server
                .serve(listener, serving.tls, stop)
                .await
                .map_err(|e| e.to_string());
            // What waits goes before the end (the buffer keeps what an output did not take).
            server.app().audit.stop();
            served?;
            if server.app().update.runs_again() {
                return run_again(server.app().update.program());
            }
            Ok(())
        }
        other => Err(format!("unknown command: {other}")),
    }
}

/// The program put in place by an update, run in place of this one with the same arguments: the same process on Linux
/// (its supervisor sees nothing), another elsewhere.
fn run_again(program: &std::path::Path) -> Result<(), String> {
    let mut next = std::process::Command::new(program);
    next.args(std::env::args_os().skip(1));
    #[cfg(unix)]
    {
        use std::os::unix::process::CommandExt as _;
        Err(format!("{}: {}", program.display(), next.exec()))
    }
    #[cfg(not(unix))]
    next.spawn()
        .map(|_| ())
        .map_err(|e| format!("{}: {e}", program.display()))
}

/// The stream `drop-entry` names: the team's, one of the team's own (by its name), or a project's (by its id).
fn dropped_stream(args: &Args) -> Result<(Stream, String), String> {
    let names = || {
        escouade_team_server::api::TEAM_STREAMS
            .iter()
            .map(|id| String::from_utf8_lossy(id).into_owned())
            .collect::<Vec<_>>()
            .join(", ")
    };
    match (args.get("--stream", ""), args.get("--project", "")) {
        (Some(_), Some(_)) => {
            Err("--stream and --project name one stream: give one of them only".into())
        }
        (None, None) => Err(
            "drop-entry needs the stream: --stream team, --stream <name> or --project <ID>".into(),
        ),
        (None, Some(p)) => {
            let id = escouade_team_server::util::id_from_hex(p.trim())
                .ok_or("--project takes the project's id (32 hexadecimal digits)")?;
            Ok((Stream::Project(id), format!("project {}", hex::encode(id))))
        }
        (Some(s), None) if s == "team" => Ok((Stream::Team, "team".into())),
        (Some(s), None) => {
            let own = escouade_team_server::api::TEAM_STREAMS
                .iter()
                .find(|id| id.as_slice() == s.as_bytes())
                .ok_or_else(|| {
                    format!(
                        "--stream takes team or one of the team's own streams ({})",
                        names()
                    )
                })?;
            Ok((Stream::Project(*own), s))
        }
    }
}

/// Who removes an entry, for the audit: `--by`, else the account's name.
fn operator(args: &Args) -> String {
    args.get("--by", "ESCOUADE_TEAM_OPERATOR")
        .or_else(|| std::env::var("USER").ok())
        .or_else(|| std::env::var("USERNAME").ok())
        .map(|n| {
            n.trim()
                .chars()
                .filter(|c| !c.is_control())
                .take(80)
                .collect::<String>()
        })
        .filter(|n| !n.is_empty())
        .unwrap_or_else(|| "unknown".into())
}

/// `drop-entry`: shows the entry, asks, removes it with its line of audit.
async fn drop_entry(args: &Args) -> Result<(), String> {
    let team = args
        .get("--team", "ESCOUADE_TEAM_ID")
        .and_then(|t| escouade_team_server::util::id_from_hex(t.trim()))
        .ok_or(
            "--team takes the team's id (32 hexadecimal digits, as Escouade shows it): drop-entry never guesses it",
        )?;
    if args.has("--list", "") {
        return list_dropped(args, team).await;
    }
    let (stream, label) = dropped_stream(args)?;
    let seq = args
        .number("--seq", "")?
        .filter(|n| *n > 0)
        .ok_or("--seq takes the number of the entry to remove (1 or more)")?;
    let by = operator(args);
    let server = Server::open(args.config()?)
        .await
        .map_err(|e| e.to_string())?;
    let store = &server.app().store;
    if !store.team_exists(team).await.map_err(|e| e.to_string())? {
        return Err(format!("the base holds no team {}", hex::encode(team)));
    }
    let page = Page {
        entries: 1,
        bytes: usize::MAX,
    };
    let (entries, _) = store
        .read(team, stream, seq - 1, page)
        .await
        .map_err(|e| e.to_string())?;
    let Some(entry) = entries.into_iter().next().filter(|e| e.seq == seq) else {
        return Err(format!(
            "the {label} stream of this team holds no entry {seq}: nothing removed"
        ));
    };
    let what = match (entry.kind, entry.epoch) {
        (Kind::Commit, Some(epoch)) => format!("a commit, for epoch {epoch}"),
        (Kind::Commit, None) => "a commit".into(),
        (Kind::Message, _) => "a message".into(),
        (Kind::Void, Some(epoch)) => format!("the void of the commit of epoch {epoch}"),
        (Kind::Void, None) => "a void".into(),
    };
    println!(
        "Team {}, {label} stream, entry {seq}: {what}.",
        hex::encode(team)
    );
    println!(
        "    written by the device {} at {} (seconds since 1970), {} bytes",
        hex::encode(&entry.device),
        entry.at,
        entry.payload.len()
    );
    println!(
        "    its digest (SHA-256) {}",
        hex::encode(entry_digest(&entry))
    );
    println!();
    if !args.has("--yes", "") {
        use std::io::{BufRead, Write};
        print!("Remove it? The devices will see the hole; nothing brings the entry back. Type yes to remove it: ");
        let _ = std::io::stdout().flush();
        let mut answer = String::new();
        let _ = std::io::stdin().lock().read_line(&mut answer);
        println!();
        if answer.trim() != "yes" {
            return Err("not confirmed: nothing removed".into());
        }
    }
    let dropped = store
        .drop_entry(
            team,
            stream,
            seq,
            by.clone(),
            escouade_team_server::util::now(),
        )
        .await
        .map_err(|e| e.to_string())?
        .ok_or("the entry went meanwhile: nothing removed")?;
    // The log keeps no id (the guide says so); the base's audit holds the team, the stream and the digest.
    tracing::info!(
        target: "audit",
        action = "drop-entry",
        seq,
        kind = ?dropped.kind,
        by = %by,
        "an entry removed by the operator"
    );
    println!("Removed, and noted in the base's audit (by {by}). The devices read on past it at their next reading.");
    Ok(())
}

/// `drop-entry --list`: the base's audit of the entries removed from a team's streams, the oldest first.
async fn list_dropped(args: &Args, team: escouade_team_server::util::Id) -> Result<(), String> {
    let server = Server::open(args.config()?)
        .await
        .map_err(|e| e.to_string())?;
    let audit = server
        .app()
        .store
        .dropped(team)
        .await
        .map_err(|e| e.to_string())?;
    if audit.is_empty() {
        println!("No entry of this team was removed.");
    }
    for d in audit {
        let stream = match d.project {
            None => "team".to_string(),
            Some(p) if escouade_team_server::api::TEAM_STREAMS.contains(&p) => {
                String::from_utf8_lossy(&p).into_owned()
            }
            Some(p) => format!("project {}", hex::encode(p)),
        };
        let what = match (d.kind, d.epoch) {
            (Kind::Commit, Some(e)) => format!("commit, epoch {e}"),
            (Kind::Commit, None) => "commit".into(),
            (Kind::Message, _) => "message".into(),
            (Kind::Void, Some(e)) => format!("void, epoch {e}"),
            (Kind::Void, None) => "void".into(),
        };
        println!(
            "{} by {}: {stream} stream, entry {} ({what}, {} bytes, written by {} at {}), digest {}",
            d.at,
            d.operator,
            d.seq,
            d.size,
            hex::encode(d.device),
            d.written_at,
            hex::encode(d.digest)
        );
    }
    Ok(())
}

/// Gives the large blocks back to the system as soon as they are freed. glibc raises by itself the size from which it
/// does so (up to 32 MiB), then keeps what it freed: the process would hold nearly twice the bytes of its budget
/// (`Limits::memory_budget`). Set, the size stays.
#[cfg(all(target_os = "linux", target_env = "gnu"))]
fn give_memory_back() {
    // SAFETY: mallopt only sets a number of the allocator, before any other thread starts.
    unsafe {
        libc::mallopt(libc::M_MMAP_THRESHOLD, 64 << 10);
    }
}

fn main() -> ExitCode {
    #[cfg(all(target_os = "linux", target_env = "gnu"))]
    give_memory_back();
    let parsed = parse();
    let filter =
        tracing_subscriber::EnvFilter::try_from_default_env().unwrap_or_else(|_| "info".into());
    // The audit on the standard output keeps it to itself: the log goes to the standard error then.
    if matches!(&parsed, Ok(Action::Run(a)) if a.audit_stdout()) {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .with_writer(std::io::stderr)
            .init();
    } else {
        tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(false)
            .init();
    }
    let args = match parsed {
        Ok(Action::Print(text)) => {
            print!("{text}");
            return ExitCode::SUCCESS;
        }
        Ok(Action::Run(a)) => a,
        Err(e) => {
            eprintln!("escouade-team-server: {e}");
            eprintln!("Usage error: `escouade-team-server --help` lists the commands, `escouade-team-server <command> --help` the options of one.");
            return ExitCode::from(2);
        }
    };
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()
        .expect("a runtime");
    match runtime.block_on(run(args)) {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("escouade-team-server: {e}");
            ExitCode::FAILURE
        }
    }
}
