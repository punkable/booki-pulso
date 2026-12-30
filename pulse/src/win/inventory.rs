//! Query the MEDIA setup class, including disabled and non-present devices.
//! No registry changes, device installation or exposure of device identifiers.
use super::*;
use booki_pulse::cable::{Inventory, Pin, Route, properties_uri};
use wasapi::{DeviceEnumerator, Direction, Role};
use windows_sys::Win32::{
    Devices::DeviceAndDriverInstallation::*,
    Foundation::{ERROR_INVALID_DATA, ERROR_NO_MORE_ITEMS, GetLastError},
};

struct List(HDEVINFO);
impl Drop for List {
    fn drop(&mut self) {
        unsafe {
            SetupDiDestroyDeviceInfoList(self.0);
        }
    }
}
fn instances() -> Result<u32> {
    let raw =
        unsafe { SetupDiGetClassDevsW(&GUID_DEVCLASS_MEDIA, std::ptr::null(), null_mut(), 0) };
    if raw == -1 {
        return Err(Issue::Device);
    }
    let list = List(raw);
    let mut n = 0;
    let mut ids = [0u16; 4096];
    for i in 0..4096 {
        let mut info = SP_DEVINFO_DATA {
            cbSize: mem::size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        if unsafe { SetupDiEnumDeviceInfo(list.0, i, &mut info) } == 0 {
            return if unsafe { GetLastError() } == ERROR_NO_MORE_ITEMS {
                Ok(n)
            } else {
                Err(Issue::Device)
            };
        }
        let mut size = 0;
        if unsafe {
            SetupDiGetDeviceRegistryPropertyW(
                list.0,
                &info,
                SPDRP_HARDWAREID,
                null_mut(),
                ids.as_mut_ptr().cast(),
                mem::size_of_val(&ids) as u32,
                &mut size,
            )
        } == 0
        {
            if unsafe { GetLastError() } == ERROR_INVALID_DATA {
                continue;
            }
            return Err(Issue::Device);
        }
        let used = ids.get(..size as usize / 2).ok_or(Issue::Device)?;
        if used.split(|c| *c == 0).any(|id| {
            let s = String::from_utf16_lossy(id);
            s.rsplit('\\')
                .next()
                .is_some_and(|v| v.eq_ignore_ascii_case("VBAudioVACWDM"))
        }) {
            n += 1;
        }
    }
    Err(Issue::Device)
}
fn adapter(device: &wasapi::Device) -> Result<bool> {
    Ok(device
        .get_interface_friendlyname()
        .map_err(|_| Issue::Device)?
        .eq_ignore_ascii_case("VB-Audio Virtual Cable"))
}
pub(super) fn read(devices: &DeviceEnumerator) -> Result<Inventory> {
    let mut report = Inventory {
        instances: instances()?,
        ..Default::default()
    };
    for (direction, render) in [(Direction::Capture, false), (Direction::Render, true)] {
        let endpoints = devices
            .get_device_collection(direction)
            .map_err(|_| Issue::Device)?;
        for i in 0..endpoints.get_nbr_devices().map_err(|_| Issue::Device)? {
            let endpoint = endpoints
                .get_device_at_index(i)
                .map_err(|_| Issue::Device)?;
            if adapter(&endpoint)? {
                report.endpoint(pin(&endpoint, render));
            }
        }
        if report.instances > 0 {
            for role in [Role::Console, Role::Multimedia, Role::Communications] {
                let d = devices
                    .get_default_device_for_role(direction, role)
                    .map_err(|_| Issue::Device)?;
                report.default |= adapter(&d)?;
            }
        }
    }
    Ok(report)
}

pub(super) fn pin(device: &wasapi::Device, render: bool) -> Option<Pin> {
    if !adapter(device).ok()? {
        return None;
    }
    Pin::identify(
        render,
        &device.get_description().unwrap_or_default(),
        &device.get_friendlyname().ok()?,
    )
}

pub fn settings(mode: &str) -> Result<()> {
    use windows_sys::Win32::UI::{Shell::ShellExecuteW, WindowsAndMessaging::SW_SHOWNORMAL};
    let target = match mode {
        "mic" => Some(Pin::Mic),
        "send" => Some(Pin::Send),
        "extra" => Some(Pin::Extra),
        "list" => None,
        _ => return Err(Issue::Usage),
    };
    windows_core::init_mta().map_err(|_| Issue::Device)?;
    let mut uri = "ms-settings:sound-devices".to_owned();
    if let Some(target) = target {
        let devices = DeviceEnumerator::new().map_err(|_| Issue::Device)?;
        let report = read(&devices)?;
        if report.route() != Route::Ready {
            return Err(Issue::Device);
        }
        let render = target != Pin::Mic;
        let endpoints = devices
            .get_device_collection(if render {
                Direction::Render
            } else {
                Direction::Capture
            })
            .map_err(|_| Issue::Device)?;
        let mut found = None;
        for i in 0..endpoints.get_nbr_devices().map_err(|_| Issue::Device)? {
            let endpoint = endpoints
                .get_device_at_index(i)
                .map_err(|_| Issue::Device)?;
            if pin(&endpoint, render) == Some(target) {
                if found.is_some() {
                    return Err(Issue::Device);
                }
                found = Some(endpoint.get_id().map_err(|_| Issue::Device)?);
            }
        }
        if let Some(specific) = properties_uri(&found.ok_or(Issue::Device)?) {
            uri = specific;
        }
    }
    let uri: Vec<_> = uri.encode_utf16().chain(Some(0)).collect();
    let code = unsafe {
        ShellExecuteW(
            null_mut(),
            std::ptr::null(),
            uri.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    if code as isize <= 32 {
        return Err(Issue::Device);
    }
    println!("OPENED");
    Ok(())
}

#[cfg(feature = "live")]
pub(super) fn receiver_label() -> Option<String> {
    let devices = DeviceEnumerator::new().ok()?;
    let endpoints = devices.get_device_collection(Direction::Capture).ok()?;
    for i in 0..endpoints.get_nbr_devices().ok()? {
        let d = endpoints.get_device_at_index(i).ok()?;
        if pin(&d, false) == Some(Pin::Mic) {
            let label = d.get_friendlyname().ok()?;
            let label = label
                .strip_suffix(" (VB-Audio Virtual Cable)")
                .unwrap_or(&label);
            let clean = booki_pulse::inputs::label(label);
            if !clean.is_empty() {
                return Some(clean.chars().take(22).collect());
            }
        }
    }
    None
}
