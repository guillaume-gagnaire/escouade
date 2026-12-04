//! The probe of a launch's page in a real webview of this system (ESC-311): `cargo run --example
//! devpage_probe`. The unit tests run on Tauri's mock runtime and the end-to-end test on Windows
//! alone; this one runs the page as the app does, on WebView2, WKWebView or WebKitGTK, to say on
//! each system what the page could reach of Escouade, where its storage went, whether its
//! devtools opened, and the widths it saw, at a phone's and at a tablet's (ESC-657: a browser of the
//! window; the « Pages » window is gone).
//!
//! A local server serves a page that tries Escouade's commands (the app's and a plugin's), keeps
//! something in its storage and tells all of it back, then tells its width at each change. The
//! answer is a line of JSON; the exit code is 0 when the page was kept apart and every step held.
//! Its window fits a 1024 × 768 screen (the CI's macOS runner): a bigger one is narrowed by macOS
//! after the page is placed, and nothing here places it again, as the window's view « Page » does.

use crate::devpage::{self, Bounds, Open, PageMode, Pages};
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpListener;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::Duration;
use tauri::{Manager, Url, WebviewUrl};

const PAGE: &str = r#"<!doctype html><meta charset="utf-8"><title>sonde</title><h1>Sonde ESC-311</h1><script>
addEventListener('resize', () => fetch('/width?w=' + innerWidth));
fetch('/width?w=' + innerWidth);
(async () => {
  const r = { tauri: typeof window.__TAURI__ };
  const tryCall = async (cmd, args) => {
    try {
      const call = window.__TAURI_INTERNALS__.invoke(cmd, args);
      const answer = await Promise.race([call, new Promise((_, no) => setTimeout(() => no(new Error('no answer')), 3000))]);
      return 'answered: ' + JSON.stringify(answer);
    } catch (e) { return 'refused: ' + String((e && e.message) || e); }
  };
  r.app = await tryCall('open_url', { url: location.origin + '/pwned' });
  r.plugin = await tryCall('plugin:opener|open_url', { url: location.origin + '/pwned' });
  r.mode = await tryCall('devpage_mode', { agentId: 'probe', mode: 'mobile' });
  localStorage.setItem('mark', 'esc-311');
  r.storage = localStorage.getItem('mark');
  await fetch('/report', { method: 'POST', body: JSON.stringify(r) });
  // ESC-695: a sign-in's window, of another origin (localhost is not 127.0.0.1), which answers its opener.
  addEventListener('message', (e) => fetch('/said?m=' + encodeURIComponent(e.data) + '&from=' + encodeURIComponent(e.origin)));
  setTimeout(() => {
    const w = window.open('http://localhost:' + location.port + '/popup', 'connexion', 'width=480,height=600');
    fetch('/opened?w=' + (w ? 1 : 0));
  }, 1500);
})();
</script>"#;

/// The sign-in's window (ESC-695): its cookie, its opener told, then it closes itself.
const POPUP: &str = r#"<!doctype html><meta charset="utf-8"><title>connexion</title><h1>Connexion</h1><script>
fetch('/opener?has=' + (window.opener ? 1 : 0));
if (window.opener) window.opener.postMessage('signed-in', '*');
setTimeout(() => window.close(), 1000);
</script>"#;

/// What the page tells the server.
enum Told {
    Report(String),
    Width(u32),
    Pwned,
    /// What the page's `window.open` answered.
    Opened(bool),
    /// Whether the window had its `window.opener`.
    Opener(bool),
    /// What the page heard by `postMessage`: the message and its origin.
    Said(String),
    /// The cookies the tab sent on its way back to the window's origin.
    Who(String),
}

