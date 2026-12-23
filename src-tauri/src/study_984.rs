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

fn drive(app: &AppHandle<Wry>) -> bool {
    let mut all = true;
    let mut check = |name: &str, ok: bool, saw: Value| {
        println!("STUDY {} {name}: {saw}", if ok { "ok    " } else { "FAILED" });
        all &= ok;
    };
    let term = |app: &AppHandle<Wry>| js(app, "window.__study.text()").to_string();
    let renderer = |app: &AppHandle<Wry>| js(app, "window.__study.renderer()").to_string();
    let layout = |app: &AppHandle<Wry>| js(app, "window.__study.layout()").to_string();
    let count = |s: &str| log_text().matches(s).count();
    let frames = |app: &AppHandle<Wry>| {
        let a = js(app, "window.__study.frames").as_u64().unwrap_or(0);
        sleep(1000);
        js(app, "window.__study.frames").as_u64().unwrap_or(0) - a
    };
    // Until the window looks as in `was` again (less than 1 % of its pixels differ: a cursor blinks): how long, or none.
    let back = |was: &[u8]| {
        let t = Instant::now();
        let ok = until("the window as it was", 14, || differs(was, &picture()) < 1.0);
        ok.then(|| t.elapsed().as_millis() as u64)
    };
    until("the page", 90, || js(app, "!!window.__study?.app.ready") == json!(true));
    view(app, |v| unsafe {
        let nsapp: *mut AnyObject = msg_send![class!(NSApplication), sharedApplication];
        let _: () = msg_send![nsapp, activateIgnoringOtherApps: true];
        let w: *mut AnyObject = msg_send![v, window];
        let _: () = msg_send![w, orderFrontRegardless];
    });
    let natural = until("on screen, as macOS says", 10, || on_screen(app));
    println!("STUDY   on screen, as macOS says: {natural}");
    if !natural {
        std::env::set_var("ESCOUADE_STUDY_SEEN", "1");
        view(app, |v| unsafe {
            let _: () = msg_send![v, _setWindowOcclusionDetectionEnabled: false];
        });
    }
    sleep(1000);
    println!("STUDY   page {}, {} frames a second", js(app, "document.visibilityState"), frames(app));
    js(app, "window.__study.open().then(()=>window.__study.done='ok',e=>window.__study.done=String(e));0");
    until("the terminal", 40, || !js(app, "window.__study.done??null").is_null());
    sleep(4000);
    js(app, "window.__study.type('echo MARK-$((900+84))\\n');0");
    check("a terminal shows its output", until("MARK", 20, || term(app).contains("MARK-984")), js(app, "window.__study.done"));
    check("it draws by WebGL", renderer(app).contains("webgl"), json!(renderer(app)));
    check("the terminal is on screen", js(app, "window.__study.seen()") == json!(true), js(app, "window.__study.seen()"));
    sleep(2000);
    shot("app-0-start");
    let still = picture();
    sleep(1500);
    check("two pictures of a still window are the same", differs(&still, &picture()) < 1.0, json!(differs(&still, &picture())));

    // Reports that name nobody, or another: drawn again whole, five times; nothing ended, nothing moved.
    let before = pid(app);
    check("the graphics process is found", before > 1, json!(before));
    let laid = layout(app);
    js(app, "window.__study.resizes=0;0");
    for n in 1..=5 {
        let was = picture();
        layers(app, true);
        sleep(600);
        let blank = differs(&was, &picture());
        if n == 1 {
            shot("app-1-blank");
        }
        report(n, if n % 2 == 0 { MEDIA } else { NOBODY });
        let ms = back(&was);
        check(&format!("emptied, then drawn again whole ({n}/5)"), blank > 5.0 && ms.is_some(), json!({"emptied, % of pixels": blank, "after, %": differs(&was, &picture()), "ms": ms}));
        sleep(1200);
    }
    shot("app-1-redrawn");
    check("one drawing for each", count("window drawn again (") == 5, json!(count("window drawn again (")));
    check("three of nobody", count("process unknown") == 3, json!(count("process unknown")));
    check("its process is left alone", pid(app) == before, json!(pid(app)));
    check("the layout is the same, the page saw no resize", layout(app) == laid && js(app, "window.__study.resizes") == json!(0), json!({"resizes": js(app, "window.__study.resizes"), "dpr": js(app, "devicePixelRatio"), "same": layout(app) == laid}));
    check("the terminal keeps its text and WebGL", term(app).contains("MARK-984") && renderer(app).contains("webgl"), json!(renderer(app)));

    // WebKit's: another process takes its place.
    let was = picture();
    layers(app, true);
    report(6, WEBKIT);
    check("the process is restarted", until("restart", 25, || count("graphics process restarted") == 1), json!(null));
    until("another pid", 10, || pid(app) > 1 && pid(app) != before);
    let second = pid(app);
    check("another took its place", second > 1 && second != before, json!([before, second]));
    check("the window is drawn again after it", back(&was).is_some(), json!({"after, %": differs(&was, &picture())}));
    let n = frames(app);
    check("the page answers and draws", n > 5, json!(n));
    check("the terminal keeps its text after the restart", term(app).contains("MARK-984"), json!(null));
    check("the terminal draws by WebGL again", until("webgl", 20, || renderer(app).contains("webgl") && js(app, "window.__study.lost()") == json!(false)), json!([renderer(app), js(app, "window.__study.lost()")]));
    sleep(5000);
    check("and still does 5 s later", renderer(app).contains("webgl") && js(app, "window.__study.lost()") == json!(false), json!(renderer(app)));
    js(app, "window.__study.type('echo AFTER-$((900+84))\\n');0");
    check("the terminal answers", until("AFTER", 10, || term(app).contains("AFTER-984")), json!(null));
    check("the layout is still the same", layout(app) == laid, json!(null));
    sleep(1000);
    shot("app-2-restarted");

    // By hand, within the minute: drawn, not restarted. The entry of the native menu.
    let drawn = count("window drawn again (");
    let entry = click_menu(app);
    check("the menu holds the command", entry.contains('>'), json!(entry));
    check("drawn by hand", until("drawn", 10, || count("window drawn again (") == drawn + 1), json!(null));
    check("not twice in a minute", pid(app) == second && count("not restarted: less than a minute") == 1, json!(pid(app)));
    // A minute after, on an emptied window.
    sleep(62_000);
    let was = picture();
    layers(app, true);
    sleep(500);
    let blank = differs(&was, &picture());
    shot("app-3-blank");
    click_menu(app);
    check("by hand, the process is restarted", until("another pid", 15, || pid(app) > 1 && pid(app) != second), json!([second, pid(app)]));
    check("and the window drawn again", blank > 5.0 && back(&was).is_some(), json!({"emptied, %": blank, "after, %": differs(&was, &picture())}));
    sleep(6000);
    shot("app-3-by-hand");
    check("the terminal is by WebGL, with its text", renderer(app).contains("webgl") && term(app).contains("AFTER-984"), json!(renderer(app)));

    // The burst of the night: 16 reports, the app hidden. What macOS does alone first.
    hide(app, true);
    hide(app, false);
    sleep(3000);
    // What a window hidden and shown again looks like, neither emptied nor reported: what the burst is compared to.
    let was = picture();
    shot("app-4-control");
    hide(app, true);
    println!("STUDY   hidden: on screen {}, page {}", on_screen(app), js(app, "document.visibilityState"));
    layers(app, true);
    hide(app, false);
    sleep(3000);
    println!("STUDY   hidden, emptied, shown, no report: {} % of the pixels still differ", differs(&was, &picture()));
    shot("app-4-alone");
    click_menu(app);
    check("by hand, it comes back", back(&was).is_some(), json!(differs(&was, &picture())));
    hide(app, true);
    layers(app, true);
    let (nobody, drawn) = (count("process unknown"), count("drawn again ("));
    for n in 10..26 {
        report(n, NOBODY);
        sleep(700);
    }
    check("sixteen hangs are told", until("16", 40, || count("process unknown") == nobody + 16), json!(count("process unknown") - nobody));
    sleep(3000);
    check("one wait, nothing drawn out of sight", count("once it shows") == 1 && count("back in sight") == 0 && count("drawn again (") == drawn, json!([count("once it shows"), count("back in sight"), count("drawn again (") - drawn]));
    hide(app, false);
    let ms = back(&was);
    sleep(6000);
    shot("app-4-back");
    check("back in sight, drawn again once", ms.is_some() && count("back in sight") == 1, json!({"after, %": differs(&was, &picture()), "ms": ms, "drawings": count("back in sight")}));
    check("the layout is the same, the scale the screen's", layout(app) == laid && js(app, "Number.isInteger(devicePixelRatio)") == json!(true), js(app, "devicePixelRatio"));

    // The end of the page's process (`pagecrash`).
    let page = view(app, |v| unsafe {
        let told: bool = msg_send![v, respondsToSelector: sel!(_webProcessIdentifier)];
        told.then(|| -> i32 { msg_send![v, _webProcessIdentifier] })
    });
    if let Some(Some(page)) = page {
        unsafe { libc::kill(page, libc::SIGKILL) };
        check("the end of the page's process is told", until("page", 15, || log_text().contains("page process ended (ended)")), json!(page));
        check("and the page is back", until("back", 60, || js(app, "!!window.__study?.app.ready") == json!(true)), json!(null));
        sleep(3000);
        shot("app-5-page");
    } else {
        check("the page's process is found", false, json!(null));
    }
    all
}
