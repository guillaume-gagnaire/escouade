//! « Gérer le serveur » on this device (MT-10, `docs/TEAM-MULTI.md` §5.4, §13): what the owner of a team server and its
//! operators did at its console, by this device's account there. The server decides who may (403 to any other account);
//! here, the servers this device has a role on, what waits for them (« À toi »), and their gestures. What the others
//! ask of them is in `teams_asks.rs`; the backup and the restoration in `teams_transfer.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

use escouade_team::server::check_of;
use escouade_team::wire::{
    Creators, EntryAsked, EntrySettle, Kind, PolicyWire, ServerAsked, ServerRole, Signup, UpdateWay,
};
use escouade_team::{ClientError, ServerSession, Team};
use serde::{Deserialize, Serialize};

use super::{address, hex_id, say, Teams};
use crate::servertrust;

// === What the window shows ===

/// A server this device's account is the owner or an operator of, and what waits there for them.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ManagedServer {
    pub server: String,
    /// `owner` or `operator`.
    pub role: String,
    pub recoveries: Vec<RecoveryAskedView>,
    pub entries: Vec<EntryAskedView>,
    /// The server presents a certificate its pin refuses: installed again, to prove (`team_server_reprove`).
    pub certificate_changed: bool,
}

/// « Une récupération demandée » (§13): the holder of a team's recovery key asks to come back.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RecoveryAskedView {
    /// What names it for « Accorder » and « Refuser ».
    pub id: String,
    pub team: String,
    /// The team's name, when this device is in it.
    pub team_name: Option<String>,
    /// The eight characters the asker sees too (`7F3A-91C2`).
    pub check: String,
    /// Seconds since the epoch.
    pub at: i64,
}

/// An entry the administrators of a team ask to remove, as the console showed it: never its content.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EntryAskedView {
    /// Its SHA-256, what names it for « Retirer l'entrée » and « Laisser ».
    pub id: String,
    pub team: String,
    pub team_name: Option<String>,
    /// The project's stream, hex; None for the team's.
    pub project: Option<String>,
    pub seq: u64,
    /// `commit`, `message` or `void`.
    pub kind: String,
    pub epoch: Option<u64>,
    pub device: String,
    pub written_at: i64,
    pub size: u64,
    pub asked_by: String,
    pub asked_at: i64,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerPolicyView {
    /// `allowed` (the owner, the operators, the accounts allowed) or `anyone`.
    pub creators: String,
    /// `gesture`: an account is born of a team made, a code, an invitation; nothing else.
    pub signup: String,
    pub team_bytes: u64,
    pub server_bytes: u64,
    pub max_teams: u32,
    pub teams_per_account: u32,
    /// None on a server of before MT-10.
    pub max_file: Option<u64>,
    pub used_bytes: u64,
}

/// What « Gérer le serveur » changes of the policy, all of it at once.
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase", deny_unknown_fields)]
pub struct ServerPolicyAsk {
    pub creators: String,
    pub team_bytes: u64,
    pub server_bytes: u64,
    pub max_teams: u32,
    pub teams_per_account: u32,
    pub max_file: Option<u64>,
}

/// A role on the server: the owner's, an operator's, or an account allowed to make teams.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerRoleView {
    pub account: String,
    /// `owner`, `operator` or `creator`.
    pub role: String,
    pub since: i64,
    pub me: bool,
}

/// A person of a team of this device on the server, with the account an operator is named by.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerPersonView {
    pub account: String,
    pub name: String,
}

/// A team as who runs the server sees it: never its name nor its content, unless this device is in it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerTeamRow {
    pub id: String,
    /// Its name, when this device is in it.
    pub name: Option<String>,
    pub accounts: u64,
    pub devices: u64,
    pub bytes: u64,
    pub created_at: i64,
    pub suspended_at: Option<i64>,
    /// Its own quota, None for the policy's.
    pub quota: Option<u64>,
}

/// What the deployment sets: shown, never changed from here.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerSetupView {
    pub version: String,
    pub listen: Option<String>,
    /// How it serves https, as the server says it; None in http behind its proxy.
    pub tls: Option<String>,
    pub behind_proxy: bool,
    pub database: String,
    pub files: String,
    pub s3: Option<String>,
    pub audit: Vec<String>,
    pub audit_ip: String,
    /// The fingerprint of the server's own certificate, the names it covers and when it was last renewed.
    pub certificate: Option<String>,
    pub certificate_names: Vec<String>,
    pub certificate_renewed: Option<u64>,
    /// The last backup, in seconds since the epoch.
    pub backup_at: Option<i64>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerAuditKeyView {
    pub emitter: String,
    pub public_key: String,
}

