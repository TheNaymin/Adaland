//! Tray icon, its menu, and the global hotkeys.

use adaland_core::config::{Hotkey, parse_hotkey};
use adaland_core::drives::UsbDisk;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use crate::strings::strings;
use crate::theme::taskbar_is_dark;
use crate::window::WM_TRAY;

const ICON_ID: u32 = 1;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Action {
    /// Place in the list of drives.
    Eject(usize),
    ToggleHidden,
    PauseClipboard,
    KeepAwake,
    Settings,
    SettingsFile,
    Quit,
}

pub struct Tray {
    hwnd: HWND,
    icon: HICON,
}

impl Tray {
    pub fn new(hwnd: HWND) -> Self {
        let mut this = Self { hwnd, icon: HICON::default() };
        this.refresh();
        this
    }

    /// Draws the icon for the current theme and DPI. Adds it again when Explorer
    /// restarted and lost it.
    pub fn refresh(&mut self) {
        let old = std::mem::replace(&mut self.icon, app_icon(small_icon_size(self.hwnd)).unwrap_or_default());
        let mut data = self.data(NIF_ICON | NIF_MESSAGE | NIF_TIP);
        data.hIcon = self.icon;
        data.uCallbackMessage = WM_TRAY;
        copy(&mut data.szTip, "Adaland");
        unsafe {
            if !Shell_NotifyIconW(NIM_MODIFY, &data).as_bool() {
                let _ = Shell_NotifyIconW(NIM_ADD, &data);
            }
            if !old.is_invalid() {
                let _ = DestroyIcon(old);
            }
        }
    }

    /// Shows a Windows notification.
    pub fn notify(&self, title: &str, text: &str) {
        let mut data = self.data(NIF_INFO);
        copy(&mut data.szInfoTitle, title);
        copy(&mut data.szInfo, text);
        data.dwInfoFlags = NIIF_WARNING | NIIF_NOSOUND;
        let _ = unsafe { Shell_NotifyIconW(NIM_MODIFY, &data) };
    }

    fn data(&self, flags: NOTIFY_ICON_DATA_FLAGS) -> NOTIFYICONDATAW {
        let cb = size_of::<NOTIFYICONDATAW>() as u32;
        NOTIFYICONDATAW { cbSize: cb, hWnd: self.hwnd, uID: ICON_ID, uFlags: flags, ..Default::default() }
    }

    /// Blocks until the user selects an entry or closes the menu.
    /// `paused` is `None` while there is no clipboard history.
    pub fn menu(&self, hidden: bool, awake: bool, paused: Option<bool>, drives: &[UsbDisk]) -> Option<Action> {
        let s = strings();
        let eject = |disk: &UsbDisk| format!("{} {} ({})", s.eject, if disk.label.is_empty() { s.usb_drive } else { &disk.label }, disk.places());
        let mut entries: Vec<_> = drives.iter().enumerate().map(|(i, d)| (Action::Eject(i), eject(d))).collect();
        entries.push((Action::ToggleHidden, if hidden { s.show } else { s.hide }.into()));
        entries.extend(paused.map(|_| (Action::PauseClipboard, s.pause_clipboard.into())));
        entries.push((Action::KeepAwake, s.keep_awake.into()));
        for (action, text) in [(Action::Settings, s.settings), (Action::SettingsFile, s.settings_file), (Action::Quit, s.quit)] {
            entries.push((action, text.into()));
        }
        unsafe {
            let menu = CreatePopupMenu().ok()?;
            for (i, (action, text)) in entries.iter().enumerate() {
                if *action == Action::Quit || (i > 0 && i == drives.len()) {
                    let _ = AppendMenuW(menu, MF_SEPARATOR, 0, None);
                }
                let checked = match action {
                    Action::PauseClipboard => paused == Some(true),
                    Action::KeepAwake => awake,
                    _ => false,
                };
                let flags = if checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(menu, flags, i + 1, &HSTRING::from(text.replace('&', "&&")));
            }
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            // Without this the menu stays open when the user clicks elsewhere.
            let _ = SetForegroundWindow(self.hwnd);
            let flags = (TPM_RETURNCMD | TPM_RIGHTBUTTON).0;
            let selected = TrackPopupMenuEx(menu, flags, at.x, at.y, self.hwnd, None).0;
            let _ = PostMessageW(Some(self.hwnd), WM_NULL, WPARAM(0), LPARAM(0));
            let _ = DestroyMenu(menu);
            entries.get((selected as usize).wrapping_sub(1)).map(|(action, _)| *action)
        }
    }

