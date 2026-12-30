//! Interoperability with the OBS Virtual Camera DirectShow filter.
//! Wire format: obsproject/obs-studio, plugins/win-dshow/shared-memory-queue.
//! No DLL loading, registration, opening an existing writer or automatic start.
use std::{
    ptr::{null, null_mut},
    sync::atomic::{AtomicU32, Ordering},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::*,
        System::{Memory::*, Registry::*},
    },
    core::{PCWSTR, w},
};
pub fn installed() -> bool {
    unsafe {
        let mut key = null_mut();
        let status = RegOpenKeyExW(
            HKEY_CLASSES_ROOT,
            w!("CLSID\\{A3FCE0F5-3493-419F-958A-ABA1250EC20B}\\InprocServer32"),
            0,
            KEY_READ,
            &mut key,
        );
        if status != ERROR_SUCCESS {
            return false;
        }
        RegCloseKey(key);
        true
    }
}

// Fixed-point BT.601 limited range with chroma averaged over each 2x2 block.
fn encode(bgra: &[u8], width: usize, nv12: &mut [u8]) {
    let (y, uv) = nv12.split_at_mut(bgra.len() / 4);
    for (i, p) in bgra.as_chunks::<4>().0.iter().enumerate() {
        y[i] = (16 + ((66 * p[2] as i32 + 129 * p[1] as i32 + 25 * p[0] as i32 + 128) >> 8)) as u8;
    }
    for (in_rows, out_row) in bgra.chunks_exact(width * 8).zip(uv.chunks_exact_mut(width)) {
        let (top, bottom) = in_rows.split_at(width * 4);
        for ((a, b), out) in top
            .as_chunks::<8>()
            .0
            .iter()
            .zip(bottom.as_chunks::<8>().0)
            .zip(out_row.as_chunks_mut::<2>().0)
        {
            let avg =
                |i: usize| (a[i] as i32 + a[i + 4] as i32 + b[i] as i32 + b[i + 4] as i32 + 2) / 4;
            let (r, g, b) = (avg(2), avg(1), avg(0));
            out[0] = (128 + ((-38 * r - 74 * g + 112 * b + 128) >> 8)) as u8;
            out[1] = (128 + ((112 * r - 94 * g - 18 * b + 128) >> 8)) as u8;
        }
    }
}

pub struct Output {
    file: HANDLE,
    view: MEMORY_MAPPED_VIEW_ADDRESS,
    width: usize,
    height: usize,
    slot: usize,
    scratch: Vec<u8>,
    serial: u32,
    started: Instant,
    last: Option<Instant>,
}
impl Output {
    pub fn start(w: i32, h: i32) -> Option<Self> {
        if !installed() {
            return None;
        }
        Self::create(w, h, w!("OBSVirtualCamVideo"))
    }
    fn create(w: i32, h: i32, name: PCWSTR) -> Option<Self> {
        if !(2..=1920).contains(&w) || !(2..=1080).contains(&h) || w % 2 != 0 || h % 2 != 0 {
            return None;
        }
        let len = (w * h * 3 / 2) as usize;
        let slot = (len + 32).next_multiple_of(32);
        let total = 96 + 3 * slot;
        unsafe {
            let file = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                null(),
                PAGE_READWRITE,
                0,
                total as u32,
                name,
            );
            if file.is_null() {
                return None;
            }
            if GetLastError() == ERROR_ALREADY_EXISTS {
                CloseHandle(file);
                return None;
            }
            let view = MapViewOfFile(file, FILE_MAP_WRITE, 0, 0, total);
            if view.Value.is_null() {
                CloseHandle(file);
                return None;
            }
            let s = Self {
                file,
                view,
                width: w as usize,
                height: h as usize,
                slot,
                scratch: vec![0; len],
                serial: 0,
                started: Instant::now(),
                last: None,
            };
            for i in 0..3 {
                s.field(12 + 4 * i, (96 + i * slot) as u32);
            }
            s.field(28, w as u32);
            s.field(32, h as u32);
            s.field(40, 10_000_000 / 30);
            s.field(8, 1);
            Some(s)
        }
    }
    fn field(&self, offset: usize, value: u32) {
        // The mapping is page aligned. Only the fixed ABI offsets above are used.
        unsafe {
            AtomicU32::from_ptr(self.view.Value.byte_add(offset).cast())
                .store(value, Ordering::Release);
        }
    }
    pub fn send(&mut self, bgra: &[u8], updated: Instant) -> bool {
        if bgra.len() != self.width * self.height * 4 || updated.elapsed().as_millis() > 800 {
            return false;
        }
        if self.last == Some(updated) {
            return true;
        }
        self.last = Some(updated);
        encode(bgra, self.width, &mut self.scratch);
        self.publish();
        true
    }
    fn publish(&mut self) {
        // Never derive pointer arithmetic or lengths from the shared memory.
        self.serial = self.serial.wrapping_add(1);
        let offset = 96 + self.serial as usize % 3 * self.slot;
        self.field(0, self.serial);
        unsafe {
            let p = self.view.Value.byte_add(offset);
            p.cast::<u64>()
                .write(self.started.elapsed().as_nanos() as u64);
            std::ptr::copy_nonoverlapping(
                self.scratch.as_ptr(),
                p.byte_add(32).cast(),
                self.scratch.len(),
            );
        }
        self.field(4, self.serial);
        self.field(8, 2);
    }
}
impl Drop for Output {
    fn drop(&mut self) {
        let (y, uv) = self.scratch.split_at_mut(self.width * self.height);
        y.fill(16);
        uv.fill(128);
        for _ in 0..3 {
            self.publish();
        }
        self.field(8, 3);
        unsafe {
            UnmapViewOfFile(self.view);
            CloseHandle(self.file);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn temporary_output_refuses_a_second_writer_and_stale_frames() {
        let mut nv12 = [0; 6];
        encode(&[0; 16], 2, &mut nv12);
        assert_eq!(nv12, [16, 16, 16, 16, 128, 128]);
        encode(&[255; 16], 2, &mut nv12);
        assert_eq!(nv12, [235, 235, 235, 235, 128, 128]);
        let name: Vec<u16> = format!("PulseSmoke-{}", std::process::id())
            .encode_utf16()
            .chain(Some(0))
            .collect();
        let mut writer = Output::create(2, 2, name.as_ptr()).unwrap();
        assert!(Output::create(2, 2, name.as_ptr()).is_none());
        assert!(!writer.send(&[1; 15], Instant::now()));
        assert!(!writer.send(&[1; 16], Instant::now() - std::time::Duration::from_secs(2)));
        assert!(writer.send(&[255; 16], Instant::now()));
        unsafe {
            let reader = MapViewOfFile(writer.file, FILE_MAP_READ, 0, 0, 0);
            assert!(!reader.Value.is_null());
            let value = |i: usize| reader.Value.byte_add(i).cast::<u32>().read_volatile();
            assert_eq!(value(8), 2);
            assert_eq!(value(28), 2);
            assert_eq!(value(40), 333333);
            let first = value(16) as usize + 32;
            assert_eq!(
                reader.Value.byte_add(first).cast::<u8>().read_volatile(),
                235
            );
            drop(writer);
            assert_eq!(value(8), 3);
            assert_eq!(
                reader.Value.byte_add(first).cast::<u8>().read_volatile(),
                16
            );
            UnmapViewOfFile(reader);
        }
    }
}
