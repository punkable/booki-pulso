//! Video-only, disposable local copies. Documents cannot specify proxy paths.
use super::*;
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::atomic::{AtomicBool, Ordering},
    time::Duration,
};
#[derive(Clone)]
pub struct Proxy {
    key: u64,
    file: PathBuf,
    size: u64,
}
fn key(c: &Clip) -> io::Result<u64> {
    if !c.video || c.still_image() {
        return Err(invalid());
    }
    let meta = c.path.metadata()?;
    let mut h = DefaultHasher::new();
    ("540p-v1", &c.path, meta.len(), meta.modified()?, c.duration).hash(&mut h);
    Ok(h.finish())
}
fn existing(dir: &Path, id: u64) -> Option<Proxy> {
    let file = dir.join(format!("{id:016x}.mp4"));
    let meta = file.symlink_metadata().ok()?;
    (meta.is_file() && meta.len() > 128).then_some(Proxy {
        key: id,
        file,
        size: meta.len(),
    })
}
impl Proxy {
    pub fn total(copies: &[Self]) -> u64 {
        let mut seen = std::collections::HashSet::new();
        copies
            .iter()
            .filter(|v| seen.insert(v.key))
            .map(Self::size)
            .sum()
    }
    pub fn size(&self) -> u64 {
        self.size
    }
    pub fn applies(&self, c: &Clip) -> bool {
        key(c).ok() == Some(self.key)
            && self
                .file
                .symlink_metadata()
                .is_ok_and(|m| m.is_file() && m.len() == self.size)
    }
    pub fn attach(&self, c: &mut Clip) -> bool {
        if !self.applies(c) {
            return false;
        }
        c.proxy = Some(self.file.clone());
        true
    }
    pub fn build(exe: &Path, c: &Clip, dir: &Path, cancel: &AtomicBool) -> io::Result<Self> {
        const LIMIT: u64 = 4 * 1024 * 1024 * 1024;
        let id = key(c)?;
        if !dir.is_absolute() || cancel.load(Ordering::Relaxed) {
            return Err(invalid());
        }
        fs::create_dir_all(dir)?;
        let valid = |file: &Path| {
            probe(exe, file)
                .is_ok_and(|(s, a)| !a && ((s * 1000.).round() as u64).abs_diff(c.duration) <= 80)
        };
        if let Some(cache) = existing(dir, id) {
            if valid(&cache.file) {
                return Ok(cache);
            }
            return Err(invalid());
        }
        let used = crate::storage::files(dir, "mp4")
            .iter()
            .filter_map(|f| f.metadata().ok())
            .map(|m| m.len())
            .sum::<u64>();
        let budget = LIMIT.saturating_sub(used).min(1024 * 1024 * 1024);
        if budget < 1024 * 1024 {
            return Err(io::Error::other("proxy cache full"));
        }
        let stage = folder(dir, ".preview")?;
        let tmp = stage.join("video.mp4");
        let result = (|| {
            let mut child=ffmpeg(exe)?.args(["-nostdin","-protocol_whitelist","file","-threads","2","-i"]).arg(&c.path)
                .args(["-map","0:v:0","-map_metadata","-1","-map_chapters","-1","-an","-sn","-dn",
                    "-vf","scale=w='min(960,iw)':h='min(960,ih)':force_original_aspect_ratio=decrease:force_divisible_by=2:flags=bilinear",
                    "-fps_mode","passthrough","-c:v","libx264","-pix_fmt","yuv420p","-preset","veryfast","-crf","22","-g","15","-bf","0","-threads","2","-fs",&budget.to_string()])
                .arg(&tmp).spawn()?;
            loop {
                if cancel.load(Ordering::Relaxed) {
                    let _ = child.kill();
                    let _ = child.wait();
                    return Err(io::ErrorKind::Interrupted.into());
                }
                if let Some(status) = child.try_wait()? {
                    if !status.success() {
                        return Err(invalid());
                    }
                    break;
                }
                std::thread::sleep(Duration::from_millis(80));
            }
            if tmp.metadata()?.len() >= budget || !valid(&tmp) || key(c)? != id {
                return Err(invalid());
            }
            publish(&tmp, &dir.join(format!("{id:016x}.mp4")))?;
            existing(dir, id).ok_or_else(invalid)
        })();
        let _ = fs::remove_file(tmp);
        let _ = fs::remove_dir(stage);
        result
    }
}
