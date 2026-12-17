//! The requests to enter a team by its code (MT-6, `docs/TEAM-MULTI.md` §6.4 to §6.6, §7.3).
//!
//! The server keeps a request for seven days and lets no one in. It reads the lookup of the code it names, and nothing
//! else: the name and the message are sealed to the administrators, the KeyPackage and the MAC are for their devices to
//! check. An administrator's device answers it: refused, or let in by a commit, a Welcome and a membership that the
//! base takes together or not at all.

use axum::extract::{Path, State};
use axum::http::StatusCode;
use serde::Deserialize;

use crate::api::wire::*;
use crate::api::{path_id, store_problem};
use crate::auth::{Authed, Signed};
use crate::db::{Accepted, Entrance, NewRequest, RequestBounds, Role, StoreError, REQUEST_SECS};
use crate::live::Event;
use crate::metrics::Metrics;
use crate::transport::{Cbor, Problem};
use crate::util::{now, Id};
use crate::{ClientIp, Shared};

/// The largest request, its parts together (§9).
pub const MAX_REQUEST: usize = 16 << 10;

#[derive(Deserialize)]
pub struct InTeam {
    team: String,
}

#[derive(Deserialize)]
pub struct InRequest {
    request: String,
}

#[derive(Deserialize)]
pub struct InTeamRequest {
    team: String,
    request: String,
}

/// `POST /v2/accounts` (M2-A): an account and its first device, for someone who holds a code in force. Another lookup:
/// the same 404 as the card's, and nothing is made. Five an hour by address (§9, 429 `accounts_rate`).
pub async fn account_new(
    State(app): State<Shared>,
    ClientIp(ip): ClientIp,
    Cbor(req): Cbor<AccountAsk>,
) -> Result<Cbor<AccountMade>, Problem> {
    let public_key: [u8; 32] = req
        .public_key
        .as_slice()
        .try_into()
        .ok()
        .filter(|k| ed25519_dalek::VerifyingKey::from_bytes(k).is_ok())
        .ok_or_else(|| Problem::bad_request("bad_key", "the public key is not an Ed25519 key"))?;
    let lookup: [u8; 16] = req
        .lookup
        .as_slice()
        .try_into()
        .map_err(|_| Problem::not_found())?;
    let now = now();
    if app
        .store
        .code_by_lookup(lookup, now)
        .await
        .map_err(store_problem)?
        .is_none()
    {
        return Err(Problem::not_found());
    }
    let taken = app.one_account(ip)?;
    let made = match app.store.create_account(public_key, now).await {
        Ok(made) => made,
        Err(e) => {
            taken.unused();
            return Err(store_problem(e));
        }
    };
    app.audit.account_created(&made.id, &made.account, ip);
    Ok(Cbor(AccountMade {
        account: made.account.to_vec(),
        device: made.id.to_vec(),
    }))
}

