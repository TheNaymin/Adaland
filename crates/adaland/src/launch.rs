//! Quick launch: starts apps and reads their icons. The shell can take long for
//! both, so each call runs on its own short-lived thread.

use std::path::Path;

use windows::Win32::Foundation::SIZE;
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::Storage::EnhancedStorage::PKEY_FileDescription;
use windows::Win32::System::Com::StructuredStorage::PropVariantToString;
use windows::Win32::System::Com::*;
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Shell::PropertiesSystem::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{BSTR, HSTRING, Interface, PCWSTR, Result, w};

use crate::messages::{Msg, post};
use crate::model::Pixels;

/// Text under the icon until `load_names` answers: file name without extension, or the host of a link.
pub fn name(target: &str) -> String {
    if let Some((_, rest)) = target.split_once("://") {
        return rest.split('/').next().unwrap_or(rest).trim_start_matches("www.").to_string();
    }
    Path::new(target).file_stem().map_or_else(|| target.to_string(), |s| s.to_string_lossy().into_owned())
}

/// The name that the program gives itself, for example "YouTube Music for Desktop"
/// for `ytmdesktop.exe`. Reads the file, so it can take long on a network drive.
pub fn full_name(target: &str) -> String {
    let own = || unsafe {
        let store: IPropertyStore = SHGetPropertyStoreFromParsingName(&HSTRING::from(target), None, GPS_DEFAULT).ok()?;
        let mut text = [0u16; 128];
        PropVariantToString(&store.GetValue(&PKEY_FileDescription).ok()?, &mut text).ok()?;
        let len = text.iter().position(|&c| c == 0).unwrap_or(text.len());
        Some(String::from_utf16_lossy(&text[..len]).trim().to_string()).filter(|n| !n.is_empty())
    };
    // A shortcut already has the name that the user knows.
    let is_program = target.to_lowercase().ends_with(".exe");
    is_program.then(own).flatten().unwrap_or_else(|| name(target))
}

/// Answers with one `Msg::SlotName` per target.
pub fn load_names(targets: &[String]) {
    if targets.is_empty() {
        return;
    }
    let targets = targets.to_vec();
    on_shell_thread(move || {
        for target in targets {
            let name = full_name(&target);
            post(Msg::SlotName(target, name));
        }
    });
}

fn on_shell_thread(work: impl FnOnce() + Send + 'static) {
    std::thread::spawn(|| unsafe {
        if CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).is_ok() {
            work();
            CoUninitialize();
        }
    });
}

/// Windows shows its own message when the target does not exist.
pub fn open(target: &str) {
    let target = target.to_string();
    on_shell_thread(move || {
        if execute_in_explorer(&target).is_err() {
            let _ = execute(&HSTRING::from(target), PCWSTR::null());
        }
    });
}

/// Explorer starts the program, not we. A child of Adaland would end together with
/// it when somebody ends the process tree, as the Task Manager can.
fn execute_in_explorer(target: &str) -> Result<()> {
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let (desktop, nothing) = (VARIANT::from(CSIDL_DESKTOP as i32), VARIANT::default());
        let mut hwnd = 0;
        let found = windows.FindWindowSW(&desktop, &nothing, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = found.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let background: IDispatch = browser.QueryActiveShellView()?.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = background.cast::<IShellFolderViewDual>()?.Application()?.cast()?;
        // The click was on our window, so we may pass the right to come to the front.
        let _ = AllowSetForegroundWindow(ASFW_ANY);
        let folder = Path::new(target).parent().filter(|p| p.is_absolute());
        let folder = folder.map_or_else(VARIANT::default, |p| VARIANT::from(p.to_string_lossy().as_ref()));
        shell.ShellExecute(&BSTR::from(target), &nothing, &folder, &nothing, &VARIANT::from(SW_SHOWNORMAL.0))
    }
}

/// Opens the settings page, or shows the open one.
pub fn settings(section: usize) {
    if let Ok(exe) = std::env::current_exe() {
        let _ = std::process::Command::new(exe).arg("--settings").arg(section.to_string()).spawn();
    }
}

/// Opens a text file in its editor. `.toml` has no default app on a clean Windows.
pub fn edit(path: &Path) {
    let path = path.to_path_buf();
    on_shell_thread(move || {
        let mut command = [0u16; 260];
        let mut len = command.len() as u32;
        let has_app = unsafe {
            let out = Some(windows::core::PWSTR(command.as_mut_ptr()));
            AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_COMMAND, w!(".toml"), w!("open"), out, &mut len).is_ok()
        };
        let quoted = HSTRING::from(format!("\"{}\"", path.display()));
        let _ = if has_app {
            execute(&HSTRING::from(path.as_path()), PCWSTR::null())
        } else {
            execute(&HSTRING::from("notepad.exe"), PCWSTR(quoted.as_ptr()))
        };
    });
}

fn execute(file: &HSTRING, parameters: PCWSTR) -> Result<()> {
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        // The thread ends right after this call.
        fMask: SEE_MASK_NOASYNC,
        lpFile: PCWSTR(file.as_ptr()),
        lpParameters: parameters,
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut info) }
}

/// Answers with one `Msg::SlotIcon` per readable icon.
pub fn load_icons(targets: &[String], px: u32) {
    let targets = targets.to_vec();
    on_shell_thread(move || {
        for (slot, target) in targets.iter().enumerate() {
            if let Ok(pixels) = icon(target, px) {
                post(Msg::SlotIcon(slot, pixels));
            }
        }
    });
}

pub fn icon(target: &str, px: u32) -> Result<Pixels> {
    unsafe {
        let item: IShellItemImageFactory = SHCreateItemFromParsingName(&HSTRING::from(target), None)?;
        let bitmap = item.GetImage(SIZE { cx: px as i32, cy: px as i32 }, SIIGBF_ICONONLY)?;
        let mut info = BITMAP::default();
        GetObjectW(bitmap.into(), size_of::<BITMAP>() as i32, Some(&mut info as *mut _ as *mut _));
        let (w, h) = (info.bmWidth, info.bmHeight);
        let mut header = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                biCompression: BI_RGB.0,
                ..Default::default()
            },
            ..Default::default()
        };
        let mut data = vec![0u8; (w * h * 4) as usize];
        let dc = CreateCompatibleDC(None);
        let out = Some(data.as_mut_ptr() as *mut _);
        let lines = GetDIBits(dc, bitmap, 0, h as u32, out, &mut header, DIB_RGB_COLORS);
        let _ = DeleteDC(dc);
        let _ = DeleteObject(bitmap.into());
        if lines == 0 {
            return Err(windows::core::Error::from_thread());
        }
        Ok(Pixels { w: w as u32, h: h as u32, data })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names() {
        assert_eq!(name(r"C:\Program Files\App\My App.exe"), "My App");
        assert_eq!(name("https://www.example.com/page?x=1"), "example.com");
        assert_eq!(name("notepad.exe"), "notepad");
    }

    #[test]
    fn a_program_has_its_own_name() {
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        let explorer = full_name(r"C:\Windows\explorer.exe");
        assert!(!explorer.is_empty() && explorer != "explorer", "{explorer}");
        assert_eq!(full_name(r"C:\missing\My App.exe"), "My App");
        assert_eq!(full_name(r"C:\missing\My App.lnk"), "My App");
        assert_eq!(full_name("https://www.example.com/a.exe"), "example.com");
    }
}
