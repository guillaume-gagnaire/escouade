//! The journal of the app's death (ESC-40): a panic and a refused allocation said in `app.log`.

use crate::crashlog::{self, Line};
use crate::paths::test_dir;
use std::alloc::{GlobalAlloc, Layout};
use std::cell::Cell;
use std::fmt::Write as _;
use std::fs::File;
use std::time::Duration;

/// A journal of the test, opened in append mode as the app's.
fn journal(name: &str) -> (std::path::PathBuf, File) {
    let path = test_dir(name).join("app.log");
    let file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .unwrap();
    (path, file)
}

#[test]
fn a_panic_is_written_to_the_journal_with_its_place_its_thread_and_a_backtrace() {
    let (path, file) = journal("crashlog-panic");
    crashlog::set_journal(Box::leak(Box::new(file)));
    crashlog::install_panic_hook();
    let line = line!() + 3;
    let ended = std::thread::Builder::new()
        .name("lecture-git".into())
        .spawn(|| panic!("index out of bounds: the len is 0 but the index is 1"))
        .unwrap()
        .join();
    assert!(ended.is_err(), "the panic stays in its thread");
    let said = std::fs::read_to_string(&path).unwrap();
    assert!(
        said.contains("ERROR panique du fil « lecture-git »"),
        "{said}"
    );
    assert!(
        said.contains(&format!("crashlog_tests.rs:{line}:")),
        "{said}"
    );
    assert!(
        said.contains(" : index out of bounds: the len is 0 but the index is 1\n"),
        "{said}"
    );
    assert!(said.contains("pile (programme chargé vers 0x"), "{said}");
    // Its first frame (`   0:     0x… - name`).
    assert!(
        said.lines().any(|l| l.trim_start().starts_with("0:")),
        "{said}"
    );
    // The backtrace, with this test among its frames when the build has its symbols: the CI builds
    // its tests without debug information (CARGO_PROFILE_DEV_DEBUG=0), where the app's frames are
    // `<unknown>`. A backtrace taken here tells which build this is.
    let symbols = std::backtrace::Backtrace::force_capture()
        .to_string()
        .contains("a_panic_is_written_to_the_journal");
    if symbols {
        assert!(said.contains("a_panic_is_written_to_the_journal"), "{said}");
    }
}

#[test]
fn a_refused_allocation_is_tried_again_and_said_once_obtained() {
    let (path, file) = journal("crashlog-retry");
    let tries = Cell::new(0);
    let mut got = 0u8;
    let waits = [Duration::from_millis(1); 4];
    let ptr = crashlog::retry(2_099_776, &waits, Some(&file), || {
        tries.set(tries.get() + 1);
        if tries.get() < 3 {
            std::ptr::null_mut()
        } else {
            &mut got as *mut u8
        }
    });
    assert_eq!(ptr, &mut got as *mut u8);
    assert_eq!(tries.get(), 3);
    let said = std::fs::read_to_string(&path).unwrap();
    assert!(
        said.contains("WARN  allocation de 2099776 octets refusée par le système, obtenue au 3e essai après 2 ms"),
        "{said}"
    );
    // Dated as the journal's lines are, in UTC (said so).
    let date = chrono::Utc::now().format("%Y-%m-%d ").to_string();
    assert!(
        said.starts_with(&date) && said.contains(" UTC WARN "),
        "{said}"
    );
}

#[test]
fn an_allocation_refused_to_the_end_is_said_before_the_app_stops() {
    let (path, file) = journal("crashlog-refused");
    let tries = Cell::new(0);
    let waits = [Duration::from_millis(1); 3];
    let ptr = crashlog::retry(1 << 20, &waits, Some(&file), || {
        tries.set(tries.get() + 1);
        std::ptr::null_mut()
    });
    assert!(ptr.is_null());
    assert_eq!(tries.get(), 4);
    let said = std::fs::read_to_string(&path).unwrap();
    assert!(
        said.contains("ERROR allocation impossible : 1048576 octets refusés par le système, 4 essais en 3 ms ; Escouade s’arrête"),
        "{said}"
    );
    assert_eq!(said.lines().count(), 1, "{said}");
}

#[test]
fn a_size_the_system_will_never_give_is_not_tried_again() {
    let (path, file) = journal("crashlog-huge");
    let tries = Cell::new(0);
    let ptr = crashlog::retry(
        crashlog::RETRY_UP_TO + 1,
        &crashlog::WAITS,
        Some(&file),
        || {
            tries.set(tries.get() + 1);
            std::ptr::null_mut()
        },
    );
    assert!(ptr.is_null());
    assert_eq!(
        tries.get(),
        1,
        "no wait of seconds for a size refused for good"
    );
    assert!(std::fs::read_to_string(&path)
        .unwrap()
        .contains("1 essais en 0 ms"));
}

#[test]
fn the_allocator_of_the_app_gives_and_takes_back_as_the_system_does() {
    let a = crashlog::Retrying;
    let layout = Layout::from_size_align(64, 8).unwrap();
    unsafe {
        let p = a.alloc_zeroed(layout);
        assert!(!p.is_null() && *p == 0);
        *p = 7;
        let q = a.realloc(p, layout, 4096);
        assert!(!q.is_null() && *q == 7);
        a.dealloc(q, Layout::from_size_align(4096, 8).unwrap());
        // What no system gives: refused at once, null (Rust then stops the process).
        let huge = Layout::from_size_align(isize::MAX as usize / 2, 8).unwrap();
        assert!(a.alloc(huge).is_null());
    }
}

#[test]
fn a_line_on_the_stack_cuts_what_does_not_fit_on_a_character() {
    let mut line = Line::<8>::new();
    let _ = write!(line, "abcdefé€");
    // "é" (2 bytes) fits up to 8, "€" (3 bytes) does not.
    assert_eq!(std::str::from_utf8(line.bytes()).unwrap(), "abcdefé");
    let _ = write!(line, "x");
    assert_eq!(line.bytes().len(), 8);
}
