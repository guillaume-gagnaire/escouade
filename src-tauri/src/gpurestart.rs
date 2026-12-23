//! The graphics card that hangs under macOS (ESC-984). macOS then restarts the card and writes a `.gpuRestart` report;
//! what it was drawing may be lost. WebKit's graphics process does not end: nothing tells the app, and its window was
//! seen with empty parts on an Intel Mac that had such reports (that the hang is what emptied it is not proven). So the
//! reports are followed, and at each new one:
//!
//! - every view of the app is drawn again whole ([`View::draw`]), one out of sight once it shows;
//! - before that, when the report names WebKit's graphics process, Escouade's own is ended, and WebKit starts another:
//!   on that Mac, starting the app again, hence another such process, is what brought the window back.
//!
//! « Redessiner la fenêtre » (the View menu, the palette) does both by hand.
//!
//! **Whose process the report names.** The header of a report carries no pid on Intel cards, and most of those of that
//! Mac name no process at all: the views are then only drawn again. When it names WebKit's without a pid, that is taken
//! for ours, though it may be Safari's. One restart too many costs little, and there is one a minute at most
//! ([`RESTART_EVERY`]): WebKit ends the pages' processes too when its graphics process ends more than twice in 30 s.
//! The signal only ever goes to the pid WebKit gives for this app, checked just before to run WebKit's graphics program.
//!
//! This file holds the rules, tested on every system; `mac` holds what only macOS does. Kept apart from the rest of
//! the app, to be carried to another branch as it is.

#[cfg(target_os = "macos")]
pub mod mac;

use parking_lot::Mutex;
use std::collections::HashSet;
use std::ffi::OsString;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// The program of WebKit's graphics process, and the name a report gives it.
pub const WEBKIT_GPU: &str = "com.apple.WebKit.GPU";

/// The least time between two restarts of the graphics process, by hand or not.
const RESTART_EVERY: Duration = Duration::from_secs(60);

/// How long a report must keep its size to be taken as whole, and the longest it is waited for.
const SETTLED: Duration = Duration::from_millis(600);
const PATIENCE: Duration = Duration::from_secs(10);

/// The folder is read again this often, should the system tell nothing of it.
const RESCAN: Duration = Duration::from_secs(60);

/// What is read of a report: its header is at its top, the registers of the card make the rest.
const HEAD: u64 = 64 * 1024;

/// The longest name kept of a report, for the log.
const NAME: usize = 64;

/// How often a view out of sight is looked at, to be drawn again once it shows: rarely, that may last a night.
const LOOK: Duration = Duration::from_secs(2);

/// Writes a line in the log.
pub type Say = Arc<dyn Fn(String) + Send + Sync>;

/// What a report tells: each part may be missing.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Report {
    pub process: Option<String>,
    pub pid: Option<i32>,
    pub card: Option<String>,
}

/// A name of a report as the log may have it: never a path (its last part), nor anything but printable characters.
fn name(value: &str) -> Option<String> {
    let last = value.rsplit('/').next().unwrap_or_default();
    let clean: String = last.chars().filter(|c| !c.is_control()).collect();
    let clean: String = clean.trim().chars().take(NAME).collect();
    (!clean.is_empty()).then_some(clean)
}

/// The number at the start of `text`.
fn number(text: &str) -> Option<i32> {
    let digits: String = text
        .trim_start()
        .chars()
        .take_while(char::is_ascii_digit)
        .collect();
    digits.parse().ok().filter(|n| *n > 0)
}

/// Reads a report: the lines « Key: value » of its header, before « Report Data ». Apple documents no format: what is
/// not there, or not understood, is left out.
pub fn read_report(text: &str) -> Report {
    let mut report = Report::default();
    let mut path = None;
    for line in text.lines() {
        // An AMD card's: the command it was on (« PID = 49014, Name = tern »), when it is the process named above.
        if let Some((_, rest)) = line.split_once("PID = ") {
            let named = rest.split_once("Name = ").map(|(_, n)| n);
            let named = named.and_then(|n| name(n.split(';').next().unwrap_or_default()));
            if report.pid.is_none() && named.is_some() && named == report.process {
                report.pid = number(rest);
            }
            continue;
        }
        let Some((key, value)) = line.split_once(':') else {
            continue;
        };
        match key.trim().to_ascii_lowercase().as_str() {
            "report data" => break,
            "application" | "process" => {
                // « name [pid] ».
                let (named, pid) = match value.trim().strip_suffix(']') {
                    Some(v) => v.rsplit_once('[').unwrap_or((v, "")),
                    None => (value, ""),
                };
                report.process = report.process.or_else(|| name(named));
                report.pid = report.pid.or_else(|| number(pid));
            }
            "path" => path = path.or_else(|| name(value)),
            "pid" => report.pid = report.pid.or_else(|| number(value)),
            "graphics hardware" => report.card = report.card.or_else(|| name(value)),
            _ => {}
        }
    }
    // The program says WebKit's process better than its name, which may be the one macOS shows of it.
    if report.process.is_none() || path.as_deref() == Some(WEBKIT_GPU) {
        report.process = path;
    }
    report
}

