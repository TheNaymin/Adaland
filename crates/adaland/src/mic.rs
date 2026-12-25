//! Mute state of the microphones. Exists only while the shortcut is set. It never
//! records: it reads and changes one switch of the sound settings.

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::{PCWSTR, Result, implement};

use crate::messages::{Msg, post};

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume;

impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, _: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        post(Msg::MicChanged);
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct OnDevice;

impl IMMNotificationClient_Impl for OnDevice_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eCapture && role != eMultimedia {
            post(Msg::MicDeviceChanged);
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, _: &PCWSTR, _: DEVICE_STATE) -> Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _: &PCWSTR) -> Result<()> {
        Ok(())
    }

    fn OnPropertyValueChanged(&self, _: &PCWSTR, _: &PROPERTYKEY) -> Result<()> {
        Ok(())
    }
}

pub struct Mic {
    devices: IMMDeviceEnumerator,
    on_device: IMMNotificationClient,
    on_volume: IAudioEndpointVolumeCallback,
    /// The default device and the default device for calls. Often it is the same one.
    inputs: Vec<IAudioEndpointVolume>,
}

impl Mic {
    pub fn new() -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let on_device: IMMNotificationClient = OnDevice.into();
            devices.RegisterEndpointNotificationCallback(&on_device)?;
            let mut this = Self { devices, on_device, on_volume: OnVolume.into(), inputs: Vec::new() };
            this.rebind();
            Ok(this)
        }
    }

    /// Moves to the current default devices. There may be none.
    pub fn rebind(&mut self) {
        self.release();
        let mut ids = Vec::new();
        for role in [eConsole, eCommunications] {
            let _ = self.bind(role, &mut ids);
        }
    }

    fn bind(&mut self, role: ERole, ids: &mut Vec<String>) -> Result<()> {
        unsafe {
            let device = self.devices.GetDefaultAudioEndpoint(eCapture, role)?;
            let id = device.GetId()?;
            let text = id.to_string().unwrap_or_default();
            CoTaskMemFree(Some(id.0 as *const _));
            if ids.contains(&text) {
                return Ok(());
            }
            let input: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None)?;
            input.RegisterControlChangeNotify(&self.on_volume)?;
            ids.push(text);
            self.inputs.push(input);
        }
        Ok(())
    }

    /// `true` only when no microphone can hear the user. `None`: there is no
    /// microphone, or Windows does not tell.
    pub fn muted(&self) -> Option<bool> {
        if self.inputs.is_empty() {
            return None;
        }
        let mut all = true;
        for input in &self.inputs {
            all &= unsafe { input.GetMute() }.ok()?.as_bool();
        }
        Some(all)
    }

    /// Returns what the devices say afterwards, not what was asked.
    pub fn toggle(&self) -> Option<bool> {
        let on = !self.muted()?;
        for input in &self.inputs {
            let _ = unsafe { input.SetMute(on, std::ptr::null()) };
        }
        self.muted()
    }

    fn release(&mut self) {
        for input in self.inputs.drain(..) {
            let _ = unsafe { input.UnregisterControlChangeNotify(&self.on_volume) };
        }
    }
}

impl Drop for Mic {
    fn drop(&mut self) {
        self.release();
        let _ = unsafe { self.devices.UnregisterEndpointNotificationCallback(&self.on_device) };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_in_use(mic: &Mic) -> Result<bool> {
        for role in [eConsole, eCommunications] {
            unsafe {
                let device = mic.devices.GetDefaultAudioEndpoint(eCapture, role)?;
                let manager: IAudioSessionManager2 = device.Activate(CLSCTX_ALL, None)?;
                let sessions = manager.GetSessionEnumerator()?;
                for i in 0..sessions.GetCount()? {
                    if sessions.GetSession(i)?.GetState()? == AudioSessionStateActive {
                        return Ok(true);
                    }
                }
            }
        }
        Ok(false)
    }

    /// Changes the real microphone for a moment: `cargo test -- --ignored mutes_and_goes_back`.
    #[test]
    #[ignore = "changes the microphone of this PC for a moment"]
    fn mutes_and_goes_back() {
        let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        let mut mic = Mic::new().unwrap();
        let Some(before) = mic.muted() else { return };
        // Never in the middle of a call.
        assert!(!is_in_use(&mic).unwrap_or(true), "a program uses the microphone now");
        let changed = mic.toggle();
        mic.rebind();
        let seen = mic.muted();
        let back = mic.toggle();
        assert_eq!((changed, seen, back), (Some(!before), Some(!before), Some(before)));
    }
}
