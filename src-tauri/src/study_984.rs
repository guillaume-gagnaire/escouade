//! Study of ESC-984, never merged: the real app on a runner, driven from inside. A terminal, then the hang told by a
//! report, « Redessiner la fenêtre » in the native menu, and the end of the page's process.
use crate::gpurestart::Screen;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send, sel};
use serde_json::{json, Value};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager, Wry};

const DIR: &str = "/Library/Logs/DiagnosticReports";

fn sleep(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

fn js(app: &AppHandle<Wry>, expression: &str) -> Value {
    let Some(w) = app.get_webview_window("main") else {
        return json!("no window");
    };
    let (tx, rx) = channel();
    let _ = w.eval_with_callback(expression, move |s| {
        let _ = tx.send(s);
    });
    match rx.recv_timeout(Duration::from_secs(8)) {
        Ok(s) => serde_json::from_str(&s).unwrap_or(json!(s)),
        Err(_) => json!("no answer"),
    }
}

fn until(what: &str, secs: u64, mut f: impl FnMut() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return true;
        }
        sleep(200);
    }
    println!("STUDY   timed out: {what}");
    false
}

fn log_text() -> String {
    let data = std::env::var("ESCOUADE_DATA_DIR").unwrap_or_default();
    std::fs::read_to_string(std::path::Path::new(&data).join("app.log")).unwrap_or_default()
}

fn shot(name: &str) {
    let _ = std::process::Command::new("/usr/sbin/screencapture")
        .args(["-x", &format!("../out/{name}.png")])
        .status();
}

/// A report as the Mac concerned has them (macOS 26.7, UHD 630), in the folder macOS writes them to.
fn report(n: usize, process: &str) {
    let name = format!("Kernel_2026-12-23-{:06}_mac-d-essai.gpuRestart", 40_000 + n);
    let text = format!("Wed Dec 23 04:31:07 2026\n\nEvent:               GPU Reset\nDate/Time:           Wed Dec 23 04:31:07 2026\n{process}Tailspin:            /Library/Logs/DiagnosticReports/gpuRestart2026-12-23-043107.tailspin\nGPUSubmission Trace ID: 0\nOS Version:          Mac OS X Version 26.7 (Build 25G342)\nGraphics Hardware:   Intel UHD Graphics 630\nSignature:           2\n\nReport Data:\n");
    let tmp = std::env::temp_dir().join(&name);
    std::fs::write(&tmp, text).unwrap();
    let ok = std::process::Command::new("sudo").args(["-n", "cp"]).arg(&tmp).arg(DIR).status().is_ok_and(|s| s.success());
    let _ = std::process::Command::new("sudo").args(["-n", "chmod", "644"]).arg(format!("{DIR}/{name}")).status();
    if !ok {
        println!("STUDY   report {name} NOT written");
    }
}
const NOBODY: &str = "Application:         \nPath:                \n";
const MEDIA: &str = "Application:         mediaanalysisd\nPath:                \n";
const WEBKIT: &str = "Application:         com.apple.WebKit\nPath:                /System/Volumes/Preboot/Cryptexes/OS/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.GPU.xpc/Contents/MacOS/com.apple.WebKit.GPU\nVersion:             ??? (21624)\n";

fn view<T: Send + 'static>(app: &AppHandle<Wry>, f: impl FnOnce(&AnyObject) -> T + Send + 'static) -> Option<T> {
    let (tx, rx) = channel();
    app.get_webview_window("main")?
        .with_webview(move |p| {
            if let Some(v) = unsafe { (p.inner() as *const AnyObject).as_ref() } {
                let _ = tx.send(f(v));
            }
        })
        .ok()?;
    rx.recv_timeout(Duration::from_secs(8)).ok()
}

/// (layers with contents, all layers) of the main view; `blank`: their contents taken first.
fn layers(app: &AppHandle<Wry>, blank: bool) -> (usize, usize) {
    unsafe fn walk(l: *mut AnyObject, blank: bool, n: &mut (usize, usize)) {
        if l.is_null() {
            return;
        }
        n.1 += 1;
        let c: *mut AnyObject = msg_send![l, contents];
        if !c.is_null() {
            n.0 += 1;
            if blank {
                let none: *mut AnyObject = std::ptr::null_mut();
                let _: () = msg_send![l, setContents: none];
            }
        }
        let subs: *mut AnyObject = msg_send![l, sublayers];
        if !subs.is_null() {
            let count: usize = msg_send![subs, count];
            for i in 0..count {
                let s: *mut AnyObject = msg_send![subs, objectAtIndex: i];
                walk(s, blank, n);
            }
        }
    }
    view(app, move |v| unsafe {
        let l: *mut AnyObject = msg_send![v, layer];
        let mut n = (0, 0);
        walk(l, blank, &mut n);
        if blank {
            let _: () = msg_send![class!(CATransaction), flush];
        }
        n
    })
    .unwrap_or_default()
}

