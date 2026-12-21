//! Clipboard history: reads every copy on a short-lived thread, and puts a record
//! back for the app that the user works in.

use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use adaland_core::clip::{MAX_BYTES, Summary, describe, is_excluded};
use adaland_core::store::{Kind, Record, hash};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows::Win32::System::Com::*;
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::{CF_BITMAP, CF_HDROP, CF_UNICODETEXT};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::DROPFILES;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, PWSTR, Result, w};

use crate::clock::unix_ms;
use crate::images;
use crate::messages::{Msg, post};
use crate::store::{Files, Part};

/// Asks Windows for `WM_CLIPBOARDUPDATE`. Lives while the history is on.
pub struct Listener(HWND);

impl Listener {
    pub fn new(hwnd: HWND) -> Result<Self> {
        unsafe { AddClipboardFormatListener(hwnd)? };
        Ok(Self(hwnd))
    }
}

impl Drop for Listener {
    fn drop(&mut self) {
        let _ = unsafe { RemoveClipboardFormatListener(self.0) };
    }
}

struct Open;

impl Open {
    /// Another program can have the clipboard open for a moment.
    fn new(owner: Option<HWND>, tries: u32) -> Result<Self> {
        let mut last = Ok(());
        for i in 0..tries {
            if i > 0 {
                std::thread::sleep(Duration::from_millis(15));
            }
            last = unsafe { OpenClipboard(owner) };
            if last.is_ok() {
                return Ok(Self);
            }
        }
        last.map(|()| Self)
    }
}

impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

fn format(name: PCWSTR) -> u32 {
    unsafe { RegisterClipboardFormatW(name) }
}

fn has(format: u32) -> bool {
    unsafe { IsClipboardFormatAvailable(format) }.is_ok()
}

/// The bytes of one format. The clipboard must be open.
fn bytes(format: u32, max: usize) -> Option<Vec<u8>> {
    unsafe {
        let memory = HGLOBAL(GetClipboardData(format).ok()?.0);
        let size = GlobalSize(memory);
        if size == 0 || size > max {
            return None;
        }
        let data = GlobalLock(memory) as *const u8;
        let out = (!data.is_null()).then(|| std::slice::from_raw_parts(data, size).to_vec());
        let _ = GlobalUnlock(memory);
        out
    }
}

/// Password managers and others mark what must not be stored. Looked at before the
/// content.
fn is_private() -> bool {
    has(format(w!("ExcludeClipboardContentFromMonitorProcessing")))
        || has(format(w!("Clipboard Viewer Ignore")))
        || bytes(format(w!("CanIncludeInClipboardHistory")), 64).is_some_and(|b| b.iter().take(4).all(|&b| b == 0))
}

enum Content {
    Text(String),
    Png(Vec<u8>),
}

fn read() -> Option<Content> {
    // Files stay in their folder; the shelf is the place for them.
    if is_private() || has(CF_HDROP.0 as u32) {
        return None;
    }
    if has(CF_UNICODETEXT.0 as u32) {
        let data = bytes(CF_UNICODETEXT.0 as u32, MAX_BYTES)?;
        let wide = data.as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes(*b)).take_while(|&c| c != 0);
        let text: String = char::decode_utf16(wide).map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER)).collect();
        if !text.trim().is_empty() {
            return Some(Content::Text(text));
        }
    }
    // PNG keeps transparency, and it is small.
    let png = format(w!("PNG"));
    if has(png)
        && let Some(data) = bytes(png, MAX_BYTES)
    {
        return Some(Content::Png(data));
    }
    if has(CF_BITMAP.0 as u32) {
        let bitmap = HBITMAP(unsafe { GetClipboardData(CF_BITMAP.0 as u32) }.ok()?.0);
        return images::png_of_bitmap(bitmap).ok().map(Content::Png);
    }
    None
}

