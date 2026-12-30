//! Project-local markers and plain-text SubRip captions.
use serde::{Deserialize, Serialize};
use std::{fs, io, path::Path};
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Notes {
    pub grade: crate::cinema::Grade,
    pub sixty: bool,
    pub burn: bool,
    pub marks: Vec<u64>,
    pub captions: Vec<Caption>,
}
#[derive(Clone, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Caption {
    pub at: u64,
    pub end: u64,
    pub text: String,
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn parse_stamp(s: &str) -> Option<u64> {
    let mut p = s.trim().split([':', ',', '.']);
    let (h, m, s, ms) = (
        p.next()?.parse::<u64>().ok()?,
        p.next()?.parse::<u64>().ok()?,
        p.next()?.parse::<u64>().ok()?,
        p.next()?.parse::<u64>().ok()?,
    );
    if h > 48 || m >= 60 || s >= 60 || ms >= 1000 || p.next().is_some() {
        return None;
    }
    Some(((h * 60 + m) * 60 + s) * 1000 + ms)
}
fn stamp(t: u64) -> String {
    format!(
        "{:02}:{:02}:{:02},{:03}",
        t / 3600000,
        t / 60000 % 60,
        t / 1000 % 60,
        t % 1000
    )
}
impl Notes {
    pub fn fps(&self) -> u64 {
        if self.sixty { 60 } else { 30 }
    }
    pub fn frame(&self, ms: u64) -> u64 {
        (ms * self.fps() + 500) / 1000
    }
    pub fn time(&self, index: u64) -> u64 {
        index * 1000 / self.fps()
    }
    pub fn valid(&self) -> bool {
        self.grade.valid()
            && self.marks.len() <= 512
            && self.marks.iter().all(|m| *m <= 172800000)
            && self.captions.len() <= 2000
            && self.captions.iter().all(|c| {
                c.at < c.end && c.end <= 172800000 && c.text.len() <= 2048 && !c.text.contains('\0')
            })
    }
    pub fn read(path: &Path) -> io::Result<Vec<Caption>> {
        use io::Read;
        let mut s = String::new();
        fs::File::open(path)?.take(131073).read_to_string(&mut s)?;
        if s.len() > 131072 {
            return Err(invalid());
        }
        let mut notes = Notes::default();
        let clean = s.trim_start_matches('\u{feff}').replace("\r\n", "\n");
        for part in clean.split("\n\n").filter(|p| !p.trim().is_empty()) {
            let mut lines = part.trim().lines();
            let mut range = lines.next().ok_or_else(invalid)?;
            if !range.contains("-->") {
                range = lines.next().ok_or_else(invalid)?
            }
            let (a, b) = range.split_once("-->").ok_or_else(invalid)?;
            let text = lines.collect::<Vec<_>>().join(" ");
            if text.trim().is_empty() {
                return Err(invalid());
            }
            notes.captions.push(Caption {
                at: parse_stamp(a).ok_or_else(invalid)?,
                end: parse_stamp(b).ok_or_else(invalid)?,
                text,
            });
        }
        if !notes.valid() || notes.captions.is_empty() {
            return Err(invalid());
        }
        notes.captions.sort_by_key(|c| c.at);
        Ok(notes.captions)
    }
    pub fn write(&self, path: &Path) -> io::Result<()> {
        use io::Write;
        if !path
            .extension()
            .is_some_and(|v| v.eq_ignore_ascii_case("srt"))
            || self.captions.is_empty()
        {
            return Err(invalid());
        }
        let mut file = fs::File::create_new(path)?;
        for (i, c) in self.captions.iter().enumerate() {
            writeln!(
                file,
                "{}\n{} --> {}\n{}\n",
                i + 1,
                stamp(c.at),
                stamp(c.end),
                c.text
            )?
        }
        Ok(())
    }
    pub fn cut(&mut self, a: u64, b: u64) {
        let shift = |p: u64| p.min(a) + p.saturating_sub(b);
        self.marks.retain(|m| !(a..b).contains(m));
        for m in &mut self.marks {
            *m = shift(*m)
        }
        self.captions.retain_mut(|c| {
            c.at = shift(c.at);
            c.end = shift(c.end);
            c.at < c.end
        });
    }
}
#[test]
fn subtitle_roundtrip_and_ripple() {
    let root = booki_media::folder(&std::env::temp_dir(), "captions").unwrap();
    let p = root.join("text.srt");
    fs::write(&p,"1\r\n00:00:00,500 --> 00:00:01,500\r\nUna frase\r\n\r\n2\r\n00:00:02,000 --> 00:00:03,000\r\nOtra frase").unwrap();
    let mut n = Notes {
        marks: vec![1000, 2000],
        captions: Notes::read(&p).unwrap(),
        ..Default::default()
    };
    n.cut(500, 1500);
    assert_eq!(n.marks, [1000]);
    assert_eq!(n.captions.len(), 1);
    assert_eq!(n.captions[0].at, 1000);
    let file = root.join("new.srt");
    n.write(&file).unwrap();
    assert!(n.write(&file).is_err());
    assert_eq!(Notes::read(&file).unwrap()[0].text, "Otra frase");
    fs::remove_dir_all(root).unwrap();
}

/// The executable and weights are machine preferences, never project fields.
pub fn local_model() -> Option<(std::path::PathBuf, std::path::PathBuf)> {
    let get = |name| {
        std::env::var_os(name)
            .map(std::path::PathBuf::from)
            .filter(|p| p.is_absolute() && p.is_file())
    };
    Some((get("BOOKI_WHISPER_CLI")?, get("BOOKI_WHISPER_MODEL")?))
}
