//! The gate of the local proxy. On a phone, every app reaches 127.0.0.1: the proxy forwards a connection only if its
//! first request names the session's secret as the first segment of its path (`GET /<secret>/remote HTTP/1.1`), and
//! takes the secret out before it goes into the tunnel (`GET /remote HTTP/1.1`). The app's WebView knows the secret
//! (the plugin gives it the address); another app does not. Behind it, the API still asks for the device's token:
//! the proxy writes it itself (ESC-570, SR1-15), in the header [`DEVICE_HEADER`] after the first line, so that the
//! WebView's JavaScript never holds it (its handshake gives an empty one).
//!
//! It writes the `Host` too (ESC-97): the WebView names the proxy (`Host: 127.0.0.1:<port>`), the API wants its own
//! address (`10.77.0.1` in the tunnel, the address typed for a direct one): the API refuses a `Host` of elsewhere
//! against DNS rebinding. So the proxy waits for the whole head of the request (a few hundred bytes from the WebView)
//! and sends it with the API's `Host`, one alone.

use subtle::ConstantTimeEq;

/// The header the proxy writes the device's token in (`src-tauri/src/remoteapi/proto.rs`, `DEVICE_HEADER`).
pub const DEVICE_HEADER: &str = "X-Escouade-Device";

/// The longest head read before giving up (a WebSocket's is a few hundred bytes).
pub const MAX_LINE: usize = 8 * 1024;

/// The `Host` of the API at `host:port`, as a client writes it: the port left out when it is HTTP's (80).
pub fn host_of(host: &str, port: u16) -> String {
    if port == 80 {
        host.to_string()
    } else {
        format!("{host}:{port}")
    }
}

/// What is sent back to a connection that does not name the secret, before closing it.
pub const REFUSAL: &[u8] =
    b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\nConnection: close\r\n\r\n";

#[derive(Debug, PartialEq, Eq)]
pub enum Gate {
    /// The first line is not whole yet.
    NeedMore,
    /// The bytes to send into the tunnel: the first line without the secret, then what followed it.
    Pass(Vec<u8>),
    /// Not the secret, or not a request.
    Refuse,
}

/// Looks at the first bytes of a connection (all of them read so far); `token`: the device's, written in the request
/// (a token that is not a header's printable text is not written); `host`: the API's `Host`, written in place of the
/// request's (none: the request's kept, its first line enough). A `host` that is not a header's printable text is
/// refused: the proxy never sends a request it could not name.
pub fn check(buf: &[u8], secret: &str, token: Option<&str>, host: Option<&str>) -> Gate {
    let Some(end) = buf.windows(2).position(|w| w == b"\r\n") else {
        return if buf.len() >= MAX_LINE {
            Gate::Refuse
        } else {
            Gate::NeedMore
        };
    };
    let line = &buf[..end];
    let mut parts = line.splitn(3, |&b| b == b' ');
    let (Some(method), Some(target), Some(version)) = (parts.next(), parts.next(), parts.next())
    else {
        return Gate::Refuse;
    };
    if method.is_empty() || !version.starts_with(b"HTTP/") {
        return Gate::Refuse;
    }
    let Some(path) = target.strip_prefix(b"/") else {
        return Gate::Refuse;
    };
    let cut = path
        .iter()
        .position(|&b| b == b'/' || b == b'?')
        .unwrap_or(path.len());
    let (given, rest) = path.split_at(cut);
    if given.len() != secret.len() || !bool::from(given.ct_eq(secret.as_bytes())) {
        return Gate::Refuse;
    }
    // With a `Host` to write, the whole head: where it ends (its blank line; the first line's end may begin it).
    let head_end = match host {
        None => None,
        Some(h) if h.is_empty() || !h.bytes().all(|b| b.is_ascii_graphic()) => return Gate::Refuse,
        Some(_) => match buf[end..].windows(4).position(|w| w == b"\r\n\r\n") {
            Some(at) => Some(end + at),
            None if buf.len() >= MAX_LINE => return Gate::Refuse,
            None => return Gate::NeedMore,
        },
    };
    let mut out = Vec::with_capacity(buf.len() + 64);
    out.extend_from_slice(method);
    out.push(b' ');
    if !rest.starts_with(b"/") {
        out.push(b'/');
    }
    out.extend_from_slice(rest);
    out.push(b' ');
    out.extend_from_slice(version);
    if let Some(t) = token.filter(|t| !t.is_empty() && t.bytes().all(|b| b.is_ascii_graphic())) {
        out.extend_from_slice(b"\r\n");
        out.extend_from_slice(DEVICE_HEADER.as_bytes());
        out.extend_from_slice(b": ");
        out.extend_from_slice(t.as_bytes());
    }
    let (Some(host), Some(head_end)) = (host, head_end) else {
        out.extend_from_slice(&buf[end..]);
        return Gate::Pass(out);
    };
    // The headers as they came, every `Host` left out, then the API's alone.
    let headers = buf.get(end + 2..head_end).unwrap_or_default();
    for line in headers
        .split(|&b| b == b'\n')
        .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
    {
        if !line.is_empty() && !is_host(line) {
            out.extend_from_slice(b"\r\n");
            out.extend_from_slice(line);
        }
    }
    out.extend_from_slice(b"\r\nHost: ");
    out.extend_from_slice(host.as_bytes());
    out.extend_from_slice(&buf[head_end..]);
    Gate::Pass(out)
}

