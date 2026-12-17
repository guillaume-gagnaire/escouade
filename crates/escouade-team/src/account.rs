//! « Ajouter un appareil à mon compte » (MT-8, `docs/TEAM-MULTI.md` §3.3, §4.5): one short code, one comparison of six
//! words, and the new device is in **every team of the account** on that server; « Retirer » takes a device out of all.
//!
//! - **The code** is the short code of `pairing.rs` (10 characters, SPAKE2, one try, ten minutes), on the server's
//!   relay at the level of the account (`/v2/accounts/devices/pair…`), with identities of its own so that a code of a
//!   team's pairing never opens an account's answer, nor the other way.
//! - **The answer**, sealed under the PAKE's key (XChaCha20-Poly1305, as `pairing.rs`), is a [`Gift`]: a token for the
//!   server (128 bits), an invitation of one's own device **for each team** (made on this device alone: no token per
//!   team, the server knows the new device by its account), and the **pins** of the servers' own certificates this
//!   device holds (§4.5): the new device pins them without TOFU, the PAKE being the authenticated way. The server
//!   gets the token's SHA-256 and the teams' ids with the answer (the grant), never the token nor the links.
//! - **The new device** enters the account and the teams of the grant at once with the token (`POST
//!   /v2/accounts/devices`), then sends its join request in each team. Its screen shows **six words**, drawn from the
//!   codes of all its requests ([`AccountCode`]); the screen of the device in the account shows the same six words once
//!   it read every request. One comparison admits it in every team (a commit « ses propres appareils » in each, which
//!   the roster's rules let a member make); different words refuse them all (SR2-08).
//! - **No right before the words** (ESC-909): the device that entered waits on the server, which serves it nothing but
//!   its request to enter; [`admit`], once every team's commit is made, lifts that. Words that differ, a code given up,
//!   a time over: [`give_up`] takes the device out of the account, by the hash of the token alone, which the app keeps
//!   until it is done. A server that does not make a device wait gets none.
//! - **Retirer un appareil**: the server first (the device is revoked, every membership ends, its sessions close, each
//!   team hears it), then a commit in each team takes it out of the group, and the epoch's keys turn.
//!
//! What the server learns: the PAKE's messages, a sealed answer, the token's hash and the teams' ids; that two devices
//! are of one account, which it knew already (§3.4). No new primitive: SPAKE2, XChaCha20-Poly1305, SHA-256 (§17).

use std::time::Duration;

use escouade_team_crypto::invite::{AdmissionCode, InviteLink};
use escouade_team_crypto::{Admission, DeviceId};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use spake2::{Ed25519Group, Identity, Spake2};
use zeroize::Zeroizing;

use crate::client::{self, ClientError, ServerSession, Transport};
use crate::keychain::ServerKeys;
use crate::pairing::{confirmation, open, seal, PairCode};
use crate::team::{Setup, Team};
use crate::wire::AccountDeviceAdded;
use crate::Error;

/// The identities of the account's PAKE: never those of a team's pairing (`pairing.rs`).
const SIDE_A: &[u8] = b"escouade/account-pair/v1/device-in-the-account";
const SIDE_B: &[u8] = b"escouade/account-pair/v1/new-device";

/// How long after its code is shown a device may still be admitted: past it, the pairing is given up. Less than what the
/// server lets a device wait (30 minutes from its entry).
pub const ADMISSION_SECS: u64 = 20 * 60;

/// What the gift says of its form.
const GIFT_VERSION: u32 = 1;

/// A server's own certificate pinned (§4.5), as the gift carries it: the origin (`host:port`), the SHA-256 of its key,
/// the server's id and its kind (`team`, `run`). The app maps it to its pins (`escouade_cert::Pin`).
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ServerPin {
    pub origin: String,
    #[serde(with = "hex::serde")]
    pub fingerprint: [u8; 32],
    #[serde(with = "hex::serde")]
    pub server: [u8; 16],
    pub kind: String,
}

/// A team of the account, and the invitation of one's own device to it.
#[derive(Clone, Serialize, Deserialize)]
pub struct GiftTeam {
    #[serde(with = "hex::serde")]
    pub team: [u8; 16],
    pub link: String,
    /// The name the device in the account gives the team (a name of this person's, never the server's).
    #[serde(default)]
    pub name: String,
}

