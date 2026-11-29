//! Les sondes que le binaire lance **sous le jeton** (`fence-run-trial sonde …`) : elles disent ce qui passe, sans
//! rien lire d'autre que ce qu'elles essaient.

use std::io;

use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, GlobalFree, HANDLE};
use windows_sys::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard, SetClipboardData,
};
use windows_sys::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows_sys::Win32::System::Ole::CF_UNICODETEXT;
use windows_sys::Win32::System::Threading::{
    OpenProcess, PROCESS_CREATE_THREAD, PROCESS_VM_OPERATION, PROCESS_VM_WRITE,
};

use crate::wide::from_wide_ptr;

/// Ce que demande l'échappée : écrire dans la mémoire d'un processus et y lancer un fil.
pub const INJECT: u32 = PROCESS_VM_WRITE | PROCESS_VM_OPERATION | PROCESS_CREATE_THREAD;

/// Ouvre le processus `pid` pour s'y injecter : `Ok(())` s'il s'ouvre, l'erreur de Windows sinon (5 : refusé).
pub fn open_for_injection(pid: u32) -> Result<(), u32> {
    // SAFETY: OpenProcess ne fait que demander une poignée, fermée aussitôt.
    unsafe {
        let h: HANDLE = OpenProcess(INJECT, 0, pid);
        if h.is_null() {
            return Err(GetLastError());
        }
        CloseHandle(h);
    }
    Ok(())
}

fn open_clipboard() -> io::Result<()> {
    // Un autre programme peut le tenir un instant : quelques essais.
    for _ in 0..20 {
        // SAFETY: sans fenêtre ; fermé par l'appelant.
        if unsafe { OpenClipboard(std::ptr::null_mut()) } != 0 {
            return Ok(());
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    Err(crate::wide::last_error("OpenClipboard"))
}

/// Le texte du presse-papiers (`None` s'il n'en a pas).
pub fn clipboard_text() -> io::Result<Option<String>> {
    open_clipboard()?;
    // SAFETY: le presse-papiers est ouvert ; la mémoire qu'il rend est à lui, verrouillée le temps de la lire.
    let text = unsafe {
        let h = GetClipboardData(CF_UNICODETEXT as u32);
        let t = if h.is_null() {
            None
        } else {
            let p = GlobalLock(h) as *const u16;
            let t = from_wide_ptr(p);
            GlobalUnlock(h);
            Some(t)
        };
        CloseClipboard();
        t
    };
    Ok(text)
}

/// Écrit `text` dans le presse-papiers.
pub fn set_clipboard_text(text: &str) -> io::Result<()> {
    let w: Vec<u16> = text.encode_utf16().chain(std::iter::once(0)).collect();
    open_clipboard()?;
    // SAFETY: le presse-papiers est ouvert ; la mémoire passe à lui si SetClipboardData réussit, sinon elle est libérée.
    unsafe {
        EmptyClipboard();
        let mem = GlobalAlloc(GMEM_MOVEABLE, w.len() * 2);
        if mem.is_null() {
            CloseClipboard();
            return Err(crate::wide::last_error("GlobalAlloc"));
        }
        let p = GlobalLock(mem) as *mut u16;
        std::ptr::copy_nonoverlapping(w.as_ptr(), p, w.len());
        GlobalUnlock(mem);
        if SetClipboardData(CF_UNICODETEXT as u32, mem as HANDLE).is_null() {
            let e = crate::wide::last_error("SetClipboardData");
            GlobalFree(mem);
            CloseClipboard();
            return Err(e);
        }
        CloseClipboard();
    }
    Ok(())
}