/// `POST /v2/teams/{t}/requests`: a request to enter `{t}`, by a device that is not in it. The lookup must be the one
/// of the code of `{t}` in force: that of another team's code, or of no code, is answered 404 as a team that does not
/// exist. One per account: it takes the place of the one before. Bounded (§9, 429): ten an hour by address
/// (`requests_rate`), three waiting by account (`requests_waiting`), fifty waiting by team (`team_requests_full`).
pub async fn ask(
    State(app): State<Shared>,
    signed: Signed,
    Path(InTeam { team }): Path<InTeam>,
    Cbor(req): Cbor<RequestPost>,
) -> Result<Cbor<RequestKept>, Problem> {
    let team = path_id(&team)?;
    let size = req.key_package.len() + req.intro.len() + req.mac.len();
    if size > MAX_REQUEST {
        return Err(Problem::too_large(MAX_REQUEST));
    }
    if req.key_package.is_empty() || req.intro.is_empty() || req.mac.len() != 32 {
        return Err(Problem::bad_request(
            "empty",
            "a request comes with its KeyPackage, its presentation and its MAC",
        ));
    }
    let id: Id = req
        .id
        .as_slice()
        .try_into()
        .map_err(|_| Problem::bad_request("bad_id", "an id is 16 bytes"))?;
    let lookup: [u8; 16] = req
        .lookup
        .as_slice()
        .try_into()
        .map_err(|_| Problem::not_found())?;
    // Said to the holder of the team's code alone; the base checks the lookup again as it keeps the request.
    let of = app
        .store
        .code_by_lookup(lookup, now())
        .await
        .map_err(store_problem)?;
    if of.is_none_or(|(t, _)| t != team) {
        Metrics::inc(&app.metrics.refused_access);
        return Err(Problem::not_found());
    }
    if app.server.is_suspended(&team) {
        return Err(Problem::new(
            StatusCode::FORBIDDEN,
            "suspended",
            "this team is suspended by the server's operator",
        ));
    }
    let quotas = app.quotas_for(&team).await?;
    let taken = app.one_request(signed.ip)?;
    let asked_at = now();
    let kept = app
        .store
        .put_request(
            team,
            signed.device.account,
            signed.device.id,
            NewRequest {
                id,
                lookup,
                generation: req.gen,
                key_package: req.key_package,
                intro: req.intro,
                mac: req.mac,
            },
            asked_at,
            RequestBounds {
                quotas,
                per_account: app.limits.requests_per_account,
                per_team: app.limits.requests_per_team,
            },
        )
        .await;
    let at = match kept {
        Ok(at) => {
            // The same request again, its first answer lost: it counted already.
            if at < asked_at {
                taken.unused();
            }
            at
        }
        Err(e) => {
            taken.unused();
            if matches!(e, StoreError::AccountWaits(_) | StoreError::TeamWaits(_)) {
                Metrics::inc(&app.metrics.rate_limited);
            }
            return Err(store_problem(e));
        }
    };
    app.audit.join_requested(
        crate::audit::By {
            team,
            device: signed.device.id,
            ip: signed.ip,
        },
        &id,
    );
    app.hub.publish(&team, Event::Request);
    Ok(Cbor(RequestKept {
        at,
        expires: at + REQUEST_SECS,
    }))
}

fn admins_only(authed: &Authed) -> Result<(), Problem> {
    if authed.is_admin() {
        Ok(())
    } else {
        Err(Problem::forbidden(
            "only an administrator answers the requests to enter",
        ))
    }
}

/// `GET /v2/teams/{t}/requests`, an administrator's: the requests that wait.
pub async fn list(
    State(app): State<Shared>,
    authed: Authed,
) -> Result<Cbor<WaitingRequests>, Problem> {
    admins_only(&authed)?;
    let requests = app
        .store
        .requests(authed.device.team, now())
        .await
        .map_err(store_problem)?;
    Ok(Cbor(WaitingRequests {
        requests: requests
            .into_iter()
            .map(|r| WaitingRequest {
                id: r.id.to_vec(),
                device: r.device.to_vec(),
                gen: r.generation,
                key_package: r.key_package,
                intro: r.intro,
                mac: r.mac,
                at: r.at,
                known: r.known,
            })
            .collect(),
    }))
}