/// The answer of an account's slot, opened by the new device alone.
#[derive(Clone, Serialize, Deserialize)]
pub struct Gift {
    pub version: u32,
    /// The token of the grant, for `POST /v2/accounts/devices`.
    pub token: String,
    pub teams: Vec<GiftTeam>,
    pub pins: Vec<ServerPin>,
}

impl std::fmt::Debug for Gift {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "Gift({} teams, {} pins, token …)",
            self.teams.len(),
            self.pins.len()
        )
    }
}

/// The account's six words: the SHA-256 of the codes of the requests of every team (each team's [`AdmissionCode`]),
/// sorted by team. Both screens compute them, each from what it holds.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountCode(pub [u8; 32]);

impl AccountCode {
    pub fn of(parts: &[([u8; 16], AdmissionCode)]) -> AccountCode {
        let mut parts = parts.to_vec();
        parts.sort_by_key(|p| p.0);
        let mut h = Sha256::new();
        h.update(b"escouade/account-admission/v1\0");
        h.update((parts.len() as u32).to_be_bytes());
        for (team, code) in &parts {
            h.update(team);
            h.update(code.0);
        }
        AccountCode(h.finalize().into())
    }

    /// Six words of the BIP-39 English list, as a team's admission code.
    pub fn words(&self) -> [&'static str; 6] {
        AdmissionCode(self.0).words()
    }

    pub fn matches_words(&self, words: &str) -> bool {
        AdmissionCode(self.0).matches_words(words)
    }
}

/// Where an account's pairing is, on the device in the account.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AccountPairState {
    /// The code is shown; no try yet.
    Waiting,
    /// The answer went: the new device enters; its requests come, then the six words.
    Sent,
    /// A wrong code was typed: the slot is closed, a new code is needed.
    WrongCode,
}

/// An account's pairing under way, on the device in the account.
pub struct AccountPairing {
    pub code: PairCode,
    /// Seconds since the epoch.
    pub expires_at: u64,
    spake: Option<Spake2<Ed25519Group>>,
    pub state: AccountPairState,
    /// The token the new device will enter with, drawn with the code: its hash is known before anything is sent.
    token: Zeroizing<String>,
    /// Its SHA-256: what [`admit`] and [`give_up`] name the new device by.
    pub grant: [u8; 32],
    /// The invitations made for the new device: (team, invitation).
    pub invitations: Vec<([u8; 16], [u8; 16])>,
}

impl std::fmt::Debug for AccountPairing {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "AccountPairing({:?}, {:?})", self.code, self.state)
    }
}

fn gone(e: ClientError) -> Error {
    match e.code() {
        Some("pair_gone") => Error::CodeGone,
        Some("pair_tried") => Error::CodeTried,
        _ => Error::Client(e),
    }
}

impl AccountPairing {
    /// Shows a code for a new device of the account: the PAKE's first message on the server's relay.
    pub async fn start(session: &ServerSession, now: u64) -> Result<AccountPairing, Error> {
        let mut code = PairCode::new("");
        let (spake, message) = Spake2::<Ed25519Group>::start_a(
            &code.password(),
            &Identity::new(SIDE_A),
            &Identity::new(SIDE_B),
        );
        let opened = session.account_pair_open(&message).await?;
        code.slot = opened.slot;
        if !opened.pending {
            let _ = session.account_pair_close(&code.slot).await;
            return Err(Error::Client(ClientError::NotServed));
        }
        let token = Zeroizing::new(hex::encode(crate::team::random::<16>()));
        Ok(AccountPairing {
            code,
            expires_at: now.saturating_add(opened.expires_in),
            spake: Some(spake),
            state: AccountPairState::Waiting,
            grant: Sha256::digest(token.as_bytes()).into(),
            token,
            invitations: Vec::new(),
        })
    }

