//! Brings the window of a media player to the front.

use adaland_core::player::{Window, best};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::Storage::EnhancedStorage::PKEY_AppUserModel_ID;
use windows::Win32::Storage::Packaging::Appx::GetApplicationUserModelId;
use windows::Win32::System::Com::StructuredStorage::PropVariantToString;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR};

/// Must run right after a click on the island: Windows allows a change of the
/// active window only to the process that got the last input.
pub fn bring_to_front(source: &str) -> bool {
    let mut handles: Vec<HWND> = Vec::new();
    let _ = unsafe { EnumWindows(Some(collect), LPARAM(&mut handles as *mut _ as isize)) };
    let windows: Vec<Window> = handles.iter().map(|&h| describe(h)).collect();
    let Some(hwnd) = best(source, &windows).map(|i| handles[i]) else { return false };
    unsafe {
        if IsIconic(hwnd).as_bool() {
            let _ = ShowWindowAsync(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd).as_bool()
    }
}

/// Keeps the windows that the taskbar would show, front to back.
extern "system" fn collect(hwnd: HWND, list: LPARAM) -> BOOL {
    unsafe {
        let list = &mut *(list.0 as *mut Vec<HWND>);
        let style = WINDOW_EX_STYLE(GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32);
        let owned = GetWindow(hwnd, GW_OWNER).is_ok_and(|o| !o.is_invalid());
        // Windows keeps suspended Store apps as invisible "cloaked" windows.
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED, &mut cloaked as *mut u32 as *mut _, 4);
        let listed = !owned && !style.contains(WS_EX_TOOLWINDOW) && cloaked == 0;
        if IsWindowVisible(hwnd).as_bool() && listed && GetWindowTextLengthW(hwnd) > 0 {
            list.push(hwnd);
        }
        true.into()
    }
}

fn describe(hwnd: HWND) -> Window {
    let text = |buf: &[u16]| {
        let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        String::from_utf16_lossy(&buf[..len])
    };
    unsafe {
        let mut app_id = SHGetPropertyStoreForWindow::<IPropertyStore>(hwnd).ok().and_then(|store| {
            let mut buf = [0u16; 256];
            PropVariantToString(&store.GetValue(&PKEY_AppUserModel_ID).ok()?, &mut buf).ok()?;
            Some(text(&buf)).filter(|id| !id.is_empty())
        });
        let (mut pid, mut exe) = (0, String::new());
        GetWindowThreadProcessId(hwnd, Some(&mut pid));
        if let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) {
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            if QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(buf.as_mut_ptr()), &mut len).is_ok() {
                exe = text(&buf).rsplit('\\').next().unwrap_or_default().to_string();
            }
            if app_id.is_none() {
                let mut buf = [0u16; 256];
                let mut len = buf.len() as u32;
                let found = GetApplicationUserModelId(process, &mut len, Some(PWSTR(buf.as_mut_ptr())));
                app_id = (found == ERROR_SUCCESS).then(|| text(&buf));
            }
            let _ = CloseHandle(process);
        }
        Window { app_id, exe }
    }
}