/// `POST /v2/teams/{t}/requests/{r}/accept`, an administrator's: the commit, the Welcome and the membership in one
/// transaction of the base (§6.6). An epoch taken, a request answered meanwhile: nothing of it stays. The same entry
/// again, by the device that sent it: answered as the first time (SR7-01), nothing written, published nor audited.
pub async fn accept(
    State(app): State<Shared>,
    authed: Authed,
    Path(InRequest { request }): Path<InRequest>,
    Cbor(req): Cbor<RequestAccept>,
) -> Result<Cbor<RequestAccepted>, Problem> {
    admins_only(&authed)?;
    let request = path_id(&request)?;
    for payload in [&req.commit, &req.welcome] {
        if payload.is_empty() {
            return Err(Problem::bad_request("empty", "an entry carries bytes"));
        }
        if payload.len() > app.limits.max_entry {
            return Err(Problem::too_large(app.limits.max_entry));
        }
    }
    if req.role == Role::Service {
        return Err(Problem::bad_request(
            "bad_role",
            "a team code lets a person in: an administrator or a member",
        ));
    }
    let team = authed.device.team;
    let role = req.role;
    let accepted = app
        .store
        .accept_request(
            team,
            request,
            Entrance {
                by: authed.device.id,
                epoch: req.epoch,
                commit: req.commit,
                welcome: req.welcome,
                role,
            },
            now(),
            app.quotas_for(&team).await?,
            app.page(None),
        )
        .await
        .map_err(|e| {
            if matches!(e, StoreError::EpochTaken { .. }) {
                Metrics::inc(&app.metrics.epoch_conflicts);
            }
            store_problem(e)
        })?;
    let (device, commit, welcome) = match accepted {
        Accepted::Now(device, commit, welcome) => (device, commit, welcome),
        // Its first answer was lost (SR7-01): all of it was done then.
        Accepted::Already { commit, welcome } => {
            return Ok(Cbor(RequestAccepted { commit, welcome }))
        }
    };
    app.audit
        .join_accepted(authed.by(), &request, &device, role);
    let epoch = commit.epoch.unwrap_or(req.epoch);
    // The newcomer's live connection listens to its team before the two entries leave, then hears its answer.
    app.hub.joined(&device, team);
    for (entry, epoch) in [(commit.clone(), epoch), (welcome.clone(), epoch + 1)] {
        app.audit
            .written(authed.by(), crate::db::Stream::Team, &entry, epoch);
        Metrics::inc(&app.metrics.team_entries);
        app.metrics.entry_bytes.fetch_add(
            entry.payload.len() as u64,
            std::sync::atomic::Ordering::Relaxed,
        );
        app.hub.publish(&team, Event::Team(entry));
    }
    app.hub.publish(&team, Event::Request);
    app.hub.answered(&device, team);
    Ok(Cbor(RequestAccepted {
        commit: commit.seq,
        welcome: welcome.seq,
    }))
}

/// `POST /v2/teams/{t}/requests/{r}/refuse`, an administrator's: refused, its account blocked besides when asked. Their
/// device says so itself of a request that does not prove the code (`mac_failed`): the audit keeps the difference.
pub async fn refuse(
    State(app): State<Shared>,
    authed: Authed,
    Path(InRequest { request }): Path<InRequest>,
    Cbor(req): Cbor<RequestRefuse>,
) -> Result<StatusCode, Problem> {
    admins_only(&authed)?;
    let request = path_id(&request)?;
    let team = authed.device.team;
    let (account, device) = app
        .store
        .refuse_request(team, request, req.block, now())
        .await
        .map_err(store_problem)?
        .ok_or_else(|| store_problem(StoreError::NoRequest))?;
    app.audit.join_refused(
        authed.by(),
        &request,
        &device,
        req.mac_failed,
        req.block.then_some(&account),
    );
    app.hub.publish(&team, Event::Request);
    app.hub.answered(&device, team);
    Ok(StatusCode::NO_CONTENT)
}

/// `DELETE /v2/teams/{t}/requests/{r}`: « Annuler la demande », by the device that asked. Any other device: 404, as for
/// a request that does not exist.
pub async fn cancel(
    State(app): State<Shared>,
    signed: Signed,
    Path(InTeamRequest { team, request }): Path<InTeamRequest>,
) -> Result<StatusCode, Problem> {
    let (team, request) = (path_id(&team)?, path_id(&request)?);
    if !app
        .store
        .cancel_request(team, request, signed.device.id)
        .await
        .map_err(store_problem)?
    {
        Metrics::inc(&app.metrics.refused_access);
        return Err(Problem::not_found());
    }
    app.hub.publish(&team, Event::Request);
    Ok(StatusCode::NO_CONTENT)
}
