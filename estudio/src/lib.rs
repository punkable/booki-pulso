//! Project export settings and target-size estimation.
pub mod notes;
pub mod silence;
pub mod speech;
pub mod storage;
pub mod timeline;
use booki_media::{Aspect, Resolution, dimensions};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    FitBlur,
    Crop,
    FitColor,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export {
    pub aspect: Aspect,
    pub resolution: Resolution,
    pub frame: Frame,
}
impl Export {
    pub fn vertical(resolution: Resolution) -> Self {
        Self {
            aspect: Aspect::Portrait,
            resolution,
            frame: Frame::FitBlur,
        }
    }
    pub fn size(self) -> (u32, u32) {
        dimensions(self.resolution, self.aspect)
    }
}
/// Decimal MB and kb/s. Leave 5% for muxing and rate variation.
/// The final file still needs to be checked against the requested limit.
pub fn video_kbps(limit_mb: u32, duration_ms: u64, audio_kbps: u32) -> Option<u32> {
    let budget = u64::from(limit_mb) * 7_600_000;
    let video = budget
        .checked_div(duration_ms)?
        .checked_sub(u64::from(audio_kbps))?;
    u32::try_from(video).ok().filter(|v| *v > 0)
}
#[test]
fn vertical_preserves_the_whole_image() {
    let e = Export::vertical(Resolution::FullHd);
    assert_eq!(e.frame, Frame::FitBlur);
    assert_eq!(e.size(), (1080, 1920));
}
#[test]
fn budget_accounts_for_sound_and_rejects_impossible_targets() {
    assert_eq!(video_kbps(50, 100_000, 192), Some(3608));
    assert_eq!(video_kbps(1, 100_000, 192), None);
    assert_eq!(video_kbps(50, 0, 192), None);
    assert_eq!(video_kbps(0, 1000, 0), None);
}

use booki_media::{ffmpeg, folder, publish, run};
use std::{fs, io, path::Path};

