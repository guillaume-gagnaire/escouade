//! The one way the app makes a window and brings one forward (ESC-41). A run kept out of the user's way
//! (`paths::hidden_window`: the end-to-end tests, which run while the user works) shows every window of the app out of
//! sight: right of every screen, with no button in the taskbar, never focused nor brought to the front. Otherwise a
//! window is made and brought forward as usual.
//!
//! Every window goes through here: the main window, the spaces' and servers' windows, the windows a page or a browser
//! opens, the probes', and the webviews put in a window (the pages of the browsers and of the agents). `window_guard`
//! (the tests below) fails on a `WebviewWindowBuilder::new`, a `WebviewBuilder::new`, a `.focused(true)`, a
//! `set_focus()` or a `SetForegroundWindow` anywhere else.

use tauri::webview::WebviewBuilder;
use tauri::{Manager, Runtime, WebviewUrl, WebviewWindow, WebviewWindowBuilder};

/// Whether the app's windows are kept out of sight (`paths::hidden_window`).
pub fn hidden() -> bool {
    crate::paths::hidden_window()
}

/// A window to make: `label`, its page at `url`. Made by [`build`].
pub fn builder<'a, R: Runtime, M: Manager<R>>(
    manager: &'a M,
    label: &str,
    url: WebviewUrl,
) -> WebviewWindowBuilder<'a, R, M> {
    WebviewWindowBuilder::new(manager, label, url)
}

/// A webview to put in a window (a browser's page, an agent's page): `label`, its page at `url`. Out of sight
/// ([`hidden`]), never focused: wry moves the focus into a webview as it is made (Tauri's default), and Windows then
/// activates its window and brings it to the front (ESC-72).
pub fn webview<R: Runtime>(label: impl Into<String>, url: WebviewUrl) -> WebviewBuilder<R> {
    WebviewBuilder::new(label, url).focused(!hidden())
}

/// Makes the window of `builder`. Out of sight ([`hidden`]), it is born hidden and unfocused (its WebView too: wry
/// would focus it, taking the focus from the user's app while still hidden), then shown right of every screen without
/// being activated: tao refuses a starting place off every screen.
pub fn build<R: Runtime, M: Manager<R>>(
    builder: WebviewWindowBuilder<'_, R, M>,
) -> tauri::Result<WebviewWindow<R>> {
    if !hidden() {
        return builder.build();
    }
    let window = builder
        .focused(false)
        .visible(false)
        .skip_taskbar(true)
        .build()?;
    show_out_of_sight(&window);
    Ok(window)
}

/// Brings `w` forward: shown, restored and focused. Out of sight ([`hidden`]), it is only shown where it is kept,
/// never taking the focus.
pub fn front<R: Runtime>(w: &WebviewWindow<R>) {
    if hidden() {
        show_out_of_sight(w);
        return;
    }
    let _ = w.show();
    let _ = w.unminimize();
    let _ = w.set_focus();
}

/// Whether a dialog of the system (a file to save, a question) may open: never out of sight ([`hidden`]), where it
/// would open on the user's screen and take their keyboard. The caller takes it as cancelled.
pub fn dialogs_allowed() -> bool {
    !hidden()
}

/// Where a window kept out of sight goes across: right of every screen (`right_edges`, in physical pixels).
fn out_of_sight_x(right_edges: &[i32]) -> i32 {
    // No screen known: farther right than any desktop reaches.
    right_edges.iter().copied().max().unwrap_or(16_000).max(0) + 200
}