/// Whether a report has the graphics process of this app (`ours`) restarted: it names WebKit's, and no other pid.
fn names_ours(report: &Report, ours: i32) -> bool {
    report.process.as_deref() == Some(WEBKIT_GPU) && report.pid.is_none_or(|pid| pid == ours)
}

/// A view of the app (`mac::MacView`; the tests' own).
pub trait View: Send + 'static {
    /// Its name: one view has one at a time.
    fn label(&self) -> String;
    /// Whether it is on screen, neither hidden nor covered; none once it is closed.
    fn shown(&self) -> Option<bool>;
    /// Draws it again whole. Out of sight, WebKit would draw nothing.
    fn draw(&self) -> Result<(), String>;
}

/// The windows and WebKit, as the rules see them (`mac::MacScreen`; the tests' own).
pub trait Screen: Send + 'static {
    type View: View;
    /// The pid of this app's graphics process, or why it is not known.
    fn gpu_pid(&self) -> Result<i32, String>;
    /// Whether `pid` runs WebKit's graphics program.
    fn is_webkit_gpu(&self, pid: i32) -> bool;
    /// Ends the process `pid`.
    fn end(&self, pid: i32) -> Result<(), String>;
    /// Waits a little for the process that takes the place of `old`.
    fn replaced(&self, old: i32) -> Option<i32>;
    /// Every view of the app.
    fn views(&self) -> Vec<Self::View>;
    /// Tells the app's pages that the graphics process was restarted.
    fn restarted(&self);
}

/// What is asked of the reactor.
#[derive(Debug)]
pub enum Ask {
    /// A new report.
    Report(Report),
    /// « Redessiner la fenêtre ».
    ByHand,
}

/// The views drawn again, each at once or when it shows. The hangs come in bursts (16 in half an hour, at night, seen on
/// the Mac of ESC-984): a view out of sight has one wait at most, and is drawn once when it comes back.
struct Redraws {
    say: Say,
    look: Duration,
    /// The labels of the views waited for.
    waited: Arc<Mutex<HashSet<String>>>,
}

impl Redraws {
    fn redraw<V: View>(&self, views: Vec<V>) {
        let (mut drawn, mut later) = (0, 0);
        let mut failed = views.is_empty().then(|| "no window".to_string());
        for view in views {
            match view.shown() {
                None => {}
                Some(true) => {
                    // Its wait, if one still sleeps, has nothing left to draw.
                    self.waited.lock().remove(&view.label());
                    match view.draw() {
                        Ok(()) => drawn += 1,
                        Err(e) => failed = Some(e),
                    }
                }
                Some(false) if self.waited.lock().insert(view.label()) => {
                    later += 1;
                    self.wait(view);
                }
                // Waited for already.
                Some(false) => {}
            }
        }
        if drawn > 0 {
            (self.say)(format!("window drawn again ({drawn} views)"));
        }
        if later > 0 {
            (self.say)(format!(
                "window out of sight, drawn again once it shows ({later} views)"
            ));
        }
        if let Some(e) = failed {
            (self.say)(format!("window not drawn again: {e}"));
        }
    }

    /// Draws `view` once it shows, on a thread of its own; closed meanwhile, it ends the wait.
    fn wait<V: View>(&self, view: V) {
        let (say, look, waited) = (self.say.clone(), self.look, self.waited.clone());
        std::thread::spawn(move || {
            let label = view.label();
            loop {
                std::thread::sleep(look);
                match view.shown() {
                    Some(false) if waited.lock().contains(&label) => {}
                    shown => {
                        let mine = waited.lock().remove(&label);
                        if mine && shown == Some(true) {
                            say(match view.draw() {
                                Ok(()) => "window back in sight, drawn again".into(),
                                Err(e) => format!("window not drawn again: {e}"),
                            });
                        }
                        return;
                    }
                }
            }
        });
    }
}

/// Does what each hang, and each request, calls for. One for the app, on its own thread: one gesture at a time.
pub struct Reactor<S> {
    screen: S,
    say: Say,
    redraws: Redraws,
    last: Option<Instant>,
}

