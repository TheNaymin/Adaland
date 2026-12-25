//! The island window: fixed size, always on top, never active. A window region
//! cuts it to the visible island, so clicks beside the island reach other apps.

use std::sync::atomic::{AtomicIsize, AtomicU32, Ordering};

use adaland_core::config::{Config, MonitorChoice, Position};
use adaland_core::layout::{Rect, SURFACE_H, SURFACE_W, is_side};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::ABN_FULLSCREENAPP;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, Result, w};

use crate::input::{HOTKEY_MIC, HOTKEY_TOGGLE, VolumeKey};
use crate::messages::{Msg, WM_WAKE, push};
use crate::{drives, notify, power};
use crate::render::Surface;

pub const WM_TRAY: u32 = WM_WAKE + 1;
pub const WM_SHELL_BAR: u32 = WM_WAKE + 2;
/// From the settings page: delete all records.
pub const WM_ERASE: u32 = WM_WAKE + 3;

/// Explorer sends this to every window after it starts.
static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);

/// The window that has the pointer, or had it last.
static POINTER_ON: AtomicIsize = AtomicIsize::new(0);

/// The active island changed without the pointer. Its next move must tell again.
pub fn set_pointer_on(hwnd: HWND) {
    POINTER_ON.store(hwnd.0 as isize, Ordering::Relaxed);
}

/// `window` is the handle as a number, for the queue.
pub fn pointer_on(window: isize) {
    if POINTER_ON.swap(window, Ordering::Relaxed) != window {
        push(Msg::PointerOn(window));
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Placement {
    pub monitor: HMONITOR,
    pub x: i32,
    pub y: i32,
    pub w: u32,
    pub h: u32,
    pub scale: f32,
}

impl Placement {
    pub fn surface(&self) -> Surface {
        Surface { w: self.w, h: self.h, scale: self.scale }
    }
}

/// One place, or one on every monitor. The first is where the island starts.
pub fn placements(cfg: &Config) -> Vec<Placement> {
    let first = pick_monitor(cfg.monitor);
    let others = if cfg.monitor == MonitorChoice::All { monitors() } else { Vec::new() };
    let all = std::iter::once(first).chain(others.into_iter().filter(|m| *m != first));
    all.map(|monitor| placement(cfg, monitor)).collect()
}

/// Middle of the selected screen edge.
fn placement(cfg: &Config, monitor: HMONITOR) -> Placement {
    let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let (mut dpi, mut dpi_y) = (96, 96);
    unsafe {
        let _ = GetMonitorInfoW(monitor, &mut info);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
    }
    // The taskbar keeps its own edge; the island goes next to it.
    let r = if cfg.position == Position::Top { info.rcMonitor } else { info.rcWork };
    let scale = dpi as f32 / 96.0;
    // Same parity as the monitor, so the centre is on a pixel border.
    let fit = |size: f32, room: i32| {
        let px = (size * scale).ceil() as i32;
        px + (room - px).rem_euclid(2)
    };
    let side = is_side(cfg.position);
    let w = if side { (SURFACE_W * scale).ceil() as i32 } else { fit(SURFACE_W, r.right - r.left) };
    let h = if side { fit(SURFACE_H, r.bottom - r.top) } else { (SURFACE_H * scale).ceil() as i32 };
    let (middle_x, middle_y) = (r.left + (r.right - r.left - w) / 2, r.top + (r.bottom - r.top - h) / 2);
    // The far edge of the drawing must meet the screen edge, not the rounded window.
    let far = |size: f32| (size * scale).round() as i32;
    let (x, y) = match cfg.position {
        Position::Top => (middle_x, r.top),
        Position::Bottom => (middle_x, r.bottom - far(SURFACE_H)),
        Position::Left => (r.left, middle_y),
        Position::Right => (r.right - far(SURFACE_W), middle_y),
    };
    Placement { monitor, x, y, w: w as u32, h: h as u32, scale }
}

fn pick_monitor(choice: MonitorChoice) -> HMONITOR {
    let primary = unsafe { MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY) };
    match choice {
        MonitorChoice::Primary | MonitorChoice::All => primary,
        MonitorChoice::Pointer => active_monitor(),
        MonitorChoice::Number(n) => monitors().get(n as usize - 1).copied().unwrap_or(primary),
    }
}

/// Monitor of the active window. The desktop covers all monitors, so then the
/// pointer decides.
fn active_monitor() -> HMONITOR {
    unsafe {
        let front = GetForegroundWindow();
        let mut class = [0u16; 16];
        let len = GetClassNameW(front, &mut class) as usize;
        let is_desktop = ["Progman", "WorkerW"].contains(&String::from_utf16_lossy(&class[..len]).as_str());
        if front.is_invalid() || is_desktop {
            let mut at = POINT::default();
            let _ = GetCursorPos(&mut at);
            return MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
        }
        MonitorFromWindow(front, MONITOR_DEFAULTTOPRIMARY)
    }
}

/// All monitors, left to right and then top to bottom.
fn monitors() -> Vec<HMONITOR> {
    extern "system" fn add(monitor: HMONITOR, _: HDC, rect: *mut RECT, list: LPARAM) -> BOOL {
        unsafe {
            let list = &mut *(list.0 as *mut Vec<(i32, i32, HMONITOR)>);
            list.push(((*rect).left, (*rect).top, monitor));
        }
        true.into()
    }
    let mut list: Vec<(i32, i32, HMONITOR)> = Vec::new();
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(add), LPARAM(&mut list as *mut _ as isize)) };
    list.sort_by_key(|m| (m.0, m.1));
    list.into_iter().map(|m| m.2).collect()
}

