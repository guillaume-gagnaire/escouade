//! The launch under the fence: every step that builds it passes first, then `CreateProcessAsUser`, **its handles and
//! its console inherited**, the whole tree held by a Job, and the exit code relayed.
//!
//! - The launcher's three standard handles (a console, a pseudo-console, pipes) are made inheritable and the only ones
//!   given to the child (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`): it inherits no other handle of the launcher.
//! - Neither `CREATE_NEW_CONSOLE` nor `DETACHED_PROCESS`: the child attaches to the launcher's console, a terminal
//!   view's pseudo-console included. Its environment and its folder are the launcher's.
//! - The child is born suspended, enters a Job « killed on close », then goes on: what it starts stays in it, and the
//!   whole tree dies with the launcher, or when the child has ended. Escouade's own Job holds the launcher (nested).
//! - Ctrl+C goes to the child (same console); the launcher ignores it, to wait for its end and relay its code.

use std::ffi::{OsStr, OsString};
use std::io::Read;
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};

use windows_sys::core::BOOL;
use windows_sys::Win32::Foundation::{
    CloseHandle, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::System::Console::{
    GetStdHandle, SetConsoleCtrlHandler, CTRL_BREAK_EVENT, CTRL_C_EVENT, STD_ERROR_HANDLE,
    STD_INPUT_HANDLE, STD_OUTPUT_HANDLE,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JobObjectExtendedLimitInformation,
    SetInformationJobObject, TerminateJobObject, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
};
use windows_sys::Win32::System::Threading::{
    CreateProcessAsUserW, DeleteProcThreadAttributeList, GetExitCodeProcess,
    InitializeProcThreadAttributeList, ResumeThread, TerminateProcess, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

use crate::config::{FenceConfig, MAX_LEN};
use crate::refusal::{Refusal, Step};
use crate::sid::Token;
use crate::wide::{last_error, wide};
use crate::{guard, token, Invocation};

/// Reads the configuration file.
pub fn read_config(path: &Path) -> Result<FenceConfig, Refusal> {
    let refuse = |e: String| Refusal::new(Step::Config, format!("{} : {e}", path.display()));
    let f = std::fs::File::open(path).map_err(|e| refuse(format!("illisible ({e})")))?;
    if !f.metadata().map_err(|e| refuse(e.to_string()))?.is_file() {
        return Err(refuse("ce n'est pas un fichier".into()));
    }
    let mut text = String::new();
    f.take(MAX_LEN + 1)
        .read_to_string(&mut text)
        .map_err(|e| refuse(format!("illisible ({e})")))?;
    if text.len() as u64 > MAX_LEN {
        return Err(refuse(format!("plus de {MAX_LEN} octets")));
    }
    // A BOM, which some Windows tools put in front of UTF-8, is no part of the JSON.
    FenceConfig::parse(text.strip_prefix('\u{feff}').unwrap_or(&text)).map_err(refuse)
}

/// Builds the fence for `inv`: the launcher's token checked, the configuration read and checked, the token derived
/// and read back, the configuration out of its reach. Nothing is started.
pub fn prepare(inv: &Invocation) -> Result<Token, Refusal> {
    let own = token::launcher_token()?;
    let config = read_config(&inv.config)?;
    let (sids, set) = token::sids_of(&own, &config)?;
    let fenced = token::derive(&own, &sids, &set)?;
    guard::config_out_of_reach(&fenced, &inv.config)?;
    Ok(fenced)
}

/// Builds the fence, starts the command under it, waits for its end and its tree's, and gives its exit code.
pub fn run(inv: &Invocation) -> Result<u32, Refusal> {
    let fenced = prepare(inv)?;
    let program = resolve(&inv.program).map_err(|e| Refusal::new(Step::Program, e))?;
    let (app, line) =
        command_line(&program, &inv.args).map_err(|e| Refusal::new(Step::Program, e))?;
    // `PWD` is never passed on (WB-4): a program that reads it (OpenCode) would take it for its folder, which is the
    // launcher's, given by Escouade. The command inherits the launcher's environment (`CreateProcessAsUser` without a
    // block of its own): taken out of the launcher's, it is out of the command's.
    std::env::remove_var(DROPPED_VAR);
    start(&fenced, &app, line)
}

/// The variable the command never inherits from the launcher (`run`).
pub const DROPPED_VAR: &str = "PWD";

/// Looks for `program` in `PATH` as a shell would; a path is kept as it is.
pub fn resolve(program: &OsStr) -> Result<PathBuf, String> {
    let p = Path::new(program);
    if p.components().count() > 1 || p.is_absolute() {
        return if p.is_file() {
            Ok(p.to_path_buf())
        } else {
            Err(format!("introuvable : {}", p.display()))
        };
    }
    let exts: Vec<String> = std::env::var("PATHEXT")
        .unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into())
        .split(';')
        .filter(|e| !e.is_empty())
        .map(|e| e.to_ascii_lowercase())
        .collect();
    let has_ext = p.extension().is_some();
    for dir in std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()) {
        if has_ext && dir.join(p).is_file() {
            return Ok(dir.join(p));
        }
        for e in &exts {
            let mut name = program.to_os_string();
            name.push(e);
            let c = dir.join(&name);
            if c.is_file() {
                return Ok(c);
            }
        }
    }
    Err(format!("introuvable dans PATH : {}", p.display()))
}