#[derive(Clone, Copy, Debug, Default)]
pub struct Trim {
    pub start_ms: u64,
    pub end_ms: Option<u64>,
}
impl Export {
    pub fn filter(self) -> String {
        let (w, h) = self.size();
        self.filter_size(w, h)
    }
    fn filter_size(self, w: u32, h: u32) -> String {
        let fit = format!(
            "scale={w}:{h}:force_original_aspect_ratio=decrease:force_divisible_by=2,setsar=1"
        );
        let fill = format!(
            "scale={w}:{h}:force_original_aspect_ratio=increase:force_divisible_by=2,crop={w}:{h},setsar=1"
        );
        match self.frame {
            Frame::FitBlur => format!(
                "[0:v:0]split=2[back][front];[back]{fill},gblur=sigma=28[bg];[front]{fit}[fg];[bg][fg]overlay=(W-w)/2:(H-h)/2:shortest=1[base]"
            ),
            Frame::FitColor => format!("[0:v:0]{fit},pad={w}:{h}:(ow-iw)/2:(oh-ih)/2[base]"),
            Frame::Crop => format!("[0:v:0]{fill}[base]"),
        }
    }
    pub fn render(
        self,
        exe: &Path,
        input: &Path,
        dest: &Path,
        trim: Trim,
        (overlay, music): (Option<&Path>, Option<&Path>),
        limit: Option<u32>,
    ) -> io::Result<()> {
        if dest.exists() || !input.is_file() || trim.end_ms.is_some_and(|end| end <= trim.start_ms)
        {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut cmd = ffmpeg(exe)?;
        cmd.args([
            "-nostdin",
            "-filter_complex_threads",
            "2",
            "-ss",
            &format!("{}ms", trim.start_ms),
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(input.canonicalize()?);
        let mut graph = self.filter();
        let output = if let Some(layer) = overlay {
            cmd.args(["-protocol_whitelist", "file", "-i"])
                .arg(layer.canonicalize()?);
            graph.push_str(&format!(";[1:v:0]scale={}:-2[over];[base][over]overlay=W-w-32:H-h-32:eof_action=repeat[out]",self.size().0/4));
            "[out]"
        } else {
            "[base]"
        };
        let audio = if let Some(song) = music {
            let index = if overlay.is_some() { 2 } else { 1 };
            let (duration, has_audio) = probe(exe, input)?;
            cmd.args(["-stream_loop", "-1", "-protocol_whitelist", "file", "-i"])
                .arg(song.canonicalize()?);
            graph += &format!(
                ";[{index}:a:0]volume=0.22,atrim=duration={duration},asetpts=PTS-STARTPTS[music]"
            );
            if has_audio {
                graph += ";[0:a:0][music]amix=inputs=2:duration=first:normalize=0,alimiter=limit=0.95[mix]";
                "[mix]"
            } else {
                cmd.arg("-shortest");
                "[music]"
            }
        } else {
            "0:a:0?"
        };
        cmd.args(["-filter_complex", &graph, "-map", output, "-map", audio])
            .args(booki_media::encoder(exe, self.size(), "30", false))
            .args([
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-map_metadata",
                "-1",
                "-map_chapters",
                "-1",
                "-movflags",
                "+faststart",
            ]);
        if let Some(end) = trim.end_ms {
            cmd.args(["-t", &format!("{}ms", end - trim.start_ms)]);
        }
        if let Some(mb) = limit {
            let duration = trim.end_ms.ok_or(io::ErrorKind::InvalidInput)? - trim.start_ms;
            let kbps = video_kbps(mb, duration, 192).ok_or(io::ErrorKind::InvalidInput)?;
            cmd.args(["-b:v", &format!("{kbps}k")]);
        }
        let stage = folder(
            dest.parent().ok_or(io::ErrorKind::InvalidInput)?,
            ".estudio",
        )?;
        let tmp = stage.join("video.mp4");
        let result = run(cmd.arg(&tmp)).and_then(|_| {
            if let Some(mb) = limit
                && fs::metadata(&tmp)?.len() > u64::from(mb) * 1_000_000
            {
                return Err(io::Error::other("size limit exceeded"));
            }
            publish(&tmp, dest)
        });
        let _ = fs::remove_file(tmp);
        let _ = fs::remove_dir(stage);
        result
    }
}

#[derive(Clone, Copy, Debug)]
pub enum Transition {
    Fade,
    Dissolve,
    Slide,
}

use booki_media::probe;
impl Export {
    /// Normalize clocks, pixel formats and stream layouts before joining two clips.
    pub fn join(
        self,
        exe: &Path,
        clips: [&Path; 2],
        dest: &Path,
        style: Transition,
        ms: u32,
    ) -> io::Result<()> {
        if dest.exists() || !(100..=3000).contains(&ms) {
            return Err(io::ErrorKind::InvalidInput.into());
        }
        let mut cmd = ffmpeg(exe)?;
        cmd.args(["-nostdin", "-filter_complex_threads", "2"]);
        let mut graph = String::new();
        let mut durations = [0.; 2];
        let seconds = f64::from(ms) / 1000.;
        for (i, clip) in clips.iter().enumerate() {
            let (duration, sound) = probe(exe, clip)?;
            if duration <= seconds {
                return Err(io::ErrorKind::InvalidInput.into());
            }
            durations[i] = duration;
            cmd.args(["-protocol_whitelist", "file", "-i"])
                .arg(clip.canonicalize()?);
            let filter = self.filter().replace("[0:v:0]", &format!("[{i}:v:0]"));
            let filter = ["back", "front", "bg", "fg", "base"]
                .iter()
                .fold(filter, |text, label| {
                    text.replace(&format!("[{label}]"), &format!("[{label}{i}]"))
                });
            graph += &format!("{filter};[base{i}]format=yuv420p,setpts=PTS-STARTPTS,fps=30[v{i}];");
            let audio = if sound {
                format!("[{i}:a:0]aresample=48000,aformat=channel_layouts=stereo,apad")
            } else {
                "anullsrc=r=48000:cl=stereo".into()
            };
            graph += &format!("{audio},atrim=duration={duration},asetpts=PTS-STARTPTS[a{i}];");
        }
        let trans = match style {
            Transition::Fade => "fadeblack",
            Transition::Dissolve => "fade",
            Transition::Slide => "slideleft",
        };
        graph += &format!(
            "[v0][v1]xfade=transition={trans}:duration={seconds}:offset={:.6}[v];[a0][a1]acrossfade=d={seconds}[a]",
            durations[0] - seconds
        );
        cmd.args(["-filter_complex", &graph, "-map", "[v]", "-map", "[a]"])
            .args(booki_media::encoder(exe, self.size(), "30", false))
            .args([
                "-pix_fmt",
                "yuv420p",
                "-c:a",
                "aac",
                "-b:a",
                "192k",
                "-map_metadata",
                "-1",
                "-map_chapters",
                "-1",
                "-movflags",
                "+faststart",
            ]);
        let stage = folder(
            dest.parent().ok_or(io::ErrorKind::InvalidInput)?,
            ".estudio",
        )?;
        let tmp = stage.join("combined.mp4");
        let result = run(cmd.arg(&tmp)).and_then(|_| publish(&tmp, dest));
        let _ = fs::remove_file(tmp);
        let _ = fs::remove_dir(stage);
        result
    }
}

pub mod cinema;
pub mod color;
