//! The journal of the death of `escouade-server` (ESC-68): its panics and the allocations the system refused, written
//! to `server.log` as the app writes them to `app.log` (ESC-40), even after the log turned.

use crate::crashlog;
use crate::paths::test_dir;
use crate::server::logs::Logger;

/// The marks of a panic's lines (`crashlog::write_panic`).
const PANIC: &str = "ERROR panique du fil « serveur-test »";

fn panic_in_a_thread(message: &'static str) {
    let ended = std::thread::Builder::new()
        .name("serveur-test".into())
        .spawn(move || panic!("{message}"))
        .unwrap()
        .join();
    assert!(ended.is_err());
}

#[test]
fn a_panic_of_the_server_is_written_to_server_log_even_after_it_turned() {
    let dir = test_dir("crashlog23-server");
    // A log that turns past 200 bytes, as the server's does past 5 MB.
    let logger = Logger::new(&dir, 200, false, false).with_crash_journal();
    crashlog::install_panic_hook();
    logger.write(log::Level::Info, "Escouade server starting");
    panic_in_a_thread("la première panique");
    let said = std::fs::read_to_string(dir.join("server.log")).unwrap();
    assert!(
        said.contains(PANIC) && said.contains(" : la première panique\n"),
        "{said}"
    );
    assert!(said.contains("pile (programme chargé vers 0x"), "{said}");
    // The log turns: the next panic goes to the new `server.log`, not to the one now `server.1.log`.
    logger.write(log::Level::Info, &"x".repeat(300));
    assert!(dir.join("server.1.log").exists(), "the log turned");
    panic_in_a_thread("la seconde panique");
    let now = std::fs::read_to_string(dir.join("server.log")).unwrap();
    assert!(now.contains(" : la seconde panique\n"), "{now}");
    let before = std::fs::read_to_string(dir.join("server.1.log")).unwrap();
    assert!(!before.contains("la seconde panique"), "{before}");
}

#[test]
fn an_allocation_refused_is_said_in_the_journal_given_last() {
    let dir = test_dir("crashlog23-turn");
    let open = |name: &str| {
        std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(dir.join(name))
            .unwrap()
    };
    crashlog::turn_journal(open("a.log"));
    crashlog::turn_journal(open("b.log"));
    // The one before is closed: under Windows too, it goes.
    std::fs::remove_file(dir.join("a.log")).unwrap();
    std::fs::write(dir.join("a.log"), "").unwrap();
    // The allocator's line goes to the journal of now (`with_journal`, as the allocator calls it).
    let ptr = crashlog::retry_in_journal(1 << 20, &[std::time::Duration::from_millis(1)], || {
        std::ptr::null_mut()
    });
    assert!(ptr.is_null());
    let said = std::fs::read_to_string(dir.join("b.log")).unwrap();
    assert!(
        said.contains(
            "ERROR allocation impossible : 1048576 octets refusés par le système, 2 essais"
        ),
        "{said}"
    );
    assert_eq!(std::fs::read_to_string(dir.join("a.log")).unwrap(), "");
}

/// A journal given by the app for its life (`set_journal`) stays: the server's turns never replace it, and the first
/// one given stays.
#[test]
fn the_journal_of_the_app_stays_the_first_given() {
    let dir = test_dir("crashlog23-first");
    let open = |name: &str| -> &'static std::fs::File {
        Box::leak(Box::new(
            std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(dir.join(name))
                .unwrap(),
        ))
    };
    crashlog::set_journal(open("app.log"));
    crashlog::set_journal(open("other.log"));
    crashlog::install_panic_hook();
    panic_in_a_thread("dans le journal de l’app");
    let said = std::fs::read_to_string(dir.join("app.log")).unwrap();
    assert!(said.contains(PANIC), "{said}");
    assert_eq!(std::fs::read_to_string(dir.join("other.log")).unwrap(), "");
}
