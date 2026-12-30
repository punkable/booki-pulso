//! Project-owned rendering choices. File paths and filter expressions never come from the project.
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub enum Entry {
    #[default]
    Cut,
    Fade,
    Dissolve,
    Slide,
}
impl Entry {
    pub const ALL: [Self; 4] = [Self::Cut, Self::Fade, Self::Dissolve, Self::Slide];
    pub fn name(self) -> &'static str {
        match self {
            Self::Cut => "Corte",
            Self::Fade => "Fundido",
            Self::Dissolve => "Disolver",
            Self::Slide => "Deslizar",
        }
    }
    pub fn holds(self) -> bool {
        matches!(self, Self::Dissolve | Self::Slide)
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub enum Type {
    #[default]
    Dialogue,
    Editorial,
    Amber,
    Contrast,
}
impl Type {
    pub const ALL: [Self; 4] = [Self::Dialogue, Self::Editorial, Self::Amber, Self::Contrast];
    pub fn name(self) -> &'static str {
        match self {
            Self::Dialogue => "Diálogo",
            Self::Editorial => "Editorial",
            Self::Amber => "Ámbar",
            Self::Contrast => "Contraste",
        }
    }
    pub fn family(self) -> &'static str {
        if self == Self::Editorial {
            "Georgia"
        } else {
            "Arial"
        }
    }
    // BGR for both COLORREF and ASS.
    pub fn ink(self) -> u32 {
        match self {
            Self::Dialogue => 0xf6f8fa,
            Self::Editorial => 0xdaf0ff,
            Self::Amber => 0x78d8ff,
            Self::Contrast => 0xffffff,
        }
    }
}

#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Grade {
    pub color: crate::color::Color,
    pub vignette: u8,
    pub glow: u8,
    pub motion: u8,
    pub face: Type,
    pub grain: u8,
    pub size: i8,
    pub lift: u8,
}
pub const EMPHASIS: u32 = 0xC6FF67;
impl Grade {
    pub fn fade_ms(&self, line: &crate::notes::Caption) -> u64 {
        if self.motion == 1 {
            (line.end.saturating_sub(line.at) / 3).min(160)
        } else {
            0
        }
    }
    // Estimated timing, never claim word alignment from a plain SRT.
    // Bound expansion in the generated ASS, skip very short or dense lines.
    pub fn accents(&self, line: &crate::notes::Caption) -> Vec<(u64, u64, std::ops::Range<usize>)> {
        if self.motion != 2 {
            return vec![];
        }
        let words: Vec<_> = line.text.split_whitespace().take(25).collect();
        let n = words.len() as u64;
        let span = line.end.saturating_sub(line.at);
        if n == 0 || n > 24 || span < 100 * n {
            return vec![];
        }
        let mut cursor = 0;
        words
            .into_iter()
            .enumerate()
            .map(|(i, w)| {
                let from = cursor + line.text[cursor..].find(w).unwrap();
                cursor = from + w.len();
                let time = |i: usize| line.at + span * i as u64 / n;
                (time(i), time(i + 1), from..cursor)
            })
            .collect()
    }

