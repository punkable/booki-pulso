//! All edits use integer milliseconds. Only an explicit export writes a video.
use crate::{Export, notes::Notes};
mod edit;
use booki_media::{ffmpeg, folder, probe, publish, run};
pub use edit::*;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    path: PathBuf,
    duration: u64,
    #[serde(default)]
    pub track: Option<u8>,
    #[serde(default)]
    pub angle: i32,
    #[serde(default)]
    pub curve: Curve,
    pub at: u64,
    pub start: u64,
    pub end: u64,
    pub video: bool,
    pub audio: bool,
    pub gain: u16,
    #[serde(default)]
    pub keys: Vec<Key>,
    pub denoise: bool,
    pub voice: bool,
    pub inset: bool,
    #[serde(skip)]
    pub peaks: Arc<Vec<u8>>,
    #[serde(skip)]
    pub poster: Arc<Vec<u8>>,
}
#[derive(Clone, Copy, Debug)]
pub enum Handle {
    Move,
    Left,
    Right,
    Volume,
}

fn invalid() -> io::Error {
    io::ErrorKind::InvalidInput.into()
}
const MIN: u64 = 16;
pub const MAX: usize = 48;

/// A library page can hold six large covers. Timeline clips and undo
/// snapshots retain only the smaller 96×54 poster, shared through Arc.
pub struct Cover {
    pub pixels: Vec<u8>,
    pub duration_ms: u64,
}
impl Cover {
    pub const WIDTH: i32 = 256;
    pub const HEIGHT: i32 = 144;
    pub fn open(exe: &Path, path: &Path) -> io::Result<Self> {
        let (_, cover, _) = Self::read(exe, path, Self::WIDTH, Self::HEIGHT)?;
        Ok(cover)
    }
    fn read(exe: &Path, path: &Path, w: i32, h: i32) -> io::Result<(PathBuf, Self, bool)> {
        let path = path.canonicalize()?;
        let (seconds, audio) = probe(exe, &path)?;
        let duration = (seconds * 1000.).round() as u64;
        if !(MIN..=86_400_000).contains(&duration) {
            return Err(invalid());
        }
        let poster = ffmpeg(exe)?
            .args(["-nostdin", "-protocol_whitelist", "file", "-i"])
            .arg(&path)
            .args([
                "-frames:v",
                "1",
                "-an",
                "-vf",
                &format!("scale={w}:{h}:force_original_aspect_ratio=decrease,pad={w}:{h}:(ow-iw)/2:(oh-ih)/2"),
                "-pix_fmt",
                "bgra",
                "-threads",
                "1",
                "-f",
                "rawvideo",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .output()?;
        if !poster.status.success() || poster.stdout.len() != (w * h * 4) as usize {
            return Err(invalid());
        }
        Ok((
            path,
            Self {
                pixels: poster.stdout,
                duration_ms: duration,
            },
            audio,
        ))
    }
}

impl Clip {
    pub fn open(exe: &Path, path: &Path, inset: bool) -> io::Result<Self> {
        let (path, poster, audio) = Cover::read(exe, path, 96, 54)?;
        let duration = poster.duration_ms;
        Ok(Self {
            path,
            duration,
            track: None,
            angle: 0,
            curve: Curve::default(),
            at: 0,
            start: 0,
            end: duration,
            video: true,
            audio,
            gain: 100,
            keys: vec![],
            denoise: false,
            voice: false,
            inset,
            peaks: Default::default(),
            poster: poster.pixels.into(),
        })
    }
    fn filters(&self) -> String {
        let noise = if self.denoise {
            "afftdn=nr=12:nf=-35,"
        } else {
            ""
        };
        let voice = if self.voice {
            "highpass=f=80,acompressor=threshold=0.125:ratio=3:attack=10:release=150:makeup=1.5,"
        } else {
            ""
        };

        format!(
            "asetpts=PTS-STARTPTS,aresample=48000,{noise}{voice}volume={:.2}",
            f32::from(self.gain) / 100.
        )
    }
    /// A user-requested comparison of the first four seconds after the trim.
    pub fn audition(&self, exe: &Path) -> io::Result<Vec<u8>> {
        if !self.audio || self.end <= self.start {
            return Err(invalid());
        }
        let duration = (self.end - self.start).min(4000);
        let out = ffmpeg(exe)?
            .args([
                "-nostdin",
                "-ss",
                &format!("{}ms", self.start),
                "-protocol_whitelist",
                "file",
                "-i",
            ])
            .arg(&self.path)
            .args([
                "-vn",
                "-af",
                &format!("{},alimiter=limit=0.96:level=0:latency=1", self.filters()),
                "-t",
                &format!("{duration}ms"),
                "-ac",
                "1",
                "-ar",
                "48000",
                "-f",
                "s16le",
                "-",
            ])
            .stdout(Stdio::piped())
            .output()?;
        if !out.status.success() || out.stdout.is_empty() || out.stdout.len() > 384000 {
            return Err(invalid());
        }
        Ok(out.stdout)
    }
    pub fn name(&self) -> String {
        self.path
            .file_name()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned()
    }
    pub fn duration(&self) -> u64 {
        self.duration
    }
    pub fn finish(&self) -> u64 {
        self.at + self.end - self.start
    }
    pub fn drag(&self, handle: Handle, delta: i64) -> Self {
        let mut clip = self.clone();
        match handle {
            Handle::Move => clip.at = self.at.saturating_add_signed(delta).min(86_400_000),
            Handle::Left => {
                let start = self
                    .start
                    .saturating_add_signed(delta)
                    .clamp(self.start.saturating_sub(self.at), self.end - MIN);
                clip.at = self.at + start - self.start;
                clip.start = start;
            }
            Handle::Right => {
                clip.end = self
                    .end
                    .saturating_add_signed(delta)
                    .clamp(self.start + MIN, self.duration)
            }
            Handle::Volume => {
                clip.gain = (i64::from(self.gain).saturating_add(delta)).clamp(0, 200) as u16
            }
        }
        clip
    }
    pub fn detach(&mut self) -> Option<Self> {
        if !self.video || !self.audio {
            return None;
        }
        let mut audio = self.clone();
        audio.video = false;
        audio.track = None;
        audio.keys.clear();
        self.audio = false;
        Some(audio)
    }
    /// Decode only a low-rate envelope and discard samples as they arrive.
    pub fn waveform(&self, exe: &Path) -> io::Result<Vec<u8>> {
        use std::io::Read;
        if !self.audio {
            return Ok(vec![]);
        }
        let mut child = ffmpeg(exe)?
            .args(["-nostdin", "-protocol_whitelist", "file", "-i"])
            .arg(&self.path)
            .args(["-vn", "-ac", "1", "-ar", "8000", "-f", "u8", "-"])
            .stdout(Stdio::piped())
            .spawn()?;
        let mut stream = child.stdout.take().ok_or_else(invalid)?;
        let mut peaks = vec![0u8; 2048];
        let mut buf = [0; 8192];
        let mut pos = 0u64;
        loop {
            let n = stream.read(&mut buf)?;
            if n == 0 {
                break;
            }
            for &v in &buf[..n] {
                let i = (pos * 2048 / (self.duration * 8)).min(2047) as usize;
                peaks[i] = peaks[i].max(v.abs_diff(128));
                pos += 1;
            }
        }
        if !child.wait()?.success() {
            return Err(invalid());
        }
        Ok(peaks)
    }
}
pub fn render(exe: &Path, dest: &Path, format: Export, clips: &[Clip]) -> io::Result<()> {
    render_document(exe, dest, format, clips, &Notes::default())
}
pub fn render_document(
    exe: &Path,
    dest: &Path,
    format: Export,
    clips: &[Clip],
    notes: &Notes,
) -> io::Result<()> {
    let burn = notes.burn && !notes.captions.is_empty();
    if !notes.valid()
        || clips.is_empty()
        || clips.len() > MAX
        || !clips.iter().any(|c| c.video)
        || dest.exists()
        || !dest.is_absolute()
    {
        return Err(invalid());
    }
    if clips.iter().any(|c| {
        c.end > c.duration
            || c.start >= c.end
            || c.at > 86_400_000
            || !c.valid_keys()
            || c.gain > 200
            || (!c.audio && !c.video)
    }) {
        return Err(invalid());
    }
    let (mut cmd, audios) = compose(
        exe,
        format,
        clips,
        format.size(),
        length(clips),
        notes.fps() as u32,
        burn,
    )?;
    let duration = length(clips);
    if audios > 0 {
        cmd.args(["-map", "[out]", "-c:a", "aac", "-b:a", "192k"]);
    }
    cmd.args([
        "-t",
        &format!("{duration}ms"),
        "-map_metadata",
        "-1",
        "-map_chapters",
        "-1",
    ])
    .args(booki_media::encoder(
        exe,
        format.size(),
        &notes.fps().to_string(),
        false,
    ))
    .args(["-pix_fmt", "yuv420p", "-movflags", "+faststart"]);
    let stage = folder(dest.parent().ok_or_else(invalid)?, ".estudio")?;
    let tmp = stage.join("timeline.mp4");
    let srt = stage.join("captions.srt");
    let result = (|| {
        if burn {
            notes.write(&srt)?;
            cmd.current_dir(&stage);
        }
        run(cmd.arg(&tmp))?;
        publish(&tmp, dest)
    })();
    let _ = fs::remove_file(srt);
    let _ = fs::remove_file(tmp);
    let _ = fs::remove_dir(stage);
    result
}
pub fn length(clips: &[Clip]) -> u64 {
    clips.iter().map(Clip::finish).max().unwrap_or(0)
}
/// Keep every edit in the document, but don't open a decoder per cut when
/// consecutive pieces read the same continuous source with identical effects.
fn render_segments(clips: &[Clip]) -> Vec<Clip> {
    let mut order: Vec<_> = clips.iter().enumerate().collect();
    order.sort_by_key(|(i, c)| (c.track.map_or(*i, usize::from), c.at));
    let mut result: Vec<Clip> = Vec::with_capacity(order.len());
    for (_, clip) in order {
        if let Some(last) = result.last_mut()
            && last.track.is_some()
            && last.track == clip.track
            && last.finish() == clip.at
            && last.end == clip.start
            && last.path == clip.path
        {
            let mut aligned = clip.clone();
            aligned.start = last.start;
            aligned.at = last.at;
            aligned.end = last.end;
            if aligned == *last {
                last.end = clip.end;
                continue;
            }
        }
        result.push(clip.clone());
    }
    result
}

fn compose(
    exe: &Path,
    format: Export,
    clips: &[Clip],
    (w, h): (u32, u32),
    duration: u64,
    fps: u32,
    burn: bool,
) -> io::Result<(std::process::Command, usize)> {
    let mut cmd = ffmpeg(exe)?;
    cmd.args(["-nostdin", "-filter_complex_threads", "2"]);
    let mut graph = format!("color=c=black:s={w}x{h}:r={fps}:d={duration}ms[v0]");
    let mut audio = String::new();
    let mut audios = 0;
    let mut layer = 0;
    let segments = render_segments(clips);
    // Limit concurrent decoder sessions. Keep short scrubs on the CPU so
    // opening a device never costs more than decoding the requested frame.
    let accelerate = duration >= 1000
        && segments.iter().filter(|c| c.video).count() <= 2
        && matches!(
            std::env::var("PULSO_ENCODER").as_deref(),
            Ok("nvidia" | "amd" | "intel" | "hevc" | "av1" | "auto")
        );
    for (i, c) in segments.iter().enumerate() {
        if accelerate && c.video && c.end - c.start >= 1000 {
            cmd.args(["-hwaccel", "auto"]);
        }
        cmd.args([
            "-threads",
            "2",
            "-ss",
            &format!("{}ms", c.start),
            "-t",
            &format!("{}ms", c.end - c.start),
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&c.path);
        if c.video {
            let chain = if c.inset {
                format!(
                    "[{i}:v:0]scale={}:{}:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1[base{i}]",
                    (w / 3) & !1,
                    (h / 3) & !1
                )
            } else {
                format
                    .filter_size(w, h)
                    .replace("[0:v:0]", &format!("[{i}:v:0]"))
                    .replace("[base]", &format!("[base{i}]"))
                    .replace("[fg]", &format!("[fg{i}]"))
                    .replace("[bg]", &format!("[bg{i}]"))
                    .replace("[back]", &format!("[back{i}]"))
                    .replace("[front]", &format!("[front{i}]"))
            };
            let margin = 32 * w / format.size().0;
            let (filters, pos) = c.transform(margin);
            graph.push_str(&format!(";{chain};[base{i}]{filters}settb=AVTB,setpts=PTS-STARTPTS+{}/1000/TB[layer{i}];[v{layer}][layer{i}]overlay={pos}:repeatlast=0:eof_action=pass:enable='between(t,{:.3},{:.3})'[v{}]",c.at,c.at as f64/1000.,c.finish() as f64/1000.,layer+1));
            layer += 1;
        }
        if c.audio {
            graph.push_str(&format!(
                ";[{i}:a:0]{},adelay={}:all=1[a{i}]",
                c.filters(),
                c.at
            ));
            audio.push_str(&format!("[a{i}]"));
            audios += 1;
        }
    }
    if audios > 0 {
        graph.push_str(&format!(";{audio}amix=inputs={audios}:normalize=0:duration=longest,alimiter=limit=0.96:level=0:latency=1,apad[out]"));
    }
    if burn {
        graph.push_str(&format!(";[v{layer}]subtitles=filename=captions.srt:force_style='FontSize=17,Outline=1,MarginV=16'[captioned]"));
    }
    let output = if burn {
        "[captioned]".into()
    } else {
        format!("[v{layer}]")
    };
    cmd.args(["-filter_complex", &graph, "-map", &output]);
    Ok((cmd, audios))
}

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Project {
    version: u8,
    size: (u32, u32),
    frame: String,
    layers: Vec<Clip>,
    #[serde(default)]
    notes: Notes,
}
fn project_file(path: &Path) -> bool {
    path.is_absolute()
        && path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("pulso"))
}
pub fn save_project(path: &Path, format: Export, clips: &[Clip]) -> io::Result<()> {
    save_document(path, format, clips, &Notes::default())
}
pub fn save_document(path: &Path, format: Export, clips: &[Clip], notes: &Notes) -> io::Result<()> {
    use std::io::Write;
    if !notes.valid()
        || !project_file(path)
        || path.exists()
        || clips.is_empty()
        || clips.len() > MAX
    {
        return Err(invalid());
    }
    let mut layers = clips.to_vec();
    let dir = path.parent().ok_or_else(invalid)?.canonicalize()?;
    for c in &mut layers {
        if let Ok(relative) = c.path.strip_prefix(&dir) {
            c.path = relative.into()
        }
    }
    let bytes = serde_json::to_vec(&Project {
        version: 1,
        size: format.size(),
        frame: format!("{:?}", format.frame),
        layers,
        notes: notes.clone(),
    })?;
    if bytes.len() > 262144 {
        return Err(invalid());
    }
    let stage = folder(&dir, ".estudio")?;
    let tmp = stage.join("project");
    let result = (|| {
        let mut f = fs::File::create_new(&tmp)?;
        f.write_all(&bytes)?;
        f.sync_all()?;
        drop(f);
        publish(&tmp, path)
    })();
    let _ = fs::remove_file(tmp);
    let _ = fs::remove_dir(stage);
    result
}
pub fn load_project(exe: &Path, path: &Path) -> io::Result<(Export, Vec<Clip>)> {
    load_document(exe, path).map(|(format, clips, _)| (format, clips))
}
pub fn load_document(exe: &Path, path: &Path) -> io::Result<(Export, Vec<Clip>, Notes)> {
    use crate::Frame::*;
    use booki_media::{Aspect::*, Resolution::*};
    use std::io::Read;
    use std::path::Component;
    if !project_file(path) {
        return Err(invalid());
    }
    let mut bytes = Vec::new();
    fs::File::open(path)?.take(262145).read_to_end(&mut bytes)?;
    if bytes.len() > 262144 {
        return Err(invalid());
    }
    let mut project: Project = serde_json::from_slice(&bytes)?;
    if !project.notes.valid()
        || project.version != 1
        || project.layers.is_empty()
        || project.layers.len() > MAX
    {
        return Err(invalid());
    }
    let (aspect, resolution) = match project.size {
        (1920, 1080) => (Landscape, FullHd),
        (1080, 1920) => (Portrait, FullHd),
        (2560, 1440) => (Landscape, Qhd),
        (1440, 2560) => (Portrait, Qhd),
        _ => return Err(invalid()),
    };
    let frame = match project.frame.as_str() {
        "FitBlur" => FitBlur,
        "Crop" => Crop,
        "FitColor" => FitColor,
        _ => return Err(invalid()),
    };
    let mut cache = std::collections::HashMap::new();
    for c in &mut project.layers {
        if c.end > c.duration
            || c.end.saturating_sub(c.start) < MIN
            || c.at > 86400000
            || !c.valid_keys()
            || c.gain > 200
            || !(c.audio || c.video)
        {
            return Err(invalid());
        }
        if !c.path.extension().is_some_and(|v| {
            ["mp4", "mov", "webm", "mkv"]
                .iter()
                .any(|e| v.eq_ignore_ascii_case(e))
        }) {
            return Err(invalid());
        }
        if c.path.is_relative() {
            if !c
                .path
                .components()
                .all(|p| matches!(p, Component::Normal(_)))
            {
                return Err(invalid());
            }
            c.path = path.parent().ok_or_else(invalid)?.join(&c.path);
        }
        #[cfg(windows)]
        if !matches!(c.path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),std::path::Prefix::Disk(_)|std::path::Prefix::VerbatimDisk(_)))
        {
            return Err(invalid());
        }
        if !cache.contains_key(&c.path) {
            let mut original = Clip::open(exe, &c.path, false)?;
            original.peaks = crate::storage::waveform(&original, &original.path, exe)?.into();
            cache.insert(c.path.clone(), original);
        }
        let source = &cache[&c.path];
        if source.duration != c.duration || c.audio && !source.audio {
            return Err(invalid());
        }
        c.path = source.path.clone();
        c.peaks = source.peaks.clone();
        c.poster = source.poster.clone();
    }
    Ok((
        Export {
            aspect,
            resolution,
            frame,
        },
        project.layers,
        project.notes,
    ))
}

