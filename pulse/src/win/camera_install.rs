//! Machine COM registration for the Windows frame server. Only the embedded
//! image is accepted. Neither the destination nor source is a CLI parameter.
use super::{Issue, Result, program_files};
use pulse_wire::channel::{KEY, entry, user, wide};
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::Write,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*,
    System::{Registry::*, Threading::*},
    UI::Shell::*,
};
const DLL: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/camera.dll"));
pub fn bundled() -> bool {
    !DLL.is_empty()
}
fn location() -> Result<PathBuf> {
    if !bundled() {
        return Err(Issue::NotInstalled);
    }
    Ok(program_files()?
        .join("Booki Pulse Camera")
        .join(format!("PulseCamera-{:x}.dll", Sha256::digest(DLL))))
}
fn plain(path: &Path, dir: bool) -> bool {
    fs::symlink_metadata(path).is_ok_and(|m| {
        m.file_attributes() & 0x400 == 0
            && if dir {
                m.is_dir()
            } else {
                m.is_file() && m.len() == DLL.len() as u64
            }
    })
}
fn verified(path: &Path) -> bool {
    plain(path, false) && fs::read(path).is_ok_and(|b| b == DLL)
}
pub fn installed() -> bool {
    let (Ok(path), Some(sid)) = (location(), user()) else {
        return false;
    };
    entry("PulseUser") == Some(sid)
        && entry("").as_deref() == path.to_str()
        && entry("ThreadingModel").as_deref() == Some("Both")
        && plain(path.parent().unwrap(), true)
        && verified(&path)
}
fn register(path: &str, sid: &str) -> Result<()> {
    unsafe {
        let mut key = null_mut();
        if RegCreateKeyExW(
            HKEY_LOCAL_MACHINE,
            wide(KEY).as_ptr(),
            0,
            null(),
            0,
            KEY_WRITE,
            null(),
            &mut key,
            null_mut(),
        ) != 0
        {
            return Err(Issue::Device);
        }
        let ok = [("PulseUser", sid), ("ThreadingModel", "Both"), ("", path)]
            .into_iter()
            .all(|(name, value)| {
                let v = wide(value);
                RegSetValueExW(
                    key,
                    wide(name).as_ptr(),
                    0,
                    REG_SZ,
                    v.as_ptr().cast(),
                    (v.len() * 2) as u32,
                ) == 0
            });
        RegCloseKey(key);
        ok.then_some(()).ok_or(Issue::Device)
    }
}
pub fn apply(remove: bool, sid: &str) -> Result<()> {
    if unsafe { IsUserAnAdmin() } == 0 || user().as_deref() != Some(sid) {
        return Err(Issue::Device);
    }
    let path = location()?;
    let dir = path.parent().unwrap();
    let name = path.to_str().ok_or(Issue::Device)?;
    if remove {
        if !installed() {
            return Err(Issue::NotInstalled);
        }
        unsafe {
            if RegDeleteKeyW(HKEY_LOCAL_MACHINE, wide(KEY).as_ptr()) != 0 {
                return Err(Issue::Device);
            }
            RegDeleteKeyW(
                HKEY_LOCAL_MACHINE,
                wide(KEY.rsplit_once('\\').unwrap().0).as_ptr(),
            );
        }
        if fs::remove_file(&path).is_err() {
            // A frame server can hold the DLL open after a call ends.
            if unsafe {
                windows_sys::Win32::Storage::FileSystem::MoveFileExW(wide(name).as_ptr(), null(), 4)
            } == 0
            {
                return Err(Issue::Device);
            }
        }
        let _ = fs::remove_dir(dir);
        return Ok(());
    }
    if entry("PulseUser").is_some_and(|s| s != sid)
        || entry("").is_some_and(|s| Path::new(&s).parent() != Some(dir))
    {
        return Err(Issue::Device);
    }
    if let Err(e) = fs::create_dir(dir)
        && e.kind() != std::io::ErrorKind::AlreadyExists
    {
        return Err(Issue::Device);
    }
    if !plain(dir, true) {
        return Err(Issue::Device);
    }
    if !verified(&path) {
        let mut file = fs::File::create_new(&path).map_err(|_| Issue::Device)?;
        if file.write_all(DLL).and_then(|_| file.sync_all()).is_err() {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(Issue::Device);
        }
        drop(file);
        if !verified(&path) {
            return Err(Issue::Device);
        }
    }
    register(name, sid)
}
pub fn request(remove: bool) -> Result<()> {
    let _apt = super::camera::Apartment::enter()?;
    let exe = std::env::current_exe().map_err(|_| Issue::Device)?;
    let op = if remove {
        "--remove-camera"
    } else {
        "--install-camera"
    };
    let params = wide(&format!("{op} {}", user().ok_or(Issue::Device)?));
    let dir = wide(program_files()?.to_str().ok_or(Issue::Device)?);
    let target = wide(exe.to_str().ok_or(Issue::Device)?);
    let verb = wide("runas");
    unsafe {
        let mut info = SHELLEXECUTEINFOW {
            cbSize: std::mem::size_of::<SHELLEXECUTEINFOW>() as u32,
            fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC,
            lpFile: target.as_ptr(),
            lpVerb: verb.as_ptr(),
            lpParameters: params.as_ptr(),
            lpDirectory: dir.as_ptr(),
            nShow: 1,
            ..Default::default()
        };
        if ShellExecuteExW(&mut info) == 0 || info.hProcess.is_null() {
            return Err(Issue::Device);
        }
        let mut code = 1;
        let ok = WaitForSingleObject(info.hProcess, INFINITE) == WAIT_OBJECT_0
            && GetExitCodeProcess(info.hProcess, &mut code) != 0
            && code == 0;
        CloseHandle(info.hProcess);
        (ok && installed() != remove)
            .then_some(())
            .ok_or(Issue::Device)
    }
}
