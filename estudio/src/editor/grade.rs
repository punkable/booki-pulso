//! Colour workspace. Preview changes without altering any source video.
use super::*;
use booki_estudio::{
    cinema::Grade,
    color::{Color, NAMES, PRESETS},
};
const LABELS: [&str; 12] = [
    "Exposición",
    "Contraste",
    "Temperatura",
    "Saturación",
    "Sombras",
    "Luces",
    "Rojo",
    "Verde",
    "Azul",
    "Viñeta",
    "Halo",
    "Grano",
];
const RGB: [u32; 3] = [0x8b87ff, 0xb9eb82, 0xffad82];
type Looks = (std::sync::Arc<Vec<u8>>, [Vec<u8>; 4]);
#[derive(Default)]
pub(super) struct Grading {
    pub open: bool,
    looks: std::cell::RefCell<Option<Looks>>,
    pub compare: bool,
    pub tab: usize,
    pub drag: Option<(usize, Grade)>,
}
fn val(g: &Grade, k: usize) -> i32 {
    match k {
        9 => g.vignette as _,
        10 => g.glow as _,
        11 => g.grain as _,
        _ => g.color.adjust[k] as _,
    }
}
fn range(k: usize) -> (i32, i32) {
    match k {
        11 => (0, 24),
        9 | 10 => (0, 100),
        _ => (-100, 100),
    }
}
impl Editor {
    pub fn work_tabs(&self) -> Vec<(usize, RECT, &'static str)> {
        let w = self.width;
        if w >= 1740 {
            return [
                (3000, "Montaje"),
                (3100, "Mezcla"),
                (3001, "Color"),
                (3002, "Texto"),
            ]
            .into_iter()
            .enumerate()
            .map(|(i, (id, t))| (id, rect(w / 2 - 164 + i as i32 * 82, 9, 79, 35), t))
            .collect();
        }
        let mut tabs = vec![(
            3100,
            rect(601, 9, 95, 35),
            if self.mixer.open { "Montaje" } else { "Mezcla" },
        )];
        if !self.mixer.open {
            tabs.push((
                3001,
                rect(236 + self.side(), 70, 102, 27),
                if self.grade.open { "Montaje" } else { "Color" },
            ));
        }
        tabs
    }
    pub fn grade_boxes(&self) -> Vec<(usize, RECT)> {
        let (m, x, d) = self.columns();
        let w = 180 + d;
        let b = self.top() - 80;
        let mut out = vec![];
        if !self.grade.open {
            return out;
        }
        let tall = b >= 540;
        let step = if tall { (w * 9 / 32 + 22).min(120) } else { 39 };
        out.push((3003, rect(m, 110, w, 30)));
        for k in 0..4 {
            out.push((
                3004 + k as usize,
                rect(
                    m + (k % 2) * (w + 8) / 2,
                    149 + (k / 2) * step,
                    (w - 8) / 2,
                    step - 7,
                ),
            ));
        }
        out.push((3008, rect(m, 150 + 2 * step, w, 32)));
        out.push((3009, rect(m, b - 48, w, 32)));
        let tabs = ["Luz", "RGB", "Película"];
        for i in 0..tabs.len() {
            out.push((
                3010 + i,
                rect(x + i as i32 * (w + 3) / 3, 112, (w - 6) / 3, 29),
            ))
        }
        let (start, count, y) = match self.grade.tab {
            0 => (0, 6, 150),
            1 => (6, 3, if tall { 354 } else { (b - 150).max(176) }),
            _ => (9, 3, 154),
        };
        let gap = ((b - y - 16) / count).min(if self.grade.tab == 0 && b >= 622 {
            54
        } else {
            56
        });
        for k in 0..count {
            out.push((
                3020 + (start + k) as usize,
                rect(x, y + k * gap, w, gap - 2),
            ))
        }
        if self.grade.tab == 0 && b >= 622 {
            for k in 0..3 {
                out.push((3029 + k as usize, rect(x, 523 + k * 38, w, 36)))
            }
        }
        out.push((3032, rect(x + w - 75, 73, 75, 26)));
        out
    }
    pub fn grade_action(&mut self, hwnd: HWND, id: usize) {
        match id {
            3000..=3002 => {
                self.grade.open = id == 3001 && !self.grade.open;
                self.grade.compare = false;
                self.text_panel = id == 3002;
                self.effects = false;
                if self.text_panel {
                    self.action(hwnd, 19)
                }
            }
            3003..=3007 if !self.clips.is_empty() => {
                self.checkpoint();
                self.grade.compare = false;
                self.notes.grade.color = Color {
                    adjust: PRESETS[id - 3003],
                    ..Default::default()
                };
            }
            3008 if !self.clips.is_empty() => {
                self.player.pause(hwnd);
                if let Some(path) = choose_kind(hwnd, false, true, None, true) {
                    self.status = "Leyendo LUT…";
                    self.job(hwnd, move || Color::import(&path).map(Done::Lut))
                }
            }
            3009 => self.grade.compare = !self.grade.compare,
            3010..=3012 => self.grade.tab = id - 3010,
            3032 if !self.clips.is_empty() => {
                self.checkpoint();
                let g = &mut self.notes.grade;
                g.color = Color::default();
                g.vignette = 0;
                g.glow = 0;
                g.grain = 0;
                self.grade.compare = false;
                self.seek(hwnd, self.player.pos, false)
            }
            _ => {}
        }
    }
    pub fn reset_grade(&mut self, hwnd: HWND, k: usize) {
        if self.clips.is_empty() || val(&self.notes.grade, k) == 0 {
            return;
        }
        self.checkpoint();
        self.grade.compare = false;
        let g = &mut self.notes.grade;
        match k {
            9 => g.vignette = 0,
            10 => g.glow = 0,
            11 => g.grain = 0,
            _ => g.color.adjust[k] = 0,
        }
        if k >= 9 {
            self.seek(hwnd, self.player.pos, false)
        }
    }
    pub fn move_grade(&mut self, x: i32) {
        let Some((k, _)) = self.grade.drag.as_ref() else {
            return;
        };
        let k = *k;
        let (_, start, d) = self.columns();
        let (lo, hi) = range(k);
        let v = lo
            + ((hi - lo) as f32 * ((x - start - 5) as f32 / (170 + d) as f32).clamp(0., 1.)).round()
                as i32;
        let g = &mut self.notes.grade;
        match k {
            9 => g.vignette = v as _,
            10 => g.glow = v as _,
            11 => g.grain = v as _,
            _ => g.color.adjust[k] = v as _,
        }
    }
    pub fn end_grade(&mut self, hwnd: HWND, keep: bool) {
        let Some((k, old)) = self.grade.drag.take() else {
            return;
        };
        unsafe {
            ReleaseCapture();
        }
        let next = std::mem::replace(&mut self.notes.grade, old);
        if keep && self.notes.grade != next {
            self.checkpoint();
            self.notes.grade = next;
            if k >= 9 {
                self.seek(hwnd, self.player.pos, false)
            }
        }
    }
    pub fn grade_down(&mut self, hwnd: HWND, id: usize, x: i32) {
        if self.clips.is_empty() {
            return;
        }
        self.grade.compare = false;
        if self.player.playing {
            self.player.pause(hwnd)
        }
        self.grade.drag = Some((id - 3020, self.notes.grade.clone()));
        self.move_grade(x);
        unsafe {
            SetCapture(hwnd);
        }
    }
    pub fn work_header(&self, c: Canvas) {
        for (id, r, t) in self.work_tabs() {
            let active = match id {
                3000 => !self.grade.open && !self.text_panel && !self.mixer.open,
                3100 => self.mixer.open,
                3001 => self.grade.open,
                _ => self.text_panel,
            };
            let hovered = self.hover == Some(id);
            c.block(
                r,
                if active {
                    GOLD
                } else if hovered {
                    LINE
                } else {
                    CARD
                },
                12,
            );
            c.center(r, t, if active { BG } else { INK }, -14);
        }
    }
    pub fn grading(&self, c: Canvas) {
        let (m, x, d) = self.columns();
        let w = 180 + d;
        let b = self.top() - 80;
        let g = &self.notes.grade;
        let tall = b >= 540;
        c.text(rect(m, 67, w, 39), "Looks", INK, -21);
        c.text(
            rect(x, 67, w - 76, 39),
            if w < 260 {
                "Color"
            } else {
                "Color y película"
            },
            INK,
            -18,
        );
        let image = self
            .clips
            .get(self.selected)
            .filter(|v| v.video)
            .or_else(|| self.clips.iter().find(|v| v.video));
        let mut last = 0;
        for (id, r) in self.grade_boxes() {
            let hot = self.hover == Some(id);
            let rw = r.right - r.left;
            let rh = r.bottom - r.top;
            if (3020..=3031).contains(&id) {
                let k = id - 3020;
                let v = val(g, k);
                let (lo, hi) = range(k);
                let bar = rw - 10;
                let y = r.bottom - 8;
                let ink = if (6..9).contains(&k) {
                    RGB[k - 6]
                } else if k > 8 {
                    GOLD
                } else {
                    MINT
                };
                let pos = r.left + 5 + (v - lo) * bar / (hi - lo);
                let zero = r.left + 5 - lo * bar / (hi - lo);
                if rh > 30 {
                    c.text(rect(r.left, r.top, rw - 56, rh - 16), LABELS[k], INK, 13);
                    c.center(
                        rect(r.right - 54, r.top, 54, rh - 16),
                        &if k == 0 {
                            format!("{:+.2}", v as f32 / 50.)
                        } else {
                            v.to_string()
                        },
                        ink,
                        -13,
                    );
                } else {
                    c.text(rect(r.left, r.top, rw - 40, 14), LABELS[k], INK, 11);
                    c.center(rect(r.right - 39, r.top, 39, 14), &v.to_string(), ink, -11)
                }
                c.block(rect(r.left + 5, y, bar, 3), LINE, 2);
                c.block(rect(zero.min(pos), y, (pos - zero).abs(), 3), ink, 1);
                if hot || self.grade.drag.as_ref().is_some_and(|(i, _)| *i == k) {
                    c.tint(rect(pos - 10, y - 9, 21, 21), ink, 11, 0.24)
                }
                c.block(rect(pos - 5, y - 4, 11, 11), ink, 6);
                continue;
            }
            let active = match id {
                3003..=3007 => g.color.lut.is_empty() && g.color.adjust == PRESETS[id - 3003],
                3008 => !g.color.lut.is_empty(),
                3009 => self.grade.compare,
                3010..=3012 => self.grade.tab == id - 3010,
                _ => false,
            };
            c.surface(
                r,
                if active {
                    0x293240
                } else if hot {
                    LINE
                } else {
                    CARD
                },
                if active {
                    GOLD
                } else if hot {
                    DIM
                } else {
                    CARD
                },
                9,
            );
            let mut title = r;
            let label = match id {
                3003 => "Original",
                3004..=3007 => {
                    if tall && let Some(clip) = image {
                        let preview = rect(r.left + 4, r.top + 4, rw - 8, rh - 29);
                        let mut cache = self.grade.looks.borrow_mut();
                        if cache
                            .as_ref()
                            .is_none_or(|(poster, _)| !std::sync::Arc::ptr_eq(poster, &clip.poster))
                        {
                            *cache = Some((
                                clip.poster.clone(),
                                std::array::from_fn(|i| {
                                    let mut data = clip.poster.as_ref().clone();
                                    let look = Color {
                                        adjust: PRESETS[i + 1],
                                        ..Default::default()
                                    };
                                    for px in data.as_chunks_mut::<4>().0 {
                                        let [r, g, b] = look
                                            .rgb([px[2], px[1], px[0]].map(|v| v as f32 / 255.));
                                        px[..3].copy_from_slice(&[b, g, r])
                                    }
                                    data
                                }),
                            ));
                        }
                        if let Some((_, looks)) = cache.as_ref() {
                            c.image(preview, &looks[id - 3004], 192, 108);
                        }
                        title.top = r.bottom - 25;
                    }
                    NAMES[id - 3003]
                }
                3008 => {
                    last = r.bottom;
                    if active {
                        "LUT activa · Cambiar"
                    } else {
                        "+  Importar LUT .cube"
                    }
                }
                3009 => {
                    if active {
                        "Ver color aplicado"
                    } else {
                        "Comparar color  A / B"
                    }
                }
                3010 => "Luz",
                3011 => "RGB",
                3012 => "Película",
                3032 => "Reiniciar",
                _ => "",
            };
            c.center(
                title,
                label,
                if active { GOLD } else { INK },
                if rw < 90 { -12 } else { -13 },
            );
        }
        if b - last > 168 {
            c.text(rect(m, last + 10, w, 28), "Histograma RGB", DIM, -13);
            self.histogram(c, rect(m, last + 43, w, (b - last - 109).min(164)));
        }
        if self.grade.tab == 1 {
            let y = 155;
            let h = if tall { 179 } else { b - 319 };
            if h > 18 {
                c.block(rect(x, y, w, h), BG, 8);
                for k in 1..4 {
                    c.block(rect(x + w * k / 4, y, 1, h), CARD, 0);
                    c.block(rect(x, y + h * k / 4, w, 1), CARD, 0)
                }
                for (j, ink) in RGB.into_iter().enumerate() {
                    let point = |k: i32| {
                        let t = k as f32 / 48.;
                        let v = t + g.color.adjust[6 + j] as f32 / 100. * t * (1. - t);
                        (x + w * k / 48, y + h - (v * h as f32) as i32)
                    };
                    for k in 0..48 {
                        c.line(point(k), point(k + 1), ink, 1.8)
                    }
                    let (a, b) = point(24);
                    c.block(rect(a - 4, b - 4, 9, 9), ink, 5);
                }
            }
        } else if self.grade.tab == 0 && b >= 622 {
            c.text(rect(x, 489, w, 30), "Película", INK, -16);
            c.block(rect(x, 483, w, 1), LINE, 0);
        } else if self.grade.tab == 2 && b >= 418 {
            c.text(rect(x, 344, w, 32), "El grano se aplica al vídeo.", DIM, 12);
            c.text(rect(x, 370, w, 32), "El texto queda limpio.", DIM, 12);
        }
    }
    fn histogram(&self, c: Canvas, r: RECT) {
        c.block(r, BG, 9);
        let Some(v) = &self.player.current else {
            return;
        };
        let bytes = v.frame(self.player.pos);
        let mut bins = [[0u32; 64]; 3];
        for px in bytes
            .as_chunks::<4>()
            .0
            .iter()
            .step_by((bytes.len() / 16384).max(1))
        {
            let mut rgb = [px[2], px[1], px[0]];
            if !self.grade.compare {
                rgb = self.notes.grade.color.rgb(rgb.map(|v| v as f32 / 255.))
            }
            for (ch, value) in rgb.into_iter().enumerate() {
                bins[ch][value as usize / 4] += 1;
            }
        }
        let peak = (*bins.iter().flatten().max().unwrap_or(&1)).max(1) as f32;
        let w = r.right - r.left - 20;
        for (j, row) in bins.iter().enumerate() {
            for (k, &value) in row.iter().enumerate() {
                let h = ((value as f32 / peak).sqrt() * (r.bottom - r.top - 20) as f32) as i32;
                c.tint(
                    rect(
                        r.left + 10 + k as i32 * w / 64,
                        r.bottom - 10 - h,
                        w / 64 + 1,
                        h,
                    ),
                    RGB[j],
                    1,
                    0.58,
                );
            }
        }
    }
}
