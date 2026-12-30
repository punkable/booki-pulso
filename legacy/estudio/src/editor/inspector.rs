use super::*;
use booki_estudio::cinema::{Entry, Type};

const GRAIN: [u8; 4] = [0, 6, 12, 20];
const DURATION: [u64; 4] = [200, 400, 700, 1000];
#[derive(Clone, Copy)]
pub(super) struct EntryDrag {
    pub id: usize,
    pub from: (i32, i32),
    pub pointer: Option<(i32, i32)>,
}
impl Editor {
    pub fn transition_at(&self, x: i32, y: i32) -> Option<usize> {
        if !(LEFT..self.width).contains(&x) || !(self.top()..self.height - 28).contains(&y) {
            return None;
        }
        let row = self.scroll + ((y - self.top()) / ROW) as usize;
        self.clips.iter().position(|c| {
            let (a, b) = self.bounds(c);
            c.video && c.track.map(usize::from) == Some(row) && (a..b).contains(&x)
        })
    }
    pub fn entry_overlay(&self, c: Canvas) {
        let Some(EntryDrag {
            id,
            pointer: Some((x, y)),
            ..
        }) = self.entry_drag
        else {
            return;
        };
        let target = self.transition_at(x, y);
        let label = if let Some(i) = target {
            let clip = &self.clips[i];
            let (a, b) = self.bounds(clip);
            let left = a.max(LEFT);
            let top =
                self.top() + (clip.track.unwrap_or_default() as i32 - self.scroll as i32) * ROW;
            c.tint(
                rect(left, top + 3, (b - left).min(self.width - left), ROW - 6),
                GOLD,
                6,
                0.21,
            );
            c.block(rect(left, top + 3, 4, ROW - 6), GOLD, 2);
            format!("{}  ·  Entrada", Entry::ALL[id - 78].name())
        } else {
            "Suelta sobre un vídeo".into()
        };
        let tag = rect(
            (x - 97).clamp(0, (self.width - 194).max(0)),
            (y - 49).max(0),
            194,
            34,
        );
        c.block(tag, if target.is_some() { GOLD } else { CARD }, 8);
        c.center(tag, &label, if target.is_some() { BG } else { INK }, -13);
    }
    pub fn release_entry(&mut self, hwnd: HWND, x: i32, y: i32, accept: bool) {
        let Some(drag) = self.entry_drag.take() else {
            return;
        };
        unsafe {
            ReleaseCapture();
        }
        if !accept {
            return;
        }
        if drag.pointer.is_some() {
            let Some(i) = self.transition_at(x, y) else {
                return;
            };
            self.selected = i;
        } else if self.hit(x, y) != Some(drag.id) {
            return;
        }
        self.action(hwnd, drag.id);
    }

