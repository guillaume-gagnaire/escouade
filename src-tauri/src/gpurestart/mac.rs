//! The native side of `gpurestart`, on a Mac: WebKit's graphics process, its end, and the views drawn again.

use super::{Screen, Source, WEBKIT_GPU};
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use std::path::Path;
use std::sync::mpsc::channel;
use std::sync::Arc;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, Runtime, Webview};

/// Where macOS writes the reports of the graphics card.
const REPORTS: &str = "/Library/Logs/DiagnosticReports";

/// The longest a gesture waits for the window's thread, which may be busy.
const PATIENCE: Duration = Duration::from_secs(5);

/// The longest WebKit is waited for to start another graphics process.
const REPLACED: Duration = Duration::from_secs(5);

/// Follows the reports, and answers « Redessiner la fenêtre », for the life of the app.
pub fn install<R: Runtime>(app: &AppHandle<R>) {
    app.manage(super::start(
        Source::gpu_restarts(REPORTS.into()),
        MacScreen(app.clone()),
        Arc::new(|line| log::warn!("{line}")),
    ));
    app.on_menu_event(|app, event| {
        if event.id().as_ref() == crate::menus::REDRAW_ID {
            app.state::<super::GpuRestart>().by_hand();
        }
    });
}

/// How long a view keeps the other scale: enough for WebKit to draw a page once at it.
const DRAWN: Duration = Duration::from_millis(150);

pub struct MacScreen<R: Runtime>(pub AppHandle<R>);

/// `f` on the live `WKWebView` of `view`, on the window's thread; its answer.
fn on<R: Runtime, T: Send + 'static>(
    view: &Webview<R>,
    f: impl FnOnce(&AnyObject) -> T + Send + 'static,
) -> Result<T, String> {
    let (tx, rx) = channel();
    view.with_webview(move |platform| {
        // SAFETY: wry's live WKWebView, used on the main thread (`with_webview`).
        if let Some(view) = unsafe { (platform.inner() as *const AnyObject).as_ref() } {
            let _ = tx.send(f(view));
        }
    })
    .map_err(|e| e.to_string())?;
    rx.recv_timeout(PATIENCE)
        .map_err(|_| "the window does not answer".into())
}

impl<R: Runtime> Screen for MacScreen<R> {
    fn gpu_pid(&self) -> Result<i32, String> {
        // Private (WebKit's, since macOS 13), so asked for before it is called: an unknown selector ends the app. One
        // graphics process serves every view of an app: any of them tells it.
        let view = self.0.webviews().into_values().next().ok_or("no window")?;
        let pid = on(&view, |view| {
            // SAFETY: a WKWebView is an NSObject; the selector takes nothing and gives a `pid_t`.
            unsafe {
                let told: bool = msg_send![view, respondsToSelector: sel!(_gpuProcessIdentifier)];
                told.then(|| -> i32 { msg_send![view, _gpuProcessIdentifier] })
            }
        })?;
        match pid {
            None => Err("this WebKit does not tell its graphics process".into()),
            Some(pid) if pid > 1 => Ok(pid),
            Some(_) => Err("no graphics process runs".into()),
        }
    }

    fn is_webkit_gpu(&self, pid: i32) -> bool {
        program(pid).is_some_and(|name| name == WEBKIT_GPU)
    }

    fn end(&self, pid: i32) -> Result<(), String> {
        // Not SIGTERM: a process stuck on the card may not answer it.
        // SAFETY: a plain system call; `pid` is above 1 (`gpu_pid`), never a group.
        match unsafe { libc::kill(pid, libc::SIGKILL) } {
            0 => Ok(()),
            _ => Err(std::io::Error::last_os_error().kind().to_string()),
        }
    }

    fn replaced(&self, old: i32) -> Option<i32> {
        let end = Instant::now() + REPLACED;
        while Instant::now() < end {
            std::thread::sleep(Duration::from_millis(100));
            match self.gpu_pid() {
                Ok(pid) if pid != old => return Some(pid),
                _ => {}
            }
        }
        None
    }

