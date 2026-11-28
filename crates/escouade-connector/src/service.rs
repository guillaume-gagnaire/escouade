//! The Windows service (RP-6, § 4.6): `escouade-connector install` puts the program in
//! `%ProgramFiles%\escouade-connector` and makes the service `escouade-connector`, started at boot under the account
//! `NT AUTHORITY\LocalService` (no right on the machine beyond its own folders), started again by Windows when it
//! stops on a failure or for an update; its journal goes to the event viewer (Windows logs › Application, source
//! `escouade-connector`). `uninstall` removes the service, its source and its program; `--purge` its state and
//! `connector.toml` too.
//!
//! The folders and their rights (by their SIDs, which a Windows in another language names otherwise):
//!
//! - `%ProgramFiles%\escouade-connector`: SYSTEM and the administrators, LocalService may change it (the automatic
//!   update puts the new program there itself, its signature checked), the users read it;
//! - `%ProgramData%\escouade-connector` (`connector.toml`, the key, `paired.toml`): SYSTEM, the administrators and
//!   LocalService alone; the key sealed by DPAPI for the machine, so the service opens what `pair`, run by an
//!   administrator, sealed.
//!
//! Nothing is started by `install`: the service waits for `pair`, then `sc start escouade-connector`.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;
use std::time::Duration;

use windows_service::service::{
    ServiceAccess, ServiceAction, ServiceActionType, ServiceControl, ServiceControlAccept,
    ServiceErrorControl, ServiceExitCode, ServiceFailureActions, ServiceFailureResetPeriod,
    ServiceInfo, ServiceStartType, ServiceState, ServiceStatus, ServiceType,
};
use windows_service::service_control_handler::{self, ServiceControlHandlerResult};
use windows_service::service_manager::{ServiceManager, ServiceManagerAccess};
use windows_service::{define_windows_service, service_dispatcher};

use crate::journal::Journal;

/// The service's name, and its source in the event viewer.
pub const NAME: &str = "escouade-connector";
const DISPLAY: &str = "Escouade connector";
const DESCRIPTION: &str = "The connector of a private network for escouade-server: a channel out to the server, the agents' connections to the hosts of connector.toml alone.";
/// The account the service runs as.
pub const ACCOUNT: &str = "NT AUTHORITY\\LocalService";
/// The exit code of a stop for an update: Windows starts the service again (its failure actions).
pub const UPDATE_EXIT: u32 = 75;
/// The messages' file of .NET's own event sources (`%1` alone), so the viewer shows the line as it is.
const MESSAGES: &str = "%SystemRoot%\\Microsoft.NET\\Framework64\\v4.0.30319\\EventLogMessages.dll";
const SOURCE_KEY: &str =
    "HKLM\\SYSTEM\\CurrentControlSet\\Services\\EventLog\\Application\\escouade-connector";

const SYSTEM: &str = "*S-1-5-18";
const ADMINISTRATORS: &str = "*S-1-5-32-544";
const LOCAL_SERVICE: &str = "*S-1-5-19";
const USERS: &str = "*S-1-5-32-545";

/// `%ProgramFiles%\escouade-connector`.
pub fn program_dir() -> PathBuf {
    let base = std::env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into());
    PathBuf::from(base).join("escouade-connector")
}

/// The command line the service is started with.
pub fn launch_arguments(config: &Path, state: &Path) -> Vec<OsString> {
    vec![
        "--config".into(),
        config.as_os_str().to_owned(),
        "--state".into(),
        state.as_os_str().to_owned(),
        "service".into(),
    ]
}

/// The `icacls` arguments that leave `dir` to SYSTEM, the administrators and LocalService (`change`: it may write),
/// and the users reading it when `users_read`.
pub fn rights(dir: &Path, users_read: bool) -> Vec<OsString> {
    let mut args: Vec<OsString> = vec![
        dir.as_os_str().to_owned(),
        "/inheritance:r".into(),
        "/grant:r".into(),
        format!("{SYSTEM}:(OI)(CI)F").into(),
        "/grant:r".into(),
        format!("{ADMINISTRATORS}:(OI)(CI)F").into(),
        "/grant:r".into(),
        format!("{LOCAL_SERVICE}:(OI)(CI)M").into(),
    ];
    if users_read {
        args.push("/grant:r".into());
        args.push(format!("{USERS}:(OI)(CI)RX").into());
    }
    args.push("/Q".into());
    args
}

fn run(program: &str, args: &[OsString]) -> Result<(), String> {
    let out = Command::new(program)
        .args(args)
        .output()
        .map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!(
            "{program}: {}{}",
            String::from_utf8_lossy(&out.stdout).trim(),
            String::from_utf8_lossy(&out.stderr).trim()
        ))
    }
}