/// Text and links have the same file form: UTF-8.
pub fn store_text(files: &Files, id: u32, text: &str) -> Option<Record> {
    let summary = describe(text)?;
    files.write(id, Part::Content, text.as_bytes()).ok()?;
    Some(record(id, summary, text.as_bytes()))
}

pub fn store_png(files: &Files, id: u32, png: &[u8]) -> Option<Record> {
    // Also the test that the picture can be read.
    let preview = images::preview(png).ok()?;
    files.write_picture(id, &preview).ok()?;
    files.write(id, Part::Content, png).ok()?;
    let summary = Summary { kind: Kind::Picture, title: String::new(), detail: String::new() };
    Some(record(id, summary, png))
}

pub fn record(id: u32, s: Summary, content: &[u8]) -> Record {
    Record { id, kind: s.kind, created: unix_ms(), pinned: false, title: s.title, detail: s.detail, hash: hash(content) }
}

fn program_of(hwnd: HWND) -> Option<String> {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid).ok()?;
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        let found = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        found.ok()?;
        Some(String::from_utf16_lossy(&buf[..len as usize]))
    }
}

/// Reads the new clipboard content. Answers with `Msg::Stored` when there is
/// something to keep.
pub fn capture(hwnd: HWND, exclude: &[String], files: Arc<Files>, id: u32) {
    let owner = unsafe { GetClipboardOwner() }.unwrap_or_default();
    if owner == hwnd {
        return;
    }
    // Store apps have no owner window, so the active window counts too.
    let sources = [owner, unsafe { GetForegroundWindow() }];
    if !exclude.is_empty() && sources.iter().filter_map(|&w| program_of(w)).any(|p| is_excluded(&p, exclude)) {
        return;
    }
    std::thread::spawn(move || {
        // One after the other: a big picture needs a lot of memory for a moment.
        static ONE: Mutex<()> = Mutex::new(());
        static DONE: AtomicU32 = AtomicU32::new(0);
        let _one = ONE.lock();
        let number = unsafe { GetClipboardSequenceNumber() };
        if DONE.swap(number, Ordering::Relaxed) == number || unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_err() {
            return;
        }
        if let Some(content) = read_once() {
            let record = match content {
                Content::Text(text) => store_text(&files, id, &text),
                Content::Png(png) => store_png(&files, id, &png),
            };
            if let Some(record) = record {
                post(Msg::Stored(files, record));
            }
        }
        unsafe { CoUninitialize() };
    });
}

fn read_once() -> Option<Content> {
    let open = Open::new(None, 20).ok()?;
    let content = read();
    drop(open);
    // Windows keeps every block that this process read until it opens the clipboard
    // again. After a 4K picture that is 32 MB.
    drop(Open::new(None, 20));
    content
}

/// A record on its way to another app.
pub enum Give {
    Text(String),
    Png(Vec<u8>),
    Paths(Vec<String>),
}

impl Give {
    pub fn load(files: &Files, record: &Record) -> Result<Self> {
        let data = files.read(record.id, Part::Content)?;
        let text = |data| String::from_utf8(data).map_err(|_| windows::core::Error::from(ERROR_INVALID_DATA));
        Ok(match record.kind {
            Kind::Text | Kind::Link => Self::Text(text(data)?),
            Kind::Picture => Self::Png(data),
            Kind::Files => Self::Paths(text(data)?.lines().map(str::to_string).collect()),
        })
    }
}

pub fn wide_bytes(text: &str) -> Vec<u8> {
    text.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect()
}

/// `CF_HDROP`: a header, then the paths, each with a zero, then one more zero.
pub fn drop_files(paths: &[String]) -> Vec<u8> {
    let head = size_of::<DROPFILES>();
    let header = DROPFILES { pFiles: head as u32, fWide: true.into(), ..Default::default() };
    let mut out = unsafe { std::slice::from_raw_parts(&header as *const _ as *const u8, head) }.to_vec();
    paths.iter().for_each(|p| out.extend(wide_bytes(p)));
    out.extend([0, 0]);
    out
}

