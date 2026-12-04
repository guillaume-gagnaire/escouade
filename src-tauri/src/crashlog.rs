//! What the app says in its journal (`app.log`) as it dies, and what keeps it from dying of a
//! memory the system lacks for a moment (ESC-40). `escouade-server` does the same in its own log
//! (`server.log`, which turns: `turn_journal`, ESC-68).
//!
//! The app's four stops of 2026-11-28 to 2026-12-03 (`0xc0000409`, a `__fastfail` of
//! `std::process::abort`) were all a failed allocation of about 2 MB (the state saved, `save_state`)
//! on a tokio thread, while the system had run out of committed memory: the very moment a `git.exe`
//! could not start (`0xc000012d`, `0xc0000142`). Rust then aborts without a word: no panic, so no
//! hook, and nothing on stderr (a window app has none).
//!
//! - `install_panic_hook` writes every panic (message, place, thread, backtrace) to the journal, then
//!   calls the hook that was there (stderr in a debug build).
//! - `Retrying` is the app's allocator (`main.rs`): the system's, which waits and tries again when an
//!   allocation is refused (the paging file grows, a build ends), and says in the journal what it
//!   got or did not get. The stable toolchain has no hook for a failed allocation
//!   (`std::alloc::set_alloc_error_hook` is unstable), so the allocator is where it can be said.
//!
//! Nothing here may allocate on the way of a failed allocation: the lines are formatted on the
//! stack and written straight to the journal's file, opened in append mode, without the logger's
//! lock (the thread that fails may hold it).

use std::alloc::{GlobalAlloc, Layout, System};
use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::Write as _;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering::SeqCst};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// The journal's file, opened in append mode: the app's for the life of the process (`init_logging`, `set_journal`),
/// `escouade-server`'s as its log turns (`turn_journal`). Null while there is none.
static JOURNAL: AtomicPtr<File> = AtomicPtr::new(std::ptr::null_mut());

/// The journal `turn_journal` gave, which it closes once another takes its place.
static OWNED: AtomicPtr<File> = AtomicPtr::new(std::ptr::null_mut());

/// The writers of the journal at this moment (`with_journal`): a journal replaced is closed once none is left.
static WRITING: AtomicUsize = AtomicUsize::new(0);

/// How long `turn_journal` waits for the writers of the journal it replaces before it leaves it open for good.
const TURN_WAIT: Duration = Duration::from_secs(2);

/// Gives the panic hook and the allocator the journal's file. The first one stays.
pub fn set_journal(file: &'static File) {
    let _ = JOURNAL.compare_exchange(
        std::ptr::null_mut(),
        file as *const File as *mut File,
        SeqCst,
        SeqCst,
    );
}

/// Gives the panic hook and the allocator `file` as the journal from now on, in place of the one before: the log of
/// `escouade-server` (`server.log`), which turns at 5 MB (ESC-68). The one an earlier call gave is closed once nobody
/// writes to it (left open if a writer still does after `TURN_WAIT`).
pub fn turn_journal(file: File) {
    let new = Box::into_raw(Box::new(file));
    let old = JOURNAL.swap(new, SeqCst);
    let owned = OWNED.swap(new, SeqCst);
    if old.is_null() || old != owned {
        return;
    }
    let waited = std::time::Instant::now();
    while WRITING.load(SeqCst) > 0 {
        if waited.elapsed() > TURN_WAIT {
            return;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    // SAFETY: `old` came from `Box::into_raw` above, in an earlier call; no writer holds it any more
    // (`with_journal` counts itself before it reads `JOURNAL`, which no longer gives it).
    drop(unsafe { Box::from_raw(old) });
}

/// `f` given the journal, which stays open while it runs (`turn_journal`). Allocates nothing.
fn with_journal<T>(f: impl FnOnce(Option<&File>) -> T) -> T {
    WRITING.fetch_add(1, SeqCst);
    // SAFETY: a journal is closed only by `turn_journal`, once it is out of `JOURNAL` and `WRITING` is zero.
    let journal = unsafe { JOURNAL.load(SeqCst).as_ref() };
    let out = f(journal);
    WRITING.fetch_sub(1, SeqCst);
    out
}

/// A line formatted on the stack: what does not fit in `N` bytes is cut, nothing is allocated.
pub(crate) struct Line<const N: usize> {
    buf: [u8; N],
    len: usize,
}

impl<const N: usize> Line<N> {
    pub(crate) fn new() -> Self {
        Line {
            buf: [0; N],
            len: 0,
        }
    }

    pub(crate) fn bytes(&self) -> &[u8] {
        &self.buf[..self.len]
    }
}

impl<const N: usize> fmt::Write for Line<N> {
    fn write_str(&mut self, s: &str) -> fmt::Result {
        let room = N - self.len;
        let mut take = s.len().min(room);
        // Cut on a character's boundary.
        while !s.is_char_boundary(take) {
            take -= 1;
        }
        self.buf[self.len..self.len + take].copy_from_slice(&s.as_bytes()[..take]);
        self.len += take;
        Ok(())
    }
}

/// The time, in UTC (said so): the local time would need the time zone, which may be read from a
/// file and allocated on the way.
struct UtcNow;

impl fmt::Display for UtcNow {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let secs = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map_or(0, |d| d.as_secs());
        let (days, rest) = (secs / 86_400, secs % 86_400);
        let (y, m, d) = civil_from_days(days as i64);
        write!(
            f,
            "{y:04}-{m:02}-{d:02} {:02}:{:02}:{:02} UTC",
            rest / 3600,
            rest / 60 % 60,
            rest % 60
        )
    }
}

/// The date of the `days`-th day after 1970-01-01 (Howard Hinnant's `civil_from_days`).
fn civil_from_days(days: i64) -> (i64, u32, u32) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (yoe + era * 400 + i64::from(m <= 2), m, d)
}

