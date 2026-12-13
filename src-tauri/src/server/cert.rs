//! How escouade-server serves its remote API (EX-0, `docs/TEAM-MULTI.md` § 4.5): https always, but on the loopback.
//!
//! - on a Unix socket (`--socket`) or the loopback (`127.0.0.1`, the default): http, from this machine alone;
//! - a certificate given (`--tls-cert`, `--tls-key`): served; a server that held its own certificate passes to it by a
//!   statement its own key signs, and its own key is erased (the devices that pinned it follow, and stop pinning);
//! - behind a proxy (`--behind-proxy`, or the names and addresses of a TLS proxy: `--allow-host`, `--trust-proxy`):
//!   http on the deployment's network, for the proxy alone;
//! - else, on another address (`--listen`): **its own certificate**, drawn at the first start in the data folder's
//!   `tls/` (ECDSA P-256, 20 years, the names of `ESCOUADE_TLS_NAMES` or the machine's), its fingerprint written in the
//!   log at each start. Its key never leaves: no command of the API gives it, the backup leaves `tls/key.pem` out.

use std::net::IpAddr;
use std::path::Path;
use std::sync::Arc;

use anyhow::Result;
use escouade_cert::own::{self, OwnCert};
use escouade_cert::{Kind, TlsMode};

use super::{Invalid, TlsArgs};

/// What the API is served with.
#[derive(Default)]
pub struct Serving {
    pub tls: Option<Arc<rustls::ServerConfig>>,
    pub mode: Option<TlsMode>,
    pub own: Option<Arc<OwnCert>>,
}

impl Serving {
    /// The scheme of its WebSocket, for the log.
    pub fn scheme(&self) -> &'static str {
        if self.tls.is_some() {
            "wss"
        } else {
            "ws"
        }
    }
}

/// What a server on the loopback is served with: http, as always, or its own certificate as on a host
/// (`ESCOUADE_SERVER_TEST_OWN_TLS=1` of a build of development, EX-3: the tests reach it in wss without listening
/// elsewhere). Never read from a socket: a Unix socket stays http.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Loopback {
    #[default]
    Http,
    OwnCertificate,
}

/// The choice of § 4.5: `tls` (a certificate given, behind a proxy), `listen` (another address than the loopback),
/// `socket` (a Unix socket), `proxied` (a TLS proxy named by `--allow-host` or `--trust-proxy`), `data` (where its own
/// certificate is kept), `names` (its names), `loopback` (what the loopback is served with).
pub fn serving(
    tls: &TlsArgs,
    listen: Option<IpAddr>,
    socket: bool,
    proxied: bool,
    data: &Path,
    names: &[String],
    loopback: Loopback,
) -> Result<Serving> {
    match (&tls.cert, &tls.key) {
        (Some(cert), Some(key)) => {
            let config = own::given_config(cert, key).map_err(|e| {
                Invalid(tr!(
                    "--tls-cert, --tls-key : {e}",
                    "--tls-cert, --tls-key: {e}"
                ))
            })?;
            if let Ok(to) = own::fingerprint_of_pem_file(cert) {
                match own::retire(data, &to) {
                    Ok(Some(r)) => log::info!(
                        "escouade-server: passed from its own certificate to the one given, signed by its own key (erased): {} → {}",
                        r.old,
                        r.new
                    ),
                    Ok(None) => {}
                    Err(e) => log::warn!("escouade-server: its own certificate not retired: {e}"),
                }
            }
            return Ok(Serving {
                tls: Some(config),
                mode: Some(TlsMode::Public),
                own: None,
            });
        }
        (None, None) => {}
        _ => {
            return Err(Invalid(tr!(
                "--tls-cert et --tls-key vont ensemble",
                "--tls-cert and --tls-key go together"
            ))
            .into())
        }
    }
    let local = listen.is_none_or(|ip| ip.is_loopback());
    if socket || (local && loopback == Loopback::Http) {
        return Ok(Serving::default());
    }
    if tls.behind_proxy || proxied {
        return Ok(Serving {
            tls: None,
            mode: Some(TlsMode::Public),
            own: None,
        });
    }
    let (cert, drawn) = OwnCert::load_or_create(data, Kind::Run, names).map_err(|e| {
        anyhow::anyhow!(
            "its own certificate in {}: {e}",
            data.join(own::DIR).display()
        )
    })?;
    let fingerprint = cert.fingerprint();
    if drawn {
        log::info!(
            "escouade-server: its own certificate is drawn (ECDSA P-256, 20 years) for {}",
            names.join(", ")
        );
    }
    let line = tr!(
        "Le certificat propre du serveur : empreinte {} (courte : {}). Escouade montre la même avant de s’y fier.",
        "The server's own certificate: fingerprint {} (short: {}). Escouade shows the same before it trusts it.",
        fingerprint.display(),
        fingerprint.short()
    );
    eprintln!("{line}");
    log::info!("{line}");
    Ok(Serving {
        tls: Some(cert.server_config()),
        mode: Some(TlsMode::Own),
        own: Some(Arc::new(cert)),
    })
}