pub fn global(data: &[u8]) -> Result<HGLOBAL> {
    unsafe {
        let memory = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
        std::ptr::copy_nonoverlapping(data.as_ptr(), GlobalLock(memory) as *mut u8, data.len());
        let _ = GlobalUnlock(memory);
        Ok(memory)
    }
}

/// Puts a record on the clipboard and answers with `Msg::Copied`. Not on the UI
/// thread: a big picture takes time, and Windows waits for the old owner of the
/// clipboard, which can hang.
pub fn copy(hwnd: HWND, files: Arc<Files>, record: Record) {
    let window = hwnd.0 as isize;
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        let result = match Give::load(&files, &record) {
            Ok(give) if put(HWND(window as *mut _), &give).is_ok() => Copied::Done,
            Ok(_) => Copied::Failed,
            Err(_) => Copied::Damaged,
        };
        CoUninitialize();
        post(Msg::Copied(files, record.id, result));
    });
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Copied {
    Done,
    /// Another app holds the clipboard.
    Failed,
    /// The file of the record cannot be read.
    Damaged,
}

/// `hwnd` becomes the owner, so `capture` knows that this copy is ours.
fn put(hwnd: HWND, give: &Give) -> Result<()> {
    let bitmap = match give {
        Give::Png(png) => Some(images::bitmap_of_png(png)?),
        _ => None,
    };
    let _open = Open::new(Some(hwnd), 10)?;
    unsafe {
        EmptyClipboard()?;
        // After a good call the memory belongs to Windows.
        let set = |format: u32, data: &[u8]| -> Result<()> {
            let memory = global(data)?;
            SetClipboardData(format, Some(HANDLE(memory.0))).map(|_| ()).inspect_err(|_| {
                let _ = GlobalFree(Some(memory));
            })
        };
        match give {
            Give::Text(text) => set(CF_UNICODETEXT.0 as u32, &wide_bytes(text)),
            Give::Paths(paths) => set(CF_HDROP.0 as u32, &drop_files(paths)),
            Give::Png(png) => {
                set(format(w!("PNG")), png)?;
                let bitmap = bitmap.unwrap_or_default();
                SetClipboardData(CF_BITMAP.0 as u32, Some(HANDLE(bitmap.0))).map(|_| ()).inspect_err(|_| {
                    let _ = DeleteObject(bitmap.into());
                })
            }
        }
    }
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetAsyncKeyState(key.0 as i32) < 0 }
}

