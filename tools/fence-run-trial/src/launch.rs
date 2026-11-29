//! Le lancement sous le jeton : `CreateProcessAsUser`, **ses poignées et sa console héritées**, tout l'arbre tenu par
//! un Job, le code de sortie rendu.
//!
//! - Les trois poignées standard du lanceur (une console, une pseudo-console, des tubes) sont rendues héritables et
//!   seules données à l'enfant (`PROC_THREAD_ATTRIBUTE_HANDLE_LIST`) : il n'hérite d'aucune autre poignée du lanceur.
//! - Ni `CREATE_NEW_CONSOLE` ni `DETACHED_PROCESS` : l'enfant s'attache à la console du lanceur, la pseudo-console
//!   d'une vue terminal comprise.
//! - L'enfant naît suspendu, entre dans un Job « tué à la fermeture », puis repart : ce qu'il lance y reste, et tout
//!   l'arbre meurt avec le lanceur ou quand l'enfant a fini.
//! - Ctrl+C va à l'enfant (même console) ; le lanceur, lui, l'ignore pour attendre sa fin et rendre son code.

use std::ffi::{OsStr, OsString};
use std::io;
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
    InitializeProcThreadAttributeList, ResumeThread, UpdateProcThreadAttribute,
    WaitForSingleObject, CREATE_SUSPENDED, CREATE_UNICODE_ENVIRONMENT,
    EXTENDED_STARTUPINFO_PRESENT, INFINITE, LPPROC_THREAD_ATTRIBUTE_LIST, PROCESS_INFORMATION,
    PROC_THREAD_ATTRIBUTE_HANDLE_LIST, STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

use crate::token::{derive, TokenSpec};
use crate::wide::{last_error, wide};

/// Une commande à lancer sous le jeton.
#[derive(Clone, Debug)]
pub struct Launch {
    pub token: TokenSpec,
    /// Le programme : un chemin, ou un nom cherché dans `PATH` (avec `PATHEXT`).
    pub program: OsString,
    pub args: Vec<OsString>,
    pub cwd: Option<PathBuf>,
    /// Les variables posées ou changées par-dessus celles du lanceur.
    pub env: Vec<(OsString, OsString)>,
}

/// Cherche `program` dans `PATH` comme le ferait un shell : un chemin est gardé tel quel.
pub fn resolve(program: &OsStr) -> io::Result<PathBuf> {
    let p = Path::new(program);
    if p.components().count() > 1 || p.is_absolute() {
        return Ok(p.to_path_buf());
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
    Err(io::Error::new(
        io::ErrorKind::NotFound,
        format!("introuvable dans PATH : {}", p.display()),
    ))
}

/// Un argument cité selon les règles de `CommandLineToArgvW` (et du C de Microsoft).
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

/// La ligne de commande, et le programme que Windows lance (`cmd.exe` pour un `.cmd` ou un `.bat`).
pub fn command_line(program: &Path, args: &[OsString]) -> (PathBuf, Vec<u16>) {
    let ext = program
        .extension()
        .map(|e| e.to_string_lossy().to_ascii_lowercase())
        .unwrap_or_default();
    let mut line = Vec::new();
    if ext == "cmd" || ext == "bat" {
        // `cmd /d /s /c ""x.cmd" args"` : /s ôte les guillemets du bord, et garde ceux du dedans.
        let cmd = PathBuf::from(
            std::env::var_os("ComSpec").unwrap_or_else(|| r"C:\Windows\System32\cmd.exe".into()),
        );
        quote_arg(cmd.as_os_str(), &mut line);
        line.extend(OsStr::new(" /d /s /c \"").encode_wide());
        quote_arg(program.as_os_str(), &mut line);
        for a in args {
            line.push(b' ' as u16);
            quote_arg(a, &mut line);
        }
        line.push(b'"' as u16);
        line.push(0);
        return (cmd, line);
    }
    quote_arg(program.as_os_str(), &mut line);
    for a in args {
        line.push(b' ' as u16);
        quote_arg(a, &mut line);
    }
    line.push(0);
    (program.to_path_buf(), line)
}

/// Le bloc d'environnement : celui du lanceur, avec `env` par-dessus, trié sans casse comme Windows le veut.
pub fn env_block(env: &[(OsString, OsString)]) -> Vec<u16> {
    let mut vars: Vec<(OsString, OsString)> = std::env::vars_os().collect();
    for (k, v) in env {
        vars.retain(|(k2, _)| !k2.eq_ignore_ascii_case(k));
        vars.push((k.clone(), v.clone()));
    }
    vars.sort_by_key(|(k, _)| k.to_ascii_uppercase());
    let mut block = Vec::new();
    for (k, v) in vars {
        block.extend(k.encode_wide());
        block.push(b'=' as u16);
        block.extend(v.encode_wide());
        block.push(0);
    }
    block.push(0);
    block
}

struct Handle(HANDLE);

impl Drop for Handle {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: la poignée est à nous.
            unsafe { CloseHandle(self.0) };
        }
    }
}

