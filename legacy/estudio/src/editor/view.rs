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
    pub fn base_top(&self) -> i32 {
        self.height * 3 / 5 + ((self.height - 800) / 3).clamp(0, 96)
    }
    pub fn top(&self) -> i32 {
        (self.base_top() + self.layout.split).clamp(
            if self.mixer.open {
                (self.height - 108).clamp(492, 564)
            } else {
                408
            },
            (self.height - 108).max(492),
        )
    }
    pub(super) fn transport_bar(&self) -> RECT {
        if self.focus_view {
            rect(40, self.height - 82, self.width - 80, 14)
        } else {
            rect(
                242 + self.side(),
                self.top() - 144,
                self.width - 484 - 2 * self.side(),
                13,
            )
        }
    }
    fn progress(&self, c: Canvas) {
        let r = self.transport_bar();
        let bar = (r.right - r.left).max(1);
        let done =
            (bar as u64 * self.player.pos / length(&self.clips).max(1)).min(bar as u64) as i32;
        c.block(rect(r.left, r.top + 6, bar, 2), LINE, 1);
        c.block(rect(r.left, r.top + 6, done, 2), GOLD, 1);
        if self.focus_view {
            for ms in &self.notes.marks {
                if *ms < length(&self.clips) {
                    let x = r.left + (bar as u64 * ms / length(&self.clips)) as i32;
                    c.block(rect(x - 1, r.top + 2, 3, 10), MINT, 1);
                }
            }
        }
        c.block(rect(r.left + done - 4, r.top + 3, 8, 8), GOLD, 4);
    }
    fn focus_controls(&self) -> [(usize, RECT, &'static str); 4] {
        let (w, h) = (self.width, self.height);
        [
            (61, rect(w - 156, 12, 132, 34), "Salir   ·   Esc"),
            (8, rect(w / 2 - 88, h - 56, 40, 40), "\u{e892}"),
            (
                6,
                rect(w / 2 - 22, h - 58, 44, 44),
                if self.player.playing {
                    "\u{e769}"
                } else {
                    "\u{e768}"
                },
            ),
            (9, rect(w / 2 + 48, h - 56, 40, 40), "\u{e893}"),
        ]
    }
    pub(super) fn focus_action(&self, x: i32, y: i32) -> Option<usize> {
        self.focus_controls()
            .into_iter()
            .find(|(_, r, _)| inside(*r, x, y))
            .map(|a| a.0)
    }
    fn focus_player(&self, c: Canvas) {
        let (w, h) = (self.width, self.height);
        c.block(rect(0, 0, w, h), BG, 0);
        c.logo(24, 12);
        c.text(rect(65, 9, 200, 40), "Vista previa", INK, -18);
        let (fw, fh) = self.format.size();
        let scale = ((w - 64).max(1) as f64 / fw as f64).min((h - 153).max(1) as f64 / fh as f64);
        let (a, b) = ((fw as f64 * scale) as i32, (fh as f64 * scale) as i32);
        let target = rect((w - a) / 2, 58 + (h - 153 - b) / 2, a, b);
        if let Some(v) = &self.player.current {
            self.picture(c, target, v);
            let mode = if self.player.playing {
                format!("Reproducción · {} fps", v.rate)
            } else {
                format!(
                    "Fotograma {}   ·   {} × {}",
                    self.notes.frame(self.player.pos),
                    v.w,
                    v.h
                )
            };
            c.center(rect(w / 2 - 170, 9, 340, 40), &mode, DIM, 14);
        }
        self.subtitle(c, target);
        self.progress(c);
        c.text(
            rect(40, h - 55, 170, 40),
            &format!(
                "{:02}:{:02}.{:03}",
                self.player.pos / 60000,
                self.player.pos / 1000 % 60,
                self.player.pos % 1000
            ),
            GOLD,
            -18,
        );
        c.center(
            rect(w - 175, h - 55, 150, 40),
            &clock(length(&self.clips)),
            DIM,
            16,
        );
        for (id, r, label) in self.focus_controls() {
            if id == 61 {
                c.block(r, if self.hover == Some(id) { LINE } else { CARD }, 8);
                c.center(r, label, INK, -13);
            } else {
                if id == 6 || self.hover == Some(id) {
                    c.block(r, if id == 6 { GOLD } else { LINE }, 22);
                }
                c.icon(r, label, if id == 6 { BG } else { INK }, 20);
            }
        }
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
        if !self.grade.open {
            put(18, rect(m, 70, 73, 33), "Clips", "\u{e8b9}");
            put(19, rect(m + 75, 70, 78, 33), "Texto", "\u{e7f0}");
            if !self.text_panel {
                put(
                    17,
                    rect(m + 151 + d, 71, 29, 30),
                    "",
                    if self.layout.list {
                        "\u{e80a}"
                    } else {
                        "\u{e8fd}"
                    },
                );
                put(
                    0,
                    rect(m, 113, 180 + d, 34),
                    "Vídeo, foto o audio",
                    "\u{e710}",
                );
                let half = (154 + d) / 2;
                put(98, rect(m, 153, half - 4, 28), "Color", "\u{e790}");
                let label = match self.clips.get(self.selected).map(|c| c.chroma) {
                    Some(10) => "✓ 10 %",
                    Some(20) => "✓ 20 %",
                    Some(30) => "✓ 30 %",
                    Some(40) => "✓ 40 %",
                    _ => "Croma",
                };
                put(99, rect(m + half, 153, 154 + d - half, 28), label, "");
                put(96, rect(m + 156 + d, 153, 24, 28), "", "\u{e70d}");
                put(
                    15,
                    rect(m, b - 42, 92 + d, 29),
                    if d >= 45 {
                        "Recuperaciones"
                    } else {
                        "Recuperar"
                    },
                    "",
                );
                put(
                    97,
                    rect(m + 96 + d, b - 42, 84, 29),
                    self.proxies.label(),
                    "",
                );
            } else {
                put(28, rect(m, 113, 140 + d, 34), "Transcribir", "\u{e8d6}");
                put(26, rect(m + 146 + d, 113, 34, 34), "", "\u{e710}");
                put(27, rect(m, b - 42, 180 + d, 29), "Incluir en MP4", "");
            }
        }
        for (id, r, _) in self.work_tabs() {
            put(id, r, "", "");
        }
        for (id, r) in self.grade_boxes() {
            put(id, r, "", "");
        }
        put(16, rect(490, 10, 98, 34), "Tomas", "\u{e8b9}");
        put(4, rect(164, 10, 74, 34), "Abrir", "\u{e8e5}");
        put(5, rect(238, 10, 137, 34), "Guardar como", "\u{e74e}");
        put(14, rect(375, 10, 110, 34), "Recientes", "\u{e823}");
        put(7, rect(w - 278, 10, 110, 34), "Espacio", "\u{eda2}");
        put(3, rect(w - 158, 9, 142, 36), "Exportar MP4", "\u{e898}");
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
        put(61, rect(w - 273 - d, b - 46, 34, 32), "", "\u{e740}");
        put(8, rect(w / 2 - 66, b - 46, 34, 32), "", "\u{e892}");
        put(9, rect(w / 2 + 32, b - 46, 34, 32), "", "\u{e893}");
        put(1, rect(147, b + 6, 36, 32), "", "\u{e7a7}");
        put(2, rect(187, b + 6, 36, 32), "", "\u{e7a6}");
        put(10, rect(229, b + 6, 36, 32), "", "\u{e71b}");
        if w >= 1220 {
            put(63, rect(w - 414, 10, 40, 34), "", "\u{e740}");
        }
        if w >= 1390 {
            put(
                64,
                rect(w - 590, 10, 166, 34),
                match self.layout.preview {
                    60 => "Visor · 60 fps",
                    30 => "Visor · 30 fps",
                    24 => "Visor · 24 fps",
                    _ => "Visor · Auto",
                },
                "\u{e7f4}",
            );
        }
        put(30, rect(w - 366, 10, 40, 34), "", "\u{e8ab}");
        put(31, rect(w - 322, 10, 38, 34), "", "\u{e777}");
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
        if w >= 1128 {
            put(55, rect(808, b + 6, 36, 32), "", "\u{e8c8}");
        }
        if w >= 1210 {
            put(56, rect(850, b + 6, 36, 32), "", "\u{e892}");
            put(57, rect(890, b + 6, 36, 32), "", "\u{e893}");
        }
        put(38, rect(w - 278, b + 6, 38, 32), "", "\u{e8a3}");
        put(11, rect(w - 234, b + 6, 34, 32), "", "\u{e738}");
        put(12, rect(w - 134, b + 6, 34, 32), "", "\u{e710}");
        put(13, rect(w - 92, b + 6, 76, 32), "Ajustar", "");
        if self.grade.open {
            return buttons;
        }
        for (id, r) in self.inspector_boxes() {
            put(id, r, "", "");
        }
        if self.text_panel || self.detail_only() {
            return buttons;
        }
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
                    put(58, rect(x, 117, 24, 31), "", "\u{e76b}");
                    put(59, rect(x + 156 + d, 117, 24, 31), "", "\u{e76c}");
                    put(
                        40,
                        rect(x + 27, 117, 126 + d, 31),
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
            (w * 9 / 16 + 27).min(((self.top() - 296) / 2).max(64))
        };
        (self.media_scroll..self.clips.len())
            .enumerate()
            .map(move |(n, i)| {
                let x = m + n as i32 % cols * (w + 6);
                let y = 191 + n as i32 / cols * (h + 6);
                (i, rect(x, y, w, h))
            })
            .take_while(|(_, r)| r.bottom <= self.top() - 129)
    }
    fn transcript_rows(&self) -> impl Iterator<Item = (usize, RECT)> + '_ {
        let (m, _, d) = self.columns();
        let n = ((self.top() - 284) / 52).max(1) as usize;
        let start = self
            .caption_scroll
            .min(self.notes.captions.len().saturating_sub(n));
        (start..self.notes.captions.len())
            .take(n)
            .enumerate()
            .map(move |(j, i)| (i, rect(m, 156 + j as i32 * 52, 180 + d, 48)))
    }
    #[cfg(test)]
    pub fn control_area(&self, id: usize) -> Option<RECT> {
        if id >= 3000 {
            return self
                .controls()
                .into_iter()
                .find(|b| b.id == id)
                .map(|b| b.area);
        }
        if id >= 200 {
            return self
                .transcript_rows()
                .find(|(i, _)| *i == id - 200)
                .map(|a| a.1);
        }
        if id >= 100 {
            return self
                .media_cells()
                .find(|(i, _)| *i == id - 100)
                .map(|a| a.1);
        }
        self.controls()
            .into_iter()
            .find(|b| b.id == id)
            .map(|b| b.area)
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if self.mixer.open && (54..self.top() - 146).contains(&y) {
            return Some(3101);
        }
        if self.text_panel {
            if let Some((i, _)) = self.transcript_rows().find(|(_, r)| inside(*r, x, y)) {
                return Some(200 + i);
            }
        } else if !self.grade.open
            && let Some((i, _)) = self.media_cells().find(|(_, r)| inside(*r, x, y))
        {
            return Some(i + 100);
        }
        if (self.top()..self.height - 28).contains(&y)
            && (27..52).contains(&((y - self.top()) % ROW))
        {
            let row = self.scroll + ((y - self.top()) / ROW) as usize;
            if self
                .clips
                .iter()
                .any(|v| v.track == Some(row as u8) && v.audio)
            {
                if (69..96).contains(&x) {
                    return Some(94);
                }
                if (100..127).contains(&x) {
                    return Some(95);
                }
            }
        }
        if inside(self.transport_bar(), x, y) {
            return Some(62);
        }
        if inside(self.zoom_bar(), x, y) {
            return Some(60);
        }
        self.controls()
            .into_iter()
            .find(|b| inside(b.area, x, y))
            .map(|b| b.id)
    }
    pub fn picture(&self, c: Canvas, target: RECT, v: &booki_estudio::timeline::Preview) {
        c.display(
            target,
            v.frame(self.player.pos),
            v.w as _,
            v.h as _,
            (!self.grade.compare).then_some(&self.notes.grade.color),
        );
    }
    fn meter(&self, c: Canvas) {
        let w = self.width;
        if w >= 1580 {
            let text = if self.player.playing && self.player.measured > 0 {
                if let Some(v) = &self.player.current {
                    format!("{} fps  ·  {}p", self.player.measured, v.w.min(v.h))
                } else {
                    format!("{} fps", self.player.measured)
                }
            } else if self.software {
                "Direct2D · WARP".into()
            } else {
                "Direct2D · D3D11".into()
            };
            c.center(rect(w - 748, 10, 152, 34), &text, DIM, 13);
        }
    }
    fn playhead(&self, c: Canvas) {
        let (w, h, top) = (self.width, self.height, self.top());
        let head = self.px(self.player.pos);
        if head >= LEFT && head < w - 15 {
            if self.stride() == 1 {
                let frame = self.notes.frame(self.player.pos);
                let width = (self.px(self.notes.time(frame + 1)) - head)
                    .max(1)
                    .min(w - head - 14);
                c.tint(rect(head, top - 32, width, h - top + 2), GOLD, 3, 0.11);
                c.block(rect(head, top - 3, width, 2), GOLD, 1);
            }
            c.block(rect(head - 1, top - 13, 2, h - top - 18), GOLD, 0);
            c.block(rect(head - 6, top - 18, 12, 10), GOLD, 3);
            for j in 0..5 {
                c.block(rect(head - 5 + j, top - 9 + j, 10 - 2 * j, 1), GOLD, 0);
            }
        }
    }
    fn moving(&self, c: Canvas) {
        let (w, b, d) = (self.width, self.top() - 80, self.side());
        if self.mixer.open {
            self.progress(c);
            return;
        }
        let avail = (w - 476 - 2 * d, b - 162);
        let screen = self.screen();
        if let Some(v) = &self.player.current {
            self.picture(c, screen, v);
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
        self.progress(c);
        c.text(
            rect(243 + d, b - 46, 124, 32),
            &format!(
                "{:02}:{:02}.{:03}",
                self.player.pos / 60000,
                self.player.pos / 1000 % 60,
                self.player.pos % 1000
            ),
            GOLD,
            -15,
        );
        c.center(
            rect(w - 365 - d, b - 46, 86, 32),
            &clock(length(&self.clips)),
            DIM,
            14,
        );
        if !self.grade.open && !self.text_panel && !self.detail_only() {
            self.outline(c);
        }
        self.subtitle(c, screen);
    }
    pub fn draw(&self, c: Canvas) {
        if self.player.playing
            && self.player.current.is_some()
            && !self.focus_view
            && !self.text_panel
            && self.zoom == 1
            && self.entry_drag.is_none()
            && self.library.is_none()
            && !(self.animation && !self.graph_open)
            && !self.proxies.panel
            && (self.hover.is_none() || matches!(self.hover, Some(6 | 3101)))
            && c.backdrop(|c| self.workspace(c, true)).is_ok()
        {
            self.moving(c);
            if self.mixer.open {
                self.mix_panel(c);
            }
            self.meter(c);
            self.playhead(c);
        } else {
            self.workspace(c, false)
        }
    }
    fn workspace(&self, c: Canvas, cached: bool) {
        if self.focus_view {
            self.focus_player(c);
            return;
        }
        let (w, h, top) = (self.width, self.height, self.top());
        let b = top - 80;
        let (m, x, d) = self.columns();
        c.block(rect(0, 0, w, h), BG, 0);
        c.block(rect(0, 0, w, 53), 0x1d1513, 0);
        c.block(rect(0, 52, w, 1), CARD, 0);
        c.logo(18, 10);
        c.text(rect(58, 6, 90, 40), "Estudio", INK, -21);
        for xx in [149, 484, w - 284] {
            c.block(rect(xx, 16, 1, 22), LINE, 0);
        }
        let auto = if self.auto == 0 {
            "Manual".into()
        } else {
            format!("Auto · {} s", self.auto)
        };
        let tone = if self.pending_save { GOLD } else { MINT };
        if w >= 1740 {
            c.block(rect(608, 23, 7, 7), tone, 4);
            c.text(rect(624, 10, (w / 2 - 792).min(130), 34), &auto, DIM, 12);
        }
        if !cached {
            self.meter(c);
        }
        for area in [
            rect(10, 62, 206 + d, b - 67),
            rect(224 + d, 62, w - 448 - 2 * d, b - 67),
            rect(w - 216 - d, 62, 206 + d, b - 67),
        ] {
            c.surface(area, PANEL, 0x392f29, 12);
        }
        self.work_header(c);
        if self.grade.open {
            self.grading(c)
        } else {
            c.block(rect(m, 104, 180 + d, 1), CARD, 0);
            c.block(
                rect(m + if self.text_panel { 78 } else { 3 }, 103, 65, 2),
                GOLD,
                1,
            );
            if self.text_panel {
                if self.notes.captions.is_empty() {
                    c.center(rect(m, 164, 180 + d, 24), "Sin subtítulos", INK, -14);
                    c.center(rect(m, 190, 180 + d, 22), "Ctrl + T para escribir", DIM, 12);
                }
                for (i, r) in self.transcript_rows() {
                    let sub = &self.notes.captions[i];
                    let active = (sub.at..sub.end).contains(&self.player.pos);
                    c.block(
                        r,
                        if active {
                            0x293240
                        } else if self.hover == Some(200 + i) {
                            LINE
                        } else {
                            CARD
                        },
                        7,
                    );
                    if active {
                        c.block(rect(r.left, r.top + 6, 3, 36), GOLD, 1);
                    }
                    c.text(
                        rect(m + 10, r.top + 2, 162 + d, 18),
                        &format!("{}   –   {}", clock(sub.at), clock(sub.end)),
                        if active { GOLD } else { DIM },
                        11,
                    );
                    c.text(rect(m + 10, r.top + 20, 162 + d, 23), &sub.text, INK, -13);
                }
            } else {
                if self.clips.is_empty() {
                    c.center(rect(m, 195, 180 + d, 28), "Arrastra archivos aquí", DIM, 13);
                }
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
                        c.image(r, &clip.poster, 192, 108);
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
            }
        }
        let center = w / 2;
        if w - 448 - 2 * d > 500 {
            let aspect = if self.format.size().0 > self.format.size().1 {
                "16:9"
            } else {
                "9:16"
            };
            c.block(rect(center - 28, 72, 56, 23), CARD, 6);
            c.center(rect(center - 28, 72, 56, 23), aspect, INK, -12);
        }
        if w >= 1740 {
            c.icon(rect(239 + d, 68, 23, 33), "\u{e7f4}", DIM, 15);
            c.text(rect(269 + d, 68, 110, 33), "Visor", INK, -15);
        }
        let (fw, fh) = self.format.size();
        c.center(
            rect(w - 437 - d, 68, 118, 33),
            &format!("{fw} × {fh}"),
            DIM,
            13,
        );
        let avail = (w - 476 - 2 * d, b - 162);
        c.block(rect(236 + d, 103, w - 472 - 2 * d, avail.1), 0x0e0d0c, 7);
        if !cached {
            self.moving(c);
        }
        if !self.grade.open && !self.text_panel && !self.detail_only() {
            let section = match self.clips.get(self.selected) {
                Some(t) if t.video => "Vídeo",
                Some(_) => "Audio",
                None => "Inspector",
            };
            c.text(rect(x, 75, 100 + d, 32), section, INK, -16);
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
                        c.text(rect(x, 142, 180, 27), "Composición", INK, -14);
                        c.block(rect(x, 216, 180 + d, 1), CARD, 0);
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
        }
        if !self.grade.open && !self.mixer.open {
            self.inspect(c);
        }
        c.block(rect(w / 2 - 26, b - 4, 52, 3), LINE, 1);
        c.surface(rect(10, b + 1, w - 20, h - b - 30), PANEL, 0x392f29, 12);
        c.block(rect(11, b + 45, w - 22, h - b - 86), 0x17110f, 0);
        for n in 0..((h - top - 28) / ROW) {
            let y = top + n * ROW;
            c.block(rect(LEFT, y, w - LEFT - 18, ROW - 7), 0x241c18, 6);
            let selected = self
                .clips
                .get(self.selected)
                .is_some_and(|clip| clip.track == Some((n as usize + self.scroll) as u8));
            if selected {
                c.tint(rect(16, y, LEFT - 28, ROW - 7), GOLD, 7, 0.09);
                c.block(rect(16, y + 15, 3, 28), GOLD, 2);
            }
        }
        c.text(rect(25, b + 5, 116, 34), "Secuencia", INK, -16);
        if w >= 1480 {
            let frame = self.notes.frame(self.player.pos);
            let fps = self.notes.fps();
            let stamp = format!(
                "{:02} : {:02} : {:02} : {:02}",
                frame / fps / 3600,
                frame / fps / 60 % 60,
                frame / fps % 60,
                frame % fps
            );
            if !self.player.playing {
                c.center(rect(w / 2 + 4, b + 5, 184, 34), &stamp, MINT, -16);
            }
        }
        if w >= 1790 && !self.player.playing {
            let (t, name) = if let Some(d) = &self.drag {
                let v = &self.clips[d.index];
                if matches!(d.handle, Handle::Right) {
                    (v.finish(), "Fin")
                } else {
                    (v.at, "Inicio")
                }
            } else if let Some(clip) = self
                .clips
                .get(self.selected)
                .filter(|v| !v.video && self.scrub.is_none() && self.stride() != 1)
            {
                (clip.at, "Inicio")
            } else if self.scrub.is_some() || self.stride() == 1 {
                (self.player.pos, "Cursor")
            } else {
                (0, "")
            };
            if !name.is_empty() {
                c.center(
                    rect(w - 462, b + 6, 170, 32),
                    &format!("{name}  ·  {t} ms"),
                    DIM,
                    -13,
                );
            }
        }
        let z = self.zoom_bar();
        let fraction = (self.zoom as f64).ln() / (self.max_zoom().max(2) as f64).ln();
        let knob = (56. * fraction) as i32;
        c.block(rect(z.left + 4, z.top + 15, 56, 3), LINE, 2);
        c.block(rect(z.left + 4, z.top + 15, knob, 3), GOLD, 2);
        c.block(rect(z.left - 1 + knob, z.top + 11, 11, 11), INK, 6);
        if self.zoom_drag.is_some() || self.hover == Some(60) {
            c.block(rect(z.left - 9, z.top - 28, 82, 25), LINE, 7);
            c.center(
                rect(z.left - 9, z.top - 28, 82, 25),
                &if self.stride() == 1 {
                    "1 fot.".into()
                } else {
                    format!("{} %", self.zoom * 100)
                },
                INK,
                -12,
            );
        }
        for button in self.controls() {
            let Control {
                area: r,
                id,
                label,
                glyph,
            } = button;
            if id >= 3000 || (65..=93).contains(&id) {
                continue;
            }
            let disabled = matches!(id, 1) && self.undo.is_empty()
                || id == 2 && self.redo.is_empty()
                || matches!(id, 3 | 5 | 6 | 8 | 9 |26|32..=37|55..=57) && self.clips.is_empty()
                || id == 33
                    && !self
                        .clips
                        .get(self.selected)
                        .is_some_and(|c| c.video && c.audio);
            let primary = matches!(id, 3 | 6);
            let active = (id == 27 && self.notes.burn)
                || (id == 39 && self.animation)
                || (id == 38 && self.stride() == 1)
                || (id == 10 && self.snap)
                || (id == 54 && self.graph_open)
                || self.clips.get(self.selected).is_some_and(|t| match id {
                    22 => t.denoise,
                    23 => t.voice,
                    24 => t.inset,
                    _ => false,
                });
            if matches!(id, 18 | 19) {
                let fg = if self.text_panel == (id == 19) {
                    GOLD
                } else if self.hover == Some(id) {
                    INK
                } else {
                    DIM
                };
                c.icon(rect(r.left, r.top, 22, 32), glyph, fg, 16);
                c.text(rect(r.left + 26, r.top, 49, 32), label, fg, -13);
                continue;
            }
            if matches!(id, 22..=24 | 27) {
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
                1 | 2 | 4 | 5 | 7 | 8 | 9 | 10 | 11 | 12 | 13 | 14 | 15 | 17 | 25 | 30..=38 | 55..=59
            );
            if !flat || self.hover == Some(id) || active {
                if matches!(id, 0 | 28) && self.hover != Some(id) {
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
                    if matches!(id, 0 | 28) { GOLD } else { fg },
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
                        rect(xx + 8, top - 34, 64, 24),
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
        c.clip(rect(LEFT, top, w - 19 - LEFT, h - 30 - top));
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
                (0x39321c, MINT)
            } else if clip.inset {
                (0x503043, 0xcbabff)
            } else {
                (0x593727, LILAC)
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
                    let width = (end - left - 19).min(186);
                    c.tint(rect(left + 7, y + 5, width, 19), 0x181412, 4, 0.84);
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
            if clip.video && clip.entry != booki_estudio::cinema::Entry::Cut && n > 32 {
                let dx = (self.px(clip.at + clip.entry_ms) - a).clamp(4, n - 4);
                c.tint(rect(a + 2, y + 3, dx, ROW - 13), GOLD, 5, 0.16);
                c.line((a + 3, y + ROW - 13), (a + dx, y + 5), GOLD, 1.6);
            }
            let poster =
                !film && clip.video && !clip.audio && end - left > 178 && !clip.poster.is_empty();
            if poster {
                c.image(rect(left + 10, y + 7, 80, 45), &clip.poster, 192, 108);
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
                self.draw_wave(c, clip, (a, end, y), film);
                let level = y + 55 - i32::from(clip.gain) * 30 / 200;
                c.tint(
                    rect(a + 7, level, n - 14, 1),
                    GOLD,
                    0,
                    if i == self.selected { 0.85 } else { 0.4 },
                );
                if i == self.selected && end - left > 54 {
                    c.block(rect(left + 11, level - 2, 20, 5), GOLD, 3);
                }
            }
            if i == self.selected {
                for xx in [a + 4, end - 6] {
                    c.block(rect(xx, y + 18, 2, 22), GOLD, 1);
                }
            }
        }
        c.unclip();
        for (i, clip) in self.clips.iter().enumerate() {
            let row = clip.track.unwrap_or(0) as usize;
            if row < self.scroll {
                continue;
            }
            let y = top + ROW * (row - self.scroll) as i32;
            if y + 42 >= h - 26 || self.clips.iter().take(i).any(|c| c.track == clip.track) {
                continue;
            }
            self.track_head(c, row, y);
        }
        if self.clips.is_empty() {
            let center = LEFT + (w - LEFT) / 2;
            c.icon(rect(center - 20, top + 8, 40, 31), "\u{e8e5}", GOLD, 23);
            c.center(
                rect(center - 220, top + 40, 440, 24),
                "Importa vídeo o audio para empezar",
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
        if !cached {
            self.playhead(c);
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
            Some(97) => "Crear copias ligeras para editar. Se conserva la calidad de exportación.",
            Some(3100) => "Mezclador, balance y automatización   ·   A",
            Some(3101) => {
                "Nivel estimado por pista  ·  Salida estéreo medida en la mezcla  ·  Clic derecho para restablecer"
            }
            Some(3001) => "Color y película   ·   C",
            Some(3009) => {
                "Comparar la corrección de color sin alterar la textura ni el archivo final"
            }
            Some(18) => "Clips del montaje · Pulsa una miniatura para localizar el fragmento",
            Some(19) => "Revisar el texto y saltar al inicio de cada frase",
            Some(28) => "OpenCode Go · Enviar solo el audio elegido tras tu confirmación",
            Some(26) => "Añadir o editar el subtítulo en el cursor    ·    Ctrl + T",
            Some(27) => "Incluir los subtítulos en el vídeo exportado",
            Some(55) => "Duplicar al final de la pista    ·    Ctrl + Mayús + D",
            Some(56) => "Recortar el inicio hasta el cursor   ·   Ctrl + Q",
            Some(57) => "Recortar el final desde el cursor   ·   Ctrl + E",
            Some(58) => "Clave anterior",
            Some(59) => "Clave siguiente",
            Some(65) => "Configura la entrada del fragmento seleccionado",
            Some(94) => "M · Silenciar o activar toda la pista, también al exportar",
            Some(95) => "S · Escuchar solo esta pista sin cambiar el MP4",
            Some(90..=93) => "Animación al incrustar · El ritmo de las palabras es aproximado",
            Some(3020..=3031) => "Arrastra para ajustar · Clic derecho para restablecer",
            Some(66..=69) => "Estilo de todos los subtítulos del proyecto",
            Some(70..=73) => "Ajustar el tamaño o la altura del texto",
            Some(74..=77) => "Textura de luminancia aplicada al vídeo antes de los subtítulos",
            Some(78..=81) => "Haz clic para aplicar o arrastra la transición sobre un vídeo.",
            Some(82..=85) => "Duración de la entrada, limitada a la longitud del fragmento",
            Some(63) => "Pantalla completa    ·    F11",
            Some(64) => {
                "Cambiar la cadencia del visor. Auto sigue el proyecto y se adapta a la carga."
            }
            Some(61) => "Ampliar el visor    ·    F",
            Some(62) => "Ir a este punto del vídeo",
            Some(60) => "Arrastra para acercarte hasta un fotograma por miniatura",
            Some(200..) => "Saltar a esta frase    ·    Ctrl + T para editar",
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
        if let Some(id @ (1 | 2 | 8..=12 | 17 | 30 | 31 | 36..=38 | 55..=59 | 61 | 63)) = self.hover
            && let Some(button) = self.controls().iter().find(|button| button.id == id)
        {
            let r = button.area;
            let short = tip.split("   ").next().unwrap_or(tip);
            let width = (short.chars().count() as i32 * 7 + 26).min(w - 40);
            let center = ((r.left + r.right) / 2 - width / 2).clamp(12, w - width - 12);
            let y = if r.top < 100 || matches!(id, 8 | 9) {
                r.bottom + 5
            } else {
                r.top - 34
            };
            c.surface(rect(center, y, width, 29), CARD, LINE, 7);
            c.center(rect(center + 5, y, width - 10, 29), short, INK, -12);
        }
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
        if self.mixer.open && !cached {
            self.mix_panel(c);
        }
        self.entry_overlay(c);
        if self.proxies.panel {
            self.proxy_overlay(c);
        }
        if let Some(lib) = &self.library {
            if let Some((x, y)) = lib.drag {
                let valid = (LEFT..w).contains(&x) && (self.top()..h - 28).contains(&y);
                let at =
                    self.notes
                        .time(self.notes.frame(
                            self.origin() + ((x - LEFT).max(0) as f64 / self.scale()) as u64,
                        ))
                        .min(length(&self.clips));
                let tag = rect(
                    (x - 104).clamp(0, (w - 208).max(0)),
                    (y - 56).max(0),
                    208,
                    37,
                );
                if valid {
                    c.block(
                        rect(self.px(at), self.top(), 2, h - self.top() - 28),
                        GOLD,
                        1,
                    );
                }
                c.block(tag, if valid { GOLD } else { CARD }, 9);
                let s = if valid {
                    format!("Nueva capa  ·  {:.2} s", at as f64 / 1000.)
                } else {
                    "Suelta en la secuencia".into()
                };
                c.center(tag, &s, if valid { BG } else { INK }, -13);
                return;
            }
            c.tint(rect(0, 0, w, h), 0, 0, 0.6);
            lib.draw(c, w, h);
        }
    }
}