impl<S: Screen> Reactor<S> {
    /// `look`: how often a view out of sight is looked at.
    pub fn new(screen: S, say: Say, look: Duration) -> Self {
        Self {
            screen,
            redraws: Redraws {
                say: say.clone(),
                look,
                waited: Arc::default(),
            },
            say,
            last: None,
        }
    }

    /// The whole answer to `ask`, at `now`: the graphics process restarted when it must be, then one full drawing.
    pub fn react(&mut self, ask: Ask, now: Instant) {
        let restarted = match &ask {
            Ask::ByHand => {
                (self.say)("window to draw again, asked by hand".into());
                self.restart(None, now)
            }
            Ask::Report(r) => {
                (self.say)(format!(
                    "graphics card hang reported: process {}{}, card {}",
                    r.process.as_deref().unwrap_or("unknown"),
                    r.pid.map(|p| format!(" (pid {p})")).unwrap_or_default(),
                    r.card.as_deref().unwrap_or("unknown"),
                ));
                // Another's process: nothing of WebKit's to ask.
                r.process.as_deref() == Some(WEBKIT_GPU) && self.restart(Some(r), now)
            }
        };
        self.redraws.redraw(self.screen.views());
        if restarted {
            self.screen.restarted();
        }
    }

    /// Restarts the graphics process, for `report` or by hand; whether it did.
    fn restart(&mut self, report: Option<&Report>, now: Instant) -> bool {
        let done = self.try_restart(report, now);
        let (line, ok) = match done {
            Ok(line) => (format!("graphics process restarted ({line})"), true),
            Err(why) => (format!("graphics process not restarted: {why}"), false),
        };
        (self.say)(line);
        ok
    }

    fn try_restart(&mut self, report: Option<&Report>, now: Instant) -> Result<String, String> {
        let since = self.last.map(|last| now.saturating_duration_since(last));
        if since.is_some_and(|since| since < RESTART_EVERY) {
            return Err("less than a minute after the last time".into());
        }
        let pid = self.screen.gpu_pid()?;
        if report.is_some_and(|r| !names_ours(r, pid)) {
            return Err(format!("the report names another than {pid}, ours"));
        }
        // Just before the signal: a pid is given again once its process ended.
        if !self.screen.is_webkit_gpu(pid) {
            return Err(format!("{pid} is not {WEBKIT_GPU}"));
        }
        self.screen.end(pid)?;
        self.last = Some(now);
        Ok(match self.screen.replaced(pid) {
            Some(new) => format!("{pid}, now {new}"),
            None => format!("{pid}, no other seen yet"),
        })
    }
}

/// Where the reports come, and which files are some: all there is to change should macOS move or name them otherwise.
#[derive(Clone)]
pub struct Source {
    pub dir: PathBuf,
    pub is_report: fn(&str) -> bool,
}

impl Source {
    /// The reports of macOS as they were seen, in `dir`: `….gpuRestart` files at its top.
    pub fn gpu_restarts(dir: PathBuf) -> Self {
        Self {
            dir,
            is_report: |name| name.ends_with(".gpuRestart") && !name.starts_with('.'),
        }
    }
}

/// The reports of a source: those already there do not count, nor a name twice, wherever its file goes afterwards.
struct Reports {
    source: Source,
    seen: HashSet<OsString>,
}

impl Reports {
    fn open(source: Source) -> std::io::Result<Self> {
        let mut reports = Self {
            source,
            seen: HashSet::new(),
        };
        reports.fresh(Vec::new())?;
        Ok(reports)
    }

    /// The reports come since the last time: those `told` by the system (one may be gone already, moved or erased as
    /// soon as written), and those the folder holds.
    fn fresh(&mut self, told: Vec<OsString>) -> std::io::Result<Vec<PathBuf>> {
        let there = std::fs::read_dir(&self.source.dir)?;
        let there = there.flatten().map(|entry| entry.file_name());
        let mut found = Vec::new();
        for name in told.into_iter().chain(there) {
            if (self.source.is_report)(&name.to_string_lossy()) && self.seen.insert(name.clone()) {
                found.push(self.source.dir.join(name));
            }
        }
        Ok(found)
    }
}

/// The names an event of the system tells, of files at the top of `dir` (its real path: the system gives that one).
fn names_at(dir: &Path, event: &notify::Event) -> Vec<OsString> {
    let here = event.paths.iter().filter(|p| p.parent() == Some(dir));
    here.filter_map(|p| p.file_name().map(Into::into)).collect()
}