/// Types Ctrl+V into the active window. `false`: there is no window for it, or Alt
/// is down. Some apps open their menu when Alt goes up alone, so then the user
/// pastes.
pub fn paste(own: HWND) -> bool {
    let front = unsafe { GetForegroundWindow() };
    if front.is_invalid() || front == own || is_down(VK_MENU) {
        return false;
    }
    let key = |code: VIRTUAL_KEY, up: bool| {
        let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        if [VK_LWIN, VK_RWIN].contains(&code) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let scan = unsafe { MapVirtualKeyW(code.0 as u32, MAPVK_VK_TO_VSC) } as u16;
        let ki = KEYBDINPUT { wVk: code, wScan: scan, dwFlags: flags, ..Default::default() };
        INPUT { r#type: INPUT_KEYBOARD, Anonymous: INPUT_0 { ki } }
    };
    // Ctrl first: without it a lone Win opens the start menu.
    let mut keys = vec![key(VK_LCONTROL, false)];
    keys.extend([VK_LWIN, VK_RWIN, VK_LSHIFT, VK_RSHIFT].into_iter().filter(|&k| is_down(k)).map(|k| key(k, true)));
    keys.extend([key(VK_V, false), key(VK_V, true), key(VK_LCONTROL, true)]);
    unsafe { SendInput(&keys, size_of::<INPUT>() as i32) as usize == keys.len() }
}

#[cfg(test)]
mod tests {
    use windows::Win32::System::StationsAndDesktops::*;

    use super::*;

    /// The tests get a clipboard of their own: the one of the user stays as it is.
    fn private_window() -> HWND {
        const ALL: u32 = 0x1000_0000;
        unsafe {
            SetProcessWindowStation(CreateWindowStationW(None, 0, ALL, None).unwrap()).unwrap();
            let desktop = CreateDesktopW(w!("Default"), None, None, DESKTOP_CONTROL_FLAGS(0), ALL, None).unwrap();
            SetThreadDesktop(desktop).unwrap();
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).unwrap();
            let style = WINDOW_STYLE(0);
            CreateWindowExW(Default::default(), w!("STATIC"), None, style, 0, 0, 1, 1, None, None, None, None).unwrap()
        }
    }

    fn text_with_mark(hwnd: HWND, mark: PCWSTR, value: u32) {
        let _open = Open::new(Some(hwnd), 10).unwrap();
        unsafe {
            EmptyClipboard().unwrap();
            for (format, data) in [(CF_UNICODETEXT.0 as u32, wide_bytes("secret")), (format(mark), value.to_le_bytes().to_vec())] {
                SetClipboardData(format, Some(HANDLE(global(&data).unwrap().0))).unwrap();
            }
        }
    }

    /// One test, because the clipboard is shared by the whole process.
    #[test]
    fn what_goes_in_comes_out() {
        let hwnd = private_window();
        for text in ["şüphe\r\nİğ \u{1F600}", "x"] {
            put(hwnd, &Give::Text(text.into())).unwrap();
            assert!(matches!(read_once(), Some(Content::Text(t)) if t == text));
        }
        put(hwnd, &Give::Text("  \r\n".into())).unwrap();
        assert!(read_once().is_none());

        for (mark, value, kept) in [
            (w!("ExcludeClipboardContentFromMonitorProcessing"), 0, false),
            (w!("Clipboard Viewer Ignore"), 1, false),
            (w!("CanIncludeInClipboardHistory"), 0, false),
            (w!("CanIncludeInClipboardHistory"), 1, true),
        ] {
            text_with_mark(hwnd, mark, value);
            assert_eq!(read_once().is_some(), kept, "{value}");
        }

        put(hwnd, &Give::Paths(vec![r"C:\a b.txt".into()])).unwrap();
        assert!(read_once().is_none(), "files are for the shelf");

        // A picture: 30x20, left half transparent red, right half green.
        let pixels: Vec<u8> = (0..600).flat_map(|i| if i % 30 < 15 { [0, 0, 255, 0] } else { [0, 255, 0, 255] }).collect();
        let bitmap = unsafe { windows::Win32::Graphics::Gdi::CreateBitmap(30, 20, 1, 32, Some(pixels.as_ptr() as *const _)) };
        let png = images::png_of_bitmap(bitmap).unwrap();
        put(hwnd, &Give::Png(png.clone())).unwrap();
        assert!(matches!(read_once(), Some(Content::Png(p)) if p == png), "the PNG comes back as it was");
        let preview = images::preview(&png).unwrap();
        assert_eq!((preview.w, preview.h), (196, 136));
        assert_eq!(&preview.data[..4], [0, 0, 255, 255], "an empty alpha byte is not transparency");
        assert_eq!(&preview.data[195 * 4..196 * 4], [0, 255, 0, 255]);

        // A program that gives only a bitmap.
        {
            let _open = Open::new(Some(hwnd), 10).unwrap();
            unsafe {
                EmptyClipboard().unwrap();
                SetClipboardData(CF_BITMAP.0 as u32, Some(HANDLE(bitmap.0))).unwrap();
            }
        }
        assert!(matches!(read_once(), Some(Content::Png(p)) if images::preview(&p).is_ok()));
    }

    #[test]
    fn drop_list_layout() {
        let data = drop_files(&["a".into(), "bc".into()]);
        assert_eq!(&data[size_of::<DROPFILES>()..], [b'a', 0, 0, 0, b'b', 0, b'c', 0, 0, 0, 0, 0]);
    }
}
