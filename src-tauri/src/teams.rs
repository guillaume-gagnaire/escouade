//! The team server's client in the app (TS-3, `docs/TEAM-SERVER.md` §3.3 to §3.5 and §3.7): the first time the app
//! speaks to a team server. `escouade-team` does the work; this module gives it what is the app's:
//!
//! - **the keychain**: the app's `SecretStore` (Windows' Credential Manager, macOS' Keychain), each name under a prefix
//!   of this data folder (`teams/device.id`), so two data folders of one machine (two users, the end-to-end tests)
//!   never share a team's keys; without a keychain, the files the crate falls back to, in `teams/secrets`;
//! - **the network**: the app's HTTP client (`tls::app_builder`: its proxy, its authorities), and the same proxy and
//!   TLS for the live connection (`tls::proxy_for`, `tls::config`);
//! - **the folder** `teams` of the data: each team's state, and `teams.json`, what the window lists (a name, the
//!   server, whether the recovery words were confirmed, the alarm);
//! - the **commands** of the screens (`commands.rs`, `team_*`), and a **watch** that reads each team's stream and does
//!   what an online device does for the others (`Team::serve`: list the requests of its invitations, register a
//!   member's token, keep the server's roles in step with the roster, read the second uses of an invitation).
//!
//! **No admission without the six words** (SR2-08). The watch lets no one in: each request of this device's
//! invitations is shown with its six words ([`AdmissionView`]), the invitee's screen shows its own
//! ([`TeamView::join_words`]), and only « Les mots sont les mêmes » on this desktop (`team_admit`, refused at a
//! distance) admits it, with the words shown; « Les mots diffèrent » (`team_refuse`) cancels the invitation.
//!
//! **The alarm.** A fork, a rollback, a rewritten entry: the server shows what it should not. The team is then
//! stopped on this device: nothing more is read nor sent (no invitation, no admission, no new device, no new recovery
//! key), and the window says « Le serveur montre deux versions de l'équipe : contacte un administrateur », with the
//! six words of the head to compare, « Réessayer » (a reading that passes lifts it) and « Retirer l'équipe de cet
//! appareil ».
//!
//! Nothing of it is shown in the spaces nor in the team's settings: that is TS-4.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;

use escouade_team::crypto::invite::{InvitationError, InviteLink, DEFAULT_LIFETIME};
use escouade_team::crypto::EscrowTeamHalf;
use escouade_team::crypto::{MemberId, Purpose, RecoveryKey, Role};
use escouade_team::pairing::{PairCode, Pairing};
use escouade_team::team::{InvitationInfo, Invited, RefusalAlert, OWN_DEVICE_LIFETIME};
use escouade_team::{
    Alarm, ClientError, CryptoError, Error as TeamError, KeyPlace, Keychain, Options, PairState,
    Setup, Team, Transport, Vault,
};
use parking_lot::Mutex;
use serde::{Deserialize, Serialize};

use crate::i18n::Lang;
use crate::integrations::secrets::SecretStore;
use crate::model::Settings;

/// What the window says of a fork, everywhere it shows it.
pub const FORK: &str = "Le serveur montre deux versions de l’équipe : contacte un administrateur.";

/// How long a new device waits for the device in the team to answer its short code.
const PAIR_WAIT: Duration = Duration::from_secs(120);

/// The longest name of a team.
const MAX_NAME: usize = 80;

fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn random_hex<const N: usize>() -> String {
    let mut b = [0u8; N];
    getrandom::fill(&mut b).expect("the system gives randomness");
    hex::encode(b)
}

// === The keychain ===

/// The app's `SecretStore` as the crate's `Keychain`: each name under this data folder's prefix.
struct AppKeychain {
    store: Arc<dyn SecretStore>,
    prefix: String,
}

impl AppKeychain {
    fn name(&self, name: &str) -> String {
        format!("{}{name}", self.prefix)
    }
}

impl Keychain for AppKeychain {
    fn get(&self, name: &str) -> Result<Option<String>, String> {
        self.store
            .get(&self.name(name))
            .map_err(|e| format!("{e:#}"))
    }

    fn set(&self, name: &str, secret: &str) -> Result<(), String> {
        self.store
            .set(&self.name(name), secret)
            .map_err(|e| format!("{e:#}"))
    }

    fn delete(&self, name: &str) -> Result<(), String> {
        self.store
            .delete(&self.name(name))
            .map_err(|e| format!("{e:#}"))
    }
}

// === Addresses and links ===

