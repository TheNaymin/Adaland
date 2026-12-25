//! A small local record of crashes. It has the time, the version and the place in the
//! source code. It never has the panic message: that one can contain a part of a
//! copied text or a path.

use std::io::Write;
use std::path::Path;

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::System::SystemInformation::GetSystemTime;

use crate::settings;

/// A bigger file starts again from zero.
const MAX_BYTES: u64 = 16 * 1024;

/// The release build aborts after the hook.
pub fn install() {
    #[cfg(debug_assertions)]
    let default = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let (file, line) = info.location().map_or(("", 0), |l| (l.file(), l.line()));
        let _ = append(&settings::path().with_file_name("crash.log"), &entry(&unsafe { GetSystemTime() }, file, line));
        #[cfg(debug_assertions)]
        default(info);
    }));
}

/// Only the name of the source file: its path can contain a user name.
fn entry(t: &SYSTEMTIME, file: &str, line: u32) -> String {
    let name = file.rsplit(['/', '\\']).next().unwrap_or_default();
    format!(
        "{:04}-{:02}-{:02} {:02}:{:02}:{:02} UTC  {}  {name}:{line}\r\n",
        t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond, env!("CARGO_PKG_VERSION"),
    )
}

fn append(path: &Path, entry: &str) -> std::io::Result<()> {
    let full = std::fs::metadata(path).is_ok_and(|m| m.len() >= MAX_BYTES);
    let mut options = std::fs::OpenOptions::new();
    if full { options.write(true).truncate(true) } else { options.append(true).create(true) };
    options.open(path)?.write_all(entry.as_bytes())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_has_no_path() {
        let time = SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 5, wHour: 9, wMinute: 4, wSecond: 3, ..Default::default() };
        for file in [r"C:\Users\somebody\src\app.rs", "/home/somebody/src/app.rs", "app.rs"] {
            let expected = format!("2026-12-05 09:04:03 UTC  {}  app.rs:42\r\n", env!("CARGO_PKG_VERSION"));
            assert_eq!(entry(&time, file, 42), expected);
        }
    }

    #[test]
    fn the_file_stays_small() {
        let path = std::env::temp_dir().join(format!("adaland-crash-{}.log", std::process::id()));
        let line = "x".repeat(1000);
        for _ in 0..40 {
            append(&path, &line).unwrap();
            assert!(std::fs::metadata(&path).unwrap().len() < MAX_BYTES + 1000);
        }
        std::fs::remove_file(path).unwrap();
    }
}
