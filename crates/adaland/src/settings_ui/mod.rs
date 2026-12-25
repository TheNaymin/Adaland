//! The settings page: `adaland --settings [section]`. Its own process, so closing
//! it gives all its memory back. It changes the settings file; the island reads it.

mod pages;
pub mod view;

use std::cell::RefCell;
use std::collections::VecDeque;

use adaland_core::config::{Config, MAX_QUICK_LAUNCH};
use adaland_core::config_edit::Setting;
use adaland_core::form::{self, Command, Control, Focus, Item, Placed};
use adaland_core::hotkey::{key_name, parse_hotkey};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::*;
use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint};
use windows::Win32::System::Com::*;
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{CreateMutexW, INFINITE, WaitForSingleObject};
use windows::Win32::UI::Controls::WM_MOUSELEAVE;
use windows::Win32::UI::HiDpi::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Shell::Common::COMDLG_FILTERSPEC;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, HSTRING, PCWSTR, Result, w};

use crate::launch;
use crate::render::{Renderer, Surface};
use crate::settings::{self, Watch};
use crate::store;
use crate::strings::t;
use crate::theme::{self, Palette};
use crate::tray;
use crate::window;
use pages::Extra;
use view::{Hit, Page, View};

pub use pages::QUICK_LAUNCH;

const CLASS: PCWSTR = w!("AdalandSettings");
/// Another start of the page asks the open one to show a section.
const WM_SHOW: u32 = WM_APP + 1;
/// An editor writes a file in several steps.
const SETTLE_MS: u32 = 200;
/// Free id for a test of a shortcut.
const HOTKEY_TEST: i32 = 1;

enum Event {
    Move(i32, i32),
    Leave,
    Down,
    Up,
    Wheel(i32),
    Key(VIRTUAL_KEY),
    KeyUp,
    Dpi(RECT),
    Theme,
    Show(usize),
}

thread_local! {
    /// The window procedure only writes here, as in the island.
    static EVENTS: RefCell<VecDeque<Event>> = const { RefCell::new(VecDeque::new()) };
    /// Keys go to the shortcut and not to Windows.
    static RECORDING: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

fn push(event: Event) {
    EVENTS.with_borrow_mut(|e| e.push_back(event));
}

extern "system" fn wndproc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let cb = size_of::<TRACKMOUSEEVENT>() as u32;
            let mut track = TRACKMOUSEEVENT { cbSize: cb, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            let _ = unsafe { TrackMouseEvent(&mut track) };
            push(Event::Move(lp.0 as i16 as i32, (lp.0 >> 16) as i16 as i32));
        }
        WM_MOUSELEAVE => push(Event::Leave),
        WM_LBUTTONDOWN => {
            unsafe { SetCapture(hwnd) };
            push(Event::Down);
        }
        WM_LBUTTONUP => {
            let _ = unsafe { ReleaseCapture() };
            push(Event::Up);
        }
        WM_MOUSEWHEEL => push(Event::Wheel((wp.0 >> 16) as i16 as i32)),
        WM_KEYDOWN => push(Event::Key(VIRTUAL_KEY(wp.0 as u16))),
        // Without this Windows would open the window menu during a recording.
        WM_SYSKEYDOWN if RECORDING.get() => push(Event::Key(VIRTUAL_KEY(wp.0 as u16))),
        WM_SYSKEYUP if RECORDING.get() => push(Event::KeyUp),
        WM_SYSCHAR if RECORDING.get() => {}
        WM_KEYUP => push(Event::KeyUp),
        WM_DPICHANGED => push(Event::Dpi(unsafe { *(lp.0 as *const RECT) })),
        WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_DWMCOLORIZATIONCOLORCHANGED => push(Event::Theme),
        WM_SHOW => push(Event::Show(wp.0)),
        WM_DESTROY => unsafe { PostQuitMessage(0) },
        _ => return unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
    LRESULT(0)
}

