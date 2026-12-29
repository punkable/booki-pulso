//! Private line protocol. Booki owns the UI and both pipe ends.
//! Closing the control pipe ends capture even when the dock exits unexpectedly.
#![cfg_attr(windows, windows_subsystem = "windows")]
#[cfg(windows)]
mod picker;
#[cfg(windows)]
mod windows;
use booki_media::{ffmpeg, folder, publish, run, stamp};
use std::{
    env, fs,
    io::{self, BufRead, Write},
    path::PathBuf,
    process::{Child, Stdio},
    sync::mpsc::{self, Sender},
    thread::{self, JoinHandle},
    time::{Duration, Instant},
};

struct Audio {
    stop: Sender<()>,
    worker: JoinHandle<bool>,
    path: PathBuf,
}
struct Segment {
    child: Child,
    audio: Vec<Audio>,
    raw: PathBuf,
}
impl Drop for Segment {
    fn drop(&mut self) {
        for a in &self.audio {
            let _ = a.stop.send(());
        }
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
struct Recorder {
    exe: PathBuf,
    work: PathBuf,
    #[cfg(windows)]
    target: Option<picker::Target>,
    #[cfg(windows)]
    wgc: bool,
    label: &'static str,
    source: Option<(i32, i32)>,
    encoder: Vec<&'static str>,
    fps: String,
    height: String,
    #[cfg_attr(not(windows), allow(dead_code))]
    sound: String,
    part: Option<Segment>,
    segments: usize,
    take: usize,
    when: String,
}

fn error() -> io::Error {
    io::Error::other("recorder failed")
}
fn capture_filter(id: usize, fps: &str, width: u32, height: &str) -> io::Result<String> {
    if id == 0 || !matches!(fps, "30" | "60") || !matches!(height, "1080" | "1440") {
        return Err(error());
    }
    // New FFmpeg versions duplicate static frames by default. The pinned build
    // only emits compositor updates, so this mode is opt-in for moving content.
    Ok(format!(
        "gfxcapture=hwnd={id}:max_framerate={fps}:width={width}:height={height}:resize_mode=scale_aspect,hwdownload,format=bgra,fps={fps},format=yuv420p"
    ))
}
impl Recorder {
    fn start(&mut self) -> io::Result<()> {
        if self.segments == 0 {
            self.when = stamp()
        }
        let raw = self.work.join("capture.mkv");
        let mut cmd = ffmpeg(&self.exe)?;
        let width = if self.height == "1440" { 2560 } else { 1920 };
        #[cfg(windows)]
        let graphics = self.target.filter(|_| self.wgc).map(|t| t.id);
        #[cfg(not(windows))]
        let graphics: Option<usize> = None;
        #[cfg(windows)]
        if self.target.is_some_and(|t| t.size().is_none()) {
            return Err(error());
        }
        if let Some(id) = graphics {
            cmd.args([
                "-filter_complex",
                &capture_filter(id, &self.fps, width, &self.height)?,
            ]);
        } else if let Some((w, h)) = self.source {
            #[cfg(windows)]
            let (w, h, input) = match self.target {
                Some(target) => {
                    let (w, h) = target.size().ok_or_else(error)?;
                    (w, h, format!("hwnd=0x{:x}", target.id))
                }
                None => (w, h, "desktop".into()),
            };
            #[cfg(not(windows))]
            let input = String::from("desktop");
            cmd.args([
                "-f",
                "gdigrab",
                "-framerate",
                &self.fps,
                "-offset_x",
                "0",
                "-offset_y",
                "0",
                "-video_size",
                &format!("{w}x{h}"),
                "-i",
                &input,
            ]);
        } else {
            // Only synthetic frames and tones in test mode, including on CI.
            cmd.args([
                "-re",
                "-f",
                "lavfi",
                "-i",
                &format!("testsrc2=size=640x360:rate={}", self.fps),
                "-f",
                "lavfi",
                "-i",
                "sine=frequency=550:sample_rate=48000,volume=0.15",
                "-c:a",
                "aac",
                "-shortest",
            ]);
        }
        if graphics.is_none() {
            let scale = format!(
                "scale={width}:{}:force_original_aspect_ratio=decrease:force_divisible_by=2,pad={width}:{}:(ow-iw)/2:(oh-ih)/2,setsar=1",
                self.height, self.height
            );
            cmd.args(["-vf", &scale]);
        }
        cmd.args(&self.encoder)
            .args([
                // Strip capture metadata before joining parts. The final mux
                // needs the generated chapter titles for pause markers.
                "-map_metadata",
                "-1",
                "-flush_packets",
                "1",
                "-pix_fmt",
                "yuv420p",
                "-g",
                &self.fps,
            ])
            .arg(&raw)
            .stdin(Stdio::piped());
        let start = Instant::now();
        #[cfg_attr(not(windows), allow(unused_mut))]
        let mut part = Segment {
            child: cmd.spawn()?,
            raw,
            audio: vec![],
        };
        #[cfg(windows)]
        if self.source.is_some() && self.sound != "silent" {
            for mic in [false, true] {
                if mic && self.sound != "mix" {
                    continue;
                }
                let path = self.work.join(if mic { "mic.pcm" } else { "system.pcm" });
                let file = fs::File::create_new(&path)?;
                let (stop, rx) = mpsc::channel();
                let worker = thread::spawn(move || windows::capture(file, mic, rx, start).is_ok());
                part.audio.push(Audio { stop, worker, path });
            }
        }
        while part.raw.metadata().map_or(true, |m| m.len() == 0) {
            if part.child.try_wait()?.is_some()
                || start.elapsed() > Duration::from_secs(12)
                || part.audio.iter().any(|a| a.worker.is_finished())
            {
                return Err(error());
            }
            thread::sleep(Duration::from_millis(40));
        }
        self.part = Some(part);
        Ok(())
    }
    fn pause(&mut self) -> io::Result<()> {
        let Some(mut part) = self.part.take() else {
            return Ok(());
        };
        for a in &part.audio {
            let _ = a.stop.send(());
        }
        if let Some(mut input) = part.child.stdin.take() {
            // Graphics Capture can close its input before we send the stop signal.
            let _ = input.write_all(b"q\n");
        }
        let now = Instant::now();
        loop {
            if let Some(status) = part.child.try_wait()? {
                if !status.success() {
                    return Err(error());
                }
                break;
            }
            if now.elapsed() > Duration::from_secs(15) {
                return Err(error());
            }
            thread::sleep(Duration::from_millis(25));
        }
        let mut audio = vec![];
        for a in part.audio.drain(..) {
            if !a.worker.join().unwrap_or(false) && a.path.metadata()?.len() == 0 {
                fs::write(&a.path, [0; 4096])?;
            }
            audio.push(a.path);
        }
        let path = self.work.join(format!("part{}.mkv", self.segments));
        if audio.is_empty() {
            fs::rename(&part.raw, &path)?
        } else {
            let mut cmd = ffmpeg(&self.exe)?;
            cmd.arg("-i").arg(&part.raw);
            for input in &audio {
                cmd.args(["-f", "s16le", "-ar", "48000", "-ac", "2", "-i"])
                    .arg(input);
            }
            let mix = if audio.len() == 2 {
                "[1:a][2:a]amix=inputs=2:duration=longest,apad[a]"
            } else {
                "[1:a]apad[a]"
            };
            run(cmd
                .args([
                    "-filter_complex",
                    mix,
                    "-map",
                    "0:v",
                    "-map",
                    "[a]",
                    "-c:v",
                    "copy",
                    "-c:a",
                    "aac",
                    "-b:a",
                    "192k",
                    "-shortest",
                ])
                .arg(path))?;
            for input in audio {
                fs::remove_file(input)?
            }
            fs::remove_file(&part.raw)?;
        }
        self.segments += 1;
        Ok(())
    }
    // Use media time, never wall clock time. A missing probe must not lose a take.
    fn chapters(&self) -> io::Result<()> {
        let mut meta = String::from(";FFMETADATA1\n");
        let mut start = 0u64;
        for i in 0..self.segments {
            let path = self.work.join(format!("part{i}.mkv"));
            let (seconds, _) = booki_media::probe(&self.exe, &path)?;
            let duration = (seconds * 1000.).round() as u64;
            let end = start
                .checked_add(duration)
                .filter(|end| *end > start)
                .ok_or_else(error)?;
            let title = if i == 0 {
                "Inicio".into()
            } else {
                format!("Reanudación {i}")
            };
            meta.push_str(&format!(
                "[CHAPTER]\nTIMEBASE=1/1000\nSTART={start}\nEND={end}\ntitle={title}\n"
            ));
            start = end;
        }
        fs::File::create_new(self.work.join("chapters.txt"))?.write_all(meta.as_bytes())
    }
    fn save(&mut self) -> io::Result<()> {
        self.pause()?;
        if self.segments == 0 {
            return Ok(());
        }
        let mut list = fs::File::create_new(self.work.join("list.txt"))?;
        for i in 0..self.segments {
            writeln!(list, "file part{i}.mkv")?
        }
        drop(list);
        let tmp = self.work.join("out.mp4");
        let mut cmd = ffmpeg(&self.exe)?;
        cmd.current_dir(&self.work)
            .args(["-f", "concat", "-safe", "1", "-i", "list.txt"]);
        let chapters = self.segments > 1 && self.chapters().is_ok();
        if chapters {
            cmd.args([
                "-f",
                "ffmetadata",
                "-i",
                "chapters.txt",
                "-map_chapters",
                "1",
            ]);
        }
        run(cmd.args(["-c", "copy", "-movflags", "+faststart", "out.mp4"]))?;
        let name = format!("{} · {} · Toma {:03}.mp4", self.label, self.when, self.take);
        publish(&tmp, &self.work.parent().ok_or_else(error)?.join(name))?;
        for i in 0..self.segments {
            fs::remove_file(self.work.join(format!("part{i}.mkv")))?
        }
        fs::remove_file(self.work.join("list.txt"))?;
        if chapters {
            fs::remove_file(self.work.join("chapters.txt"))?;
        }
        self.segments = 0;
        self.take += 1;
        Ok(())
    }
}
fn worker() -> io::Result<()> {
    let mut args = env::args_os().skip(1);
    let mode = args.next().ok_or_else(error)?;
    #[cfg(windows)]
    match mode.to_str() {
        Some("--devices") => return windows::list().map_err(|_| error()),
        Some("--levels" | "--listen") => {
            return windows::test(args.next().is_some_and(|v| v == "mix"), mode == "--listen");
        }
        _ => {}
    }
    let exe = PathBuf::from(args.next().ok_or_else(error)?);
    let root = PathBuf::from(args.next().ok_or_else(error)?);
    let mut next = || {
        args.next()
            .and_then(|x| x.into_string().ok())
            .ok_or_else(error)
    };
    let fps = next()?;
    let height = next()?;
    let sound = next()?;
    if !matches!(fps.as_str(), "30" | "60")
        || !matches!(height.as_str(), "1080" | "1440")
        || !matches!(sound.as_str(), "pc" | "mix" | "silent")
        || !root.is_absolute()
    {
        return Err(error());
    }
    let source = match mode.to_str() {
        Some("--test-pattern" | "--practice") => None,
        #[cfg(windows)]
        Some("--primary" | "--window") => Some(windows::prepare()?),
        _ => return Err(error()),
    };
    #[cfg(windows)]
    let (target, wgc) = if mode == "--window" {
        let available = ffmpeg(&exe)?
            .args(["-h", "filter=gfxcapture"])
            .stdout(Stdio::piped())
            .output()
            .is_ok_and(|o| {
                let text = String::from_utf8_lossy(&o.stdout);
                ["hwnd", "scale_aspect", "max_framerate"]
                    .iter()
                    .all(|k| text.contains(k))
            });
        match picker::choose(&fps, &height, &sound, available)? {
            Some((choice, wgc)) => (Some(choice), wgc),
            None => {
                println!("CANCELLED");
                return Ok(());
            }
        }
    } else {
        (None, false)
    };
    let label = if mode == "--practice" {
        "Ensayo"
    } else if mode == "--window" {
        "Ventana"
    } else {
        "Pantalla"
    };
    let when = stamp();
    let root = if args.next().as_deref() == Some(std::ffi::OsStr::new("--monthly")) {
        root.join(when.get(..7).ok_or_else(error)?)
    } else {
        root
    };
    let dir = folder(&root, &format!("{label} {when}"))?;
    let work = folder(&dir, ".pulso")?;
    let encoder = booki_media::encoder(
        &exe,
        if height == "1440" {
            (2560, 1440)
        } else {
            (1920, 1080)
        },
        &fps,
        true,
    );
    let mut r = Recorder {
        encoder,
        exe,
        work,
        source,
        label,
        #[cfg(windows)]
        target,
        #[cfg(windows)]
        wgc,
        fps,
        height,
        sound,
        part: None,
        segments: 0,
        take: 1,
        when: String::new(),
    };
    let (tx, rx) = mpsc::channel();
    thread::spawn(move || {
        for line in io::stdin().lock().lines().map_while(Result::ok) {
            if tx.send(line).is_err() {
                break;
            }
        }
    });
    r.start()?;
    println!("RECORDING");
    loop {
        #[cfg(windows)]
        if r.target.is_some_and(|t| t.size().is_none()) {
            if r.part.is_some() || r.segments > 0 {
                r.save()?;
            }
            let _ = fs::remove_dir(&r.work);
            println!("INTERRUPTED");
            return Ok(());
        }
        let message = match rx.recv_timeout(Duration::from_millis(150)) {
            Ok(msg) => msg,
            Err(mpsc::RecvTimeoutError::Disconnected) => "STOP".into(),
            Err(_) => {
                if let Some(part) = r.part.as_mut() {
                    if let Some(status) = part.child.try_wait()? {
                        if !status.success() {
                            return Err(error());
                        }
                        r.save()?;
                        let _ = fs::remove_dir(&r.work);
                        println!("INTERRUPTED");
                        return Ok(());
                    }
                    if part.audio.iter().any(|a| a.worker.is_finished()) {
                        r.save()?;
                        let _ = fs::remove_dir(&r.work);
                        println!("INTERRUPTED");
                        return Ok(());
                    }
                }
                continue;
            }
        };
        match message.as_str() {
            "PAUSE" if r.part.is_some() => {
                r.pause()?;
                println!("PAUSED")
            }
            "RESUME" if r.part.is_none() => {
                r.start()?;
                println!("RECORDING")
            }
            "CUT" if r.part.is_some() || r.segments > 0 => {
                r.save()?;
                println!("READY")
            }
            "STOP" => {
                r.save()?;
                let _ = fs::remove_dir(r.work);
                println!("SAVED");
                return Ok(());
            }
            _ => {}
        }
    }
}
fn main() {
    let action = env::args_os().nth(1);
    if action.as_deref() == Some(std::ffi::OsStr::new("--licenses")) {
        print!("{}", include_str!("../../ui/fonts/OFL.txt"));
        return;
    }
    if action.as_deref() == Some(std::ffi::OsStr::new("--booki-protocol")) {
        println!("booki-pulso 1 {}", env!("CARGO_PKG_VERSION"));
        return;
    }
    if worker().is_err() {
        println!("ERROR");
        std::process::exit(1)
    }
}

#[test]
fn window_filter_requires_an_explicit_handle() {
    assert!(capture_filter(0, "60", 1920, "1080").is_err());
    let graph = capture_filter(1234, "60", 1920, "1080").unwrap();
    assert!(graph.starts_with("gfxcapture=hwnd=1234:"));
    assert!(!graph.contains("monitor") && !graph.contains("dup_frames"));
}
