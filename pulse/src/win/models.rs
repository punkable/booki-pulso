//! First use only. No capture handles exist while downloading.
use super::*;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    ptr::null,
};
use windows_sys::Win32::Networking::WinHttp::*;

pub struct Loaded {
    pub bytes: Vec<u8>,
    pub cached: bool,
}
pub struct Model {
    file: &'static str,
    domain: &'static str,
    path: &'static str,
    hash: &'static str,
    size: usize,
}
pub const SELFIE: Model = Model {
    file: "selfie.onnx",
    domain: "raw.githubusercontent.com",
    path: "/royshil/obs-backgroundremoval/132e15f147504f1a07b632806c1073e368065fb6/data/models/selfie_segmentation.onnx",
    hash: "1511ab5564cb0ae179cba9bcad6ad931003ccc71656f11fd270967023678c6a5",
    size: 447596,
};
pub const MODNET: Model = Model {
    file: "modnet.onnx",
    domain: "huggingface.co",
    path: "/Xenova/modnet/resolve/fa2fa546052fba4c08921230a26cc69a333fca12/onnx/model.onnx",
    hash: "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9",
    size: 25888640,
};
struct Http(Handle);
impl Drop for Http {
    fn drop(&mut self) {
        unsafe {
            WinHttpCloseHandle(self.0);
        }
    }
}
fn handle(h: Handle) -> Option<Http> {
    (!h.is_null()).then(|| Http(h))
}
fn text(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

impl Model {
    pub fn valid(&self, bytes: &[u8]) -> bool {
        bytes.len() == self.size && format!("{:x}", Sha256::digest(bytes)) == self.hash
    }
    pub fn read(&self, folder: &Path) -> Option<Vec<u8>> {
        let mut bytes = Vec::new();
        fs::File::open(folder.join(self.file))
            .ok()?
            .take(self.size as u64 + 1)
            .read_to_end(&mut bytes)
            .ok()?;
        self.valid(&bytes).then_some(bytes)
    }
    fn download(&self) -> Option<Vec<u8>> {
        unsafe {
            let session = handle(WinHttpOpen(
                text("Booki Pulse").as_ptr(),
                WINHTTP_ACCESS_TYPE_AUTOMATIC_PROXY,
                null(),
                null(),
                0,
            ))?;
            WinHttpSetTimeouts(session.0, 10000, 12000, 20000, 30000);
            let conn = handle(WinHttpConnect(
                session.0,
                text(self.domain).as_ptr(),
                443,
                0,
            ))?;
            let request = handle(WinHttpOpenRequest(
                conn.0,
                null(),
                text(self.path).as_ptr(),
                null(),
                null(),
                null(),
                WINHTTP_FLAG_SECURE,
            ))?;
            if WinHttpSendRequest(request.0, null(), 0, null(), 0, 0, 0) == 0
                || WinHttpReceiveResponse(request.0, null_mut()) == 0
            {
                return None;
            }
            let mut status = 0u32;
            if WinHttpQueryHeaders(
                request.0,
                WINHTTP_QUERY_STATUS_CODE | WINHTTP_QUERY_FLAG_NUMBER,
                null(),
                (&mut status as *mut u32).cast(),
                &mut 4,
                null_mut(),
            ) == 0
                || status != 200
            {
                return None;
            }
            let mut data = vec![0u8; self.size + 1];
            let mut used = 0;
            while used < data.len() {
                let mut count = 0;
                if WinHttpReadData(
                    request.0,
                    data[used..].as_mut_ptr().cast(),
                    (data.len() - used) as u32,
                    &mut count,
                ) == 0
                {
                    return None;
                }
                if count == 0 {
                    break;
                }
                used += count as usize;
            }
            data.truncate(used);
            self.valid(&data).then_some(data)
        }
    }
    fn cache() -> Option<PathBuf> {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .filter(|p| p.is_absolute())
            .map(|p| p.join("Booki/Pulse/models/v1"))
    }
    pub fn cached(&self) -> Option<Vec<u8>> {
        self.read(&Self::cache()?)
    }
    pub fn load(&self) -> Result<Loaded> {
        let cache = Self::cache();
        if let Some(bytes) = cache.as_deref().and_then(|p| self.read(p)) {
            return Ok(Loaded {
                bytes,
                cached: true,
            });
        }
        let bytes = self.download().ok_or(Issue::NotInstalled)?;
        let mut cached = false;
        if let Some(folder) = cache
            && fs::create_dir_all(&folder).is_ok()
        {
            let path = folder.join(self.file);
            if let Ok(mut f) = fs::File::create_new(&path) {
                cached = f.write_all(&bytes).is_ok();
                if !cached {
                    drop(f);
                    let _ = fs::remove_file(path);
                }
            }
        }
        Ok(Loaded { bytes, cached })
    }
}
