//! `adaland --notify "text"`: hands one line to the Adaland that runs. Windows
//! carries it from process to process; nothing is written to the disk. Every program
//! of the same user session can send one, so it is only shown, never opened or run.

use std::sync::atomic::{AtomicBool, Ordering};

use adaland_core::notice::clean;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::DataExchange::COPYDATASTRUCT;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

use crate::messages::{Msg, push};

/// Marks our format, version 1: UTF-16 without a final zero.
const FORMAT: usize = 0x4144_0001;
/// A line is much shorter. Longer data is not read at all.
const MAX_BYTES: usize = 4096;
const TIMEOUT_MS: u32 = 2000;

/// Answers of the island. Zero is what a window says that does not know the message.
const SHOWN: isize = 1;
const TURNED_OFF: isize = 2;
const BAD: isize = 3;

/// The setting. The window procedure must answer at once, without the app.
static ACCEPTS: AtomicBool = AtomicBool::new(false);

pub fn accept(on: bool) {
    ACCEPTS.store(on, Ordering::Relaxed);
}

/// For `WM_COPYDATA`. The data belongs to the sender and is gone after the answer.
pub fn received(lp: LPARAM) -> LRESULT {
    let Some(data) = (unsafe { (lp.0 as *const COPYDATASTRUCT).as_ref() }) else { return LRESULT(BAD) };
    if data.dwData != FORMAT {
        return LRESULT(0);
    }
    if !ACCEPTS.load(Ordering::Relaxed) {
        return LRESULT(TURNED_OFF);
    }
    let bytes = data.cbData as usize;
    if data.lpData.is_null() || bytes > MAX_BYTES || !bytes.is_multiple_of(2) {
        return LRESULT(BAD);
    }
    // Copied as bytes: the sender decides the alignment.
    let bytes = unsafe { std::slice::from_raw_parts(data.lpData as *const u8, bytes) };
    let wide: Vec<u16> = bytes.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
    let Some(text) = clean(&String::from_utf16_lossy(&wide)) else { return LRESULT(BAD) };
    push(Msg::Notify(text));
    LRESULT(SHOWN)
}

/// Returns the exit code of the process:
/// 0 taken, 1 no text, 2 Adaland does not run, 3 turned off in the settings, 4 no answer.
pub fn send(text: &str) -> i32 {
    let Some(text) = clean(text) else { return 1 };
    let mut wide: Vec<u16> = text.encode_utf16().collect();
    let data = COPYDATASTRUCT { dwData: FORMAT, cbData: (wide.len() * 2) as u32, lpData: wide.as_mut_ptr() as *mut _ };
    let mut answer = 0usize;
    unsafe {
        let Ok(island) = FindWindowW(w!("Adaland"), None) else { return 2 };
        let lp = LPARAM(&data as *const _ as isize);
        let flags = SMTO_ABORTIFHUNG | SMTO_BLOCK;
        SendMessageTimeoutW(island, WM_COPYDATA, WPARAM(HWND::default().0 as usize), lp, flags, TIMEOUT_MS, Some(&mut answer));
    }
    match answer as isize {
        SHOWN => 0,
        BAD => 1,
        TURNED_OFF => 3,
        _ => 4,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::messages::pop;

    fn answer(format: usize, bytes: &[u8]) -> isize {
        let data = COPYDATASTRUCT { dwData: format, cbData: bytes.len() as u32, lpData: bytes.as_ptr() as *mut _ };
        received(LPARAM(&data as *const _ as isize)).0
    }

    #[test]
    fn takes_only_what_it_knows() {
        let text: Vec<u8> = "Build\ndone".encode_utf16().flat_map(u16::to_le_bytes).collect();
        accept(false);
        assert_eq!(answer(FORMAT, &text), TURNED_OFF);
        accept(true);
        assert_eq!(answer(7, &text), 0);
        assert_eq!(answer(FORMAT, &text[1..]), BAD, "odd length");
        assert_eq!(answer(FORMAT, &[]), BAD);
        assert_eq!(answer(FORMAT, &[b'a'; MAX_BYTES + 2]), BAD);
        assert_eq!(received(LPARAM(0)).0, BAD);
        assert_eq!(answer(FORMAT, &text), SHOWN);
        let shown = std::iter::from_fn(pop).find_map(|m| if let Msg::Notify(t) = m { Some(t) } else { None });
        assert_eq!(shown.as_deref(), Some("Build done"));
        accept(false);
    }
}