unsafe extern "system" fn ignore_ctrl(kind: u32) -> BOOL {
    // Ctrl+C et Ctrl+Pause vont à l'enfant, qui partage la console : le lanceur attend sa fin. Le reste (la fenêtre
    // fermée, la session close) suit le cours ordinaire : le lanceur meurt, et le Job tue l'arbre.
    (kind == CTRL_C_EVENT || kind == CTRL_BREAK_EVENT) as BOOL
}

/// Les poignées standard du lanceur, rendues héritables, sans les nulles ni les doublons.
fn std_handles() -> [HANDLE; 3] {
    // SAFETY: GetStdHandle ne fait que lire ; SetHandleInformation échoue sans dommage sur une poignée qui n'en est pas.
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

/// Lance la commande sous le jeton, attend sa fin et celle de son arbre, et rend son code de sortie.
pub fn run(l: &Launch) -> io::Result<u32> {
    let token = derive(&l.token)?;
    let program = resolve(&l.program)?;
    let (app, mut line) = command_line(&program, &l.args);
    let app = wide(&app);
    let env = env_block(&l.env);
    let cwd = l.cwd.as_ref().map(wide);

    // SAFETY: chaque pointeur montre une mémoire qui vit jusqu'à la fin de l'appel qui le lit ; les poignées rendues
    // par Windows sont fermées par `Handle`.
    unsafe {
        SetConsoleCtrlHandler(Some(ignore_ctrl), 1);

        let job = Handle(CreateJobObjectW(std::ptr::null(), std::ptr::null()));
        if job.0.is_null() {
            return Err(last_error("CreateJobObject"));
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
            return Err(last_error("SetInformationJobObject"));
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
            return Err(last_error("InitializeProcThreadAttributeList"));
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
            return Err(last_error("UpdateProcThreadAttribute (poignées)"));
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
            token.handle(),
            app.as_ptr(),
            line.as_mut_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            (!inherit.is_empty()) as BOOL,
            CREATE_SUSPENDED | CREATE_UNICODE_ENVIRONMENT | EXTENDED_STARTUPINFO_PRESENT,
            env.as_ptr() as _,
            cwd.as_ref().map_or(std::ptr::null(), |c| c.as_ptr()),
            &si.StartupInfo,
            &mut pi,
        );
        DeleteProcThreadAttributeList(list);
        if ok == 0 {
            return Err(last_error(&format!(
                "CreateProcessAsUser ({})",
                program.display()
            )));
        }
        let process = Handle(pi.hProcess);
        let thread = Handle(pi.hThread);
        if AssignProcessToJobObject(job.0, process.0) == 0 {
            let e = last_error("AssignProcessToJobObject");
            TerminateJobObject(job.0, 1);
            windows_sys::Win32::System::Threading::TerminateProcess(process.0, 1);
            return Err(e);
        }
        ResumeThread(thread.0);
        WaitForSingleObject(process.0, INFINITE);
        let mut code = 0u32;
        GetExitCodeProcess(process.0, &mut code);
        // Ce que l'enfant a laissé tourner (un serveur, un démon) meurt avec lui : le projet d'essai se retire ensuite.
        TerminateJobObject(job.0, code);
        Ok(code)
    }
}