/// An argument quoted by the rules of `CommandLineToArgvW` (and Microsoft's C runtime).
pub fn quote_arg(arg: &OsStr, out: &mut Vec<u16>) {
    let a: Vec<u16> = arg.encode_wide().collect();
    let needs = a.is_empty()
        || a.iter()
            .any(|&c| c == b' ' as u16 || c == b'\t' as u16 || c == b'"' as u16);
    if !needs {
        out.extend_from_slice(&a);
        return;
    }
    out.push(b'"' as u16);
    let mut backslashes = 0;
    for &c in &a {
        if c == b'\\' as u16 {
            backslashes += 1;
        } else {
            if c == b'"' as u16 {
                out.extend(std::iter::repeat_n(b'\\' as u16, backslashes + 1));
            }
            backslashes = 0;
        }
        out.push(c);
    }
    out.extend(std::iter::repeat_n(b'\\' as u16, backslashes));
    out.push(b'"' as u16);
}

/// What `cmd.exe` cannot be given safely inside quotes: `"` ends them, `%` expands, a line break ends the command.
const UNSAFE_FOR_BATCH: [char; 4] = ['"', '%', '\r', '\n'];

/// The command line, and the program Windows starts (`cmd.exe` for a `.cmd` or a `.bat`).
pub fn command_line(program: &Path, args: &[OsString]) -> Result<(PathBuf, Vec<u16>), String> {
    let ext = program
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut line = Vec::new();
    if ext == "cmd" || ext == "bat" {
        // `cmd /d /v:off /s /c ""x.cmd" "arg"…"`: /s takes off the outer quotes and keeps the inner ones; each
        // argument quoted, so that `&`, `|`, `<`, `>`, `^` stay letters.
        for a in std::iter::once(program.as_os_str()).chain(args.iter().map(|a| a.as_os_str())) {
            let s = a.to_string_lossy();
            if let Some(c) = s.chars().find(|c| UNSAFE_FOR_BATCH.contains(c)) {
                return Err(format!(
                    "l'argument « {s} » ne se passe pas sans risque à {} (il contient {c:?})",
                    program.display()
                ));
            }
        }
        let cmd = PathBuf::from(
            std::env::var_os("ComSpec").unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".into()),
        );
        quote_arg(cmd.as_os_str(), &mut line);
        line.extend(OsStr::new(" /d /v:off /s /c \"").encode_wide());
        for (i, a) in std::iter::once(program.as_os_str())
            .chain(args.iter().map(|a| a.as_os_str()))
            .enumerate()
        {
            if i > 0 {
                line.push(b' ' as u16);
            }
            line.push(b'"' as u16);
            line.extend(a.encode_wide());
            line.push(b'"' as u16);
        }
        line.push(b'"' as u16);
        line.push(0);
        return Ok((cmd, line));
    }
    quote_arg(program.as_os_str(), &mut line);
    for a in args {
        line.push(b' ' as u16);
        quote_arg(a, &mut line);
    }
    line.push(0);
    Ok((program.to_path_buf(), line))
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: the handle is ours.
            unsafe { CloseHandle(self.0) };
        }
    }
}

unsafe extern "system" fn ignore_ctrl(kind: u32) -> BOOL {
    // Ctrl+C and Ctrl+Break go to the child, which shares the console: the launcher waits for its end. The rest (the
    // window closed, the session ended) takes the ordinary course: the launcher dies, and the Job kills the tree.
    (kind == CTRL_C_EVENT || kind == CTRL_BREAK_EVENT) as BOOL
}

/// The launcher's standard handles, made inheritable.
fn std_handles() -> [HANDLE; 3] {
    // SAFETY: GetStdHandle only reads; SetHandleInformation fails harmlessly on what is not a handle.
    unsafe {
        let hs = [
            GetStdHandle(STD_INPUT_HANDLE),
            GetStdHandle(STD_OUTPUT_HANDLE),
            GetStdHandle(STD_ERROR_HANDLE),
        ];
        for h in hs {
            if !h.is_null() && h != INVALID_HANDLE_VALUE {
                SetHandleInformation(h, HANDLE_FLAG_INHERIT, HANDLE_FLAG_INHERIT);
            }
        }
        hs
    }
}