pub fn monitor_count() -> usize {
    monitors().len()
}

pub fn create(p: Placement) -> Result<HWND> {
    unsafe {
        TASKBAR_CREATED.store(RegisterWindowMessageW(w!("TaskbarCreated")), Ordering::Relaxed);
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            style: CS_DBLCLKS,
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: w!("Adaland"),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        // The same class for the windows of the other monitors would let `FindWindow` find those.
        let mirror = WNDCLASSW { lpfnWndProc: Some(mirror_proc), lpszClassName: MIRROR, ..class };
        if RegisterClassW(&mirror) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let hwnd = open(class.lpszClassName, p)?;
        set_pointer_on(hwnd);
        Ok(hwnd)
    }
}

const MIRROR: PCWSTR = w!("AdalandMirror");

/// The island of another monitor.
pub fn create_mirror(p: Placement) -> Result<HWND> {
    open(MIRROR, p)
}

fn open(class: PCWSTR, p: Placement) -> Result<HWND> {
    let ex = WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    let (w, h) = (p.w as i32, p.h as i32);
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        CreateWindowExW(ex, class, w!("Adaland"), WS_POPUP, p.x, p.y, w, h, None, None, Some(instance), None)
    }
}

pub fn destroy(hwnd: HWND) {
    let _ = unsafe { DestroyWindow(hwnd) };
}

pub fn set_placement(hwnd: HWND, p: Placement) {
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), p.x, p.y, p.w as i32, p.h as i32, SWP_NOACTIVATE) };
}

