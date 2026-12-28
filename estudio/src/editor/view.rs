use super::*;

struct Control {
    area: RECT,
    id: usize,
    label: &'static str,
    glyph: &'static str,
}
fn clock(ms: u64) -> String {
    format!(
        "{:02}:{:02}.{:02}",
        ms / 60000,
        ms / 1000 % 60,
        ms / 10 % 100
    )
}
impl Editor {
    pub fn top(&self) -> i32 {
        (self.height * 3 / 5 + self.layout.split).clamp(408, (self.height - 108).max(408))
    }
    fn controls(&self) -> Vec<Control> {
        let (w, b) = (self.width, self.top() - 80);
        let (m, x, d) = self.columns();
        let mut buttons = Vec::with_capacity(24);
        let mut put = |id, area, label, glyph| {
            buttons.push(Control {
                id,
                area,
                label,
                glyph,
            })
        };
        put(
            52,
            rect(w - 316 - d, 70, 78, 27),
            if self.notes.sixty { "60 fps" } else { "30 fps" },
            "",
        );
        put(
            17,
            rect(m + 145 + d, 76, 35, 30),
            "",
            if self.layout.list {
                "\u{e80a}"
            } else {
                "\u{e8fd}"
            },
        );
        put(16, rect(582, 13, 101, 34), "Tomas", "\u{e8b9}");
        put(4, rect(225, 13, 88, 34), "Abrir", "\u{e8e5}");
        put(5, rect(320, 13, 132, 34), "Guardar como", "\u{e74e}");
        put(14, rect(459, 13, 116, 34), "Recientes", "\u{e823}");
        put(7, rect(w - 278, 13, 110, 34), "Espacio", "\u{eda2}");
        put(3, rect(w - 158, 12, 142, 36), "Exportar MP4", "\u{e898}");
        put(0, rect(m, 118, 180 + d, 34), "Importar vídeo", "\u{e710}");
        put(
            15,
            rect(m, b - 46, 180 + d, 32),
            "Recuperaciones",
            "\u{e81c}",
        );
        put(
            6,
            rect(w / 2 - 20, b - 50, 40, 40),
            "",
            if self.player.playing {
                "\u{e769}"
            } else {
                "\u{e768}"
            },
        );
        put(8, rect(w / 2 - 66, b - 46, 34, 32), "", "\u{e892}");
        put(9, rect(w / 2 + 32, b - 46, 34, 32), "", "\u{e893}");
        put(1, rect(147, b + 6, 36, 32), "", "\u{e7a7}");
        put(2, rect(187, b + 6, 36, 32), "", "\u{e7a6}");
        put(10, rect(229, b + 6, 36, 32), "", "\u{e71b}");
        put(30, rect(w - 366, 13, 40, 34), "", "\u{e8ab}");
        put(31, rect(w - 322, 13, 38, 34), "", "\u{e777}");
        put(32, rect(274, b + 6, 89, 32), "Dividir", "\u{e8c6}");
        put(33, rect(368, b + 6, 91, 32), "Separar", "\u{e8d6}");
        put(34, rect(464, b + 6, 99, 32), "Eliminar", "\u{e74d}");
        put(
            35,
            rect(568, b + 6, 154, 32),
            "Eliminar y cerrar",
            "\u{e76b}",
        );
        put(36, rect(727, b + 6, 36, 32), "", "\u{e7c1}");
        put(37, rect(768, b + 6, 36, 32), "", "\u{e7f0}");
        put(38, rect(w - 278, b + 6, 38, 32), "", "\u{e8a3}");
        put(11, rect(w - 234, b + 6, 34, 32), "", "\u{e738}");
        put(12, rect(w - 134, b + 6, 34, 32), "", "\u{e710}");
        put(13, rect(w - 92, b + 6, 76, 32), "Ajustar", "");
        if let Some(clip) = self.clips.get(self.selected) {
            if clip.video {
                put(
                    39,
                    rect(x + 98 + d, 76, 82, 29),
                    if self.animation { "Ajustes" } else { "Animar" },
                    "",
                );
            }
            if self.animation && clip.video {
                let k = clip.key(self.notes.time(self.notes.frame(self.player.pos)));
                if !self.graph_open {
                    put(
                        40,
                        rect(x, 117, 180 + d, 31),
                        if clip.keys.iter().any(|v| v.ms == k.ms) {
                            "Quitar clave"
                        } else {
                            "Añadir clave"
                        },
                        "\u{e734}",
                    );
                }
                use booki_estudio::timeline::Curve;
                put(
                    54,
                    rect(x, 289, 86 + d, 30),
                    if self.graph_open { "Valores" } else { "Curva" },
                    "",
                );
                put(
                    53,
                    rect(x + 90 + d, 289, 90, 30),
                    match clip.curve {
                        Curve::Linear => "Lineal",
                        Curve::EaseIn => "Acelerar",
                        Curve::EaseOut => "Frenar",
                        Curve::Smooth => "Suavizar",
                        Curve::Bezier(..) => "Manual",
                    },
                    "",
                );
                if !self.graph_open {
                    for j in 0..4 {
                        let y = 154 + j * 33;
                        put(
                            41 + 2 * j as usize,
                            rect(x + 119 + d, y, 28, 27),
                            "",
                            "\u{e738}",
                        );
                        put(
                            42 + 2 * j as usize,
                            rect(x + 151 + d, y, 28, 27),
                            "",
                            "\u{e710}",
                        );
                    }
                }
            } else if clip.audio {
                put(20, rect(x, 172, 34, 30), "", "\u{e738}");
                put(21, rect(x + 146 + d, 172, 34, 30), "", "\u{e710}");
                put(
                    22,
                    rect(x, 211, 180 + d, 32),
                    "Reducir ruido",
                    if clip.denoise { "\u{e73e}" } else { "\u{e739}" },
                );
                put(
                    23,
                    rect(x, 250, 180 + d, 32),
                    "Mejorar voz",
                    if clip.voice { "\u{e73e}" } else { "\u{e739}" },
                );
            } else {
                put(
                    24,
                    rect(x, 180, 180 + d, 34),
                    "En esquina",
                    if clip.inset { "\u{e73e}" } else { "\u{e739}" },
                );
            }
            if b > 370 || (!self.animation && b > 335) {
                put(
                    25,
                    rect(x, b - 46, 180 + d, 32),
                    "Opciones de capa",
                    "\u{e712}",
                );
            }
        }
        buttons
    }
    // Hit testing and drawing share the same visible cells at any splitter position.
    fn media_cells(&self) -> impl Iterator<Item = (usize, RECT)> + '_ {
        let (m, _, d) = self.columns();
        let cols = if self.layout.list { 1 } else { 2 };
        let w = (186 + d) / cols - 6;
        let h = if self.layout.list {
            55
        } else {
            (w * 9 / 16 + 29).min((self.top() - 300).max(76))
        };
        (self.media_scroll..self.clips.len())
            .enumerate()
            .map(move |(n, i)| {
                let x = m + n as i32 % cols * (w + 6);
                let y = 168 + n as i32 / cols * (h + 6);
                (i, rect(x, y, w, h))
            })
            .take_while(|(_, r)| r.bottom <= self.top() - 132)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if let Some((i, _)) = self.media_cells().find(|(_, r)| inside(*r, x, y)) {
            return Some(i + 100);
        }
        self.controls()
            .into_iter()
            .find(|b| inside(b.area, x, y))
            .map(|b| b.id)
    }
    pub fn draw(&self, dc: HDC) {
        let c = Canvas(dc);
        let (w, h, top) = (self.width, self.height, self.top());
        let b = top - 80;
        let (m, x, d) = self.columns();
        c.block(rect(0, 0, w, h), BG, 0);
        c.block(rect(0, 0, w, 53), 0x181615, 0);
        c.block(rect(0, 53, w, 1), CARD, 0);
        c.logo(16, 11);
        c.text(rect(57, 7, 80, 40), "Pulso", INK, -20);
        c.text(rect(124, 7, 92, 40), "Estudio", GOLD, -18);
        c.block(rect(201, 16, 1, 22), LINE, 0);
        c.block(rect(w - 284, 16, 1, 22), LINE, 0);
        let auto = if self.auto == 0 {
            "Manual".into()
        } else {
            format!("Auto · {} s", self.auto)
        };
        c.text(
            rect(693, 10, (w - 1062).max(0), 34),
            &auto,
            if self.pending_save { GOLD } else { DIM },
            13,
        );
        for area in [
            rect(10, 62, 206 + d, b - 67),
            rect(224 + d, 62, w - 448 - 2 * d, b - 67),
            rect(w - 216 - d, 62, 206 + d, b - 67),
        ] {
            c.surface(area, PANEL, 0x37322e, 14);
        }
        c.icon(rect(m, 75, 22, 32), "\u{e8b9}", GOLD, 15);
        c.text(rect(m + 29, 75, 110, 32), "Medios", INK, -16);
        c.center(
            rect(m + 96 + d, 79, 43, 25),
            &self.clips.len().to_string(),
            DIM,
            13,
        );
        for (i, cell) in self.media_cells() {
            let clip = &self.clips[i];
            let active = i == self.selected;
            let hover = self.hover == Some(i + 100);
            let (x, y, w, h) = (
                cell.left,
                cell.top,
                cell.right - cell.left,
                cell.bottom - cell.top,
            );
            let fill = if active {
                0x293240
            } else if hover {
                LINE
            } else {
                CARD
            };
            c.block(cell, if active { GOLD } else { fill }, 9);
            c.block(rect(x + 1, y + 1, w - 2, h - 2), fill, 8);
            let r = if self.layout.list {
                rect(x + 6, y + 9, 65, 37)
            } else {
                let pw = (w - 8).min((h - 28) * 16 / 9);
                rect(x + (w - pw) / 2, y + 4, pw, pw * 9 / 16)
            };
            if clip.video {
                c.image(r, &clip.poster, 96, 54);
            } else if !clip.peaks.is_empty() {
                let width = (r.right - r.left) as usize;
                for n in (0..width).step_by(3) {
                    let amp = i32::from(clip.peaks[n * clip.peaks.len() / width]);
                    let half = (amp * (r.bottom - r.top) / 256).max(1);
                    c.block(
                        rect(
                            r.left + n as i32,
                            (r.top + r.bottom) / 2 - half,
                            2,
                            half * 2,
                        ),
                        MINT,
                        0,
                    );
                }
            } else {
                c.icon(r, "\u{e8d6}", MINT, 20);
            }
            let full_name = clip.name();
            let stem = full_name
                .rsplit_once('.')
                .map_or(full_name.as_str(), |(s, _)| s);
            let name = stem
                .rsplit_once(" · ")
                .filter(|(_, part)| part.starts_with("Toma "))
                .map_or(stem, |(_, part)| part);
            let label = if self.layout.list {
                rect(x + 78, y + 6, w - 84, 21)
            } else {
                rect(x + 6, y + h - 24, w - 12, 21)
            };
            c.text(label, name, if active { GOLD } else { INK }, -12);
            let duration = clock(clip.end - clip.start);
            if self.layout.list {
                c.text(rect(x + 78, y + 27, w - 84, 21), &duration, DIM, 13);
            } else {
                let badge = rect(r.right - 44, r.bottom - 18, 43, 17);
                c.block(badge, BG, 4);
                c.center(badge, &duration[..duration.len() - 3], INK, -11);
            }
        }
        c.icon(rect(239 + d, 68, 23, 33), "\u{e7f4}", DIM, 15);
        c.text(rect(269 + d, 68, 110, 33), "Visor", INK, -15);
        let (fw, fh) = self.format.size();
        c.center(
            rect(w - 437 - d, 68, 118, 33),
            &format!("{fw} × {fh}"),
            DIM,
            13,
        );
        let avail = (w - 476 - 2 * d, b - 162);
        let screen = self.screen();
        c.block(rect(236 + d, 103, w - 472 - 2 * d, avail.1), 0x0e0d0c, 7);
        if let Some(v) = &self.player.current {
            c.image(screen, v.frame(self.player.pos), v.w as i32, v.h as i32);
        } else {
            c.center(
                rect(243 + d, 103 + avail.1 / 2 - 19, w - 486 - 2 * d, 38),
                if self.clips.is_empty() {
                    "Vista previa del montaje"
                } else {
                    "Preparando imagen…"
                },
                DIM,
                15,
            );
        }
        c.text(
            rect(243 + d, b - 46, 124, 32),
            &clock(self.player.pos),
            GOLD,
            -15,
        );
        c.center(
            rect(w - 361 - d, b - 46, 124, 32),
            &clock(length(&self.clips)),
            DIM,
            14,
        );
        if let Some(sub) = self
            .notes
            .captions
            .iter()
            .find(|s| (s.at..s.end).contains(&self.player.pos))
        {
            let caption = rect(w / 2 - avail.0 / 3, screen.bottom - 36, avail.0 * 2 / 3, 28);
            c.block(caption, BG, 5);
            c.center(caption, &sub.text, INK, -15);
        }
        self.outline(c);
        c.text(rect(x, 75, 100 + d, 32), "Inspector", INK, -16);
        c.block(rect(x, 110, 180 + d, 1), CARD, 0);
        if let Some(clip) = self.clips.get(self.selected) {
            if self.animation && clip.video {
                let k = clip.key(self.notes.time(self.notes.frame(self.player.pos)));
                if self.graph_open {
                    self.draw_curve(c, clip);
                } else {
                    for (j, (name, v)) in [
                        ("Escala", k.zoom),
                        ("Pos. X", k.x),
                        ("Pos. Y", k.y),
                        ("Opacidad", k.alpha),
                    ]
                    .iter()
                    .enumerate()
                    {
                        c.block(rect(x + 63 + d, 154 + j as i32 * 33, 54, 27), BG, 6);
                        c.text(rect(x, 154 + j as i32 * 33, 62, 27), name, DIM, 13);
                        c.center(
                            rect(x + 63 + d, 154 + j as i32 * 33, 56, 27),
                            &format!("{v} %"),
                            GOLD,
                            -14,
                        );
                    }
                }
            } else {
                c.text(rect(x, 111, 180 + d, 27), &clip.name(), DIM, 14);
                if clip.audio {
                    c.icon(rect(x, 140, 19, 27), "\u{e767}", MINT, 14);
                    c.text(rect(x + 25, 140, 150, 27), "Volumen", INK, -14);
                    let bar = 180 + d;
                    c.block(rect(x, 205, bar, 3), LINE, 2);
                    c.block(rect(x, 205, bar * clip.gain as i32 / 200, 3), MINT, 2);
                    c.block(
                        rect(x + bar * clip.gain as i32 / 200 - 5, 201, 11, 11),
                        MINT,
                        6,
                    );
                    c.center(
                        rect(x + 35, 172, 110 + d, 30),
                        &format!("{} %", clip.gain),
                        MINT,
                        -17,
                    );
                } else {
                    c.text(rect(x, 142, 180, 27), "Posición del vídeo", INK, -14);
                    c.text(
                        rect(x, 222, 180, 32),
                        &format!("Inicio   {}", clock(clip.at)),
                        DIM,
                        14,
                    );
                    c.text(
                        rect(x, 252, 180, 32),
                        &format!("Final    {}", clock(clip.finish())),
                        DIM,
                        14,
                    );
                }
            }
        } else {
            c.text(rect(x, 117, 180, 30), "Selecciona una capa", DIM, 14);
        }
        c.block(rect(w / 2 - 26, b - 4, 52, 3), LINE, 1);
        c.surface(rect(10, b + 1, w - 20, h - b - 30), PANEL, 0x37322e, 14);
        c.text(rect(25, b + 5, 120, 34), "Montaje", INK, -16);
        c.center(
            rect(w - 199, b + 6, 65, 32),
            &if self.stride() == 1 {
                "1 fot.".into()
            } else {
                format!("{} %", self.zoom * 100)
            },
            INK,
            -13,
        );
        for button in self.controls() {
            let Control {
                area: r,
                id,
                label,
                glyph,
            } = button;
            let disabled = matches!(id, 1) && self.undo.is_empty()
                || id == 2 && self.redo.is_empty()
                || matches!(id, 3 | 5 | 6 | 8 | 9) && self.clips.is_empty();
            let primary = matches!(id, 3 | 6);
            let active = (id == 39 && self.animation)
                || (id == 38 && self.stride() == 1)
                || (id == 10 && self.snap)
                || (id == 54 && self.graph_open)
                || self.clips.get(self.selected).is_some_and(|t| match id {
                    22 => t.denoise,
                    23 => t.voice,
                    24 => t.inset,
                    _ => false,
                });
            if matches!(id, 22..=24) {
                if self.hover == Some(id) {
                    c.block(r, CARD, 7);
                }
                c.switch(r.right - 33, r.top + 7, active);
                c.text(
                    rect(r.left, r.top, r.right - r.left - 36, 32),
                    label,
                    INK,
                    13,
                );
                continue;
            }
            let (bg, fg) = if disabled {
                (PANEL, 0x837870)
            } else if primary {
                (
                    if self.hover == Some(id) {
                        self.fade.tint(GOLD, 0xaad7ff)
                    } else {
                        GOLD
                    },
                    BG,
                )
            } else if self.hover == Some(id) {
                (self.fade.tint(PANEL, LINE), INK)
            } else if active {
                (0x3a3930, MINT)
            } else {
                (CARD, INK)
            };
            let flat = matches!(
                id,
                1 | 2 | 4 | 5 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 17 | 25 | 30..=38
            );
            if !flat || self.hover == Some(id) || active {
                if id == 0 && self.hover != Some(0) {
                    c.surface(r, 0x2a3039, 0x3d5063, 9);
                } else {
                    c.block(
                        r,
                        bg,
                        if id == 6 {
                            20
                        } else if id == 3 {
                            17
                        } else {
                            7
                        },
                    );
                }
            }
            let fg = if flat && self.hover != Some(id) && !active && !disabled {
                0xdcd7d4
            } else {
                fg
            };
            if label.is_empty() {
                c.icon(r, glyph, fg, 16);
            } else if glyph.is_empty() {
                c.center(r, label, fg, -13);
            } else {
                c.icon(
                    rect(r.left, r.top, 35, r.bottom - r.top),
                    glyph,
                    if id == 0 { GOLD } else { fg },
                    14,
                );
                c.text(
                    rect(r.left + 35, r.top, r.right - r.left - 38, r.bottom - r.top),
                    label,
                    fg,
                    -13,
                );
            }
        }
        for xx in [141, 269, 459, 724, w - 284] {
            c.block(rect(xx, b + 14, 1, 17), LINE, 0);
        }
        c.block(rect(LEFT - 6, top - 35, 1, h - top + 4), CARD, 0);
        c.block(rect(20, b + 44, w - 40, 1), CARD, 0);
        if self.stride() == 1 {
            for f in self.notes.frame(self.origin())
                ..=self.notes.frame(self.origin() + self.span / self.zoom)
            {
                let xx = self.px(self.notes.time(f));
                if xx >= LEFT && xx < w - 54 {
                    c.text(
                        rect(xx + 2, top - 33, 60, 25),
                        &format!("{}f", f),
                        if f == self.notes.frame(self.player.pos) {
                            GOLD
                        } else {
                            DIM
                        },
                        -13,
                    );
                    c.block(rect(xx, top - 7, 1, h - top - 23), LINE, 0);
                }
            }
        } else {
            let step = [
                10, 20, 50, 100, 200, 500, 1000, 2000, 5000, 10000, 30000, 60000, 300000, 600000,
                1800000, 3600000, 7200000, 14400000, 28800000,
            ]
            .into_iter()
            .find(|n| *n as f64 * self.scale() > 85.)
            .unwrap_or(28800000);
            let mut t = self.origin() / step * step;
            while t <= self.origin() + self.span / self.zoom {
                let xx = self.px(t);
                if xx >= LEFT && xx + 65 < w - 14 {
                    c.text(rect(xx, top - 33, 81, 24), &clock(t), DIM, 12);
                    c.block(rect(xx, top - 9, 1, h - top - 24), CARD, 0);
                    for j in 1..5 {
                        c.block(rect(self.px(t + step * j / 5), top - 7, 1, 4), LINE, 0);
                    }
                }
                t += step;
            }
        }
        for &ms in &self.notes.marks {
            let xx = self.px(ms);
            if xx >= LEFT && xx < w - 20 {
                c.block(rect(xx - 4, top - 9, 8, 8), MINT, 3);
            }
        }
        unsafe {
            SaveDC(dc);
            IntersectClipRect(dc, LEFT, top, w - 19, h - 30);
        }
        for (i, clip) in self.clips.iter().enumerate() {
            let row = clip.track.unwrap_or(0) as usize;
            if row < self.scroll {
                continue;
            }
            let y = top + ROW * (row - self.scroll) as i32;
            if y >= h - 30 {
                continue;
            }
            let (a, end) = self.bounds(clip);
            if end <= LEFT || a > w {
                continue;
            }
            let n = end - a;
            let (base, accent) = if !clip.video {
                (0x383123, MINT)
            } else if clip.inset {
                (0x513752, 0xcbabff)
            } else {
                (0x58392e, LILAC)
            };
            c.block(
                rect(a, y, n, ROW - 7),
                if i == self.selected { GOLD } else { base },
                7,
            );
            if n < 16 {
                continue;
            }
            c.block(rect(a + 2, y + 2, n - 4, ROW - 11), base, 6);
            let left = a.max(LEFT);
            let film = clip.video && self.draw_strip(c, i, y, clip);
            if film {
                if self.stride() > 1 && end - left > 125 {
                    let width = (end - left - 19).min(220);
                    c.block(rect(left + 7, y + 5, width, 19), base, 4);
                    let title = format!("{}   ·   {}", clip.name(), clock(clip.end - clip.start));
                    c.text(rect(left + 14, y + 5, width - 10, 19), &title, INK, -12);
                }
                for k in &clip.keys {
                    if (clip.start..clip.end).contains(&k.ms) {
                        let xx = self.px(clip.at + k.ms - clip.start);
                        if xx >= LEFT && xx < w - 20 {
                            c.block(rect(xx - 5, y + ROW - 19, 10, 10), GOLD, 5);
                        }
                    }
                }
            }
            let poster =
                !film && clip.video && !clip.audio && end - left > 178 && !clip.poster.is_empty();
            if poster {
                c.image(rect(left + 10, y + 7, 80, 45), &clip.poster, 96, 54);
            }
            let off = if poster { 101 } else { 13 };
            if !film && end > left + off + 16 {
                let title = format!("{}    ·    {}", clip.name(), clock(clip.end - clip.start));
                c.text(
                    rect(
                        left + off,
                        y + 3,
                        end - left - off - 12,
                        if clip.audio { 22 } else { 51 },
                    ),
                    &title,
                    accent,
                    -14,
                );
            }
            if clip.audio {
                let len = clip.peaks.len();
                if len > 0 {
                    for xx in ((a + 8).max(LEFT)..(end - 7).min(w)).step_by(3) {
                        let pos = clip.start + (xx - a) as u64 * (clip.end - clip.start) / n as u64;
                        let peak = clip.peaks
                            [((pos * len as u64 / clip.duration()) as usize).min(len - 1)];
                        let v = (i32::from(peak) * i32::from(clip.gain) / 660).min(if film {
                            8
                        } else {
                            14
                        });
                        c.block(
                            rect(xx, y + if film { 47 } else { 40 } - v, 2, 2 * v + 1),
                            MINT,
                            0,
                        );
                    }
                }
                c.block(
                    rect(a + 7, y + 55 - i32::from(clip.gain) * 30 / 200, n - 14, 1),
                    GOLD,
                    0,
                );
            }
            if i == self.selected {
                for xx in [a + 4, end - 6] {
                    c.block(rect(xx, y + 18, 2, 22), GOLD, 1);
                }
            }
        }
        unsafe {
            RestoreDC(dc, -1);
        }
        for (i, clip) in self.clips.iter().enumerate() {
            let row = clip.track.unwrap_or(0) as usize;
            if row < self.scroll {
                continue;
            }
            let y = top + ROW * (row - self.scroll) as i32;
            if y + 42 >= h - 26 || self.clips.iter().take(i).any(|c| c.track == clip.track) {
                continue;
            }
            c.icon(
                rect(19, y + 12, 36, 30),
                if clip.video { "\u{e714}" } else { "\u{e8d6}" },
                if self
                    .clips
                    .get(self.selected)
                    .is_some_and(|c| c.track == clip.track)
                {
                    GOLD
                } else {
                    DIM
                },
                16,
            );
            c.text(
                rect(58, y + 5, 82, 25),
                if clip.video { "Vídeo" } else { "Audio" },
                INK,
                -14,
            );
            c.text(
                rect(58, y + 27, 82, 24),
                &if clip.audio {
                    format!("{} %", clip.gain)
                } else {
                    format!("Pista {}", row + 1)
                },
                DIM,
                13,
            );
        }
        if self.clips.is_empty() {
            let center = LEFT + (w - LEFT) / 2;
            c.icon(rect(center - 20, top + 8, 40, 31), "\u{e8e5}", GOLD, 23);
            c.center(
                rect(center - 220, top + 40, 440, 24),
                "Importa un vídeo para empezar",
                INK,
                -16,
            );
            c.center(
                rect(center - 220, top + 65, 440, 23),
                "Ctrl + I   ·   Abrir proyecto con Ctrl + O",
                DIM,
                13,
            );
        }
        let head = self.px(self.player.pos);
        if head >= LEFT && head < w - 15 {
            c.block(rect(head - 1, top - 13, 2, h - top - 18), GOLD, 0);
            c.block(rect(head - 6, top - 18, 12, 10), GOLD, 3);
        }
        let media_tip = self
            .hover
            .and_then(|id| id.checked_sub(100))
            .and_then(|index| self.clips.get(index))
            .map(|clip| {
                format!(
                    "{}    ·    {}    ·    {} – {}",
                    clip.name(),
                    if clip.video { "Vídeo" } else { "Audio" },
                    clock(clip.start),
                    clock(clip.end)
                )
            });
        let tip = match self.hover {
            Some(0) => "Añadir vídeo    ·    Ctrl + I",
            Some(1) => "Deshacer    ·    Ctrl + Z",
            Some(2) => "Rehacer    ·    Ctrl + Y",
            Some(3) => "Exportar una copia sin cambiar los archivos originales",
            Some(4) => "Abrir proyecto    ·    Ctrl + O",
            Some(5) => "Guardar una versión nueva del proyecto    ·    Ctrl + S",
            Some(6) => "Reproducir o pausar    ·    Espacio",
            Some(7) => "Revisar almacenamiento y limpiar la caché",
            Some(30) => "Intercambiar Medios y Propiedades",
            Some(31) => "Restaurar la distribución inicial",
            Some(32) => "Dividir la capa en el cursor, con su audio unido    ·    Ctrl + B",
            Some(33) => "Separar el audio del vídeo    ·    Ctrl + D",
            Some(34) => "Eliminar la capa seleccionada y dejar su espacio    ·    Supr",
            Some(35) => {
                "Eliminar este intervalo de todas las capas y cerrar el hueco    ·    Mayús + Supr"
            }
            Some(36) => "Añadir o quitar una marca    ·    M    ·    [ y ] para navegar",
            Some(37) => "Subtítulos, frases y cortes desde SRT",
            Some(38) => "Mostrar un fotograma por miniatura    ·    Mayús + arrastrar para mover",
            Some(54) => "Arrastra cada punto en vertical para ajustar la aceleración de las claves",
            Some(52) => "Alternar entre 30 y 60 fps para el montaje y el MP4",
            Some(53) => "Interpolación entre claves · Lineal, acelerar, frenar o suavizar",
            Some(39) => "Editar fotogramas clave de posición, escala y opacidad",
            Some(8) => "Fotograma anterior    ·    Flecha izquierda",
            Some(9) => "Fotograma siguiente    ·    Flecha derecha",
            Some(10) => "Ajustar los bordes de las capas al cursor y a otras capas",
            Some(11 | 12) => "Zoom del montaje    ·    Ctrl + rueda del ratón",
            Some(13) => "Mostrar el montaje completo",
            Some(17) => {
                if self.layout.list {
                    "Mostrar miniaturas"
                } else {
                    "Mostrar como lista"
                }
            }
            Some(16) => "Abrir la biblioteca de tomas de Pulso",
            Some(14) => "Abrir un proyecto reciente o vaciar la lista local",
            Some(20) => "Bajar el volumen un 5 %",
            Some(21) => "Subir el volumen un 5 %",
            _ => media_tip.as_deref().unwrap_or(self.status),
        };
        c.text(
            rect(21, h - 27, w - 226, 24),
            if self.job.is_some() { self.status } else { tip },
            DIM,
            13,
        );
        c.text(
            rect(w - 190, h - 27, 180, 24),
            if self.dirty {
                "Cambios sin guardar"
            } else {
                "Proyecto local"
            },
            if self.dirty { GOLD } else { DIM },
            13,
        );
        if let Some(lib) = &self.library {
            lib.draw(c, w, h);
        }
    }
}
