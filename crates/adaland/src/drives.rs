//! USB drives. Windows tells when a volume comes or goes; the questions to the
//! disk run on a short-lived thread. Nothing on a drive is ever opened by itself.

use adaland_core::drives::{UsbDisk, group, letters};
use windows::Win32::Devices::DeviceAndDriverInstallation::*;
use windows::Win32::Foundation::{CloseHandle, HANDLE, LPARAM, WPARAM};
use windows::Win32::Storage::FileSystem::*;
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Ioctl::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, Result};

use crate::messages::{Msg, post};

/// Volumes in a `WM_DEVICECHANGE`: mask, and whether they came. `None`: something else.
pub fn change(wp: WPARAM, lp: LPARAM) -> Option<(u32, bool)> {
    let came = match wp.0 as u32 {
        DBT_DEVICEARRIVAL => true,
        DBT_DEVICEREMOVECOMPLETE => false,
        _ => return None,
    };
    unsafe {
        let head = (lp.0 as *const DEV_BROADCAST_HDR).as_ref()?;
        if head.dbch_devicetype != DBT_DEVTYP_VOLUME || (head.dbch_size as usize) < size_of::<DEV_BROADCAST_VOLUME>() {
            return None;
        }
        let volume = &*(lp.0 as *const DEV_BROADCAST_VOLUME);
        Some((volume.dbcv_unitmask, came))
    }
}

/// Finds the USB drives of now and answers with `Msg::Drives`. `came`: letters that
/// the user has not seen yet.
pub fn scan(came: u32) {
    std::thread::spawn(move || post(Msg::Drives(usb_disks(), came)));
}

fn usb_disks() -> Vec<UsbDisk> {
    let usb = |letter| usb_number(letter).map(|number| (number, letter, label(letter)));
    group(letters(unsafe { GetLogicalDrives() }).filter_map(usb))
}

/// Answers of `GetDriveTypeW`.
const DRIVE_REMOVABLE: u32 = 2;
const DRIVE_FIXED: u32 = 3;

struct Volume(HANDLE);

impl Volume {
    /// For questions only: without the right to read or to write.
    fn open(path: &str) -> Result<Self> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        unsafe { CreateFileW(&HSTRING::from(path), 0, share, None, OPEN_EXISTING, Default::default(), None) }.map(Self)
    }

    fn ask<I, O: Default>(&self, code: u32, input: Option<&I>) -> Option<O> {
        let (mut out, mut len) = (O::default(), 0);
        let size = input.map_or(0, |_| size_of::<I>() as u32);
        let input = input.map(|i| i as *const I as *const _);
        let room = size_of::<O>() as u32;
        unsafe { DeviceIoControl(self.0, code, input, size, Some(&mut out as *mut O as *mut _), room, Some(&mut len), None) }.ok()?;
        (len >= room).then_some(out)
    }
}

