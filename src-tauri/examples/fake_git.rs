//! The tests' failing `git` (`src/gitfail_tests.rs`, ESC-40): what `ESCOUADE_FAKE_GIT` says.
//! - `exit:<hex>`: nothing printed, that exit code (`exit:c0000142`, as a git Windows stopped as
//!   it started);
//! - `out:<file>`: that file printed, exit 0;
//! - `cut`: the real git run with the same arguments, half of what it printed, exit 0;
//! - `sleep:<ms>`: nothing printed after that long, exit 0;
//! - `once:<marker>`: `0xc0000142` the first time (the marker made), the real git after.
//!
//! A small program of its own: the test binary run as git would take seconds to start each time.
//! `cargo test` builds it (`target/<profile>/examples`).

use std::io::Write;
use std::path::Path;
use std::process::Command;
use std::time::Duration;

/// The real git with this process's arguments: its exit code and what it printed.
fn real_git() -> (i32, Vec<u8>) {
    match Command::new("git")
        .args(std::env::args_os().skip(1))
        .env_remove("ESCOUADE_FAKE_GIT")
        .output()
    {
        Ok(o) => (o.status.code().unwrap_or(1), o.stdout),
        Err(_) => (1, Vec::new()),
    }
}

fn main() {
    let mode = std::env::var("ESCOUADE_FAKE_GIT").unwrap_or_default();
    let mut out = std::io::stdout();
    let code = if let Some(code) = mode.strip_prefix("exit:") {
        u32::from_str_radix(code, 16).unwrap_or(1) as i32
    } else if let Some(file) = mode.strip_prefix("out:") {
        let _ = out.write_all(&std::fs::read(file).unwrap_or_default());
        0
    } else if mode == "cut" {
        let (_, printed) = real_git();
        // Cut in the middle, wherever it falls (a record, a character).
        let _ = out.write_all(&printed[..printed.len() / 2]);
        0
    } else if let Some(ms) = mode.strip_prefix("sleep:") {
        std::thread::sleep(Duration::from_millis(ms.parse().unwrap_or(100)));
        0
    } else if let Some(marker) = mode.strip_prefix("once:") {
        if Path::new(marker).exists() {
            let (code, printed) = real_git();
            let _ = out.write_all(&printed);
            code
        } else {
            let _ = std::fs::write(marker, "");
            0xc000_0142_u32 as i32
        }
    } else {
        1
    };
    let _ = out.flush();
    std::process::exit(code);
}