    pub fn subtitle(&self, c: Canvas, r: RECT) {
        if let Some(line) = self
            .notes
            .captions
            .iter()
            .find(|s| (s.at..s.end).contains(&self.player.pos))
        {
            let (w, h) = (r.right - r.left, r.bottom - r.top);
            if w < 30 || h < 30 {
                return;
            }
            let grade = &self.notes.grade;
            let safe = w * 6 / 100;
            let bottom = r.bottom - grade.bottom(w, h);
            let height = bottom - r.top - 6;
            c.clip(r);
            let at = self.player.pos;
            let fade = grade.fade_ms(line);
            let alpha = if fade > 0 {
                (at - line.at).min(line.end - at).min(fade) as f32 / fade as f32
            } else {
                1.
            };
            let word = grade
                .accents(line)
                .into_iter()
                .find(|(a, b, _)| (*a..*b).contains(&at))
                .map(|(_, _, range)| range);
            c.subtitle_fx(
                rect(r.left + safe, bottom - height, w - 2 * safe, height),
                &line.text,
                grade.face,
                grade.em(w, h),
                alpha,
                word,
            );
            c.unclip();
        }
    }
    pub fn adjust(&mut self, hwnd: HWND, id: usize) {
        if id == 65 {
            self.effects = !self.effects;
            return;
        }
        if id == 86 {
            if let Some(clip) = self.clips.get(self.selected) {
                self.seek(hwnd, clip.at.saturating_sub(450), true);
            }
            return;
        }
        if id == 87 {
            self.text_panel = true;
            return;
        }
        if id == 88 {
            if let Some(clip) = self.clips.get(self.selected) {
                self.seek(hwnd, clip.at, false);
            }
            return;
        }
        if id == 89 {
            if let Some(clip) = self.clips.get(self.selected) {
                self.seek(hwnd, clip.finish().saturating_sub(1), false);
            }
            return;
        }
        if self.clips.is_empty() {
            return;
        }
        let mut grade = self.notes.grade.clone();
        match id {
            90 => grade.motion = (grade.motion + 1) % 3,
            91..=93 => grade.motion = (id - 91) as u8,
            66..=69 => grade.face = Type::ALL[id - 66],
            70 => grade.size = (grade.size - 1).max(-2),
            71 => grade.size = (grade.size + 1).min(4),
            72 => grade.lift = grade.lift.saturating_sub(4),
            73 => grade.lift = (grade.lift + 4).min(24),
            74..=77 => grade.grain = GRAIN[id - 74],
            78..=85 => {
                let Some(clip) = self.clips.get(self.selected).filter(|c| c.video) else {
                    return;
                };
                let (mut entry, mut ms) = (clip.entry, clip.entry_ms);
                if id < 82 {
                    entry = Entry::ALL[id - 78];
                } else {
                    ms = DURATION[id - 82];
                }
                if entry == clip.entry && ms == clip.entry_ms {
                    return;
                }
                let at = clip.at
                    + if entry == Entry::Cut {
                        0
                    } else {
                        ms.min(clip.end - clip.start) / 2
                    };
                self.checkpoint();
                let clip = &mut self.clips[self.selected];
                clip.entry = entry;
                clip.entry_ms = ms;
                self.seek(hwnd, at, false);
                return;
            }
            _ => return,
        }
        if grade != self.notes.grade {
            let grain = grade.grain != self.notes.grade.grain;
            self.checkpoint();
            self.notes.grade = grade;
            if grain {
                self.seek(hwnd, self.player.pos, false);
            }
        }
    }