fn manager(access: ServiceManagerAccess) -> Result<ServiceManager, String> {
    ServiceManager::local_computer(None::<&str>, access).map_err(|e| {
        format!("the service manager: {e} (run this from a console opened as an administrator)")
    })
}

/// `escouade-connector install`: the program, the folders and their rights, the source of the journal and the service.
pub fn install(config: &Path, state: &Path, example: &str) -> Result<String, String> {
    let manager = manager(ServiceManagerAccess::CONNECT | ServiceManagerAccess::CREATE_SERVICE)?;
    let dir = program_dir();
    std::fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let exe = dir.join("escouade-connector.exe");
    let me = std::env::current_exe().map_err(|e| e.to_string())?;
    if !same_file(&me, &exe) {
        std::fs::copy(&me, &exe).map_err(|e| format!("{}: {e}", exe.display()))?;
    }
    run("icacls", &rights(&dir, true))?;
    std::fs::create_dir_all(state).map_err(|e| format!("{}: {e}", state.display()))?;
    run("icacls", &rights(state, false))?;
    if let Some(folder) = config.parent() {
        if folder != state {
            std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            run("icacls", &rights(folder, false))?;
        }
    }
    let wrote_config = !config.exists();
    if wrote_config {
        std::fs::write(config, example).map_err(|e| format!("{}: {e}", config.display()))?;
    }
    run(
        "reg",
        &[
            "add".into(),
            SOURCE_KEY.into(),
            "/v".into(),
            "EventMessageFile".into(),
            "/t".into(),
            "REG_EXPAND_SZ".into(),
            "/d".into(),
            MESSAGES.into(),
            "/f".into(),
        ],
    )?;
    run(
        "reg",
        &[
            "add".into(),
            SOURCE_KEY.into(),
            "/v".into(),
            "TypesSupported".into(),
            "/t".into(),
            "REG_DWORD".into(),
            "/d".into(),
            "7".into(),
            "/f".into(),
        ],
    )?;
    let info = ServiceInfo {
        name: NAME.into(),
        display_name: DISPLAY.into(),
        service_type: ServiceType::OWN_PROCESS,
        start_type: ServiceStartType::AutoStart,
        error_control: ServiceErrorControl::Normal,
        executable_path: exe.clone(),
        launch_arguments: launch_arguments(config, state),
        dependencies: vec![],
        account_name: Some(ACCOUNT.into()),
        account_password: None,
    };
    let access = ServiceAccess::CHANGE_CONFIG | ServiceAccess::QUERY_STATUS | ServiceAccess::START;
    let service = match manager.open_service(NAME, access) {
        Ok(s) => {
            s.change_config(&info)
                .map_err(|e| format!("the service {NAME}: {e}"))?;
            s
        }
        Err(_) => manager
            .create_service(&info, access)
            .map_err(|e| format!("the service {NAME}: {e}"))?,
    };
    service
        .set_description(DESCRIPTION)
        .map_err(|e| e.to_string())?;
    // Started again 5 s after a failure or a stop for an update, three times; the count forgotten after a day.
    let again = ServiceAction {
        action_type: ServiceActionType::Restart,
        delay: Duration::from_secs(5),
    };
    service
        .update_failure_actions(ServiceFailureActions {
            reset_period: ServiceFailureResetPeriod::After(Duration::from_secs(24 * 3600)),
            reboot_msg: None,
            command: None,
            actions: Some(vec![again.clone(), again.clone(), again]),
        })
        .map_err(|e| e.to_string())?;
    service
        .set_failure_actions_on_non_crash_failures(true)
        .map_err(|e| e.to_string())?;
    let mut said = vec![
        format!("installed: {}", exe.display()),
        format!("the service {NAME}, under {ACCOUNT}, started at boot; its journal in the event viewer (Windows logs › Application, source {NAME})"),
    ];
    if wrote_config {
        said.push(format!(
            "{}: an example, to write (the ceiling: allow = [...])",
            config.display()
        ));
    }
    said.push("then, from this console: escouade-connector pair <address> <code>".into());
    said.push(format!("and: sc start {NAME}"));
    Ok(said.join("\n"))
}

