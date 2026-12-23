//! The hang of the graphics card (ESC-984), on every system: the reports followed in a temporary folder, their header
//! read, what is done of each and the limit of the restarts. The native side (`gpurestart/mac.rs`) runs on a Mac only.

use crate::gpurestart::{
    read_report, start, Ask, Reactor, Report, Say, Screen, Source, View, WEBKIT_GPU,
};
use crate::paths::test_dir;
use parking_lot::Mutex;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The header of a real report of an Intel card (macOS 15.8), written again by hand; `application` and `path` as the
/// report names the process.
fn intel(application: &str, path: &str) -> String {
    format!(
        "Mon Oct 19 17:49:21 2026\n\nEvent:               GPU Reset\nDate/Time:           Mon Oct 19 17:49:21 2026\n\
         Application:         {application}\nPath:                {path}\n\
         Tailspin:            /Library/Logs/DiagnosticReports/gpuRestart2026-10-19-174921.tailspin\n\
         GPUSubmission Trace ID: 0\nOS Version:          Mac OS X Version 15.8.1 (Build 24H32)\n\
         Graphics Hardware:   Intel UHD Graphics 630\nSignature:           2\n\nReport Data:\n\n\
         [0x2094]: GFXREG_IDENTIFICATION_NOPID     : 0x00000000\nApplication: not the header\n"
    )
}

const WEBKIT_PATH: &str = "/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.GPU.xpc/Contents/MacOS/com.apple.WebKit.GPU";

fn report(process: Option<&str>, pid: Option<i32>, card: Option<&str>) -> Report {
    Report {
        process: process.map(Into::into),
        pid,
        card: card.map(Into::into),
    }
}

#[test]
fn the_header_of_an_intel_report_names_the_process_and_the_card_without_a_pid() {
    let card = Some("Intel UHD Graphics 630");
    assert_eq!(
        read_report(&intel("mediaanalysisd", "/usr/libexec/mediaanalysisd")),
        report(Some("mediaanalysisd"), None, card)
    );
    assert_eq!(
        read_report(&intel(WEBKIT_GPU, WEBKIT_PATH)),
        report(Some(WEBKIT_GPU), None, card)
    );
    // Named by its path alone, or under the name macOS shows of it.
    assert_eq!(
        read_report(&intel("", WEBKIT_PATH)),
        report(Some(WEBKIT_GPU), None, card)
    );
    assert_eq!(
        read_report(&intel("Escouade Graphics and Media", WEBKIT_PATH)),
        report(Some(WEBKIT_GPU), None, card)
    );
    // Both lines empty, as in the real one.
    assert_eq!(read_report(&intel("", "")), report(None, None, card));
}

/// The headers of two reports of the Mac of ESC-984 (macOS 26.7, Intel UHD Graphics 630), its name and dates made up:
/// WebKit's names its process « com.apple.WebKit », its path says which; the other's path is empty.
#[test]
fn the_two_headers_of_the_mac_that_hung_are_read() {
    let real = |process: &str| {
        format!(
            "Tue Dec 22 04:31:07 2026\n\nEvent:               GPU Reset\nDate/Time:           Tue Dec 22 04:31:07 2026\n\
             {process}Tailspin:            /Library/Logs/DiagnosticReports/gpuRestart2026-12-22-043107.tailspin\n\
             GPUSubmission Trace ID: 0\nOS Version:          Mac OS X Version 26.7 (Build 25G342)\n\
             Graphics Hardware:   Intel UHD Graphics 630\nSignature:           2\n\nReport Data:\n\n"
        )
    };
    let card = Some("Intel UHD Graphics 630");
    assert_eq!(
        read_report(&real(
            "Application:         com.apple.WebKit\nPath:                /System/Volumes/Preboot/Cryptexes/OS/System/Library/Frameworks/WebKit.framework/Versions/A/XPCServices/com.apple.WebKit.GPU.xpc/Contents/MacOS/com.apple.WebKit.GPU\nVersion:             ??? (21624)\n"
        )),
        report(Some(WEBKIT_GPU), None, card)
    );
    assert_eq!(
        read_report(&real(
            "Application:         mediaanalysisd\nPath:                \n"
        )),
        report(Some("mediaanalysisd"), None, card)
    );
}

