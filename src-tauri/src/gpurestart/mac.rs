//! The native side of `gpurestart`, on a Mac: WebKit's graphics process, its end, and the views drawn again.

use super::{Screen, Source, View, WEBKIT_GPU};
use block2::RcBlock;
use objc2::runtime::AnyObject;
use objc2::{msg_send, sel};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver};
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

/// The scale a view is drawn at for a moment, beside its own. On a Mac of the CI, a thousandth more was enough to have
/// every tile drawn again: ten times that is kept, and still nothing moves in the page.
const OTHER: f64 = 1.01;

/// How long a view keeps the other scale, with a WebKit that does not tell when it is drawn.
const DRAWN: Duration = Duration::from_secs(1);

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
    type View = MacView<R>;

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

    fn views(&self) -> Vec<MacView<R>> {
        self.0.webviews().into_values().map(MacView).collect()
    }

    fn restarted(&self) {
        if let Err(e) = self.0.emit("gpu-restarted", ()) {
            log::warn!("the pages are not told of the graphics process: {e}");
        }
    }
}

/// A webview of the app.
pub struct MacView<R: Runtime>(Webview<R>);

impl<R: Runtime> View for MacView<R> {
    fn label(&self) -> String {
        self.0.label().into()
    }

    fn shown(&self) -> Option<bool> {
        self.0.app_handle().get_webview(self.0.label())?;
        // A window's thread too busy to say: later.
        Some(on(&self.0, seen).unwrap_or(false))
    }

    /// WebKit keeps the tiles it drew and only draws again what the page changes: asking the view to display, or hiding
    /// it, puts few of them back or none. Another scale makes every tile of every layer wrong at once: all are drawn
    /// again, with neither the page loaded again nor its layout changed. The scale of the screen comes back once WebKit
    /// says the page was drawn at the other: before that, it would see no change (a fixed 150 ms was too short for a
    /// page at work).
    fn draw(&self) -> Result<(), String> {
        let drawn = other_scale(&self.0)?;
        // Not told in time (a page that does not answer): the scale is given back all the same.
        let _ = drawn.recv_timeout(PATIENCE);
        own_scale(&self.0)
    }
}

/// Has `view` drawn a hair larger; what is given hears it once it is. What WebKit is asked is private (its scale, and
/// to tell when the page is next drawn): asked for before it is called.
fn other_scale<R: Runtime>(view: &Webview<R>) -> Result<Receiver<()>, String> {
    let (tx, drawn) = channel();
    let told = on(view, move |view| {
        // SAFETY: a WKWebView is an NSView; its window may be nil; the first selector takes a CGFloat, the second a
        // block without arguments, which it copies.
        unsafe {
            if !msg_send![view, respondsToSelector: sel!(_setOverrideDeviceScaleFactor:)] {
                return None;
            }
            let window: *const AnyObject = msg_send![view, window];
            let scale: f64 = match window.as_ref() {
                Some(window) => msg_send![window, backingScaleFactor],
                None => 1.0,
            };
            let _: () = msg_send![view, _setOverrideDeviceScaleFactor: scale * OTHER];
            let tells: bool =
                msg_send![view, respondsToSelector: sel!(_doAfterNextPresentationUpdate:)];
            if tells {
                let told = RcBlock::new(move || {
                    let _ = tx.send(());
                });
                let _: () = msg_send![view, _doAfterNextPresentationUpdate: &*told];
            }
            Some(tells)
        }
    })?;
    match told {
        Some(true) => {}
        Some(false) => std::thread::sleep(DRAWN),
        None => return Err("this WebKit does not let its scale be set".into()),
    }
    Ok(drawn)
}

/// Gives `view` the scale of its screen back.
fn own_scale<R: Runtime>(view: &Webview<R>) -> Result<(), String> {
    on(view, |view| {
        // SAFETY: as in `other_scale`, which found the selector; 0 is « none ».
        let _: () = unsafe { msg_send![view, _setOverrideDeviceScaleFactor: 0.0_f64] };
    })
}

/// Whether the window of `view` is on screen (`NSWindowOcclusionStateVisible`).
fn seen(view: &AnyObject) -> bool {
    // The study alone, on a runner that would never tell the window on screen (it says so when it does).
    if std::env::var_os("ESCOUADE_STUDY_SEEN").is_some() {
        return unsafe {
            let window: *const AnyObject = msg_send![view, window];
            window.as_ref().is_some_and(|w| msg_send![w, isVisible])
        };
    }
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