/// Starts `app` with `line` under `fenced`, and waits.
fn start(fenced: &Token, app: &Path, mut line: Vec<u16>) -> Result<u32, Refusal> {
    let app_w = wide(app);
    // SAFETY: each pointer points to memory that lives until the end of the call that reads it; the handles Windows
    // gives are closed by `Handle`.
    unsafe {
        SetConsoleCtrlHandler(Some(ignore_ctrl), 1);

        let job = Handle(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
        if job.0.is_null() {
            return Err(Refusal::new(Step::Job, last_error("CreateJobObject")));
        }
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.0,
            JobObjectExtendedLimitInformation,
            &limits as *const _ as _,
            std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            return Err(Refusal::new(
                Step::Job,
                last_error("SetInformationJobObject"),
            ));
        }

        let hs = std_handles();
        let mut inherit: Vec<HANDLE> = Vec::new();
        for h in hs {
            if !h.is_null() && h != INVALID_HANDLE_VALUE && !inherit.contains(&h) {
                inherit.push(h);
            }
        }

        let mut size = 0usize;
        InitializeProcThreadAttributeList(std::ptr::null_mut(), 1, 0, &mut size);
        let mut attrs = vec![0u64; size.div_ceil(8)];
        let list = attrs.as_mut_ptr() as LPPROC_THREAD_ATTRIBUTE_LIST;
        if InitializeProcThreadAttributeList(list, 1, 0, &mut size) == 0 {
            return Err(Refusal::new(
                Step::Launch,
                last_error("InitializeProcThreadAttributeList"),
            ));
        }
        if !inherit.is_empty()
            && UpdateProcThreadAttribute(
                list,
                0,
                PROC_THREAD_ATTRIBUTE_HANDLE_LIST as usize,
                inherit.as_ptr() as _,
                inherit.len() * std::mem::size_of::<HANDLE>(),
                std::ptr::null_mut(),
                std::ptr::null(),
            ) == 0
        {
            DeleteProcThreadAttributeList(list);
            return Err(Refusal::new(
                Step::Launch,
                last_error("UpdateProcThreadAttribute (poignées)"),
            ));
        }

        let mut si: STARTUPINFOEXW = std::mem::zeroed();
        si.StartupInfo.cb = std::mem::size_of::<STARTUPINFOEXW>() as u32;
        si.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        si.StartupInfo.hStdInput = hs[0];
        si.StartupInfo.hStdOutput = hs[1];
        si.StartupInfo.hStdError = hs[2];
        si.lpAttributeList = list;

        let mut pi: PROCESS_INFORMATION = std::mem::zeroed();
        let ok = CreateProcessAsUserW(
            fenced.handle(),
            app_w.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            (!inherit.is_empty()) as BOOL,
            CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            std::ptr::null(),
            std::ptr::null(),
            &si.StartupInfo,
            &mut pi,
        );
        DeleteProcThreadAttributeList(list);
        if ok == 0 {
            return Err(Refusal::new(
                Step::Launch,
                last_error(&format!("CreateProcessAsUser ({})", app.display())),
            ));
        }
        let process = Handle(pi.hProcess);
        let thread = Handle(pi.hThread);
        // Suspended, it has run nothing yet: out of the Job, it never does.
        if AssignProcessToJobObject(job.0, process.0) == 0 {
            let e = last_error("AssignProcessToJobObject");
            TerminateProcess(process.0, 1);
            return Err(Refusal::new(Step::Job, e));
        }
        if ResumeThread(thread.0) == u32::MAX {
            let e = last_error("ResumeThread");
            TerminateJobObject(job.0, 1);
            return Err(Refusal::new(Step::Launch, e));
        }
        WaitForSingleObject(process.0, INFINITE);
        let mut code = 0u32;
        GetExitCodeProcess(process.0, &mut code);
        // What the child left running (a server, a daemon) dies with it.
        TerminateJobObject(job.0, code);
        Ok(code)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line_of(program: &str, args: &[&str]) -> Result<String, String> {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        command_line(Path::new(program), &args)
            .map(|(_, l)| String::from_utf16_lossy(&l[..l.len() - 1]))
    }

    #[test]
    fn a_program_s_line_is_quoted() {
        assert_eq!(
            line_of(
                r"C:\a b\x.exe",
                &["un", "deux trois", "", r#"q"q"#, r"fin\"]
            )
            .unwrap(),
            r#""C:\a b\x.exe" un "deux trois" "" "q\"q" fin\"#
        );
    }

    #[test]
    fn a_batch_file_goes_through_cmd_with_each_argument_quoted() {
        let l = line_of(r"C:\n\x.cmd", &["a&calc", "b|c", "d e"]).unwrap();
        assert!(
            l.ends_with(r#" /d /v:off /s /c ""C:\n\x.cmd" "a&calc" "b|c" "d e"""#),
            "{l}"
        );
        for bad in ["%PATH%", "a\"b", "a\nb"] {
            let e = line_of(r"C:\n\x.cmd", &[bad]).unwrap_err();
            assert!(e.contains("sans risque"), "{e}");
        }
    }

    #[test]
    fn a_missing_program_is_said() {
        let e = resolve(OsStr::new("escouade-winfence-introuvable-708")).unwrap_err();
        assert!(e.contains("introuvable"), "{e}");
        let e = resolve(OsStr::new(r"C:\nulle\part\x.exe")).unwrap_err();
        assert!(e.contains("introuvable"), "{e}");
        assert!(resolve(OsStr::new("cmd")).unwrap().is_file());
    }
}
