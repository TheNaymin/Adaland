//! Volume of every program that has sound on the default output. The sound objects
//! exist only while the mixer is on the screen. There is no listener: a change from
//! outside shows when the mixer opens again.

use adaland_core::layout::MAX_APPS;
use windows::Win32::Foundation::{CloseHandle, S_OK};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::Win32::System::Threading::*;
use windows::core::{Interface, PWSTR, Result};

use crate::launch;
use crate::model::{AppVolume, Volume};
use crate::strings::strings;

/// Same step as the volume of Windows in this app.
const STEP: f32 = 0.02;

/// All sound sessions of one program file. A browser has many.
struct App {
    /// `None`: the sounds of Windows itself.
    path: Option<String>,
    active: bool,
    sessions: Vec<ISimpleAudioVolume>,
}

pub struct Mixer(Vec<App>);

impl Mixer {
    pub fn open() -> Result<Self> {
        let mut apps: Vec<App> = Vec::new();
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let output = devices.GetDefaultAudioEndpoint(eRender, eConsole)?;
            let sessions = output.Activate::<IAudioSessionManager2>(CLSCTX_ALL, None)?.GetSessionEnumerator()?;
            for i in 0..sessions.GetCount()? {
                let Ok(session) = sessions.GetSession(i).and_then(|s| s.cast::<IAudioSessionControl2>()) else { continue };
                let state = session.GetState().unwrap_or(AudioSessionStateExpired);
                if state == AudioSessionStateExpired {
                    continue;
                }
                let is_windows = session.IsSystemSoundsSession() == S_OK;
                let path = if is_windows { None } else { session.GetProcessId().ok().and_then(program) };
                if path.is_none() && !is_windows {
                    continue;
                }
                let Ok(volume) = session.cast::<ISimpleAudioVolume>() else { continue };
                let active = state == AudioSessionStateActive;
                match apps.iter_mut().find(|a| a.path == path) {
                    Some(app) => {
                        app.active |= active;
                        app.sessions.push(volume);
                    }
                    None => apps.push(App { path, active, sessions: vec![volume] }),
                }
            }
        }
        // Who plays now comes first, the sounds of Windows last.
        apps.sort_by_key(|a| (a.path.is_none(), !a.active));
        apps.truncate(MAX_APPS);
        Ok(Self(apps))
    }

    /// Program files, for their full names.
    pub fn paths(&self) -> Vec<String> {
        self.0.iter().filter_map(|a| a.path.clone()).collect()
    }

    pub fn read(&self) -> Vec<AppVolume> {
        let one = |app: &App| {
            let name = app.path.as_deref().map_or_else(|| strings().system_sounds.to_string(), launch::name);
            AppVolume { path: app.path.clone().unwrap_or_default(), name, volume: app.volume() }
        };
        self.0.iter().map(one).collect()
    }

    /// Returns what Windows says afterwards.
    pub fn change(&self, index: usize, steps: i32) -> Option<Volume> {
        let app = self.0.get(index)?;
        let now = app.volume();
        let level = (now.level + steps as f32 * STEP).clamp(0.0, 1.0);
        for session in &app.sessions {
            let _ = unsafe { session.SetMasterVolume(level, std::ptr::null()) };
        }
        if now.muted && steps > 0 { app.mute(false) } else { Some(app.volume()) }
    }

    pub fn toggle_mute(&self, index: usize) -> Option<Volume> {
        let app = self.0.get(index)?;
        app.mute(!app.volume().muted)
    }
}

impl App {
    /// The loudest session. Muted only when all of them are.
    fn volume(&self) -> Volume {
        let mut all = Volume { level: 0.0, muted: true };
        for session in &self.sessions {
            unsafe {
                all.level = all.level.max(session.GetMasterVolume().unwrap_or(0.0));
                all.muted &= session.GetMute().is_ok_and(|m| m.as_bool());
            }
        }
        all
    }

    fn mute(&self, on: bool) -> Option<Volume> {
        for session in &self.sessions {
            let _ = unsafe { session.SetMute(on, std::ptr::null()) };
        }
        Some(self.volume())
    }
}

/// File of a running program.
fn program(id: u32) -> Option<String> {
    unsafe {
        let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id).ok()?;
        let (mut path, mut len) = ([0u16; 1024], 1024);
        let read = QueryFullProcessImageNameW(process, PROCESS_NAME_WIN32, PWSTR(path.as_mut_ptr()), &mut len);
        let _ = CloseHandle(process);
        read.ok()?;
        Some(String::from_utf16_lossy(&path[..len as usize]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_this_pc() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        // A build server has no sound device.
        let Ok(mixer) = Mixer::open() else { return };
        let all = mixer.read();
        assert!(all.len() <= MAX_APPS);
        assert!(all.iter().all(|a| !a.name.is_empty() && (0.0..=1.0).contains(&a.volume.level)));
        let mut paths = mixer.paths();
        paths.sort();
        paths.dedup();
        assert_eq!(paths.len(), mixer.paths().len(), "one row per program");
        assert_eq!(mixer.change(99, 1), None);
    }

    /// Changes the volume of one program for a moment: `cargo test -- --ignored changes_and_goes_back`.
    #[test]
    #[ignore = "changes the volume of a program on this PC for a moment"]
    fn changes_and_goes_back() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mixer = Mixer::open().unwrap();
        let Some(index) = mixer.read().iter().position(|a| a.volume.level > 0.1) else { return };
        let app = &mixer.0[index];
        let state = |s: &ISimpleAudioVolume| unsafe { (s.GetMasterVolume().unwrap(), s.GetMute().unwrap()) };
        let before: Vec<_> = app.sessions.iter().map(state).collect();
        let old = app.volume();
        let quieter = mixer.change(index, -2);
        let switched = mixer.toggle_mute(index);
        for (session, (level, muted)) in app.sessions.iter().zip(&before) {
            unsafe {
                session.SetMasterVolume(*level, std::ptr::null()).unwrap();
                session.SetMute(muted.as_bool(), std::ptr::null()).unwrap();
            }
        }
        assert_eq!(app.sessions.iter().map(state).collect::<Vec<_>>(), before);
        assert!((old.level - quieter.unwrap().level - 0.04).abs() < 0.001);
        assert_eq!(switched.unwrap().muted, !old.muted);
    }

    #[test]
    fn finds_a_program() {
        let own = std::env::current_exe().unwrap();
        assert_eq!(program(std::process::id()).as_deref(), own.to_str());
        assert_eq!(program(0), None);
    }
}
