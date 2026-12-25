//! Volume keys. Two ways, both off when their setting is off:
//! raw input tells that a media key was pressed, hotkeys take the keys over.

use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;

/// Hotkey id of "show or hide"; the next three are the volume keys.
pub const HOTKEY_TOGGLE: i32 = 1;
pub const HOTKEY_MIC: i32 = 5;
const VOLUME_KEYS: [(i32, VIRTUAL_KEY, VolumeKey); 3] =
    [(2, VK_VOLUME_DOWN, VolumeKey::Down), (3, VK_VOLUME_UP, VolumeKey::Up), (4, VK_VOLUME_MUTE, VolumeKey::Mute)];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VolumeKey {
    Down,
    Up,
    Mute,
}

impl VolumeKey {
    pub fn from_hotkey(id: i32) -> Option<Self> {
        VOLUME_KEYS.iter().find(|k| k.0 == id).map(|k| k.2)
    }
}

/// Reports of the "consumer control" page: media keys only. Normal typing does
/// not wake the process.
pub fn watch_media_keys(hwnd: HWND, on: bool) -> bool {
    const CONSUMER_PAGE: u16 = 0x0C;
    const CONSUMER_CONTROL: u16 = 0x01;
    let (flags, target) = if on { (RIDEV_INPUTSINK, hwnd) } else { (RIDEV_REMOVE, HWND::default()) };
    let device = RAWINPUTDEVICE {
        usUsagePage: CONSUMER_PAGE,
        usUsage: CONSUMER_CONTROL,
        dwFlags: flags,
        hwndTarget: target,
    };
    unsafe { RegisterRawInputDevices(&[device], size_of::<RAWINPUTDEVICE>() as u32) }.is_ok()
}

/// Takes the volume keys, so Windows neither changes the volume nor shows its
/// own display. All three or none.
pub fn take_volume_keys(hwnd: HWND, on: bool) -> bool {
    let release = || {
        for (id, _, _) in VOLUME_KEYS {
            let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
        }
    };
    if !on {
        release();
        return true;
    }
    let taken = VOLUME_KEYS.iter().all(|&(id, key, kind)| {
        // A held key repeats, but a held mute must not flicker.
        let modifiers = if kind == VolumeKey::Mute { MOD_NOREPEAT } else { HOT_KEY_MODIFIERS(0) };
        unsafe { RegisterHotKey(Some(hwnd), id, modifiers, key.0 as u32) }.is_ok()
    });
    if !taken {
        release();
    }
    taken
}