    // All panel hit regions are created with the same geometry as their previews.
    pub fn inspector_boxes(&self) -> Vec<(usize, RECT)> {
        let (_, x, d) = self.columns();
        let w = 180 + d;
        let b = self.top() - 80;
        let mut out = vec![];
        let tall = b >= 510;
        if self.text_panel {
            let step = if tall { 88 } else { 34 };
            for i in 0..4 {
                out.push((
                    66 + i as usize,
                    rect(
                        x + i % 2 * (w + 6) / 2,
                        120 + i / 2 * step,
                        (w - 6) / 2,
                        step - 5,
                    ),
                ));
            }
            let base = if tall { 307 } else { 190 };
            for j in 0..2 {
                for k in 0..2 {
                    out.push((
                        70 + (j * 2 + k) as usize,
                        rect(x + w - 102 + k * 74, base + j * 33, 28, 27),
                    ));
                }
            }
            for k in 0..4 {
                out.push((
                    74 + k as usize,
                    rect(x + k * (w + 4) / 4, base + 97, (w - 12) / 4, 28),
                ));
            }
            if b >= base + 205 {
                for k in 0..3 {
                    out.push((
                        91 + k as usize,
                        rect(x + k * (w + 6) / 3, base + 165, (w - 12) / 3, 30),
                    ))
                }
            } else {
                out.push((90, rect(x + w - 82, 73, 82, 29)))
            }
            return out;
        }
        let Some(clip) = self.clips.get(self.selected) else {
            return out;
        };
        if clip.video {
            let compact = b < 579;
            if compact {
                out.push((65, rect(x, 76, w - 89, 29)));
            }
            if !compact || self.effects {
                let y = if compact { 119 } else { 334 };
                let step = if d >= 90 { 4 } else { 2 };
                let row = if step == 4 { 64 } else { 31 };
                for k in 0..4 {
                    out.push((
                        78 + k as usize,
                        rect(
                            x + k % step * (w + 4) / step,
                            y + 30 + k / step * row,
                            (w + 4) / step - 4,
                            row - 4,
                        ),
                    ));
                    if clip.entry != Entry::Cut {
                        out.push((
                            82 + k as usize,
                            rect(x + k * (w + 4) / 4, y + 101, (w - 12) / 4, 27),
                        ));
                    }
                }
                out.push((86, rect(x, y + 136, w, 31)));
            }
        } else if b > 470 {
            for i in 0..2 {
                out.push((
                    88 + i as usize,
                    rect(x + i * (w + 6) / 2, 378, (w - 6) / 2, 32),
                ));
            }
        }
        if b >= 605 {
            out.push((87, rect(x, b - 88, w, 32)));
        }
        out
    }
    pub fn detail_only(&self) -> bool {
        self.effects
            && self.top() - 80 < 579
            && self.clips.get(self.selected).is_some_and(|c| c.video)
    }
    pub fn inspect(&self, c: Canvas) {
        let (_, x, d) = self.columns();
        let w = 180 + d;
        let b = self.top() - 80;
        let grade = &self.notes.grade;
        let tall = b >= 510;
        let clip = self.clips.get(self.selected);
        if self.text_panel {
            c.text(rect(x, 71, w, 35), "Subtítulos", INK, -17);
            c.block(rect(x, 110, w, 1), CARD, 0);
            let base = if tall { 307 } else { 190 };
            for (i, (label, v)) in [
                ("Tamaño", 100 + grade.size as i32 * 10),
                ("Altura", grade.lift as i32),
            ]
            .into_iter()
            .enumerate()
            {
                let y = base + 33 * i as i32;
                c.text(rect(x, y, w - 104, 27), label, DIM, 13);
                c.center(rect(x + w - 75, y, 48, 27), &format!("{v}%"), INK, -12);
            }
            c.text(rect(x, base + 66, w, 27), "Grano de película", INK, -14);
            if b >= base + 205 {
                c.text(rect(x, base + 136, w, 25), "Animación", INK, -14);
            }
            if b >= 595 {
                c.block(rect(x, 516, w, 1), LINE, 0);
                c.text(rect(x, 523, w, 28), "Salida", DIM, 13);
                c.text(
                    rect(x, 550, w, 28),
                    if self.notes.burn {
                        "Incrustados en el vídeo"
                    } else {
                        "Archivo SRT por separado"
                    },
                    INK,
                    -13,
                );
                if b > 620 {
                    c.text(rect(x, 582, w, 26), "Ritmo estimado por frase.", DIM, 12);
                }
            }
        } else if let Some(clip) = clip {
            if clip.video && (self.detail_only() || b >= 579) {
                let y = if self.detail_only() { 119 } else { 334 };
                c.block(rect(x, y - 5, w, 1), LINE, 0);
                c.text(rect(x, y, w, 26), "Entrada de vídeo", INK, -14);
                if clip.entry == Entry::Cut {
                    c.text(
                        rect(x, y + 101, w, 27),
                        "Corte directo sin transición",
                        DIM,
                        12,
                    );
                } else if w >= 250 {
                    c.text(
                        rect(x + w - 96, y, 96, 26),
                        &format!("{} ms", clip.entry_ms.min(clip.end - clip.start)),
                        DIM,
                        12,
                    );
                }
            } else if !clip.video && b > 470 {
                c.block(rect(x, 298, w, 1), LINE, 0);
                c.text(rect(x, 307, w, 26), "Intervalo de audio", INK, -14);
                c.text(
                    rect(x, 337, w, 26),
                    &format!(
                        "{:.2} s    ·    {} %",
                        (clip.end - clip.start) as f64 / 1000.,
                        clip.gain
                    ),
                    DIM,
                    13,
                );
                if b >= 605 {
                    c.block(rect(x, 434, w, 1), LINE, 0);
                    c.text(
                        rect(x, 448, w, 29),
                        "Arrastra la onda para cambiar el volumen.",
                        DIM,
                        12,
                    );
                }
            }
        }
        for (id, r) in self.inspector_boxes() {
            let hot = self.hover == Some(id);
            let selected = match id {
                66..=69 => grade.face == Type::ALL[id - 66],
                74..=77 => grade.grain == GRAIN[id - 74],
                78..=81 => clip.is_some_and(|t| t.entry == Entry::ALL[id - 78]),
                82..=85 => clip.is_some_and(|t| t.entry_ms == DURATION[id - 82]),
                91..=93 => grade.motion as usize == id - 91,
                65 => self.effects,
                _ => false,
            };
            let fg = if selected { GOLD } else { INK };
            c.surface(
                r,
                if hot {
                    LINE
                } else if selected {
                    0x293240
                } else {
                    CARD
                },
                if selected {
                    GOLD
                } else if hot {
                    DIM
                } else {
                    LINE
                },
                7,
            );
            let mut label = r;
            let mid = (r.left + r.right) / 2;
            let title = match id {
                65 => {
                    if self.effects {
                        "Volver"
                    } else {
                        "Entrada"
                    }
                }
                66..=69 => {
                    let face = Type::ALL[id - 66];
                    if tall {
                        let area = rect(r.left + 4, r.top + 4, r.right - r.left - 8, 50);
                        c.block(area, BG, 5);
                        c.subtitle(
                            rect(area.left + 3, area.top + 2, area.right - area.left - 6, 42),
                            "Aa",
                            face,
                            29,
                        );
                        label.top += 52;
                    }
                    face.name()
                }
                70 | 72 => "−",
                71 | 73 => "+",
                74..=77 => ["Sin", "Fino", "Medio", "Alto"][id - 74],
                78..=81 => {
                    if d >= 90 {
                        label.top += 31;
                        let y = r.top + 9;
                        c.block(rect(mid - 21, y, 42, 20), BG, 4);
                        let motion = if hot { self.fade.phase() } else { None };
                        for j in 0..16 {
                            let alpha = if let Some(t) = motion {
                                match id {
                                    78 => {
                                        if t >= 0.5 {
                                            1.
                                        } else {
                                            0.
                                        }
                                    }
                                    79 | 80 => t,
                                    _ => (t * 16. - j as f32).clamp(0., 1.),
                                }
                            } else {
                                match id {
                                    78 => {
                                        if j >= 8 {
                                            1.
                                        } else {
                                            0.
                                        }
                                    }
                                    79 | 80 => j as f32 / 15.,
                                    _ => {
                                        if j > 4 {
                                            1.
                                        } else {
                                            0.
                                        }
                                    }
                                }
                            };
                            c.tint(
                                rect(mid - 16 + j * 2, y + 3, 2, 14),
                                if id == 80 { MINT } else { GOLD },
                                1,
                                alpha,
                            );
                            if id == 80 || id == 78 {
                                c.tint(rect(mid - 16 + j * 2, y + 3, 2, 14), LILAC, 1, 1. - alpha);
                            }
                        }
                    }
                    Entry::ALL[id - 78].name()
                }
                82..=85 => ["0,2 s", "0,4 s", "0,7 s", "1 s"][id - 82],
                86 => "Ver desde el corte",
                87 => "Subtítulos y grano",
                88 => "Ir al inicio",
                89 => "Ir al final",
                90..=93 => ["Fijo", "Fundido", "Énfasis"][if id == 90 {
                    grade.motion as usize
                } else {
                    id - 91
                }],
                _ => "",
            };
            c.center(
                label,
                title,
                fg,
                if label.right - label.left < 75 {
                    -11
                } else {
                    -13
                },
            );
        }
    }
}
