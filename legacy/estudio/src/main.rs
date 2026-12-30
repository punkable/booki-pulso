#![cfg_attr(windows, windows_subsystem = "windows")]
mod cues;
#[cfg(windows)]
mod editor;
use booki_estudio::{Export, Frame, Transition, Trim};
use booki_media::{Aspect, Resolution};
use std::{env, io, path::PathBuf};

fn execute() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let mut next = || args.next().ok_or(io::ErrorKind::InvalidInput);
    let exe = PathBuf::from(next()?);
    #[cfg(windows)]
    if exe == std::path::Path::new("--cue") {
        return cues::play(&next()?.to_string_lossy());
    }
    if exe == std::path::Path::new("--effects") {
        use std::io::Write;
        let folder = PathBuf::from(next()?);
        std::fs::create_dir_all(&folder)?;
        for effect in ["ready", "error", "swoosh", "impact"] {
            std::fs::File::create_new(folder.join(format!("{effect}.wav")))?
                .write_all(&cues::wave(effect)?)?;
        }
        return Ok(());
    }
    let input = PathBuf::from(next()?);
    #[cfg(windows)]
    if input == std::path::Path::new("--timeline") {
        let frame = match next()?.to_str() {
            Some("horizontal") => Frame::FitColor,
            Some("vertical") => Frame::FitBlur,
            Some("crop") => Frame::Crop,
            _ => return Err(io::ErrorKind::InvalidInput.into()),
        };
        let resolution = if next()? == "1440" {
            Resolution::Qhd
        } else {
            Resolution::FullHd
        };
        return editor::open(
            exe,
            Export {
                frame,
                resolution,
                aspect: if frame == Frame::FitColor {
                    Aspect::Landscape
                } else {
                    Aspect::Portrait
                },
            },
        );
    }
    let dest = PathBuf::from(next()?);
    let invalid = io::ErrorKind::InvalidInput;
    let format = next()?;
    if format == "analyze" {
        let threshold = dest.to_str().and_then(|s| s.parse().ok()).ok_or(invalid)?;
        for (a, b) in booki_estudio::silence::analyze(&exe, &input, threshold)? {
            println!("{a}-{b}")
        }
        return Ok(());
    }
    let (aspect, frame) = match format.to_str() {
        Some("horizontal") => (Aspect::Landscape, Frame::FitColor),
        Some("vertical") => (Aspect::Portrait, Frame::FitBlur),
        Some("crop") => (Aspect::Portrait, Frame::Crop),
        _ => return Err(invalid.into()),
    };
    let resolution = match next()?.to_str() {
        Some("1080") => Resolution::FullHd,
        Some("1440") => Resolution::Qhd,
        _ => return Err(invalid.into()),
    };
    let mut second = None;
    let mut transition = Transition::Dissolve;
    let mut duration = 300;
    let mut trim = Trim::default();
    let mut remove = None;
    let mut music = None;
    let mut layer = None;
    let mut limit = None;
    while let Some(key) = args.next() {
        let val = args.next().ok_or(invalid)?;
        let number = || {
            val.to_str()
                .and_then(|s| s.parse::<u64>().ok())
                .ok_or(invalid)
        };
        match key.to_str() {
            Some("--from-ms") => trim.start_ms = number()?,
            Some("--to-ms") => trim.end_ms = Some(number()?),
            Some("--next") => second = Some(PathBuf::from(val)),
            Some("--duration-ms") => duration = u32::try_from(number()?).map_err(|_| invalid)?,
            Some("--transition") => {
                transition = match val.to_str() {
                    Some("fade") => Transition::Fade,
                    Some("dissolve") => Transition::Dissolve,
                    Some("slide") => Transition::Slide,
                    _ => return Err(invalid.into()),
                }
            }
            Some("--remove") => remove = Some(val),
            Some("--music") => music = Some(PathBuf::from(val)),
            Some("--overlay") => layer = Some(PathBuf::from(val)),
            Some("--mb") => limit = Some(u32::try_from(number()?).map_err(|_| invalid)?),
            _ => return Err(invalid.into()),
        }
    }
    let export = Export {
        aspect,
        resolution,
        frame,
    };
    if let Some(raw) = remove {
        if second.is_some()
            || layer.is_some()
            || music.is_some()
            || limit.is_some()
            || trim.start_ms != 0
            || trim.end_ms.is_some()
        {
            return Err(invalid.into());
        }
        return export.remove_pauses(&exe, &input, &dest, raw.to_str().ok_or(invalid)?);
    }
    if let Some(clip) = second {
        if music.is_some()
            || layer.is_some()
            || limit.is_some()
            || trim.start_ms != 0
            || trim.end_ms.is_some()
        {
            return Err(invalid.into());
        }
        return export.join(&exe, [&input, &clip], &dest, transition, duration);
    }
    export.render(
        &exe,
        &input,
        &dest,
        trim,
        (layer.as_deref(), music.as_deref()),
        limit,
    )
}
fn main() {
    let action = env::args_os().nth(1);
    if action.as_deref() == Some(std::ffi::OsStr::new("--licenses")) {
        print!("{}", include_str!("../../ui/fonts/OFL.txt"));
        return;
    }
    if action.as_deref() == Some(std::ffi::OsStr::new("--booki-protocol")) {
        println!("booki-estudio 1 {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if execute().is_err() {
        std::process::exit(1)
    }
}