/// Whether `host` (a name or an address, a port or not) is this machine: the one place a server is reached in http.
pub fn is_loopback(host: &str) -> bool {
    let bare = host
        .rsplit_once(':')
        .filter(|(h, p)| {
            !h.is_empty() && p.chars().all(|c| c.is_ascii_digit()) && !h.ends_with(':')
        })
        .map_or(host, |(h, _)| h)
        .trim_start_matches('[')
        .trim_end_matches(']');
    bare.eq_ignore_ascii_case("localhost")
        || bare
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

/// The base of the server (`https://team.acme.fr`, `http://127.0.0.1:8443`) and its host as the links name it
/// (`team.acme.fr`, `127.0.0.1:8443`), from what was typed: an address with its scheme or not, never a path. http is
/// for this machine only.
pub fn address(typed: &str) -> Result<(String, String), String> {
    let typed = typed.trim().trim_end_matches('/');
    if typed.is_empty() {
        return Err("Donne l’adresse du serveur d’équipe (team.exemple.fr).".into());
    }
    let with_scheme = if typed.contains("://") {
        typed.to_string()
    } else {
        format!("https://{typed}")
    };
    let url = reqwest::Url::parse(&with_scheme)
        .map_err(|_| format!("« {typed} » n’est pas une adresse de serveur."))?;
    let host = url
        .host_str()
        .ok_or_else(|| format!("« {typed} » n’est pas une adresse de serveur."))?;
    if url.path() != "/"
        || url.query().is_some()
        || url.fragment().is_some()
        || !url.username().is_empty()
        || url.password().is_some()
    {
        return Err("L’adresse du serveur s’écrit sans chemin : team.exemple.fr.".into());
    }
    let host = match url.port() {
        Some(p) => format!("{host}:{p}"),
        None => host.to_string(),
    };
    let base = match url.scheme() {
        "https" if is_loopback(&host) && !typed.starts_with("https://") => format!("http://{host}"),
        "https" => format!("https://{host}"),
        "http" if is_loopback(&host) => format!("http://{host}"),
        "http" => {
            return Err(
                "Un serveur d’équipe se joint en https (http seulement sur cette machine).".into(),
            )
        }
        other => {
            return Err(format!(
                "« {other}:// » : un serveur d’équipe se joint en https."
            ))
        }
    };
    Ok((base, host))
}

/// An invitation link as pasted or opened: `escouade://team/join/<server>/<id>#…` (SR2-08: it never passes through a
/// page of the server). The secret is after the `#`. A link of before (`https://<server>/join/<id>#…`, which opened
/// the server's page, whose script read the secret) is refused: its invitation lets no one in any more.
pub fn parse_link(text: &str) -> Result<InviteLink, String> {
    let text: String = text.trim().chars().filter(|c| !c.is_whitespace()).collect();
    InviteLink::parse(&text).map_err(|e| match e {
        CryptoError::Invitation(InvitationError::OldForm) => OLD_FORM.to_string(),
        _ => "Ce n’est pas un lien d’invitation d’équipe complet (escouade://team/join/…#s=…&t=…)."
            .to_string(),
    })
}

/// What the window says of a link of before (`https://…/join/…`).
pub const OLD_FORM: &str = "Ce lien d’invitation a l’ancienne forme (https://…/join/…) et ne sert plus : demande un nouveau lien à qui t’invite. Les liens d’Escouade commencent maintenant par escouade://.";

/// The QR code of a link, as SVG, dark on light whatever the theme (the cameras read it so).
pub fn qr_svg(text: &str) -> String {
    use qrcode::render::svg;
    match qrcode::QrCode::with_error_correction_level(text.as_bytes(), qrcode::EcLevel::M) {
        Ok(code) => code
            .render::<svg::Color>()
            .min_dimensions(220, 220)
            .quiet_zone(true)
            .dark_color(svg::Color("#000000"))
            .light_color(svg::Color("#ffffff"))
            .build(),
        Err(e) => {
            log::warn!("teams: no QR code: {e}");
            String::new()
        }
    }
}

/// The team keeps an administrator (TU-2): the journal refuses it on this device, the server too (`409 last_admin`).
const LAST_ADMIN: &str =
    "C’est le dernier administrateur de l’équipe : nomme d’abord quelqu’un d’autre administrateur.";

/// What the window says of an error of the team client, in French.
/// A creation the server refuses for want of a right (MT-7): said as what to do, never as a token to type.
fn create_refusal(e: &TeamError) -> Option<String> {
    match e {
        // The server's « bad_token » / « token_used » come back as an invitation's words: at a creation they mean the
        // account has no right to create here.
        TeamError::InvitationUnknown | TeamError::InvitationUsed => Some(CREATE_REFUSED.into()),
        // The ceilings of the server (M8, MT-4): the account's, then the server's own.
        TeamError::Client(c) if c.code() == Some("teams_per_account") => Some(TOO_MANY_MINE.into()),
        TeamError::Client(c) if c.code() == Some("max_teams") => Some(TOO_MANY_HERE.into()),
        TeamError::Client(c)
            if matches!(
                c.code(),
                Some("bad_token" | "token_used" | "forbidden" | "not_allowed")
            ) =>
        {
            Some(CREATE_REFUSED.into())
        }
        _ => None,
    }
}

/// The server does not let this account create a team (M1).
pub const CREATE_REFUSED: &str =
    "Ce serveur ne te laisse pas créer d’équipe : demande l’accès à son propriétaire, ou installe ton propre serveur.";

/// The account made as many teams there as the server lets it (M8, MT-4).
pub const TOO_MANY_MINE: &str =
    "Tu as déjà créé autant d’équipes que ce serveur le permet par compte : efface-en une, ou demande à son propriétaire de relever ce plafond.";

/// The server holds as many teams as it may (M8, MT-4).
pub const TOO_MANY_HERE: &str =
    "Ce serveur a atteint son nombre maximal d’équipes : demande à son propriétaire de relever ce plafond.";

/// What was typed to erase a team is not its name (MT-4).
pub const OTHER_NAME: &str = "Ce n’est pas le nom de l’équipe : tape-le exactement pour l’effacer.";

/// What an erasure the server refuses says (MT-4).
fn erase_refusal(e: &TeamError) -> String {
    match e {
        TeamError::Client(c) if c.code() == Some("forbidden") => {
            say(&TeamError::Crypto(CryptoError::NotAdmin))
        }
        TeamError::Client(c) if c.code() == Some("suspended") => {
            "Cette équipe est suspendue : seul le propriétaire du serveur peut l’effacer.".into()
        }
        e => say(e),
    }
}

/// When to try again: « dans 12 min ».
fn in_time(secs: u64, lang: Lang) -> String {
    let (n, unit) = match secs {
        0..=59 => return tr_in!(lang, "dans moins d’une minute", "in less than a minute"),
        60..=3599 => (secs.div_ceil(60), "min"),
        3600..=172_799 => (secs.div_ceil(3600), "h"),
        _ => {
            let n = secs.div_ceil(86_400);
            return tr_in!(lang, "dans {n} j", "in {n} d");
        }
    };
    tr_in!(lang, "dans {n} {unit}", "in {n} {unit}")
}

/// A bound of the server (MT-9, `docs/TEAM-MULTI.md` §9), by its code: what it stops and when to try again. The host
/// sets the numbers: none is said here.
pub(crate) fn bound_refusal(code: &str, retry_after: Option<u64>, lang: Lang) -> Option<String> {
    let when = match retry_after {
        Some(s) => in_time(s, lang),
        None => tr_in!(lang, "plus tard", "later"),
    };
    Some(match code {
        "accounts_rate" => tr_in!(
            lang,
            "Trop de nouveaux comptes depuis ton réseau sur ce serveur : réessaie {when}.",
            "Too many new accounts from your network on this server: try again {when}."
        ),
        "requests_rate" => tr_in!(
            lang,
            "Trop de demandes d’entrée depuis ton réseau sur ce serveur : réessaie {when}.",
            "Too many requests to join from your network on this server: try again {when}."
        ),
        "teams_rate" => tr_in!(
            lang,
            "Tu as créé trop d’équipes aujourd’hui sur ce serveur : réessaie {when}.",
            "You have created too many teams today on this server: try again {when}."
        ),
        "requests_waiting" => tr_in!(
            lang,
            "Trop de tes demandes attendent déjà une réponse sur ce serveur : annules-en une pour faire celle-ci.",
            "Too many of your requests are already waiting on this server: cancel one to make this one."
        ),
        "team_requests_full" => tr_in!(
            lang,
            "Trop de demandes en attente pour cette équipe : préviens un de ses administrateurs, puis réessaie.",
            "Too many requests are waiting for this team: tell one of its administrators, then try again."
        ),
        _ => return None,
    })
}

pub fn say(e: &TeamError) -> String {
    if e.alarm().is_some() {
        return FORK.into();
    }
    if let TeamError::Client(c) = e {
        let bound = c
            .code()
            .and_then(|code| bound_refusal(code, c.retry_after(), crate::i18n::ui()));
        if let Some(said) = bound {
            return said;
        }
    }
    match e {
        TeamError::InvitationUsed => {
            "Cette invitation a déjà servi : demande un nouveau lien à son administrateur, qui est prévenu.".into()
        }
        TeamError::InvitationUnknown => "Le serveur ne connaît pas cette invitation : elle a expiré, ou un administrateur ne l’a pas encore validée. Réessaie dans un moment, ou demande un nouveau lien.".into(),
        TeamError::WrongCode => "Le code ne correspond pas. Un code ne sert qu’à un essai : demandes-en un nouveau sur l’autre appareil.".into(),
        TeamError::CodeTried => "Ce code a déjà eu son essai : demandes-en un nouveau sur l’autre appareil.".into(),
        TeamError::CodeGone => "Ce code n’existe plus (10 minutes passées, ou il a servi) : demandes-en un nouveau.".into(),
        TeamError::StateMoved => "Le serveur montre maintenant un autre état de l’équipe : relis sa date et ses membres avant de la récupérer. Rien n’a été écrit.".into(),
        TeamError::NoRecoveryWrap => "Le serveur ne garde aucune enveloppe de secours signée par un administrateur de l’équipe pour ces mots. Une feuille de secours d’avant les six mots de l’équipe ne sert plus : imprimes-en une neuve depuis un appareil administrateur.".into(),
        TeamError::Crypto(CryptoError::OtherTeam) => "Ces six mots ne sont pas ceux de l’équipe : recopie-les depuis la feuille de secours, sous les 24 mots.".into(),
        TeamError::Crypto(CryptoError::Unanchored) => "Cette enveloppe de secours n’est pas signée par un administrateur de l’équipe : elle est écartée.".into(),
        TeamError::Crypto(CryptoError::Invitation(InvitationError::OldForm)) => OLD_FORM.into(),
        TeamError::Crypto(CryptoError::Invitation(InvitationError::CodeMismatch)) => "Ces six mots ne sont plus ceux de la demande : rien n’est admis. Relis les mots affichés et compare-les de nouveau avec l’invité.".into(),
        TeamError::Crypto(CryptoError::Invitation(InvitationError::Refused)) => "Cette invitation a été annulée : les six mots de sa demande différaient de ceux de l’invité. Fais une nouvelle invitation.".into(),
        TeamError::Crypto(CryptoError::Invitation(InvitationError::DeviceInTeam)) => tr!(
            "Cet appareil a déjà une place dans l’équipe. Retire-le d’abord dans Membres, puis invite-le de nouveau.",
            "This device already has a place in the team. Remove it first in Members, then invite it again."
        ),
        TeamError::Crypto(CryptoError::Words) => "Ces mots ne sont pas une clé de secours : vérifie-les (24 mots, dans l’ordre).".into(),
        TeamError::Crypto(CryptoError::NotAdmin) => "Seul un administrateur de l’équipe peut le faire.".into(),
        TeamError::Crypto(CryptoError::LastAdmin) => LAST_ADMIN.into(),
        TeamError::Client(c) if c.code() == Some("last_admin") => LAST_ADMIN.into(),
        TeamError::Crypto(CryptoError::Decrypt) => "Ces mots n’ouvrent pas la dernière clé de secours de l’équipe : est-ce la clé en vigueur ?".into(),
        TeamError::Client(ClientError::Net(m)) => format!("Le serveur d’équipe ne répond pas : {m}"),
        // Never followed (ESC-909): said, with where it sends.
        TeamError::Client(ClientError::Redirected(to)) if to.is_empty() => "Ce serveur d’équipe renvoie vers une autre adresse. Escouade ne suit pas les redirections d’un serveur : rien n’y a été envoyé.".into(),
        TeamError::Client(ClientError::Redirected(to)) => format!("Ce serveur d’équipe renvoie vers {to}. Escouade ne suit pas les redirections d’un serveur : rien n’y a été envoyé."),
        TeamError::DeviceTooLate => "Le temps de l’ajouter est passé : le serveur a sorti cet appareil de ton compte. Recommence avec un nouveau code.".into(),
        TeamError::Client(c) if c.code() == Some("pending") => "Cet appareil n’a encore aucun droit ici : compare d’abord les six mots sur ton autre appareil.".into(),
        TeamError::Client(c) if c.code() == Some("app_too_old") => "L’Escouade de ton autre appareil est trop ancienne pour ajouter un appareil : mets-la à jour.".into(),
        TeamError::TeamProtocol1 => escouade_team::TEAM_PROTOCOL_1.into(),
        // The entry by the team code (MT-6).
        TeamError::CodeUnknown => NO_SUCH_CODE.into(),
        TeamError::Crypto(CryptoError::NoChain) => tr!(
            "Cette équipe a été créée avec une version d’Escouade qui ne signait pas ses administrateurs : on n’y entre plus par un code. Ses membres et ses liens d’invitation continuent ; pour retrouver le code, crée une nouvelle équipe.",
            "This team was created with a version of Escouade that did not sign its administrators: no one enters it by a code any more. Its members and its invitation links go on; to have the code again, create a new team."
        ),
        TeamError::Crypto(CryptoError::StaleCard) => tr!(
            "La carte de ce code est périmée : aucun administrateur de l’équipe n’a ouvert Escouade depuis deux semaines, ou l’horloge de cet appareil est fausse. Préviens un administrateur, puis réessaie.",
            "The card of this code is out of date: no administrator of the team has opened Escouade for two weeks, or this device’s clock is wrong. Tell an administrator, then try again."
        ),
        TeamError::Crypto(CryptoError::Unrooted | CryptoError::CardAuthor) => tr!(
            "La carte de ce code n’est pas signée par un administrateur de l’équipe : rien n’a été envoyé. Préviens qui t’a donné le code.",
            "The card of this code is not signed by an administrator of the team: nothing was sent. Tell whoever gave you the code."
        ),
        TeamError::Crypto(CryptoError::OtherFounder) => tr!(
            "Ce serveur montre une autre équipe que celle de ton lien : rien n’a été envoyé. Préviens qui t’a donné le lien.",
            "This server shows another team than the one of your link: nothing was sent. Tell whoever gave you the link."
        ),
        TeamError::OwnCommit { .. } => tr!(
            "Cet appareil ne peut plus suivre l’équipe : elle a pris un changement qu’il avait envoyé puis abandonné. Demande à un administrateur de le retirer, puis reviens avec une nouvelle invitation.",
            "This device can no longer follow the team: it took a change this device had sent, then given up. Ask an administrator to remove it, then come back with a new invitation."
        ),
        TeamError::RoleNotInStep => tr!(
            "Le serveur ne te connaît pas encore comme administrateur : il l’apprend quand un autre administrateur ouvre Escouade. Réessaie dans un moment.",
            "The server does not know you as an administrator yet: it learns it when another administrator opens Escouade. Try again in a moment."
        ),
        TeamError::StillOnServer { devices } => {
            let n = *devices;
            if n > 1 {
                tr!(
                    "Le serveur garde encore {} de ses appareils dans l’équipe.",
                    "The server still keeps {} of their devices in the team.",
                    n
                )
            } else {
                tr!(
                    "Le serveur garde encore un de ses appareils dans l’équipe.",
                    "The server still keeps one of their devices in the team."
                )
            }
        }
        TeamError::AskerBlocked => "Cette équipe ne prend plus de demande de ton compte : un de ses administrateurs l’a bloqué.".into(),
        TeamError::AlreadyInTeam => "Cet appareil est déjà dans cette équipe, ou sa demande y attend.".into(),
        TeamError::RequestGone => "Cette demande n’attend plus : un autre administrateur y a répondu, ou elle a été annulée.".into(),
        TeamError::WordsNeeded => "Cette équipe vérifie chaque arrivée : retrouve d’abord les six mots de la personne.".into(),
        TeamError::Client(ClientError::SignInRefused | ClientError::NotInTeam) => "Le serveur refuse cet appareil : il a été retiré de l’équipe.".into(),
        // The protocols (ESC-856): the side to update, and a function of a newer server than this one, said as such.
        TeamError::Client(
            c @ (ClientError::ClientTooOld
            | ClientError::ServerTooOld
            | ClientError::ServerProtocol1
            | ClientError::NotServed),
        ) => c.to_string(),
        TeamError::Client(c) if c.code() == Some("rate_limited") => {
            "Trop de demandes à ce serveur d’équipe en peu de temps : réessaie dans une minute.".into()
        }
        TeamError::Client(c) if c.code() == Some("bad_token") || c.code() == Some("token_used") => {
            "Ce jeton n’est pas (ou plus) valable : il ne sert qu’une fois.".into()
        }
        e => e.to_string(),
    }
}

// === What the window shows ===

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AlarmView {
    /// `fork`, `rollback`, `rewritten` or `journal` (a project's operations played again, reordered, dropped, forged).
    pub kind: String,
    pub epoch: Option<u64>,
    /// Seconds since the epoch.
    pub at: u64,
}

impl AlarmView {
    fn of(alarm: Alarm) -> AlarmView {
        let (kind, epoch) = match alarm {
            Alarm::Fork { epoch } => ("fork", Some(epoch)),
            Alarm::Rollback => ("rollback", None),
            Alarm::Rewritten => ("rewritten", None),
            Alarm::Journal => ("journal", None),
        };
        AlarmView {
            kind: kind.into(),
            epoch,
            at: now(),
        }
    }
}

/// What this data folder keeps of a team, beside the crate's state (`teams.json`).
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Known {
    id: String,
    name: String,
    base: String,
    host: String,
    /// The six words of the team, as its link gave them (before the device is in) or as the group says.
    fingerprint: Vec<String>,
    recovery_confirmed: bool,
    alarm: Option<AlarmView>,
    last_error: Option<String>,
    /// The last version of the team's settings the member saw (« Voir » on the band, TS-13).
    settings_seen: Option<u64>,
    /// The name this device signs the team's settings with (« Claire Martin »).
    signer_name: String,
    /// When the team's server last answered this device (seconds, TS-15: « sans contact depuis N heures »).
    last_contact: Option<u64>,
    /// The names of those this device let in by the team code, and of the administrators of the card it entered by
    /// (MT-6), by member (hex): shown in Membres until one of their devices writes its name.
    arrived: team_requests::Arrived,
    /// The team protocol of its server when this device entered (MT-3): 2. Absent (0) on a team of protocol 1, which
    /// this Escouade no longer opens: the window says to remove it from this device, and nothing else.
    protocol: u32,
    /// The entry of a project's journal that raised the alarm (MT-10): what an administrator asks the operator to
    /// remove.
    blocking: Option<DropAsked>,
    /// What this device asked the server's operator to remove, that waits still.
    drops_asked: Vec<DropAsked>,
    /// `left` (« Quitter »), `erased` (« Effacer l'équipe », MT-4) or `removed` (taken out by an administrator, or the
    /// team erased by another: ESC-914): the team is over for this device, which reads it no more and keeps its copies
    /// until « Retirer de cet appareil ».
    ended: Option<String>,
    /// The removals this administrator's device asked for that are not ended (ESC-914).
    removing: Vec<team_removal::Removing>,
}

/// An entry of a stream, named to the server's operator: a project's (hex), or the team's own (None).
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
struct DropAsked {
    project: Option<String>,
    seq: u64,
}

/// The entry that blocks the team on this device, as an administrator is shown it (MT-10).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BlockingEntryView {
    /// The project's stream, hex; None for the team's.
    pub project: Option<String>,
    pub seq: u64,
    /// The operator was asked to remove it, and has not answered.
    pub asked: bool,
}

/// The team protocol of a team this device enters now.
const TEAM_PROTOCOL: u32 = 2;

impl Known {
    /// A team of protocol 1, left on this device by an Escouade of before MT-3.
    fn legacy(&self) -> bool {
        self.protocol < TEAM_PROTOCOL
    }

    /// What entering again a team that is over here answers: its copies go by a gesture of their own.
    fn over_first(&self) -> Option<String> {
        let over = self.over()?;
        Some(tr!(
            "{} Fais d’abord « Retirer de cet appareil », puis reprends ton lien ou ton code.",
            "{} First choose “Remove from this device”, then use your link or your code again.",
            over
        ))
    }

    /// What a gesture on a team that is over answers.
    fn over(&self) -> Option<String> {
        Some(match self.ended.as_deref()? {
            "erased" => format!("L’équipe « {} » est effacée de son serveur.", self.name),
            "removed" => tr!(
                "Tu ne fais plus partie de l’équipe « {} ».",
                "You are no longer in the team “{}”.",
                self.name
            ),
            _ => format!("Tu as quitté l’équipe « {} ».", self.name),
        })
    }
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InvitationView {
    pub id: String,
    /// `member` (a new member) or `device` (another device of a member).
    pub kind: String,
    pub role: Option<String>,
    pub expires_at: u64,
    pub used: bool,
    pub ready: bool,
    pub reused_at: Option<i64>,
    /// Cancelled: the six words of its request differed from the invitee's (SR2-08).
    pub refused: bool,
}

/// A request of one of this device's invitations, waiting for the six words to be confirmed (SR2-08): shown with its
/// six words, to compare with those of the invitee's screen.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct AdmissionView {
    /// The invitation's id, hex.
    pub invitation: String,
    /// `member` (a new member) or `device` (another device of a member).
    pub kind: String,
    pub role: Option<String>,
    /// The six words drawn from the invitee's signed KeyPackage.
    pub words: Vec<String>,
    /// The member the request says it is (hex, as `MemberView::id`): once let in, the projects the invitation chose
    /// open to it (TU-6).
    pub member: String,
}

