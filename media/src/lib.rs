//! Shared output dimensions, expressed in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    FullHd,
    Qhd,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Landscape,
    Portrait,
}

pub fn dimensions(res: Resolution, aspect: Aspect) -> (u32, u32) {
    let (long, short) = match res {
        Resolution::FullHd => (1920, 1080),
        Resolution::Qhd => (2560, 1440),
    };
    match aspect {
        Aspect::Landscape => (long, short),
        Aspect::Portrait => (short, long),
    }
}
#[test]
fn all_formats() {
    use Aspect::*;
    use Resolution::*;
    assert_eq!(dimensions(FullHd, Landscape), (1920, 1080));
    assert_eq!(dimensions(FullHd, Portrait), (1080, 1920));
    assert_eq!(dimensions(Qhd, Portrait), (1440, 2560));
    assert_eq!(dimensions(Qhd, Landscape), (2560, 1440));
}

use std::{
    fs, io,
    path::{Path, PathBuf},
    process::{Command, Stdio},
};
use time::{OffsetDateTime, macros::format_description};

pub fn stamp() -> String {
    OffsetDateTime::now_local()
        .unwrap_or_else(|_| OffsetDateTime::now_utc())
        .format(format_description!("[year]-[month]-[day] [hour]-[minute]"))
        .unwrap()
}

/// A companion receives a fixed executable path from Booki, never a shell command.
pub fn ffmpeg(path: &Path) -> io::Result<Command> {
    if !path.is_absolute() || !path.is_file() {
        return Err(io::ErrorKind::NotFound.into());
    }
    let mut cmd = Command::new(path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    cmd.args(["-hide_banner", "-loglevel", "error", "-n"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    Ok(cmd)
}

/// Unique directory, including simultaneous starts and clocks moving backwards.
pub fn folder(root: &Path, name: &str) -> io::Result<PathBuf> {
    fs::create_dir_all(root)?;
    for i in 1..=9999 {
        let dir = root.join(if i == 1 {
            name.to_string()
        } else {
            format!("{name} ({i})")
        });
        match fs::create_dir(&dir) {
            Ok(()) => return Ok(dir),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(e) => return Err(e),
        }
    }
    Err(io::ErrorKind::AlreadyExists.into())
}

pub fn run(cmd: &mut Command) -> io::Result<()> {
    if cmd.status()?.success() {
        Ok(())
    } else {
        Err(io::Error::other("encoding failed"))
    }
}

/// Publish only complete files, without replacing an earlier export.
pub fn publish(temp: &Path, dest: &Path) -> io::Result<()> {
    if fs::metadata(temp)?.len() == 0 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    if fs::hard_link(temp, dest).is_err() {
        let mut from = fs::File::open(temp)?;
        let mut to = fs::File::create_new(dest)?;
        if let Err(e) = io::copy(&mut from, &mut to).and_then(|_| to.sync_all()) {
            drop(to);
            let _ = fs::remove_file(dest);
            return Err(e);
        }
    }
    let _ = fs::remove_file(temp);
    Ok(())
}
