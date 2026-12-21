//! Details of a headphone that was connected or removed. Core Audio tells when;
//! the reads run on a short-lived thread because drivers can be slow.

use std::time::Duration;

use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Devices::FunctionDiscovery::PKEY_Device_FriendlyName;
use windows::Win32::Devices::Properties::*;
use windows::Win32::Foundation::{DEVPROPKEY, PROPERTYKEY};
use windows::Win32::Media::Audio::*;
use windows::Win32::System::Com::StructuredStorage::{PropVariantToGUID, PropVariantToString, PropVariantToUInt32};
use windows::Win32::System::Com::*;
use windows::core::{GUID, HSTRING, PCWSTR, Result};

use crate::messages::{Msg, post};
use crate::model::Headset;

/// Not documented by Microsoft. Windows Settings shows the same value.
const BLUETOOTH_BATTERY: DEVPROPKEY =
    DEVPROPKEY { fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5), pid: 2 };
const CONTAINER_ID: GUID = GUID::from_u128(0x8c7ed206_3f8a_4827_b3ab_ae9e1faefc6c);
/// A headset can report its battery some seconds after the sound works.
const BATTERY_DELAY: Duration = Duration::from_secs(3);

/// Answers with `Msg::Headset` when the endpoint is a headphone, and a second
/// time when the battery level arrives late.
pub fn read(endpoint: String, connected: bool) {
    std::thread::spawn(move || unsafe {
        if CoInitializeEx(None, COINIT_MULTITHREADED).is_err() {
            return;
        }
        if let Ok(Some((headset, container))) = details(&endpoint, connected) {
            let battery = container.filter(|_| connected).and_then(battery);
            let retry = container.filter(|_| connected && battery.is_none());
            post(Msg::Headset(Headset { battery, ..headset.clone() }));
            if let Some(container) = retry {
                std::thread::sleep(BATTERY_DELAY);
                if let Some(level) = self::battery(container) {
                    post(Msg::HeadsetBattery(headset.key, level));
                }
            }
        }
        CoUninitialize();
    });
}

/// `None` for speakers and monitors.
fn details(endpoint: &str, connected: bool) -> Result<Option<(Headset, Option<GUID>)>> {
    unsafe {
        let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        let store = devices.GetDevice(&HSTRING::from(endpoint))?.OpenPropertyStore(STGM_READ)?;
        let form = PropVariantToUInt32(&store.GetValue(&PKEY_AudioEndpoint_FormFactor)?)? as i32;
        if form != Headphones.0 && form != windows::Win32::Media::Audio::Headset.0 {
            return Ok(None);
        }
        let mut name = [0u16; 128];
        PropVariantToString(&store.GetValue(&PKEY_Device_FriendlyName)?, &mut name)?;
        let len = name.iter().position(|&c| c == 0).unwrap_or(name.len());
        let name = short_name(&String::from_utf16_lossy(&name[..len]));
        let container = store
            .GetValue(&PROPERTYKEY { fmtid: CONTAINER_ID, pid: 2 })
            .and_then(|v| PropVariantToGUID(&v))
            .ok()
            .filter(|id| *id != GUID::zeroed());
        // Stereo and hands-free endpoints of one headset share the container.
        let key = container.map_or_else(|| endpoint.to_string(), |id| format!("{id:?}"));
        Ok(Some((Headset { key, name, battery: None, connected }, container)))
    }
}

/// "Headphones (WH-1000XM4 Stereo)" -> "WH-1000XM4".
fn short_name(name: &str) -> String {
    let inner = name.split_once('(').and_then(|(_, rest)| rest.strip_suffix(')')).unwrap_or(name);
    let inner = inner.trim_end_matches(" Stereo").trim_end_matches(" Hands-Free AG Audio").trim();
    if inner.is_empty() { name.to_string() } else { inner.to_string() }
}

fn battery(container: GUID) -> Option<u8> {
    unsafe {
        let (filter, mut len) = (CM_GETIDLIST_FILTER_PRESENT, 0);
        if CM_Get_Device_ID_List_SizeW(&mut len, PCWSTR::null(), filter) != CR_SUCCESS {
            return None;
        }
        let mut ids = vec![0u16; len as usize];
        if CM_Get_Device_ID_ListW(PCWSTR::null(), &mut ids, filter) != CR_SUCCESS {
            return None;
        }
        ids.split(|&c| c == 0).filter(|id| !id.is_empty()).find_map(|id| {
            let id = HSTRING::from_wide(id);
            let mut node = 0;
            if CM_Locate_DevNodeW(&mut node, &id, CM_LOCATE_DEVNODE_NORMAL) != CR_SUCCESS {
                return None;
            }
            let level = property::<1>(node, &BLUETOOTH_BATTERY, DEVPROP_TYPE_BYTE)?[0];
            let owner = property::<16>(node, &DEVPKEY_Device_ContainerId, DEVPROP_TYPE_GUID)?;
            let owner = GUID {
                data1: u32::from_le_bytes([owner[0], owner[1], owner[2], owner[3]]),
                data2: u16::from_le_bytes([owner[4], owner[5]]),
                data3: u16::from_le_bytes([owner[6], owner[7]]),
                data4: [owner[8], owner[9], owner[10], owner[11], owner[12], owner[13], owner[14], owner[15]],
            };
            (owner == container && level <= 100).then_some(level)
        })
    }
}

fn property<const N: usize>(node: u32, key: &DEVPROPKEY, kind: DEVPROPTYPE) -> Option<[u8; N]> {
    let (mut found, mut data, mut size) = (DEVPROPTYPE(0), [0u8; N], N as u32);
    let read = unsafe { CM_Get_DevNode_PropertyW(node, key, &mut found, Some(data.as_mut_ptr()), &mut size, 0) };
    (read == CR_SUCCESS && found == kind && size as usize == N).then_some(data)
}

#[cfg(test)]
mod tests {
    use super::short_name;

    #[test]
    fn names() {
        assert_eq!(short_name("Headphones (WH-1000XM4 Stereo)"), "WH-1000XM4");
        assert_eq!(short_name("Kulaklık (Realtek(R) Audio)"), "Realtek(R) Audio");
        assert_eq!(short_name("Headset"), "Headset");
        assert_eq!(short_name("Odd ()"), "Odd ()");
    }
}