/// Clicks the entry of the menu bar's View menu, as a user does, by AppKit.
fn click_menu(app: &AppHandle<Wry>) -> String {
    view(app, |_| unsafe {
        let nsapp: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let bar: *mut AnyObject = msg_send![nsapp, mainMenu];
        let count: isize = msg_send![bar, numberOfItems];
        for i in 0..count {
            let item: *mut AnyObject = msg_send![bar, itemAtIndex: i];
            let sub: *mut AnyObject = msg_send![item, submenu];
            if sub.is_null() {
                continue;
            }
            let n: isize = msg_send![sub, numberOfItems];
            for j in 0..n {
                let entry: *mut AnyObject = msg_send![sub, itemAtIndex: j];
                let title: *mut objc2_foundation::NSString = msg_send![entry, title];
                let title = (*title).to_string();
                if title == "Redraw Window" || title == "Redessiner la fenêtre" {
                    let menu: *mut objc2_foundation::NSString = msg_send![sub, title];
                    let menu = (*menu).to_string();
                    let _: () = msg_send![sub, performActionForItemAtIndex: j];
                    return format!("{menu} > {title}");
                }
            }
        }
        "not found".to_string()
    })
    .unwrap_or("no answer".into())
}

fn pid(app: &AppHandle<Wry>) -> i32 {
    crate::gpurestart::mac::MacScreen(app.clone()).gpu_pid().unwrap_or(-1)
}

pub fn run(app: AppHandle<Wry>) {
    std::thread::spawn(move || {
        let ok = drive(&app);
        println!("STUDY LOG\n{}", log_text());
        println!("STUDY VERDICT {}", if ok { "ok" } else { "FAILED" });
        std::process::exit(if ok { 0 } else { 1 });
    });
}

/// The window as it is on screen, under the menu bar: raw pixels.
fn picture() -> Vec<u8> {
    let at = std::env::temp_dir().join("study-984.bmp");
    let _ = std::fs::remove_file(&at);
    let _ = std::process::Command::new("/usr/sbin/screencapture").args(["-x", "-t", "bmp", "-R", "0,32,1024,670"]).arg(&at).status();
    std::fs::read(&at).unwrap_or_default()
}

/// How much of two pictures differs, in percent of their pixels; the first `rows` percent of a picture may be left out.
fn differs(a: &[u8], b: &[u8]) -> f64 {
    if a.len() < 1000 || a.len() != b.len() {
        return 100.0;
    }
    let size = if a[28] == 32 { 4 } else { 3 };
    let (a, b) = (&a[138..], &b[138..]);
    let n = a.len() / size;
    let far = a.chunks(size).zip(b.chunks(size)).filter(|(x, y)| x.iter().zip(y.iter()).any(|(p, q)| p.abs_diff(*q) > 24)).count();
    (far as f64 * 10_000.0 / n as f64).round() / 100.0
}

/// Whether macOS tells the window is on screen.
fn on_screen(app: &AppHandle<Wry>) -> bool {
    view(app, |v| unsafe {
        let w: *mut AnyObject = msg_send![v, window];
        let state: usize = msg_send![w, occlusionState];
        state & 2 != 0
    })
    .unwrap_or(false)
}

fn hide(app: &AppHandle<Wry>, hidden: bool) {
    view(app, move |_| unsafe {
        let nsapp: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let nil: *mut AnyObject = std::ptr::null_mut();
        if hidden {
            let _: () = msg_send![nsapp, hide: nil];
        } else {
            let _: () = msg_send![nsapp, unhide: nil];
            let _: () = msg_send![nsapp, activateIgnoringOtherApps: true];
        }
    });
    sleep(1500);
}

/// A pixel of a picture, by its place on screen.
struct Bmp {
    b: Vec<u8>,
    at: usize,
    w: usize,
    h: usize,
    size: usize,
    up: bool,
}

