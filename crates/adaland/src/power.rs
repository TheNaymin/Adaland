//! Power source, battery level and laptop brightness. Windows sends the current
//! value at registration and then every change.

use adaland_core::config::Config;
use adaland_core::power::Reading;
use windows::Win32::Foundation::{HANDLE, HWND, LPARAM};
use windows::Win32::System::Power::*;
use windows::Win32::System::SystemServices::*;
use windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_WINDOW_HANDLE;
use windows::core::GUID;

pub struct Watch(Vec<HPOWERNOTIFY>);

impl Watch {
    pub fn new(hwnd: HWND, cfg: &Config) -> Self {
        let mut wanted: Vec<GUID> = Vec::new();
        if cfg.power_flash && has_battery() {
            wanted.extend([GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING]);
        }
        if cfg.brightness_flash {
            wanted.push(GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS);
        }
        let register = |id: &GUID| unsafe {
            RegisterPowerSettingNotification(HANDLE(hwnd.0), id, DEVICE_NOTIFY_WINDOW_HANDLE).ok()
        };
        Self(wanted.iter().filter_map(register).collect())
    }
}

impl Drop for Watch {
    fn drop(&mut self) {
        for handle in self.0.drain(..) {
            let _ = unsafe { UnregisterPowerSettingNotification(handle) };
        }
    }
}

fn has_battery() -> bool {
    const NO_BATTERY: u8 = 128;
    const UNKNOWN: u8 = 255;
    let mut status = SYSTEM_POWER_STATUS::default();
    let read = unsafe { GetSystemPowerStatus(&mut status) }.is_ok();
    read && status.BatteryFlag != UNKNOWN && status.BatteryFlag & NO_BATTERY == 0
}

/// Reads the data of a `PBT_POWERSETTINGCHANGE` message.
pub fn reading(lp: LPARAM) -> Option<Reading> {
    // Windows owns the data and it is valid only during the message.
    let setting = unsafe { (lp.0 as *const POWERBROADCAST_SETTING).as_ref() }?;
    if setting.DataLength != 4 {
        return None;
    }
    let value = unsafe { (setting.Data.as_ptr() as *const u32).read_unaligned() };
    let percent = value.min(100) as u8;
    match setting.PowerSetting {
        GUID_ACDC_POWER_SOURCE => Some(Reading::OnAc(value == 0)),
        GUID_BATTERY_PERCENTAGE_REMAINING => Some(Reading::Battery(percent)),
        GUID_VIDEO_CURRENT_MONITOR_BRIGHTNESS => Some(Reading::Brightness(percent)),
        _ => None,
    }
}