fn same_file(a: &Path, b: &Path) -> bool {
    match (std::fs::canonicalize(a), std::fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// `escouade-connector uninstall [--purge]`.
pub fn uninstall(config: &Path, state: &Path, purge: bool) -> Result<String, String> {
    let manager = manager(ServiceManagerAccess::CONNECT)?;
    let mut said = Vec::new();
    if let Ok(service) = manager.open_service(
        NAME,
        ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::DELETE,
    ) {
        if service
            .query_status()
            .is_ok_and(|s| s.current_state != ServiceState::Stopped)
        {
            let _ = service.stop();
            wait_for(&service, ServiceState::Stopped);
        }
        service.delete().map_err(|e| e.to_string())?;
        said.push(format!("the service {NAME} removed"));
    } else {
        said.push(format!("no service {NAME}"));
    }
    let _ = run("reg", &["delete".into(), SOURCE_KEY.into(), "/f".into()]);
    let dir = program_dir();
    let me = std::env::current_exe().ok();
    let running_inside = me.as_ref().is_some_and(|m| m.starts_with(&dir));
    if dir.exists() && !running_inside {
        let _ = std::fs::remove_dir_all(&dir);
        said.push(format!("{} removed", dir.display()));
    } else if running_inside {
        said.push(format!(
            "{} is the folder of this very program: remove it once it ends",
            dir.display()
        ));
    }
    if purge {
        if state.exists() {
            crate::keys::State::new(state.to_path_buf())
                .remove()
                .map_err(|e| e.to_string())?;
            let _ = std::fs::remove_dir_all(state);
        }
        let _ = std::fs::remove_file(config);
        if let Some(folder) = config.parent() {
            let _ = std::fs::remove_dir(folder);
        }
        said.push("the key, the pairing and connector.toml removed".into());
    } else {
        said.push(format!(
            "kept: {} and {} (--purge removes them)",
            config.display(),
            state.display()
        ));
    }
    Ok(said.join("\n"))
}

fn wait_for(service: &windows_service::service::Service, state: ServiceState) -> bool {
    for _ in 0..120 {
        if service
            .query_status()
            .is_ok_and(|s| s.current_state == state)
        {
            return true;
        }
        std::thread::sleep(Duration::from_millis(250));
    }
    false
}

/// The service started again after `update`, when it is installed and runs: `Some` says so.
pub fn restart() -> Result<Option<String>, String> {
    let Ok(manager) = ServiceManager::local_computer(None::<&str>, ServiceManagerAccess::CONNECT)
    else {
        return Ok(None);
    };
    let Ok(service) = manager.open_service(
        NAME,
        ServiceAccess::QUERY_STATUS | ServiceAccess::STOP | ServiceAccess::START,
    ) else {
        return Ok(None);
    };
    let running = service
        .query_status()
        .is_ok_and(|s| s.current_state == ServiceState::Running);
    if !running {
        return Ok(None);
    }
    service.stop().map_err(|e| format!("stop {NAME}: {e}"))?;
    if !wait_for(&service, ServiceState::Stopped) {
        return Err(format!("{NAME} did not stop in 30 s"));
    }
    service
        .start::<&str>(&[])
        .map_err(|e| format!("start {NAME}: {e}"))?;
    Ok(Some(format!("the service {NAME} started again")))
}

/// The journal into the event viewer: each line an event of the source `escouade-connector`, a warning for a refusal or
/// an error.
pub struct EventLog {
    handle: Handle,
    line: Vec<u8>,
}

struct Handle(windows_sys::Win32::Foundation::HANDLE);
// SAFETY: an event source's handle may be used from any thread (ReportEventW is thread-safe); the journal locks it.
unsafe impl Send for Handle {}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

impl EventLog {
    pub fn open() -> EventLog {
        let name = wide(NAME);
        // SAFETY: a NUL-terminated name; a null server is this machine.
        let handle = unsafe {
            windows_sys::Win32::System::EventLog::RegisterEventSourceW(
                std::ptr::null(),
                name.as_ptr(),
            )
        };
        EventLog {
            handle: Handle(handle),
            line: Vec::new(),
        }
    }

    fn report(&self, text: &str) {
        use windows_sys::Win32::System::EventLog::{
            ReportEventW, EVENTLOG_INFORMATION_TYPE, EVENTLOG_WARNING_TYPE,
        };
        if self.handle.0.is_null() {
            return;
        }
        let warning = [
            "\"event\":\"refused\"",
            "\"event\":\"config-error\"",
            "\"event\":\"state-error\"",
            "\"event\":\"update-error\"",
            "\"event\":\"version-refused\"",
            "\"event\":\"not-known\"",
            "\"event\":\"held-back\"",
        ]
        .iter()
        .any(|e| text.contains(e));
        let kind = if warning {
            EVENTLOG_WARNING_TYPE
        } else {
            EVENTLOG_INFORMATION_TYPE
        };
        let text = wide(text);
        let strings = [text.as_ptr()];
        // SAFETY: one NUL-terminated string, alive for the call; no user, no raw data.
        unsafe {
            ReportEventW(
                self.handle.0,
                kind,
                0,
                0,
                std::ptr::null_mut(),
                1,
                0,
                strings.as_ptr(),
                std::ptr::null(),
            );
        }
    }
}

impl std::io::Write for EventLog {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.line.extend_from_slice(buf);
        while let Some(end) = self.line.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.line.drain(..=end).collect();
            let text = String::from_utf8_lossy(&line);
            let text = text.trim_end();
            if !text.is_empty() {
                self.report(text);
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

impl Drop for EventLog {
    fn drop(&mut self) {
        if !self.handle.0.is_null() {
            // SAFETY: the handle RegisterEventSourceW gave.
            unsafe {
                windows_sys::Win32::System::EventLog::DeregisterEventSource(self.handle.0);
            }
        }
    }
}

/// What the service runs, given by `main` before the dispatcher takes the thread: it answers the exit code.
type Body = Box<dyn Fn(tokio::sync::watch::Receiver<bool>, Journal) -> u32 + Send + Sync>;
static BODY: OnceLock<Body> = OnceLock::new();

define_windows_service!(ffi_service_main, service_main);

/// `escouade-connector service`, as the service manager starts it: `body` runs until the service is stopped.
pub fn dispatch(body: Body) -> Result<(), String> {
    let _ = BODY.set(body);
    service_dispatcher::start(NAME, ffi_service_main).map_err(|e| {
        format!(
            "{e}: `service` is started by Windows (sc start {NAME}); `run` runs it in a console"
        )
    })
}

fn service_main(_arguments: Vec<OsString>) {
    let journal = Journal::to(Box::new(EventLog::open()));
    let (stop_tx, stop) = tokio::sync::watch::channel(false);
    let handler = move |control| match control {
        ServiceControl::Stop | ServiceControl::Shutdown => {
            let _ = stop_tx.send(true);
            ServiceControlHandlerResult::NoError
        }
        ServiceControl::Interrogate => ServiceControlHandlerResult::NoError,
        _ => ServiceControlHandlerResult::NotImplemented,
    };
    let Ok(status) = service_control_handler::register(NAME, handler) else {
        return;
    };
    let state = |current_state, controls_accepted, exit_code| ServiceStatus {
        service_type: ServiceType::OWN_PROCESS,
        current_state,
        controls_accepted,
        exit_code,
        checkpoint: 0,
        wait_hint: Duration::from_secs(10),
        process_id: None,
    };
    let _ = status.set_service_status(state(
        ServiceState::Running,
        ServiceControlAccept::STOP | ServiceControlAccept::SHUTDOWN,
        ServiceExitCode::Win32(0),
    ));
    let code = match BODY.get() {
        Some(body) => body(stop, journal),
        None => 1,
    };
    let exit = if code == 0 {
        ServiceExitCode::Win32(0)
    } else {
        ServiceExitCode::ServiceSpecific(code)
    };
    let _ = status.set_service_status(state(
        ServiceState::Stopped,
        ServiceControlAccept::empty(),
        exit,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_service_is_started_with_its_files_and_run_as_local_service() {
        let args = launch_arguments(
            Path::new("C:\\ProgramData\\escouade-connector\\connector.toml"),
            Path::new("C:\\ProgramData\\escouade-connector"),
        );
        assert_eq!(args.last().unwrap(), "service");
        assert_eq!(args[0], "--config");
        assert_eq!(args[2], "--state");
        assert_eq!(ACCOUNT, "NT AUTHORITY\\LocalService");
    }

    #[test]
    fn the_rights_are_given_by_sid() {
        let r: Vec<String> = rights(Path::new("C:\\x"), false)
            .into_iter()
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        assert!(r.contains(&"/inheritance:r".to_string()));
        assert!(r.contains(&"*S-1-5-19:(OI)(CI)M".to_string()));
        assert!(
            !r.iter().any(|a| a.contains("S-1-5-32-545")),
            "no users on the state"
        );
        let r = rights(Path::new("C:\\x"), true);
        assert!(r
            .iter()
            .any(|a| a.to_string_lossy().contains("S-1-5-32-545")));
    }

    #[test]
    fn a_line_goes_whole_to_the_event_viewer() {
        let mut log = EventLog {
            handle: Handle(std::ptr::null_mut()),
            line: Vec::new(),
        };
        use std::io::Write;
        log.write_all(b"{\"event\":\"started\"").unwrap();
        assert_eq!(log.line.len(), 18);
        log.write_all(b"}\n{\"a\":1}\n").unwrap();
        assert!(log.line.is_empty());
    }
}
