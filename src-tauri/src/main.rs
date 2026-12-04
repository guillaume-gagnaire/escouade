// Prevents an additional console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

/// The system's allocator, which tries again a moment later when the system refuses an allocation
/// and says it in the journal (ESC-40): the app's stops of 2026-11-28 to 2026-12-03 were such a
/// refusal, under a lack of memory of the whole system.
#[global_allocator]
static ALLOCATOR: escouade_lib::crashlog::Retrying = escouade_lib::crashlog::Retrying;

fn main() {
    escouade_lib::run()
}