    fn redraw(&self) -> Result<usize, String> {
        let mut drawn = 0;
        let mut why = "no window".to_string();
        for view in self.0.webviews().into_values() {
            match other_scale(&view) {
                Ok(()) => {
                    drawn += 1;
                    // On a thread of its own: a hidden window may stay so for long.
                    std::thread::spawn(move || own_scale(&view));
                }
                Err(e) => why = e,
            }
        }
        if drawn > 0 {
            Ok(drawn)
        } else {
            Err(why)
        }
    }

    fn restarted(&self) {
        if let Err(e) = self.0.emit("gpu-restarted", ()) {
            log::warn!("the pages are not told of the graphics process: {e}");
        }
    }
}

/// Has `view` drawn a hair larger (one thousandth), until `own_scale`. WebKit keeps the tiles it drew and only draws
/// again what the page changes: asking the view, or the page, to display puts the same tiles back. Another scale makes
/// every tile of every layer wrong at once, so all are drawn again, with neither the page loaded again nor its layout
/// changed. The scale that WebKit is told is private: asked for before it is called.
fn other_scale<R: Runtime>(view: &Webview<R>) -> Result<(), String> {
    let done = on(view, |view| {
        // SAFETY: a WKWebView is an NSView; its window may be nil, and the selector takes a CGFloat.
        unsafe {
            if !msg_send![view, respondsToSelector: sel!(_setOverrideDeviceScaleFactor:)] {
                return false;
            }
            let window: *const AnyObject = msg_send![view, window];
            let scale: f64 = match window.as_ref() {
                Some(window) => msg_send![window, backingScaleFactor],
                None => 1.0,
            };
            let _: () = msg_send![view, _setOverrideDeviceScaleFactor: scale * 1.001];
            true
        }
    })?;
    match done {
        true => Ok(()),
        false => Err("this WebKit does not let its scale be set".into()),
    }
}

/// Gives `view` the scale of its screen back, once it was drawn at the other: at once, WebKit would see no change. A
/// window that is hidden or covered is not drawn: it is waited for.
fn own_scale<R: Runtime>(view: &Webview<R>) {
    let mut told = false;
    // Closed meanwhile, or too busy to say: the scale is given back all the same.
    while let Ok(false) = on(view, seen) {
        if !told {
            log::warn!("a window out of sight is drawn again once it shows");
            told = true;
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    std::thread::sleep(DRAWN);
    let back = view.with_webview(|platform| {
        // SAFETY: as in `other_scale`, which found the selector; 0 is « none ».
        if let Some(view) = unsafe { (platform.inner() as *const AnyObject).as_ref() } {
            let _: () = unsafe { msg_send![view, _setOverrideDeviceScaleFactor: 0.0_f64] };
        }
    });
    if let Err(e) = back {
        log::warn!("a view keeps a scale of its own: {e}");
    }
}

/// Whether the window of `view` is on screen (`NSWindowOcclusionStateVisible`).
fn seen(view: &AnyObject) -> bool {
    // SAFETY: a WKWebView is an NSView; its window may be nil.
    unsafe {
        let window: *const AnyObject = msg_send![view, window];
        window.as_ref().is_some_and(|window| {
            let state: usize = msg_send![window, occlusionState];
            state & (1 << 1) != 0
        })
    }
}

/// The program the process `pid` runs, by its file's name.
fn program(pid: i32) -> Option<String> {
    let mut path = vec![0u8; libc::PROC_PIDPATHINFO_MAXSIZE as usize];
    // SAFETY: the buffer is ours, of the size given.
    let len = unsafe { libc::proc_pidpath(pid, path.as_mut_ptr().cast(), path.len() as u32) };
    let path = path.get(..usize::try_from(len).ok()?)?;
    let path = Path::new(std::str::from_utf8(path).ok()?);
    Some(path.file_name()?.to_str()?.to_string())
}