    /// Id and keys of every shortcut. Returns the ones that something else already uses.
    pub fn set_hotkeys<'a, const N: usize>(&self, all: [(i32, &'a str); N]) -> impl Iterator<Item = &'a str> {
        // All go first: two shortcuts can change places.
        for (id, _) in all {
            let _ = unsafe { UnregisterHotKey(Some(self.hwnd), id) };
        }
        let hwnd = self.hwnd;
        all.into_iter().filter_map(move |(id, text)| {
            let key = parse_hotkey(text)?;
            unsafe { RegisterHotKey(Some(hwnd), id, modifiers(&key), key.key as u32) }.is_err().then_some(text)
        })
    }
}

impl Drop for Tray {
    fn drop(&mut self) {
        unsafe {
            let _ = Shell_NotifyIconW(NIM_DELETE, &self.data(NOTIFY_ICON_DATA_FLAGS(0)));
            let _ = DestroyIcon(self.icon);
        }
    }
}

fn copy<const N: usize>(to: &mut [u16; N], text: &str) {
    let mut wide: Vec<u16> = text.encode_utf16().take(N - 1).collect();
    wide.resize(N, 0);
    to.copy_from_slice(&wide);
}

fn small_icon_size(hwnd: HWND) -> i32 {
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForWindow(hwnd)) }
}

/// The icon in the program file, at this size. Built without `windres` it has none,
/// and the drawn pill takes its place.
pub fn app_icon(size: i32) -> Result<HICON> {
    unsafe {
        let module = windows::Win32::System::LibraryLoader::GetModuleHandleW(None)?;
        // User32 picks the nearest size in the file; comctl32 would cost memory.
        let icon = LoadImageW(Some(module.into()), PCWSTR(1 as _), IMAGE_ICON, size, size, LR_DEFAULTCOLOR);
        icon.map(|h| HICON(h.0)).or_else(|_| draw_icon(size))
    }
}

/// For `RegisterHotKey`. A held key must not repeat.
pub fn modifiers(key: &Hotkey) -> HOT_KEY_MODIFIERS {
    let all = [(key.ctrl, MOD_CONTROL), (key.alt, MOD_ALT), (key.shift, MOD_SHIFT), (key.win, MOD_WIN)];
    all.into_iter().filter(|m| m.0).fold(MOD_NOREPEAT, |sum, m| sum | m.1)
}

/// A pill, like the island. It is drawn in code, so there is no icon file.
pub fn draw_icon(size: i32) -> Result<HICON> {
    const SAMPLES: i32 = 4;
    let size = size.max(16);
    let (s, shade) = (size as f32, if taskbar_is_dark() { 0xFF } else { 0x20 });
    let (radius, left, right, middle) = (s * 0.21, s * 0.27, s * 0.73, s * 0.5);
    let mut color = Vec::with_capacity((size * size * 4) as usize);
    for y in 0..size {
        for x in 0..size {
            let covered = (0..SAMPLES * SAMPLES)
                .filter(|i| {
                    let at = |pixel: i32, sample: i32| pixel as f32 + (sample as f32 + 0.5) / SAMPLES as f32;
                    let (px, py) = (at(x, i % SAMPLES), at(y, i / SAMPLES));
                    (px - px.clamp(left, right)).hypot(py - middle) <= radius
                })
                .count() as i32;
            color.extend([shade, shade, shade, (covered * 255 / (SAMPLES * SAMPLES)) as u8]);
        }
    }
    // Windows ignores the mask when the colour bitmap has alpha, but wants one.
    let mask = vec![0u8; ((size + 15) / 16 * 2 * size) as usize];
    unsafe { CreateIcon(None, size, size, 1, 32, mask.as_ptr(), color.as_ptr()) }
}