/// An invitation cancelled because the six words differed (SR2-08), as the administrators are told.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct RefusalView {
    pub invitation: String,
    pub kind: String,
    /// The member's device that refused it is this one's member.
    pub by_me: bool,
    /// The role of the member who refused it, when still in the team.
    pub by_role: Option<String>,
    /// A request by the team code (MT-6): the name its author gave. None for an invitation.
    pub asker: Option<String>,
    /// Seconds since the epoch.
    pub at: u64,
}

/// A project's snapshot found unreadable and put aside (SR2-01): the copy reads the journal instead. An administrator
/// removes it from the server; a member hides it.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SnapshotAlertView {
    /// The project's stream, hex (`Project::team_project` for a Kanban of the team).
    pub project: String,
    pub upto: u64,
    /// The device that posted it, hex; its member's role in the team (`admin`, `member`), when it is still in.
    pub posted_by: String,
    pub posted_by_role: Option<String>,
    /// It is this device.
    pub posted_by_me: bool,
    /// Seconds since the epoch.
    pub posted_at: i64,
    pub found_at: i64,
    /// This device found it (else another device of the team, as the server tells the administrators).
    pub found_here: bool,
}

/// An entry the server's operator removed from a stream of the team (`drop-entry`, SR2-02), as an administrator is told:
/// the devices read on past the hole. Shown for 30 days.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct DropAlertView {
    /// The project's stream, hex (`Project::team_project` for a Kanban of the team); None for the team's own stream.
    pub project: Option<String>,
    pub seq: u64,
    /// A commit (and its epoch), or a message.
    pub commit: bool,
    pub epoch: Option<u64>,
    /// The device that wrote it, hex; its member's role in the team, when it is still in.
    pub written_by: String,
    pub written_by_role: Option<String>,
    pub written_by_me: bool,
    /// Seconds since the epoch.
    pub written_at: i64,
    pub dropped_at: i64,
}

/// A commit that won its epoch but that MLS or the team's rules refuse (SR2-02), as an administrator is told: kept
/// null, every device read on past it; an administrator's device declared it null to the server (`voided`), which
/// gave the epoch back. Shown for 30 days.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct NullAlertView {
    /// The project's own group, hex (`Project::team_project` for a Kanban of the team); None for the team's.
    pub project: Option<String>,
    pub seq: u64,
    pub epoch: u64,
    /// The device that posted it, hex; its member's role in the team, when it is still in.
    pub written_by: String,
    pub written_by_role: Option<String>,
    pub written_by_me: bool,
    /// Seconds since the epoch.
    pub written_at: i64,
    pub found_at: i64,
    pub voided: bool,
    /// The operator was asked to remove it, and has not answered (MT-10).
    pub asked: bool,
}

/// How long an entry the operator removed is shown to an administrator (SR2-02).
const DROP_ALERTS_SHOWN: i64 = 30 * 24 * 3600;

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamView {
    pub id: String,
    pub name: String,
    pub server: String,
    /// The device is in the group (its Welcome came, or it made the team).
    pub joined: bool,
    /// `admin`, `member`, `recovery`, or `none` while it waits.
    pub role: String,
    pub admins: usize,
    /// The people of the team (administrators and members): its machines apart.
    pub members: usize,
    /// The machines of the team (role of service, OE-1), apart from the people: « Machines de l'équipe ».
    pub machines: Vec<MachineView>,
    pub epoch: Option<u64>,
    /// The team's six words, to compare out of band.
    pub fingerprint: Vec<String>,
    /// The six words of the current head (the same on every device of an honest server).
    pub head: Vec<String>,
    /// Who holds the organisation's escrow key, when the team has one: shown to every member.
    pub escrow: Option<String>,
    /// The keys are in a file, the keychain refused them (Linux without Secret Service).
    pub keys_in_file: bool,
    pub recovery_confirmed: bool,
    /// The recovery words are still held, to show (until they are confirmed).
    pub words_pending: bool,
    /// The team's recovery key was made before its anchor (SR2-09): no wrap of it is signed, so it brings nothing
    /// back. An administrator makes a new one, and prints the new sheet.
    pub recovery_outdated: bool,
    /// Someone who was an administrator under the current recovery key no longer is: they may still hold its anchor,
    /// so an administrator makes a new key and prints the new sheet.
    pub recovery_stale: bool,
    pub alarm: Option<AlarmView>,
    pub invitations: Vec<InvitationView>,
    /// The requests of this device's invitations waiting for their six words to be confirmed (SR2-08).
    pub admissions: Vec<AdmissionView>,
    /// The invitations of the team cancelled because the six words differed (SR2-08), the newest first: an
    /// administrator's, and this device's own.
    pub refusals: Vec<RefusalView>,
    /// While this device waits to be let in: the six words of its request, for the person who invites to compare
    /// (SR2-08). Empty once in.
    pub join_words: Vec<String>,
    /// This device asked to enter by the team code and is not in (MT-6): where its request stands.
    pub asking: Option<AskingView>,
    /// The requests to enter by the team code, checked on this device (MT-6), an administrator's: they count in the
    /// team's badge.
    pub requests: Vec<EntryRequestView>,
    /// The projects' snapshots put aside (SR2-01), the newest first.
    pub snapshot_alerts: Vec<SnapshotAlertView>,
    /// The entries the server's operator removed (SR2-02), an administrator's, the newest first.
    pub drop_alerts: Vec<DropAlertView>,
    /// The commits found null (SR2-02), the newest first.
    pub null_alerts: Vec<NullAlertView>,
    /// The projects members proposed that wait for an answer (TU-3), an administrator's: they count in the team's
    /// badge.
    pub project_proposals: usize,
    pub last_error: Option<String>,
    /// A team of protocol 1 left on this device (MT-3): unreadable to this Escouade, its window says to remove it.
    pub legacy: bool,
    /// The entry that raised the alarm of a project's journal (MT-10), to an administrator.
    pub blocking: Option<BlockingEntryView>,
    /// The server presents another certificate, unsigned by the one pinned, that no administrator vouched for yet
    /// (MT-10): its fingerprint may be pasted.
    pub certificate_changed: bool,
    /// The file of the fingerprints was lost (ESC-909): this server is proved again before anything goes to it.
    pub pins_lost: bool,
    /// A device refused or given up is still in this device's account on the server, which did not answer (ESC-909).
    pub account_owed: bool,
    /// `left` or `erased` (MT-4): the copies stay here until « Retirer de cet appareil ».
    pub ended: Option<String>,
}

/// A team server claimed by this device (MT-2): its host, and the fingerprint pinned (its own certificate). No secret.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamClaimed {
    pub server: String,
    pub fingerprint: Option<String>,
    /// The claim key proved the certificate: the caller forgets it (one use).
    #[serde(skip)]
    pub used_claim_key: bool,
}

/// This device's account on a server (`GET /v2/me`, MT-3): what Réglages › Serveurs lists under the server (MT-7).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerAccountView {
    pub server: String,
    pub account: String,
    /// The account's devices not revoked.
    pub devices: Vec<String>,
    /// Those that entered by a code and wait for their six words to be compared (ESC-909): no right until then.
    pub pending: Vec<String>,
    /// This device, among them (MT-8: the others may be taken out from here).
    pub me: String,
    pub teams: Vec<ServerAccountTeamView>,
}

/// A team of the account, and the device's role there on the server.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct ServerAccountTeamView {
    pub id: String,
    /// `admin`, `member` or `service`.
    pub role: String,
    /// The team is on this device (its keys are here).
    pub on_this_device: bool,
}

fn wire_role_name(role: escouade_team::wire::Role) -> String {
    match role {
        escouade_team::wire::Role::Admin => "admin",
        escouade_team::wire::Role::Member => "member",
        escouade_team::wire::Role::Service => "service",
    }
    .into()
}

/// A team of this device, by its id and name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KnownTeam {
    pub id: String,
    pub name: String,
}

/// A machine of the team (role of service, OE-1), as Réglages › Équipe ranks it apart: its opaque id, its devices.
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct MachineView {
    /// Its id in the roster (hex): its own, tied to the team and to no member.
    pub id: String,
    /// Its devices in the group (hex).
    pub devices: Vec<String>,
    /// This device is that machine.
    pub me: bool,
}

