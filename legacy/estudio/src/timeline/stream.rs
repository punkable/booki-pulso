//! Bounded preview transport. Keep the same decoders, resamplers and filter
//! graph across successive presentation blocks. No temporary media files.
use super::*;
use std::{io::Read, sync::mpsc, time::Duration};

pub struct Stream {
    pub rate: u64,
    pub wide: bool,
    pub grade: Grade,
}
impl Stream {
    pub fn pump(
        &self,
        exe: &Path,
        format: Export,
        clips: &[Clip],
        mut at: u64,
        send: &mpsc::SyncSender<io::Result<Preview>>,
    ) -> io::Result<()> {
        if !matches!(self.rate, 24 | 30 | 60)
            || self.grade.color.enabled()
            || !self.grade.valid()
            || clips.len() > MAX
        {
            return Err(invalid());
        }
        let length = length(clips);
        let mut continuous = true;
        while at < length {
            let finish = (at + 6000).min(length);
            // Avoid opening dozens of short cuts at once.
            let inputs = clips
                .iter()
                .filter(|c| c.at < finish && c.finish() + 2000 > at)
                .count();
            if continuous && inputs <= 8 && finish - at >= 500 {
                let pass = Pass {
                    from: at,
                    duration: finish - at,
                    fps: self.rate as u32,
                    burn: false,
                    grade: &self.grade,
                    export: false,
                    still: false,
                    accel: true,
                };
                let status = self.segment(exe, format, clips, pass, |v| {
                    let end = v.end;
                    send.send(Ok(v))
                        .map_err(|_| io::Error::from(io::ErrorKind::Interrupted))?;
                    at = end;
                    Ok(())
                });
                if status.is_ok() {
                    continue;
                }
                if status.is_err_and(|e| e.kind() == io::ErrorKind::Interrupted) {
                    return Ok(());
                }
                continuous = false;
                if at >= length {
                    break;
                }
            }
            let block = project_preview(
                exe,
                format,
                clips,
                at,
                View::Stream(self.rate),
                self.grade.clone(),
            )?;
            at = block.end;
            if send.send(Ok(block)).is_err() {
                break;
            }
        }
        Ok(())
    }
    fn segment(
        &self,
        exe: &Path,
        fmt: Export,
        clips: &[Clip],
        pass: Pass<'_>,
        mut emit: impl FnMut(Preview) -> io::Result<()>,
    ) -> io::Result<()> {
        let (from, duration, rate) = (pass.from, pass.duration, self.rate);
        let ms = if rate == 24 { 250 } else { 200 };
        let (a, b) = if self.wide { (960, 540) } else { (640, 360) };
        let (w, h) = if fmt.size().0 > fmt.size().1 {
            (a, b)
        } else {
            (b, a)
        };
        let (mut cmd, audio) = compose(exe, fmt, clips, (w, h), pass)?;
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
        let mut child = cmd.stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
        let mut video = child.stdout.take().unwrap();
        let mut sound = child.stderr.take().unwrap();
        let (tx, rx) = mpsc::channel();
        // Drain PCM concurrently even when the presentation queue is full.
        // The six-second ceiling caps this side of the pipe at 1.15 MB.
        let reader = std::thread::spawn(move || {
            if audio > 0 {
                for pos in (0..duration).step_by(ms as usize) {
                    let mut data = vec![0; ((duration - pos).min(ms) * 192) as usize];
                    if sound.read_exact(&mut data).is_err() || tx.send(data).is_err() {
                        break;
                    }
                }
            }
        });
        let result: io::Result<()> = (|| {
            for pos in (0..duration).step_by(ms as usize) {
                let size = (duration - pos).min(ms);
                let frames = (size * rate).div_ceil(1000);
                let mut pixels = vec![0; (frames * u64::from(w * h * 4)) as usize];
                video.read_exact(&mut pixels)?;
                let pcm = if audio > 0 {
                    rx.recv_timeout(Duration::from_millis(900))
                        .map_err(|_| invalid())?
                } else {
                    vec![]
                };
                emit(Preview {
                    rate,
                    at: from + pos,
                    end: from + pos + size,
                    w,
                    h,
                    pixels,
                    pcm,
                })?;
            }
            Ok(())
        })();
        drop(video);
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait();
        let _ = reader.join();
        result?;
        if !status?.success() {
            return Err(invalid());
        }
        Ok(())
    }
}
