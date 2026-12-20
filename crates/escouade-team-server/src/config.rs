//! What the server is started with: its base, its files, its bounds and its rates.

use std::path::PathBuf;
use std::time::Duration;

use crate::transport::body::Deadline;

#[derive(Clone, Debug)]
pub enum DatabaseConfig {
    /// A SQLite file, in WAL.
    Sqlite(PathBuf),
    /// A PostgreSQL address (`postgres://user:pass@host/db`), and a schema to work in (the tests use one each).
    Postgres { url: String, schema: Option<String> },
}

#[derive(Clone, Debug)]
pub enum FilesConfig {
    /// A folder on the disk.
    Disk(PathBuf),
    /// A bucket of an S3-compatible store (MinIO, Garage, AWS), path-style.
    S3(S3Config),
}

#[derive(Clone, Debug)]
pub struct S3Config {
    /// `https://s3.example.org` or `http://127.0.0.1:9000`.
    pub endpoint: String,
    pub bucket: String,
    pub region: String,
    pub access_key: String,
    pub secret_key: String,
    /// Put before every key (`team-server/`), empty for none.
    pub prefix: String,
}

/// The bounds: every size the server accepts, every count it keeps.
#[derive(Clone, Debug)]
pub struct Limits {
    /// The payload of one entry of a stream (an MLS message, an encrypted operation).
    pub max_entry: usize,
    /// One encrypted file.
    pub max_file: usize,
    /// What a team keeps in all: its entries and its files.
    pub team_quota: u64,
    /// One page of a stream read: so many entries at most, and so many bytes (one entry always goes out).
    pub page_entries: u32,
    pub page_bytes: usize,
    pub max_devices: u32,
    pub max_projects: u32,
    /// Live connections of one device.
    pub max_live_per_device: u32,
    pub challenge_ttl: Duration,
    pub session_ttl: Duration,
    /// The longest life of an enrolment token an administrator asks for.
    pub enrollment_ttl_max: Duration,
    /// The lease of a ticket's claim (TS-6, §4.2): 10 minutes, renewed every 3 while its agent runs.
    pub claim_lease: Duration,
    /// The lease of a ticket handed to a teammate (TS-17, §11): 14 days, while they have not taken it.
    pub hand_lease: Duration,
    /// The lease of the team (OE-2, `docs/TEAM-OVERSEER.md` §7.1): 10 minutes, renewed every 3 by the machine of the
    /// team that holds it.
    pub team_lease: Duration,
    /// How long the messages a snapshot holds stay after it (SR2-01): 30 days. A device that finds the snapshot
    /// unreadable reads them instead, and flags it: a flagged snapshot never takes their place.
    pub snapshot_retention: Duration,
    /// The time any body has to come whole (SR2-07), plus what its length takes at `body_min_rate` bytes a second.
    pub body_timeout: Duration,
    pub body_min_rate: u64,
    /// A connection where nothing passes for so long is closed (SR2-07).
    pub idle_timeout: Duration,
    /// An answer, or a live frame, the client takes nothing of for so long is given up, and its connection closed.
    pub write_timeout: Duration,
    /// The bytes held in memory at once for the clients of every team (`transport/budget.rs`): the bodies received, the
    /// answers not read yet, the live broadcast. A team has a share of it.
    pub memory_budget: usize,
    /// How long a request waits for room in it before it is told to come again (429): less than `idle_timeout`.
    pub memory_wait: Duration,
    /// What the live broadcast keeps of a team's events for its connections that are behind; past it, they read the
    /// streams again.
    pub live_ring: usize,
    /// The largest frame the live broadcast carries: an entry past it is told, not carried (the device reads it in its
    /// stream). A connection keeps a buffer of its largest frame.
    pub live_frame: usize,
    /// Connections open at once, in all and from one address (an IPv6 address by its /64). Behind a trusted proxy
    /// (`trust_proxy`), only the bound in all holds: every connection comes from the proxy.
    pub max_connections: usize,
    pub max_connections_per_address: usize,
    /// The requests to enter that wait (MT-9, `docs/TEAM-MULTI.md` §9): of one account, on every team of the server,
    /// and of one team.
    pub requests_per_account: u32,
    pub requests_per_team: u32,
    /// How long an account in no team, with no request, stays (§9): 30 days.
    pub empty_account: Duration,
}

