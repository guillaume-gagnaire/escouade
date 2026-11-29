//! The audit of the stations on this device (AU-4, `docs/TEAM-AUDIT.md` §3.3): the facts the core says of itself for a
//! team (`teamaudit.rs` makes them), put in the team's queue only when its audit is on, sealed to the key of the audit
//! and dropped on the server by `escouade_team::audit`. Read and sent at each reading of the team, and at once after a
//! fact; offline, they wait. Nothing here reads what another station dropped: a member's device opens none.

use escouade_audit::Fact;
use escouade_team::audit::{self, View};

use super::{say, Teams};

impl Teams {
    /// Reads the key of the audit (and whether it is on) after the team's stream, and sends what waits. An error is
    /// logged: the team's reading goes on.
    pub(super) async fn read_audit(&self, t: &mut escouade_team::Team) {
        if let Err(e) = audit::sync(t).await {
            log::info!("teams: the audit's facts wait: {}", say(&e));
        }
    }

    /// A fact of this station for the team `id`: queued when the team's audit is on (as last read), then sent at once
    /// if the server answers. Gives the fact's id, None when the audit is off.
    pub async fn audit_note(&self, id: &str, fact: &Fact) -> Result<Option<String>, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let noted = audit::note(&t, fact, crate::model::now_ms()).map_err(|e| say(&e))?;
        if noted.is_some() {
            if let Err(e) = audit::send(&mut t).await {
                log::info!("teams: an audit fact waits to go: {}", say(&e));
            }
        }
        Ok(noted)
    }

    /// What the audit of the team `id` receives from this station, as last read: whether it is on, what waits, the
    /// last facts that went.
    pub async fn audit_of(&self, id: &str) -> Result<View, String> {
        let team = self.team(id)?;
        let t = team.lock().await;
        audit::view(&t).map_err(|e| say(&e))
    }

    /// Switches the audit of the team on or off: an emitter's device alone (AU-5 gives it its screen; the tests and
    /// the e2e set it here).
    pub async fn audit_switch(&self, id: &str, on: bool) -> Result<View, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        audit::switch(&mut t, on).await.map_err(|e| say(&e))
    }

    /// The ids of the teams this device is in.
    pub fn ids(&self) -> Vec<String> {
        self.known.lock().iter().map(|k| k.id.clone()).collect()
    }

    /// The teams' folder: where the audit machine is set and keeps its buffers (AU-5).
    pub fn audit_root(&self) -> std::path::PathBuf {
        self.root.clone()
    }

    /// What Réglages › Équipe › Audit says of the team `id` on this device: whether its audit is on and who switched
    /// it (named), whether this device emits it, is an administrator, whether the team has a machine, the server's keys
    /// inscribed, the checkpoints read.
    pub async fn audit_screen(&self, id: &str) -> Result<AuditScreen, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let view = audit::view(&t).map_err(|e| say(&e))?;
        let names = escouade_team::machine::Names::of(&mut t).member_names();
        let machine = t
            .members()
            .map(|ms| {
                ms.iter()
                    .any(|(_, r, _)| *r == escouade_team::crypto::Role::Service)
            })
            .unwrap_or(false);
        // Switched by the team's machine (a member of service, which names itself nowhere), or by a person, named.
        let by_machine = view.switched_by.as_ref().is_some_and(|m| {
            let mut b = [0u8; 16];
            hex::decode_to_slice(m, &mut b).is_ok()
                && t.is_machine(&escouade_team::crypto::MemberId(b))
        });
        Ok(AuditScreen {
            on: view.on,
            switched_by_machine: by_machine,
            switched_by: view.switched_by.as_ref().filter(|_| !by_machine).map(|m| {
                names
                    .get(m)
                    .cloned()
                    .unwrap_or_else(|| m.chars().take(8).collect())
            }),
            emitter: view.emitter,
            admin: t.is_admin().unwrap_or(false),
            machine,
            server_keys: view.server_keys.keys().cloned().collect(),
            heads: view.heads,
        })
    }

    /// Whether this device emits the audit of the team `id` (its machine, else an administrator's), as last read.
    pub async fn audit_emitter(&self, id: &str) -> bool {
        let Ok(team) = self.team(id) else {
            return false;
        };
        let t = team.lock().await;
        audit::view(&t).is_ok_and(|v| v.emitter)
    }

    /// Writes a checkpoint of this emitter's chain in the stream of the audit's key (§5.2, link 4).
    pub async fn audit_write_head(&self, id: &str, line: &str) -> Result<View, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        audit::write_head(&mut t, line).await.map_err(|e| say(&e))
    }

    /// Inscribes the team server's audit key in the journal (an administrator's device, or an emitter's).
    pub async fn audit_server_key(
        &self,
        id: &str,
        emitter: &str,
        public: &str,
    ) -> Result<View, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        audit::inscribe_server_key(&mut t, emitter.trim(), public.trim())
            .await
            .map_err(|e| say(&e))
    }

    /// The keys `escouade-audit verify --keys` takes, as this device read them (signed by its audit key when it emits),
    /// and the checkpoints read from the team's stream.
    pub async fn audit_exports(&self, id: &str) -> Result<(String, Vec<String>), String> {
        let team = self.team(id)?;
        let t = team.lock().await;
        let keys = audit::keys(&t).map_err(|e| say(&e))?;
        let me = hex::encode(t.identity().device.0);
        let key = signing_key(&t).ok().flatten();
        let json = match &key {
            Some(k) if keys.contains_key(&me) => {
                escouade_audit::verify::Keys::export(&keys, Some((me.as_str(), k)))
            }
            _ => escouade_audit::verify::Keys::export(&keys, None),
        };
        Ok((json, audit::heads(&t).map_err(|e| say(&e))?))
    }

    /// The audit machine's reading of the team `id` (AU-5): None when this device does not emit its audit, or its
    /// audit is off and stays so. Switches it on (« l'audit est allumé », in the journal) when it is set on, inscribes
    /// this device's signing key and the server's keys it is given, then reads what happened since (`machine::pass`)
    /// and the memory. Nothing is kept of the pass until [`Teams::audit_machine_save`].
    pub(crate) async fn audit_machine_pass(
        &self,
        id: &str,
        config: &crate::teamauditor::MachineConfig,
        memories: &mut std::collections::BTreeSet<String>,
        rules: &mut std::collections::BTreeSet<String>,
    ) -> Result<Option<(crate::teamauditor::Emitted, escouade_team::machine::Pass)>, String> {
        let name = self.known(id).map(|k| k.name).unwrap_or_default();
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let view = audit::read(&mut t).await.map_err(|e| say(&e))?;
        if !view.emitter || (!config.on && !view.on) {
            return Ok(None);
        }
        let key = match signing_key(&t).map_err(|e| say(&e))? {
            Some(k) => k,
            None => {
                let k = escouade_audit::Emitter::generate_key();
                t.save_extra(KEY, &hex::encode(k.to_bytes()))
                    .map_err(|e| say(&e))?;
                k
            }
        };
        let me = hex::encode(t.identity().device.0);
        if config.on && !view.on {
            audit::switch(&mut t, true).await.map_err(|e| say(&e))?;
        }
        let public = escouade_audit::words::PublicKey::of(&key.verifying_key());
        if view.signers.get(&me).map(String::as_str) != Some(public.as_str()) {
            audit::inscribe_signer(&mut t, public.as_str())
                .await
                .map_err(|e| say(&e))?;
        }
        for (emitter, public) in &config.server_keys {
            if view.server_keys.get(emitter) != Some(public) {
                audit::inscribe_server_key(&mut t, emitter, public)
                    .await
                    .map_err(|e| say(&e))?;
            }
        }
        let pass = if config.on {
            escouade_team::machine::pass(&mut t, &crate::team_settings::CORE_KEYS)
                .await
                .map_err(|e| say(&e))?
        } else {
            escouade_team::machine::Pass::default()
        };
        // The memory of the projects it follows, as every device judges it.
        let mut extra = Vec::new();
        if config.on {
            let names = escouade_team::machine::Names::of(&mut t).member_names();
            for pid in t.projects() {
                let mut devices = std::collections::BTreeMap::new();
                if let Ok(resolved) = crate::teammemory::resolve(
                    &mut t,
                    pid,
                    &mut devices,
                    &std::collections::BTreeSet::new(),
                ) {
                    extra.extend(crate::teamauditor::memory_facts(
                        &resolved, &names, memories, rules,
                    ));
                }
            }
        }
        let keys = audit::keys(&t).map_err(|e| say(&e))?;
        let keys_json = escouade_audit::verify::Keys::export(&keys, Some((me.as_str(), &key)));
        let heads = audit::heads(&t).map_err(|e| say(&e))?;
        let emitted = crate::teamauditor::Emitted {
            team: id.to_owned(),
            name,
            key,
            device: me,
            found: pass.found.clone(),
            extra,
            projects: pass.projects,
            unfollowed: pass.unfollowed.clone(),
            keys_json,
            heads,
        };
        Ok(Some((emitted, pass)))
    }

    /// Keeps where the audit machine's pass of the team `id` stopped: what it found is in the outputs' buffers.
    pub(crate) async fn audit_machine_save(
        &self,
        id: &str,
        pass: &escouade_team::machine::Pass,
    ) -> Result<(), String> {
        let team = self.team(id)?;
        let t = team.lock().await;
        escouade_team::machine::save(&t, pass).map_err(|e| say(&e))
    }
}

/// What a team's audit is on this device ([`Teams::audit_screen`]).
#[derive(Clone, Debug, Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditScreen {
    pub on: bool,
    pub switched_by: Option<String>,
    /// The team's machine switched it.
    pub switched_by_machine: bool,
    pub emitter: bool,
    pub admin: bool,
    pub machine: bool,
    pub server_keys: Vec<String>,
    pub heads: usize,
}

/// Where the audit machine's signing key is kept: in the team's encrypted base, never on the disk in the clear.
const KEY: &str = "audit-signer";

fn signing_key(
    t: &escouade_team::Team,
) -> Result<Option<escouade_audit::SigningKey>, escouade_team::Error> {
    let Some(hex_seed) = t.load_extra::<String>(KEY)? else {
        return Ok(None);
    };
    let mut seed = [0u8; 32];
    hex::decode_to_slice(hex_seed.trim(), &mut seed)
        .map_err(|e| escouade_team::Error::Encoding(e.to_string()))?;
    Ok(Some(escouade_audit::SigningKey::from_bytes(&seed)))
}
