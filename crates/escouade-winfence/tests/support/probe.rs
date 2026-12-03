//! The probes the tests run under the fence (CARGO_BIN_EXE_winfence-probe), never shipped. Each says what passed on
//! its standard output and exits with 0 when the access was given, 3 when it was refused.
//!
//! - `token`: the token's integrity, whether it is restricted, its restricting SIDs and its default DACL;
//! - `open <pid>`: opens the process to write into it and start a thread there (an injection);
//! - `read <file>`, `write <file>`;
//! - `connect <port>`: joins a listener on 127.0.0.1; `listen <file>`: listens on 127.0.0.1, its port written in the
//!   file, for one connection;
//! - `wait <seconds> <file>`: waits, its pid written in the file.

#[cfg(not(windows))]
fn main() {
    std::process::exit(2);
}

#[cfg(windows)]
fn main() {
    std::process::exit(win::main());
}

#[cfg(windows)]
mod win {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::time::Duration;

    use escouade_winfence::sid::own_token;
    use escouade_winfence::token::{default_dacl_of, restricting_sids};
    use windows_sys::Win32::Foundation::{CloseHandle, GetLastError};
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_CREATE_THREAD, PROCESS_VM_OPERATION, PROCESS_VM_WRITE,
    };

    fn given(what: String) -> i32 {
        println!("permis : {what}");
        0
    }

    fn refused(what: String) -> i32 {
        println!("refusé : {what}");
        3
    }

    pub fn main() -> i32 {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let a = |i: usize| args.get(i).cloned().unwrap_or_default();
        match a(0).as_str() {
            "token" => {
                let t = own_token().expect("jeton");
                println!("integrite={:#x}", t.integrity().expect("intégrité"));
                println!("restreint={}", t.is_restricted());
                println!(
                    "restrictifs={}",
                    restricting_sids(&t).unwrap_or_default().join(",")
                );
                println!("dacl={}", default_dacl_of(&t).unwrap_or_default());
                0
            }
            "open" => {
                let pid: u32 = a(1).parse().expect("pid");
                // SAFETY: only asks a handle, closed at once.
                unsafe {
                    let h = OpenProcess(
                        PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_CREATE_THREAD,
                        0,
                        pid,
                    );
                    if h.is_null() {
                        return refused(format!("OpenProcess({pid}) : erreur {}", GetLastError()));
                    }
                    CloseHandle(h);
                }
                given(format!("OpenProcess({pid})"))
            }
            "read" => match std::fs::read_to_string(a(1)) {
                Ok(t) => given(format!("lu « {} »", t.trim())),
                Err(e) => refused(format!("lecture : {e}")),
            },
            "write" => match std::fs::write(a(1), "WB2") {
                Ok(()) => given("écrit".into()),
                Err(e) => refused(format!("écriture : {e}")),
            },
            "connect" => {
                let port: u16 = a(1).parse().expect("port");
                match TcpStream::connect_timeout(
                    &([127, 0, 0, 1], port).into(),
                    Duration::from_secs(10),
                ) {
                    Ok(mut s) => {
                        s.write_all(b"WB2").expect("envoi");
                        let mut back = [0u8; 2];
                        s.read_exact(&mut back).expect("réponse");
                        given(format!("connecté, « {} »", String::from_utf8_lossy(&back)))
                    }
                    Err(e) => refused(format!("connexion : {e}")),
                }
            }
            "listen" => {
                let l = match TcpListener::bind("127.0.0.1:0") {
                    Ok(l) => l,
                    Err(e) => return refused(format!("écoute : {e}")),
                };
                let port = l.local_addr().expect("adresse").port();
                std::fs::write(a(1), port.to_string()).expect("fichier du port");
                let (mut s, _) = l.accept().expect("connexion");
                let mut got = [0u8; 3];
                s.read_exact(&mut got).expect("lecture");
                s.write_all(b"ok").expect("réponse");
                given(format!("reçu « {} »", String::from_utf8_lossy(&got)))
            }
            "wait" => {
                let secs: u64 = a(1).parse().expect("secondes");
                std::fs::write(a(2), std::process::id().to_string()).expect("fichier du pid");
                std::thread::sleep(Duration::from_secs(secs));
                0
            }
            other => {
                eprintln!("sonde inconnue « {other} »");
                2
            }
        }
    }
}