/// A member of the team as the page « Équipe » shows them (TU-2): read from the signed journal (role, devices), the
/// projects (name, type of each device) and the server (the day of each device's last passage).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamMemberView {
    /// Its id in the roster (hex).
    pub id: String,
    /// The name a device of theirs wrote in a project of the team; before they wrote one, the name they asked to enter
    /// with, on the device that let them in (MT-6); else None.
    pub name: Option<String>,
    /// `admin`, `member` or `service` (a machine of the team).
    pub role: String,
    /// This device's member.
    pub me: bool,
    pub devices: Vec<TeamDeviceView>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct TeamDeviceView {
    /// Its id in the group (hex).
    pub id: String,
    /// `desktop`, `phone`, `server`, or `unknown` while it has not said it in a project of the team.
    pub kind: String,
    /// The day it last opened a session on the server: seconds since the epoch, at midnight UTC. None before its
    /// first since the server keeps it (or a server of before).
    pub last_seen: Option<i64>,
    /// This device.
    pub me: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Created {
    pub team: TeamView,
    /// The 24 words, shown once.
    pub words: Vec<String>,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct InviteView {
    /// `escouade://team/join/<server>/<id>#…`: to copy, to click, or as the QR code.
    pub url: String,
    pub expires_at: u64,
    pub ready: bool,
    /// The link's QR code, SVG.
    pub qr: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct JoinPreview {
    pub server: String,
    pub fingerprint: Vec<String>,
    /// Another device of a member (a QR code, a short code), not a new member.
    pub own_device: bool,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct PairView {
    /// `K7Q4-M2XZ`.
    pub code: String,
    pub server: String,
    pub expires_at: u64,
    /// `waiting`, `waitingForToken`, `sent`, `wrongCode`.
    pub state: String,
}

#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct EscrowPair {
    pub public: String,
    pub secret: String,
    pub holder: String,
}

fn pair_state(s: &PairState) -> String {
    match s {
        PairState::Waiting => "waiting",
        PairState::WaitingForToken => "waitingForToken",
        PairState::Sent => "sent",
        PairState::WrongCode => "wrongCode",
    }
    .into()
}

fn role_name(r: Role) -> String {
    match r {
        Role::Admin => "admin",
        Role::Member => "member",
        Role::Service => "service",
    }
    .into()
}

fn purpose_view(p: &Purpose) -> (String, Option<String>) {
    match p {
        Purpose::NewMember(r) => ("member".into(), Some(role_name(*r))),
        Purpose::OwnDevice(_) => ("device".into(), None),
    }
}

fn admission_view(a: &escouade_team::crypto::device::Admission) -> AdmissionView {
    let (kind, role) = purpose_view(&a.purpose);
    AdmissionView {
        invitation: hex::encode(a.invitation),
        kind,
        role,
        words: words(a.code.words()),
        member: a.joiner.member.to_string(),
    }
}

fn invitation_view(i: &InvitationInfo) -> InvitationView {
    let (kind, role) = purpose_view(&i.purpose);
    InvitationView {
        id: hex::encode(i.id),
        kind,
        role,
        expires_at: i.expires_at,
        used: i.used,
        ready: i.ready,
        reused_at: i.reused_at,
        refused: i.refused,
    }
}

fn invite_view(invited: &Invited) -> InviteView {
    InviteView {
        url: invited.url.clone(),
        expires_at: invited.expires_at,
        ready: invited.ready,
        qr: qr_svg(&invited.url),
    }
}

/// A project's stream as the window names it: 32 hex digits.
fn stream_id(hex_id: &str) -> Result<escouade_team::crypto::ProjectId, String> {
    let mut out = [0u8; 16];
    hex::decode_to_slice(hex_id.trim(), &mut out)
        .map_err(|_| "Ce projet n’est pas un projet de l’équipe.".to_string())?;
    Ok(escouade_team::crypto::ProjectId(out))
}

fn words(w: [&'static str; 6]) -> Vec<String> {
    w.iter().map(|s| s.to_string()).collect()
}

fn clean_name(name: &str, host: &str) -> String {
    let name: String = name
        .trim()
        .chars()
        .filter(|c| !c.is_control())
        .take(MAX_NAME)
        .collect();
    if name.is_empty() {
        host.to_string()
    } else {
        name
    }
}

// === The teams of this data folder ===

pub(crate) type Shared = Arc<tokio::sync::Mutex<Team>>;

pub struct Teams {
    root: PathBuf,
    keychain: Arc<dyn Keychain>,
    rescue_keychain: Arc<dyn Keychain>,
    settings: Arc<dyn Fn() -> Settings + Send + Sync>,
    changed: Arc<dyn Fn() + Send + Sync>,
    known: Mutex<Vec<Known>>,
    open: Mutex<BTreeMap<String, Shared>>,
    /// The recovery words of a team, held until the owner typed three of them back (or the app stops: then a new
    /// key is offered).
    words: Mutex<BTreeMap<String, RecoveryKey>>,
    /// The states of a team found by a recovery and shown since the launch, each with its team (`teams_recover.rs`).
    looked: Mutex<BTreeMap<String, String>>,
    pairings: Mutex<BTreeMap<String, Arc<tokio::sync::Mutex<Pairing>>>>,
    /// « Ajouter un appareil à mon compte » under way (MT-8), by the server's host.
    account_pairings: team_account::AccountPairings,
    /// The devices that may have entered the account by a code and are not admitted (ESC-909): what is left to undo.
    account_journal: team_account::Journal,
    /// The live feed of each team (TS-5): a frame of the server reads the team at once, instead of waiting for the
    /// watch.
    live: Mutex<BTreeMap<String, tokio::task::JoinHandle<()>>>,
    /// What each team's signed `.escouade.yml` says on this device, as last read (TS-13).
    settings_views: Mutex<BTreeMap<String, escouade_team::settings::View>>,
    /// Told the version in force of a team's settings (None: the device left it): the core applies it.
    on_settings: Mutex<Option<SettingsSink>>,
    /// Told a team was read (its projects too): the core brings the docs of its projects on the server in step (TS-9).
    on_docs: Mutex<Option<DocsSink>>,
    /// Told a team was read (its projects too): the core brings the Kanban of its projects in step (TS-6).
    on_projects: Mutex<Option<ProjectsSink>>,
    /// The teams whose live feed told of a claim (a ticket taken, renewed, given back) since their Kanban last read the
    /// claims (TS-6).
    claim_frames: Mutex<std::collections::BTreeSet<String>>,
    /// What each team's circuit breakers say on this device, as last read (TS-15).
    breaker_views: Mutex<BTreeMap<String, escouade_team::breaker::View>>,
    /// Told the breakers in force of a team (None: the device left it): the core applies them.
    on_breakers: Mutex<Option<BreakersSink>>,
    /// The teams whose last reading failed: their breakers are read again before a start (`Core::team_gate`).
    stale: Mutex<std::collections::BTreeSet<String>>,
    /// What each team's costs are on this device, as last read (TS-16).
    cost_views: Mutex<BTreeMap<String, escouade_team::costs::View>>,
    /// This device's member in each team (hex), as last read.
    cost_members: Mutex<BTreeMap<String, String>>,
    /// What the live feed told of each team since its last reading in the background (ESC-615).
    heard: Mutex<team_heard::HeardMap>,
    /// The requests to enter each team by its code, as this administrator's device last read and checked them (MT-6).
    requests: Mutex<BTreeMap<String, Vec<escouade_team::bycode::Demand>>>,
    /// Those told already, by team.
    requests_told: Mutex<BTreeMap<String, team_requests::Told>>,
    /// Told the requests that just came: the core notifies them.
    on_requests: Mutex<Option<RequestsSink>>,
    /// Says the name of this computer's user, for the card of a team where no project says it yet.
    my_name: Mutex<Option<MyName>>,
    /// The last passages the server gave of each team's devices (TU-2), kept for a reading offline.
    seen: Mutex<BTreeMap<String, BTreeMap<[u8; 16], i64>>>,
    /// The sessions of this device's servers (protocol 2): one per server, shared by its teams there, with one live
    /// connection.
    servers: escouade_team::ServerSessions,
    /// The servers (by host) whose certificate changed without the old one's signature, nobody vouching for it yet.
    changed_certs: Mutex<std::collections::BTreeSet<String>>,
    /// The certificate this administrator's device last said to each team, since the launch.
    said_certs: Mutex<BTreeMap<String, [u8; 32]>>,
    /// The servers this device holds an account on, as last read: its role there, what waits (MT-10).
    managed: Mutex<BTreeMap<String, team_server::Managed>>,
    /// The backups and the restorations of servers, by host.
    transfers: Mutex<BTreeMap<String, TeamServerTransfer>>,
    /// What each team's views last were, shown while a reading holds the team (ESC-919).
    views: Mutex<BTreeMap<String, team_views::Views>>,
    /// Held by « Retirer » while it works: a reading does not end the same removal meanwhile (ESC-914). When a reading last
    /// tried each one that is not ended, by team and member (ESC-917).
    removals: tokio::sync::Mutex<BTreeMap<(String, String), std::time::Instant>>,
}

/// Where a reading of a team is told: the team's id (TS-9).
pub type DocsSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Where a reading of a team is told: its id (the core's Kanban of its projects, TS-6).
pub type ProjectsSink = Arc<dyn Fn(&str) + Send + Sync>;

/// Where a team's settings go: the team's id, its name, what applies.
pub type SettingsSink =
    Arc<dyn Fn(&str, &str, Option<&escouade_team::settings::View>) + Send + Sync>;

#[path = "teams_settings.rs"]
mod team_files;
pub use team_files::{SettingsDraft, TeamSettingsView};

#[path = "teams_catalog.rs"]
mod team_catalog;
pub use team_catalog::{CatalogOf, MemberView};

#[path = "teams_breakers.rs"]
mod team_breakers;
pub use team_breakers::{
    BreakerAsk, BreakersSink, BreakersView, WithdrawnView, GATE as BREAKER_GATE,
};
#[path = "teams_audit.rs"]
mod team_audit;
pub use team_audit::AuditScreen;
#[path = "teams_thread.rs"]
mod team_thread;
pub use team_thread::OverseerScreen;
#[path = "teams_costs.rs"]
mod team_costs;

#[path = "teams_account.rs"]
mod team_account;
#[path = "teams_code.rs"]
mod team_code;
pub use team_code::{CodeGesture, TeamCodeView};
#[path = "teams_heard.rs"]
mod team_heard;
#[path = "teams_reach.rs"]
mod team_reach;
#[path = "teams_removal.rs"]
mod team_removal;
pub use team_removal::MemberRemoved;
#[path = "teams_server.rs"]
mod team_server;
pub use team_server::{
    EntryAskedView, ManagedServer, RecoveryAskedView, ServerManageView, ServerPolicyAsk,
    TeamServerUpdateView,
};
#[path = "teams_asks.rs"]
mod team_asks;
pub use team_asks::RecoveryPendingView;
#[path = "teams_recover.rs"]
mod team_recover;
pub use team_recover::{FoundTeamView, RecoverChoice};
#[path = "teams_transfer.rs"]
mod team_transfer;
pub use team_transfer::TeamServerTransfer;
#[path = "teams_requests.rs"]
mod team_requests;
pub use team_account::{AccountJoinView, AccountPairView};
pub(crate) use team_requests::request_key;
#[cfg(test)]
pub(crate) use team_requests::tell_core;
pub use team_requests::{
    AskingView, CodeCardView, EntryAnswer, EntryRequestView, MyName, RequestsSink, TeamRequestAsk,
    NO_SUCH_CODE,
};
#[path = "teams_plugins.rs"]
mod team_plugins;
#[path = "teams_views.rs"]
mod team_views;
pub use team_costs::month_now;
pub use team_heard::{full_every as heard_full_every, Plan as ReadPlan};
pub use team_plugins::StoreOf;

impl Teams {
    /// The teams of the data folder's `teams` (made if needed), each opened from its state and the keychain.
    pub fn open(
        root: PathBuf,
        store: Arc<dyn SecretStore>,
        settings: Arc<dyn Fn() -> Settings + Send + Sync>,
        changed: Arc<dyn Fn() + Send + Sync>,
    ) -> Teams {
        if let Err(e) = std::fs::create_dir_all(&root) {
            log::warn!("teams: {}: {e}", root.display());
        }
        let id_file = root.join("device.id");
        // Not read though there (ESC-915): the one of this run alone, never written over the one the keys are under.
        let install = crate::paths::read_kept(&id_file)
            .and_then(|b| String::from_utf8(b).ok())
            .map(|s| s.trim().to_string())
            .filter(|s| s.len() == 16 && s.chars().all(|c| c.is_ascii_hexdigit()))
            .unwrap_or_else(|| {
                let id = random_hex::<8>();
                if let Err(e) = crate::paths::write_atomic(&id_file, id.as_bytes()) {
                    log::warn!("teams: {}: {e}", id_file.display());
                }
                id
            });
        let known: Vec<Known> = crate::paths::read_kept(&root.join("teams.json"))
            .and_then(|b| serde_json::from_slice(&b).ok())
            .unwrap_or_default();
        let teams = Teams {
            keychain: Arc::new(AppKeychain {
                store: store.clone(),
                prefix: format!("{install}."),
            }),
            rescue_keychain: Arc::new(AppKeychain {
                store,
                prefix: format!("{install}.rescue."),
            }),
            account_journal: team_account::Journal::read(&root),
            root,
            settings,
            changed,
            known: Mutex::new(known),
            open: Mutex::default(),
            words: Mutex::default(),
            looked: Mutex::default(),
            pairings: Mutex::default(),
            account_pairings: Default::default(),
            live: Mutex::default(),
            settings_views: Mutex::default(),
            on_settings: Mutex::default(),
            on_docs: Mutex::default(),
            on_projects: Mutex::default(),
            claim_frames: Mutex::default(),
            breaker_views: Mutex::default(),
            on_breakers: Mutex::default(),
            stale: Mutex::default(),
            cost_views: Mutex::default(),
            cost_members: Mutex::default(),
            heard: Mutex::default(),
            requests: Mutex::default(),
            requests_told: Mutex::default(),
            on_requests: Mutex::default(),
            my_name: Mutex::default(),
            seen: Mutex::default(),
            servers: escouade_team::ServerSessions::default(),
            changed_certs: Mutex::default(),
            said_certs: Mutex::default(),
            managed: Mutex::default(),
            transfers: Mutex::default(),
            views: Mutex::default(),
            removals: Default::default(),
        };
        let known = teams.known.lock().clone();
        for k in known {
            let Ok(id) = hex_id(&k.id) else { continue };
            if k.legacy() {
                log::info!("teams: a team of protocol 1, not opened");
                teams.update(&k.id, |k| {
                    k.last_error = Some(escouade_team::TEAM_PROTOCOL_1.into())
                });
                continue;
            }
            let opened = teams
                .setup(&k.base, &k.host)
                .and_then(|setup| Team::open(setup, id).map_err(|e| say(&e)));
            match opened {
                Ok(team) => {
                    teams.keep_views(&k.id, &team);
                    teams
                        .open
                        .lock()
                        .insert(k.id.clone(), Arc::new(tokio::sync::Mutex::new(team)));
                }
                Err(e) => {
                    log::warn!("teams: a team not opened: {e}");
                    teams.update(&k.id, |k| k.last_error = Some(e.clone()));
                }
            }
        }
        teams
    }

    fn transport(&self, base: &str) -> Result<Arc<dyn Transport>, String> {
        // https alone, http to localhost; a server's own certificate pinned, never trusted without a proof (EX-0); its
        // signed rotations followed (MT-10).
        let data = self.data();
        let transport = team_reach::Following::new(base, data.clone(), self.settings.clone())?;
        // Its kind retained (EX-1, § 4.3): a server added as an execution server is not taken as a team's in silence.
        crate::servertrust::retain_kind(&data, base, crate::servertrust::ServerKind::Team)?;
        Ok(Arc::new(transport))
    }

    fn setup(&self, base: &str, host: &str) -> Result<Setup, String> {
        Ok(Setup {
            folder: self.root.clone(),
            vault: Vault::new(self.keychain.clone(), self.root.join("secrets")),
            transport: self.transport(base)?,
            server: host.to_string(),
            options: Options::default(),
            servers: self.servers.clone(),
        })
    }

    fn rescue_setup(&self, base: &str, host: &str) -> Result<Setup, String> {
        Ok(Setup {
            folder: self.root.join("rescue"),
            vault: self.rescue_vault(),
            transport: self.transport(base)?,
            server: host.to_string(),
            options: Options::default(),
            servers: self.servers.clone(),
        })
    }

    fn save(&self) {
        let known = self.known.lock().clone();
        let path = self.root.join("teams.json");
        let written = serde_json::to_vec_pretty(&known)
            .map_err(|e| e.to_string())
            .and_then(|b| crate::paths::write_atomic(&path, &b).map_err(|e| e.to_string()));
        if let Err(e) = written {
            log::warn!("teams: {}: {e}", path.display());
        }
    }

    fn update(&self, id: &str, f: impl FnOnce(&mut Known)) {
        {
            let mut known = self.known.lock();
            if let Some(k) = known.iter_mut().find(|k| k.id == id) {
                f(k);
            }
        }
        self.save();
    }

    fn known(&self, id: &str) -> Result<Known, String> {
        self.known
            .lock()
            .iter()
            .find(|k| k.id == id)
            .cloned()
            .ok_or_else(|| "Cette équipe n’est pas sur cet appareil.".to_string())
    }

    /// Where a team of this device is: its server's base, its host and its name (TS-7, the key `team` of
    /// `.escouade.yml`); none for a team this device is not in.
    pub(crate) fn place_of(&self, id: &str) -> Option<(String, String, String)> {
        let k = self.known(id).ok()?;
        Some((k.base, k.host, k.name))
    }

    pub(crate) fn team(&self, id: &str) -> Result<Shared, String> {
        self.open
            .lock()
            .get(id)
            .cloned()
            .ok_or_else(|| "Cette équipe ne s’ouvre pas sur cet appareil.".to_string())
    }

    /// Refused while the team is under an alarm: nothing goes to the team then.
    fn unblocked(&self, id: &str) -> Result<(), String> {
        let known = self.known(id)?;
        if let Some(over) = known.over() {
            return Err(over);
        }
        if known.alarm.is_some() {
            return Err(format!(
                "{FORK} Rien n’est envoyé à l’équipe depuis cet appareil tant que ce n’est pas réglé."
            ));
        }
        Ok(())
    }

    fn add(&self, known: Known, team: Team) {
        let id = known.id.clone();
        {
            let mut all = self.known.lock();
            all.retain(|k| k.id != id);
            all.push(known);
        }
        self.save();
        self.keep_views(&id, &team);
        self.open
            .lock()
            .insert(id, Arc::new(tokio::sync::Mutex::new(team)));
        (self.changed)();
    }

    fn view_of(&self, known: &Known, team: Option<&Team>) -> TeamView {
        // Left or erased (MT-4): in no list of the teams one works in, its window says it alone.
        let joined = known.ended.is_none() && team.is_some_and(|t| t.epoch().is_ok());
        let asking = team.and_then(team_requests::asking_view);
        let words_pending = self.words.lock().contains_key(&known.id);
        let mut view = TeamView {
            id: known.id.clone(),
            name: known.name.clone(),
            server: known.host.clone(),
            joined,
            role: "none".into(),
            admins: 0,
            members: 0,
            machines: Vec::new(),
            epoch: None,
            fingerprint: known.fingerprint.clone(),
            head: Vec::new(),
            escrow: None,
            keys_in_file: team.is_some_and(|t| matches!(t.key_place(), KeyPlace::File(_))),
            recovery_confirmed: known.recovery_confirmed,
            words_pending,
            recovery_outdated: false,
            recovery_stale: false,
            alarm: known.alarm.clone(),
            invitations: Vec::new(),
            admissions: Vec::new(),
            refusals: Vec::new(),
            // A request by the code says its six words itself, when the team verifies each arrival.
            join_words: team
                .filter(|_| asking.is_none())
                .and_then(|t| t.join_words())
                .map(words)
                .unwrap_or_default(),
            asking,
            requests: self.requests_view(&known.id),
            snapshot_alerts: Vec::new(),
            drop_alerts: Vec::new(),
            null_alerts: Vec::new(),
            project_proposals: 0,
            last_error: known.last_error.clone(),
            legacy: known.legacy(),
            blocking: None,
            certificate_changed: self.changed_certs.lock().contains(&known.host),
            pins_lost: !known.legacy() && crate::servertrust::doubts(&self.data(), &known.base),
            account_owed: self.account_owed(&known.host),
            ended: known.ended.clone(),
        };
        let Some(team) = team.filter(|_| joined) else {
            return view;
        };
        let me = team.identity();
        if let Ok(roster) = team.roster() {
            view.role = if me.kind == escouade_team::crypto::DeviceKind::Recovery {
                "recovery".into()
            } else {
                roster.role(&me.member).map_or("none".into(), role_name)
            };
            view.admins = roster.admins();
            view.members = roster.members.values().filter(|r| r.is_person()).count();
            view.recovery_outdated = roster.recovery.anchor_key.is_empty();
            view.recovery_stale = team.recovery_stale();
            view.escrow = roster.escrow.map(|e| e.holder);
        }
        view.epoch = team.epoch().ok();
        if let Ok(f) = team.fingerprint() {
            view.fingerprint = words(f.words());
        }
        view.head = team.head_words().map(words).unwrap_or_default();
        view.invitations = team.invitations().iter().map(invitation_view).collect();
        view.admissions = team
            .admissions(now())
            .into_iter()
            .map(|a| admission_view(&a))
            .collect();
        let members = team.members().unwrap_or_default();
        view.machines = members
            .iter()
            .filter(|(_, role, _)| *role == Role::Service)
            .map(|(m, _, devices)| MachineView {
                id: hex::encode(m.0),
                devices: devices.iter().map(|d| hex::encode(d.0)).collect(),
                me: *m == me.member,
            })
            .collect();
        let admin = view.role == "admin";
        if admin {
            view.blocking = known.blocking.as_ref().map(|b| BlockingEntryView {
                project: b.project.clone(),
                seq: b.seq,
                asked: known.drops_asked.contains(b),
            });
            view.project_proposals = escouade_team::proposals::view(team)
                .map(|p| p.waiting().count())
                .unwrap_or(0);
        }
        view.refusals = team
            .refusals()
            .into_iter()
            .filter(|r| admin || r.by == me.member)
            .map(|r: RefusalAlert| RefusalView {
                invitation: hex::encode(r.invitation),
                kind: purpose_view(&r.purpose).0,
                by_me: r.by == me.member,
                by_role: members
                    .iter()
                    .find(|(m, _, _)| *m == r.by)
                    .map(|(_, role, _)| role_name(*role)),
                asker: r.asker,
                at: r.at,
            })
            .collect();
        view.snapshot_alerts = team
            .snapshot_alerts()
            .into_iter()
            .map(|a| SnapshotAlertView {
                project: hex::encode(a.project.0),
                upto: a.upto,
                posted_by: hex::encode(a.posted_by.0),
                posted_by_role: members
                    .iter()
                    .find(|(_, _, devices)| devices.contains(&a.posted_by))
                    .map(|(_, role, _)| role_name(*role)),
                posted_by_me: a.posted_by == me.device,
                posted_at: a.posted_at,
                found_at: a.found_at,
                found_here: a.found_here,
            })
            .collect();
        let shown_after = now() as i64 - DROP_ALERTS_SHOWN;
        view.drop_alerts = team
            .drop_alerts()
            .into_iter()
            .filter(|a| a.dropped_at >= shown_after)
            .map(|a| DropAlertView {
                project: a.project.map(|p| hex::encode(p.0)),
                seq: a.seq,
                commit: a.commit,
                epoch: a.epoch,
                written_by: hex::encode(a.written_by.0),
                written_by_role: members
                    .iter()
                    .find(|(_, _, devices)| devices.contains(&a.written_by))
                    .map(|(_, role, _)| role_name(*role)),
                written_by_me: a.written_by == me.device,
                written_at: a.written_at,
                dropped_at: a.dropped_at,
            })
            .collect();
        view.null_alerts =
            team.null_alerts()
                .into_iter()
                .filter(|a| a.found_at as i64 >= shown_after)
                .map(|a| NullAlertView {
                    project: a.project.map(|p| hex::encode(p.0)),
                    seq: a.seq,
                    epoch: a.epoch,
                    written_by: hex::encode(a.written_by.0),
                    written_by_role: members
                        .iter()
                        .find(|(_, _, devices)| devices.contains(&a.written_by))
                        .map(|(_, role, _)| role_name(*role)),
                    written_by_me: a.written_by == me.device,
                    written_at: a.written_at,
                    found_at: a.found_at as i64,
                    voided: a.voided,
                    asked: known.drops_asked.iter().any(|d| {
                        d.seq == a.seq && d.project == a.project.map(|p| hex::encode(p.0))
                    }),
                })
                .collect();
        view
    }

    /// The team is left or erased (MT-4): nothing of it applies here any more.
    pub(crate) fn ended(&self, id: &str) -> bool {
        self.known(id).is_ok_and(|k| k.ended.is_some())
    }

    async fn view(&self, id: &str) -> Result<TeamView, String> {
        let known = self.known(id)?;
        let team = self.open.lock().get(id).cloned();
        Ok(match team {
            Some(t) => {
                let t = t.lock().await;
                self.view_of(&known, Some(&t))
            }
            None => self.view_of(&known, None),
        })
    }

    /// The requests of this device's invitations to one of its teams, as it read them last (no server; none while the
    /// team is under an alarm; the team busy more than a few seconds, none this time): the box « À toi » shows them
    /// (TU-6). The team's lock is waited for: a reading of the team holds it a moment, and a line missing then would
    /// refuse « Faire entrer » as settled elsewhere.
    pub async fn admissions_view(&self, id: &str) -> Vec<AdmissionView> {
        if self
            .known
            .lock()
            .iter()
            .any(|k| k.id == id && k.alarm.is_some())
        {
            return Vec::new();
        }
        let Ok(team) = self.team(id) else {
            return Vec::new();
        };
        let Ok(t) = tokio::time::timeout(std::time::Duration::from_secs(3), team.lock()).await
        else {
            return Vec::new();
        };
        t.admissions(now()).iter().map(admission_view).collect()
    }

    /// The teams of this device: their id and name (no server, no lock of a team).
    pub fn list_known(&self) -> Vec<KnownTeam> {
        self.known
            .lock()
            .iter()
            .map(|k| KnownTeam {
                id: k.id.clone(),
                name: k.name.clone(),
            })
            .collect()
    }

    pub async fn list(&self) -> Vec<TeamView> {
        let ids: Vec<String> = self.known.lock().iter().map(|k| k.id.clone()).collect();
        let mut out = Vec::new();
        for id in ids {
            if let Ok(v) = self.view(&id).await {
                out.push(v);
            }
        }
        out
    }

    // === Creating a team ===

    /// A new escrow key pair for the organisation (C7-B): its public half for the team, its secret to give to whoever
    /// holds it, shown once.
    pub fn escrow_new(&self, holder: &str) -> Result<EscrowPair, String> {
        let (half, secret) = escouade_team::escrow::new_pair(holder).map_err(|e| say(&e))?;
        Ok(EscrowPair {
            public: escouade_team::escrow::team_text(&half).to_string(),
            secret: secret.to_string(),
            holder: half.public.holder,
        })
    }

    /// Creates a team on the server (« Créer une équipe » under it, MT-4): no token, the server decides whether this
    /// account may (M1) and this device is its first administrator. A token given enters the empty team it stands
    /// for (the tests' servers only, `test-team`). Gives its 24 words, shown once.
    pub async fn create(
        &self,
        server: &str,
        token: &str,
        name: &str,
        escrow: Option<(String, String)>,
    ) -> Result<Created, String> {
        let (base, host) = address(server)?;
        let token = token.trim();
        let escrow: Option<EscrowTeamHalf> = match escrow {
            Some((half, holder)) => {
                Some(escouade_team::escrow::parse_team(&half, &holder).map_err(|e| say(&e))?)
            }
            None => None,
        };
        let setup = self.setup(&base, &host)?;
        let token = Some(token).filter(|t| !t.is_empty());
        let (mut team, recovery) = Team::create(setup, token, MemberId(random_id()), escrow, now())
            .await
            .map_err(|e| create_refusal(&e).unwrap_or_else(|| say(&e)))?;
        let _ = team.sync().await;
        let id = hex::encode(team.id());
        let words: Vec<String> = recovery.words().iter().map(|w| w.to_string()).collect();
        self.words.lock().insert(id.clone(), recovery);
        let known = Known {
            id: id.clone(),
            name: clean_name(name, &host),
            base,
            host,
            fingerprint: team
                .fingerprint()
                .map(|f| words_of(f.words()))
                .unwrap_or_default(),
            protocol: TEAM_PROTOCOL,
            ..Known::default()
        };
        let view = self.view_of(&known, Some(&team));
        self.add(known, team);
        Ok(Created { team: view, words })
    }

    /// The owner typed three of the words back: true when they are right (the words are then let go).
    pub fn confirm_words(&self, id: &str, typed: &[(usize, String)]) -> Result<bool, String> {
        let typed: Vec<(usize, &str)> = typed.iter().map(|(i, w)| (*i, w.as_str())).collect();
        let ok = match self.words.lock().get(id) {
            Some(key) => key.confirms(&typed),
            None => {
                return Err(
                    "Ces mots ne sont plus en mémoire : fais une nouvelle clé de secours.".into(),
                )
            }
        };
        if ok {
            self.words.lock().remove(id);
            self.update(id, |k| k.recovery_confirmed = true);
            (self.changed)();
        }
        Ok(ok)
    }

    /// A new recovery key (an administrator's): the old one leaves the roster. Its 24 words, shown once.
    pub async fn new_recovery(&self, id: &str) -> Result<Vec<String>, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let key = t.replace_recovery().await.map_err(|e| self.failed(id, e))?;
        let words: Vec<String> = key.words().iter().map(|w| w.to_string()).collect();
        self.words.lock().insert(id.to_string(), key);
        self.update(id, |k| k.recovery_confirmed = false);
        (self.changed)();
        Ok(words)
    }

    // === Inviting ===

    pub async fn invite(
        &self,
        id: &str,
        role: &str,
        hours: Option<u64>,
    ) -> Result<InviteView, String> {
        self.unblocked(id)?;
        let role = match role {
            "admin" => Role::Admin,
            _ => Role::Member,
        };
        let lifetime = hours.map_or(DEFAULT_LIFETIME, |h| h.clamp(1, 168) * 3600);
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let invited = t
            .invite_for(Purpose::NewMember(role), now(), lifetime)
            .await
            .map_err(|e| self.failed(id, e))?;
        drop(t);
        (self.changed)();
        Ok(invite_view(&invited))
    }

    /// The QR code of another device of one's own: its link, an hour.
    pub async fn own_device(&self, id: &str) -> Result<InviteView, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let me = t.identity().member;
        let invited = t
            .invite_for(Purpose::OwnDevice(me), now(), OWN_DEVICE_LIFETIME)
            .await
            .map_err(|e| self.failed(id, e))?;
        drop(t);
        (self.changed)();
        Ok(invite_view(&invited))
    }

    /// « Les mots sont les mêmes » (SR2-08): admits the request of one of this device's invitations whose six words
    /// are those shown and confirmed. Other words, or a request gone: nothing is admitted.
    pub async fn admit(
        &self,
        id: &str,
        invitation: &str,
        shown: &[String],
    ) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let invitation = hex_id(invitation.trim())
            .map_err(|_| "Cette demande n’est pas une demande de l’équipe.".to_string())?;
        if shown.len() != 6 {
            return Err("Il faut les six mots de la demande.".into());
        }
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            // A gesture: a passing 429 of the server is waited out, where a reading of the admission was refused at once
            // (the CI's Mac, ESC-897).
            escouade_team::client::patiently(t.admit_invitation(
                invitation,
                &shown.join(" "),
                now(),
            ))
            .await
            .map_err(|e| self.failed(id, e))?;
            // The invitee's Welcome is in the stream; the next reading says it to the window.
            let _ = t.serve(now()).await;
        }
        (self.changed)();
        self.view(id).await
    }

    /// « Retirer la machine » (OE-1): an administrator takes a machine of the team out as a device is, cut on the
    /// server first, then out of the group (a new epoch, the keys turned). Only a machine: a person leaves otherwise.
    pub async fn remove_machine(&self, id: &str, machine: &str) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let member = hex_id(machine.trim()).map_err(|_| {
            tr!(
                "Cette machine n’est pas de l’équipe.",
                "This machine is not of the team."
            )
        })?;
        let member = escouade_team::crypto::MemberId(member);
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            let roster = t.roster().map_err(|e| say(&e))?;
            if roster.role(&member) != Some(Role::Service) {
                return Err(tr!(
                    "Ce n’est pas une machine de l’équipe.",
                    "This is not a machine of the team."
                ));
            }
            t.remove_member(member)
                .await
                .map_err(|e| self.failed(id, e))?;
            let _ = t.serve(now()).await;
        }
        (self.changed)();
        self.view(id).await
    }

    /// The members of the team (TU-2): people first, then the machines of the team, each with their devices, their
    /// type and their last passage. The server is asked for the passages; offline, the last ones it gave are shown.
    pub async fn members(&self, id: &str) -> Result<Vec<TeamMemberView>, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let people = t.people().map_err(|e| say(&e))?;
        // Opening « Membres » is a gesture: a passing 429 of the server is waited out. Impatient, a busy device (the
        // CI's Mac) was refused at once and showed no passage at all, the cache being empty the first time (ESC-72).
        let seen = match escouade_team::client::patiently(t.last_seen()).await {
            Ok(s) => {
                let s: BTreeMap<[u8; 16], i64> = s.into_iter().map(|(d, at)| (d.0, at)).collect();
                self.seen.lock().insert(id.to_string(), s.clone());
                s
            }
            Err(e) => {
                log::info!(
                    "teams: the last passages not read, the last ones shown: {}",
                    say(&e)
                );
                self.seen.lock().get(id).cloned().unwrap_or_default()
            }
        };
        let me = t.identity();
        let arrived = self.known(id).map(|k| k.arrived).unwrap_or_default();
        Ok(people
            .into_iter()
            .map(|p| TeamMemberView {
                id: hex::encode(p.member.0),
                name: p
                    .name
                    .or_else(|| arrived.get(&hex::encode(p.member.0)).cloned()),
                role: role_name(p.role),
                me: p.member == me.member,
                devices: p
                    .devices
                    .into_iter()
                    .map(|d| TeamDeviceView {
                        id: hex::encode(d.device.0),
                        kind: d.kind.map_or("unknown", |k| k.name()).to_string(),
                        last_seen: seen.get(&d.device.0).copied(),
                        me: d.device == me.device,
                    })
                    .collect(),
            })
            .collect())
    }

    /// « Changer le rôle » (TU-2): an administrator makes a person of the team an administrator or a member, by an
    /// entry of the signed journal; the server follows it. A machine of the team keeps its role, and the last
    /// administrator stays one: both refused in words.
    pub async fn set_role(&self, id: &str, member: &str, role: &str) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let role = match role.trim() {
            "admin" => Role::Admin,
            "member" => Role::Member,
            _ => {
                return Err(tr!(
                    "Un rôle est « administrateur » ou « membre ».",
                    "A role is « administrator » or « member »."
                ))
            }
        };
        let not_in = || {
            tr!(
                "Cette personne n’est pas de l’équipe.",
                "This person is not of the team."
            )
        };
        let member = MemberId(hex_id(member.trim()).map_err(|_| not_in())?);
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            let roster = t.roster().map_err(|e| say(&e))?;
            if !t.is_admin().unwrap_or(false) {
                return Err(tr!(
                    "Seul un administrateur de l’équipe change un rôle.",
                    "Only an administrator of the team changes a role."
                ));
            }
            match roster.role(&member) {
                None => return Err(not_in()),
                Some(Role::Service) => {
                    return Err(tr!(
                        "Une machine de l’équipe garde son rôle : retire-la, puis inscris-en une autre.",
                        "A machine of the team keeps its role: remove it, then enrol another."
                    ))
                }
                Some(r) if r == role => return Ok(self.view_of(&self.known(id)?, Some(&t))),
                Some(Role::Admin) if roster.admins() <= 1 => return Err(LAST_ADMIN.into()),
                Some(_) => {}
            }
            t.set_role(member, role)
                .await
                .map_err(|e| self.failed(id, e))?;
            // The server follows the journal at once (an administrator's reading); a refusal of it comes in words.
            if let Err(e) = t.serve(now()).await {
                let mut view = self.view_of(&self.known(id)?, Some(&t));
                view.last_error = Some(say(&e));
                return Ok(view);
            }
        }
        (self.changed)();
        self.view(id).await
    }

    /// « Les mots diffèrent » (SR2-08): the request is refused, the invitation cancelled, the device that asked cut
    /// on the server, the administrators told.
    pub async fn refuse(&self, id: &str, invitation: &str) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let invitation = hex_id(invitation.trim())
            .map_err(|_| "Cette demande n’est pas une demande de l’équipe.".to_string())?;
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            t.refuse(invitation, now())
                .await
                .map_err(|e| self.failed(id, e))?;
        }
        (self.changed)();
        self.view(id).await
    }

    /// What a link says before joining: its server, the team's six words, whether it is one's own device.
    pub fn join_preview(&self, link: &str) -> Result<JoinPreview, String> {
        code_said(link)?;
        let link = parse_link(link)?;
        Ok(JoinPreview {
            server: link.server.clone(),
            fingerprint: words_of(link.team().words()),
            own_device: link.member.is_some(),
        })
    }

    /// Joins by a link: the device enrols and asks; it is in once an administrator online let it in.
    pub async fn join(&self, link: &str, name: &str) -> Result<TeamView, String> {
        code_said(link)?;
        let link = parse_link(link)?;
        self.join_by(&link, name).await
    }

    async fn join_by(&self, link: &InviteLink, name: &str) -> Result<TeamView, String> {
        // A link names the host alone: a server pinned is joined in https, on this machine too.
        let (base, host) = self.base_for(&link.server)?;
        if let Some(k) = self
            .known
            .lock()
            .iter()
            .find(|k| k.fingerprint == words_of(link.team().words()))
        {
            // Over here, its copies still there: they are not replaced in silence.
            return Err(k.over_first().unwrap_or_else(|| {
                format!("Cet appareil est déjà dans l’équipe « {} ».", k.name)
            }));
        }
        let setup = self.setup(&base, &host)?;
        let mut team = Team::join_link(setup, link).await.map_err(|e| say(&e))?;
        let _ = team.sync().await;
        let known = Known {
            id: hex::encode(team.id()),
            name: clean_name(name, &host),
            base,
            host,
            fingerprint: words_of(link.team().words()),
            recovery_confirmed: true,
            protocol: TEAM_PROTOCOL,
            ..Known::default()
        };
        let view = self.view_of(&known, Some(&team));
        self.add(known, team);
        Ok(view)
    }

    // === Another device by a short code ===

    /// A short code for another device of this member, or, `service`, for a machine of the team (OE-1: an
    /// administrator's; the machine types it, `escouade-server team pair`, and enters under the role of service).
    pub async fn pair_start(&self, id: &str, service: bool) -> Result<PairView, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let started = if service {
            t.pair_start_service(now()).await
        } else {
            t.pair_start(now()).await
        };
        let pairing = started.map_err(|e| self.failed(id, e))?;
        let view = PairView {
            code: pairing.code.shown(),
            server: t.server().to_string(),
            expires_at: pairing.expires_at,
            state: pair_state(&pairing.state),
        };
        self.pairings
            .lock()
            .insert(id.to_string(), Arc::new(tokio::sync::Mutex::new(pairing)));
        Ok(view)
    }

    /// One step of the pairing under way: the new device's try read, the answer sent.
    pub async fn pair_step(&self, id: &str) -> Result<PairView, String> {
        let pairing = self
            .pairings
            .lock()
            .get(id)
            .cloned()
            .ok_or_else(|| "Aucun code en cours pour cette équipe.".to_string())?;
        let team = self.team(id)?;
        let mut p = pairing.lock().await;
        let state = {
            let mut t = team.lock().await;
            t.pair_step(&mut p).await.map_err(|e| say(&e))?
        };
        if state == PairState::Sent {
            (self.changed)();
        }
        let server = team.lock().await.server().to_string();
        Ok(PairView {
            code: p.code.shown(),
            server,
            expires_at: p.expires_at,
            state: pair_state(&state),
        })
    }

    pub fn pair_cancel(&self, id: &str) {
        self.pairings.lock().remove(id);
    }

    /// The new device: the server's address and the code shown on the other; it then joins by the link it got.
    pub async fn pair_join(
        &self,
        server: &str,
        code: &str,
        name: &str,
    ) -> Result<TeamView, String> {
        let (base, _) = address(server)?;
        let code = PairCode::parse(code)
            .map_err(|_| "Un code fait 8 caractères, lettres et chiffres.".to_string())?;
        let transport = self.transport(&base)?;
        let link = escouade_team::pairing::fetch_link(&*transport, &code, PAIR_WAIT)
            .await
            .map_err(|e| say(&e))?;
        self.join_by(&link, name).await
    }

    /// Paired as `pair_join`, then reaching the server by `via` alone (a relay the test cuts): the link names the
    /// server where the team was made.
    #[cfg(test)]
    pub(crate) async fn pair_join_via(
        &self,
        server: &str,
        code: &str,
        name: &str,
        via: &str,
    ) -> Result<TeamView, String> {
        let (base, _) = address(server)?;
        let code = PairCode::parse(code).map_err(|_| "code".to_string())?;
        let transport = self.transport(&base)?;
        let mut link = escouade_team::pairing::fetch_link(&*transport, &code, PAIR_WAIT)
            .await
            .map_err(|e| say(&e))?;
        link.server = via.to_string();
        self.join_by(&link, name).await
    }

    // === Reading, the alarm, forgetting ===

    /// What an error does to the team: an alarm stops it on this device; any other is kept to show.
    fn failed(&self, id: &str, e: TeamError) -> String {
        let text = say(&e);
        let known = self.known(id).ok();
        match e.alarm() {
            Some(alarm) => {
                log::warn!("teams: an alarm: {e}");
                self.update(id, |k| k.alarm = Some(AlarmView::of(alarm)));
                (self.changed)();
            }
            // Said once: the watch reads again every few seconds, the same error (offline) is not news.
            None if known.is_some_and(|k| k.last_error.as_deref() == Some(text.as_str())) => {}
            None => {
                let shown = text.clone();
                self.update(id, |k| k.last_error = Some(shown));
                (self.changed)();
            }
        }
        text
    }

    /// Reads the team's stream and does an online device's work. Under an alarm, a reading that passes lifts it.
    pub async fn sync(&self, id: &str) -> Result<TeamView, String> {
        self.sync_with(id, ReadPlan::full()).await
    }

    /// A reading in the background (the watch, a frame of the live feed): the team's stream, and of the others what
    /// the live feed named since the last one, everything now and then (`teams_heard.rs`). One that fails reads
    /// everything next time.
    pub async fn sync_heard(&self, id: &str) -> Result<TeamView, String> {
        let plan = self.plan(id);
        let again = plan.clone();
        let read = self.sync_with(id, plan).await;
        // A reading of one of its streams refused by a 429 (the server asks to wait) is logged, not failed: it is read
        // again with everything else.
        let cooling = match self.team(id) {
            Ok(t) => t.lock().await.client().rate_wait().is_some(),
            Err(_) => false,
        };
        let failed =
            cooling || read.is_err() || self.known(id).is_ok_and(|k| k.last_error.is_some());
        if failed {
            self.replan(id, again);
        }
        read
    }

    /// Reads the team; when its server does not answer because its certificate changed, follows the one an
    /// administrator vouched for and reads once more (MT-10).
    async fn sync_with(&self, id: &str, plan: ReadPlan) -> Result<TeamView, String> {
        let before = self.view(id).await?;
        // Left or erased (MT-4): nothing of it to read any more.
        if before.ended.is_some() {
            return Ok(before);
        }
        let mut done = self.read_team(id, &plan).await?;
        if let Err(TeamError::Client(ClientError::Net(_))) = &done {
            match self.follow_passage(id).await {
                team_reach::Passage::Followed => done = self.read_team(id, &plan).await?,
                team_reach::Passage::Refused(said) => done = Err(TeamError::Refused(said)),
                team_reach::Passage::Same => {}
            }
        }
        match done {
            Ok(Reading::Done) => {
                let read = self.after_reading(id, before, Ok(())).await;
                if self.known(id).is_ok_and(|k| !k.removing.is_empty()) {
                    self.finish_removals(id).await;
                    return self.view(id).await;
                }
                read
            }
            // Taken out of the team, or the team gone (ESC-914): over here, neither an error nor an alarm.
            Err(e) if self.no_longer_in(id, &e).await => {
                self.over(id, Ok(()), "removed", say).await
            }
            Ok(Reading::Waits) => {
                if self.known(id).is_ok_and(|k| k.last_error.is_some()) {
                    self.update(id, |k| k.last_error = None);
                }
                let after = self.view(id).await?;
                if after != before {
                    (self.changed)();
                }
                Ok(after)
            }
            Err(e) => self.after_reading(id, before, Err(e)).await,
        }
    }

    async fn read_team(
        &self,
        id: &str,
        plan: &ReadPlan,
    ) -> Result<Result<Reading, TeamError>, String> {
        use escouade_team::{audit, breaker, catalog, costs, plugins, settings};
        let team = self.team(id)?;
        let mut blocking = None;
        let done = {
            let mut t = self.hold(id).await?;
            // Asked by the code and not in (MT-6): where the request stands, nothing of the team.
            let plan = match self.hear_asking(id, &mut t, plan.clone()).await {
                team_requests::Heard::Read(plan) => plan,
                team_requests::Heard::Waits => return Ok(Ok(Reading::Waits)),
                team_requests::Heard::Failed(e) => return Ok(Err(e)),
            };
            let read = t.sync().await;
            if read.is_ok() {
                // The server answered: its circuit breakers first of all (TS-15), so that one set applies before
                // anything else of the reading.
                self.touch(id);
                if plan.reads(&breaker::BREAKER_STREAM.0) {
                    self.read_breakers(id, &mut t).await;
                }
            } else {
                self.mark_stale(id);
            }
            match read {
                Ok(_) => match t.serve(now()).await {
                    Ok(_) => match sync_projects(&mut t, &plan).await {
                        Ok(()) => {
                            self.say_certificate(id, &t).await;
                            if plan.reads(&settings::SETTINGS_STREAM.0) {
                                self.read_settings(id, &mut t).await;
                            }
                            if plan.reads(&catalog::CATALOG_STREAM.0) {
                                self.read_catalog(&mut t).await;
                            }
                            if plan.reads(&plugins::PLUGINS_STREAM.0) {
                                self.read_plugins(&mut t).await;
                            }
                            if plan.reads_any(&[&costs::KEY_STREAM.0, &costs::TOTALS_STREAM.0]) {
                                self.read_costs(id, &mut t).await;
                            }
                            if plan.reads(&audit::KEY_STREAM.0) {
                                self.read_audit(&mut t).await;
                            }
                            // The team code (MT-5): its card follows the administrators and the key.
                            if plan.reads(&escouade_team::teamcode::ARRIVAL_STREAM.0) {
                                self.read_code(id, &mut t).await;
                                self.read_requests(id, &mut t).await;
                            }
                            Ok(())
                        }
                        Err((project, e)) => {
                            blocking = blocking_entry(project, &e);
                            Err(e)
                        }
                    },
                    Err(e) => Err(e),
                },
                Err(e) => Err(e),
            }
        };
        if !matches!(done, Err(TeamError::Client(ClientError::Net(_)))) {
            if self.known(id).is_ok_and(|k| k.blocking != blocking) {
                self.update(id, |k| k.blocking = blocking);
            }
            let t = team.lock().await;
            self.read_drops_asked(id, &t).await;
        }
        Ok(done.map(|()| Reading::Done))
    }

    async fn after_reading(
        &self,
        id: &str,
        before: TeamView,
        done: Result<(), TeamError>,
    ) -> Result<TeamView, String> {
        let read = done.is_ok();
        if read {
            self.tell_requests(id);
            let sink = self.on_projects.lock().clone();
            if let Some(sink) = sink {
                sink(id);
            }
        }
        match done {
            Ok(()) => {
                if self
                    .known(id)
                    .is_ok_and(|k| k.alarm.is_some() || k.last_error.is_some())
                {
                    self.update(id, |k| {
                        k.alarm = None;
                        k.last_error = None;
                    });
                }
            }
            Err(e) => {
                self.failed(id, e);
            }
        }
        if read {
            let sink = self.on_docs.lock().clone();
            if let Some(sink) = sink {
                sink(id);
            }
        }
        let after = self.view(id).await?;
        if after != before {
            (self.changed)();
        }
        Ok(after)
    }

    /// Where a reading of a team is told (the core's docs of its projects on the server, TS-9).
    pub fn set_docs_sink(&self, sink: DocsSink) {
        *self.on_docs.lock() = Some(sink);
    }

    /// Removes a project's snapshot found unreadable from the server (an administrator's, SR2-01): the one before it,
    /// and the journal, take its place for every device.
    pub async fn remove_snapshot(
        &self,
        id: &str,
        project: &str,
        upto: u64,
    ) -> Result<TeamView, String> {
        let project = stream_id(project)?;
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            t.remove_snapshot(project, upto)
                .await
                .map_err(|e| self.failed(id, e))?;
        }
        (self.changed)();
        self.view(id).await
    }

    /// Hides the alert of a snapshot put aside on this device.
    pub async fn dismiss_snapshot(
        &self,
        id: &str,
        project: &str,
        upto: u64,
    ) -> Result<TeamView, String> {
        let project = stream_id(project)?;
        let team = self.team(id)?;
        {
            let mut t = team.lock().await;
            t.dismiss_snapshot_alert(project, upto)
                .map_err(|e| say(&e))?;
        }
        (self.changed)();
        self.view(id).await
    }

    /// « Quitter l'équipe » (MT-4): every device of this member's account goes out of it on the server, an
    /// administrator's device then takes the member out of the group by a commit. The last administrator is refused.
    /// This device keeps its copies until « Retirer de cet appareil ».
    pub async fn leave(&self, id: &str) -> Result<TeamView, String> {
        self.unblocked(id)?;
        let team = self.team(id)?;
        let left = team.lock().await.leave(now()).await;
        self.over(id, left, "left", say).await
    }

    /// « Effacer l'équipe » (MT-4): its name typed back, then everything the server keeps of it goes, for every
    /// member. This device keeps its copies until « Retirer de cet appareil ».
    pub async fn delete(&self, id: &str, name: &str) -> Result<TeamView, String> {
        self.unblocked(id)?;
        if name.trim() != self.known(id)?.name.trim() {
            return Err(OTHER_NAME.into());
        }
        let team = self.team(id)?;
        let erased = team.lock().await.erase().await;
        self.over(id, erased, "erased", erase_refusal).await
    }

    /// The team over for this device, when `done`: no more live feed, nor settings and breakers of it in force here.
    /// A refusal is said once: the team stays as it was.
    async fn over(
        &self,
        id: &str,
        done: Result<(), TeamError>,
        ended: &str,
        refusal: fn(&TeamError) -> String,
    ) -> Result<TeamView, String> {
        if let Err(e) = done {
            return Err(match e.alarm() {
                Some(_) => self.failed(id, e),
                None => refusal(&e),
            });
        }
        if let Some(live) = self.live.lock().remove(id) {
            live.abort();
        }
        self.pairings.lock().remove(id);
        self.words.lock().remove(id);
        let mut said = false;
        self.update(id, |k| {
            // « Quitter » and « Effacer » made here stand: the server tells this device too that it is out, and a
            // reading under way finds it a moment after them.
            if ended != "removed" || k.ended.is_none() {
                k.ended = Some(ended.into());
                said = true;
            }
            k.last_error = None;
        });
        self.forget_settings(id);
        self.forget_breakers(id);
        self.forget_requests(id);
        self.forget_views(id);
        if said {
            log::info!("teams: a team {ended}");
        }
        (self.changed)();
        self.view(id).await
    }

    /// Forgets the team on this device: its state and its keys; what it knew of the team's last state stays, to compare a
    /// recovery to (`escouade_team::recovery::LastKnown`). The group keeps its leaf until an administrator
    /// removes it (TS-4).
    pub async fn forget(&self, id: &str) -> Result<(), String> {
        self.pairings.lock().remove(id);
        if let Some(live) = self.live.lock().remove(id) {
            live.abort();
        }
        self.words.lock().remove(id);
        // Out of the list first: the watch takes it no more. A reading under way holds it a moment: waited for (its
        // state is closed before its folder goes).
        let mut held = self.open.lock().remove(id);
        let opened = held.is_some();
        for _ in 0..300 {
            let Some(team) = held.take() else { break };
            match Arc::try_unwrap(team) {
                Ok(team) => {
                    let mut team = team.into_inner();
                    Self::withdraw(&mut team).await;
                    team.forget().map_err(|e| say(&e))?;
                    break;
                }
                Err(team) => {
                    held = Some(team);
                    tokio::time::sleep(Duration::from_millis(100)).await;
                }
            }
        }
        if let Some(team) = held {
            self.open.lock().insert(id.to_string(), team);
            return Err("L’équipe est en cours d’usage : réessaie.".to_string());
        }
        // A team that never opened here (one of protocol 1, its keys gone): its folder and its secrets go all the same.
        if !opened {
            if let Ok(team) = hex_id(id) {
                let known = self.known(id).ok();
                let closed = known.and_then(|k| self.setup(&k.base, &k.host).ok());
                match closed {
                    Some(setup) => Team::forget_closed(&setup, &team).map_err(|e| say(&e))?,
                    None => {
                        let dir = self.root.join(id);
                        if dir.exists() {
                            std::fs::remove_dir_all(&dir).map_err(|e| e.to_string())?;
                        }
                        self.vault().forget_team(&team).map_err(|e| say(&e))?;
                    }
                }
            }
        }
        self.forget_settings(id);
        self.forget_breakers(id);
        self.forget_requests(id);
        self.forget_views(id);
        self.cost_views.lock().remove(id);
        self.cost_members.lock().remove(id);
        self.known.lock().retain(|k| k.id != id);
        self.save();
        (self.changed)();
        Ok(())
    }

    /// « Retirer le serveur » of this device (`docs/TEAM-MULTI.md` §6.7): each of its teams goes from this device (its
    /// folder, its keys of the team), then the device's key for the server's account. Nothing is said to the server:
    /// the account keeps its teams, and its other devices keep theirs. `server` is its address, as typed or as a team
    /// names it.
    pub async fn forget_server(&self, server: &str) -> Result<(), String> {
        let (base, host) = self.base_for(server)?;
        let ids: Vec<String> = self
            .known
            .lock()
            .iter()
            .filter(|k| k.host.eq_ignore_ascii_case(&host))
            .map(|k| k.id.clone())
            .collect();
        self.forget_account_pairings(&host).await;
        for id in ids {
            self.forget(&id).await?;
        }
        self.vault().forget_server(&host).map_err(|e| say(&e))?;
        // Its certificate and its kind too: added again, it is proved again (a server installed again at its address).
        crate::servertrust::forget_pin(&self.data(), &base);
        self.changed_certs.lock().remove(&host);
        self.managed.lock().remove(&host);
        (self.changed)();
        Ok(())
    }

    /// The account of this device on a server (`GET /v2/me`): its devices, and its teams with its role in each, those
    /// on this device marked. Signs in with the device's key for the server, kept since its first team there.
    pub async fn server_account(&self, server: &str) -> Result<ServerAccountView, String> {
        let (base, host) = self.base_for(server)?;
        let setup = self.setup(&base, &host)?;
        let me = Team::account(&setup)
            .await
            .map_err(|e| say(&e))?
            .ok_or_else(|| "Cet appareil n’a pas de compte sur ce serveur.".to_string())?;
        let here: Vec<String> = self.known.lock().iter().map(|k| k.id.clone()).collect();
        Ok(ServerAccountView {
            server: host,
            account: hex::encode(&me.account),
            me: hex::encode(&me.device),
            devices: me
                .devices
                .iter()
                .filter(|d| !d.revoked)
                .map(|d| hex::encode(&d.id))
                .collect(),
            pending: me
                .devices
                .iter()
                .filter(|d| !d.revoked && d.pending)
                .map(|d| hex::encode(&d.id))
                .collect(),
            teams: me
                .teams
                .iter()
                .map(|t| {
                    let id = hex::encode(&t.team);
                    ServerAccountTeamView {
                        on_this_device: here.contains(&id),
                        id,
                        role: wire_role_name(t.role),
                    }
                })
                .collect(),
        })
    }

    /// « Prendre le serveur » of a new team server (MT-2, `docs/TEAM-MULTI.md` §5): this device becomes its owner's,
    /// by the owner's key inscribed in its configuration or by the line of its log; nothing is signed, sent nor pinned
    /// before its certificate is proved (`escouade_team::claim`). The device's key for the account there is kept as an
    /// enrolment keeps it. The server's host, and the fingerprint pinned (its own certificate).
    pub async fn claim_server(
        &self,
        url: &str,
        by: escouade_team::claim::By<'_>,
    ) -> Result<TeamClaimed, escouade_team::claim::ClaimError> {
        use escouade_team::claim::ClaimError;
        let (base, host) = address(url).map_err(ClaimError::Reach)?;
        let settings = (self.settings)();
        let data = self.root.parent().unwrap_or(&self.root).to_path_buf();
        let pins = crate::servertrust::pins(&data);
        let net = crate::tls::Net::of(&settings);
        let builder = crate::servertrust::builder_of(&settings);
        // A server installed again at its address (MT-10): its certificate is another, the one pinned signed nothing. It
        // is proved as a new one's, apart; the old pin stays until the claim holds.
        let again = self.refused_now(&base).await.unwrap_or(false);
        let apart = escouade_cert::PinStore::in_memory();
        let way = escouade_cert::client::Way {
            pins: if again { &apart } else { &pins },
            public: crate::tls::verifier(&net),
            builder: &builder,
        };
        let taken =
            escouade_team::claim::claim_for_device(&way, &base, &host, &self.vault(), by).await?;
        if again {
            let origin = escouade_cert::verify::origin_of(&base);
            if let Some((origin, pin)) = origin.and_then(|o| apart.get(&o).map(|p| (o, p))) {
                pins.set(&origin, Some(pin))
                    .map_err(|e| ClaimError::Keychain(e.to_string()))?;
            }
            self.changed_certs.lock().remove(&host);
        }
        self.managed.lock().remove(&host);
        // Its kind retained (EX-1): a team server from now on.
        if let Err(e) =
            crate::servertrust::retain_kind(&data, &base, crate::servertrust::ServerKind::Team)
        {
            log::warn!("teams: the kind of the server claimed is not kept: {e}");
        }
        log::info!("teams: this device claimed the team server {host}");
        (self.changed)();
        Ok(TeamClaimed {
            server: host,
            fingerprint: taken.fingerprint.map(|f| f.display()),
            used_claim_key: taken.used_claim_key,
        })
    }

    /// The keychain the recoveries have of their own.
    fn rescue_vault(&self) -> Vault {
        Vault::new(
            self.rescue_keychain.clone(),
            self.root.join("rescue").join("secrets"),
        )
    }

    fn vault(&self) -> Vault {
        Vault::new(self.keychain.clone(), self.root.join("secrets"))
    }

    /// What the status bar says of a team (§2.5): whether its server answers, and how many changes of this device
    /// wait to go (« Hors ligne · 3 changements en attente »). TS-4 and TS-6 show it.
    pub async fn status(&self, id: &str) -> Result<SyncStatusView, String> {
        let team = self.team(id)?;
        let mut t = team.lock().await;
        let state = t.sync_state();
        Ok(SyncStatusView::of(
            state.online,
            state.pending,
            t.projects().len(),
        ))
    }

    /// Whether a claim of the team came by its live feed since the last call (the Kanban reads the claims again then).
    pub fn take_claim_frame(&self, id: &str) -> bool {
        self.claim_frames.lock().remove(id)
    }

    /// Where a reading of a team is told (the core's Kanban of its projects, TS-6).
    pub fn set_projects_sink(&self, sink: ProjectsSink) {
        *self.on_projects.lock() = Some(sink);
    }

    /// Reads every team not under an alarm, and does what an online device does: forever, every `every`. Each team
    /// also has its live feed (TS-5): a frame of the server (an entry of the team or of a project, a connection come
    /// back, frames dropped) reads it at once; the watch is what is left when the feed cannot connect.
    pub async fn watch(self: Arc<Self>, every: Duration) {
        loop {
            // A team under an alarm is read by a gesture alone, but while its administrator waits for the operator to
            // remove the entry that raised it (MT-10).
            let ids: Vec<String> = self
                .known
                .lock()
                .iter()
                .filter(|k| k.ended.is_none() && (k.alarm.is_none() || !k.drops_asked.is_empty()))
                .map(|k| k.id.clone())
                .collect();
            for id in ids {
                if self.open.lock().contains_key(&id) {
                    self.ensure_live(&id).await;
                    let _ = self.sync_heard(&id).await;
                }
            }
            self.settle_account_pairings().await;
            self.read_managed(false).await;
            tokio::time::sleep(every).await;
        }
    }

    /// Starts the live feed of a team, unless it runs. The task holds the feed alone, never the team: forgetting the
    /// team stops it.
    async fn ensure_live(self: &Arc<Self>, id: &str) {
        if self.live.lock().get(id).is_some_and(|h| !h.is_finished()) {
            return;
        }
        let Some(team) = self.open.lock().get(id).cloned() else {
            return;
        };
        let mut feed = team.lock().await.live();
        drop(team);
        let me = Arc::downgrade(self);
        let key = id.to_string();
        let handle = tokio::spawn(async move {
            // Out of the team (ESC-914): the reading that says so is a task of its own, for it stops this one.
            let revoked = |me: &std::sync::Weak<Teams>| {
                if let Some(teams) = me.upgrade() {
                    let key = key.clone();
                    tokio::spawn(async move { teams.sync_heard(&key).await });
                }
            };
            while let Some(event) = feed.next().await {
                if event == escouade_team::LiveEvent::Revoked {
                    revoked(&me);
                    break;
                }
                let claim =
                    |e: &escouade_team::LiveEvent| matches!(e, escouade_team::LiveEvent::Claim(..));
                let mut claims = claim(&event);
                let mut others = !claims;
                // What the frames say to read again (ESC-615): the streams they name, or everything.
                let mut told: Vec<team_heard::Told> =
                    team_heard::told(&event).into_iter().collect();
                // A burst of frames is read once.
                for _ in 0..50 {
                    match tokio::time::timeout(Duration::from_millis(100), feed.next()).await {
                        Ok(Some(escouade_team::LiveEvent::Revoked)) => {
                            revoked(&me);
                            return;
                        }
                        Ok(None) => return,
                        Ok(Some(e)) => {
                            let c = claim(&e);
                            claims |= c;
                            others |= !c;
                            told.extend(team_heard::told(&e));
                        }
                        Err(_) => break,
                    }
                }
                let Some(teams) = me.upgrade() else { break };
                for t in told {
                    teams.hear(&key, t);
                }
                if claims {
                    teams.claim_frames.lock().insert(key.clone());
                }
                if !teams
                    .known(&key)
                    .is_ok_and(|k| k.alarm.is_none() && k.ended.is_none())
                {
                    continue;
                }
                if others {
                    let _ = teams.sync_heard(&key).await;
                } else {
                    // Claims alone: nothing to read of the streams, the Kanban reads the claims (TS-6).
                    let sink = teams.on_projects.lock().clone();
                    if let Some(sink) = sink {
                        sink(&key);
                    }
                }
            }
        });
        self.live.lock().insert(id.to_string(), handle);
    }
}