    /// One step: reads the new device's try; on a wrong code, closes the slot; on the right one, makes an invitation
    /// of one's own device in each of `teams` (named as `names` says) and sends the gift (with `pins`) and the grant.
    pub async fn step(
        &mut self,
        session: &ServerSession,
        teams: &mut [&mut Team],
        names: &[([u8; 16], String)],
        pins: &[ServerPin],
        now: u64,
    ) -> Result<AccountPairState, Error> {
        if self.state != AccountPairState::Waiting {
            return Ok(self.state.clone());
        }
        let tried = session
            .account_pair_tried(&self.code.slot)
            .await
            .map_err(gone)?;
        let Some(tried) = tried else {
            return Ok(AccountPairState::Waiting);
        };
        let key = self
            .spake
            .take()
            .and_then(|s| s.finish(&tried.message).ok())
            .map(Zeroizing::new)
            .filter(|k| confirmation(k).as_slice() == tried.confirm);
        let Some(key) = key else {
            let _ = session.account_pair_close(&self.code.slot).await;
            self.state = AccountPairState::WrongCode;
            return Ok(AccountPairState::WrongCode);
        };
        let mut gift_teams = Vec::new();
        let mut ids = Vec::new();
        for team in teams.iter_mut() {
            if !team.is_in() || team.is_service() {
                continue;
            }
            let link = team.invite_by_account(now)?;
            self.invitations.push((team.id(), link.id));
            ids.push(team.id());
            gift_teams.push(GiftTeam {
                team: team.id(),
                link: link.to_url(),
                name: names
                    .iter()
                    .find(|(id, _)| *id == team.id())
                    .map(|(_, n)| n.clone())
                    .unwrap_or_default(),
            });
        }
        let gift = Gift {
            version: GIFT_VERSION,
            token: self.token.to_string(),
            teams: gift_teams,
            pins: pins.to_vec(),
        };
        let plain =
            Zeroizing::new(serde_json::to_vec(&gift).map_err(|e| Error::Encoding(e.to_string()))?);
        let sealed = seal(&key, &self.code.slot, &plain);
        session
            .account_pair_answer(&self.code.slot, sealed, self.grant, &ids)
            .await
            .map_err(gone)?;
        self.state = AccountPairState::Sent;
        Ok(AccountPairState::Sent)
    }

    /// Gives up the code: the slot is closed.
    pub async fn cancel(&self, session: &ServerSession) {
        if self.state == AccountPairState::Waiting {
            let _ = session.account_pair_close(&self.code.slot).await;
        }
    }
}

/// The new device's requests, read on the device in the account: every team's, checked, and the account's six words.
#[derive(Clone, Debug)]
pub struct AccountAdmission {
    pub code: AccountCode,
    /// (team, its admission).
    pub teams: Vec<([u8; 16], Admission)>,
}

/// The session of this device's account on `setup`'s server: None when it holds no key for that server.
pub fn session(setup: &Setup) -> Result<Option<std::sync::Arc<ServerSession>>, Error> {
    let Some(keys) = setup.vault.server_keys(&setup.server)? else {
        return Ok(None);
    };
    Ok(Some(setup.servers.session(
        &setup.server,
        setup.transport.clone(),
        keys.device,
        ed25519_dalek::SigningKey::from_bytes(&keys.auth),
    )))
}

/// The admission of `invitations`, once each team's request came (each read by [`Team::sync`]); None before.
pub fn admission(
    invitations: &[([u8; 16], [u8; 16])],
    teams: &[&Team],
    now: u64,
) -> Option<AccountAdmission> {
    if invitations.is_empty() {
        return None;
    }
    let mut found = Vec::new();
    for (team_id, invitation) in invitations {
        let team = teams.iter().find(|t| t.id() == *team_id)?;
        let a = team
            .admissions(now)
            .into_iter()
            .find(|a| a.invitation == *invitation)?;
        found.push((*team_id, a));
    }
    let code = AccountCode::of(&found.iter().map(|(t, a)| (*t, a.code)).collect::<Vec<_>>());
    Some(AccountAdmission { code, teams: found })
}