impl Limits {
    /// What a page of a stream holds at the most while it is answered: its entries (its bound, and the one that always
    /// goes out), there twice, as read then as encoded.
    pub fn page_room(&self) -> usize {
        2 * (self.page_bytes + self.max_entry)
    }

    /// The time a body has to come whole, and a file to be read whole, by its length.
    pub fn pace(&self) -> Deadline {
        Deadline {
            base: self.body_timeout,
            min_rate: self.body_min_rate,
        }
    }
}

/// What an administrator's commits and voids may take past a quota: a twentieth of it, 16 MiB at least. A team whose quota
/// is full can so still take someone out of its group (the keys turn by a commit) and declare a commit null.
pub fn commit_reserve(quota: u64) -> u64 {
    (quota / 20).max(16 << 20)
}

impl Default for Limits {
    fn default() -> Self {
        Limits {
            max_entry: 1 << 20,
            max_file: 25 << 20,
            team_quota: 2 << 30,
            page_entries: 500,
            page_bytes: 8 << 20,
            max_devices: 500,
            max_projects: 10_000,
            max_live_per_device: 4,
            challenge_ttl: Duration::from_secs(60),
            session_ttl: Duration::from_secs(15 * 60),
            enrollment_ttl_max: Duration::from_secs(7 * 24 * 3600),
            claim_lease: Duration::from_secs(10 * 60),
            hand_lease: Duration::from_secs(14 * 24 * 3600),
            team_lease: Duration::from_secs(10 * 60),
            snapshot_retention: Duration::from_secs(30 * 24 * 3600),
            body_timeout: Duration::from_secs(30),
            body_min_rate: 64 << 10,
            idle_timeout: Duration::from_secs(60),
            write_timeout: Duration::from_secs(30),
            // Half of the 512 MiB of `deploy/`: the README says what the other half is for.
            memory_budget: 256 << 20,
            memory_wait: Duration::from_secs(15),
            live_ring: 4 << 20,
            live_frame: 128 << 10,
            max_connections: 8192,
            max_connections_per_address: 512,
            requests_per_account: 3,
            requests_per_team: 50,
            empty_account: Duration::from_secs(30 * 24 * 3600),
        }
    }
}

/// A token bucket: so many requests a second on average, so many at once.
pub use crate::transport::rate::Rate;

/// So many in any window of that length.
pub use crate::transport::rate::PerWindow;

#[derive(Clone, Copy, Debug)]
pub struct Rates {
    pub per_address: Rate,
    pub per_device: Rate,
    /// The steps of the pairing relay without a session (reading a slot's message, its try), by address (SR2-05):
    /// a new device makes one of each. A team code's card too (§9).
    pub pairing: Rate,
    /// The accounts made without a token, by address (MT-9, §9).
    pub accounts: PerWindow,
    /// The requests to enter a team, by address (§9).
    pub requests: PerWindow,
    /// The teams made, by account (§9).
    pub teams: PerWindow,
}

const HOUR: Duration = Duration::from_secs(3600);
const DAY: Duration = Duration::from_secs(24 * 3600);

impl Rates {
    /// **For the tests**: rates that let pass whatever several devices of one address ask at once.
    pub fn unpaced() -> Self {
        let free = Rate {
            per_second: 1e9,
            burst: 1e9,
        };
        let any = PerWindow {
            count: u32::MAX,
            window: HOUR,
        };
        Rates {
            per_address: free,
            per_device: free,
            pairing: free,
            accounts: any,
            requests: any,
            teams: any,
        }
    }
}

