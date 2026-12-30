//! Faders change an entire row. Automation belongs to one source clip.
use super::*;
const ROSE: u32 = 0x9291ff;
const AMBER: u32 = 0x79cbff;
const TONES: [u32; 5] = [GOLD, LILAC, AMBER, 0xcfa5ff, 0xf2c787];
#[derive(Default)]
pub(super) struct Mixer {
    pub open: bool,
    pub drag: Option<Move>,
    page: usize,
    fade: usize,
}
pub(super) struct Move {
    before: Vec<Clip>,
    mode: Mode,
    play: bool,
}
enum Mode {
    Level(i32, i32),
    Balance(i32, i32),
    Point(RECT, Option<u64>),
}
fn tint(row: u8) -> u32 {
    TONES[row as usize % TONES.len()]
}
fn db(level: f32) -> String {
    if level < 0.0001 {
        "−∞".into()
    } else {
        format!("{:.1}", 20. * level.log10())
    }
}
fn node(r: RECT, clip: &Clip, ms: u64, gain: u16) -> (i32, i32) {
    let x = (ms.saturating_sub(clip.start) * (r.right - r.left) as u64
        / (clip.end - clip.start - 1)) as i32;
    (
        r.left + x,
        r.bottom - i32::from(gain) * (r.bottom - r.top) / 200,
    )
}
fn button(c: Canvas, r: RECT, label: &str, accent: Option<u32>) {
    c.block(r, accent.unwrap_or(CARD), 7);
    c.center(r, label, if accent.is_some() { BG } else { INK }, -13);
}
impl Editor {
    pub fn strips(&self) -> Vec<(usize, RECT)> {
        let mut rows = std::collections::BTreeMap::new();
        for (i, clip) in self.clips.iter().enumerate().filter(|(_, v)| v.audio) {
            let row = clip.track.unwrap_or(0);
            let j = rows.entry(row).or_insert(i);
            if (clip.at..clip.finish()).contains(&self.player.pos) {
                *j = i
            }
        }
        let room = self.width * 41 / 100 - 32;
        let count = (room / 124).max(1) as usize;
        let n = rows.len().clamp(1, count);
        let width = (room / n as i32).min(238);
        rows.into_values()
            .skip(self.mixer.page.min(self.channels().saturating_sub(count)))
            .take(count)
            .enumerate()
            .map(|(i, j)| {
                (
                    j,
                    rect(24 + i as i32 * width, 115, width - 8, self.top() - 277),
                )
            })
            .collect()
    }
    fn channels(&self) -> usize {
        let mut rows = 0u64;
        for v in self.clips.iter().filter(|v| v.audio) {
            rows |= 1 << v.track.unwrap_or(0);
        }
        rows.count_ones() as usize
    }
    pub fn mix_graph(&self) -> RECT {
        let x = self.width * 41 / 100 + 43;
        let right = if self.width >= 1370 {
            self.width - 354
        } else {
            self.width - 208
        };
        rect(
            x,
            173,
            right - x,
            self.top() - 433 + if self.top() < 555 { 34 } else { 0 },
        )
    }
    pub fn mixer_click(&mut self, hwnd: HWND, x: i32, y: i32, right: bool) {
        let edge = self.width * 41 / 100;
        if (72..104).contains(&y) && (edge - 84..edge - 8).contains(&x) {
            let limit = self.channels().saturating_sub(((edge - 32) / 124) as usize);
            self.mixer.page = self
                .mixer
                .page
                .saturating_add_signed(if x < edge - 47 { -1 } else { 1 })
                .min(limit);
            return;
        }
        for (i, r) in self.strips() {
            if !inside(r, x, y) {
                continue;
            }
            self.selected = i;
            let row = self.clips[i].track.unwrap_or(0);
            let mid = (r.left + r.right) / 2;
            self.scroll = self.scroll.min(row as usize);
            if y > r.bottom - 40 {
                self.track_button(
                    hwnd,
                    if x < mid { 80 } else { 110 },
                    self.top() + 36,
                    row as usize,
                );
                return;
            }
            let mode = if (r.top + 44..r.top + 84).contains(&y) {
                Mode::Balance(r.left + 15, r.right - 15)
            } else if y >= r.top + 86 {
                Mode::Level(r.top + 100, r.bottom - 71)
            } else {
                return;
            };
            self.begin_mix(hwnd, mode, x, y, right);
            return;
        }
        let Some(clip) = self.clips.get(self.selected).filter(|v| v.audio) else {
            return;
        };
        let r = self.mix_graph();
        let b = self.top() - 162;
        if (r.left - 8..=r.right + 8).contains(&x) && (r.top - 8..=r.bottom + 8).contains(&y) {
            let hit = clip
                .mix
                .points
                .iter()
                .find(|&&(ms, g)| {
                    let (u, v) = node(r, clip, ms, g);
                    (clip.start..clip.end).contains(&ms)
                        && (u - x).abs() <= 9
                        && (v - y).abs() <= 10
                })
                .map(|v| v.0);
            if right {
                if let Some(ms) = hit {
                    self.checkpoint();
                    self.clips[self.selected].mix.points.retain(|k| k.0 != ms);
                    self.seek(hwnd, self.player.pos, self.player.playing);
                }
            } else if hit.is_some() || clip.mix.points.len() < 24 {
                self.begin_mix(hwnd, Mode::Point(r, hit), x, y, false)
            } else {
                self.status = "Máximo de 24 puntos por fragmento."
            }
            return;
        }
        if (b - 34..b).contains(&y) && (r.left..r.right).contains(&x) {
            let id = (x - r.left) * 4 / (r.right - r.left);
            if id == 2 {
                self.mixer.fade = (self.mixer.fade + 1) % 5;
                return;
            }
            self.checkpoint();
            let clip = &mut self.clips[self.selected];
            if id == 3 {
                clip.mix.points.clear()
            } else if !clip.fade_audio(id == 0, self.mixer.duration()) {
                self.status = "Quita un punto para añadir el fundido.";
                return;
            }
            self.seek(hwnd, self.player.pos, self.player.playing)
        }
    }
    fn begin_mix(&mut self, hwnd: HWND, mode: Mode, x: i32, y: i32, reset: bool) {
        let play = self.player.playing;
        self.player.pause(hwnd);
        self.mixer.drag = Some(Move {
            before: self.clips.clone(),
            mode,
            play,
        });
        unsafe {
            SetCapture(hwnd);
        }
        self.move_mix(x, y, reset);
        if reset {
            self.end_mix(hwnd, true)
        }
    }
    pub fn move_mix(&mut self, x: i32, y: i32, reset: bool) {
        let Some(drag) = &mut self.mixer.drag else {
            return;
        };
        let clip = &mut self.clips[self.selected];
        let track = clip.track;
        match &mut drag.mode {
            Mode::Point(r, previous) => {
                let n = clip.end - clip.start - 1;
                let ms = clip.start
                    + (x.clamp(r.left, r.right) - r.left) as u64 * n / (r.right - r.left) as u64;
                let v = (200 * (r.bottom - y) / (r.bottom - r.top)).clamp(0, 200) as u16;
                let mut ms = ms;
                if let Some(old) = previous.take()
                    && let Ok(j) = clip.mix.points.binary_search_by_key(&old, |p| p.0)
                {
                    let low = if j == 0 {
                        clip.start
                    } else {
                        clip.mix.points[j - 1].0 + 1
                    };
                    let high = clip.mix.points.get(j + 1).map_or(clip.end - 1, |p| p.0 - 1);
                    ms = ms.clamp(low, high);
                    clip.mix.points.remove(j);
                }
                clip.mix.point(ms, v);
                *previous = Some(ms);
            }
            Mode::Level(a, b) => {
                let f = ((*b - y) as f32 / (*b - *a).max(1) as f32).clamp(0., 1.);
                let level = if reset {
                    100
                } else {
                    (200. * f * f).round() as u16
                };
                for v in self
                    .clips
                    .iter_mut()
                    .filter(|v| v.audio && v.track == track)
                {
                    v.mix.level = level
                }
            }
            Mode::Balance(a, b) => {
                let pan = if reset {
                    0
                } else {
                    ((x - *a) * 200 / (*b - *a) - 100).clamp(-100, 100) as i16
                };
                for v in self
                    .clips
                    .iter_mut()
                    .filter(|v| v.audio && v.track == track)
                {
                    v.mix.pan = pan
                }
            }
        }
    }
    pub fn end_mix(&mut self, hwnd: HWND, commit: bool) {
        if let Some(d) = self.mixer.drag.take() {
            let next = std::mem::replace(&mut self.clips, d.before);
            if commit && self.clips != next {
                self.checkpoint();
                self.clips = next
            }
            unsafe {
                ReleaseCapture();
            }
            self.seek(hwnd, self.player.pos, d.play)
        }
    }
    pub fn mix_panel(&self, c: Canvas) {
        let w = self.width;
        let end = self.top() - 150;
        let edge = w * 41 / 100;
        let r = self.mix_graph();
        let out = r.right + 42;
        c.block(rect(0, 54, w, end - 54), BG, 0);
        for (a, b) in [(10, edge), (edge + 9, out - 10), (out, w - 10)] {
            c.surface(rect(a, 62, b - a, end - 63), PANEL, 0x392f29, 12)
        }
        c.text(rect(26, 69, 164, 37), "Mezclador", INK, -21);
        c.text(
            rect(168, 72, 140, 31),
            &format!("{} pistas", self.channels()),
            DIM,
            13,
        );
        for (x, label) in [(edge - 84, "‹"), (edge - 46, "›")] {
            button(c, rect(x, 73, 31, 28), label, None);
        }
        if self.channels() == 0 {
            c.center(
                rect(22, 156, edge - 48, 54),
                "Añade vídeo con sonido o importa audio con Ctrl + I",
                DIM,
                14,
            );
        }
        let sel = self.clips.get(self.selected).filter(|v| v.audio);
        for (i, s) in self.strips() {
            let clip = &self.clips[i];
            let row = clip.track.unwrap_or_default();
            let tone = tint(row);
            let selected = sel.is_some_and(|v| v.track == clip.track);
            let (x, y, a, b) = (s.left, s.top, s.right - s.left, s.bottom);
            let mid = x + a / 2;
            c.surface(
                s,
                if selected { 0x312822 } else { 0x241e1a },
                if selected { tone } else { LINE },
                10,
            );
            c.block(rect(x + 11, y + 12, 7, 17), tone, 3);
            c.text(
                rect(x + 26, y + 4, a - 28, 32),
                &format!(
                    "{:02}  {}",
                    row + 1,
                    if clip.video { "Vídeo" } else { "Audio" }
                ),
                INK,
                -14,
            );
            let pan = clip.mix.pan;
            let name = if pan == 0 {
                "Centro".into()
            } else {
                format!("{}  {}", if pan < 0 { "L" } else { "R" }, pan.abs())
            };
            c.center(rect(x + 4, y + 35, a - 8, 24), &name, DIM, 12);
            c.block(rect(x + 15, y + 68, a - 30, 3), LINE, 1);
            c.block(rect(mid, y + 64, 1, 11), DIM, 0);
            c.block(
                rect(mid - 5 + i32::from(pan) * (a - 30) / 200, y + 64, 11, 11),
                tone,
                6,
            );
            let top = y + 100;
            let low = b - 71;
            let range = low - top;
            let rail = mid - 9;
            let gain = clip.mix.level as f32 / 100.;
            let knob = low - ((gain / 2.).sqrt() * range as f32).round() as i32;
            c.block(rect(rail - 2, top, 5, range), BG, 2);
            c.block(rect(rail - 2, knob, 5, low - knob), tone, 2);
            for d in [6, 0, -6, -12, -24, -48] {
                let yy = low - ((10f32.powf(d as f32 / 20.) / 2.).sqrt() * range as f32) as i32;
                if range < 135 && !matches!(d, 0 | -12) {
                    continue;
                }
                c.center(rect(x + 1, yy - 10, 28, 20), &d.to_string(), DIM, 11);
                c.block(rect(rail - 17, yy, 7, 1), DIM, 0);
            }
            c.block(rect(rail - 11, knob - 6, 23, 13), INK, 4);
            c.block(rect(rail - 9, knob, 19, 1), BG, 0);
            let pos = self.player.pos;
            let peak = if (clip.at..clip.finish()).contains(&pos)
                && !clip.peaks.is_empty()
                && self.solo.is_none_or(|s| s == row)
            {
                let ms = clip.source_time(pos);
                clip.peaks[(ms * clip.peaks.len() as u64 / clip.duration()) as usize] as f32 / 128.
                    * clip.level_at(ms)
                    / 100.
            } else {
                0.
            };
            c.block(rect(mid + 20, top, 11, range), BG, 3);
            let h = (range as f32 * peak.sqrt().min(1.)) as i32;
            c.block(
                rect(mid + 20, low - h, 11, h),
                if peak > 0.97 { ROSE } else { tone },
                3,
            );
            c.center(
                rect(x, b - 64, a, 23),
                &format!("{} dB", db(gain)),
                tone,
                -13,
            );
            button(
                c,
                rect(x + 10, b - 36, a / 2 - 14, 27),
                "M",
                clip.muted.then_some(ROSE),
            );
            button(
                c,
                rect(mid + 4, b - 36, a / 2 - 14, 27),
                "S",
                (self.solo == Some(row)).then_some(GOLD),
            );
        }
        let len = r.right - r.left;
        c.text(
            rect(r.left - 13, 69, len + 28, 38),
            "Automatización de volumen",
            INK,
            -19,
        );
        if let Some(clip) = sel {
            let tone = tint(clip.track.unwrap_or_default());
            let (ms, g) = if let Some(Move {
                mode: Mode::Point(_, Some(ms)),
                ..
            }) = &self.mixer.drag
            {
                (*ms, clip.mix.at(*ms))
            } else {
                let ms = clip.source_time(self.player.pos);
                (ms, clip.mix.at(ms))
            };
            c.text(
                rect(r.left - 12, 111, len - 146, 28),
                &clip.name(),
                tone,
                -14,
            );
            c.center(
                rect(r.right - 152, 111, 165, 28),
                &format!("{} ms   ·   {:.0} %", ms - clip.start + clip.at, g),
                INK,
                -14,
            );
            c.block(r, BG, 9);
            for y in [0, 50, 100, 150, 200] {
                let (_, py) = node(r, clip, clip.start, y);
                c.line(
                    (r.left, py),
                    (r.right, py),
                    if y == 100 { LINE } else { CARD },
                    1.,
                );
            }
            let mid = (r.top + r.bottom) / 2;
            let mut prev = None;
            for dx in 0..=len {
                let ms = clip.start + dx as u64 * (clip.end - clip.start - 1) / len as u64;
                let x = r.left + dx;
                if dx % 3 == 0 && !clip.peaks.is_empty() {
                    let amp = clip.peaks[(ms * clip.peaks.len() as u64 / clip.duration()) as usize]
                        as f32
                        / 128.;
                    let h = (amp.sqrt() * (r.bottom - r.top) as f32 * 0.44) as i32;
                    c.tint(rect(x, mid - h, 2, 2 * h + 1), tone, 0, 0.30)
                }
                let pt = node(r, clip, ms, clip.mix.at(ms).round() as u16);
                if let Some(a) = prev {
                    c.line(a, (x, pt.1), tone, 2.)
                }
                prev = Some((x, pt.1));
            }
            for &(t, g) in &clip.mix.points {
                if (clip.start..clip.end).contains(&t) {
                    let (x, y) = node(r, clip, t, g);
                    c.block(rect(x - 6, y - 6, 13, 13), tone, 7);
                    c.block(rect(x - 3, y - 3, 7, 7), BG, 4);
                }
            }
            if (clip.at..clip.finish()).contains(&self.player.pos) {
                let x = node(r, clip, clip.source_time(self.player.pos), 0).0;
                c.block(rect(x, r.top, 1, r.bottom - r.top), INK, 0);
            }
            c.text(rect(r.left, r.top - 27, len, 22), "200 %", DIM, 12);
            if self.top() >= 555 {
                c.text(
                    rect(r.left, r.bottom + 10, len, 25),
                    "Clic para añadir   ·   Arrastra un punto   ·   Clic derecho para quitar",
                    DIM,
                    12,
                );
            }
            for (i, label) in [
                "Entrada",
                "Salida",
                &format!("{} ms", self.mixer.duration()),
                "Restablecer",
            ]
            .into_iter()
            .enumerate()
            {
                button(
                    c,
                    rect(r.left + i as i32 * len / 4, end - 46, len / 4 - 5, 33),
                    label,
                    None,
                )
            }
        } else {
            c.center(r, "Selecciona una pista de audio", DIM, 15)
        }
        c.text(
            rect(out + 15, 69, w - out - 34, 37),
            "Salida estéreo",
            INK,
            -17,
        );
        let size = w - out - 42;
        let mut top = 128;
        if w >= 1370 && self.top() >= 568 {
            let h = (size * 9 / 16).min((end - 240) / 2);
            let bg = rect(out + 16, 112, size, h);
            c.block(bg, BG, 7);
            if let Some(v) = self.player.current.as_ref() {
                let width = if v.w > v.h { h * 16 / 9 } else { h * 9 / 16 };
                self.picture(c, rect(bg.left + (size - width) / 2, bg.top, width, h), v)
            }
            top = bg.bottom + 20;
        }
        let bottom = end - 55;
        let center = out + 16 + size / 2;
        let meter = (size / 4).clamp(19, 38);
        for i in 0..2 {
            let level = self.player.peaks()[i] as f32 / 32768.;
            let ratio = (1. + 20. * level.log10() / 60.).clamp(0., 1.);
            let x = if i == 0 {
                center - meter - 3
            } else {
                center + 3
            };
            c.block(rect(x, top, meter, bottom - top), BG, 4);
            for y in (0..bottom - top).step_by(5) {
                let f = y as f32 / (bottom - top) as f32;
                if f <= ratio && level > 0. {
                    c.block(
                        rect(x, bottom - y - 4, meter, 4),
                        if f > 0.95 {
                            ROSE
                        } else if f > 0.8 {
                            AMBER
                        } else {
                            GOLD
                        },
                        1,
                    );
                }
            }
            c.center(
                rect(center - 66 + 66 * i as i32, bottom + 2, 66, 22),
                &format!("{}  {}", if i == 0 { "L" } else { "R" }, db(level)),
                INK,
                -12,
            )
        }
        for d in [0, 6, 12, 24, 36, 48, 60] {
            let y = top + (bottom - top) * d / 60;
            c.center(
                rect(center - meter - 37, y - 10, 33, 20),
                &(-d).to_string(),
                DIM,
                11,
            )
        }
        c.center(
            rect(out, end - 29, w - out - 10, 24),
            "Pico  ·  dBFS",
            DIM,
            12,
        )
    }
}
impl Mixer {
    fn duration(&self) -> u64 {
        [500, 1000, 1500, 2000, 250][self.fade]
    }
}
