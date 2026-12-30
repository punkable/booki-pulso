use booki_pulse::{Effect, Issue, Result};
use std::{
    ffi::{CStr, CString, OsString, c_void},
    mem,
    os::windows::ffi::{OsStrExt, OsStringExt},
    path::{Path, PathBuf},
    ptr::null_mut,
};
use windows_sys::Win32::{
    Foundation::FreeLibrary,
    System::{
        Com::CoTaskMemFree,
        LibraryLoader::*,
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS_EX},
        Threading::GetCurrentProcess,
    },
    UI::Shell::{FOLDERID_ProgramFiles, SHGetKnownFolderPath},
};
type Handle = *mut c_void;
type Key = *const std::ffi::c_char;
// Restrict loading to the vendor's system installation. Ignore the current
// directory, PATH, user-controlled SDK overrides and project directories.
fn program_files() -> Result<PathBuf> {
    let mut buf = null_mut();
    let hr = unsafe { SHGetKnownFolderPath(&FOLDERID_ProgramFiles, 0, null_mut(), &mut buf) };
    if hr < 0 || buf.is_null() {
        return Err(Issue::NotInstalled);
    }
    let path = unsafe {
        let mut n = 0;
        while *buf.add(n) != 0 {
            n += 1;
        }
        let path = OsString::from_wide(std::slice::from_raw_parts(buf, n));
        CoTaskMemFree(buf.cast());
        PathBuf::from(path)
    };
    Ok(path)
}
fn root(effect: Effect) -> Result<PathBuf> {
    let path = program_files()?;
    let base = path.canonicalize().map_err(|_| Issue::NotInstalled)?;
    let vendor = path.join("NVIDIA Corporation");
    let dir = vendor.join(if effect == Effect::Mic {
        "NVIDIA Audio Effects SDK"
    } else {
        "NVIDIA Video Effects"
    });
    let actual = dir.canonicalize().map_err(|_| Issue::NotInstalled)?;
    if !actual.starts_with(base.join("NVIDIA Corporation")) {
        return Err(Issue::NotInstalled);
    }
    for file in if effect == Effect::Mic {
        [
            "NVAudioEffects.dll",
            "models/denoiser_48k.trtpkg",
            "nvafxdenoiser.dll",
        ]
    } else {
        ["NVVideoEffects.dll", "NVCVImage.dll", "models"]
    } {
        let item = dir
            .join(file)
            .canonicalize()
            .map_err(|_| Issue::NotInstalled)?;
        if !item.starts_with(&actual)
            || (if file == "models" {
                !item.is_dir()
            } else {
                !item.is_file()
            })
        {
            return Err(Issue::NotInstalled);
        }
    }
    Ok(dir)
}
pub fn check() {
    let present = |fx| {
        if root(fx).is_ok() {
            "PRESENT"
        } else {
            "MISSING"
        }
    };
    println!(
        "AFX {} VFX {}",
        present(Effect::Mic),
        present(Effect::Green)
    );
    // Detect the official local bridge without launching it or reading settings.
    let bridge = program_files().is_ok_and(|base| {
        base.join("NVIDIA Corporation/NVIDIA Broadcast/NvBroadcastMCP.exe")
            .is_file()
    });
    println!("BROADCAST_BRIDGE_FILE {}", bridge as u8);
    if let Ok((mic, broadcast, cable)) = audio::endpoints() {
        println!(
            "MIC {} BROADCAST_MIC {} CABLE {}",
            mic as u8, broadcast as u8, cable as u8
        );
    } else {
        println!("AUDIO_UNKNOWN");
    }
}
fn wide(path: &Path) -> Vec<u16> {
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}
fn model(path: &Path) -> Result<CString> {
    CString::new(path.to_str().ok_or(Issue::Model)?).map_err(|_| Issue::Model)
}
// Runs only in a dedicated single-effect worker. Keep the SDK modules loaded
// for its lifetime, including any lazily initialized CUDA dependencies.
fn restrict(dir: &Path) -> Result<()> {
    unsafe {
        if SetDefaultDllDirectories(LOAD_LIBRARY_SEARCH_SYSTEM32 | LOAD_LIBRARY_SEARCH_USER_DIRS)
            == 0
            || AddDllDirectory(wide(dir).as_ptr()).is_null()
        {
            return Err(Issue::Library);
        }
    }
    Ok(())
}
struct Dll(Handle);
impl Dll {
    fn load(path: &Path) -> Result<Self> {
        let lib = unsafe {
            LoadLibraryExW(
                wide(path).as_ptr(),
                null_mut(),
                LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR
                    | LOAD_LIBRARY_SEARCH_SYSTEM32
                    | LOAD_LIBRARY_SEARCH_USER_DIRS,
            )
        };
        if lib.is_null() {
            Err(Issue::Library)
        } else {
            Ok(Self(lib))
        }
    }
    // SAFETY: each call site must match the documented Windows x64 C ABI.
    unsafe fn symbol<T: Copy>(&self, name: &CStr) -> Result<T> {
        let value =
            unsafe { GetProcAddress(self.0, name.as_ptr().cast()) }.ok_or(Issue::Library)?;
        assert_eq!(mem::size_of::<T>(), mem::size_of_val(&value));
        Ok(unsafe { mem::transmute_copy(&value) })
    }
}
impl Drop for Dll {
    fn drop(&mut self) {
        unsafe {
            FreeLibrary(self.0);
        }
    }
}
fn ok(code: i32) -> Result<()> {
    if code == 0 { Ok(()) } else { Err(Issue::Model) }
}
fn usage(stage: &str) {
    let mut info = PROCESS_MEMORY_COUNTERS_EX::default();
    let size = mem::size_of_val(&info) as u32;
    info.cb = size;
    if unsafe {
        K32GetProcessMemoryInfo(
            GetCurrentProcess(),
            (&mut info as *mut PROCESS_MEMORY_COUNTERS_EX).cast(),
            size,
        )
    } != 0
    {
        println!(
            "{stage} PRIVATE_KIB {} WORKING_KIB {} PEAK_WORKING_KIB {}",
            info.PrivateUsage / 1024,
            info.WorkingSetSize / 1024,
            info.PeakWorkingSetSize / 1024
        );
    }
}
mod audio;
pub mod input;
mod inventory;
pub use inventory::settings;
pub fn plan() {
    let report = windows_core::init_mta()
        .ok()
        .and_then(|_| wasapi::DeviceEnumerator::new().ok())
        .and_then(|devices| inventory::read(&devices).ok());
    let status = report.map_or("UNKNOWN", |r| r.route().code());
    println!("CABLE_ROUTE {status}");
    if let Some(r) = report {
        println!(
            "ADAPTERS {} PLAYBACK {} RECORDING {}",
            r.instances,
            r.render + r.extra,
            r.capture
        );
    }
    println!(
        "AFX {}",
        if root(Effect::Mic).is_ok() {
            "PRESENT"
        } else {
            "MISSING"
        }
    );
}
mod video;
pub fn probe(fx: Effect) -> Result<()> {
    usage("COLD");
    let dir = root(fx)?;
    restrict(&dir)?;
    match fx {
        Effect::Mic => audio::test(&dir)?,
        Effect::Blur | Effect::Green => video::test(&dir, fx)?,
    }
    println!("OK");
    Ok(())
}

#[cfg(feature = "vb-cable")]
pub fn live_mic(dock: bool) -> Result<()> {
    use std::io::{IsTerminal, stdin, stdout};
    if stdin().is_terminal() == dock || stdout().is_terminal() == dock {
        return Err(Issue::Usage);
    }
    let dir = root(Effect::Mic)?;
    restrict(&dir)?;
    audio::live(&dir, dock)
}

#[cfg(feature = "live")]
mod camera;
#[cfg(feature = "live")]
pub mod direct;
#[cfg(feature = "live")]
mod models;
#[cfg(feature = "live")]
pub fn local_test() -> Result<()> {
    booki_pulse::voice::check(direct::profile()?)?;
    usage("ACTIVE");
    println!("OK");
    Ok(())
}

#[cfg(feature = "live")]
pub mod panel;

#[cfg(feature = "live")]
pub mod camera_install;
#[cfg(feature = "live")]
mod virtual_camera;
