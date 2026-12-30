//! The Windows Frame Server creates the mapping. Pulse can only open it.
//! The camera service and the account that enabled Pulse are the only readers.
use super::*;
use std::{
    ptr::null_mut,
    sync::atomic::{AtomicU64, Ordering},
};
use windows_sys::{
    Win32::{
        Foundation::*,
        Security::{Authorization::*, *},
        System::{Memory::*, Registry::*, SystemInformation::GetTickCount64, Threading::*},
    },
    core::w,
};
pub const KEY: &str =
    "SOFTWARE\\Classes\\CLSID\\{7CBB182B-547B-47A6-AADF-44DEE814669D}\\InprocServer32";
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
pub fn entry(value: &str) -> Option<String> {
    let mut buf = [0u16; 512];
    let mut bytes = 1024;
    if unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            wide(KEY).as_ptr(),
            wide(value).as_ptr(),
            RRF_RT_REG_SZ,
            null_mut(),
            buf.as_mut_ptr().cast(),
            &mut bytes,
        )
    } != 0
    {
        return None;
    }
    String::from_utf16(&buf[..buf.iter().position(|c| *c == 0)?]).ok()
}
pub fn user() -> Option<String> {
    unsafe {
        let mut token = null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) == 0 {
            return None;
        }
        let mut info = [0usize; 64];
        let mut n = 0;
        let ok = GetTokenInformation(
            token,
            TokenUser,
            info.as_mut_ptr().cast(),
            std::mem::size_of_val(&info) as u32,
            &mut n,
        );
        CloseHandle(token);
        if ok == 0 {
            return None;
        }
        let sid = (*(info.as_ptr().cast::<TOKEN_USER>())).User.Sid;
        let mut data = null_mut();
        if ConvertSidToStringSidW(sid, &mut data) == 0 {
            return None;
        }
        let mut len = 0;
        while *data.add(len) != 0 {
            len += 1;
        }
        let s = String::from_utf16(std::slice::from_raw_parts(data, len)).ok();
        LocalFree(data.cast());
        s
    }
}
pub fn now() -> u64 {
    unsafe { GetTickCount64() }
}
const NAME: *const u16 = w!("Global\\Booki.Pulse.Camera.7CBB182B.v2");
const HEADER: usize = 64;
const LENGTH: usize = 2 * SIZE + HEADER;
pub struct Channel {
    handle: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
}
// Mapping lifetime is owned by the handle. A non-blocking lock protects frame copies.
unsafe impl Send for Channel {}
unsafe impl Sync for Channel {}
fn service_owner(handle: HANDLE) -> bool {
    unsafe {
        let mut sd = PSECURITY_DESCRIPTOR::default();
        let mut sid = null_mut();
        if GetSecurityInfo(
            handle,
            SE_KERNEL_OBJECT,
            OWNER_SECURITY_INFORMATION,
            &mut sid,
            null_mut(),
            null_mut(),
            null_mut(),
            &mut sd,
        ) != 0
        {
            return false;
        }
        let ok = !sid.is_null()
            && (IsWellKnownSid(sid, WinLocalServiceSid) != 0
                || IsWellKnownSid(sid, WinLocalSystemSid) != 0);
        LocalFree(sd);
        ok
    }
}
impl Channel {
    pub fn service() -> Option<Self> {
        let sid = entry("PulseUser")?;
        if !sid.starts_with("S-1-") || !sid[4..].bytes().all(|c| c.is_ascii_digit() || c == b'-') {
            return None;
        }
        let acl = wide(&format!("D:P(A;;GA;;;SY)(A;;GA;;;LS)(A;;0x20006;;;{sid})"));
        unsafe {
            let mut sd = null_mut();
            if ConvertStringSecurityDescriptorToSecurityDescriptorW(
                acl.as_ptr(),
                SDDL_REVISION_1,
                &mut sd,
                null_mut(),
            ) == 0
            {
                return None;
            }
            let attr = SECURITY_ATTRIBUTES {
                nLength: std::mem::size_of::<SECURITY_ATTRIBUTES>() as u32,
                lpSecurityDescriptor: sd,
                bInheritHandle: 0,
            };
            let handle = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                &attr,
                PAGE_READWRITE,
                0,
                LENGTH as u32,
                NAME,
            );
            LocalFree(sd);
            Self::map(handle)
        }
    }
    pub fn connect() -> Option<Self> {
        unsafe {
            Self::map(OpenFileMappingW(
                FILE_MAP_READ | FILE_MAP_WRITE | 0x20000,
                0,
                NAME,
            ))
        }
    }
    fn map(handle: HANDLE) -> Option<Self> {
        unsafe {
            if handle.is_null() {
                return None;
            }
            if !service_owner(handle) {
                CloseHandle(handle);
                return None;
            }
            let view = MapViewOfFile(handle, FILE_MAP_READ | FILE_MAP_WRITE, 0, 0, LENGTH);
            if view.Value.is_null() {
                CloseHandle(handle);
                return None;
            }
            Some(Self { handle, view })
        }
    }
    fn field(&self, i: usize) -> &AtomicU64 {
        unsafe { &*self.view.Value.cast::<AtomicU64>().add(i) }
    }
    // The producer fills the inactive slot, then publishes its index. A slow
    // reader can only cause a skipped write. Never trust a shared offset.
    fn active(&self) -> usize {
        (self.field(0).load(Ordering::Acquire) & 1) as usize
    }
    fn locked(&self, slot: usize, work: impl FnOnce(*mut u8) -> bool) -> bool {
        let lock = self.field(1 + slot);
        if lock
            .compare_exchange(0, 1, Ordering::Acquire, Ordering::Relaxed)
            .is_err()
        {
            return false;
        }
        let ok = work(unsafe { self.view.Value.byte_add(HEADER + slot * SIZE).cast() });
        lock.store(0, Ordering::Release);
        ok
    }
    pub fn receiver_rate(&self) -> u32 {
        // v2 reserved words are zero with a 30-only receiver.
        if self.field(6).load(Ordering::Acquire) == 60 {
            60
        } else {
            30
        }
    }
    pub fn read(&self, out: &mut [u8], rate: u32) -> bool {
        if out.len() != SIZE {
            return false;
        }
        self.field(6).store(rate as u64, Ordering::Release);
        self.field(5).store(now(), Ordering::Release);
        let slot = self.active();
        self.locked(slot, |src| {
            let timestamp = self.field(3 + slot).load(Ordering::Acquire);
            if !fresh(timestamp, now()) {
                return false;
            }
            unsafe { std::ptr::copy_nonoverlapping(src, out.as_mut_ptr(), SIZE) }
            self.field(3 + slot).load(Ordering::Acquire) == timestamp
        })
    }
    pub fn requested(&self) -> bool {
        fresh(self.field(5).load(Ordering::Acquire), now())
    }
    pub fn publish(&self, frame: &[u8], timestamp: u64) -> bool {
        if frame.len() != SIZE || !fresh(timestamp, now()) {
            return false;
        }
        let slot = self.active() ^ 1;
        if !self.locked(slot, |dst| {
            unsafe { std::ptr::copy_nonoverlapping(frame.as_ptr(), dst, SIZE) }
            self.field(3 + slot).store(timestamp, Ordering::Release);
            true
        }) {
            return false;
        }
        self.field(0).store(slot as u64, Ordering::Release);
        true
    }
    pub fn clear(&self) {
        for i in [3, 4] {
            self.field(i).store(0, Ordering::Release);
        }
        for slot in 0..2 {
            for _ in 0..20 {
                if self.locked(slot, |dst| {
                    unsafe { dst.write_bytes(0, SIZE) };
                    true
                }) {
                    break;
                }
                std::thread::yield_now();
            }
        }
    }
}
impl Drop for Channel {
    fn drop(&mut self) {
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.handle);
        }
    }
}
