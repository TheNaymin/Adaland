//! Full-screen detection. Two events tell when to look: another window became
//! active, or the shell saw a window enter or leave full screen (F11).

use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;

use crate::messages::{Msg, push};
use crate::window::WM_SHELL_BAR;

/// Shell surfaces that cover the screen but are not full-screen apps.
const SHELL_CLASSES: [&str; 6] =
    ["Progman", "WorkerW", "Windows.UI.Core.CoreWindow", "XamlExplorerHostIslandWindow", "ForegroundStaging", "Shell_TrayWnd"];

pub struct Watch {
    hwnd: HWND,
    /// One window listens for all monitors.
    hook: Option<HWINEVENTHOOK>,
    /// The app that filled the screen last. It can stay there while the user
    /// works on another monitor.
    covering: Option<HWND>,
}

impl Watch {
    pub fn new(hwnd: HWND, listens: bool) -> Self {
        unsafe {
            // An app bar that reserves no space: only to get the notification.
            SHAppBarMessage(ABM_NEW, &mut bar(hwnd));
            let flags = WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS;
            let event = EVENT_SYSTEM_FOREGROUND;
            let hook = listens.then(|| SetWinEventHook(event, event, None, Some(on_foreground), 0, 0, flags));
            Self { hwnd, hook, covering: None }
        }
    }

    /// Does an app fill the monitor of the island?
    pub fn is_active(&mut self, monitor: HMONITOR) -> bool {
        let front = unsafe { GetForegroundWindow() };
        let elsewhere = unsafe { MonitorFromWindow(front, MONITOR_DEFAULTTONULL) } != monitor;
        let candidate = if front.is_invalid() || elsewhere { self.covering } else { Some(front) };
        self.covering = candidate.filter(|&h| covers(h, monitor));
        self.covering.is_some()
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        unsafe {
            if let Some(hook) = self.hook {
                let _ = UnhookWinEvent(hook);
            }
            SHAppBarMessage(ABM_REMOVE, &mut bar(self.hwnd));
        }
    }
}

fn bar(hwnd: HWND) -> APPBARDATA {
    let cb = size_of::<APPBARDATA>() as u32;
    APPBARDATA { cbSize: cb, hWnd: hwnd, uCallbackMessage: WM_SHELL_BAR, ..Default::default() }
}

extern "system" fn on_foreground(_: HWINEVENTHOOK, _: u32, _: HWND, _: i32, _: i32, _: u32, _: u32) {
    push(Msg::ForegroundChanged);
}

fn covers(hwnd: HWND, monitor: HMONITOR) -> bool {
    unsafe {
        if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() || MonitorFromWindow(hwnd, MONITOR_DEFAULTTONULL) != monitor {
            return false;
        }
        // With an auto-hide taskbar a maximised window covers the monitor too.
        // The shell also sends no event when such a window shrinks again.
        let style = WINDOW_STYLE(GetWindowLongPtrW(hwnd, GWL_STYLE) as u32);
        if style.contains(WS_CAPTION) {
            return false;
        }
        let mut class = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut class) as usize;
        let class = String::from_utf16_lossy(&class[..len]);
        if SHELL_CLASSES.contains(&class.as_str()) {
            return false;
        }
        let mut window = RECT::default();
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if GetWindowRect(hwnd, &mut window).is_err() || !GetMonitorInfoW(monitor, &mut info).as_bool() {
            return false;
        }
        let m = info.rcMonitor;
        window.left <= m.left && window.top <= m.top && window.right >= m.right && window.bottom >= m.bottom
    }
}