#[test]
fn the_pid_of_a_report_is_read_where_one_is_written() {
    let amd = "Event:               GPU Reset\nApplication:         tern\nPath:                /Applications/Tern.app/Contents/MacOS/tern\n\
               Graphics Hardware:   AMD Radeon R9 M390\nRestart Channel:     0 GFX\n\n\
               [00] Channel: GFX (HW [00]); Priority 2; last reset at 313:48:41.558063\n  \
               FirstPendingCB: PID = 49014, Name = tern; SubmitContext = Metal, VMID = 6\n  \
               FirstPendingCB: PID = 150, Name = WindowServer; SubmitContext = Metal, VMID = 6\n";
    assert_eq!(
        read_report(amd),
        report(Some("tern"), Some(49014), Some("AMD Radeon R9 M390"))
    );
    assert_eq!(
        read_report(&format!("Application: {WEBKIT_GPU} [1151]\n")),
        report(Some(WEBKIT_GPU), Some(1151), None)
    );
    assert_eq!(
        read_report(&format!("Process: {WEBKIT_GPU}\nPID: 1151\n")),
        report(Some(WEBKIT_GPU), Some(1151), None)
    );
}

#[test]
fn an_unknown_format_names_nothing_and_a_name_never_carries_a_path_nor_a_line() {
    for text in [
        "",
        "{\"bug_type\":\"284\"}\n{}",
        "\u{0}\u{1}\u{2}",
        ":::\n:",
        "PID: x",
    ] {
        assert_eq!(read_report(text), Report::default(), "{text:?}");
    }
    let r =
        read_report("Application: /Users/ada/secret/tool\u{7}\nGraphics Hardware: /Users/ada/x");
    assert_eq!(r.process.as_deref(), Some("tool"));
    assert_eq!(r.card.as_deref(), Some("x"));
    let long = read_report(&format!("Application: {}", "a".repeat(5000)));
    assert_eq!(long.process.unwrap().len(), 64);
}

/// The one view of the tests: on screen or not, or closed; who looked at it.
#[derive(Clone)]
struct FakeView {
    shown: Arc<Mutex<Option<bool>>>,
    lookers: Arc<Mutex<Vec<std::thread::ThreadId>>>,
    done: Arc<Mutex<Vec<String>>>,
}

impl View for FakeView {
    fn label(&self) -> String {
        "main".into()
    }
    fn shown(&self) -> Option<bool> {
        self.lookers.lock().push(std::thread::current().id());
        *self.shown.lock()
    }
    fn draw(&self) -> Result<(), String> {
        self.done.lock().push("redraw".into());
        Ok(())
    }
}

/// A window of the tests: its graphics process, what runs under each pid, and what was asked of it.
struct Fake {
    ours: Result<i32, String>,
    webkit: bool,
    view: FakeView,
    done: Arc<Mutex<Vec<String>>>,
}

impl Screen for Fake {
    type View = FakeView;
    fn gpu_pid(&self) -> Result<i32, String> {
        self.ours.clone()
    }
    fn is_webkit_gpu(&self, _pid: i32) -> bool {
        self.webkit
    }
    fn end(&self, pid: i32) -> Result<(), String> {
        self.done.lock().push(format!("end {pid}"));
        Ok(())
    }
    fn replaced(&self, _old: i32) -> Option<i32> {
        Some(4243)
    }
    fn views(&self) -> Vec<FakeView> {
        vec![self.view.clone()]
    }
    fn restarted(&self) {
        self.done.lock().push("told".into());
    }
}

struct Trial {
    done: Arc<Mutex<Vec<String>>>,
    said: Arc<Mutex<Vec<String>>>,
    view: FakeView,
    screen: Option<Fake>,
}