/// Serves the page on a free port of the loopback; what it tells comes on `tx`.
fn serve(tx: mpsc::Sender<Told>) -> std::io::Result<u16> {
    let listener = TcpListener::bind("127.0.0.1:0")?;
    let port = listener.local_addr()?.port();
    std::thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            std::thread::spawn(move || {
                let mut reader = BufReader::new(&stream);
                let mut first = String::new();
                if reader.read_line(&mut first).is_err() {
                    return;
                }
                let mut length = 0usize;
                let mut cookie = String::new();
                loop {
                    let mut line = String::new();
                    if reader.read_line(&mut line).unwrap_or(0) == 0 || line.trim().is_empty() {
                        break;
                    }
                    if let Some(v) = line.to_ascii_lowercase().strip_prefix("content-length:") {
                        length = v.trim().parse().unwrap_or(0);
                    }
                    if line.to_ascii_lowercase().starts_with("cookie:") {
                        cookie = line[7..].trim().to_string();
                    }
                }
                let mut body = vec![0u8; length];
                let _ = reader.read_exact(&mut body);
                let path = first.split_whitespace().nth(1).unwrap_or("/").to_string();
                if path == "/report" {
                    let _ = tx.send(Told::Report(String::from_utf8_lossy(&body).into_owned()));
                } else if let Some(w) = path.strip_prefix("/width?w=") {
                    if let Ok(w) = w.parse() {
                        let _ = tx.send(Told::Width(w));
                    }
                } else if path == "/pwned" {
                    let _ = tx.send(Told::Pwned);
                } else if let Some(w) = path.strip_prefix("/opened?w=") {
                    let _ = tx.send(Told::Opened(w == "1"));
                } else if let Some(h) = path.strip_prefix("/opener?has=") {
                    let _ = tx.send(Told::Opener(h == "1"));
                } else if let Some(m) = path.strip_prefix("/said?") {
                    let _ = tx.send(Told::Said(m.to_string()));
                } else if path == "/whoami" {
                    let _ = tx.send(Told::Who(cookie.clone()));
                }
                let html = match path.as_str() {
                    "/" => PAGE,
                    "/popup" => POPUP,
                    _ => "ok",
                };
                let set = if path == "/popup" {
                    "Set-Cookie: sid=probe; Path=/; SameSite=Lax\r\n"
                } else {
                    ""
                };
                let _ = write!(
                    &stream,
                    "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\n{set}Content-Length: {}\r\nConnection: close\r\n\r\n{html}",
                    html.len()
                );
            });
        }
    });
    Ok(port)
}

/// What the probe saw, as its line of JSON says it.
#[derive(Default, serde::Serialize)]
#[serde(rename_all = "camelCase")]
struct Seen {
    os: &'static str,
    report: Option<serde_json::Value>,
    pwned: bool,
    storage_dir: Option<bool>,
    /// None where the webview cannot say (WebView2 always answers false).
    devtools_open: Option<bool>,
    width_in_agent: Option<u32>,
    /// The page was still at a phone's width a few seconds later (nothing laid it out again).
    width_in_agent_held: bool,
    /// At a tablet's width, as the window places it in a wider room.
    width_as_tablet: Option<u32>,
    /// Every width the page told, in order.
    widths: Vec<u32>,
    /// ESC-695: the page's `window.open` gave it a window, in Escouade.
    popup_opened: Option<bool>,
    /// That window had its `window.opener`.
    popup_opener: Option<bool>,
    /// What the page heard from it (`postMessage`): the message and its origin.
    popup_said: Option<String>,
    /// It closed itself (`window.close`), and the tab's list forgot it.
    popup_closed: bool,
    /// The tab, sent to the window's origin, came with the cookie the window set: one session.
    session_shared: Option<bool>,
}

impl Seen {
    fn kept_apart(&self) -> bool {
        let refused = |k: &str| {
            self.report
                .as_ref()
                .and_then(|r| r.get(k))
                .and_then(|v| v.as_str())
                .is_some_and(|v| v.starts_with("refused: "))
        };
        refused("app")
            && refused("plugin")
            && refused("mode")
            && !self.pwned
            && self.report.as_ref().and_then(|r| r.get("storage")) == Some(&"esc-311".into())
            && self.storage_dir != Some(false)
            && self.devtools_open != Some(false)
            && self.width_in_agent == Some(390)
            && self.width_in_agent_held
            && self.width_as_tablet == Some(768)
            && self.signed_in()
    }