/// The person confirmed the six words were those of the new device's screen: admitted in every team (a commit in
/// each), then on the server, where it had no right until here. Other words:
/// [`crate::crypto::InvitationError::CodeMismatch`], nothing admitted (then [`refuse`] and [`give_up`]). Cut short, it
/// is done again: a team that took the device already is passed over.
pub async fn admit(
    session: &ServerSession,
    grant: &[u8; 32],
    admission: &AccountAdmission,
    words: &str,
    teams: &mut [&mut Team],
    now: u64,
) -> Result<(), Error> {
    if !admission.code.matches_words(words) {
        return Err(crate::CryptoError::Invitation(
            escouade_team_crypto::InvitationError::CodeMismatch,
        )
        .into());
    }
    for (team_id, a) in &admission.teams {
        let team = teams
            .iter_mut()
            .find(|t| t.id() == *team_id)
            .ok_or_else(|| Error::Refused("a team of the account is no longer here".into()))?;
        if team.has_device(a.joiner.device)? {
            continue;
        }
        let own = a.code.words().join(" ");
        team.admit_invitation(a.invitation, &own, now).await?;
    }
    if !session.account_entry_admit(grant).await? {
        return Err(Error::DeviceTooLate);
    }
    Ok(())
}

/// Gives up a device being added (ESC-909): the words differed, the window was closed, the time is over. Its
/// `invitations` are dropped here first, whatever the server; then the server takes the device out of the account, or
/// out of reach when it had not entered; then a commit takes it out of a group an admission cut short had put it in. An
/// error: it is still to do, and done again without harm.
pub async fn give_up(
    session: &ServerSession,
    grant: &[u8; 32],
    invitations: &[([u8; 16], [u8; 16])],
    teams: &mut [&mut Team],
) -> Result<(), Error> {
    for (team_id, invitation) in invitations {
        if let Some(team) = teams.iter_mut().find(|t| t.id() == *team_id) {
            team.drop_invitation(*invitation)?;
        }
    }
    // The id the server knows it by, never the one its request claims.
    let Some(device) = session.account_entry_revoke(grant).await? else {
        return Ok(());
    };
    for team in teams.iter_mut() {
        if team.has_device(DeviceId(device))? {
            team.remove_account_device(DeviceId(device)).await?;
        }
    }
    Ok(())
}

/// The six words differed: every invitation of the pairing is cancelled, its requests dropped, the administrators
/// told (`Team::refuse`, SR2-08). The device itself is then taken out of the account by [`give_up`].
pub async fn refuse(
    invitations: &[([u8; 16], [u8; 16])],
    teams: &mut [&mut Team],
    now: u64,
) -> Result<(), Error> {
    let mut failed = None;
    for (team_id, invitation) in invitations {
        if let Some(team) = teams.iter_mut().find(|t| t.id() == *team_id) {
            // Each is refused here whatever the network: an alert not sent waits in its team's outbox.
            if let Err(e) = team.refuse(*invitation, now).await {
                failed = Some(e);
            }
        }
    }
    failed.map_or(Ok(()), Err)
}

/// The new device: plays its one try with `code` on the server of `transport`, then waits up to `wait` for the
/// answer, and gives the gift it holds. A wrong code: [`Error::WrongCode`]; a code that had its try: [`Error::CodeTried`].
pub async fn fetch_gift(
    transport: &dyn Transport,
    code: &PairCode,
    wait: Duration,
) -> Result<Gift, Error> {
    let first = client::pair_message(transport, &code.slot)
        .await
        .map_err(gone)?;
    let (spake, message) = Spake2::<Ed25519Group>::start_b(
        &code.password(),
        &Identity::new(SIDE_A),
        &Identity::new(SIDE_B),
    );
    let key = Zeroizing::new(spake.finish(&first).map_err(|_| Error::WrongCode)?);
    let token = client::pair_try(transport, &code.slot, message, confirmation(&key).to_vec())
        .await
        .map_err(gone)?;
    let until = std::time::Instant::now() + wait;
    loop {
        match client::pair_take(transport, &code.slot, &token).await {
            Ok(Some(sealed)) => {
                let plain = open(&key, &code.slot, &sealed)?;
                let gift: Gift = serde_json::from_slice(&plain).map_err(|_| Error::WrongCode)?;
                if gift.version != GIFT_VERSION {
                    return Err(Error::Refused(
                        "the other device runs another version of Escouade: update both".into(),
                    ));
                }
                return Ok(gift);
            }
            Ok(None) => {}
            Err(e) if e.code() == Some("pair_gone") => return Err(Error::WrongCode),
            Err(e) => return Err(Error::Client(e)),
        }
        if std::time::Instant::now() >= until {
            return Err(Error::Refused(
                "the other device did not answer in time: is Escouade open on it?".into(),
            ));
        }
        tokio::time::sleep(Duration::from_millis(300)).await;
    }
}