impl Trial {
    fn new(ours: Result<i32, &str>, webkit: bool) -> Self {
        let done = Arc::new(Mutex::new(Vec::new()));
        let view = FakeView {
            shown: Arc::new(Mutex::new(Some(true))),
            lookers: Arc::default(),
            done: done.clone(),
        };
        Self {
            screen: Some(Fake {
                ours: ours.map_err(String::from),
                webkit,
                view: view.clone(),
                done: done.clone(),
            }),
            view,
            done,
            said: Arc::default(),
        }
    }
    fn say(&self) -> Say {
        let said = self.said.clone();
        Arc::new(move |line| said.lock().push(line))
    }
    fn reactor(&mut self) -> Reactor<Fake> {
        Reactor::new(self.screen.take().unwrap(), self.say(), LOOK)
    }
    fn done(&self) -> Vec<String> {
        std::mem::take(&mut *self.done.lock())
    }
    fn said(&self) -> String {
        std::mem::take(&mut *self.said.lock()).join("\n")
    }
    /// Waits until `n` gestures were made, then a little more: none may follow.
    fn wait(&self, n: usize) -> Vec<String> {
        let end = Instant::now() + Duration::from_secs(20);
        while self.done.lock().len() < n && Instant::now() < end {
            std::thread::sleep(Duration::from_millis(20));
        }
        std::thread::sleep(Duration::from_millis(1500));
        self.done()
    }
}

/// How often a view out of sight is looked at, here.
const LOOK: Duration = Duration::from_millis(50);

const RESTARTED: [&str; 3] = ["end 4242", "redraw", "told"];

#[test]
fn a_report_that_names_webkits_graphics_process_restarts_ours_and_draws_once() {
    // Without a pid, the report may be Safari's: ours is restarted all the same, once a minute at most.
    for pid in [None, Some(4242)] {
        let mut t = Trial::new(Ok(4242), true);
        let r = report(Some(WEBKIT_GPU), pid, Some("Intel UHD Graphics 630"));
        t.reactor().react(Ask::Report(r), Instant::now());
        assert_eq!(t.done(), RESTARTED);
        let said = t.said();
        assert!(said.contains("com.apple.WebKit.GPU"), "{said}");
        assert!(said.contains("Intel UHD Graphics 630"), "{said}");
        assert!(said.contains("restarted (4242, now 4243)"), "{said}");
        assert!(said.contains("drawn again (1 views)"), "{said}");
    }
}

#[test]
fn a_report_on_another_process_only_draws_again() {
    for r in [
        report(Some("mediaanalysisd"), None, None),
        report(Some("mediaanalysisd"), Some(4242), None),
        // WebKit's, but of another app.
        report(Some(WEBKIT_GPU), Some(99), None),
        Report::default(),
    ] {
        let mut t = Trial::new(Ok(4242), true);
        t.reactor().react(Ask::Report(r.clone()), Instant::now());
        assert_eq!(t.done(), ["redraw"], "{r:?}");
    }
}

/// The threads that look at the view while it is out of sight, the reactor's (this one) aside.
fn waits(t: &Trial) -> usize {
    t.view.lookers.lock().clear();
    std::thread::sleep(LOOK * 10);
    let looked = t.view.lookers.lock().clone();
    looked
        .into_iter()
        .collect::<std::collections::HashSet<_>>()
        .len()
}

#[test]
fn sixteen_hangs_out_of_sight_make_one_wait_and_one_drawing_when_the_view_shows() {
    let mut t = Trial::new(Ok(4242), true);
    let mut reactor = t.reactor();
    *t.view.shown.lock() = Some(false);
    for _ in 0..16 {
        reactor.react(Ask::Report(Report::default()), Instant::now());
    }
    assert_eq!(waits(&t), 1);
    assert_eq!(t.done(), [""; 0], "nothing is drawn out of sight");
    let said = t.said();
    assert_eq!(said.matches("process unknown").count(), 16, "{said}");
    assert_eq!(said.matches("once it shows").count(), 1, "{said}");
    *t.view.shown.lock() = Some(true);
    assert_eq!(t.wait(1), ["redraw"]);
    assert_eq!(waits(&t), 0);
    // Out of sight again: waited for again.
    *t.view.shown.lock() = Some(false);
    reactor.react(Ask::ByHand, Instant::now());
    assert_eq!(waits(&t), 1);
}