impl Bmp {
    fn new(b: Vec<u8>) -> Option<Self> {
        let n = |i: usize| b.get(i..i + 4).map(|x| i32::from_le_bytes(x.try_into().unwrap()));
        let (at, w, h) = (n(10)? as usize, n(18)? as usize, n(22)?);
        let size = if *b.get(28)? == 32 { 4 } else { 3 };
        Some(Self { at, w, h: h.unsigned_abs() as usize, size, up: h > 0, b })
    }
    fn at(&self, x: usize, y: usize) -> [u8; 3] {
        let y = y - 32;
        let row = if self.up { self.h - 1 - y } else { y };
        let line = (self.w * self.size).div_ceil(4) * 4;
        let i = self.at + row * line + x * self.size;
        // Stored blue first.
        [self.b[i + 2], self.b[i + 1], self.b[i]]
    }
}

/// How many pixels of the terminal's place, on screen, are not its background's.
fn ink(picture: &[u8]) -> usize {
    let Some(p) = Bmp::new(picture.to_vec()) else { return 0 };
    let mut all = std::collections::HashMap::new();
    for y in 140..665 {
        for x in 335..1008 {
            *all.entry(p.at(x, y)).or_insert(0usize) += 1;
        }
    }
    let (ground, _) = all.iter().max_by_key(|(_, n)| **n).unwrap();
    let ground = *ground;
    all.iter().filter(|(c, _)| c.iter().zip(ground).any(|(a, b)| a.abs_diff(b) > 40)).map(|(_, n)| n).sum()
}