impl Default for Rates {
    fn default() -> Self {
        Rates {
            per_address: Rate {
                per_second: 30.0,
                burst: 120.0,
            },
            per_device: Rate {
                per_second: 20.0,
                burst: 80.0,
            },
            pairing: Rate {
                per_second: 0.2,
                burst: 10.0,
            },
            accounts: PerWindow {
                count: 5,
                window: HOUR,
            },
            requests: PerWindow {
                count: 10,
                window: HOUR,
            },
            teams: PerWindow {
                count: 3,
                window: DAY,
            },
        }
    }
}

#[derive(Clone, Debug)]
pub struct Config {
    pub database: DatabaseConfig,
    pub files: FilesConfig,
    pub limits: Limits,
    pub rates: Rates,
    /// Behind a reverse proxy (Caddy, nginx): the client's address is the last of `X-Forwarded-For`.
    pub trust_proxy: bool,
    /// The data folder: the base and the files by default, and always the server's audit key and the audit's buffers
    /// (AU-2).
    pub data: PathBuf,
    /// The server's own audit (AU-2), off by default.
    pub audit: crate::audit::AuditConfig,
    /// The protocols it speaks (ESC-856): its own, and the oldest of a client it serves. Always
    /// [`Protocols::OURS`](crate::transport::handshake::Protocols::OURS) in a published server; a test sets another to
    /// play an older or a newer server.
    pub protocols: crate::transport::handshake::Protocols,
    /// How a new server is taken without a console (MT-2, `docs/TEAM-MULTI.md` § 5): `ESCOUADE_OWNER`, `ESCOUADE_CLAIM_KEY`.
    pub claim: ClaimConfig,
    /// What « Gérer le serveur » shows of the deployment, which it does not change (MT-10).
    pub deployment: Deployment,
    /// Where its signed update comes from, and how it is put in place (MT-10).
    pub update: crate::update::UpdateConfig,
}

/// What the deployment says, shown and never changed from the app: the address listened on, and whether a TLS proxy is
/// before it.
#[derive(Clone, Debug, Default)]
pub struct Deployment {
    pub listen: Option<String>,
    pub behind_proxy: bool,
}

impl Config {
    /// SQLite and the files in one folder: `team.db` and `files/`.
    pub fn in_folder(folder: impl Into<PathBuf>) -> Self {
        let folder = folder.into();
        Config {
            database: DatabaseConfig::Sqlite(folder.join("team.db")),
            files: FilesConfig::Disk(folder.join("files")),
            data: folder.clone(),
            limits: Limits::default(),
            rates: Rates::default(),
            trust_proxy: false,
            audit: Default::default(),
            protocols: crate::transport::handshake::Protocols::OURS,
            claim: ClaimConfig::default(),
            deployment: Deployment::default(),
            update: crate::update::UpdateConfig::default(),
        }
    }
}

/// How a new server is taken (MT-2, `docs/TEAM-MULTI.md` § 5.2): the owner's key inscribed beforehand (P4), and the
/// claim key that proves its own certificate at the claim (§ 4.5). Without the owner's key, the claim code of the log
/// (P5), or the setup key the user posed (ESC-977). Neither is a secret but the claim key and the setup key, which are
/// forgotten once the server is taken.
#[derive(Clone, Default)]
pub struct ClaimConfig {
    /// `ESCOUADE_OWNER` (`--owner`): its key alone takes the server.
    pub owner: Option<escouade_cert::claim::OwnerKey>,
    /// `ESCOUADE_CLAIM_KEY`: 32 bytes; the claim's answers carry the MAC of the certificate's fingerprint under it.
    pub claim_key: Option<[u8; 32]>,
    /// `ESCOUADE_SETUP_KEY` (ESC-977): the UUID v4 the user posed; its holder takes a new server, without
    /// `ESCOUADE_OWNER`. A secret, forgotten once the server is taken.
    pub setup: Option<escouade_cert::setup::SetupKey>,
}

impl std::fmt::Debug for ClaimConfig {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ClaimConfig")
            .field("owner", &self.owner)
            .field("claim_key", &self.claim_key.is_some())
            .field("setup", &self.setup.is_some())
            .finish()
    }
}
