//! WebKitGTK without a GPU it may use (ESC-829).
//!
//! WebKitGTK composes the page's layers with OpenGL. Without a render node of a GPU the user may
//! open (`/dev/dri/renderD*`: none, or refused, as in WSLg for a user outside the `render` group),
//! Mesa draws that OpenGL in software (llvmpipe), and the page's process keeps 5 to 10 % of a core
//! at rest with nothing that moves, more with a bigger window; its memory grows by ~200 MB.
//! Measured in WSLg on 216 agents: 8.5 % at rest composed in software, 0.5 % painted without
//! composition (`WEBKIT_DISABLE_COMPOSITING_MODE`), as WebKitGTK paints when it has no OpenGL.
//! So without such a GPU, the page is painted without composition; a user who set the variable
//! keeps their choice (`WEBKIT_DISABLE_COMPOSITING_MODE=0` keeps the composition).

/// The variable WebKitGTK reads at its start.
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub const VAR: &str = "WEBKIT_DISABLE_COMPOSITING_MODE";

/// Whether to paint without composition: the user said nothing (`user` unset) and no render node
/// opens (`nodes`: whether each one opened for reading and writing).
#[cfg_attr(not(target_os = "linux"), allow(dead_code))]
pub fn without_composition(user: Option<&str>, mut nodes: impl Iterator<Item = bool>) -> bool {
    user.is_none() && !nodes.any(|opened| opened)
}

/// Before GTK starts: sets [`VAR`] when the page would be composed in software.
#[cfg(target_os = "linux")]
pub fn choose() {
    let user = std::env::var(VAR).ok();
    let nodes = std::fs::read_dir("/dev/dri")
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with("renderD"))
        .map(|e| {
            std::fs::OpenOptions::new()
                .read(true)
                .write(true)
                .open(e.path())
                .is_ok()
        });
    if without_composition(user.as_deref(), nodes) {
        // Before any thread: GTK and WebKit have not started.
        std::env::set_var(VAR, "1");
    }
}

#[cfg(test)]
mod tests {
    use super::without_composition;

    #[test]
    fn without_a_gpu_it_may_open_the_page_is_painted_without_composition() {
        // No render node (a machine without GPU), or none that opens (WSLg, outside `render`).
        assert!(without_composition(None, std::iter::empty()));
        assert!(without_composition(None, [false, false].into_iter()));
    }

    #[test]
    fn with_a_gpu_it_opens_the_page_is_composed() {
        assert!(!without_composition(None, [false, true].into_iter()));
    }

    #[test]
    fn the_users_own_choice_is_kept() {
        assert!(!without_composition(Some("0"), std::iter::empty()));
        assert!(!without_composition(Some("1"), [true].into_iter()));
    }
}
