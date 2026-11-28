//! A `GET` over HTTPS for the update (RP-6, § 4.7): `escouade-connector.json` and the release's files, through the
//! company's proxy (`proxy` of `connector.toml`, else `HTTPS_PROXY` and `NO_PROXY`) and with its authorities, as the
//! channel to the server. Nothing else: the update is the only connection the connector makes besides its server, its
//! proxy and the hosts of its ceiling, and only when it is asked (`update`, `auto_update = true`).
//!
//! HTTPS alone; plain HTTP to the loopback in a build of development only (the tests' fake release). The redirections
//! of the releases (GitHub sends to its storage) are followed, 5 at most, HTTPS to HTTPS.

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use escouade_connector_proto::transport::{self, ClientConfig, Proxy};
use tokio::io::{AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt};
use tokio::net::TcpStream;
use tokio_rustls::rustls;
use tokio_rustls::rustls::pki_types::ServerName;
use tokio_rustls::TlsConnector;

/// A file of a release is 64 MiB at most (the program is about 8).
pub const MAX_BODY: usize = 64 << 20;
/// One file, its redirections included.
pub const TIMEOUT: Duration = Duration::from_secs(300);
const MAX_REDIRECTS: usize = 5;

/// How the connector goes out: its proxy, its authorities.
#[derive(Clone, Debug, Default)]
pub struct Way {
    /// The proxy of `connector.toml`; `None`: `HTTPS_PROXY` and `NO_PROXY`, else directly.
    pub proxy: Option<Proxy>,
    pub authorities: Option<PathBuf>,
    /// The system's authorities and Mozilla's (`false` in the tests: the file alone).
    pub system_roots: bool,
}

pub type Got<'a> = Pin<Box<dyn Future<Output = Result<Vec<u8>, String>> + Send + 'a>>;

/// What reads a file of the releases: [`Https`], or the tests' fake release.
pub trait Fetch: Send + Sync + 'static {
    fn get<'a>(&'a self, way: &'a Way, url: &'a str) -> Got<'a>;
}

/// The real one.
pub struct Https;

impl Fetch for Https {
    fn get<'a>(&'a self, way: &'a Way, url: &'a str) -> Got<'a> {
        Box::pin(async move {
            tokio::time::timeout(TIMEOUT, get(way, url))
                .await
                .map_err(|_| format!("{url}: no answer in time"))?
        })
    }
}

enum Answer {
    Body(Vec<u8>),
    Redirect(String),
}

async fn get(way: &Way, url: &str) -> Result<Vec<u8>, String> {
    let mut url = url.to_string();
    for _ in 0..=MAX_REDIRECTS {
        match once(way, &url).await? {
            Answer::Body(b) => return Ok(b),
            Answer::Redirect(to) => url = to,
        }
    }
    Err(format!("{url}: more than {MAX_REDIRECTS} redirections"))
}

fn loopback(host: &str) -> bool {
    host == "localhost"
        || host
            .parse::<std::net::IpAddr>()
            .is_ok_and(|ip| ip.is_loopback())
}

async fn once(way: &Way, text: &str) -> Result<Answer, String> {
    let url = url::Url::parse(text).map_err(|e| format!("{text}: {e}"))?;
    let host = url
        .host_str()
        .ok_or_else(|| format!("{text}: no host"))?
        .trim_start_matches('[')
        .trim_end_matches(']')
        .to_string();
    let plain = match url.scheme() {
        "https" => false,
        "http" if cfg!(debug_assertions) && loopback(&host) => true,
        _ => return Err(format!("{text}: an https:// address alone")),
    };
    let port = url.port_or_known_default().unwrap_or(443);
    let authority = match (url.port(), host.contains(':')) {
        (Some(p), true) => format!("[{host}]:{p}"),
        (Some(p), false) => format!("{host}:{p}"),
        (None, true) => format!("[{host}]"),
        (None, false) => host.clone(),
    };
    let path = &url[url::Position::BeforePath..url::Position::AfterQuery];
    let head = format!(
        "GET {path} HTTP/1.1\r\nHost: {authority}\r\nUser-Agent: escouade-connector/{}\r\nAccept: */*\r\nAccept-Encoding: identity\r\nConnection: close\r\n\r\n",
        env!("CARGO_PKG_VERSION")
    );
    let proxy = match (&way.proxy, plain) {
        (_, true) => None,
        (Some(p), false) => Some(p.clone()),
        (None, false) => Proxy::from_env(&host).and_then(Result::ok),
    };
    let tcp = match &proxy {
        Some(p) => transport::tunnel(p, &host, port)
            .await
            .map_err(|e| e.to_string())?,
        None => TcpStream::connect((host.as_str(), port))
            .await
            .map_err(|e| format!("{host}:{port}: {e}"))?,
    };
    let raw = if plain {
        exchange(tcp, &head).await?
    } else {
        let mut c = ClientConfig::new(text);
        c.authorities = way.authorities.clone();
        c.system_roots = way.system_roots;
        let roots = transport::root_store(&c).map_err(|e| e.to_string())?;
        let tls = rustls::ClientConfig::builder_with_provider(Arc::new(
            rustls::crypto::ring::default_provider(),
        ))
        .with_safe_default_protocol_versions()
        .map_err(|e| e.to_string())?
        .with_root_certificates(roots)
        .with_no_client_auth();
        let name = ServerName::try_from(host.clone())
            .map_err(|_| format!("{host} is not a name for TLS"))?;
        let stream = TlsConnector::from(Arc::new(tls))
            .connect(name, tcp)
            .await
            .map_err(|e| format!("TLS with {host}: {e}"))?;
        exchange(stream, &head).await?
    };
    answer(&url, &raw)
}

