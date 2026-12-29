use booki_estudio::{Export, Frame, cinema::Grade, notes::Notes, timeline::*};
use booki_media::{Aspect, Resolution};
include!("../../tests/scenery.rs");
include!("../../tests/precision.rs");
fn tone(data: &[u8], hz: f64) -> f64 {
    let mut sum = (0., 0.);
    for (i, v) in data.as_chunks::<4>().0.iter().enumerate() {
        let angle = i as f64 * std::f64::consts::TAU * hz / 48000.;
        let amp = f64::from(i16::from_le_bytes([v[0], v[1]]));
        sum.0 += amp * angle.sin();
        sum.1 += amp * angle.cos();
    }
    sum.0.hypot(sum.1) * 4. / data.len() as f64
}
#[test]
#[ignore = "needs FFmpeg"]
fn timeline_precision() {
    let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|d| {
            d.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|p| p.is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    let dir = booki_media::folder(&std::env::temp_dir(), "precision").unwrap();
    let mut tracks = precision_clips(&exe, &dir);
    let format = Export {
        aspect: Aspect::Landscape,
        resolution: Resolution::FullHd,
        frame: Frame::FitColor,
    };
    let notes = Notes {
        sixty: true,
        ..Default::default()
    };
    // Seeking 49 frames at 60 fps starts a fraction of a millisecond
    // before the first PTS. The strip must not repeat its first thumbnail.
    let strip = tracks[1].strip_at(&exe, notes.time(49), 1, 17, 60).unwrap();
    for f in [49, 50, 60, 61, 65] {
        let one = tracks[1].strip_at(&exe, notes.time(f), 1, 1, 60).unwrap();
        let n = 96 * 54 * 4;
        let offset = (f as usize - 49) * n;
        assert!(strip[offset..offset + n] == one, "thumbnail differs at {f}");
    }
    let peaks = tracks[2].detail(&exe, 0, 900).unwrap();
    assert_eq!(peaks.len(), 7200);
    assert!(
        peaks[80..88].iter().max().copied().unwrap() > 10
            && peaks[1280..1288].iter().all(|&v| v < 2)
    );
    let preview = |tracks: &[Clip], mode| {
        project_preview(&exe, format, tracks, 1000, mode, Grade::default()).unwrap()
    };
    let jog = preview(&tracks, View::Jog(60));
    assert_eq!(jog.pixels.len(), 640 * 360 * 4 * 12);
    assert!(jog.pcm.is_empty());
    for f in 60..72 {
        let ms = notes.time(f);
        assert_eq!(jog.sample(ms), f - 60);
        let pixels = jog.frame(ms);
        let green = |x: u64| pixels[((311 * 640 + x) * 4 + 1) as usize];
        assert!(green(43 + f * 3) > 180, "missing index {f}");
        if f > 60 {
            assert_ne!(pixels, jog.frame(notes.time(f - 1)));
        }
    }
    let mixed = preview(&tracks, View::Stream(60));
    for hz in [220., 440., 880.] {
        let amp = tone(&mixed.pcm, hz);
        println!("{hz}Hz tone projection {amp:.1}");
        assert!(amp > 100.);
    }
    tracks[0].track = Some(2);
    tracks[2].track = Some(0);
    let swapped = preview(&tracks, View::Stream(60));
    assert_eq!(swapped.pixels, mixed.pixels);
    for hz in [220., 440., 880.] {
        assert!((tone(&mixed.pcm, hz) - tone(&swapped.pcm, hz)).abs() < 1.);
    }
    tracks[2].muted = true;
    let path = dir.join("Mix.pulso");
    save_document(&path, format, &tracks, &notes).unwrap();
    let (_, loaded, _) = load_document(&exe, &path).unwrap();
    let muted = preview(&loaded, View::Stream(60));
    assert!(
        tone(&muted.pcm, 880.) < 10.
            && tone(&muted.pcm, 220.) > 100.
            && tone(&muted.pcm, 440.) > 100.
    );
    std::fs::remove_dir_all(dir).unwrap();
}