/// The teams of this core (TS-3), on the desktop as in `escouade-server` (OE-1: a machine of the team in server mode
/// holds its own): their keys in the core's keychain (a file on a server, which has none), the network of the
/// settings, the data's `teams` folder; their Kanban (TS-6), their docs (TS-9) and their signed settings (TS-13) to
/// the core; read every few seconds, for the invitees an online administrator lets in.
pub fn open_for(core: &Arc<crate::core::Core>) -> Arc<Teams> {
    let teams = {
        let settings = Arc::downgrade(core);
        let hub = Arc::downgrade(core);
        Arc::new(Teams::open(
            core.data.root().join("teams"),
            core.secrets.clone(),
            Arc::new(move || {
                settings
                    .upgrade()
                    .map(|c| c.settings.read().clone())
                    .unwrap_or_default()
            }),
            Arc::new(move || {
                if let Some(core) = hub.upgrade() {
                    core.hub.emit(crate::model::UiEvent::Teams {});
                }
            }),
        ))
    };
    core.set_teams(teams.clone());
    {
        let core = Arc::downgrade(core);
        teams.set_docs_sink(Arc::new(move |id| {
            if let Some(core) = core.upgrade() {
                let id = id.to_string();
                tauri::async_runtime::spawn(async move {
                    core.team_docs_after_read(&id).await;
                });
            }
        }));
    }
    // The requests to enter by the team code (MT-6): the computer's notification and the phones'.
    team_requests::tell_core(&teams, core);
    // The team's signed settings (TS-13): the version in force of each team to the core's locks and projects.
    {
        let core = Arc::downgrade(core);
        teams.set_settings_sink(Arc::new(move |id, name, view| {
            if let Some(core) = core.upgrade() {
                core.apply_team_settings(id, name, view);
            }
        }));
        let started = teams.clone();
        tauri::async_runtime::spawn(async move { started.start_settings().await });
    }
    tauri::async_runtime::spawn(teams.clone().watch(watch_every()));
    teams
}

