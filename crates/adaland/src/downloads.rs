//! Watches the Downloads folder for finished downloads. Lives only while that
//! setting is on: one thread that sleeps until Windows reports a change of a name.
//! It never opens a file.

use std::os::windows::ffi::OsStringExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::Sender;
use std::thread::JoinHandle;

use adaland_core::downloads::{Change, Downloads};
use windows::Win32::Foundation::*;
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::Com::CoTaskMemFree;
use windows::Win32::System::IO::*;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::{FOLDERID_Downloads, KF_FLAG_DEFAULT, SHGetKnownFolderPath};
use windows::core::{Error, HSTRING, Result};

use crate::messages::{Msg, post};

/// Owned handle that another thread may use.
struct Handle(HANDLE);

unsafe impl Send for Handle {}
unsafe impl Sync for Handle {}

impl Drop for Handle {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

pub struct Watch {
    stop: std::sync::Arc<Handle>,
    thread: Option<JoinHandle<()>>,
}

impl Watch {
    /// Answers with `Msg::Downloaded`.
    pub fn new() -> Result<Self> {
        Self::of(&folder()?, |path| post(Msg::Downloaded(path)))
    }

    fn of(folder: &Path, found: impl Fn(String) + Send + 'static) -> Result<Self> {
        let folder = folder.to_path_buf();
        unsafe {
            let share = FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE;
            let flags = FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED;
            let name = HSTRING::from(folder.as_path());
            let dir = Handle(CreateFileW(&name, FILE_LIST_DIRECTORY.0, share, None, OPEN_EXISTING, flags, None)?);
            let ready = Handle(CreateEventW(None, true, false, None)?);
            let stop = std::sync::Arc::new(Handle(CreateEventW(None, true, false, None)?));
            let stopped = stop.clone();
            let (started, starts) = std::sync::mpsc::channel();
            let thread = std::thread::spawn(move || watch(&folder, dir, ready, &stopped, started, found));
            let this = Self { stop, thread: Some(thread) };
            // Windows reports only what happens after the first request.
            starts.recv().map_err(|_| Error::from(ERROR_NOT_SUPPORTED))?;
            Ok(this)
        }
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        let _ = unsafe { SetEvent(self.stop.0) };
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn folder() -> Result<PathBuf> {
    unsafe {
        let path = SHGetKnownFolderPath(&FOLDERID_Downloads, KF_FLAG_DEFAULT, None)?;
        let out = std::ffi::OsString::from_wide(path.as_wide());
        CoTaskMemFree(Some(path.0 as *const _));
        Ok(out.into())
    }
}

fn watch(folder: &Path, dir: Handle, ready: Handle, stop: &Handle, started: Sender<()>, found: impl Fn(String)) {
    // Aligned for the records, room for some long names.
    let mut buffer = vec![0u32; 4096];
    let mut downloads = Downloads::default();
    loop {
        let mut state = OVERLAPPED { hEvent: ready.0, ..Default::default() };
        let mut len = 0;
        unsafe {
            let (out, room) = (buffer.as_mut_ptr() as *mut _, (buffer.len() * 4) as u32);
            // Names of files in this folder only: writing a big file wakes nobody.
            let asked = ReadDirectoryChangesW(dir.0, out, room, false, FILE_NOTIFY_CHANGE_FILE_NAME, None, Some(&mut state), None);
            if asked.is_err() {
                return;
            }
            // Nobody listens after the first time.
            let _ = started.send(());
            let woke = WaitForMultipleObjects(&[stop.0, ready.0], false, INFINITE);
            let stopped = woke != WAIT_EVENT(WAIT_OBJECT_0.0 + 1);
            if stopped {
                let _ = CancelIoEx(dir.0, Some(&state));
            }
            // Windows writes to the buffer until this returns.
            let done = GetOverlappedResult(dir.0, &state, &mut len, true);
            if stopped || done.is_err() {
                return;
            }
        }
        if len == 0 {
            // Too many changes at once.
            downloads.forget();
        }
        for (change, name) in records(&buffer, len as usize) {
            if downloads.on(change, &name) {
                found(folder.join(name).to_string_lossy().into_owned());
            }
        }
    }
}

/// Reads the list of `FILE_NOTIFY_INFORMATION`: next, action, length, name.
fn records(buffer: &[u32], len: usize) -> Vec<(Change, String)> {
    let bytes: Vec<u8> = buffer.iter().flat_map(|w| w.to_le_bytes()).take(len).collect();
    let number = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    let (mut all, mut at) = (Vec::new(), 0);
    while let (Some(next), Some(action), Some(size)) = (number(at), number(at + 4), number(at + 8)) {
        let Some(name) = bytes.get(at + 12..at + 12 + size as usize) else { break };
        let wide: Vec<u16> = name.as_chunks().0.iter().map(|&b| u16::from_le_bytes(b)).collect();
        let change = match FILE_ACTION(action) {
            FILE_ACTION_RENAMED_OLD_NAME => Change::RenamedFrom,
            FILE_ACTION_RENAMED_NEW_NAME => Change::RenamedTo,
            _ => Change::Other,
        };
        all.push((change, String::from_utf16_lossy(&wide)));
        if next == 0 {
            break;
        }
        at += next as usize;
    }
    all
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::time::Duration;

    use super::*;

    #[test]
    fn finds_a_real_rename_and_stops() {
        let dir = std::env::temp_dir().join(format!("adaland-downloads-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (send, receive) = channel();
        let watch = Watch::of(&dir, move |path| send.send(path).unwrap()).unwrap();
        std::fs::write(dir.join("note.txt"), "x").unwrap();
        std::fs::rename(dir.join("note.txt"), dir.join("renamed.txt")).unwrap();
        for name in ["Rapor çok ğüşı.pdf", "b.zip"] {
            let temporary = dir.join(format!("{name}.crdownload"));
            std::fs::write(&temporary, "x").unwrap();
            std::fs::rename(temporary, dir.join(name)).unwrap();
            let path = receive.recv_timeout(Duration::from_secs(5)).unwrap();
            assert_eq!(Path::new(&path), dir.join(name));
        }
        drop(watch);
        assert!(receive.try_recv().is_err(), "only the two downloads, and the thread is gone");
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn broken_records_end_the_list() {
        assert!(records(&[0; 8], 0).is_empty());
        assert!(records(&[0, 1, 5000, 0], 16).is_empty(), "the name is longer than the buffer");
        assert_eq!(records(&[0, 5, 2, 0x41], 14), [(Change::RenamedTo, "A".to_string())]);
    }
}