/// The whole page « Gérer le serveur ».
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerManageView {
    pub server: String,
    pub role: String,
    /// This device's account there.
    pub account: String,
    pub policy: ServerPolicyView,
    pub roles: Vec<ServerRoleView>,
    pub people: Vec<ServerPersonView>,
    pub teams: Vec<ServerTeamRow>,
    pub setup: ServerSetupView,
    pub audit_key: Option<ServerAuditKeyView>,
    pub recoveries: Vec<RecoveryAskedView>,
    pub entries: Vec<EntryAskedView>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamServerUpdateView {
    pub current: String,
    pub latest: Option<String>,
    pub newer: bool,
    /// `program` (it installs itself), `staged` (installed at its next start), `image`, `coolify` or `none`.
    pub way: String,
    pub error: Option<String>,
    /// The update asked now: whether the server restarts by itself.
    pub restarts: Option<bool>,
}

/// What is kept of a server this device holds an account on, between two readings.
pub(super) struct Managed {
    /// None: no role there.
    seen: Option<ManagedServer>,
    /// Kept, so that a reading does not sign in again.
    _session: Option<Arc<ServerSession>>,
    read: Instant,
}

// === What a refusal says ===

/// A refusal of the server's management, in the interface's language.
pub(super) fn told(e: ClientError) -> String {
    let text = match e.code() {
        Some("not_operator") => not_manager(),
        Some("not_owner") => tr!(
            "Ce geste est au propriétaire du serveur seul.",
            "This is for the server’s owner alone."
        ),
        Some("self") => tr!(
            "Un compte ne change pas son propre rôle sur le serveur.",
            "An account does not change its own role on the server."
        ),
        Some("confirm") => tr!(
            "L’identifiant recopié n’est pas celui de l’équipe : rien n’est effacé.",
            "The id typed is not the team’s: nothing is erased."
        ),
        Some("drop_refused") => tr!(
            "Le serveur ne retire pas cette entrée : elle a changé, ou d’autres la suivent déjà.",
            "The server does not remove this entry: it changed, or others follow it already."
        ),
        Some("no_own_certificate") => tr!(
            "Ce serveur a un certificat public : son autorité le renouvelle, il n’y a rien à faire ici.",
            "This server has a public certificate: its authority renews it, there is nothing to do here."
        ),
        Some("not_new") => tr!(
            "Une sauvegarde se restaure sur un serveur neuf, sans équipe : celui-ci en a déjà.",
            "A backup is restored on a new server, without a team: this one has some already."
        ),
        Some("not_a_backup") => tr!(
            "Ce fichier n’est pas une sauvegarde d’un serveur d’équipe, ou il est abîmé : rien n’a changé.",
            "This file is not a backup of a team server, or it is damaged: nothing changed."
        ),
        Some("newer") => tr!(
            "Cette sauvegarde vient d’un serveur plus récent : mets celui-ci à jour d’abord.",
            "This backup comes from a newer server: update this one first."
        ),
        Some("disk_full") => tr!(
            "Le serveur n’a plus assez de place sur son disque.",
            "The server has not enough room on its disk."
        ),
        Some("busy") => tr!(
            "Le serveur fait déjà une sauvegarde, une restauration ou une mise à jour : attends sa fin.",
            "The server is already making a backup, a restoration or an update: wait for its end."
        ),
        Some("releases_unreachable") => tr!(
            "Le serveur n’atteint pas la page des versions : réessaie plus tard.",
            "The server cannot reach the releases: try again later."
        ),
        Some("bad_signature") => tr!(
            "La version téléchargée n’est pas signée par Escouade : rien n’a été installé.",
            "The version downloaded is not signed by Escouade: nothing was installed."
        ),
        Some("older") => tr!(
            "Cette version est plus ancienne que celle du serveur : il ne revient pas en arrière.",
            "This version is older than the server’s: it does not go back."
        ),
        Some("not_by_itself") => tr!(
            "Ce serveur ne se met pas à jour lui-même : son image se met à jour où il est déployé.",
            "This server does not update itself: its image is updated where it is deployed."
        ),
        Some("not_found") => tr!(
            "Le serveur n’a plus cette demande, cette équipe ou ce compte.",
            "The server no longer has this request, this team or this account."
        ),
        Some("bad_size") => tr!(
            "Cette taille n’est pas valable.",
            "This size is not valid."
        ),
        _ if matches!(e, ClientError::SignInRefused) => tr!(
            "Le serveur ne connaît plus cet appareil : reprends-le, ou ajoute cet appareil à ton compte.",
            "The server no longer knows this device: claim it again, or add this device to your account."
        ),
        _ => return say(&escouade_team::Error::Client(e)),
    };
    text
}

fn not_manager() -> String {
    tr!(
        "Ce geste est à qui gère le serveur : son propriétaire et ses opérateurs.",
        "This is for whoever manages the server: its owner and its operators."
    )
}

fn role_text(role: ServerRole) -> String {
    match role {
        ServerRole::Owner => "owner",
        ServerRole::Operator => "operator",
        ServerRole::Creator => "creator",
    }
    .into()
}

fn policy_view(p: &PolicyWire) -> ServerPolicyView {
    ServerPolicyView {
        creators: match p.creators {
            Creators::Allowed => "allowed",
            Creators::Anyone => "anyone",
        }
        .into(),
        signup: match p.signup {
            Signup::Gesture => "gesture",
        }
        .into(),
        team_bytes: p.team_bytes,
        server_bytes: p.server_bytes,
        max_teams: p.max_teams,
        teams_per_account: p.teams_per_account,
        max_file: p.max_file,
        used_bytes: p.used_bytes,
    }
}

impl Teams {
    // === The servers of this device ===

    /// The base and the host of a server named by its address, or by the host the lists show: the base this device
    /// joined it by, https for a server it pinned.
    pub(super) fn base_for(&self, server: &str) -> Result<(String, String), String> {
        let (base, host) = address(server)?;
        if server.contains("://") {
            return Ok((base, host));
        }
        let joined = self
            .known
            .lock()
            .iter()
            .find(|k| k.host.eq_ignore_ascii_case(&host) && !k.legacy())
            .map(|k| k.base.clone());
        if let Some(base) = joined {
            return Ok((base, host));
        }
        let https = format!("https://{host}");
        if servertrust::pinned_key(&self.data(), &https).is_some() {
            return Ok((https, host));
        }
        Ok((base, host))
    }

    /// The hosts this device has an account on: its teams', and the team servers it added or claimed.
    fn server_hosts(&self) -> Vec<String> {
        let mut hosts: Vec<String> = self
            .known
            .lock()
            .iter()
            .filter(|k| !k.legacy())
            .map(|k| k.host.to_ascii_lowercase())
            .collect();
        let added = servertrust::origins_of(&self.data(), servertrust::ServerKind::Team);
        hosts.extend(added.into_iter().map(|o| {
            let o = o.to_ascii_lowercase();
            match o.strip_suffix(":443") {
                Some(host) => host.to_string(),
                None => o,
            }
        }));
        hosts.sort();
        hosts.dedup();
        let vault = self.vault();
        hosts.retain(|h| vault.has_server(h).unwrap_or(false));
        hosts
    }

    /// The session of this device's account on `server`, and its host.
    pub(super) async fn server_session(
        &self,
        server: &str,
    ) -> Result<(String, Arc<ServerSession>), String> {
        let (base, host) = self.base_for(server)?;
        let setup = self.setup(&base, &host)?;
        let session = Team::session(&setup).map_err(|e| say(&e))?.ok_or_else(|| {
            tr!(
                "Cet appareil n’a pas de compte sur ce serveur.",
                "This device has no account on this server."
            )
        })?;
        Ok((host, session))
    }

    fn team_name(&self, team: &str) -> Option<String> {
        self.known(team).ok().map(|k| k.name)
    }

    fn asked_views(&self, asked: &ServerAsked) -> (Vec<RecoveryAskedView>, Vec<EntryAskedView>) {
        let recoveries = asked
            .recoveries
            .iter()
            .map(|r| {
                let team = hex::encode(&r.team);
                RecoveryAskedView {
                    id: hex::encode(&r.token_hash),
                    team_name: self.team_name(&team),
                    team,
                    check: check_of(&r.token_hash),
                    at: r.at,
                }
            })
            .collect();
        let entries = asked
            .entries
            .iter()
            .map(|e| {
                let team = hex::encode(&e.team);
                EntryAskedView {
                    id: hex::encode(&e.digest),
                    team_name: self.team_name(&team),
                    team,
                    project: e.project.as_ref().map(hex::encode),
                    seq: e.seq,
                    kind: match e.kind {
                        Kind::Commit => "commit",
                        Kind::Message => "message",
                        Kind::Void => "void",
                    }
                    .into(),
                    epoch: e.epoch,
                    device: hex::encode(&e.device),
                    written_at: e.written_at,
                    size: e.size,
                    asked_by: hex::encode(&e.asked_by),
                    asked_at: e.asked_at,
                }
            })
            .collect();
        (recoveries, entries)
    }

    /// The servers this device's account manages, as last read (no request): Réglages › Serveurs and « À toi ».
    pub fn managed(&self) -> Vec<ManagedServer> {
        let changed = self.changed_certs.lock().clone();
        self.managed
            .lock()
            .values()
            .filter_map(|m| m.seen.clone())
            .map(|mut s| {
                s.certificate_changed = changed.contains(&s.server);
                s
            })
            .collect()
    }

    /// Reads what waits on the servers this device manages: those with a role every other pass of the watch, the
    /// others now and then (this account may be named an operator). `all`: every one now.
    pub async fn read_managed(&self, all: bool) {
        let every = super::watch_every();
        let hosts = self.server_hosts();
        let before = self.managed();
        self.managed.lock().retain(|h, _| hosts.contains(h));
        for host in hosts {
            let due = match self.managed.lock().get(&host) {
                None => true,
                Some(m) if m.seen.is_some() => m.read.elapsed() >= every * 2,
                Some(m) => m.read.elapsed() >= every * 20,
            };
            if due || all {
                self.read_server(&host).await;
            }
        }
        if self.managed() != before {
            (self.changed)();
        }
    }

    async fn read_server(&self, host: &str) {
        match self.read_role(host).await {
            Ok((session, role, asked)) => {
                self.changed_certs.lock().remove(host);
                let (recoveries, entries) = self.asked_views(&asked);
                let seen = role.map(|role| ManagedServer {
                    server: host.to_string(),
                    role: role_text(role),
                    recoveries,
                    entries,
                    certificate_changed: false,
                });
                self.managed.lock().insert(
                    host.to_string(),
                    Managed {
                        seen,
                        _session: Some(session),
                        read: Instant::now(),
                    },
                );
            }
            // Out of reach: the last reading stays.
            Err(e) => {
                log::info!("teams: what waits on a server is not read: {e}");
                if let Ok((base, _)) = self.base_for(host) {
                    if self.refused_now(&base).await == Ok(true) {
                        self.changed_certs.lock().insert(host.to_string());
                    }
                }
                let mut managed = self.managed.lock();
                let m = managed.entry(host.to_string()).or_insert(Managed {
                    seen: None,
                    _session: None,
                    read: Instant::now(),
                });
                m.read = Instant::now();
            }
        }
    }

    async fn read_role(
        &self,
        host: &str,
    ) -> Result<(Arc<ServerSession>, Option<ServerRole>, ServerAsked), String> {
        let (_, session) = self.server_session(host).await?;
        let roles = session.server_roles().await.map_err(told)?;
        let role = roles.map(|r| r.you).filter(|r| *r != ServerRole::Creator);
        let asked = match role {
            Some(_) => match session.server_asked().await {
                Ok(asked) => asked,
                // A server of before MT-10 has nothing of it.
                Err(ClientError::NotServed) => ServerAsked::default(),
                Err(e) => return Err(told(e)),
            },
            None => ServerAsked::default(),
        };
        Ok((session, role, asked))
    }

    // === « Gérer le serveur » ===

    /// The page: everything the server tells this device's account of itself.
    pub async fn server_manage(&self, server: &str) -> Result<ServerManageView, String> {
        let (host, s) = self.server_session(server).await?;
        let Some(roles) = s.server_roles().await.map_err(told)? else {
            return Err(not_manager());
        };
        let account = hex::encode(&s.me().await.map_err(told)?.account);
        let policy = s.server_policy().await.map_err(told)?;
        let teams = s.server_teams().await.map_err(told)?;
        let setup = s.server_config().await.map_err(told)?;
        let asked = s.server_asked().await.map_err(told)?;
        let audit_key = match s.server_audit_key().await {
            Ok(k) => Some(ServerAuditKeyView {
                emitter: k.emitter,
                public_key: k.public_key,
            }),
            Err(e) => {
                log::info!("teams: the server's audit key not read: {e}");
                None
            }
        };
        let (recoveries, entries) = self.asked_views(&asked);
        let certificate = setup.certificate.as_ref();
        Ok(ServerManageView {
            role: role_text(roles.you),
            policy: policy_view(&policy),
            roles: roles
                .roles
                .iter()
                .map(|r| {
                    let id = hex::encode(&r.account);
                    ServerRoleView {
                        me: id == account,
                        account: id,
                        role: role_text(r.role),
                        since: r.since,
                    }
                })
                .collect(),
            people: self.people_on(&host).await,
            teams: teams
                .iter()
                .map(|t| {
                    let id = hex::encode(&t.id);
                    ServerTeamRow {
                        name: self.team_name(&id),
                        id,
                        accounts: t.accounts,
                        devices: t.devices,
                        bytes: t.bytes,
                        created_at: t.created_at,
                        suspended_at: t.suspended_at,
                        quota: t.quota,
                    }
                })
                .collect(),
            setup: ServerSetupView {
                certificate: certificate.and_then(|c| {
                    let key: [u8; 32] = c.fingerprint.clone().try_into().ok()?;
                    Some(escouade_cert::Fingerprint(key).display())
                }),
                certificate_names: certificate.map(|c| c.names.clone()).unwrap_or_default(),
                certificate_renewed: certificate.and_then(|c| c.rotated_at),
                version: setup.version,
                listen: setup.listen,
                tls: setup.tls,
                behind_proxy: setup.behind_proxy,
                database: setup.database,
                files: setup.files,
                s3: setup.s3,
                audit: setup.audit,
                audit_ip: setup.audit_ip,
                backup_at: setup.backup_at,
            },
            audit_key,
            recoveries,
            entries,
            account,
            server: host,
        })
    }

    /// The people of this device's teams on `host`, by their account: who the owner may name.
    async fn people_on(&self, host: &str) -> Vec<ServerPersonView> {
        let mut out: BTreeMap<String, String> = BTreeMap::new();
        for (_, team) in self.teams_on(host).await {
            let mut t = team.lock().await;
            let Ok(devices) = t.client().devices().await else {
                continue;
            };
            let Ok(people) = t.people() else { continue };
            for p in people {
                let account = p.devices.iter().find_map(|d| {
                    let found = devices.iter().find(|x| x.id == d.device.0);
                    found.and_then(|x| x.account.clone())
                });
                if let (Some(account), Some(name)) = (account, p.name) {
                    out.entry(hex::encode(account)).or_insert(name);
                }
            }
        }
        out.into_iter()
            .map(|(account, name)| ServerPersonView { account, name })
            .collect()
    }

    pub async fn server_policy_set(
        &self,
        server: &str,
        ask: &ServerPolicyAsk,
    ) -> Result<ServerManageView, String> {
        let (host, s) = self.server_session(server).await?;
        let creators = match ask.creators.as_str() {
            "allowed" => Creators::Allowed,
            "anyone" => Creators::Anyone,
            _ => return Err("creators".into()),
        };
        let policy = PolicyWire {
            creators,
            signup: Signup::Gesture,
            team_bytes: ask.team_bytes,
            server_bytes: ask.server_bytes,
            max_teams: ask.max_teams,
            teams_per_account: ask.teams_per_account,
            max_file: ask.max_file,
            used_bytes: 0,
            teams: 0,
        };
        s.set_server_policy(&policy).await.map_err(told)?;
        self.server_manage(&host).await
    }

    /// An account named an operator (the owner's gesture) or allowed to make teams, or no longer.
    pub async fn server_role_set(
        &self,
        server: &str,
        account: &str,
        role: &str,
        on: bool,
    ) -> Result<ServerManageView, String> {
        let (host, s) = self.server_session(server).await?;
        let role = match role {
            "operator" => ServerRole::Operator,
            "creator" => ServerRole::Creator,
            _ => return Err("role".into()),
        };
        let account = hex_id(account.trim()).map_err(|_| {
            tr!(
                "Un compte est désigné par ses 32 caractères, que son titulaire lit dans Réglages › Serveurs › Appareils du compte.",
                "An account is named by its 32 characters, which its holder reads in Settings › Servers › Account devices."
            )
        })?;
        s.set_server_role(&account, role, on).await.map_err(told)?;
        self.server_manage(&host).await
    }

    /// `suspend`, `resume`, `quota` (with `quota`, None for the policy's) or `erase` (with the id typed again).
    pub async fn server_team_act(
        &self,
        server: &str,
        team: &str,
        act: &str,
        quota: Option<u64>,
        confirm: Option<&str>,
    ) -> Result<ServerManageView, String> {
        let (host, s) = self.server_session(server).await?;
        let id = hex_id(team)?;
        match act {
            "suspend" => s.suspend_team(&id, true).await,
            "resume" => s.suspend_team(&id, false).await,
            "quota" => s.set_team_quota(&id, quota).await,
            "erase" => s.erase_team(&id, confirm.unwrap_or_default()).await,
            _ => return Err("act".into()),
        }
        .map_err(told)?;
        self.server_manage(&host).await
    }

    /// « Accorder » or « Refuser » a recovery, « Retirer l'entrée » or « Laisser »: the request `id` as the server holds
    /// it now. An entry is removed under the digest the screen showed.
    pub async fn server_settle(&self, server: &str, id: &str, grant: bool) -> Result<(), String> {
        let (host, s) = self.server_session(server).await?;
        let asked = s.server_asked().await.map_err(told)?;
        let named = |b: &[u8]| hex::encode(b) == id;
        let done = if let Some(r) = asked.recoveries.iter().find(|r| named(&r.token_hash)) {
            let hash: [u8; 32] = r.token_hash.clone().try_into().map_err(|_| "a hash")?;
            s.settle_recovery(&hash, grant).await.map_err(told)
        } else if let Some(e) = asked.entries.iter().find(|e| named(&e.digest)) {
            s.settle_entry(&settle_of(e, grant)).await.map_err(told)
        } else {
            Err(tr!(
                "Cette demande a déjà sa réponse, ou elle n’est plus là.",
                "This request has its answer already, or it is gone."
            ))
        };
        self.read_server(&host).await;
        (self.changed)();
        done
    }

    /// « Renouveler le certificat »: the server signs its new certificate with the old key; this device follows at once,
    /// the others at their next connection. The fingerprint pinned from now on.
    pub async fn server_rotate(&self, server: &str) -> Result<String, String> {
        let (base, _) = self.base_for(server)?;
        let (_, s) = self.server_session(server).await?;
        let rotated = s.rotate_certificate().await.map_err(told)?;
        let settings = (self.settings)();
        // Followed here now: the pin moves by the signed rotation, never by what the answer says.
        servertrust::reach(&settings, &self.data(), &base).await?;
        let pinned = servertrust::pinned_key(&self.data(), &base);
        if pinned.is_none_or(|p| p[..] != rotated.new[..]) {
            return Err(tr!(
                "Le serveur a renouvelé son certificat, mais n’en présente pas la signature : réessaie dans un moment.",
                "The server renewed its certificate, but does not present its signature: try again in a moment."
            ));
        }
        (self.changed)();
        Ok(servertrust::pinned_fingerprint(&self.data(), &base).unwrap_or_default())
    }

    pub async fn server_update(&self, server: &str) -> Result<TeamServerUpdateView, String> {
        let (_, s) = self.server_session(server).await?;
        let u = s.server_update().await.map_err(told)?;
        Ok(TeamServerUpdateView {
            current: u.current,
            latest: u.latest,
            newer: u.newer,
            way: match u.way {
                UpdateWay::Program => "program",
                UpdateWay::Staged => "staged",
                UpdateWay::Image => "image",
                UpdateWay::Coolify => "coolify",
                UpdateWay::None => "none",
            }
            .into(),
            error: u.error,
            restarts: None,
        })
    }

    /// « Mettre à jour »: the server fetches the version, checks its signature, then starts again on it.
    pub async fn server_update_to(
        &self,
        server: &str,
        to: Option<String>,
    ) -> Result<TeamServerUpdateView, String> {
        let before = self.server_update(server).await?;
        let (_, s) = self.server_session(server).await?;
        let done = s.update_server(to).await.map_err(told)?;
        Ok(TeamServerUpdateView {
            latest: Some(done.to),
            restarts: Some(done.restarts),
            ..before
        })
    }
}

fn settle_of(e: &EntryAsked, remove: bool) -> EntrySettle {
    EntrySettle {
        team: e.team.clone(),
        project: e.project.clone(),
        seq: e.seq,
        digest: e.digest.clone(),
        remove,
    }
}
