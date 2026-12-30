//! Session lifetime means stopping Pulse also withdraws the device.
use super::{Issue, Result, camera::Apartment, panel::Frames};
use pulse_wire::{
    MAX_AGE, SIZE, SOURCE,
    channel::{Channel, now},
    convert,
};
use std::{
    sync::atomic::{AtomicBool, AtomicU32, Ordering},
    thread,
    time::Duration,
};
use windows::{
    Win32::Media::MediaFoundation::*,
    core::{HSTRING, w},
};
use windows_sys::Win32::{Foundation::*, System::Threading::CreateMutexW};
struct Session(HANDLE);
impl Drop for Session {
    fn drop(&mut self) {
        unsafe {
            let _ = MFShutdown();
            CloseHandle(self.0);
        }
    }
}
pub fn run(
    stop: &AtomicBool,
    status: &AtomicU32,
    picture: &Frames,
    rate: &AtomicU32,
) -> Result<()> {
    let _apt = Apartment::enter()?;
    if !super::camera_install::installed() {
        return Err(Issue::NotInstalled);
    }
    unsafe {
        let handle = CreateMutexW(
            std::ptr::null(),
            0,
            w!("Local\\Booki.Pulse.Publish.7CBB182B").as_ptr(),
        );
        if handle.is_null() {
            return Err(Issue::Device);
        }
        if GetLastError() == ERROR_ALREADY_EXISTS || MFStartup(MF_VERSION, MFSTARTUP_FULL).is_err()
        {
            CloseHandle(handle);
            return Err(Issue::Device);
        }
        let _session = Session(handle);
        let source = HSTRING::from(SOURCE);
        let camera = MFCreateVirtualCamera(
            MFVirtualCameraType_SoftwareCameraSource,
            MFVirtualCameraLifetime_Session,
            MFVirtualCameraAccess_CurrentUser,
            w!("Pulse"),
            &source,
            None,
        )
        .map_err(|_| Issue::Device)?;
        let result =
            if !stop.load(Ordering::Acquire) && camera.Start(None::<&IMFAsyncCallback>).is_ok() {
                // Query by the exact interface ID, never by a localized name.
                // Do not persist IDs or activate a physical camera here.
                let id = symbolic_link(&camera);
                let result = publish(stop, status, picture, rate, id.as_deref());
                let _ = camera.Stop();
                result
            } else {
                Err(Issue::Device)
            };
        let _ = camera.Shutdown();
        result
    }
}
fn symbolic_link(camera: &IMFVirtualCamera) -> Option<String> {
    unsafe {
        let key = &MF_DEVSOURCE_ATTRIBUTE_SOURCE_TYPE_VIDCAP_SYMBOLIC_LINK;
        let len = camera.GetStringLength(key).ok()? as usize;
        if !(1..=4096).contains(&len) {
            return None;
        }
        let mut wide = vec![0; len + 1];
        camera.GetString(key, &mut wide, None).ok()?;
        String::from_utf16(&wide[..len]).ok()
    }
}
fn visible(id: &str) -> bool {
    use windows::Devices::Enumeration::{DeviceClass, DeviceInformation};
    let Ok(all) = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)
        .and_then(|job| job.join())
    else {
        return false;
    };
    (0..all.Size().unwrap_or_default().min(128)).any(|i| {
        all.GetAt(i)
            .and_then(|d| d.Id())
            .is_ok_and(|candidate| candidate.to_string().eq_ignore_ascii_case(id))
    })
}
struct Publisher(Option<Channel>);
impl Drop for Publisher {
    fn drop(&mut self) {
        if let Some(ch) = self.0.take() {
            ch.clear();
        }
    }
}
fn publish(
    stop: &AtomicBool,
    status: &AtomicU32,
    picture: &Frames,
    rate: &AtomicU32,
    id: Option<&str>,
) -> Result<()> {
    let mut attempts = 0;
    let mut link = Publisher(None);
    let mut previous = None;

    let mut output = Vec::new();
    while !stop.load(Ordering::Acquire) {
        if link.0.is_none() {
            link.0 = Channel::connect();
            if let Some(ch) = link.0.as_ref() {
                ch.clear();
            }
        }
        // Preparing is a separate action. Even an active reader may not
        // request frames or resume a hidden physical camera until consent.
        let consent = picture.consent.load(Ordering::Acquire);
        if !consent && attempts < 5 && !picture.listed.load(Ordering::Acquire) {
            attempts += 1;
            picture
                .listed
                .store(id.is_some_and(visible), Ordering::Release);
        }
        let request = link.0.as_ref().filter(|ch| ch.requested());
        let delivery =
            booki_pulse::demand::delivery_rate(consent, request.map(Channel::receiver_rate));
        let receiver = request.filter(|_| delivery.is_some());
        rate.store(delivery.unwrap_or(0), Ordering::Release);
        status.store(if receiver.is_some() { 2 } else { 1 }, Ordering::Release);
        if let Some(channel) = receiver {
            // Wait for the next processed frame. The timeout bounds stop
            // latency and lets us detect when a receiver goes away.
            let frame = {
                let guard = picture.latest.lock().map_err(|_| Issue::Processing)?;
                let (latest, timeout) = picture
                    .changed
                    .wait_timeout_while(guard, Duration::from_millis(70), |p| {
                        !stop.load(Ordering::Acquire)
                            && (p.pixels.is_empty()
                                || previous == Some(p.updated)
                                || p.updated.elapsed() >= Duration::from_millis(MAX_AGE))
                    })
                    .map_err(|_| Issue::Processing)?;
                if stop.load(Ordering::Acquire) {
                    break;
                }
                if timeout.timed_out() || !channel.requested() {
                    continue;
                }
                latest.clone()
            };
            let updated = frame.updated;
            let (w, h) = (frame.w, frame.h);
            output.resize(SIZE, 0);
            if !convert(&frame.pixels, w as usize, h as usize, &mut output) {
                return Err(Issue::Processing);
            }
            if stop.load(Ordering::Acquire) || !picture.consent.load(Ordering::Acquire) {
                break;
            }
            let timestamp = now().saturating_sub(updated.elapsed().as_millis() as u64);
            if channel.publish(&output, timestamp) {
                previous = Some(updated);
            } else {
                thread::sleep(Duration::from_millis(10));
            }
            continue;
        } else if previous.take().is_some()
            && let Some(channel) = link.0.as_ref()
        {
            channel.clear();
            output = Vec::new();
        }
        thread::sleep(Duration::from_millis(150));
    }
    Ok(())
}