/// A header line of `Host` (its name in any case, spaces before the colon allowed).
fn is_host(line: &[u8]) -> bool {
    line.iter()
        .position(|&b| b == b':')
        .is_some_and(|colon| line[..colon].trim_ascii().eq_ignore_ascii_case(b"host"))
}

#[cfg(test)]
mod tests {
    use super::*;

    const S: &str = "Zm9vYmFyYmF6cXV4";

    fn pass(input: &str) -> String {
        match check(input.as_bytes(), S, None, None) {
            Gate::Pass(out) => String::from_utf8(out).unwrap(),
            other => panic!("{input:?}: {other:?}"),
        }
    }

    #[test]
    fn takes_the_secret_out_of_the_path() {
        assert_eq!(
            pass(&format!(
                "GET /{S}/remote HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
            )),
            "GET /remote HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n"
        );
        assert_eq!(
            pass(&format!("GET /{S} HTTP/1.1\r\n")),
            "GET / HTTP/1.1\r\n"
        );
        assert_eq!(
            pass(&format!("GET /{S}/ HTTP/1.1\r\n")),
            "GET / HTTP/1.1\r\n"
        );
        assert_eq!(
            pass(&format!("GET /{S}?a=1 HTTP/1.1\r\n")),
            "GET /?a=1 HTTP/1.1\r\n"
        );
        // What follows the first line goes on as it is, a WebSocket frame sent early included.
        assert_eq!(
            pass(&format!("POST /{S}/x HTTP/1.1\r\n\r\n\u{1}")),
            "POST /x HTTP/1.1\r\n\r\n\u{1}"
        );
    }

    #[test]
    fn waits_for_the_whole_first_line() {
        assert_eq!(check(b"", S, None, None), Gate::NeedMore);
        assert_eq!(
            check(format!("GET /{S}/remote HT").as_bytes(), S, None, None),
            Gate::NeedMore
        );
        assert_eq!(
            check(
                format!("GET /{S}/remote HTTP/1.1\r").as_bytes(),
                S,
                None,
                None
            ),
            Gate::NeedMore
        );
        assert_eq!(check(&vec![b'a'; MAX_LINE], S, None, None), Gate::Refuse);
    }

    #[test]
    fn writes_the_device_s_token_after_the_first_line_and_never_a_broken_one() {
        let pass = |token: Option<&str>| match check(
            format!("GET /{S}/remote HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n").as_bytes(),
            S,
            token,
            None,
        ) {
            Gate::Pass(out) => String::from_utf8(out).unwrap(),
            other => panic!("{other:?}"),
        };
        assert_eq!(
            pass(Some("tok_EN-1")),
            "GET /remote HTTP/1.1\r\nX-Escouade-Device: tok_EN-1\r\nHost: 127.0.0.1\r\n\r\n"
        );
        // None, empty, or a text that would break the request: nothing written.
        for t in [None, Some(""), Some("a\r\nHost: x"), Some("a b")] {
            assert_eq!(
                pass(t),
                "GET /remote HTTP/1.1\r\nHost: 127.0.0.1\r\n\r\n",
                "{t:?}"
            );
        }
    }

    #[test]
    fn refuses_without_the_secret() {
        for bad in [
            "GET /remote HTTP/1.1\r\n".to_string(),
            "GET / HTTP/1.1\r\n".to_string(),
            format!("GET /{S}x/remote HTTP/1.1\r\n"),
            format!("GET /x{S}/remote HTTP/1.1\r\n"),
            format!("GET /{}/remote HTTP/1.1\r\n", &S[..S.len() - 1]),
            format!("GET //{S}/remote HTTP/1.1\r\n"),
            format!("GET {S}/remote HTTP/1.1\r\n"),
            format!("GET http://x/{S}/remote HTTP/1.1\r\n"),
            format!("GET /{S}/remote\r\n"),
            format!("GET /{S}/remote SSH-2.0\r\n"),
            format!(" /{S}/remote HTTP/1.1\r\n"),
            "SSH-2.0-OpenSSH_9.6\r\n".to_string(),
        ] {
            assert_eq!(
                check(bad.as_bytes(), S, Some("t"), None),
                Gate::Refuse,
                "{bad:?}"
            );
        }
    }