pub const RATE: u64 = 24;
pub struct Preview {
    pub rate: u64,
    pub at: u64,
    pub end: u64,
    pub w: u32,
    pub h: u32,
    pub pixels: Vec<u8>,
    pub pcm: Vec<u8>,
}
impl Preview {
    pub fn frame(&self, time: u64) -> &[u8] {
        let n = (self.w * self.h * 4) as usize;
        let i = (time.saturating_sub(self.at) * self.rate / 1000) as usize;
        let start = i.min(self.pixels.len() / n - 1) * n;
        &self.pixels[start..start + n]
    }
}
/// Bound decoding to two seconds, skipping layers outside the current interval.
pub fn preview(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    decode(exe, format, clips, at, None, RATE)
}
pub fn still(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    decode(exe, format, clips, at, Some(384), RATE)
}
/// Focus mode decodes a single 720p image on pause, never a full playback block.
pub fn inspect_frame(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    decode(exe, format, clips, at, Some(1280), RATE)
}
pub fn reduced(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    decode(exe, format, clips, at, None, 12)
}
fn decode(
    exe: &Path,
    format: Export,
    clips: &[Clip],
    at: u64,
    still_width: Option<u32>,
    rate: u64,
) -> io::Result<Preview> {
    let still = still_width.is_some();
    let duration = length(clips)
        .saturating_sub(at)
        .min(if still { 41 } else { 2000 });
    if duration == 0 || clips.len() > MAX {
        return Err(invalid());
    }
    let long = still_width.unwrap_or(384);
    let short = long * 9 / 16;
    let (w, h) = if format.size().0 > format.size().1 {
        (long, short)
    } else {
        (short, long)
    };
    let mut active = Vec::new();
    for c in clips
        .iter()
        .filter(|c| c.at < at + duration && c.finish() > at)
    {
        if still && !c.video {
            continue;
        }
        let mut layer = c.clone();
        if still {
            layer.audio = false;
        }
        layer.start += at.saturating_sub(c.at);
        layer.at = c.at.saturating_sub(at);
        layer.end = c.end.min(layer.start + duration - layer.at);
        active.push(layer)
    }
    let (mut cmd, audio) = compose(exe, format, &active, (w, h), duration, rate as u32, false)?;
    let t = format!("{duration}ms");
    cmd.args([
        "-loglevel",
        "quiet",
        "-t",
        &t,
        "-pix_fmt",
        "bgra",
        "-threads",
        "1",
        "-f",
        "rawvideo",
        "pipe:1",
    ]);
    if audio > 0 {
        cmd.args([
            "-map", "[out]", "-t", &t, "-ac", "2", "-ar", "48000", "-f", "s16le", "pipe:2",
        ]);
    }
    let out = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).output()?;
    let stride = (w * h * 4) as usize;
    if !out.status.success()
        || out.stdout.is_empty()
        || out.stdout.len() % stride != 0
        || out.stdout.len() > stride * if still { 1 } else { 49 }
        || out.stderr.len() > 384000
    {
        return Err(invalid());
    }
    Ok(Preview {
        rate,
        at,
        end: at + duration,
        w,
        h,
        pixels: out.stdout,
        pcm: out.stderr,
    })
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_preserve_other_edge_and_detached_tracks() {
        let mut v = Clip {
            path: "demo".into(),
            duration: 5000,
            track: None,
            angle: 0,
            curve: Curve::default(),
            at: 0,
            start: 0,
            end: 5000,
            video: true,
            audio: true,
            gain: 100,
            keys: vec![],
            denoise: false,
            voice: false,
            inset: false,
            peaks: Default::default(),
            poster: Default::default(),
        };
        v.track = Some(0);
        let (a, mut b) = v.split(1000).unwrap();
        assert_eq!(render_segments(&[a.clone(), b.clone()]), [v.clone()]);
        b.gain = 50;
        assert_eq!(render_segments(&[a.clone(), b.clone()]).len(), 2);
        b.gain = 100;
        b.track = Some(1);
        assert_eq!(render_segments(&[a, b]).len(), 2);
        v = v.drag(Handle::Left, 600);
        assert_eq!((v.at, v.start, v.finish()), (600, 600, 5000));
        v = v.drag(Handle::Right, -300);
        let mut audio = v.detach().unwrap();
        assert!(!v.audio && !audio.video && v.detach().is_none());
        audio = audio.drag(Handle::Move, -900).drag(Handle::Volume, -60);
        assert_eq!((audio.at, audio.gain, v.at, v.gain), (0, 40, 600, 100));
        assert_eq!(v.finish(), 4700);
        assert_eq!(
            v.drag(Handle::Left, 50000).end - v.drag(Handle::Left, 50000).start,
            MIN
        );
    }
}
