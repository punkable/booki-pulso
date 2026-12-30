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
pub fn run(stop: &AtomicBool, status: &AtomicU32, picture: &Frames) -> Result<()> {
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
                let result = publish(stop, status, picture);
                let _ = camera.Stop();
                result
            } else {
                Err(Issue::Device)
            };
        let _ = camera.Shutdown();
        result
    }
}
struct Publisher(Option<Channel>);
impl Drop for Publisher {
    fn drop(&mut self) {
        if let Some(ch) = self.0.take() {
            ch.clear();
        }
    }
}
fn publish(stop: &AtomicBool, status: &AtomicU32, picture: &Frames) -> Result<()> {
    let mut link = Publisher(None);
    let mut previous = None;

    let mut output = Vec::new();
    status.store(1, Ordering::Release);
    while !stop.load(Ordering::Acquire) {
        if link.0.is_none() {
            link.0 = Channel::connect()
        }
        let receiver = link.0.as_ref().filter(|ch| ch.requested());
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
            if stop.load(Ordering::Acquire) {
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