async fn exchange<S: AsyncRead + AsyncWrite + Unpin>(
    mut s: S,
    head: &str,
) -> Result<Vec<u8>, String> {
    s.write_all(head.as_bytes())
        .await
        .map_err(|e| e.to_string())?;
    s.flush().await.map_err(|e| e.to_string())?;
    let mut out = Vec::new();
    let mut buf = vec![0u8; 64 * 1024];
    loop {
        match s.read(&mut buf).await {
            Ok(0) => break,
            Ok(n) => {
                out.extend_from_slice(&buf[..n]);
                if out.len() > MAX_BODY + 64 * 1024 {
                    return Err(format!("more than {} MiB", MAX_BODY >> 20));
                }
            }
            // A TLS closed without its close_notify: what was read stands (its length is checked below).
            Err(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            Err(e) => return Err(e.to_string()),
        }
    }
    Ok(out)
}

/// The answer `raw` to a `GET` of `url`: its body, or where it sends.
fn answer(url: &url::Url, raw: &[u8]) -> Result<Answer, String> {
    let end = raw
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .ok_or_else(|| format!("{url}: not an HTTP answer"))?;
    let head = String::from_utf8_lossy(&raw[..end]);
    let body = &raw[end + 4..];
    let mut lines = head.split("\r\n");
    let status: u16 = lines
        .next()
        .and_then(|l| l.split_whitespace().nth(1))
        .and_then(|s| s.parse().ok())
        .ok_or_else(|| format!("{url}: not an HTTP answer"))?;
    let header = |name: &str| {
        head.split("\r\n").skip(1).find_map(|l| {
            let (k, v) = l.split_once(':')?;
            k.trim()
                .eq_ignore_ascii_case(name)
                .then(|| v.trim().to_string())
        })
    };
    if matches!(status, 301 | 302 | 303 | 307 | 308) {
        let to = header("location").ok_or_else(|| format!("{url}: {status} without Location"))?;
        let to = url.join(&to).map_err(|e| format!("{url}: {to}: {e}"))?;
        if to.scheme() != "https" && url.scheme() == "https" {
            return Err(format!("{url}: sent to {to}, not HTTPS"));
        }
        return Ok(Answer::Redirect(to.to_string()));
    }
    if status != 200 {
        return Err(format!("{url}: HTTP {status}"));
    }
    let chunked =
        header("transfer-encoding").is_some_and(|v| v.to_ascii_lowercase().contains("chunked"));
    let body = if chunked {
        dechunk(body).ok_or_else(|| format!("{url}: a chunked body cut short"))?
    } else {
        body.to_vec()
    };
    if let Some(len) = header("content-length").and_then(|v| v.parse::<usize>().ok()) {
        if !chunked && body.len() != len {
            return Err(format!("{url}: {} bytes of {len}", body.len()));
        }
    }
    if body.len() > MAX_BODY {
        return Err(format!("{url}: more than {} MiB", MAX_BODY >> 20));
    }
    Ok(Answer::Body(body))
}

fn dechunk(mut b: &[u8]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    loop {
        let eol = b.windows(2).position(|w| w == b"\r\n")?;
        let size = std::str::from_utf8(&b[..eol]).ok()?;
        let size = usize::from_str_radix(size.split(';').next()?.trim(), 16).ok()?;
        b = &b[eol + 2..];
        if size == 0 {
            return Some(out);
        }
        if b.len() < size + 2 {
            return None;
        }
        out.extend_from_slice(&b[..size]);
        b = &b[size + 2..];
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(raw: &str) -> Result<Vec<u8>, String> {
        let url = url::Url::parse("https://example.test/a").unwrap();
        match answer(&url, raw.as_bytes())? {
            Answer::Body(b) => Ok(b),
            Answer::Redirect(to) => Err(format!("redirect {to}")),
        }
    }

    #[test]
    fn answers_are_read() {
        assert_eq!(
            body("HTTP/1.1 200 OK\r\nContent-Length: 5\r\n\r\nhello").unwrap(),
            b"hello"
        );
        assert_eq!(
            body("HTTP/1.1 200 OK\r\nTransfer-Encoding: chunked\r\n\r\n3\r\nhel\r\n2;x\r\nlo\r\n0\r\n\r\n")
                .unwrap(),
            b"hello"
        );
        assert!(body("HTTP/1.1 200 OK\r\nContent-Length: 9\r\n\r\nhello")
            .unwrap_err()
            .contains("5 bytes of 9"));
        assert!(body("HTTP/1.1 404 Not Found\r\n\r\n")
            .unwrap_err()
            .contains("HTTP 404"));
        assert_eq!(
            body("HTTP/1.1 302 Found\r\nLocation: https://objects.test/x?sig=1\r\n\r\n")
                .unwrap_err(),
            "redirect https://objects.test/x?sig=1"
        );
        assert!(
            body("HTTP/1.1 302 Found\r\nLocation: http://objects.test/x\r\n\r\n")
                .unwrap_err()
                .contains("not HTTPS")
        );
    }

    #[tokio::test]
    async fn plain_http_is_refused_out_of_the_loopback() {
        let e = get(&Way::default(), "http://example.test/latest.json")
            .await
            .unwrap_err();
        assert!(e.contains("an https:// address alone"), "{e}");
    }
}
