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
    /// The address answers by sending elsewhere (ESC-909): a server of Escouade never does, and what is sent to it (a
    /// token, a code, a request) is for that address alone. `to`: the origin and the path it names, empty when none.
    Redirects { host: String, to: String },
    /// The file of the pins is there and cannot be read (ESC-909): whether this server had its own certificate is not
    /// known any more, so a public one is not enough until the person says so again.
    PinsUnreadable { host: String },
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
            (Refusal::Redirects { host, to }, true) if to.is_empty() => format!(
                "{host} renvoie vers une autre adresse. Escouade ne suit pas les redirections d’un serveur : donne l’adresse du serveur lui-même."
            ),
            (Refusal::Redirects { host, to }, false) if to.is_empty() => format!(
                "{host} sends to another address. Escouade follows no redirect of a server: give the address of the server itself."
            ),
            (Refusal::Redirects { host, to }, true) => format!(
                "{host} renvoie vers {to}. Escouade ne suit pas les redirections d’un serveur : donne l’adresse du serveur lui-même."
            ),
            (Refusal::Redirects { host, to }, false) => format!(
                "{host} sends to {to}. Escouade follows no redirect of a server: give the address of the server itself."
            ),
            (Refusal::PinsUnreadable { host }, true) => format!(
                "Le fichier des empreintes des serveurs est illisible sur cet ordinateur. Escouade ne se connecte plus à {host} tant que tu ne l’as pas prouvé de nouveau."
            ),
            (Refusal::PinsUnreadable { host }, false) => format!(
                "The file of the servers’ fingerprints cannot be read on this computer. Escouade no longer connects to {host} until you prove it again."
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
            Refusal::Redirects { .. } => "redirect",
            Refusal::PinsUnreadable { .. } => "pins-unreadable",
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
