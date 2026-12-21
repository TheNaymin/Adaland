//! Wall clock text and the time source of all deadlines.

use windows::Win32::Foundation::SYSTEMTIME;
use windows::Win32::Globalization::*;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::core::PCWSTR;

use crate::model::Model;
use crate::strings::strings;

/// Milliseconds since boot.
pub fn now_ms() -> u64 {
    unsafe { GetTickCount64() }
}

/// Wall clock, ms since 1970. The user can change it, so deadlines do not use it.
pub fn unix_ms() -> u64 {
    let since = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH);
    since.map_or(0, |d| d.as_millis() as u64)
}

/// Writes time and date into the model. Returns the delay to the next minute.
pub fn update(model: &mut Model) -> u64 {
    let t = unsafe { GetLocalTime() };
    let null = PCWSTR::null();
    model.time = read(|buf| unsafe { GetTimeFormatEx(null, TIME_NOSECONDS, Some(&t), null, buf) });
    model.short_date = date(&t, strings().short_date);
    model.long_date = date(&t, strings().long_date);
    60_000 - (t.wSecond as u64 * 1000 + t.wMilliseconds as u64).min(59_999)
}

fn date(t: &SYSTEMTIME, format: PCWSTR) -> String {
    let flags = ENUM_DATE_FORMATS_FLAGS(0);
    read(|buf| unsafe { GetDateFormatEx(strings().locale, flags, Some(t), format, buf, PCWSTR::null()) })
}

fn read(call: impl FnOnce(Option<&mut [u16]>) -> i32) -> String {
    let mut buf = [0u16; 64];
    // The length includes the final zero.
    let len = call(Some(&mut buf)).max(1) as usize - 1;
    String::from_utf16_lossy(&buf[..len])
}