// ---------------------------------------------------------------------------------------------
// The panic hook.

/// Writes each panic to the journal (`set_journal`), then lets the hook there before it speak.
pub fn install_panic_hook() {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        with_journal(|journal| {
            if let Some(mut out) = journal {
                write_panic(&mut out, info);
            }
        });
        previous(info);
    }));
}

/// The panic `info` in the journal: a first line with the thread, the place and the message, written
/// at once, then the backtrace (`force_capture`: whatever `RUST_BACKTRACE` says) and, to read its
/// addresses in a build without symbols, where the program is loaded.
pub fn write_panic(out: &mut impl std::io::Write, info: &std::panic::PanicHookInfo<'_>) {
    let thread = std::thread::current();
    let name = thread.name().unwrap_or("<sans nom>");
    let payload = info.payload();
    let message = payload
        .downcast_ref::<&str>()
        .copied()
        .or_else(|| payload.downcast_ref::<String>().map(String::as_str))
        .unwrap_or("<message non textuel>");
    let mut line = Line::<4096>::new();
    let _ = write!(
        line,
        "{} ERROR panique du fil « {name} » ({:?}) ",
        UtcNow,
        thread.id()
    );
    match info.location() {
        Some(at) => {
            let _ = write!(line, "à {}:{}:{}", at.file(), at.line(), at.column());
        }
        None => {
            let _ = write!(line, "en un lieu inconnu");
        }
    }
    let _ = writeln!(line, " : {message}");
    let _ = out.write_all(line.bytes());
    let backtrace = std::backtrace::Backtrace::force_capture();
    // `{:#}`: each frame's address too, which a build without symbols only has.
    let _ = writeln!(
        out,
        "pile (programme chargé vers {:#x}) :\n{backtrace:#}",
        program_anchor()
    );
    let _ = out.flush();
}

/// An address inside the program, to compute the offsets of the backtrace's addresses from (the
/// program's base under Windows).
fn program_anchor() -> usize {
    #[cfg(windows)]
    {
        // SAFETY: a null name asks for the module of the process's program; nothing is kept.
        let base = unsafe {
            windows_sys::Win32::System::LibraryLoader::GetModuleHandleW(std::ptr::null())
        };
        base as usize
    }
    #[cfg(not(windows))]
    {
        install_panic_hook as *const () as usize
    }
}

// ---------------------------------------------------------------------------------------------
// The error mode the children inherit (Windows).

/// The error mode Escouade adds to its own, which each process it starts inherits: no box of the
/// system for a program that cannot start (« git.exe - Erreur d'application », `0xc0000142`, a DLL
/// missing) nor for a file it cannot open. The child exits at once with its code, which the caller
/// says, instead of waiting behind a modal box until someone closes it.
///
/// Without `SEM_NOGPFAULTERRORBOX`, on purpose: it would keep Windows Error Reporting from running
/// for Escouade itself, and with it the crash dumps (`%LOCALAPPDATA%\CrashDumps`) that found the
/// cause of ESC-40. A child that crashes after it has started goes on being reported as before.
#[cfg(windows)]
pub const CHILD_ERROR_MODE: u32 =
    windows_sys::Win32::System::Diagnostics::Debug::SEM_FAILCRITICALERRORS
        | windows_sys::Win32::System::Diagnostics::Debug::SEM_NOOPENFILEERRORBOX;

