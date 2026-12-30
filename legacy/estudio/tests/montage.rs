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
    use booki_estudio::timeline::Cover;
    let cover = Cover::open(&exe, &input).unwrap();
    assert_eq!(
        cover.pixels.len(),
        (Cover::WIDTH * Cover::HEIGHT * 4) as usize
    );
    let mut base = Clip::open(&exe, &input, false).unwrap();
    use booki_estudio::timeline::{Key, frame, ripple, time};
    for index in 0..1000 {
        assert_eq!(frame(time(index)), index);
    }
    let (a, b) = base.split(time(18)).unwrap();
    assert!(a.audio && b.audio && a.video && b.video);
    assert_eq!((a.end, b.at, b.start), (600, 600, 600));
    let cut = ripple(&[base.clone(), b], 200, 600).unwrap();
    assert_eq!(cut[1].at, 200);
    assert_eq!(cut[2].at, 200);
    assert_eq!(cut[0].finish(), 200);
    let strip = base.filmstrip(&exe, 0, 1, 10).unwrap();
    assert_eq!(strip.len(), 10 * 96 * 54 * 4);
    assert_ne!(strip[..96 * 54 * 4], strip[96 * 54 * 4..2 * 96 * 54 * 4]);
    let mut animated = base.clone();
    animated.put_key(Key {
        ms: 0,
        zoom: 100,
        x: 0,
        y: 0,
        alpha: 100,
    });
    animated.put_key(Key {
        ms: 1000,
        zoom: 120,
        x: 5,
        y: -10,
        alpha: 60,
    });
    assert_eq!(animated.key(500).alpha, 80);
    let format = Export::vertical(Resolution::FullHd);
    use booki_estudio::{
        cinema::{Entry, Grade},
        timeline::{View, project_preview},
    };
    let sixty = project_preview(
        &exe,
        format,
        std::slice::from_ref(&base),
        0,
        View::Stream(60),
        Grade::default(),
    )
    .unwrap();
    assert_eq!(sixty.rate, 60);
    assert_eq!(sixty.pixels.len(), 480 * 270 * 4 * 60);
    assert_eq!(sixty.pcm.len(), 192000);
    let (tx, rx) = std::sync::mpsc::sync_channel(1);
    std::thread::scope(|scope| {
        let source = std::slice::from_ref(&base);
        let path = &exe;
        scope.spawn(move || {
            booki_estudio::timeline::Stream {
                rate: 60,
                wide: true,
                grade: Grade::default(),
            }
            .pump(path, format, source, 0, &tx)
            .unwrap()
        });
        let mut at = 0;
        for part in rx {
            let part = part.unwrap();
            assert_eq!(
                (part.at, part.end, part.w, part.h),
                (at, at + 200, 540, 960)
            );
            assert_eq!(part.pixels.len(), 540 * 960 * 4 * 12);
            assert_eq!(part.pcm.len(), 38400);
            at += 200;
        }
        assert_eq!(at, 2000);
    });
    let (mut left, mut right) = base.split(1000).unwrap();
    left.track = Some(0);
    right.track = Some(0);
    for entry in [Entry::Fade, Entry::Dissolve, Entry::Slide] {
        right.entry = entry;
        let pair = [left.clone(), right.clone()];
        let chunk =
            project_preview(&exe, format, &pair, 500, View::Stream(60), Grade::default()).unwrap();
        let shot =
            project_preview(&exe, format, &pair, 1180, View::Frame, Grade::default()).unwrap();
        assert_eq!(shot.pixels.len(), 384 * 216 * 4);
        assert_eq!(chunk.pcm.len(), 192000);
        assert_ne!(chunk.frame(900), chunk.frame(1220));
        if entry.holds() {
            // testsrc2 is bright on the left. At the cut and during a
            // slide it must remain visible under the incoming frame.
            let lit = |pixels: &[u8], width: usize| {
                pixels
                    .chunks_exact(width * 4)
                    .flat_map(|row| row[..width].as_chunks::<4>().0)
                    .filter(|p| p[..3].iter().any(|v| *v > 60))
                    .count()
                    > 200
            };
            assert!(lit(chunk.frame(1000), chunk.w as usize));
            assert!(lit(shot.frame(1180), shot.w as usize));
        }
    }
    assert_eq!(right.split(1500).unwrap().1.entry, Entry::Cut);
    let mut layer = animated.drag(Handle::Right, -1000);
    layer.angle = 12;
    layer.curve = booki_estudio::timeline::Curve::Bezier(0, 100);
    assert_eq!(layer.key(250).alpha, 94);
    let document = dir.join("keys.pulso");
    let notes = booki_estudio::notes::Notes {
        grade: booki_estudio::cinema::Grade {
            face: booki_estudio::cinema::Type::Editorial,
            color: booki_estudio::color::Color {
                adjust: booki_estudio::color::PRESETS[1],
                ..Default::default()
            },
            glow: 40,
            vignette: 30,
            grain: 8,
            ..Default::default()
        },
        marks: vec![100],
        sixty: true,
        burn: true,
        captions: vec![booki_estudio::notes::Caption {
            at: 0,
            end: 800,
            text: "Subtítulo".into(),
        }],
    };
    booki_estudio::timeline::save_document(&document, format, std::slice::from_ref(&layer), &notes)
        .unwrap();
    let (_, loaded, notes) = booki_estudio::timeline::load_document(&exe, &document).unwrap();
    assert_eq!(loaded[0].keys, layer.keys);
    assert_eq!(notes.captions[0].text, "Subtítulo");
    assert_eq!(notes.marks, [100]);
    let av = preview(&exe, format, std::slice::from_ref(&layer), 0).unwrap();
    assert_ne!(av.frame(0), av.frame(700));
    for n in 0..600 {
        assert_eq!(notes.frame(notes.time(n)), n);
    }
    let animated = dir.join("animated.mp4");
    booki_estudio::timeline::render_document(&exe, &animated, format, &[layer], &notes).unwrap();
    let count = Command::new(exe.with_file_name(if cfg!(windows) {
        "ffprobe.exe"
    } else {
        "ffprobe"
    }))
    .args([
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=nb_frames",
        "-of",
        "csv=p=0",
    ])
    .arg(&animated)
    .output()
    .unwrap();
    assert_eq!(String::from_utf8_lossy(&count.stdout).trim(), "60");
    assert!(base.waveform(&exe).unwrap().iter().any(|v| *v > 0));
    let mut sound = base
        .detach()
        .unwrap()
        .drag(Handle::Left, 200)
        .drag(Handle::Right, -300)
        .drag(Handle::Volume, -40);
    let pcm = sound.speech_pcm(&exe).unwrap();
    assert!(pcm.len() <= 48000 && pcm.len() > 47000);
    assert!(sound.drag(Handle::Volume, -200).speech_pcm(&exe).is_err());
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
    use booki_estudio::timeline::{load_project, preview, save_project};
    let project = dir.join("Versión 1.pulso");
    save_project(&project, format, &clips).unwrap();
    assert!(save_project(&project, format, &clips).is_err());
    let (view, loaded) = load_project(&exe, &project).unwrap();
    assert_eq!(view, format);
    assert_eq!(loaded.len(), 3);
    assert_eq!(loaded[1].gain, 60);
    assert!(loaded[1].voice && loaded[1].denoise && loaded[2].inset);
    assert!(
        !String::from_utf8(fs::read(&project).unwrap())
            .unwrap()
            .contains("peaks")
    );
    let still = booki_estudio::timeline::still(&exe, view, &loaded, 800).unwrap();
    assert_eq!(still.pixels.len(), 384 * 216 * 4);
    assert!(still.pcm.is_empty());
    let focus = booki_estudio::timeline::inspect_frame(&exe, view, &loaded, 800).unwrap();
    assert_eq!(focus.pixels.len(), 1280 * 720 * 4);
    assert!(focus.pcm.is_empty());
    let first = preview(&exe, view, &loaded, 0).unwrap();
    assert_ne!(first.frame(0), first.frame(800));
    let reduced = booki_estudio::timeline::reduced(&exe, view, &loaded, 0).unwrap();
    assert_eq!(reduced.rate, 12);
    assert!(reduced.pixels.len() < first.pixels.len());
    assert_eq!(reduced.pcm, first.pcm);
    assert_eq!(first.pcm.len(), 384000);
    assert!(first.pcm.iter().any(|v| *v != 0));
    let last = preview(&exe, view, &loaded, 1800).unwrap();
    assert!(last.pcm.is_empty());
    assert!(preview(&exe, view, &loaded, 2000).is_err());
    let mut bad: serde_json::Value = serde_json::from_slice(&fs::read(&project).unwrap()).unwrap();
    bad["layers"][0]["at"] = u64::MAX.into();
    fs::write(&project, bad.to_string()).unwrap();
    assert!(load_project(&exe, &project).is_err());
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