impl Drop for Volume {
    fn drop(&mut self) {
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// Number of the disk with this volume, when it is a USB disk.
fn usb_number(letter: char) -> Option<u32> {
    let kind = unsafe { GetDriveTypeW(&HSTRING::from(format!("{letter}:\\"))) };
    // A stick is removable, a big USB disk is fixed. Network places are never asked.
    if ![DRIVE_REMOVABLE, DRIVE_FIXED].contains(&kind) {
        return None;
    }
    let volume = Volume::open(&format!(r"\\.\{letter}:")).ok()?;
    let query = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceProperty, QueryType: PropertyStandardQuery, ..Default::default() };
    let about: STORAGE_DEVICE_DESCRIPTOR = volume.ask(IOCTL_STORAGE_QUERY_PROPERTY, Some(&query))?;
    if about.BusType != BusTypeUsb {
        return None;
    }
    number(&volume)
}

fn number(volume: &Volume) -> Option<u32> {
    volume.ask::<(), STORAGE_DEVICE_NUMBER>(IOCTL_STORAGE_GET_DEVICE_NUMBER, None).map(|n| n.DeviceNumber)
}

fn label(letter: char) -> String {
    let mut name = [0u16; 64];
    let root = HSTRING::from(format!("{letter}:\\"));
    let read = unsafe { GetVolumeInformationW(&root, Some(&mut name), None, None, None, None) };
    let len = name.iter().position(|&c| c == 0).unwrap_or(0);
    if read.is_ok() { String::from_utf16_lossy(&name[..len]) } else { String::new() }
}

/// Asks Windows to eject the disk and answers with `Msg::Ejected`. Windows refuses
/// while a file on it is open; nothing is forced.
pub fn eject(disk: UsbDisk) {
    std::thread::spawn(move || {
        // The number can belong to another disk by now.
        let same = usb_disks().iter().any(|d| d.number == disk.number && d.letters == disk.letters);
        let done = same && disk_node(disk.number).is_some_and(eject_node);
        post(Msg::Ejected(disk, done));
    });
}

fn eject_node(disk: u32) -> bool {
    unsafe {
        // The disk is a part of the USB device. The device is what the user pulls out.
        let mut device = 0;
        if CM_Get_Parent(&mut device, disk, 0) != CR_SUCCESS {
            return false;
        }
        // With room for the reason Windows shows no window of its own.
        let (mut veto, mut reason) = (PNP_VETO_TYPE::default(), [0u16; 260]);
        let asked = CM_Request_Device_EjectW(device, Some(&mut veto), Some(&mut reason), 0);
        asked == CR_SUCCESS && veto == PNP_VetoTypeUnknown
    }
}

/// The device node of the disk with this number.
fn disk_node(number: u32) -> Option<u32> {
    unsafe {
        let class = GUID_DEVINTERFACE_DISK;
        let (filter, mut len) = (CM_GET_DEVICE_INTERFACE_LIST_PRESENT, 0);
        if CM_Get_Device_Interface_List_SizeW(&mut len, &class, PCWSTR::null(), filter) != CR_SUCCESS {
            return None;
        }
        let mut all = vec![0u16; len as usize];
        if CM_Get_Device_Interface_ListW(&class, PCWSTR::null(), &mut all, filter) != CR_SUCCESS {
            return None;
        }
        let path = all.split(|&c| c == 0).filter(|p| !p.is_empty()).map(String::from_utf16_lossy).find(|path| {
            Volume::open(path).ok().and_then(|disk| self::number(&disk)) == Some(number)
        })?;
        let (mut kind, mut id, mut size) = (Default::default(), [0u16; 256], 512);
        let key = &windows::Win32::Devices::Properties::DEVPKEY_Device_InstanceId;
        let out = Some(id.as_mut_ptr() as *mut u8);
        if CM_Get_Device_Interface_PropertyW(&HSTRING::from(path), key, &mut kind, out, &mut size, 0) != CR_SUCCESS {
            return None;
        }
        let mut node = 0;
        let found = CM_Locate_DevNodeW(&mut node, PCWSTR(id.as_ptr()), CM_LOCATE_DEVNODE_NORMAL) == CR_SUCCESS;
        found.then_some(node)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn asks_real_disks() {
        // The system disk answers every question, and it is not a USB disk of this test.
        let volume = Volume::open(r"\\.\C:").unwrap();
        let number = number(&volume).unwrap();
        assert!(disk_node(number).is_some());
        assert!(!usb_disks().iter().any(|d| d.letters.is_empty()));
        assert_eq!(disk_node(9999), None);
    }

    #[test]
    fn reads_only_volume_messages() {
        let mut v = DEV_BROADCAST_VOLUME {
            dbcv_size: size_of::<DEV_BROADCAST_VOLUME>() as u32,
            dbcv_devicetype: DBT_DEVTYP_VOLUME.0,
            dbcv_unitmask: 0b1_0000,
            ..Default::default()
        };
        let read = |v: &DEV_BROADCAST_VOLUME, event: u32| change(WPARAM(event as usize), LPARAM(v as *const _ as isize));
        assert_eq!(read(&v, DBT_DEVICEARRIVAL), Some((0b1_0000, true)));
        assert_eq!(read(&v, DBT_DEVICEREMOVECOMPLETE), Some((0b1_0000, false)));
        assert_eq!(read(&v, 7), None);
        assert_eq!(change(WPARAM(DBT_DEVICEARRIVAL as usize), LPARAM(0)), None);
        v.dbcv_devicetype = DBT_DEVTYP_PORT.0;
        assert_eq!(read(&v, DBT_DEVICEARRIVAL), None);
    }
}