/// Adds `CHILD_ERROR_MODE` to the process's error mode, keeping what its parent gave it. First
/// thing at the start, before any child.
#[cfg(windows)]
pub fn quiet_child_errors() {
    use windows_sys::Win32::System::Diagnostics::Debug::{GetErrorMode, SetErrorMode};
    // SAFETY: two calls without pointers, on the process's own mode.
    unsafe {
        SetErrorMode(GetErrorMode() | CHILD_ERROR_MODE);
    }
}

// ---------------------------------------------------------------------------------------------
// The allocator.

/// How long a refused allocation waits before each new try: about 4 s in all. The system grows its
/// paging file in that time, or a process ends.
pub const WAITS: [Duration; 8] = [
    Duration::from_millis(10),
    Duration::from_millis(20),
    Duration::from_millis(50),
    Duration::from_millis(100),
    Duration::from_millis(200),
    Duration::from_millis(500),
    Duration::from_millis(1000),
    Duration::from_millis(2000),
];

/// Past this size a refused allocation is not tried again: it is no lack of a moment but a size
/// the system will not give (a `try_reserve` of a library that has its way out).
pub const RETRY_UP_TO: usize = 256 << 20;

/// The system's allocator, which waits and tries again when an allocation is refused (`retry`).
pub struct Retrying;

// SAFETY: every call goes to `System` with the same arguments; trying again only calls it again.
unsafe impl GlobalAlloc for Retrying {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc(layout) };
        if !ptr.is_null() {
            return ptr;
        }
        retry_in_journal(layout.size(), &WAITS, || unsafe { System.alloc(layout) })
    }

    unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
        let ptr = unsafe { System.alloc_zeroed(layout) };
        if !ptr.is_null() {
            return ptr;
        }
        retry_in_journal(layout.size(), &WAITS, || unsafe {
            System.alloc_zeroed(layout)
        })
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        // A refused `realloc` leaves `ptr` as it was: trying again is sound.
        let moved = unsafe { System.realloc(ptr, layout, new_size) };
        if !moved.is_null() {
            return moved;
        }
        retry_in_journal(new_size, &WAITS, || unsafe {
            System.realloc(ptr, layout, new_size)
        })
    }
}

/// What `attempt` gives, tried again after each of `waits` while it gives null, for a size up to
/// `RETRY_UP_TO`. Said in `journal` when it was refused: obtained after how many tries, or not at
/// all (the process then stops, `handle_alloc_error`). Allocates nothing.
pub fn retry(
    size: usize,
    waits: &[Duration],
    journal: Option<&File>,
    mut attempt: impl FnMut() -> *mut u8,
) -> *mut u8 {
    let ptr = attempt();
    if !ptr.is_null() {
        return ptr;
    }
    let waits = if size <= RETRY_UP_TO { waits } else { &[] };
    let mut waited = Duration::ZERO;
    for (n, wait) in waits.iter().enumerate() {
        std::thread::sleep(*wait);
        waited += *wait;
        let ptr = attempt();
        if !ptr.is_null() {
            note(
                journal,
                format_args!(
                    "WARN  allocation de {size} octets refusée par le système, obtenue au {}e essai après {} ms : le système manque de mémoire",
                    n + 2,
                    waited.as_millis()
                ),
            );
            return ptr;
        }
    }
    note(
        journal,
        format_args!(
            "ERROR allocation impossible : {size} octets refusés par le système, {} essais en {} ms ; Escouade s’arrête (le système manque de mémoire)",
            waits.len() + 1,
            waited.as_millis()
        ),
    );
    std::ptr::null_mut()
}

/// `retry`, said in the journal of the moment (`with_journal`): what the allocator runs once the system refused an
/// allocation. Allocates nothing.
pub fn retry_in_journal(
    size: usize,
    waits: &[Duration],
    attempt: impl FnMut() -> *mut u8,
) -> *mut u8 {
    with_journal(|journal| retry(size, waits, journal, attempt))
}

/// A line of the journal, written without allocating.
fn note(journal: Option<&File>, what: fmt::Arguments<'_>) {
    let Some(mut file) = journal else {
        return;
    };
    let mut line = Line::<512>::new();
    let _ = writeln!(line, "{} {what}", UtcNow);
    let _ = file.write_all(line.bytes());
}
