//! Project export settings and target-size estimation.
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
        overlay: Option<&Path>,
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
        cmd.args([
            "-filter_complex",
            &graph,
            "-map",
            output,
            "-map",
            "0:a:0?",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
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