/// How often the watch reads the teams when their live feed brings nothing: 15 s (the live feed reads them within a
/// second, TS-5), or `ESCOUADE_TEAMS_EVERY_MS` (the end-to-end tests) in a build of development (SEC-13).
pub fn watch_every() -> Duration {
    std::env::var("ESCOUADE_TEAMS_EVERY_MS")
        .ok()
        .filter(|_| cfg!(debug_assertions))
        .and_then(|v| v.parse::<u64>().ok())
        .map_or(Duration::from_secs(15), |ms| {
            Duration::from_millis(ms.max(200))
        })
}

/// A team code where an invitation goes: said, with where it goes (MT-6).
fn code_said(text: &str) -> Result<(), String> {
    match escouade_team::teamcode::parse_link(text) {
        Some(link) => Err(format!(
            "C’est le code d’une équipe de {}, pas une invitation : colle-le dans Réglages › Serveurs › « Rejoindre avec un code ».",
            link.server
        )),
        None => Ok(()),
    }
}

/// A reading of a team that did not fail.
enum Reading {
    Done,
    /// Asked by the code and not in yet (MT-6): nothing of the team to read.
    Waits,
}

/// Reads the projects of the team this device follows (TS-5) and sends what waits: the copies the window will read
/// (TS-6). A project kept to members this device is not among is left aside.
async fn sync_projects(
    t: &mut Team,
    plan: &ReadPlan,
) -> Result<(), (escouade_team::crypto::ProjectId, TeamError)> {
    for project in t.projects() {
        // In the background, a project a frame named alone (`teams_heard.rs`).
        if !plan.reads(&project.0) {
            continue;
        }
        match t.sync_project(project).await {
            Ok(_) | Err(TeamError::NoAccess) | Err(TeamError::NoProject) => {}
            Err(e) => return Err((project, e)),
        }
    }
    Ok(())
}