    pub fn valid(&self) -> bool {
        self.color.valid()
            && self.vignette <= 100
            && self.glow <= 100
            && self.motion <= 2
            && self.grain <= 24
            && (-2..=4).contains(&self.size)
            && self.lift <= 24
    }
    pub fn em(&self, w: i32, h: i32) -> i32 {
        let base = if h > w { w * 65 / 1000 } else { h * 54 / 1000 };
        (base * (100 + 10 * self.size as i32) / 100).max(10)
    }
    pub fn bottom(&self, w: i32, h: i32) -> i32 {
        h * (if h > w { 15 } else { 7 } + self.lift as i32) / 100
    }
    pub(crate) fn ass(&self, w: i32, h: i32, lines: &[crate::notes::Caption]) -> String {
        use std::fmt::Write;
        let font = self.face.family();
        let size = self.em(w, h);
        let margin = self.bottom(w, h);
        let bold = if self.face == Type::Editorial { 0 } else { -1 };
        let italic = if self.face == Type::Editorial { -1 } else { 0 };
        let ink = self.face.ink();
        let edge = (size / 24).max(1);
        let (border, stroke, outline) = if self.face == Type::Contrast {
            (3, edge * 3, "&H36000000")
        } else {
            (1, edge, "&H60000000")
        };
        let side = w * 6 / 100;
        let mut file = format!(
            "[Script Info]\nScriptType: v4.00+\nPlayResX: {w}\nPlayResY: {h}\nScaledBorderAndShadow: yes\nWrapStyle: 0\n[V4+ Styles]\nFormat: Name, Fontname, Fontsize, PrimaryColour, SecondaryColour, OutlineColour, BackColour, Bold, Italic, Underline, StrikeOut, ScaleX, ScaleY, Spacing, Angle, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding\nStyle: Dialogue,{font},{size},&H00{ink:06X},&H00FFFFFF,{outline},&H88000000,{bold},{italic},0,0,100,100,0,0,{border},{stroke},{edge},2,{side},{side},{margin},1\n[Events]\nFormat: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text\n"
        );
        let stamp = |cs: u64| {
            format!(
                "{}:{:02}:{:02}.{:02}",
                cs / 360000,
                cs / 6000 % 60,
                cs / 100 % 60,
                cs % 100
            )
        };
        for line in lines {
            // Never interpret pasted captions or model output as ASS commands.
            let plain = |text: &str| {
                text.replace('{', "｛")
                    .replace('}', "｝")
                    .replace('\\', "＼")
                    .replace(char::is_control, " ")
            };
            let mut emit = |start, end, body: String| {
                let _ = writeln!(
                    file,
                    "Dialogue: 0,{},{},Dialogue,,0,0,0,,{}",
                    stamp(start),
                    stamp(end),
                    body
                );
            };
            let mark = self.accents(line);
            if mark.is_empty() {
                let fade = self.fade_ms(line);
                let fx = if fade > 0 {
                    format!("{{\\fad({fade},{fade})}}")
                } else {
                    String::new()
                };
                emit(line.at / 10, line.end.div_ceil(10), fx + &plain(&line.text));
            } else {
                for (start, end, r) in mark {
                    let body = format!(
                        "{}{{\\1c&H{EMPHASIS:06X}&}}{}{{\\1c&H{ink:06X}&}}{}",
                        plain(&line.text[..r.start]),
                        plain(&line.text[r.clone()]),
                        plain(&line.text[r.end..])
                    );
                    emit(
                        start / 10,
                        if end == line.end {
                            end.div_ceil(10)
                        } else {
                            end / 10
                        },
                        body,
                    );
                }
            }
        }
        file
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn accent_ranges_survive_unicode_and_do_not_interpret_commands() {
        let mut g = Grade {
            motion: 2,
            ..Default::default()
        };
        let c = crate::notes::Caption {
            at: 10,
            end: 991,
            text: "Árbol 🎬  🎬 {\\pos}".into(),
        };
        let v = g.accents(&c);
        assert_eq!(v.len(), 4);
        assert_eq!(&c.text[v[2].2.clone()], "🎬");
        let ass = g.ass(1920, 1080, std::slice::from_ref(&c));
        assert_eq!(ass.matches("Dialogue: 0,").count(), 4);
        assert!(!ass.contains("\\pos"));
        g.motion = 1;
        assert!(g.ass(1920, 1080, &[c]).contains("\\fad(160,160)"));
    }
    #[test]
    fn caption_text_cannot_override_style() {
        let grade = Grade {
            face: Type::Editorial,
            ..Default::default()
        };
        let file = grade.ass(
            1920,
            1080,
            &[crate::notes::Caption {
                at: 0,
                end: 1201,
                text: "Hola {\\pos(2,4)}\nDialogue:".into(),
            }],
        );
        assert!(!file.contains("\\pos"));
        assert_eq!(
            file.lines().filter(|l| l.starts_with("Dialogue:")).count(),
            1
        );
        assert!(file.contains("Georgia") && file.contains("0:00:01.21"));
        assert!(
            !Grade {
                grain: 255,
                ..grade
            }
            .valid()
        );
    }
}