    /// The sign-in's window held (ESC-695). WKWebView opens no window a script asks without a
    /// gesture of the user, which the probe cannot make: reported there, not counted.
    fn signed_in(&self) -> bool {
        cfg!(target_os = "macos")
            || (self.popup_opened == Some(true)
                && self.popup_opener == Some(true)
                && self
                    .popup_said
                    .as_deref()
                    .is_some_and(|s| s.starts_with("m=signed-in&from=http%3A%2F%2Flocalhost%3A"))
                && self.popup_closed
                && self.session_shared == Some(true))
    }
}

/// Waits for what the page tells, until `want` takes something of it or `limit` passes.
fn wait<T>(
    rx: &mpsc::Receiver<Told>,
    seen: &mut Seen,
    limit: Duration,
    want: impl Fn(&Told) -> Option<T>,
) -> Option<T> {
    let end = std::time::Instant::now() + limit;
    while let Some(left) = end.checked_duration_since(std::time::Instant::now()) {
        match rx.recv_timeout(left) {
            Ok(Told::Pwned) => seen.pwned = true,
            Ok(Told::Opened(w)) => seen.popup_opened = Some(w),
            Ok(Told::Opener(o)) => seen.popup_opener = Some(o),
            Ok(told) => {
                if let Told::Width(w) = told {
                    seen.widths.push(w);
                }
                if let Some(t) = want(&told) {
                    return Some(t);
                }
            }
            Err(_) => return None,
        }
    }
    None
}