/// The head of the report at `path`, once its size no longer changes.
fn whole(path: &Path) -> std::io::Result<String> {
    let start = Instant::now();
    let mut size = std::fs::metadata(path)?.len();
    let mut since = Instant::now();
    while (since.elapsed() < SETTLED || size == 0) && start.elapsed() < PATIENCE {
        std::thread::sleep(Duration::from_millis(100));
        let now = std::fs::metadata(path)?.len();
        if now != size {
            (size, since) = (now, Instant::now());
        }
    }
    let mut head = Vec::new();
    std::fs::File::open(path)?
        .take(HEAD)
        .read_to_end(&mut head)?;
    Ok(String::from_utf8_lossy(&head).into_owned())
}

/// Follows the folder until the reactor is gone. A folder that cannot be read (missing, or an account that is not an
/// administrator's) is said once, and nothing follows it.
fn follow(source: Source, say: &Say, asks: &Sender<Ask>) {
    use notify::Watcher;
    let (woken, wakes) = channel::<Vec<OsString>>();
    let real = std::fs::canonicalize(&source.dir).unwrap_or_else(|_| source.dir.clone());
    // Watched by its real path, before it is read: nothing falls in between.
    let at = real.clone();
    let mut watcher = notify::recommended_watcher(move |ev: notify::Result<notify::Event>| {
        // Linux tells a folder read too (the tests): reading it would wake it again.
        match ev {
            Ok(ev) if ev.kind.is_access() => {}
            Ok(ev) => drop(woken.send(names_at(&at, &ev))),
            Err(_) => drop(woken.send(Vec::new())),
        }
    });
    let watched = match &mut watcher {
        Ok(w) => w.watch(&real, notify::RecursiveMode::NonRecursive).is_ok(),
        Err(_) => false,
    };
    let mut reports = match Reports::open(source) {
        Ok(reports) => reports,
        Err(e) => {
            // The kind alone: the system's message may hold a path.
            say(format!("graphics card reports not followed: {}", e.kind()));
            return;
        }
    };
    say(if watched {
        "graphics card reports followed".into()
    } else {
        "graphics card reports followed, read once a minute".to_string()
    });
    let mut lost = false;
    while let Some(told) = wait(&wakes, watched) {
        let fresh = match reports.fresh(told) {
            Ok(fresh) => {
                lost = false;
                fresh
            }
            Err(e) => {
                if !lost {
                    say(format!("graphics card reports not read: {}", e.kind()));
                }
                lost = true;
                continue;
            }
        };
        for path in fresh {
            // One that cannot be read, or that is gone already, is a hang all the same: of a process unknown.
            let report = match whole(&path) {
                Ok(text) => read_report(&text),
                Err(e) => {
                    say(format!("graphics card report not read: {}", e.kind()));
                    Report::default()
                }
            };
            if asks.send(Ask::Report(report)).is_err() {
                return;
            }
        }
    }
}

/// Waits for the folder to change, or for the time to read it again: the names the system told; none once nothing can
/// wake it any more.
fn wait(wakes: &Receiver<Vec<OsString>>, watched: bool) -> Option<Vec<OsString>> {
    if !watched {
        std::thread::sleep(RESCAN);
        return Some(Vec::new());
    }
    match wakes.recv_timeout(RESCAN) {
        Ok(mut told) => {
            told.extend(wakes.try_iter().flatten());
            Some(told)
        }
        Err(RecvTimeoutError::Timeout) => Some(Vec::new()),
        Err(RecvTimeoutError::Disconnected) => None,
    }
}

/// The app's (`Manager::manage`): « Redessiner la fenêtre » goes through it.
pub struct GpuRestart {
    asks: Mutex<Sender<Ask>>,
}

impl GpuRestart {
    /// « Redessiner la fenêtre », from the menu or the palette.
    pub fn by_hand(&self) {
        let _ = self.asks.lock().send(Ask::ByHand);
    }
}

/// Follows the reports of `source` and reacts to them on `screen`, on two threads of its own.
pub fn start<S: Screen>(source: Source, screen: S, say: Say) -> GpuRestart {
    let (asks, asked) = channel();
    let mut reactor = Reactor::new(screen, say.clone(), LOOK);
    std::thread::spawn(move || {
        while let Ok(ask) = asked.recv() {
            reactor.react(ask, Instant::now());
        }
    });
    let found = asks.clone();
    std::thread::spawn(move || follow(source, &say, &found));
    GpuRestart {
        asks: Mutex::new(asks),
    }
}