/// Other topmost windows can end up above the island.
pub fn bring_to_top(hwnd: HWND) {
    let flags = SWP_NOACTIVATE | SWP_NOMOVE | SWP_NOSIZE;
    let _ = unsafe { SetWindowPos(hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
}

pub fn set_visible(hwnd: HWND, visible: bool) {
    let _ = unsafe { ShowWindow(hwnd, if visible { SW_SHOWNOACTIVATE } else { SW_HIDE }) };
}

/// On the screen.
pub fn pointer_position() -> (i32, i32) {
    let mut at = POINT::default();
    let _ = unsafe { GetCursorPos(&mut at) };
    (at.x, at.y)
}

/// Limits the window to `area` (DPI-independent units).
pub fn set_region(hwnd: HWND, area: Rect, scale: f32) {
    let px = |v: f32| (v * scale).floor() as i32;
    let px_up = |v: f32| (v * scale).ceil() as i32;
    unsafe {
        // Windows owns the region after this call.
        let region = CreateRectRgn(px(area.x), px(area.y), px_up(area.right()), px_up(area.bottom()));
        SetWindowRgn(hwnd, Some(region), false);
    }
}

/// Sends mouse moves outside of the island here, for a drag.
pub fn capture_mouse(hwnd: HWND, on: bool) {
    unsafe {
        if on {
            SetCapture(hwnd);
        } else {
            let _ = ReleaseCapture();
        }
    }
}

/// Windows sends one leave message per request.
fn ask_for_leave(hwnd: HWND) {
    let cb = size_of::<TRACKMOUSEEVENT>() as u32;
    let mut track = TRACKMOUSEEVENT { cbSize: cb, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
    let _ = unsafe { TrackMouseEvent(&mut track) };
}

fn point(l: LPARAM) -> (i32, i32) {
    (l.0 as i16 as i32, (l.0 >> 16) as i16 as i32)
}

/// Messages of the pointer. `None`: not one of them.
fn pointer_message(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let (x, y) = point(lp);
    match msg {
        WM_MOUSEMOVE => {
            pointer_on(hwnd.0 as isize);
            ask_for_leave(hwnd);
            push(Msg::PointerMove(x, y));
        }
        // It can come after the first move on another monitor.
        WM_MOUSELEAVE if POINTER_ON.load(Ordering::Relaxed) != hwnd.0 as isize => {}
        WM_MOUSELEAVE => push(Msg::PointerLeave),
        WM_LBUTTONDOWN => {
            pointer_on(hwnd.0 as isize);
            push(Msg::Down(x, y));
        }
        WM_LBUTTONUP => {
            // After a drag the pointer can be outside.
            ask_for_leave(hwnd);
            push(Msg::Up(x, y));
        }
        WM_LBUTTONDBLCLK => {
            push(Msg::Down(x, y));
            push(Msg::DoubleClick);
        }
        WM_CAPTURECHANGED => push(Msg::CaptureLost),
        WM_MOUSEWHEEL => push(Msg::Wheel((wp.0 >> 16) as i16 as i32)),
        WM_MOUSEACTIVATE => return Some(LRESULT(MA_NOACTIVATE as isize)),
        _ => return None,
    }
    Some(LRESULT(0))
}

/// Everything else about the system comes to the main window already.
extern "system" fn mirror_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = pointer_message(hwnd, msg, wp, lp) {
        return done;
    }
    match msg {
        WM_DPICHANGED => push(Msg::DisplayChanged),
        WM_SHELL_BAR if wp.0 as u32 == ABN_FULLSCREENAPP => push(Msg::ForegroundChanged),
        // Only the main window ends the program.
        WM_CLOSE => {}
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(done) = pointer_message(hwnd, msg, wp, lp) {
        return done;
    }
    match msg {
        WM_DPICHANGED | WM_DISPLAYCHANGE => push(Msg::DisplayChanged),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => push(Msg::SettingsChanged),
        WM_TIMECHANGE => push(Msg::TimeChanged),
        WM_CLIPBOARDUPDATE => push(Msg::ClipboardChanged),
        WM_POWERBROADCAST => {
            if wp.0 as u32 == PBT_POWERSETTINGCHANGE {
                if let Some(reading) = power::reading(lp) {
                    push(Msg::Power(reading));
                }
            } else {
                push(Msg::Resumed);
            }
            return LRESULT(1);
        }
        WM_INPUT => {
            push(Msg::MediaKey);
            // Windows frees the report there.
            return unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        }
        WM_HOTKEY if wp.0 as i32 == HOTKEY_TOGGLE => push(Msg::ToggleHidden),
        WM_HOTKEY if wp.0 as i32 == HOTKEY_MIC => push(Msg::MicKey),
        WM_HOTKEY => {
            if let Some(key) = VolumeKey::from_hotkey(wp.0 as i32) {
                push(Msg::VolumeKey(key));
            }
        }
        WM_TRAY => match lp.0 as u32 {
            WM_RBUTTONUP => push(Msg::TrayMenu),
            WM_LBUTTONUP => push(Msg::ToggleHidden),
            _ => {}
        },
        WM_SHELL_BAR if wp.0 as u32 == ABN_FULLSCREENAPP => push(Msg::ForegroundChanged),
        WM_DEVICECHANGE => {
            if let Some((letters, came)) = drives::change(wp, lp) {
                push(Msg::VolumesChanged(letters, came));
            }
            return LRESULT(1);
        }
        WM_COPYDATA => return notify::received(lp),
        WM_ERASE => push(Msg::EraseRecords),
        // The tray icon goes first, then the window.
        WM_CLOSE => push(Msg::Quit),
        _ if msg == TASKBAR_CREATED.load(Ordering::Relaxed) => push(Msg::TaskbarCreated),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}
