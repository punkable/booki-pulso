use super::*;
pub fn frame(ms: u64) -> u64 {
    (ms * 30 + 500) / 1000
}
pub fn time(index: u64) -> u64 {
    index * 1000 / 30
}
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Key {
    pub ms: u64,
    pub zoom: i32,
    pub x: i32,
    pub y: i32,
    pub alpha: i32,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Curve {
    #[default]
    Linear,
    EaseIn,
    EaseOut,
    Smooth,
    Bezier(u8, u8),
}
impl Curve {
    pub fn next(self) -> Self {
        match self {
            Self::Linear => Self::EaseIn,
            Self::EaseIn => Self::EaseOut,
            Self::EaseOut => Self::Smooth,
            Self::Smooth | Self::Bezier(..) => Self::Linear,
        }
    }
    pub fn handles(self) -> (u8, u8) {
        match self {
            Self::Linear => (33, 67),
            Self::EaseIn => (0, 33),
            Self::EaseOut => (67, 100),
            Self::Smooth => (0, 100),
            Self::Bezier(a, b) => (a, b),
        }
    }
    pub fn sample(self, v: f64) -> f64 {
        match self {
            Self::Bezier(a, b) => {
                let s = 1. - v;
                3. * s * v * (s * f64::from(a) + v * f64::from(b)) / 100. + v * v * v
            }
            Self::Linear => v,
            Self::EaseIn => v * v,
            Self::EaseOut => v * (2. - v),
            Self::Smooth => v * v * (3. - 2. * v),
        }
    }
    fn expression(self, v: &str) -> String {
        match self {
            Self::Bezier(a, b) => format!("(3*(1-{v})*{v}*((1-{v})*{a}+{v}*{b})/100+pow({v},3))"),
            Self::Linear => v.to_string(),
            Self::EaseIn => format!("pow({v},2)"),
            Self::EaseOut => format!("(1-pow(1-{v},2))"),
            Self::Smooth => format!("(pow({v},2)*(3-2*{v}))"),
        }
    }
}
impl Clip {
    pub fn split(&self, pos: u64) -> Option<(Self, Self)> {
        if pos < self.at + MIN || pos + MIN > self.finish() {
            return None;
        }
        let (mut left, mut right) = (self.clone(), self.clone());
        left.end = self.start + pos - self.at;
        right.start = left.end;
        right.entry = Entry::Cut;
        right.at = pos;
        Some((left, right))
    }
    pub fn source_time(&self, pos: u64) -> u64 {
        (self.start + pos.saturating_sub(self.at)).min(self.end - 1)
    }
    pub fn key(&self, pos: u64) -> Key {
        let ms = self.source_time(pos);
        let mut value = Key {
            ms,
            zoom: 100,
            x: 0,
            y: 0,
            alpha: 100,
        };
        let i = self.keys.partition_point(|k| k.ms <= ms);
        if self.keys.is_empty() {
            return value;
        }
        let a = &self.keys[i.saturating_sub(1)];
        let b = &self.keys[i.min(self.keys.len() - 1)];
        let mix = |u: i32, v: i32| {
            if a.ms == b.ms {
                u
            } else {
                u + ((v - u) as f64 * self.curve.sample((ms - a.ms) as f64 / (b.ms - a.ms) as f64))
                    .round() as i32
            }
        };
        value.zoom = mix(a.zoom, b.zoom);
        value.x = mix(a.x, b.x);
        value.y = mix(a.y, b.y);
        value.alpha = mix(a.alpha, b.alpha);
        value
    }
    pub fn put_key(&mut self, k: Key) -> bool {
        match self.keys.binary_search_by_key(&k.ms, |v| v.ms) {
            Ok(i) => self.keys[i] = k,
            Err(i) if self.keys.len() < 16 => self.keys.insert(i, k),
            _ => return false,
        }
        true
    }
    pub(super) fn valid_keys(&self) -> bool {
        self.mix.valid(self.duration)
            && self.chroma <= 85
            && (self.chroma == 0 || self.video)
            && self.solid.is_none_or(|rgb| {
                rgb <= 0xffffff
                    && self.path.as_os_str().is_empty()
                    && self.video
                    && !self.audio
                    && self.duration == 86400000
                    && self.chroma == 0
            })
            && (!image_file(&self.path) || (self.video && !self.audio))
            && (100..=2000).contains(&self.entry_ms)
            && self.curve.handles().0 <= 100
            && self.curve.handles().1 <= 100
            && (-180..=180).contains(&self.angle)
            && self.track.is_none_or(|v| usize::from(v) < MAX)
            && self.keys.len() <= 16
            && self.keys.windows(2).all(|p| p[0].ms < p[1].ms)
            && self.keys.iter().all(|k| {
                k.ms < self.duration
                    && (10..=200).contains(&k.zoom)
                    && (-100..=100).contains(&k.x)
                    && (-100..=100).contains(&k.y)
                    && (0..=100).contains(&k.alpha)
            })
    }
    fn expr(&self, field: fn(&Key) -> i32, t: &str) -> String {
        let mut result = field(&self.keys[0]).to_string();
        for pair in self.keys.windows(2) {
            let (a, b) = (&pair[0], &pair[1]);
            let delta = field(b) - field(a);
            if delta != 0 {
                let v = format!(
                    "clip((({t})*1000+{}-{})/{},0,1)",
                    self.start,
                    a.ms,
                    b.ms - a.ms
                );
                result.push_str(&format!("+({delta})*{}", self.curve.expression(&v)));
            }
        }
        result
    }
    pub(super) fn transform(&self, margin: u32) -> (String, String) {
        let (mut x, mut y) = if self.inset {
            (format!("W-w-{margin}"), format!("H-h-{margin}"))
        } else {
            ("(W-w)/2".into(), "(H-h)/2".into())
        };
        let mut filters = String::new();
        if !self.keys.is_empty() {
            let t = format!("t-{}/1000", self.at);
            x += &format!("+W*({})/100", self.expr(|k| k.x, &t));
            y += &format!("+H*({})/100", self.expr(|k| k.y, &t));
            filters += "setpts=PTS-STARTPTS,";
            if self.keys.iter().any(|k| k.alpha != 100) {
                let opacity = self.expr(|k| k.alpha, "T");
                filters += &format!(
                    "format=yuva420p,geq=lum='lum(X,Y)':cb='cb(X,Y)':cr='cr(X,Y)':a='alpha(X,Y)*({opacity})/100',"
                );
            }
            if self.keys.iter().any(|k| k.zoom != 100) {
                let z = self.expr(|k| k.zoom, "t");
                filters += &format!(
                    "scale=w='max(2,2*trunc(iw*({z})/200))':h=-2:eval=frame:flags=bilinear,"
                );
            }
        }
        if self.angle != 0 {
            filters += &format!(
                "format=yuva420p,rotate={0}*PI/180:ow='rotw({0}*PI/180)':oh='roth({0}*PI/180)':c=none,",
                self.angle
            );
        }
        (filters, format!("x='{x}':y='{y}'"))
    }
    pub fn filmstrip(
        &self,
        exe: &Path,
        start: u64,
        stride: u64,
        count: usize,
    ) -> io::Result<Vec<u8>> {
        self.strip_at(exe, start, stride, count, 30)
    }
    pub fn strip_at(
        &self,
        exe: &Path,
        start: u64,
        stride: u64,
        count: usize,
        fps: u64,
    ) -> io::Result<Vec<u8>> {
        if !matches!(fps, 30 | 60)
            || !self.video
            || start >= self.duration
            || stride == 0
            || !(1..=64).contains(&count)
        {
            return Err(invalid());
        }
        if self.still_image() {
            if self.poster.len() != 192 * 108 * 4 {
                return Err(invalid());
            }
            let mut tile = Vec::with_capacity(96 * 54 * 4);
            for row in self.poster.as_chunks::<{ 192 * 4 }>().0.iter().step_by(2) {
                for pixel in row.as_chunks::<8>().0 {
                    tile.extend_from_slice(&pixel[..4]);
                }
            }
            return Ok(tile.repeat(count));
        }
        let mut cmd = ffmpeg(exe)?;
        cmd.args([
            "-nostdin",
            "-protocol_whitelist",
            "file",
            "-ss",
            &format!("{start}ms"),
            "-threads",
            "2",
            "-i",
        ])
        .arg(&self.path);
        let filters = format!(
            "setpts=PTS-STARTPTS,fps={fps}/{stride}:round=up,scale=96:54:force_original_aspect_ratio=decrease,pad=96:54:(ow-iw)/2:(oh-ih)/2"
        );
        let out = cmd
            .args([
                "-an",
                "-vf",
                &filters,
                "-frames:v",
                &count.to_string(),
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
        if !out.status.success() || out.stdout.len() % (96 * 54 * 4) != 0 {
            return Err(invalid());
        }
        Ok(out.stdout)
    }
}
/// Remove the time range from all overlapping layers and advance later material.
pub fn ripple(clips: &[Clip], a: u64, b: u64) -> Option<Vec<Clip>> {
    if b <= a {
        return None;
    }
    let mut next = Vec::new();
    for clip in clips {
        let end = clip.finish();
        if end <= a {
            next.push(clip.clone());
            continue;
        }
        if clip.at < a && a - clip.at >= MIN {
            let mut left = clip.clone();
            left.end = clip.start + a - clip.at;
            next.push(left)
        }
        if end > b && end - b >= MIN {
            let mut right = clip.clone();
            if clip.at < b {
                right.entry = Entry::Cut;
            }
            right.start += b.saturating_sub(clip.at);
            right.at = clip.at.max(b) - (b - a);
            next.push(right);
        }
    }
    (next.len() <= MAX).then_some(next)
}

impl Clip {
    pub fn transcribe(
        &self,
        exe: &Path,
        cli: &Path,
        model: &Path,
    ) -> io::Result<Vec<crate::notes::Caption>> {
        if !self.audio || !cli.is_absolute() || !model.is_absolute() {
            return Err(invalid());
        }
        let root = folder(&std::env::temp_dir(), "estudio-voz")?;
        let wav = root.join("clip.wav");
        let srt = root.join("clip.srt");
        let result = (|| {
            run(ffmpeg(exe)?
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
                    "-t",
                    &format!("{}ms", self.end - self.start),
                    "-vn",
                    "-map_metadata",
                    "-1",
                    "-ar",
                    "16000",
                    "-ac",
                    "1",
                    "-c:a",
                    "pcm_s16le",
                ])
                .arg(&wav))?;
            let mut cmd = std::process::Command::new(cli);
            #[cfg(windows)]
            {
                use std::os::windows::process::CommandExt;
                cmd.creation_flags(0x08000000);
            }
            run(cmd
                .current_dir(&root)
                .arg("-m")
                .arg(model)
                .args(["-l", "auto", "-osrt", "-of", "clip", "-f", "clip.wav"])
                .stdin(Stdio::null())
                .stdout(Stdio::null())
                .stderr(Stdio::null()))?;
            let mut captions = Notes::read(&srt)?;
            captions.retain_mut(|s| {
                s.at += self.at;
                s.end = (s.end + self.at).min(self.finish());
                s.at < s.end
            });
            if captions.is_empty() {
                return Err(invalid());
            }
            Ok(captions)
        })();
        let _ = fs::remove_file(wav);
        let _ = fs::remove_file(srt);
        let _ = fs::remove_dir(root);
        result
    }
}

impl Clip {
    /// Extract the selected audio interval only. Raw PCM carries no media tags.
    pub fn speech_pcm(&self, exe: &Path) -> io::Result<Vec<u8>> {
        let duration = self.end.saturating_sub(self.start);
        if !self.audio || self.gain == 0 || !(1..=crate::speech::MAX_MS).contains(&duration) {
            return Err(invalid());
        }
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
                "-t",
                &format!("{duration}ms"),
                "-map",
                "0:a:0",
                "-vn",
                "-sn",
                "-dn",
                "-map_metadata",
                "-1",
                "-af",
                &self.filters(),
                "-ac",
                "1",
                "-ar",
                "16000",
                "-f",
                "s16le",
                "pipe:1",
            ])
            .stdout(Stdio::piped())
            .output()?;
        if !out.status.success()
            || out.stdout.is_empty()
            || out.stdout.len() > duration as usize * 32
        {
            return Err(invalid());
        }
        Ok(out.stdout)
    }
}