/// The entry an alarm of a project's journal names, when one does: the one the operator may remove (MT-10).
fn blocking_entry(project: escouade_team::crypto::ProjectId, e: &TeamError) -> Option<DropAsked> {
    match e {
        TeamError::Replayed { seq }
        | TeamError::Reordered { seq }
        | TeamError::Equivocation { seq }
        | TeamError::Forged { seq } => Some(DropAsked {
            project: Some(hex::encode(project.0)),
            seq: *seq,
        }),
        _ => None,
    }
}

/// The synchronization of a team as the status bar says it (§2.5).
#[derive(Clone, Debug, Serialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct SyncStatusView {
    /// The server answered the last call; None before the first.
    pub online: Option<bool>,
    /// The changes of this device waiting to go, every project together.
    pub pending: usize,
    /// The projects of the team this device follows.
    pub projects: usize,
    /// « Hors ligne · 3 changements en attente », « 2 changements en attente », or empty.
    pub label: String,
}

impl SyncStatusView {
    pub fn of(online: Option<bool>, pending: usize, projects: usize) -> SyncStatusView {
        let waiting = match pending {
            0 => String::new(),
            1 => "1 changement en attente".to_string(),
            n => format!("{n} changements en attente"),
        };
        let label = match (online, waiting.is_empty()) {
            (Some(false), true) => "Hors ligne".to_string(),
            (Some(false), false) => format!("Hors ligne · {waiting}"),
            _ => waiting,
        };
        SyncStatusView {
            online,
            pending,
            projects,
            label,
        }
    }
}

fn words_of(w: [&'static str; 6]) -> Vec<String> {
    words(w)
}

fn random_id() -> [u8; 16] {
    let mut b = [0u8; 16];
    getrandom::fill(&mut b).expect("the system gives randomness");
    b
}

fn hex_id(text: &str) -> Result<[u8; 16], String> {
    let mut out = [0u8; 16];
    hex::decode_to_slice(text, &mut out).map_err(|_| "an id".to_string())?;
    Ok(out)
}