    /// The head of Android's WebView, as it reaches the proxy (ESC-97: its `Host` names the proxy).
    fn webview(host_line: &str) -> String {
        format!(
            "GET /{S}/remote HTTP/1.1\r\n{host_line}Connection: Upgrade\r\nUpgrade: websocket\r\n\
             Origin: https://app.escouade.invalid\r\nSec-WebSocket-Version: 13\r\n\
             Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\n\r\n"
        )
    }

    fn rewritten(input: &str, host: &str) -> String {
        match check(input.as_bytes(), S, Some("tok-1"), Some(host)) {
            Gate::Pass(out) => String::from_utf8(out).unwrap(),
            other => panic!("{input:?}: {other:?}"),
        }
    }

    #[test]
    fn writes_the_api_s_host_in_place_of_the_webview_s() {
        let expected = |host: &str| {
            format!(
                "GET /remote HTTP/1.1\r\nX-Escouade-Device: tok-1\r\nConnection: Upgrade\r\nUpgrade: websocket\r\n\
                 Origin: https://app.escouade.invalid\r\nSec-WebSocket-Version: 13\r\n\
                 Sec-WebSocket-Key: dGhlIHNhbXBsZSBub25jZQ==\r\nHost: {host}\r\n\r\n"
            )
        };
        // The proxy's Host, in any case and form, given twice, or none: the API's alone.
        for line in [
            "Host: 127.0.0.1:43601\r\n",
            "host: 127.0.0.1:43601\r\n",
            "HOST :localhost:40765\r\n",
            "Host: 127.0.0.1:43601\r\nHost: evil.example\r\n",
            "",
        ] {
            assert_eq!(
                rewritten(&webview(line), "10.77.0.1"),
                expected("10.77.0.1"),
                "{line:?}"
            );
            assert_eq!(
                rewritten(&webview(line), "100.101.102.103:7878"),
                expected("100.101.102.103:7878"),
                "{line:?}"
            );
        }
        // A header whose name only holds « host » is kept.
        let kept = rewritten(&webview("X-Host: a\r\nHostname: b\r\n"), "10.77.0.1");
        assert!(kept.contains("\r\nX-Host: a\r\nHostname: b\r\n"), "{kept}");
        assert_eq!(kept.matches("Host: 10.77.0.1").count(), 1, "{kept}");
        // No header at all, and what follows the head (a frame sent early) goes on as it is.
        assert_eq!(
            rewritten(&format!("GET /{S} HTTP/1.1\r\n\r\n\u{1}"), "10.77.0.1"),
            "GET / HTTP/1.1\r\nX-Escouade-Device: tok-1\r\nHost: 10.77.0.1\r\n\r\n\u{1}"
        );
    }

    #[test]
    fn with_a_host_to_write_waits_for_the_whole_head_and_refuses_a_head_too_long() {
        let head = webview("Host: 127.0.0.1:43601\r\n");
        for cut in [
            head.find("\r\n").unwrap() + 2,
            head.len() - 1,
            head.len() - 2,
        ] {
            assert_eq!(
                check(&head.as_bytes()[..cut], S, None, Some("10.77.0.1")),
                Gate::NeedMore,
                "{cut}"
            );
        }
        // Without the secret: refused at the first line, before the head is whole.
        assert_eq!(
            check(
                b"GET /remote HTTP/1.1\r\nHost: x\r\n",
                S,
                None,
                Some("10.77.0.1")
            ),
            Gate::Refuse
        );
        let long = format!("GET /{S}/remote HTTP/1.1\r\nX: {}", "a".repeat(MAX_LINE));
        assert_eq!(
            check(long.as_bytes(), S, None, Some("10.77.0.1")),
            Gate::Refuse
        );
        // A Host that would break the request: refused, never sent.
        for bad in ["", "a b", "10.77.0.1\r\nX: y"] {
            assert_eq!(
                check(head.as_bytes(), S, None, Some(bad)),
                Gate::Refuse,
                "{bad:?}"
            );
        }
    }

    #[test]
    fn the_host_of_the_api_leaves_http_s_port_out() {
        assert_eq!(host_of("10.77.0.1", 80), "10.77.0.1");
        assert_eq!(host_of("10.77.0.1", 7878), "10.77.0.1:7878");
        assert_eq!(
            host_of("machine.tail0.ts.net", 4100),
            "machine.tail0.ts.net:4100"
        );
    }
}