fn drive(app: &AppHandle<Wry>) -> bool {
    let mut all = true;
    let mut check = |name: &str, ok: bool, saw: Value| {
        println!("STUDY {} {name}: {saw}", if ok { "ok    " } else { "FAILED" });
        all &= ok;
    };
    let term = |app: &AppHandle<Wry>| js(app, "window.__study.text()").to_string();
    let renderer = |app: &AppHandle<Wry>| js(app, "window.__study.renderer()").to_string();
    let count = |s: &str| log_text().matches(s).count();
    // The pixels the terminal's own canvases hold, read in the frame that draws them.
    let held = |app: &AppHandle<Wry>| {
        js(app, "window.__study.held=null;window.__study.hold();0");
        until("the canvases", 10, || !js(app, "window.__study.held").is_null());
        js(app, "window.__study.held")
    };
    // The terminal drawn by the DOM, as where WebGL is lost: its text is then on screen on any machine.
    let by_dom = |app: &AppHandle<Wry>| {
        js(app, "window.__study.lose();0");
        until("the DOM renderer", 20, || renderer(app).contains("dom"));
        sleep(1500);
    };
    let back = |was: &[u8]| {
        let t = Instant::now();
        let full = ink(was);
        let ok = until("the window as it was", 14, || {
            let now = picture();
            differs(was, &now) < 0.3 && ink(&now) * 10 >= full * 9
        });
        ok.then(|| t.elapsed().as_millis() as u64)
    };
    until("the page", 90, || js(app, "!!window.__study?.app.ready") == json!(true));
    view(app, |v| unsafe {
        let nsapp: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![nsapp, activateIgnoringOtherApps: true];
        let w: *mut AnyObject = msg_send![v, window];
        let _: () = msg_send![w, orderFrontRegardless];
    });
    println!("STUDY   on screen, as macOS says: {}", until("on screen", 10, || on_screen(app)));
    js(app, "window.__study.open().then(()=>window.__study.done='ok',e=>window.__study.done=String(e));0");
    until("the terminal", 40, || !js(app, "window.__study.done??null").is_null());
    sleep(4000);
    // Many rows of text: what is missing shows in the count.
    js(app, "window.__study.type('for i in 1 2 3 4 5 6 7 8 9; do echo \"line $i of the terminal MARK-$((900+84)) abcdefghijklmnopqrstuvwxyz\"; done\\n');0");
    check("a terminal shows its output", until("MARK", 20, || term(app).contains("MARK-984")), js(app, "window.__study.done"));
    sleep(2000);

    // The witness: three squares in the page, the DOM's, a 2D canvas's and a WebGL canvas's, without the app's code.
    js(app, "window.__study.squares();0");
    sleep(1500);
    shot("t-0-squares");
    let p = Bmp::new(picture());
    let square = |x: usize| p.as_ref().map(|p| p.at(x, 451));
    println!("STUDY   squares on screen, DOM {:?}, 2D {:?}, WebGL {:?} (page: {})", square(730), square(810), square(890), js(app, "window.__study.square"));
    let webgl_shows = square(890).is_some_and(|c| c[0] > 180 && c[1] < 90 && c[2] < 90);
    js(app, "window.__study.unsquare();0");
    sleep(800);
    shot("t-1-webgl");
    let by_webgl = ink(&picture());
    println!("STUDY   terminal by {}: {by_webgl} pixels of text on screen, held by its canvases: {}", renderer(app), held(app));
    println!("STUDY   its canvases: {}", js(app, "window.__study.canvases()"));
    println!("STUDY   WebGL shows on this machine: {webgl_shows}");
    check("the terminal's canvas holds its text", held(app)["webgl"].as_u64().unwrap_or(0) > 1000, held(app));
    check("the terminal shows as WebGL does here", (by_webgl > 1000) == webgl_shows, json!({"text on screen": by_webgl, "WebGL shows": webgl_shows}));
    let visible = by_webgl > 1000;
    if !visible {
        by_dom(app);
        shot("t-2-dom");
        println!("STUDY   terminal by {}: {} pixels of text on screen", renderer(app), ink(&picture()));
    }
    check("the terminal's text is on screen", ink(&picture()) > 1000, json!(ink(&picture())));

    for n in 1..=5 {
        let was = picture();
        layers(app, true);
        sleep(600);
        let empty = picture();
        if n == 1 {
            shot("t-3-blank");
        }
        report(n, if n % 2 == 0 { MEDIA } else { NOBODY });
        let ms = back(&was);
        let now = picture();
        check(&format!("emptied, then drawn again whole ({n}/5)"), ink(&empty) * 10 < ink(&was) && ms.is_some(), json!({"text": [ink(&was), ink(&empty), ink(&now)], "differs, %": [differs(&was, &empty), differs(&was, &now)], "ms": ms}));
        sleep(1200);
    }
    shot("t-3-redrawn");

    // WebKit's: another process takes its place. A terminal WebGL left takes it back.
    let first = pid(app);
    layers(app, true);
    report(6, WEBKIT);
    check("the process is restarted", until("another pid", 25, || pid(app) > 1 && pid(app) != first), json!([first, pid(app)]));
    sleep(8000);
    shot("t-4-restarted");
    let h = held(app);
    check("the terminal has WebGL and its canvas holds its text", renderer(app).contains("webgl") && h["webgl"].as_u64().unwrap_or(0) > 1000, json!([renderer(app), h]));
    println!("STUDY   text on screen: {}", ink(&picture()));
    if !visible {
        by_dom(app);
    }
    check("the terminal's text is on screen after it", ink(&picture()) > 1000, json!(ink(&picture())));
    shot("t-5-after");

    // By hand, a minute after, on an emptied window.
    sleep(62_000);
    let was = picture();
    let second = pid(app);
    layers(app, true);
    sleep(600);
    let empty = picture();
    shot("t-6-blank");
    click_menu(app);
    check("by hand, the process is restarted", until("another pid", 15, || pid(app) > 1 && pid(app) != second), json!([second, pid(app)]));
    sleep(8000);
    let h = held(app);
    check("the terminal has WebGL and its canvas holds its text, by hand", renderer(app).contains("webgl") && h["webgl"].as_u64().unwrap_or(0) > 1000, json!([renderer(app), h]));
    if !visible {
        by_dom(app);
    }
    let ms = back(&was);
    check("by hand, the whole window is back", ink(&empty) * 10 < ink(&was) && ms.is_some(), json!({"text": [ink(&was), ink(&empty), ink(&picture())], "differs, %": [differs(&was, &empty), differs(&was, &picture())]}));
    shot("t-6-by-hand");

    // The burst of the night: 16 reports, the app hidden.
    hide(app, true);
    layers(app, true);
    let drawn = count("drawn again (");
    for n in 10..26 {
        report(n, NOBODY);
        sleep(500);
    }
    sleep(4000);
    check("one wait, nothing drawn out of sight", count("once it shows") == 1 && count("drawn again (") == drawn, json!([count("once it shows"), count("drawn again (") - drawn]));
    hide(app, false);
    let ms = back(&was);
    check("back in sight, drawn again once, the terminal with it", ms.is_some() && count("back in sight") == 1, json!({"text": [ink(&was), ink(&picture())], "differs, %": differs(&was, &picture()), "drawings": count("back in sight"), "ms": ms}));
    shot("t-7-burst");
    all
}
