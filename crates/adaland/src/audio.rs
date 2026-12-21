//! Master volume of the default output. Core Audio calls back on its own
//! threads; the callbacks only post messages.

use windows::Win32::Foundation::PROPERTYKEY;
use windows::Win32::Media::Audio::Endpoints::*;
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::*;
use windows::core::{PCWSTR, Result, implement};

use crate::messages::{Msg, post};
use crate::model::Volume;

/// Same step as the volume keys of Windows.
const STEP: f32 = 0.02;

#[implement(IAudioEndpointVolumeCallback)]
struct OnVolume;

impl IAudioEndpointVolumeCallback_Impl for OnVolume_Impl {
    fn OnNotify(&self, data: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> Result<()> {
        if let Some(d) = unsafe { data.as_ref() } {
            post(Msg::Volume(Volume { level: d.fMasterVolume, muted: d.bMuted.as_bool() }));
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct OnDevice;

impl IMMNotificationClient_Impl for OnDevice_Impl {
    fn OnDefaultDeviceChanged(&self, flow: EDataFlow, role: ERole, _: &PCWSTR) -> Result<()> {
        if flow == eRender && role == eConsole {
            post(Msg::AudioDeviceChanged);
        }
        Ok(())
    }

    fn OnDeviceStateChanged(&self, id: &PCWSTR, state: DEVICE_STATE) -> Result<()> {
        if let Ok(id) = unsafe { id.to_string() } {
            post(Msg::Endpoint(id, state == DEVICE_STATE_ACTIVE));
        }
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

pub struct Audio {
    devices: IMMDeviceEnumerator,
    /// Windows does not promise to keep the callback alive.
    _on_device: IMMNotificationClient,
    on_volume: IAudioEndpointVolumeCallback,
    output: Option<IAudioEndpointVolume>,
}

impl Audio {
    pub fn new() -> Result<Self> {
        unsafe {
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
            let on_device: IMMNotificationClient = OnDevice.into();
            devices.RegisterEndpointNotificationCallback(&on_device)?;
            let mut this = Self { devices, _on_device: on_device, on_volume: OnVolume.into(), output: None };
            this.rebind();
            Ok(this)
        }
    }

    /// Moves to the current default output. There may be none.
    pub fn rebind(&mut self) {
        unsafe {
            if let Some(old) = self.output.take() {
                let _ = old.UnregisterControlChangeNotify(&self.on_volume);
            }
            let device = self.devices.GetDefaultAudioEndpoint(eRender, eConsole);
            let output = device.and_then(|d| d.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None));
            self.output = output.ok().filter(|o| o.RegisterControlChangeNotify(&self.on_volume).is_ok());
        }
    }

    pub fn read(&self) -> Option<Volume> {
        let o = self.output.as_ref()?;
        unsafe { Some(Volume { level: o.GetMasterVolumeLevelScalar().ok()?, muted: o.GetMute().ok()?.as_bool() }) }
    }

    /// The new value comes back as `Msg::Volume`.
    pub fn change(&self, steps: i32) {
        let (Some(o), Some(v)) = (&self.output, self.read()) else { return };
        let level = (v.level + steps as f32 * STEP).clamp(0.0, 1.0);
        unsafe {
            let _ = o.SetMasterVolumeLevelScalar(level, std::ptr::null());
            if v.muted && steps > 0 {
                let _ = o.SetMute(false, std::ptr::null());
            }
        }
    }

    pub fn toggle_mute(&self) {
        let (Some(o), Some(v)) = (&self.output, self.read()) else { return };
        let _ = unsafe { o.SetMute(!v.muted, std::ptr::null()) };
    }
}