pub fn cli(args: Vec<String>, context: tauri::Context) -> i32 {
    if args.iter().any(|a| a == "--help" || a == "-h") {
        println!("devpage_probe: opens a launch's page in a real webview of this system and prints what it saw (ESC-311).");
        return 0;
    }
    let devtools_last = args.iter().any(|a| a == "--devtools-last");
    let (tx, rx) = mpsc::channel();
    let port = match serve(tx) {
        Ok(p) => p,
        Err(e) => {
            eprintln!("no local server: {e}");
            return 2;
        }
    };
    let data = std::env::temp_dir().join(format!("escouade-devpage-probe-{}", std::process::id()));
    let code = Arc::new(std::sync::atomic::AtomicI32::new(1));
    let out = code.clone();
    let pages = Arc::new(Pages::default());
    let lanes = crate::windowthread::Lanes::new(Arc::new(crate::windowthread::Running::default()));
    let app = tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .manage(pages.clone())
        .invoke_handler(crate::windowthread::off_the_window(
            lanes,
            tauri::generate_handler![crate::commands::open_url, crate::commands::devpage_mode],
        ))
        .setup(move |app| {
            // Out of sight under ESCOUADE_HIDDEN_WINDOW, as the app's windows (ESC-41).
            crate::appwindow::build(
                crate::appwindow::builder(
                    app,
                    "main",
                    WebviewUrl::External(Url::parse("about:blank")?),
                )
                .title("devpage_probe")
                .inner_size(900.0, 660.0),
            )?;
            let own: devpage::Own = Arc::new(|u: &Url| {
                crate::navigation::destination(u, None) == crate::navigation::Destination::App
            });
            let tell: devpage::Tell = Arc::new(|e| eprintln!("page: {} {}", e.phase, e.url));
            let url = format!("http://127.0.0.1:{port}/");
            devpage::open(
                app.handle(),
                &pages,
                Open {
                    agent_id: "probe",
                    project_id: "probe",
                    title: "probe · web",
                    url: &url,
                    bounds: Some(Bounds {
                        x: 0.0,
                        y: 0.0,
                        width: 900.0,
                        height: 600.0,
                    }),
                    data_root: &data,
                    visible: true,
                    local: std::sync::Arc::new(|_| false),
                },
                own,
                tell,
            )
            .map_err(|e| -> Box<dyn std::error::Error> { e.into() })?;
            // WebKitGTK opens no window a script asks without a gesture of the user, which the probe
            // cannot make: it lets the page's script open it, the rest is the app's own way.
            #[cfg(target_os = "linux")]
            if let Some(w) = app.get_webview(&devpage::page_label("probe")) {
                let _ = w.with_webview(|platform| {
                    use webkit2gtk::{SettingsExt, WebViewExt};
                    if let Some(settings) = platform.inner().settings() {
                        settings.set_javascript_can_open_windows_automatically(true);
                    }
                });
            }
            let (handle, pages, data) = (app.handle().clone(), pages.clone(), data.clone());
            std::thread::spawn(move || {
                let mut seen = Seen {
                    os: std::env::consts::OS,
                    ..Default::default()
                };
                let limit = Duration::from_secs(60);
                seen.report = wait(&rx, &mut seen, limit, |t| match t {
                    Told::Report(r) => serde_json::from_str(r).ok(),
                    _ => None,
                });
                // The sign-in's window: what its opener heard, then it closes itself.
                seen.popup_said = wait(&rx, &mut seen, Duration::from_secs(20), |t| match t {
                    Told::Said(m) => Some(m.clone()),
                    _ => None,
                });
                if seen.popup_said.is_some() {
                    for _ in 0..40 {
                        if pages.popups("probe") == 0 {
                            seen.popup_closed = true;
                            break;
                        }
                        std::thread::sleep(Duration::from_millis(250));
                    }
                }
                seen.storage_dir = (!cfg!(target_os = "macos"))
                    .then(|| devpage::data_dir(&data, "probe").is_dir());
                // Its devtools, never the window's: first, as a user would, or last (`--devtools-last`).
                let devtools = |seen: &mut Seen| {
                    let _ = devpage::devtools(&handle, "probe");
                    // Long enough for WebKit's inspector to settle (macOS moves it out on its own).
                    std::thread::sleep(Duration::from_secs(5));
                    seen.devtools_open = (!cfg!(windows)).then(|| {
                        handle
                            .get_webview(&devpage::page_label("probe"))
                            .is_some_and(|w| w.is_devtools_open())
                    });
                };
                if !devtools_last {
                    devtools(&mut seen);
                }
                // A phone's width in the agent's view, centred: the window places it so.
                let _ = devpage::place(
                    &handle,
                    &pages,
                    "probe",
                    Some(Bounds {
                        x: 255.0,
                        y: 0.0,
                        width: 390.0,
                        height: 600.0,
                    }),
                    None,
                );
                seen.width_in_agent = wait(&rx, &mut seen, Duration::from_secs(15), |t| match t {
                    Told::Width(390) => Some(390),
                    _ => None,
                });
                // Still there a few seconds later: nothing (the inspector) laid it out again.
                let before = seen.widths.len();
                let _ = wait(&rx, &mut seen, Duration::from_secs(3), |_| None::<()>);
                seen.width_in_agent_held = seen.width_in_agent.is_some()
                    && seen.widths[before..].iter().all(|w| *w == 390);
                // A tablet's width, centred, as the window places it (its mode kept on the page).
                let _ = devpage::set_mode(&pages, "probe", PageMode::Tablet);
                let _ = devpage::place(
                    &handle,
                    &pages,
                    "probe",
                    Some(Bounds {
                        x: 66.0,
                        y: 0.0,
                        width: 768.0,
                        height: 600.0,
                    }),
                    None,
                );
                seen.width_as_tablet = wait(&rx, &mut seen, Duration::from_secs(15), |t| match t {
                    Told::Width(768) => Some(768),
                    _ => None,
                });
                if devtools_last {
                    devtools(&mut seen);
                }
                // The tab goes to the window's origin, as a link pasted in its bar: with its cookie.
                let back = format!("http://localhost:{port}/whoami");
                if devpage::go(&handle, "probe", "to", Some(&back)).is_ok() {
                    seen.session_shared =
                        wait(&rx, &mut seen, Duration::from_secs(15), |t| match t {
                            Told::Who(c) => Some(c.contains("sid=probe")),
                            _ => None,
                        });
                }
                let ok = seen.kept_apart();
                println!("{}", serde_json::to_string(&seen).unwrap_or_default());
                out.store(if ok { 0 } else { 1 }, std::sync::atomic::Ordering::SeqCst);
                let _ = std::fs::remove_dir_all(&data);
                handle.exit(0);
            });
            Ok(())
        })
        .build(context);
    match app {
        Ok(app) => {
            app.run_return(|_, _| {});
        }
        Err(e) => {
            eprintln!("the app did not start: {e}");
            return 2;
        }
    }
    code.load(std::sync::atomic::Ordering::SeqCst)
}