pub fn run(section: usize) -> Result<()> {
    unsafe {
        let _instance = CreateMutexW(None, false, w!(r"Local\AdalandSettings"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(open) = FindWindowW(CLASS, None) {
                if IsIconic(open).as_bool() {
                    let _ = ShowWindow(open, SW_RESTORE);
                }
                let _ = SetForegroundWindow(open);
                let _ = PostMessageW(Some(open), WM_SHOW, WPARAM(section), LPARAM(0));
            }
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    Ui::new(section)?.run()
}

const STYLE: WINDOW_STYLE = WINDOW_STYLE(WS_OVERLAPPED.0 | WS_CAPTION.0 | WS_SYSMENU.0 | WS_MINIMIZEBOX.0);

/// In the middle of the monitor with the pointer.
fn create() -> Result<(HWND, f32)> {
    unsafe {
        let instance: HINSTANCE = GetModuleHandleW(None)?.into();
        let class = WNDCLASSW {
            lpfnWndProc: Some(wndproc),
            hInstance: instance,
            hCursor: LoadCursorW(None, IDC_ARROW)?,
            lpszClassName: CLASS,
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(windows::core::Error::from_thread());
        }
        let mut at = POINT::default();
        let _ = GetCursorPos(&mut at);
        let monitor = MonitorFromPoint(at, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let _ = GetMonitorInfoW(monitor, &mut info);
        let (mut dpi, mut dpi_y) = (96, 96);
        let _ = GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpi_y);
        let scale = dpi as f32 / 96.0;
        let s = surface(scale);
        let mut r = RECT { left: 0, top: 0, right: s.w as i32, bottom: s.h as i32 };
        AdjustWindowRectExForDpi(&mut r, STYLE, false, WS_EX_NOREDIRECTIONBITMAP, dpi)?;
        let (w, h, work) = (r.right - r.left, r.bottom - r.top, info.rcWork);
        let (x, y) = (work.left + (work.right - work.left - w) / 2, work.top + ((work.bottom - work.top - h) / 2).max(0));
        let title = HSTRING::from(t("Adaland settings", "Adaland ayarları"));
        let ex = WS_EX_NOREDIRECTIONBITMAP;
        let hwnd = CreateWindowExW(ex, CLASS, &title, STYLE, x, y, w, h, None, None, Some(instance), None)?;
        Ok((hwnd, scale))
    }
}

fn surface(scale: f32) -> Surface {
    Surface { w: (form::WIDTH * scale).round() as u32, h: (form::HEIGHT * scale).round() as u32, scale }
}

struct Ui {
    hwnd: HWND,
    scale: f32,
    renderer: Renderer,
    view: View,
    palette: Palette,
    file: Vec<u8>,
    cfg: Config,
    watch: Option<Watch>,
    extra: Extra,

    section: usize,
    items: Vec<Item>,
    placed: Vec<Placed>,
    scroll: f32,
    pointer: Option<(f32, f32)>,
    hover: Option<Hit>,
    pressed: Option<Hit>,
    focus: Focus,
    by_keys: bool,
    /// Item and value of a slider that the user moves. Written at the end.
    sliding: Option<(usize, u32)>,
    alert: &'static str,
    dirty: bool,
}

impl Ui {
    fn new(section: usize) -> Result<Self> {
        let (hwnd, scale) = create()?;
        let renderer = Renderer::new(hwnd, surface(scale))?;
        let view = View::new(&renderer.ctx)?;
        let file = settings::read_or_create().unwrap_or_default();
        let (cfg, _) = settings::parse_file(&file);
        let mut ui = Self {
            hwnd,
            scale,
            renderer,
            view,
            palette: theme::palette(&cfg),
            file,
            cfg,
            watch: Watch::new(),
            extra: Extra { monitors: window::monitor_count(), ..Extra::default() },
            section: section.min(pages::sections().len() - 1),
            items: Vec::new(),
            placed: Vec::new(),
            scroll: 0.0,
            pointer: None,
            hover: None,
            pressed: None,
            focus: Focus::Sections,
            by_keys: false,
            sliding: None,
            alert: "",
            dirty: true,
        };
        ui.set_frame();
        ui.load_icons();
        ui.rebuild();
        ui.draw();
        unsafe {
            for (kind, size) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
                let size = GetSystemMetricsForDpi(size, GetDpiForWindow(hwnd));
                if let Ok(icon) = tray::app_icon(size) {
                    SendMessageW(hwnd, WM_SETICON, Some(WPARAM(kind as usize)), Some(LPARAM(icon.0 as isize)));
                }
            }
            let _ = ShowWindow(hwnd, SW_SHOWNORMAL);
            let _ = SetForegroundWindow(hwnd);
        }
        Ok(ui)
    }

    fn run(mut self) -> Result<()> {
        let mut msg = MSG::default();
        let mut settle = false;
        loop {
            let handle: Vec<HANDLE> = self.watch.iter().map(Watch::handle).collect();
            let timeout = if settle { SETTLE_MS } else { INFINITE };
            let woke = unsafe { MsgWaitForMultipleObjectsEx(Some(&handle), timeout, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
            if woke == WAIT_OBJECT_0 && !handle.is_empty() {
                settle = true;
                self.watch = self.watch.take().filter(Watch::rearm);
            } else if woke == WAIT_TIMEOUT {
                settle = false;
                self.reload();
            }
            while unsafe { PeekMessageW(&mut msg, None, 0, 0, PM_REMOVE) }.as_bool() {
                if msg.message == WM_QUIT {
                    return Ok(());
                }
                unsafe { DispatchMessageW(&msg) };
                while let Some(event) = EVENTS.with_borrow_mut(VecDeque::pop_front) {
                    self.handle(event);
                }
            }
            if self.dirty {
                self.draw();
            }
        }
    }

    fn draw(&mut self) {
        self.dirty = false;
        let page = Page {
            section: self.section,
            items: &self.items,
            placed: &self.placed,
            scroll: self.scroll,
            hover: self.hover,
            pressed: self.pressed,
            focus: self.by_keys.then_some(self.focus),
            alert: self.alert,
        };
        if let Some(frame) = self.renderer.frame_handle(0) {
            unsafe { WaitForSingleObject(frame, 100) };
        }
        let draw = || {
            self.view.draw(&page, &self.palette);
            Ok(())
        };
        if self.renderer.frame(0, draw).is_err() {
            // The display driver restarted. The next try gets a new device.
            let _ = self.new_device();
        }
    }

    fn new_device(&mut self) -> Result<()> {
        // The window can have one composition target, so a second window is simpler
        // than an order of drops: the page starts again in a new process.
        launch::settings(self.section);
        unsafe { DestroyWindow(self.hwnd) }
    }

    /// Colour of the title bar.
    fn set_frame(&self) {
        let s = self.palette.surface;
        let byte = |v: f32| (v * 255.0).round() as u32;
        let color = COLORREF(byte(s.r) | byte(s.g) << 8 | byte(s.b) << 16);
        let dark = BOOL::from(s.r < 0.5);
        unsafe {
            let dark = &dark as *const _ as *const _;
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_USE_IMMERSIVE_DARK_MODE, dark, 4);
            let _ = DwmSetWindowAttribute(self.hwnd, DWMWA_CAPTION_COLOR, &color as *const _ as *const _, 4);
        }
    }

    /// Rows for the current values.
    fn rebuild(&mut self) {
        self.items = pages::items(self.section, &self.cfg, &self.extra);
        if let Some((item, shown)) = self.sliding
            && let Some(Item::Row(row)) = self.items.get_mut(item)
            && let Control::Slider { value, .. } = &mut row.control
        {
            *value = shown;
        }
        self.placed = form::place(&self.items, &self.view);
        self.scroll = self.scroll.clamp(0.0, form::scroll_range(&self.placed));
        self.focus = form::keep_focus(&self.items, self.focus);
        RECORDING.set(self.extra.recording.is_some());
        self.update_hover();
        self.dirty = true;
    }

    fn reload(&mut self) {
        let Some(file) = settings::read().filter(|f| *f != self.file) else { return };
        (self.cfg, _) = settings::parse_file(&file);
        self.file = file;
        self.palette = theme::palette(&self.cfg);
        self.set_frame();
        self.load_icons();
        self.rebuild();
    }

    fn change(&mut self, key: &str, value: Setting) {
        let done = settings::change(key, &value);
        self.alert = if done { "" } else {
            t(
                "The settings file has an error. Correct it first: About, Open the file.",
                "Ayar dosyasında hata var. Önce düzelt: Hakkında, Dosyayı aç.",
            )
        };
        self.reload();
        self.rebuild();
    }

    fn load_icons(&mut self) {
        let px = (32.0 * self.scale).ceil() as u32;
        self.view.set_icons(self.cfg.quick_launch.iter().map(|target| launch::icon(target, px).ok()).collect());
    }

    fn show(&mut self, section: usize) {
        self.section = section.min(pages::sections().len() - 1);
        self.scroll = 0.0;
        let kept = std::mem::take(&mut self.extra);
        self.extra.monitors = kept.monitors;
        self.sliding = None;
        self.rebuild();
    }

    fn handle(&mut self, event: Event) {
        match event {
            Event::Move(x, y) => {
                self.pointer = Some((x as f32 / self.scale, y as f32 / self.scale));
                self.update_hover();
                self.slide();
            }
            Event::Leave => {
                self.pointer = None;
                self.update_hover();
            }
            Event::Down => self.down(),
            Event::Up => {
                let pressed = self.pressed.take();
                self.dirty = true;
                if self.sliding.is_some() {
                    self.write_slider();
                } else if pressed == self.hover {
                    match pressed {
                        Some(Hit::Section(i)) => self.show(i),
                        Some(Hit::Part(item, part)) => self.activate(item, part),
                        None => {}
                    }
                }
            }
            Event::Wheel(delta) => {
                self.scroll_by(-delta as f32 / WHEEL_DELTA as f32 * 54.0);
                self.update_hover();
            }
            Event::Key(key) if self.extra.recording.is_some() => self.record(key),
            Event::Key(key) => self.key(key),
            Event::KeyUp if self.extra.recording.is_some() => self.released(),
            Event::KeyUp => self.write_slider(),
            Event::Dpi(r) => {
                self.scale = unsafe { GetDpiForWindow(self.hwnd) } as f32 / 96.0;
                let (w, h) = (r.right - r.left, r.bottom - r.top);
                let _ = unsafe { SetWindowPos(self.hwnd, None, r.left, r.top, w, h, SWP_NOZORDER | SWP_NOACTIVATE) };
                if self.renderer.resize(0, surface(self.scale)).is_err() {
                    let _ = self.new_device();
                }
                self.load_icons();
                self.rebuild();
            }
            Event::Theme => {
                self.palette = theme::palette(&self.cfg);
                self.set_frame();
                self.dirty = true;
            }
            Event::Show(section) => self.show(section),
        }
    }

    fn scroll_by(&mut self, by: f32) {
        self.scroll = (self.scroll + by).clamp(0.0, form::scroll_range(&self.placed));
        self.dirty = true;
    }

    fn update_hover(&mut self) {
        let hover = self.pointer.and_then(|(x, y)| {
            let section = (0..pages::sections().len()).find(|&i| form::nav(i).contains(x, y));
            section.map(Hit::Section).or_else(|| {
                let y = y + self.scroll;
                let part = |p: &Placed| p.parts.iter().position(|r| r.contains(x, y));
                self.placed.iter().enumerate().find_map(|(i, p)| Some(Hit::Part(i, part(p)?)))
            })
        });
        if hover != self.hover {
            self.hover = hover;
            self.dirty = true;
        }
    }

    fn down(&mut self) {
        self.by_keys = false;
        self.dirty = true;
        self.pressed = self.hover;
        if self.extra.recording.is_some() {
            self.end_recording();
        }
        match self.hover {
            Some(Hit::Part(item, part)) => {
                let is_choice = matches!(self.control(item), Some(Control::Choice { .. }));
                self.focus = Focus::Part(item, if is_choice { 0 } else { part });
                if let Some(Control::Slider { value, .. }) = self.control(item) {
                    self.sliding = Some((item, *value));
                    self.slide();
                }
            }
            Some(Hit::Section(_)) => self.focus = Focus::Sections,
            None => {}
        }
    }

    fn control(&self, item: usize) -> Option<&Control> {
        match self.items.get(item)? {
            Item::Row(row) => Some(&row.control),
            _ => None,
        }
    }

    fn slide(&mut self) {
        let (Some((item, _)), Some((x, _)), Some(Hit::Part(..))) = (self.sliding, self.pointer, self.pressed) else { return };
        let Some(&Control::Slider { min, max, step, .. }) = self.control(item) else { return };
        let value = form::slide(self.placed[item].parts[0], x, min, max, step);
        self.sliding = Some((item, value));
        self.rebuild();
    }

    /// Once per movement: the island reads the file after every write.
    fn write_slider(&mut self) {
        let Some((item, value)) = self.sliding.take() else { return };
        if let Some(Item::Row(row)) = self.items.get(item) {
            self.change(row.key, Setting::Int(value));
        }
    }

    fn activate(&mut self, item: usize, part: usize) {
        self.extra.erased = false;
        let Some(Item::Row(row)) = self.items.get(item) else { return };
        let key = row.key;
        match &row.control {
            Control::Switch(on) => self.change(key, Setting::Bool(!on)),
            Control::Choice { options, selected, .. } if *selected != Some(part) => {
                if let Some((_, value)) = options.get(part).cloned() {
                    self.change(key, value);
                }
            }
            Control::Keys { .. } => {
                self.extra.recording = Some(key);
                self.extra.busy_keys = None;
                self.rebuild();
            }
            Control::Buttons(all) => {
                if let Some(command) = all.get(part).map(|b| b.command) {
                    self.command(command);
                }
            }
            _ => {}
        }
    }

    fn command(&mut self, command: Command) {
        match command {
            Command::PickProgram(i) => {
                if let Some(path) = pick_program(self.hwnd) {
                    let mut all = self.cfg.quick_launch.clone();
                    if i < all.len() {
                        all[i] = path;
                    } else if all.len() < MAX_QUICK_LAUNCH {
                        all.push(path);
                    }
                    self.change("quick_launch", Setting::List(all));
                }
            }
            Command::RemoveProgram(i) => {
                let mut all = self.cfg.quick_launch.clone();
                if i < all.len() {
                    all.remove(i);
                    self.change("quick_launch", Setting::List(all));
                }
            }
            Command::AddExcluded => {
                let name = pick_program(self.hwnd).and_then(|p| Some(p.rsplit('\\').next()?.to_string()));
                if let Some(name) = name.filter(|n| !self.cfg.clipboard_exclude.contains(n)) {
                    let mut all = self.cfg.clipboard_exclude.clone();
                    all.push(name);
                    self.change("clipboard_exclude", Setting::List(all));
                }
            }
            Command::RemoveExcluded(i) => {
                let mut all = self.cfg.clipboard_exclude.clone();
                if i < all.len() {
                    all.remove(i);
                    self.change("clipboard_exclude", Setting::List(all));
                }
            }
            Command::OpenFile => launch::edit(&settings::path()),
            Command::OpenReleases => launch::open(concat!(env!("CARGO_PKG_REPOSITORY"), "/releases")),
            Command::AskErase | Command::KeepRecords => {
                self.extra.asking = command == Command::AskErase;
                self.rebuild();
            }
            Command::Erase => {
                erase_records();
                (self.extra.asking, self.extra.erased) = (false, true);
                self.rebuild();
            }
        }
    }

    fn key(&mut self, key: VIRTUAL_KEY) {
        let shift = is_down(VK_SHIFT);
        match key {
            VK_TAB => {
                self.write_slider();
                // The first press only shows where the focus is.
                if self.by_keys {
                    self.focus = form::next_focus(&self.items, self.focus, shift);
                }
            }
            VK_UP | VK_LEFT => self.arrow(false, key == VK_UP),
            VK_DOWN | VK_RIGHT => self.arrow(true, key == VK_DOWN),
            VK_PRIOR => self.scroll_by(-form::HEIGHT * 0.8),
            VK_NEXT => self.scroll_by(form::HEIGHT * 0.8),
            VK_SPACE | VK_RETURN => match self.focus {
                Focus::Sections => self.focus = form::next_focus(&self.items, self.focus, false),
                Focus::Part(item, part) => {
                    if !matches!(self.control(item), Some(Control::Choice { .. } | Control::Slider { .. })) {
                        self.activate(item, part);
                    }
                }
            },
            VK_ESCAPE if self.extra.asking => self.command(Command::KeepRecords),
            _ => return,
        }
        self.by_keys = true;
        self.dirty = true;
        if let Focus::Part(item, _) = self.focus
            && ![VK_PRIOR, VK_NEXT].contains(&key)
        {
            self.scroll = form::scroll_to(&self.placed, item, self.scroll);
        }
    }

    /// Arrows change the value under the focus. `vertical` ones scroll elsewhere.
    fn arrow(&mut self, forward: bool, vertical: bool) {
        let Focus::Part(item, _) = self.focus else {
            let last = pages::sections().len() - 1;
            let next = if forward { (self.section + 1).min(last) } else { self.section.saturating_sub(1) };
            if vertical {
                self.show(next);
            }
            return;
        };
        match self.control(item) {
            Some(Control::Choice { options, selected, .. }) => {
                let next = match selected {
                    None => 0,
                    Some(i) if forward => (i + 1).min(options.len() - 1),
                    Some(i) => i.saturating_sub(1),
                };
                self.activate(item, next);
            }
            Some(&Control::Slider { value, min, max, step, .. }) => {
                // Up makes a number bigger.
                let more = forward != vertical;
                self.sliding = Some((item, form::step_value(value, more, min, max, step)));
                self.rebuild();
            }
            _ if vertical => self.scroll_by(if forward { 54.0 } else { -54.0 }),
            _ => {}
        }
    }

    /// Takes the next keys as the new shortcut.
    fn record(&mut self, key: VIRTUAL_KEY) {
        let Some(setting) = self.extra.recording else { return };
        let mut text = held_modifiers();
        match key {
            VK_ESCAPE => {}
            VK_DELETE | VK_BACK if text.is_empty() => {
                self.end_recording();
                return self.change(setting, Setting::Text(String::new()));
            }
            VK_CONTROL | VK_MENU | VK_SHIFT | VK_LWIN | VK_RWIN => {
                self.extra.held = text;
                self.extra.hint = "";
                return self.rebuild();
            }
            _ => {
                self.extra.held.clear();
                let name = key_name(key.0).unwrap_or_default();
                text.push_str(&name);
                let Some(hotkey) = parse_hotkey(&text) else {
                    self.extra.hint = if name.is_empty() {
                        t("This key cannot be used", "Bu tuş kullanılamaz")
                    } else {
                        t("Hold Ctrl, Alt, Shift or Win too", "Ctrl, Alt, Shift veya Win ile birlikte bas")
                    };
                    return self.rebuild();
                };
                let modifiers = tray::modifiers(&hotkey);
                let free = unsafe { RegisterHotKey(None, HOTKEY_TEST, modifiers, hotkey.key as u32) }.is_ok();
                if free {
                    let _ = unsafe { UnregisterHotKey(None, HOTKEY_TEST) };
                    self.end_recording();
                    return self.change(setting, Setting::Text(text));
                }
                // The island itself has the old one.
                let old = if setting == "hotkey" { &self.cfg.hotkey } else { &self.cfg.mic_hotkey };
                if parse_hotkey(old) != Some(hotkey) {
                    self.extra.busy_keys = Some((setting, text));
                }
            }
        }
        self.end_recording();
    }

    /// A shortcut of another app does not arrive here: only its modifiers do.
    fn released(&mut self) {
        let held = held_modifiers();
        if held.is_empty() && !self.extra.held.is_empty() {
            self.extra.hint = t("No key came. Another app may use this shortcut", "Tuş gelmedi. Bu kısayolu başka bir uygulama kullanıyor olabilir");
        }
        if held != self.extra.held {
            self.extra.held = if self.extra.held.is_empty() { String::new() } else { held };
            self.rebuild();
        }
    }

    fn end_recording(&mut self) {
        self.extra.recording = None;
        self.extra.held.clear();
        self.extra.hint = "";
        self.rebuild();
    }
}

/// "Ctrl+Alt+", or nothing.
fn held_modifiers() -> String {
    let mut text = String::new();
    for (modifier, word) in [(VK_CONTROL, "Ctrl+"), (VK_MENU, "Alt+"), (VK_SHIFT, "Shift+"), (VK_LWIN, "Win+"), (VK_RWIN, "Win+")] {
        if is_down(modifier) && !text.contains(word) {
            text.push_str(word);
        }
    }
    text
}

fn is_down(key: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(key.0 as i32) < 0 }
}

/// The island has the store open, so it does the work. Without it the files go here.
fn erase_records() {
    let island = unsafe { FindWindowW(w!("Adaland"), None) };
    let asked = island.is_ok_and(|w| unsafe { PostMessageW(Some(w), window::WM_ERASE, WPARAM(0), LPARAM(0)) }.is_ok());
    if !asked {
        store::erase_all();
    }
}

fn pick_program(owner: HWND) -> Option<String> {
    unsafe {
        let dialog: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).ok()?;
        let name = HSTRING::from(t("Programs", "Programlar"));
        let filter = COMDLG_FILTERSPEC { pszName: PCWSTR(name.as_ptr()), pszSpec: w!("*.exe;*.lnk") };
        let _ = dialog.SetFileTypes(&[filter]);
        // A shortcut stays a shortcut: it can have its own options.
        let _ = dialog.SetOptions(FOS_FORCEFILESYSTEM | FOS_FILEMUSTEXIST | FOS_NODEREFERENCELINKS);
        dialog.Show(Some(owner)).ok()?;
        let path = dialog.GetResult().ok()?.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
        let text = path.to_string().ok();
        CoTaskMemFree(Some(path.0 as *const _));
        text
    }
}

/// Every section as a picture, for `--shots`.
#[cfg(debug_assertions)]
pub fn shots(folder: &std::path::Path) -> Result<()> {
    use adaland_core::config::Theme;

    let (ctx, target) = crate::shots::canvas(form::WIDTH, form::HEIGHT)?;
    let view = View::new(&ctx)?;
    for (theme, name) in [(Theme::Dark, "dark"), (Theme::Light, "light")] {
        let cfg = Config {
            theme,
            accent: if theme == Theme::Light { Some([0x6C, 0xCB, 0x5F]) } else { None },
            quick_launch: vec![r"C:\Windows\notepad.exe".into()],
            clipboard: true,
            clipboard_exclude: vec!["keepassxc.exe".into()],
            ..Config::default()
        };
        for section in 0..pages::sections().len() {
            let extra = Extra {
                monitors: 2,
                recording: (theme == Theme::Light).then_some("hotkey"),
                asking: theme == Theme::Light,
                busy_keys: Some(("mic_hotkey", "Ctrl+Alt+A".into())),
                ..Extra::default()
            };
            let items = pages::items(section, &cfg, &extra);
            let placed = form::place(&items, &view);
            let (end, focus) = (form::scroll_range(&placed), form::next_focus(&items, Focus::Part(1, 0), false));
            for (part, scroll) in [("", 0.0), ("-end", end)].into_iter().take(if end > 0.0 { 2 } else { 1 }) {
                let page = Page {
                    section,
                    items: &items,
                    placed: &placed,
                    scroll,
                    hover: Some(Hit::Part(3, 1)),
                    pressed: None,
                    focus: Some(focus),
                    alert: if section == 6 { "Ayar dosyasında hata var. Önce düzelt: Hakkında, Dosyayı aç." } else { "" },
                };
                unsafe { ctx.BeginDraw() };
                view.draw(&page, &theme::palette(&cfg));
                unsafe { ctx.EndDraw(None, None)? };
                crate::shots::save(&ctx, &target, &folder.join(format!("settings-{section}{part}-{name}.png")))?;
            }
        }
    }
    Ok(())
}
