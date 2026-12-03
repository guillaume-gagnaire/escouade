//! The tests' launcher: the very `main` of the app's `escouade-fence-run.exe` (src-tauri/src/bin), built in this
//! package for its tests to start it (CARGO_BIN_EXE_winfence-launcher). Never shipped.

fn main() {
    std::process::exit(escouade_winfence::main());
}
