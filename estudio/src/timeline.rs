//! All edits use integer milliseconds. Only an explicit export writes a video.
use crate::{
    Export,
    cinema::{Entry, Grade},
    notes::Notes,
};
mod edit;
mod mix;
mod proxy;
pub use mix::Mix;
pub use proxy::Proxy;
mod stream;
mod sync;
use booki_media::{ffmpeg, folder, probe, publish, run};
pub use edit::*;
use serde::{Deserialize, Serialize};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};
pub use stream::Stream;
pub use sync::align_audio;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Clip {
    path: PathBuf,
    #[serde(skip)]
    proxy: Option<PathBuf>,
    duration: u64,
    #[serde(default)]
    pub track: Option<u8>,
    #[serde(default)]
    pub angle: i32,
    #[serde(default)]
    pub entry: Entry,
    #[serde(default = "default_entry_ms")]
    pub entry_ms: u64,
    #[serde(default)]
    pub curve: Curve,
    pub at: u64,
    pub start: u64,
    pub end: u64,
    pub video: bool,
    pub audio: bool,
    pub gain: u16,
    #[serde(default, skip_serializing_if = "Mix::flat")]
    pub mix: Mix,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub solid: Option<u32>,
    #[serde(default)]
    pub chroma: u8,
    #[serde(default)]
    pub muted: bool,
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
fn default_entry_ms() -> u64 {
    400
}
const MIN: u64 = 16;
pub const MAX: usize = 48;

/// A library page can hold six large covers. Timeline clips and undo
/// snapshots retain only the smaller 192×108 poster, shared through Arc.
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
        let (seconds, audio) = if image_file(&path) {
            (86400., false)
        } else {
            probe(exe, &path)?
        };
        let duration = (seconds * 1000.).round() as u64;
        if !(MIN..=86_400_000).contains(&duration) {
            return Err(invalid());
        }
        let mut cmd = ffmpeg(exe)?;
        if image_file(&path) {
            cmd.args(["-f", "image2", "-pattern_type", "none"]);
        }
        let poster = cmd.args(["-nostdin", "-protocol_whitelist", "file", "-i"])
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

fn image_file(path: &Path) -> bool {
    path.extension().is_some_and(|v| {
        ["png", "jpg", "jpeg", "bmp", "webp"]
            .iter()
            .any(|e| v.eq_ignore_ascii_case(e))
    })
}
pub fn media_file(path: &Path) -> bool {
    image_file(path)
        || audio_file(path)
        || path.extension().is_some_and(|v| {
            ["mp4", "mov", "webm", "mkv"]
                .iter()
                .any(|e| v.eq_ignore_ascii_case(e))
        })
}
fn audio_file(path: &Path) -> bool {
    path.extension().is_some_and(|ext| {
        ["wav", "flac", "mp3", "m4a", "aac", "ogg", "opus"]
            .iter()
            .any(|e| ext.eq_ignore_ascii_case(e))
    })
}
impl Clip {
    /// Eight peaks per millisecond across both channels, only for a visible interval.
    /// Stereo prevents anti-phase sources from disappearing in the envelope.
    pub fn detail(&self, exe: &Path, from: u64, ms: u64) -> io::Result<Vec<u8>> {
        if !self.audio || !(1..=12000).contains(&ms) || from >= self.duration {
            return Err(invalid());
        }
        let out = ffmpeg(exe)?
            .args([
                "-nostdin",
                "-protocol_whitelist",
                "file",
                "-ss",
                &format!("{from}ms"),
                "-i",
            ])
            .arg(&self.path)
            .args([
                "-map",
                "0:a:0",
                "-vn",
                "-t",
                &format!("{ms}ms"),
                "-ac",
                "2",
                "-ar",
                "48000",
                "-f",
                "u8",
                "-",
            ])
            .stdout(Stdio::piped())
            .output()?;
        if !out.status.success() || out.stdout.len() > ms as usize * 96 + 96 {
            return Err(invalid());
        }
        Ok(out
            .stdout
            .chunks(12)
            .map(|samples| samples.iter().map(|v| v.abs_diff(128)).max().unwrap_or(0))
            .collect())
    }
    pub fn open(exe: &Path, path: &Path, inset: bool) -> io::Result<Self> {
        let video = !audio_file(path);
        let (path, poster, audio) = if video {
            Cover::read(exe, path, 192, 108)?
        } else {
            let path = path.canonicalize()?;
            let (duration, audio) = probe(exe, &path)?;
            let duration_ms = (duration * 1000.).round() as u64;
            if !audio || !(MIN..=86_400_000).contains(&duration_ms) {
                return Err(invalid());
            }
            (
                path,
                Cover {
                    pixels: vec![],
                    duration_ms,
                },
                true,
            )
        };
        let mut clip = Self::source(path, poster, video, audio, inset);
        if clip.still_image() {
            clip.end = 5000;
        }
        Ok(clip)
    }
    pub fn still_image(&self) -> bool {
        self.solid.is_some() || image_file(&self.path)
    }
    pub fn solid(rgb: u32) -> Self {
        let [b, g, r, _] = rgb.to_le_bytes();
        let mut clip = Self::source(
            PathBuf::new(),
            Cover {
                pixels: [b, g, r, 255].repeat(192 * 108),
                duration_ms: 86400000,
            },
            true,
            false,
            false,
        );
        clip.solid = Some(rgb & 0xffffff);
        clip.end = 5000;
        clip
    }
    fn source(path: PathBuf, poster: Cover, video: bool, audio: bool, inset: bool) -> Self {
        let duration = poster.duration_ms;
        Self {
            path,
            duration,
            track: None,
            angle: 0,
            entry: Entry::Cut,
            entry_ms: default_entry_ms(),
            curve: Curve::default(),
            at: 0,
            start: 0,
            end: duration,
            video,
            muted: false,
            audio,
            gain: 100,
            mix: Mix::default(),
            solid: None,
            chroma: 0,
            proxy: None,
            keys: vec![],
            denoise: false,
            voice: false,
            inset: inset && video,
            peaks: Default::default(),
            poster: poster.pixels.into(),
        }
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
            "asetpts=PTS-STARTPTS,aresample=48000,{noise}{voice}volume={:.4}{}",
            if self.muted {
                0.
            } else {
                f32::from(self.gain) * f32::from(self.mix.level) / 10000.
            },
            self.mix.filter(self.start)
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
        if let Some(rgb) = self.solid {
            return format!("Fondo #{rgb:06X}");
        }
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
    pub(crate) fn waveform_len(&self) -> usize {
        envelope_len(self.duration)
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
        let mut peaks = vec![0u8; self.waveform_len()];
        let mut buf = [0; 8192];
        let mut pos = 0u64;
        loop {
            let n = match stream.read(&mut buf) {
                Ok(0) => break,
                Ok(n) => n,
                Err(e) if e.kind() == io::ErrorKind::Interrupted => continue,
                Err(e) => {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(e);
                }
            };
            accumulate_peaks(&mut peaks, self.duration * 8, pos, &buf[..n]);
            pos += n as u64;
        }
        if !child.wait()?.success() {
            return Err(invalid());
        }
        Ok(peaks)
    }
}

// 60 columns per second at normal zoom, up to 256 KiB per source.
// At close zoom the timeline still fetches the visible samples at 8 kHz.
fn envelope_len(ms: u64) -> usize {
    (ms.saturating_mul(60).div_ceil(1000)).clamp(2048, 256 * 1024) as usize
}

// Split at exact bin boundaries, not at pipe read boundaries. Compute
// divisions once per bin and keep short transients even when zoomed out.
fn accumulate_peaks(peaks: &mut [u8], samples: u64, mut pos: u64, mut data: &[u8]) {
    let width = peaks.len() as u64;
    while !data.is_empty() {
        let i = (pos * width / samples).min(width - 1);
        let count = if i == width - 1 {
            data.len()
        } else {
            let boundary = ((i + 1) * samples).div_ceil(width);
            ((boundary - pos) as usize).min(data.len())
        };
        let peak = &mut peaks[i as usize];
        for &value in &data[..count] {
            *peak = (*peak).max(value.abs_diff(128));
        }
        data = &data[count..];
        pos += count as u64;
    }
}

#[test]
fn envelope_tracks_transients_across_uneven_reads_and_caps_long_sources() {
    assert_eq!(envelope_len(5000), 2048);
    assert_eq!(envelope_len(3600000), 216000);
    assert_eq!(envelope_len(86400000), 256 * 1024);
    let pcm: Vec<_> = (0..12345).map(|n| (n * 43 % 256) as u8).collect();
    for (samples, width) in [(12340, 739), (12345, 2048), (12000, 17000)] {
        let mut reference = vec![0u8; width];
        for (pos, byte) in pcm.iter().enumerate() {
            let i = (pos * width / samples).min(width - 1);
            reference[i] = reference[i].max(byte.abs_diff(128));
        }
        let mut result = vec![0; width];
        for (chunk, data) in pcm.chunks(127).enumerate() {
            accumulate_peaks(&mut result, samples as u64, (chunk * 127) as u64, data);
        }
        assert_eq!(result, reference);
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
        Pass {
            from: 0,
            duration: length(clips),
            fps: notes.fps() as u32,
            burn,
            grade: &notes.grade,
            export: true,
            still: false,
            accel: true,
        },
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
    let srt = stage.join("captions.ass");
    let table = stage.join("look.cube");
    let result = (|| {
        if notes.grade.color.enabled() {
            fs::write(&table, notes.grade.color.cube())?;
            cmd.current_dir(&stage);
        }
        if burn {
            let (w, h) = format.size();
            fs::write(&srt, notes.grade.ass(w as _, h as _, &notes.captions))?;
            cmd.current_dir(&stage);
        }
        run(cmd.arg(&tmp))?;
        publish(&tmp, dest)
    })();
    let _ = fs::remove_file(table);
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
            && clip.entry == Entry::Cut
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

#[derive(Clone, Copy)]
struct Pass<'a> {
    export: bool,
    from: u64,
    duration: u64,
    fps: u32,
    burn: bool,
    grade: &'a Grade,
    still: bool,
    accel: bool,
}

fn compose(
    exe: &Path,
    format: Export,
    clips: &[Clip],
    (w, h): (u32, u32),
    pass: Pass,
) -> io::Result<(std::process::Command, usize)> {
    let Pass {
        from,
        duration,
        fps,
        burn,
        grade,
        export,
        still,
        accel,
    } = pass;
    let mut cmd = ffmpeg(exe)?;
    cmd.args(["-nostdin", "-filter_complex_threads", "2"]);
    let mut graph = format!("color=c=black:s={w}x{h}:r={fps}:d={duration}ms[v0]");
    let mut audio = String::new();
    let mut audios = 0;
    let mut layer = 0;
    // Hold the last visible frame beneath the incoming layer. Do not read past
    // the trim, alter the timeline or extend audio into the following clip.
    let segments = render_segments(clips);
    let layers = segments
        .iter()
        .enumerate()
        .filter_map(|(idx, c)| {
            let hold = segments
                .get(idx + 1)
                .filter(|n| {
                    c.video
                        && n.video
                        && n.entry.holds()
                        && n.track == c.track
                        && n.at == c.finish()
                })
                .map_or(0, |n| n.entry_ms.min(n.end - n.start));
            if c.at >= from + duration || c.finish() + hold <= from || (still && !c.video) {
                return None;
            }
            let mut v = c.clone();
            let elapsed = from.saturating_sub(c.at);
            let mut skip = 0;
            if from >= c.finish() {
                // A seek inside a dissolve still needs the outgoing frame.
                v.audio = false;
                v.start = c.start.max(c.end.saturating_sub(250));
                skip = from - c.finish() + c.end - v.start;
            } else {
                v.start += elapsed;
            }
            v.at = c.at.saturating_sub(from);
            if still {
                v.audio = false;
            }
            v.end = v.end.min(v.start + duration - v.at + skip);
            Some((v, elapsed, hold, skip, c.entry_ms.min(c.end - c.start)))
        })
        .collect::<Vec<_>>();
    let accelerate = accel
        && !still
        && duration >= 500
        && layers.iter().filter(|l| l.0.video).count() <= 2
        && !matches!(
            std::env::var("PULSO_ENCODER").as_deref(),
            Ok("cpu" | "software")
        );
    let mut index = 0;
    for (c, elapsed, hold, skip, transition) in layers {
        let i = index;
        index += 1;
        let proxy = c
            .proxy
            .as_ref()
            .filter(|_| !export && !still && accel && c.video);
        if let Some(rgb) = c.solid {
            cmd.args([
                "-f",
                "lavfi",
                "-i",
                &format!(
                    "color=c=0x{rgb:06x}:s={w}x{h}:r={fps}:d={}ms",
                    c.end - c.start
                ),
            ]);
        } else if c.still_image() {
            cmd.args([
                "-protocol_whitelist",
                "file",
                "-f",
                "image2",
                "-pattern_type",
                "none",
                "-loop",
                "1",
                "-framerate",
                &fps.to_string(),
                "-t",
                &format!("{}ms", c.end - c.start),
                "-i",
            ])
            .arg(&c.path);
        } else {
            if accelerate && c.video && c.end - c.start >= 500 {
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
            .arg(proxy.unwrap_or(&c.path));
        }
        let audio_input = if c.audio && proxy.is_some() {
            index += 1;
            cmd.args([
                "-threads",
                "1",
                "-ss",
                &format!("{}ms", c.start),
                "-t",
                &format!("{}ms", c.end - c.start),
                "-protocol_whitelist",
                "file",
                "-i",
            ])
            .arg(&c.path);
            i + 1
        } else {
            i
        };
        if c.video {
            let chain = if c.inset {
                format!(
                    "[{i}:v:0]scale={}:{}:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1[base{i}]",
                    (w / 3) & !1,
                    (h / 3) & !1
                )
            } else if c.chroma > 0 || c.still_image() {
                format!(
                    "[{i}:v:0]scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1,format=yuva420p[base{i}]"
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
            let (mut filters, mut pos) = c.transform(margin);
            if c.chroma > 0 {
                filters.insert_str(
                    0,
                    &format!(
                        "format=yuva420p,chromakey=0x00ff00:0.{:02}:0.055,",
                        c.chroma
                    ),
                );
            }
            if elapsed < transition && c.entry != Entry::Cut {
                match c.entry {
                    Entry::Fade | Entry::Dissolve => {
                        let alpha = if c.entry == Entry::Dissolve {
                            "format=yuva420p,"
                        } else {
                            ""
                        };
                        let flag = if c.entry == Entry::Dissolve {
                            ":alpha=1"
                        } else {
                            ""
                        };
                        filters.push_str(&format!("{alpha}settb=AVTB,setpts=PTS-STARTPTS+{elapsed}/1000/TB,fade=t=in:st=0:d={transition}ms{flag},"));
                    }
                    Entry::Slide => {
                        pos = pos.replacen(
                            "x='",
                            &format!("x='W*clip(1-(t*1000+{elapsed}-{})/{transition},0,1)+", c.at),
                            1,
                        );
                    }
                    _ => {}
                }
            }
            if hold > 0 {
                // Some MP4 decoders report zero frame duration. Give tpad a
                // constant cadence or the outgoing image can drop to black.
                filters.push_str(&format!(
                    "setpts=PTS-STARTPTS,fps={fps}:round=up,tpad=stop_mode=clone:stop_duration={}ms,",
                    hold + 100
                ));
                if skip > 0 {
                    filters.push_str(&format!("trim=start={skip}ms,"));
                }
            }
            graph.push_str(&format!(";{chain};[base{i}]{filters}settb=AVTB,setpts=PTS-STARTPTS+{}/1000/TB[layer{i}];[v{layer}][layer{i}]overlay={pos}:repeatlast=0:eof_action=pass:enable='gte(t,{:.3})*lt(t,{:.3})'[v{}]",c.at,c.at as f64/1000.,(c.finish()+hold-skip) as f64/1000.,layer+1));
            layer += 1;
        }
        if c.audio {
            graph.push_str(&format!(
                ";[{audio_input}:a:0]{},adelay={}:all=1[a{i}]",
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
    if grade.glow > 0 {
        let sigma = (w as f32 / 130.).max(1.);
        let opacity = grade.glow as f32 * 0.004;
        graph.push_str(&format!(";[v{layer}]format=gbrp,split[sharp][halo];[halo]lutrgb=r='max(0,val-154)*2.5':g='max(0,val-180)':b=0,gblur=sigma={sigma:.2}[bloom];[sharp][bloom]blend=all_mode=screen:all_opacity={opacity:.3},format=yuv420p[v{}]",layer+1));
        layer += 1;
    }
    if grade.vignette > 0 {
        let angle = grade.vignette as f32 * 0.009;
        graph.push_str(&format!(
            ";[v{layer}]vignette=angle={angle:.3}[v{}]",
            layer + 1
        ));
        layer += 1;
    }
    if grade.grain > 0 {
        graph.push_str(&format!(
            ";[v{layer}]noise=c0s={}:c0f=t+u[v{}]",
            grade.grain,
            layer + 1
        ));
        layer += 1;
    }
    if export && grade.color.enabled() {
        graph.push_str(&format!(
            ";[v{layer}]lut3d=file=look.cube:interp=trilinear,format=yuv420p[v{}]",
            layer + 1
        ));
        layer += 1;
    }
    if burn {
        graph.push_str(&format!(
            ";[v{layer}]subtitles=filename=captions.ass[v{}]",
            layer + 1
        ));
        layer += 1;
    }
    let output = format!("[v{layer}]");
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
        if let Some(rgb) = c.solid {
            c.poster = Clip::solid(rgb).poster;
            continue;
        }
        if !media_file(&c.path) {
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
        if source.duration != c.duration || c.audio && !source.audio || c.video && !source.video {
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
    // Match the timeline's nearest-frame rule. A tick at 16 ms is the
    // second 60 Hz sample, not a repeat of the first followed by a skip.
    pub fn sample(&self, time: u64) -> u64 {
        let count = self.pixels.len() as u64 / (u64::from(self.w) * u64::from(self.h) * 4);
        let ms = time.saturating_sub(self.at).min(self.end - self.at);
        ((ms * self.rate + 500) / 1000).min(count.saturating_sub(1))
    }
    pub fn frame(&self, time: u64) -> &[u8] {
        let n = (self.w * self.h * 4) as usize;
        let start = self.sample(time) as usize * n;
        &self.pixels[start..start + n]
    }
}
/// Playback always has at most two blocks resident in the editor. At 60 fps
/// use a shorter block so enabling it doesn't double the size of the queue.
#[derive(Clone, Copy)]
pub enum View {
    Frame,
    Inspect,
    /// A short silent cache for scrubbing over adjacent frames.
    Jog(u64),
    Stream(u64),
}
pub fn preview(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    project_preview(exe, format, clips, at, View::Stream(RATE), Grade::default())
}
pub fn still(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    project_preview(exe, format, clips, at, View::Frame, Grade::default())
}
pub fn inspect_frame(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    project_preview(exe, format, clips, at, View::Inspect, Grade::default())
}
pub fn reduced(exe: &Path, format: Export, clips: &[Clip], at: u64) -> io::Result<Preview> {
    project_preview(exe, format, clips, at, View::Stream(12), Grade::default())
}
pub fn project_preview(
    exe: &Path,
    format: Export,
    clips: &[Clip],
    at: u64,
    view: View,
    grade: Grade,
) -> io::Result<Preview> {
    let (rate, long, limit, still) = match view {
        View::Jog(rate @ (30 | 60)) => (rate, 640, 200, false),
        View::Frame => (RATE, 384, 41, true),
        View::Inspect => (RATE, 1280, 41, true),
        View::Stream(rate @ (30 | 60)) => (rate, 480, 1000, false),
        View::Stream(rate @ (12 | 24)) => (rate, 384, 2000, false),
        _ => return Err(invalid()),
    };
    let duration = length(clips).saturating_sub(at).min(limit);
    if duration == 0 || clips.len() > MAX || !grade.valid() {
        return Err(invalid());
    }
    let short = long * 9 / 16;
    let (w, h) = if format.size().0 > format.size().1 {
        (long, short)
    } else {
        (short, long)
    };
    let pass = Pass {
        from: at,
        duration,
        fps: rate as u32,
        burn: false,
        grade: &grade,
        export: false,
        still,
        accel: true,
    };
    let decode = |pass: Pass| -> io::Result<Preview> {
        let mut silent = Vec::new();
        let inputs = if matches!(view, View::Jog(_)) {
            for clip in clips.iter().filter(|c| c.video) {
                let mut clip = clip.clone();
                clip.audio = false;
                silent.push(clip);
            }
            &silent[..]
        } else {
            clips
        };
        let (mut cmd, audio) = compose(exe, format, inputs, (w, h), pass)?;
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
            || out.stdout.len()
                > stride
                    * if still {
                        1
                    } else {
                        (duration * rate).div_ceil(1000) as usize + 1
                    }
            || out.stderr.len() > 384000
        {
            return Err(invalid());
        }
        let mut pixels = out.stdout;
        if grade.color.enabled() {
            for b in pixels.as_chunks_mut::<4>().0 {
                let [r, g, blue] = grade.color.rgb([b[2], b[1], b[0]].map(|v| v as f32 / 255.));
                b[..3].copy_from_slice(&[blue, g, r]);
            }
        }
        Ok(Preview {
            rate,
            at,
            end: at + duration,
            w,
            h,
            pixels,
            pcm: out.stderr,
        })
    };
    match decode(pass) {
        Err(_) if !still && (duration >= 500 || clips.iter().any(|c| c.proxy.is_some())) => {
            decode(Pass {
                accel: false,
                ..pass
            })
        }
        other => other,
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn playback_presents_each_sample_once_at_the_target_cadence() {
        for rate in [12, 24, 30, 60] {
            let preview = Preview {
                rate,
                at: 3050,
                end: 4050,
                w: 1,
                h: 1,
                pixels: (0..rate as u8).flat_map(|v| [v; 4]).collect(),
                pcm: vec![],
            };
            for i in 0..rate {
                let ms = preview.at + 1000 * i / rate;
                for jitter in -2..=2 {
                    assert_eq!(preview.frame(ms.saturating_add_signed(jitter))[0], i as u8);
                }
            }
            assert_eq!(preview.sample(preview.end), rate - 1);
        }
    }
    #[test]
    fn edits_preserve_other_edge_and_detached_tracks() {
        let mut v = Clip {
            path: "demo".into(),
            duration: 5000,
            track: None,
            angle: 0,
            entry: Entry::Cut,
            entry_ms: default_entry_ms(),
            curve: Curve::default(),
            at: 0,
            start: 0,
            end: 5000,
            video: true,
            audio: true,
            muted: false,
            gain: 100,
            mix: Mix::default(),
            solid: None,
            chroma: 0,
            proxy: None,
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
