//! Run with the pinned FFmpeg build on PATH in CI. No real footage is used.
use booki_estudio::{
    Export,
    timeline::{Clip, Handle, render},
};
use booki_media::{Resolution, folder, probe};
use std::{fs, process::Command};

#[test]
#[ignore = "requires FFmpeg and FFprobe"]
fn synthetic_montage() {
    let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| {
            d.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|f| f.is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    let dir = folder(&std::env::temp_dir(), "pulso-test").unwrap();
    let input = dir.join("Vídeo 1.mp4");
    assert!(
        Command::new(&exe)
            .args([
                "-v",
                "error",
                "-f",
                "lavfi",
                "-i",
                "testsrc2=size=320x180:duration=2:rate=30",
                "-f",
                "lavfi",
                "-i",
                "sine=duration=2:frequency=440",
                "-c:a",
                "aac"
            ])
            .arg(&input)
            .status()
            .unwrap()
            .success()
    );
    let mut base = Clip::open(&exe, &input, false).unwrap();
    assert!(base.waveform(&exe).unwrap().iter().any(|v| *v > 0));
    let mut sound = base
        .detach()
        .unwrap()
        .drag(Handle::Left, 200)
        .drag(Handle::Right, -300)
        .drag(Handle::Volume, -40);
    let audition = sound.audition(&exe).unwrap();
    assert!(audition.len() <= 384000 && audition.iter().any(|&v| v != 0));
    assert!(
        sound
            .drag(Handle::Volume, -200)
            .audition(&exe)
            .unwrap()
            .iter()
            .all(|&v| v == 0)
    );
    sound.voice = true;
    sound.denoise = true;
    let mut overlay = base.drag(Handle::Move, 400).drag(Handle::Right, -1200);
    overlay.inset = true;
    let clips = [base, sound, overlay];
    let dest = dir.join("edited.mp4");
    let format = Export::vertical(Resolution::FullHd);
    render(&exe, &dest, format, &clips).unwrap();
    let (duration, audio) = probe(&exe, &dest).unwrap();
    assert!(audio && (1.96..2.1).contains(&duration));
    assert!(render(&exe, &dest, format, &clips).is_err());
    let pcm = Command::new(&exe)
        .args(["-v", "error", "-i"])
        .arg(&dest)
        .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "s16le", "-"])
        .output()
        .unwrap();
    assert!(pcm.status.success());
    let levels: Vec<_> = pcm
        .stdout
        .as_chunks::<2>()
        .0
        .iter()
        .map(|s| i16::from_le_bytes([s[0], s[1]]).unsigned_abs())
        .collect();
    assert!(levels[..800].iter().all(|&s| s < 25));
    assert!(levels[4000..8000].iter().any(|&s| s > 50));
    assert!(levels[15000..].iter().all(|&s| s < 25));
    fs::remove_dir_all(dir).unwrap();
}