/// The new device enters the account on `setup`'s server with the gift's token, then sends its request in each team
/// of the gift the server put it in. Its keys for the server are kept, as the account's. A device that has an account
/// on that server already is refused: it is the other device that is added to this one's.
pub async fn enter(setup: &Setup, gift: &Gift) -> Result<(AccountDeviceAdded, Vec<Team>), Error> {
    if setup.vault.server_keys(&setup.server)?.is_some() {
        return Err(Error::Refused(
            "this device has an account on this server already".into(),
        ));
    }
    let key = ed25519_dalek::SigningKey::from_bytes(&crate::team::random::<32>());
    let added = ServerSession::account_enter(&*setup.transport, &gift.token, &key).await?;
    let id16 = |b: &[u8]| -> Result<[u8; 16], Error> {
        b.try_into()
            .map_err(|_| Error::Server("an id is 16 bytes".into()))
    };
    setup.vault.put_server_keys(
        &setup.server,
        &ServerKeys {
            account: id16(&added.account)?,
            device: id16(&added.device)?,
            auth: key.to_bytes(),
        },
    )?;
    let mut teams = Vec::new();
    for t in &gift.teams {
        if !added.teams.iter().any(|i| i.team == t.team) {
            log::info!(
                "team: a team of the gift the server did not put this device in: passed over"
            );
            continue;
        }
        let link = InviteLink::parse(&t.link)?;
        teams.push(Team::join_by_account(setup.clone(), t.team, &link).await?);
    }
    Ok((added, teams))
}

/// The six words of the new device's requests, to show: None while a team has none.
pub fn waiting_code(teams: &[&Team]) -> Option<AccountCode> {
    let mut parts = Vec::new();
    for t in teams {
        parts.push((t.id(), t.join_code()?));
    }
    (!parts.is_empty()).then(|| AccountCode::of(&parts))
}

/// Takes a device out of the account: the server first (revoked, out of every team, its sessions closed), then a
/// commit in each of `teams` it was in. Answers how many teams' groups it was taken out of.
pub async fn remove_device(
    session: &ServerSession,
    device: [u8; 16],
    teams: &mut [&mut Team],
) -> Result<usize, Error> {
    if !session.account_revoke(&device).await? {
        log::info!("team: the server knew this device revoked already; the commits take it out");
    }
    let mut removed = 0;
    for team in teams.iter_mut() {
        if team
            .remove_account_device(DeviceId(device))
            .await?
            .is_some()
        {
            removed += 1;
        }
    }
    Ok(removed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_account_words_are_those_of_every_team_whatever_their_order() {
        let a = ([1u8; 16], AdmissionCode([7; 32]));
        let b = ([2u8; 16], AdmissionCode([8; 32]));
        let one = AccountCode::of(&[a, b]);
        assert_eq!(one, AccountCode::of(&[b, a]));
        assert_ne!(one, AccountCode::of(&[a]));
        assert_ne!(one, AccountCode::of(&[a, (b.0, AdmissionCode([9; 32]))]));
        let words = one.words().join(" ");
        assert!(one.matches_words(&words.to_uppercase()));
        assert!(!AccountCode::of(&[a]).matches_words(&words));
    }

    #[test]
    fn a_gift_says_nothing_of_its_token_in_a_log() {
        let gift = Gift {
            version: GIFT_VERSION,
            token: "0123456789abcdef".into(),
            teams: vec![GiftTeam {
                team: [1; 16],
                link: "escouade://team/join/x".into(),
                name: String::new(),
            }],
            pins: Vec::new(),
        };
        let said = format!("{gift:?}");
        assert!(!said.contains("0123456789abcdef") && !said.contains("escouade://"));
    }
}
