//! All edits use integer milliseconds. Only an explicit export writes a video.
use crate::Export;
use booki_media::{ffmpeg, folder, probe, publish, run};
use std::{
    fs, io,
    path::{Path, PathBuf},
    process::Stdio,
    sync::Arc,
};

#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    path: PathBuf,
    duration: u64,
    pub at: u64,
    pub start: u64,
    pub end: u64,
    pub video: bool,
    pub audio: bool,
    pub gain: u16,
    pub denoise: bool,
    pub voice: bool,
    pub inset: bool,
    pub peaks: Arc<Vec<u8>>,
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
const MIN: u64 = 100;
pub const MAX: usize = 12;

impl Clip {
    pub fn open(exe: &Path, path: &Path, inset: bool) -> io::Result<Self> {
        let path = path.canonicalize()?;
        let (seconds, audio) = probe(exe, &path)?;
        let duration = (seconds * 1000.).round() as u64;
        if !(MIN..=86_400_000).contains(&duration) {
            return Err(invalid());
        }
        Ok(Self {
            path,
            duration,
            at: 0,
            start: 0,
            end: duration,
            video: true,
            audio,
            gain: 100,
            denoise: false,
            voice: false,
            inset,
            peaks: Default::default(),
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
    if clips.is_empty()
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
            || c.gain > 200
            || (!c.audio && !c.video)
    }) {
        return Err(invalid());
    }
    let (w, h) = format.size();
    let duration = clips.iter().map(Clip::finish).max().ok_or_else(invalid)?;
    let mut cmd = ffmpeg(exe)?;
    cmd.args(["-nostdin", "-filter_complex_threads", "2"]);
    let mut graph = format!("color=c=black:s={w}x{h}:r=30:d={duration}ms[v0]");
    let mut audio = String::new();
    let mut audios = 0;
    let mut layer = 0;
    for (i, c) in clips.iter().enumerate() {
        cmd.args([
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
                    .filter()
                    .replace("[0:v:0]", &format!("[{i}:v:0]"))
                    .replace("[base]", &format!("[base{i}]"))
                    .replace("[fg]", &format!("[fg{i}]"))
                    .replace("[bg]", &format!("[bg{i}]"))
                    .replace("[back]", &format!("[back{i}]"))
                    .replace("[front]", &format!("[front{i}]"))
            };
            let pos = if c.inset { "W-w-32:H-h-32" } else { "0:0" };
            graph.push_str(&format!(";{chain};[base{i}]setpts=PTS-STARTPTS+{}/1000/TB[layer{i}];[v{layer}][layer{i}]overlay={pos}:repeatlast=0:eof_action=pass:enable='between(t,{:.3},{:.3})'[v{}]",c.at,c.at as f64/1000.,c.finish() as f64/1000.,layer+1));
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
    cmd.args(["-filter_complex", &graph, "-map", &format!("[v{layer}]")]);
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
        "-c:v",
        "libx264",
        "-pix_fmt",
        "yuv420p",
        "-preset",
        "veryfast",
        "-movflags",
        "+faststart",
    ]);
    let stage = folder(dest.parent().ok_or_else(invalid)?, ".estudio")?;
    let tmp = stage.join("timeline.mp4");
    let result = run(cmd.arg(&tmp)).and_then(|_| publish(&tmp, dest));
    let _ = fs::remove_file(tmp);
    let _ = fs::remove_dir(stage);
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn edits_preserve_other_edge_and_detached_tracks() {
        let mut v = Clip {
            path: "demo".into(),
            duration: 5000,
            at: 0,
            start: 0,
            end: 5000,
            video: true,
            audio: true,
            gain: 100,
            denoise: false,
            voice: false,
            inset: false,
            peaks: Default::default(),
        };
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
            100
        );
    }
}
