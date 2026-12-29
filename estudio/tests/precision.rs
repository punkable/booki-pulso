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
    // Two short impulses 50 ms apart used to collapse into one column
    // in the fixed-size overview of a five-minute session.
    let audio = dir.join("pulses.wav");
    let mut cmd = booki_media::ffmpeg(&exe).unwrap();
    booki_media::run(
        cmd.args([
            "-f",
            "lavfi",
            "-i",
            "aevalsrc='0.75*(eq(n,1200040)+eq(n,1200440))':s=8000:d=300",
        ])
        .arg(&audio),
    )
    .unwrap();
    let pulse = Clip::open(&exe, &audio, false).unwrap();
    let overview = pulse.waveform(&exe).unwrap();
    assert_eq!(overview.len(), 18000);
    assert!(overview[9000] > 85 && overview[9003] > 85);
    assert!(overview[9001..9003].iter().all(|&amp| amp < 2));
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
    // An envelope is anchored to the original and drives both seek and export.
    let mut source = vec![tracks[1].clone()];
    let c = &mut source[0];
    c.mix.pan = 100;
    c.mix.level = 80;
    assert!(c.fade_audio(true, 1000));
    assert!(c.fade_audio(false, 500));
    let (left, right) = c.split(500).unwrap();
    assert_eq!(right.level_at(right.start), 40.);
    assert_eq!(left.level_at(250), 20.);
    let sample = |clips: &[Clip], at| {
        project_preview(
            &exe,
            format,
            clips,
            at,
            View::Stream(60),
            Default::default(),
        )
        .unwrap()
    };
    let env = sample(&source, 0);
    let channel = |pcm: &[u8], index: usize| {
        pcm.as_chunks::<4>()
            .0
            .iter()
            .map(|v| i16::from_le_bytes([v[index * 2], v[index * 2 + 1]]).unsigned_abs())
            .max()
            .unwrap()
    };
    assert_eq!(channel(&env.pcm, 0), 0);
    assert!(channel(&env.pcm[..19200], 1) < 400 && channel(&env.pcm[172800..], 1) > 1500);
    let mid = sample(&source, 500);
    assert!((850..1600).contains(&channel(&mid.pcm[..1920], 1)));
    let cache = dir.join("copies");
    let flag = std::sync::atomic::AtomicBool::new(false);
    let proxy = Proxy::build(&exe, &source[0], &cache, &flag).unwrap();
    let mut copies = source.clone();
    assert!(proxy.attach(&mut copies[0]));
    assert_eq!(sample(&copies, 0).pcm, env.pcm);
    assert_eq!(
        Proxy::build(&exe, &source[0], &cache, &flag)
            .unwrap()
            .size(),
        proxy.size()
    );
    let project = dir.join("Automation.pulso");
    save_document(&project, format, &copies, &notes).unwrap();
    assert!(
        !std::fs::read_to_string(&project)
            .unwrap()
            .contains("copies")
    );
    assert_eq!(
        load_document(&exe, &project).unwrap().1[0].mix,
        source[0].mix
    );
    std::fs::remove_dir_all(cache).unwrap();
    assert!(!proxy.applies(&source[0]));
    assert_eq!(sample(&copies, 0).pcm, env.pcm);
    let movie = dir.join("Automation.mp4");
    render_document(&exe, &movie, format, &copies, &notes).unwrap();
    let out = std::process::Command::new(&exe)
        .args(["-v", "error", "-i"])
        .arg(&movie)
        .args(["-vn", "-ar", "48000", "-ac", "2", "-f", "s16le", "pipe:1"])
        .output()
        .unwrap();
    assert!(out.status.success());
    assert!(
        channel(&out.stdout, 0) < 30
            && channel(&out.stdout[..19200], 1) < 420
            && channel(&out.stdout[192000..226560], 1) > 1500
            && channel(&out.stdout[566400..], 1) < 480
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
#[ignore = "needs FFmpeg"]
fn chroma_and_background() {
    let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|p| {
            p.join(if cfg!(windows) {
                "ffmpeg.exe"
            } else {
                "ffmpeg"
            })
        })
        .find(|p| p.is_file())
        .unwrap()
        .canonicalize()
        .unwrap();
    let dir = booki_media::folder(&std::env::temp_dir(), "keying").unwrap();
    let format = Export {
        aspect: Aspect::Landscape,
        resolution: Resolution::FullHd,
        frame: Frame::FitColor,
    };
    for ext in ["png", "jpg", "jpeg", "bmp", "webp", "mp4"] {
        let file = dir.join(format!("Fondo verde.{ext}"));
        let movie = ext == "mp4";
        assert!(
            std::process::Command::new(&exe)
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "color=c=0x00ff00:s=240x180:r=30,drawbox=x=60:y=45:w=120:h=90:c=red:t=fill",
                    "-threads",
                    "1",
                    "-frames:v",
                    if movie { "30" } else { "1" }
                ])
                .arg(&file)
                .status()
                .unwrap()
                .success()
        );
        let mut layer = Clip::open(&exe, &file, false).unwrap();
        if !movie {
            assert_eq!(layer.end, 5000);
            assert_eq!(
                layer.strip_at(&exe, 3000, 1, 3, 60).unwrap().len(),
                96 * 54 * 4 * 3
            );
            layer.start = 2400;
        }
        layer.end = layer.start + 500;
        let mut solid = Clip::solid(0x0000ff);
        solid.end = 500;
        let mut layers = [solid, layer];
        let sample = |p: &Preview, percent: u32| {
            let n = ((p.h / 2 * p.w + p.w * percent / 100) * 4) as usize;
            <[u8; 3]>::try_from(&p.pixels[n..n + 3]).unwrap()
        };
        assert!(sample(&still(&exe, format, &layers, 200).unwrap(), 20)[1] > 190);
        layers[1].chroma = 20;
        let doc = dir.join(format!("{ext}.pulso"));
        save_project(&doc, format, &layers).unwrap();
        let (_, opened, _) = load_document(&exe, &doc).unwrap();
        let verify = |p: Preview| {
            let blue = sample(&p, 20);
            let red = sample(&p, 50);
            assert!(
                blue[0] > 185 && blue[1] < 50 && red[2] > 180,
                "{ext} {blue:?} {red:?}"
            );
        };
        verify(still(&exe, format, &opened, 200).unwrap());
        if movie || ext == "png" {
            verify(preview(&exe, format, &opened, 0).unwrap());
            let export = dir.join(format!("export-{ext}.mp4"));
            render_document(&exe, &export, format, &opened, &Notes::default()).unwrap();
            verify(
                still(
                    &exe,
                    format,
                    &[Clip::open(&exe, &export, false).unwrap()],
                    200,
                )
                .unwrap(),
            );
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}
