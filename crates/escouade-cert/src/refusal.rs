//! The refusals of §4.4 that https brings, in the words the user reads, and the rule of the addresses: https (wss)
//! alone, http (ws) to `localhost`, `127.0.0.1` and `[::1]` alone, for development.

use std::fmt;

/// Why Escouade does not go on with a server.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// An `http://` (`ws://`) address elsewhere than the loopback.
    Http,
    /// Neither a valid public certificate, nor a server's own.
    BadCertificate { host: String },
    /// A pinned certificate that changed without being signed by the old one.
    ChangedUnsigned { host: String },
    /// A server's own certificate, no proof of it yet: nothing secret leaves.
    NeedsProof { host: String },
}

impl Refusal {
    /// In French (`french`) or in English.
    pub fn text(&self, french: bool) -> String {
        match (self, french) {
            (Refusal::Http, true) => {
                "Escouade ne se connecte qu’en https. Donne l’adresse en https:// du serveur.".into()
            }
            (Refusal::Http, false) => {
                "Escouade connects over https alone. Give the server’s https:// address.".into()
            }
            (Refusal::BadCertificate { host }, true) => format!(
                "Le certificat de {host} n’est pas valable : Escouade ne s’y connecte pas."
            ),
            (Refusal::BadCertificate { host }, false) => {
                format!("The certificate of {host} is not valid: Escouade does not connect to it.")
            }
            (Refusal::ChangedUnsigned { host }, true) => format!(
                "Le certificat de {host} a changé sans être signé par l’ancien. Ce n’est peut-être pas ton serveur. S’il a été réinstallé, retire-le et ajoute-le de nouveau."
            ),
            (Refusal::ChangedUnsigned { host }, false) => format!(
                "The certificate of {host} changed without being signed by the old one. It may not be your server. If it was installed again, remove it and add it again."
            ),
            (Refusal::NeedsProof { host }, true) => format!(
                "{host} a son propre certificat. Pour s’y fier, Escouade a besoin du code de prise de son journal, ou de son empreinte."
            ),
            (Refusal::NeedsProof { host }, false) => format!(
                "{host} has its own certificate. To trust it, Escouade needs the claim code of its log, or its fingerprint."
            ),
        }
    }

    /// A short name for the logs and the clients that read a code.
    pub fn code(&self) -> &'static str {
        match self {
            Refusal::Http => "http",
            Refusal::BadCertificate { .. } => "certificate",
            Refusal::ChangedUnsigned { .. } => "certificate-changed",
            Refusal::NeedsProof { .. } => "certificate-proof",
        }
    }
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.text(false))
    }
}

impl std::error::Error for Refusal {}

/// The host of `url` (`scheme://[user@]host[:port]/…`), lower case, an IPv6 address without its brackets.
pub fn host_of(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let authority = authority.rsplit('@').next().unwrap_or(authority);
    let host = if let Some(v6) = authority.strip_prefix('[') {
        v6.split(']').next().unwrap_or("")
    } else {
        authority.split(':').next().unwrap_or("")
    };
    (!host.is_empty()).then(|| host.trim_end_matches('.').to_ascii_lowercase())
}

/// The loopback names http is still spoken to, for development.
pub fn is_local(host: &str) -> bool {
    matches!(host, "localhost" | "127.0.0.1" | "::1")
}

/// The address may be reached: https or wss anywhere, http or ws to the loopback alone ([`Refusal::Http`] else).
/// Another scheme, or no host, is refused the same way: Escouade speaks https to its servers.
pub fn check_url(url: &str) -> Result<(), Refusal> {
    let scheme = url
        .split_once("://")
        .map(|(s, _)| s.to_ascii_lowercase())
        .unwrap_or_default();
    let host = host_of(url).ok_or(Refusal::Http)?;
    match scheme.as_str() {
        "https" | "wss" => Ok(()),
        "http" | "ws" if is_local(&host) => Ok(()),
        _ => Err(Refusal::Http),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn http_is_refused_but_to_the_loopback() {
        for ok in [
            "https://team.acme.fr",
            "wss://10.0.0.5:46480/remote",
            "http://127.0.0.1:8443",
            "http://localhost:4120/v1",
            "ws://[::1]:46480/remote",
            "HTTPS://Team.Acme.fr/",
        ] {
            assert_eq!(check_url(ok), Ok(()), "{ok}");
        }
        for refused in [
            "http://team.acme.fr",
            "http://10.0.0.5:8443",
            "ws://vm.tailnet.ts.net/remote",
            "http://127.0.0.2",
            "http://localhost.acme.fr",
            "http://user@team.acme.fr",
            "ftp://team.acme.fr",
            "team.acme.fr",
        ] {
            assert_eq!(check_url(refused), Err(Refusal::Http), "{refused}");
        }
        assert_eq!(
            Refusal::Http.text(true),
            "Escouade ne se connecte qu’en https. Donne l’adresse en https:// du serveur."
        );
    }
}