#[test]
fn a_view_closed_while_it_is_waited_for_ends_the_wait() {
    let mut t = Trial::new(Ok(4242), true);
    let mut reactor = t.reactor();
    *t.view.shown.lock() = Some(false);
    reactor.react(Ask::Report(Report::default()), Instant::now());
    assert_eq!(waits(&t), 1);
    *t.view.shown.lock() = None;
    std::thread::sleep(LOOK * 10);
    assert_eq!(waits(&t), 0);
    assert_eq!(t.done(), [""; 0]);
    // Another of the same name is drawn, or waited for, as any.
    *t.view.shown.lock() = Some(false);
    reactor.react(Ask::Report(Report::default()), Instant::now());
    assert_eq!(waits(&t), 1);
}

#[test]
fn the_graphics_process_is_restarted_once_a_minute_at_most_by_hand_or_not() {
    let mut t = Trial::new(Ok(4242), true);
    let mut reactor = t.reactor();
    let start = Instant::now();
    let at = |s| start + Duration::from_secs(s);
    let ours = || Ask::Report(report(Some(WEBKIT_GPU), None, None));
    reactor.react(Ask::ByHand, at(0));
    assert_eq!(t.done(), RESTARTED);
    t.said();
    reactor.react(ours(), at(1));
    reactor.react(Ask::ByHand, at(59));
    assert_eq!(t.done(), ["redraw", "redraw"]);
    assert!(t.said().contains("not restarted: less than a minute"));
    reactor.react(Ask::ByHand, at(60));
    assert_eq!(t.done(), RESTARTED);
}

#[test]
fn a_pid_that_is_no_longer_webkits_graphics_process_gets_no_signal() {
    let mut t = Trial::new(Ok(4242), false);
    t.reactor().react(Ask::ByHand, Instant::now());
    assert_eq!(t.done(), ["redraw"]);
    let said = t.said();
    assert!(said.contains("not restarted: 4242 is not"), "{said}");
}

#[test]
fn without_the_private_selector_the_window_is_drawn_again_and_the_log_says_why() {
    let mut t = Trial::new(Err("this WebKit does not tell its graphics process"), true);
    t.reactor().react(Ask::ByHand, Instant::now());
    assert_eq!(t.done(), ["redraw"]);
    let said = t.said();
    assert!(
        said.contains("not restarted: this WebKit does not tell"),
        "{said}"
    );
}

fn write(dir: &Path, name: &str, text: &str) {
    std::fs::write(dir.join(name), text).unwrap();
}

