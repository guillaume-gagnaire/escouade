//! How the server is served (EX-0, `docs/TEAM-MULTI.md` § 4.5): https always, but in development on the loopback.
//!
//! - a certificate given (`--tls-cert`, `--tls-key`): served; a server that held its own certificate passes to it by a
//!   statement its own key signs, and its own key is erased (the clients that pinned it follow, and stop pinning);
//! - behind a proxy (`--behind-proxy`, or `--trust-proxy`): http on the deployment's network, for the proxy alone;
//! - on the loopback (`127.0.0.1`, `::1`): http, for development;
//! - else **its own certificate**, drawn at the first start in `<data>/tls` (ECDSA P-256, 20 years, the names of
//!   `ESCOUADE_TLS_NAMES` or the machine's), its fingerprint written in the log at each start. Its key never leaves the
//!   data folder: no route gives it, and a backup of the base and the files leaves `tls/` out.

use std::path::Path;
use std::sync::Arc;

use escouade_cert::own::{self, OwnCert};
use escouade_cert::{Kind, TlsMode};

/// What `serve` is served with: its TLS (None in http), what `/.well-known/escouade` says, its own certificate.
pub struct Serving {
    pub tls: Option<Arc<rustls::ServerConfig>>,
    pub mode: Option<TlsMode>,
    pub own: Option<Arc<OwnCert>>,
}

impl Serving {
    /// For the log.
    pub fn label(&self) -> &'static str {
        match self.mode {
            Some(TlsMode::Own) => "own certificate",
            Some(TlsMode::Public) if self.tls.is_some() => "certificate given",
            Some(TlsMode::Public) => "http, behind a proxy",
            None => "http, on the loopback alone",
        }
    }
}

/// The choice of § 4.5, from the options: `cert` and `key` (a certificate given), `behind_proxy`, `loopback` (the
/// address listened on is the loopback's), `data` (where its own certificate is kept), `names` (its names).
pub fn serving(
    cert: Option<&Path>,
    key: Option<&Path>,
    behind_proxy: bool,
    loopback: bool,
    data: &Path,
    names: &[String],
) -> Result<Serving, String> {
    match (cert, key) {
        (Some(cert), Some(key)) => {
            let tls =
                crate::transport::listen::tls_config(cert, key).map_err(|e| format!("TLS: {e}"))?;
            if let Ok(to) = own::fingerprint_of_pem_file(cert) {
                match own::retire(data, &to) {
                    Ok(Some(r)) => tracing::info!(
                        old = %r.old,
                        new = %r.new,
                        "the server passed from its own certificate to the one given, signed by its own key (erased)"
                    ),
                    Ok(None) => {}
                    Err(e) => tracing::warn!(error = %e, "its own certificate not retired"),
                }
            }
            Ok(Serving {
                tls: Some(tls),
                mode: Some(TlsMode::Public),
                own: None,
            })
        }
        (None, None) if behind_proxy => Ok(Serving {
            tls: None,
            mode: Some(TlsMode::Public),
            own: None,
        }),
        (None, None) if loopback => Ok(Serving {
            tls: None,
            mode: None,
            own: None,
        }),
        (None, None) => {
            let (cert, drawn) = OwnCert::load_or_create(data, Kind::Team, names)
                .map_err(|e| format!("its own certificate in {}: {e}", data.display()))?;
            let fingerprint = cert.fingerprint();
            if drawn {
                tracing::info!(
                    names = %names.join(","),
                    "the server's own certificate is drawn (ECDSA P-256, 20 years)"
                );
            }
            tracing::info!(
                fingerprint = %fingerprint.display(),
                short = %fingerprint.short(),
                "the server's own certificate: Escouade shows the same fingerprint before it trusts it"
            );
            Ok(Serving {
                tls: Some(cert.server_config()),
                mode: Some(TlsMode::Own),
                own: Some(Arc::new(cert)),
            })
        }
        _ => Err("--tls-cert and --tls-key go together".into()),
    }
}
