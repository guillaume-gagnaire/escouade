fn main() {
    // The checks of `@available` in the C and Objective-C linked in (ONNX Runtime's CoreML, whisper.cpp's Metal) call
    // `__isPlatformVersionAtLeast`. Rust's std has it, but a release built with LTO drops it as unused by Rust, and rustc
    // links with `-nodefaultlibs`, so clang's own runtime (`libclang_rt.osx.a`) is not there either: the bêta 10's Release
    // did not link on the Mac (2026-12-06, ort 2.0.0-rc.15). `-fapple-link-rtlib` brings clang's runtime back; std's
    // symbols being weak, the two live together.
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("macos") {
        println!("cargo:rustc-link-arg-bins=-fapple-link-rtlib");
    }
    // The core alone (`escouade-server`, no feature `desktop`): no window, no context of Tauri to make (docs/CRATES.md, § 14).
    #[cfg(feature = "desktop")]
    desktop();
}

#[cfg(feature = "desktop")]
fn desktop() {
    #[allow(unused_mut)] // only changed on Windows
    let mut attributes = tauri_build::Attributes::new();
    // Embed the Common-Controls v6 manifest in every binary, test harnesses included:
    // without it, test binaries that link the dialog/tray code fail to start on Windows
    // (STATUS_ENTRYPOINT_NOT_FOUND, TaskDialogIndirect).
    #[cfg(windows)]
    {
        attributes = attributes
            .windows_attributes(tauri_build::WindowsAttributes::new_without_app_manifest());
        let manifest = std::env::current_dir()
            .expect("cwd")
            .join("windows-app-manifest.xml");
        println!("cargo:rerun-if-changed={}", manifest.display());
        println!("cargo:rustc-link-arg=/MANIFEST:EMBED");
        println!("cargo:rustc-link-arg=/MANIFESTINPUT:{}", manifest.display());
        println!("cargo:rustc-link-arg=/WX");
    }
    tauri_build::try_build(attributes).expect("tauri build script");
}
