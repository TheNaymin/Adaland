//! Settings file and the "start with Windows" entry.

use std::io::Write;
use std::path::{Path, PathBuf};

use adaland_core::config::{Config, DEFAULT_TEXT, Warning, parse};
use adaland_core::config_edit::{self, Setting};
use windows::Win32::Foundation::HANDLE;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Registry::*;
use windows::core::{HSTRING, PCWSTR, w};

/// Not in AppData: a file in the profile is easy to find and to back up. The portable
/// version keeps everything in `data` next to the program.
pub fn path() -> PathBuf {
    folder().join("config.toml")
}

/// A file with this name next to `adaland.exe` makes the copy portable.
pub const PORTABLE_MARK: &str = "portable";

fn folder() -> PathBuf {
    let program = std::env::current_exe().ok().and_then(|exe| Some(exe.parent()?.to_path_buf()));
    if let Some(dir) = program.filter(|dir| dir.join(PORTABLE_MARK).is_file()) {
        return dir.join("data");
    }
    let home = std::env::var_os("USERPROFILE").unwrap_or_default();
    Path::new(&home).join(".config").join("adaland")
}

/// The file as it is on the disk. `None`: not readable now, for example while an
/// editor saves it.
pub fn read() -> Option<Vec<u8>> {
    std::fs::read(path()).ok()
}

/// For the start of the app: writes the commented default file if there is none.
/// Later a missing file is a file that an editor replaces right now.
pub fn read_or_create() -> Option<Vec<u8>> {
    let path = path();
    if !path.exists() {
        let _ = std::fs::create_dir_all(path.parent()?);
        let _ = std::fs::write(&path, DEFAULT_TEXT);
        return Some(DEFAULT_TEXT.into());
    }
    read()
}

/// Lossy: one wrong byte must not discard the whole file.
pub fn parse_file(file: &[u8]) -> (Config, Vec<Warning>) {
    parse(&String::from_utf8_lossy(file))
}

/// Changes one value. Reads the file again first: an editor can have changed it.
/// `false`: the file is not readable or has an error that hides its structure.
pub fn change(key: &str, value: &Setting) -> bool {
    let Some(file) = read_or_create() else { return false };
    let Ok(new) = config_edit::set(&file, key, value) else { return false };
    // The file can be a link into a folder of dotfiles. The link must stay.
    let path = path();
    replace_file(&path.canonicalize().unwrap_or(path), &new).is_ok()
}

/// The old file stays whole when the PC stops in the middle.
pub fn replace_file(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let temporary = path.with_extension("tmp");
    let mut file = std::fs::File::create(&temporary)?;
    file.write_all(data)?;
    file.sync_all()?;
    drop(file);
    std::fs::rename(temporary, path)
}

/// Signals when a file in the settings folder changes. Lives as long as the app.
pub struct Watch(HANDLE);

impl Watch {
    pub fn new() -> Option<Self> {
        let dir = HSTRING::from(path().parent()?);
        let filter = FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_FILE_NAME;
        unsafe { FindFirstChangeNotificationW(&dir, false, filter) }.ok().map(Self)
    }

    pub fn handle(&self) -> HANDLE {
        self.0
    }

    /// Must be called after each signal to get the next one.
    pub fn rearm(&self) -> bool {
        unsafe { FindNextChangeNotification(self.0) }.is_ok()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { FindCloseChangeNotification(self.0) };
    }
}

pub fn set_autostart(on: bool) {
    const RUN: PCWSTR = w!(r"Software\Microsoft\Windows\CurrentVersion\Run");
    const NAME: PCWSTR = w!("Adaland");
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, NAME);
            return;
        }
        let Ok(exe) = std::env::current_exe() else { return };
        let command = HSTRING::from(format!("\"{}\"", exe.display()));
        let bytes = (command.len() + 1) * 2;
        let _ = RegSetKeyValueW(HKEY_CURRENT_USER, RUN, NAME, REG_SZ.0, Some(command.as_ptr() as *const _), bytes as u32);
    }
}
