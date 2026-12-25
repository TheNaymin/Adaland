//! One queue for everything the app reacts to. Window procedures and COM
//! callbacks only push here; the main loop handles the queue outside of them,
//! so a nested window message can never find the app half changed.

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};
use std::sync::atomic::{AtomicIsize, Ordering};

use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

use adaland_core::drives::UsbDisk;
use adaland_core::power::Reading;
use adaland_core::store::{Origin, Record};

use crate::clipboard::Copied;
use crate::input::VolumeKey;
use crate::model::{Cover, Headset, Pixels, Track, Volume};
use crate::shelf::Dropped;
use crate::store::Files;

pub const WM_WAKE: u32 = WM_APP;

pub enum Msg {
    /// The pointer messages after this one come from another window of ours.
    PointerOn(isize),
    /// Client position in physical pixels.
    PointerMove(i32, i32),
    PointerLeave,
    Down(i32, i32),
    Up(i32, i32),
    DoubleClick,
    /// Raw wheel delta; the pointer position is the last `PointerMove`.
    Wheel(i32),
    DisplayChanged,
    SettingsChanged,
    TimeChanged,
    /// The PC woke up.
    Resumed,
    Power(Reading),
    /// A media key was pressed or released, not known which.
    MediaKey,
    /// A volume key that Windows gave to us.
    VolumeKey(VolumeKey),
    ForegroundChanged,
    /// Tray icon: right click, left click or hotkey, Explorer restart.
    TrayMenu,
    ToggleHidden,
    TaskbarCreated,
    Quit,
    /// The mouse capture went to another window.
    CaptureLost,
    /// `None`: no media session.
    Track(Option<Track>),
    Cover(Option<Cover>),
    Volume(Volume),
    AudioDeviceChanged,
    /// The shortcut of the microphone.
    MicKey,
    MicChanged,
    MicDeviceChanged,
    /// Volumes with these letters came (`true`) or went.
    VolumesChanged(u32, bool),
    /// USB drives of now, and the letters that are new.
    Drives(Vec<UsbDisk>, u32),
    Ejected(UsbDisk, bool),
    /// A clean line from another program.
    Notify(String),
    /// Any sound endpoint: id, and whether it can play now.
    Endpoint(String, bool),
    Headset(Headset),
    /// Key of the headset and its battery level.
    HeadsetBattery(String, u8),
    SlotIcon(usize, Pixels),
    /// A quick launch target and its full name.
    SlotName(String, String),
    ClipboardChanged,
    EraseRecords,
    /// The content of this record is on the disk now.
    Stored(Arc<Files>, Record),
    /// The content of a drop cannot be used.
    NotStored,
    DropHover(bool),
    Dropped(Dropped),
    /// Path of a finished download.
    Downloaded(String),
    /// The files of these records are gone.
    Missing(Vec<(Origin, u32)>),
    /// The record with this id is on the clipboard, or not.
    Copied(Arc<Files>, u32, Copied),
}

static QUEUE: Mutex<VecDeque<Msg>> = Mutex::new(VecDeque::new());
static TARGET: AtomicIsize = AtomicIsize::new(0);

pub fn set_target(hwnd: HWND) {
    TARGET.store(hwnd.0 as isize, Ordering::Relaxed);
}

/// For the UI thread: the main loop reads the queue after every message anyway.
pub fn push(msg: Msg) {
    QUEUE.lock().unwrap().push_back(msg);
}

/// For other threads: also wakes the main loop.
pub fn post(msg: Msg) {
    push(msg);
    let hwnd = HWND(TARGET.load(Ordering::Relaxed) as *mut _);
    let _ = unsafe { PostMessageW(Some(hwnd), WM_WAKE, WPARAM(0), LPARAM(0)) };
}

pub fn pop() -> Option<Msg> {
    QUEUE.lock().unwrap().pop_front()
}
