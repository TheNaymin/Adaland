#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod audio;
mod awake;
mod clipboard;
mod clock;
mod crash;
mod crypto;
#[cfg(debug_assertions)]
mod demo;
mod downloads;
mod draw;
mod drives;
mod fullscreen;
mod headset;
mod images;
mod input;
mod launch;
mod media;
mod messages;
mod mic;
mod mixer;
mod model;
mod notify;
mod player;
mod power;
mod render;
mod screens;
mod settings;
mod settings_ui;
#[cfg(debug_assertions)]
mod shots;
mod shelf;
mod store;
mod strings;
mod theme;
mod tray;
mod view;
mod window;

use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW};
use windows::core::{HSTRING, Result, w};

fn run() -> Result<()> {
    #[cfg(debug_assertions)]
    if let Some(folder) = std::env::args().skip_while(|a| a != "--shots").nth(1) {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        return shots::run(&folder);
    }
    let mut args = std::env::args().skip_while(|a| a != "--settings");
    if args.next().is_some() {
        return settings_ui::run(args.next().and_then(|a| a.parse().ok()).unwrap_or(0));
    }
    unsafe {
        // The handle lives as long as the process: a second start ends here.
        let _instance = CreateMutexW(None, false, w!(r"Local\Adaland"))?;
        if GetLastError() == ERROR_ALREADY_EXISTS {
            return Ok(());
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2)?;
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()?;
    }
    let app = app::App::new()?;
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--demo") {
        demo::start();
    }
    app.run()
}

fn main() {
    crash::install();
    let mut args = std::env::args().skip(1);
    if args.next().as_deref() == Some("--notify") {
        // For scripts: no window, only an exit code.
        std::process::exit(notify::send(&args.collect::<Vec<_>>().join(" ")));
    }
    #[cfg(debug_assertions)]
    if std::env::args().any(|a| a == "--crash") {
        panic!("secret text that must not reach the file");
    }
    if let Err(e) = run() {
        unsafe { MessageBoxW(None, &HSTRING::from(e.to_string()), w!("Adaland"), MB_ICONERROR) };
        std::process::exit(1);
    }
}