/// Waits until the folder is followed: what is in it before that does not count.
fn followed(t: &Trial) {
    let end = Instant::now() + Duration::from_secs(20);
    while !t.said.lock().iter().any(|l| l.contains("followed")) {
        assert!(Instant::now() < end, "never followed: {}", t.said());
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn a_new_report_draws_once_and_those_already_there_do_nothing() {
    let dir = test_dir("gpu-restart-new");
    write(&dir, "Kernel_old.gpuRestart", &intel(WEBKIT_GPU, ""));
    let mut t = Trial::new(Ok(4242), true);
    let _gpu = start(
        Source::gpu_restarts(dir.clone()),
        t.screen.take().unwrap(),
        t.say(),
    );
    followed(&t);
    assert_eq!(t.wait(0), [""; 0]);
    // The old one touched again, and what is no report: nothing.
    write(&dir, "Kernel_old.gpuRestart", &intel(WEBKIT_GPU, "again"));
    write(&dir, "other.ips", &intel(WEBKIT_GPU, ""));
    write(&dir, ".hidden.gpuRestart", &intel(WEBKIT_GPU, ""));
    assert_eq!(t.wait(0), [""; 0]);
    write(&dir, "Kernel_new.gpuRestart", &intel("mediaanalysisd", ""));
    assert_eq!(t.wait(1), ["redraw"]);
    assert!(t.said().contains("mediaanalysisd"));
}

#[test]
fn a_report_written_in_several_times_counts_once_and_is_read_whole() {
    let dir = test_dir("gpu-restart-slow");
    let mut t = Trial::new(Ok(4242), true);
    let _gpu = start(
        Source::gpu_restarts(dir.clone()),
        t.screen.take().unwrap(),
        t.say(),
    );
    followed(&t);
    let text = intel(WEBKIT_GPU, WEBKIT_PATH);
    // The name of the process comes in the last write.
    let cuts = [0, 10, 40, text.len()];
    for cut in cuts {
        write(&dir, "Kernel_slow.gpuRestart", &text[..cut]);
        std::thread::sleep(Duration::from_millis(200));
    }
    assert_eq!(t.wait(3), RESTARTED);
}

#[test]
fn a_report_moved_once_read_does_not_count_again() {
    let dir = test_dir("gpu-restart-moved");
    std::fs::create_dir_all(dir.join("Retired")).unwrap();
    let mut t = Trial::new(Ok(4242), true);
    let _gpu = start(
        Source::gpu_restarts(dir.clone()),
        t.screen.take().unwrap(),
        t.say(),
    );
    followed(&t);
    write(&dir, "a.gpuRestart", &intel("mediaanalysisd", ""));
    assert_eq!(t.wait(1), ["redraw"]);
    std::fs::rename(dir.join("a.gpuRestart"), dir.join("Retired/a.gpuRestart")).unwrap();
    assert_eq!(t.wait(0), [""; 0]);
    // Back under its name: the same report.
    std::fs::rename(dir.join("Retired/a.gpuRestart"), dir.join("a.gpuRestart")).unwrap();
    assert_eq!(t.wait(0), [""; 0]);
    write(&dir, "b.gpuRestart", &intel("mediaanalysisd", ""));
    assert_eq!(t.wait(1), ["redraw"]);
}

#[test]
fn a_report_gone_before_it_is_read_draws_again_once_without_a_restart() {
    let dir = test_dir("gpu-restart-gone");
    let mut t = Trial::new(Ok(4242), true);
    let _gpu = start(
        Source::gpu_restarts(dir.clone()),
        t.screen.take().unwrap(),
        t.say(),
    );
    followed(&t);
    write(&dir, "gone.gpuRestart", &intel(WEBKIT_GPU, ""));
    std::fs::remove_file(dir.join("gone.gpuRestart")).unwrap();
    assert_eq!(t.wait(1), ["redraw"]);
    assert!(t.said().contains("process unknown"));
    // The next one is followed as before.
    write(&dir, "next.gpuRestart", &intel(WEBKIT_GPU, ""));
    assert_eq!(t.wait(3), RESTARTED);
}

#[test]
fn a_folder_that_is_missing_or_unreadable_is_one_line_and_the_command_still_works() {
    let dir = test_dir("gpu-restart-missing");
    write(&dir, "a-file", "");
    // Not there; and there, but not a folder (as one an account may not read: `read_dir` fails the same way).
    for folder in [dir.join("nothing"), dir.join("a-file")] {
        let mut t = Trial::new(Ok(4242), true);
        let gpu = start(
            Source::gpu_restarts(folder),
            t.screen.take().unwrap(),
            t.say(),
        );
        assert_eq!(t.wait(0), [""; 0]);
        let said = t.said();
        assert_eq!(said.lines().count(), 1, "{said}");
        assert!(said.contains("not followed"), "{said}");
        assert!(!said.contains("gpu-restart-missing"), "a path: {said}");
        gpu.by_hand();
        assert_eq!(t.wait(3), RESTARTED);
    }
}

#[test]
fn a_report_of_an_unknown_format_draws_again_and_says_so() {
    let dir = test_dir("gpu-restart-unknown");
    let mut t = Trial::new(Ok(4242), true);
    let _gpu = start(
        Source::gpu_restarts(dir.clone()),
        t.screen.take().unwrap(),
        t.say(),
    );
    followed(&t);
    write(&dir, "x.gpuRestart", "{\"secret\":\"/Users/ada\"}");
    assert_eq!(t.wait(1), ["redraw"]);
    let said = t.said();
    assert!(said.contains("process unknown"), "{said}");
    assert!(!said.contains("ada"), "{said}");
}