/// Shows `w` out of sight, at its size (some tests depend on it): right of every screen, with no button in the
/// taskbar, and without taking the focus (`show` would take it). Restores it when minimized, still without activating
/// it. Windows only, as the end-to-end tests.
pub fn show_out_of_sight<R: Runtime>(w: &WebviewWindow<R>) {
    let edges: Vec<i32> = w
        .available_monitors()
        .unwrap_or_default()
        .iter()
        .map(|m| m.position().x + m.size().width as i32)
        .collect();
    let _ = w.set_skip_taskbar(true);
    let _ = w.set_position(tauri::PhysicalPosition::new(out_of_sight_x(&edges), 0));
    #[cfg(windows)]
    if let Ok(hwnd) = w.hwnd() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{ShowWindow, SW_SHOWNOACTIVATE};
        // SAFETY: the window's own handle, on the thread the app runs its windows on.
        unsafe { ShowWindow(hwnd.0 as _, SW_SHOWNOACTIVATE) };
    }
    // The shell gives a window its button as it shows.
    let _ = w.set_skip_taskbar(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_out_of_sight_goes_right_of_every_screen() {
        assert_eq!(out_of_sight_x(&[1920, 4480, -1280]), 4680);
        assert_eq!(out_of_sight_x(&[-1920]), 200);
        assert_eq!(out_of_sight_x(&[]), 16_200);
    }

    /// What makes a window or takes the focus, anywhere but here: each must go through this module.
    const FORBIDDEN: [&str; 6] = [
        "WebviewWindowBuilder::new",
        "WebviewBuilder::new",
        "WindowBuilder::new",
        ".focused(true)",
        "set_focus()",
        "SetForegroundWindow",
    ];

    /// The lines of `text` that do what [`FORBIDDEN`] says, outside comments and the tests (a module
    /// `#[cfg(test)] mod … {` runs to the end of its file in this crate's way of writing them): `(line, pattern)`.
    fn offending(text: &str) -> Vec<(usize, &'static str)> {
        let lines: Vec<&str> = text.lines().collect();
        let mut found = Vec::new();
        for (i, line) in lines.iter().enumerate() {
            let t = line.trim();
            if t == "#[cfg(test)]" {
                let next = lines[i + 1..]
                    .iter()
                    .map(|l| l.trim())
                    .find(|l| !l.is_empty());
                if next.is_some_and(|n| n.starts_with("mod ") && n.ends_with('{')) {
                    break;
                }
            }
            if t.starts_with("//") {
                continue;
            }
            let code = t.split(" //").next().unwrap_or(t);
            for p in FORBIDDEN {
                if code.contains(p) {
                    found.push((i + 1, p));
                    break;
                }
            }
        }
        found
    }

    fn rust_files(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for e in entries.flatten() {
            let path = e.path();
            let name = e.file_name().to_string_lossy().to_string();
            if path.is_dir() {
                if !matches!(name.as_str(), "target" | "node_modules" | "tests" | "gen") {
                    rust_files(&path, out);
                }
            } else if name.ends_with(".rs")
                && !name.ends_with("_tests.rs")
                && name != "tests.rs"
                && name != "appwindow.rs"
            {
                out.push(path);
            }
        }
    }

    #[test]
    fn the_guard_finds_what_makes_a_window_or_takes_the_focus_outside_the_tests() {
        let src = "let w = WebviewWindowBuilder::new(app, \"x\", url);\n\
                   // w.set_focus(); in a comment\n\
                   b = b.focused(true); // focused\n\
                   b = b.focused(false);\n\
                   unsafe { SetForegroundWindow(h) };\n\
                   let v = tauri::webview::WebviewBuilder::new(\"p\", url);\n\
                   #[cfg(test)]\n\
                   mod tests {\n\
                   let _ = w.set_focus();\n\
                   }\n";
        assert_eq!(
            offending(src),
            [
                (1, "WebviewWindowBuilder::new"),
                (3, ".focused(true)"),
                (5, "SetForegroundWindow"),
                (6, "WebviewBuilder::new")
            ]
        );
        assert_eq!(
            offending("tauri::window::WindowBuilder::new(app, \"x\")"),
            [(1, "WindowBuilder::new")]
        );
    }

    /// The guard of ESC-41: no window made nor focus taken but here, so that a run kept out of sight stays out of
    /// the user's way. Says where to correct.
    #[test]
    fn window_guard_every_window_goes_through_appwindow() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
        let mut files = Vec::new();
        rust_files(&root.join("src"), &mut files);
        rust_files(&root.join("examples"), &mut files);
        rust_files(&root.join("../crates"), &mut files);
        assert!(
            files.len() > 100,
            "the sources were not found from {}",
            root.display()
        );
        let mut wrong = Vec::new();
        for f in &files {
            let text = std::fs::read_to_string(f).unwrap_or_default();
            for (line, p) in offending(&text) {
                wrong.push(format!("{}:{line}: `{p}`", f.display()));
            }
        }
        assert!(
            wrong.is_empty(),
            "A window is made or brought forward outside src-tauri/src/appwindow.rs (ESC-41): the end-to-end tests \
             would show it on the user's screen and take their keyboard. Make it with `appwindow::builder` and \
             `appwindow::build` (a webview put in a window with `appwindow::webview`), bring it forward with `appwindow::front` (which keep it out of sight under \
             ESCOUADE_HIDDEN_WINDOW); never `.focused(true)` nor `SetForegroundWindow`.\n{}",
            wrong.join("\n")
        );
    }
}
