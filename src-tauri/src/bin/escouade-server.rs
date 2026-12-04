//! `escouade-server` (ESC-514, docs/REMOTE.md, « Le mode serveur »): Escouade's core without a window, its remote API
//! on 127.0.0.1, for a machine with no desktop. `escouade-server --help` says the rest. Linux's is built without the
//! desktop: `cargo build --bin escouade-server --no-default-features` (docs/CRATES.md, § 14).

/// The system's allocator, which tries again a moment later when the system refuses an allocation and says it in
/// `server.log` (ESC-40, ESC-68): as the app's (`main.rs`), the server's core runs the same git, agents and saves.
#[global_allocator]
static ALLOCATOR: escouade_lib::crashlog::Retrying = escouade_lib::crashlog::Retrying;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    // The page of the browser's client (BC-1): named here alone, so that the desktop app never carries it.
    std::process::exit(escouade_lib::server_main_with(
        args,
        escouade_web::FILES,
        escouade_web::MARK,
    ));
}
