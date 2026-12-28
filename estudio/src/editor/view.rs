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
        (self.height * 3 / 5 + self.divider).clamp(370, (self.height - 108).max(370))
    }
    fn controls(&self) -> Vec<Control> {
        let (w, b) = (self.width, self.top() - 80);
        let mut buttons = Vec::with_capacity(24);
        let mut put = |id, area, label, glyph| {
            buttons.push(Control {
                id,
                area,
                label,
                glyph,
            })
        };
        put(4, rect(225, 13, 88, 34), "Abrir", "\u{e8e5}");
        put(5, rect(320, 13, 132, 34), "Guardar como", "\u{e74e}");
        put(14, rect(459, 13, 116, 34), "Recientes", "\u{e823}");
        put(7, rect(w - 278, 13, 110, 34), "Espacio", "\u{eda2}");
        put(3, rect(w - 158, 12, 142, 36), "Exportar MP4", "\u{e898}");
        put(0, rect(23, 122, 180, 34), "Añadir vídeo", "\u{e710}");
        put(15, rect(23, b - 46, 180, 32), "Recuperaciones", "\u{e81c}");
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
        put(10, rect(240, b + 6, 109, 32), "Imán", "\u{e71b}");
        put(11, rect(w - 234, b + 6, 34, 32), "", "\u{e738}");
        put(12, rect(w - 134, b + 6, 34, 32), "", "\u{e710}");
        put(13, rect(w - 92, b + 6, 76, 32), "Ajustar", "");
        if let Some(clip) = self.clips.get(self.selected) {
            let x = w - 203;
            if clip.audio {
                put(20, rect(x, 172, 34, 30), "", "\u{e738}");
                put(21, rect(x + 146, 172, 34, 30), "", "\u{e710}");
                put(
                    22,
                    rect(x, 211, 180, 32),
                    "Reducir ruido",
                    if clip.denoise { "\u{e73e}" } else { "\u{e739}" },
                );
                put(
                    23,
                    rect(x, 250, 180, 32),
                    "Mejorar voz",
                    if clip.voice { "\u{e73e}" } else { "\u{e739}" },
                );
            } else {
                put(
                    24,
                    rect(x, 180, 180, 34),
                    "En esquina",
                    if clip.inset { "\u{e73e}" } else { "\u{e739}" },
                );
            }
            if b > 347 {
                put(25, rect(x, b - 46, 180, 32), "Opciones de capa", "\u{e712}");
            }
        }
        buttons
    }
    pub fn hit(&self, x: i32, y: i32) -> Option<usize> {
        if (23..203).contains(&x) && (168..self.top() - 132).contains(&y) {
            let index = self.scroll + ((y - 168) / 61) as usize;
            if index < self.clips.len()
                && 168 + (index - self.scroll) as i32 * 61 + 56 <= self.top() - 132
            {
                return Some(index + 100);
            }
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
        let x = w - 203;
        c.block(rect(0, 0, w, h), BG, 0);
        c.logo(18, 14);
        c.text(rect(60, 9, 82, 40), "Pulso", INK, -21);
        c.text(rect(125, 10, 92, 40), "/   Estudio", GOLD, -16);
        let auto = if self.auto == 0 {
            "Manual".into()
        } else {
            format!("Autoguardado   {} s", self.auto)
        };
        c.text(
            rect(590, 12, w - 880, 34),
            &auto,
            if self.pending_save { GOLD } else { DIM },
            13,
        );
        for area in [
            rect(10, 62, 206, b - 67),
            rect(224, 62, w - 448, b - 67),
            rect(w - 216, 62, 206, b - 67),
        ] {
            c.block(area, PANEL, 12);
        }
        c.text(rect(24, 76, 170, 34), "Medios", INK, -18);
        c.center(
            rect(165, 79, 38, 26),
            &self.clips.len().to_string(),
            DIM,
            -14,
        );
        for (i, clip) in self.clips.iter().enumerate().skip(self.scroll) {
            let y = 168 + (i - self.scroll) as i32 * 61;
            if y + 56 > b - 52 {
                break;
            }
            let active = i == self.selected;
            c.block(
                rect(23, y, 180, 55),
                if active {
                    0x303941
                } else if self.hover == Some(i + 100) {
                    LINE
                } else {
                    CARD
                },
                8,
            );
            if active {
                c.block(rect(23, y + 10, 3, 35), GOLD, 1);
            }
            let r = rect(32, y + 10, 62, 35);
            if clip.video {
                c.image(r, &clip.poster, 96, 54);
            } else {
                c.icon(r, "\u{e8d6}", MINT, 20);
            }
            c.text(
                rect(101, y + 6, 94, 21),
                if clip.video {
                    if clip.inset {
                        "Superposición"
                    } else {
                        "Vídeo"
                    }
                } else {
                    "Audio"
                },
                if active { GOLD } else { INK },
                -13,
            );
            c.text(
                rect(101, y + 26, 99, 22),
                &clock(clip.end - clip.start),
                DIM,
                13,
            );
        }
        c.text(rect(240, 68, 115, 34), "Visor", INK, -16);
        let (fw, fh) = self.format.size();
        c.text(
            rect(w - 392, 68, 165, 34),
            &format!("{fw} × {fh}    ·    30 fps"),
            DIM,
            14,
        );
        let avail = (w - 476, b - 162);
        let scale = (avail.0 as f32 / fw as f32).min(avail.1 as f32 / fh as f32);
        let (dw, dh) = ((fw as f32 * scale) as i32, (fh as f32 * scale) as i32);
        let screen = rect((w - dw) / 2, 103 + (avail.1 - dh) / 2, dw, dh);
        c.block(rect(236, 103, w - 472, avail.1), 0x0e0d0c, 7);
        if let Some(v) = &self.player.current {
            c.image(screen, v.frame(self.player.pos), v.w as i32, v.h as i32);
        } else {
            c.center(
                rect(243, 103 + avail.1 / 2 - 19, w - 486, 38),
                if self.clips.is_empty() {
                    "Añade un vídeo o abre un proyecto"
                } else {
                    "Preparando imagen…"
                },
                DIM,
                15,
            );
        }
        c.text(
            rect(243, b - 46, 124, 32),
            &clock(self.player.pos),
            GOLD,
            -15,
        );
        c.center(
            rect(w - 361, b - 46, 124, 32),
            &clock(length(&self.clips)),
            DIM,
            14,
        );
        c.text(rect(x, 76, 180, 34), "Propiedades", INK, -18);
        if let Some(clip) = self.clips.get(self.selected) {
            c.text(rect(x, 111, 180, 27), &clip.name(), DIM, 14);
            if clip.audio {
                c.text(rect(x, 142, 180, 27), "Volumen", INK, -14);
                c.center(
                    rect(x + 35, 172, 110, 30),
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
        } else {
            c.text(rect(x, 117, 180, 30), "Selecciona una capa", DIM, 14);
        }
        c.block(rect(w / 2 - 26, b - 4, 52, 3), LINE, 1);
        c.block(rect(10, b + 1, w - 20, h - b - 30), PANEL, 10);
        c.text(rect(26, b + 5, 119, 34), "Montaje", INK, -17);
        c.center(
            rect(w - 199, b + 6, 65, 32),
            &format!("{} %", self.zoom * 100),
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
            let active = (id == 10 && self.snap)
                || self.clips.get(self.selected).is_some_and(|t| match id {
                    22 => t.denoise,
                    23 => t.voice,
                    24 => t.inset,
                    _ => false,
                });
            let (bg, fg) = if disabled {
                (PANEL, 0x837870)
            } else if primary {
                (
                    if self.hover == Some(id) {
                        0xaad7ff
                    } else {
                        GOLD
                    },
                    BG,
                )
            } else if self.hover == Some(id) {
                (LINE, INK)
            } else if active {
                (0x3a3930, MINT)
            } else {
                (CARD, INK)
            };
            c.block(r, bg, if id == 6 { 20 } else { 8 });
            if label.is_empty() {
                c.icon(r, glyph, fg, 16);
            } else if glyph.is_empty() {
                c.center(r, label, fg, -14);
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
                    -14,
                );
            }
        }
        c.block(rect(20, b + 44, w - 40, 1), CARD, 0);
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
                c.block(rect(xx, top - 8, 1, h - top - 25), LINE, 0);
            }
            t += step;
        }
        unsafe {
            SaveDC(dc);
            IntersectClipRect(dc, LEFT, top, w - 19, h - 30);
        }
        for (i, clip) in self.clips.iter().enumerate().skip(self.scroll) {
            let y = top + ROW * (i - self.scroll) as i32;
            if y >= h - 30 {
                break;
            }
            let (a, end) = self.bounds(clip);
            if end <= LEFT || a > w {
                continue;
            }
            let n = end - a;
            let (base, accent) = if !clip.video {
                (0x3d3930, MINT)
            } else if clip.inset {
                (0x463547, 0xcbabff)
            } else {
                (0x534238, LILAC)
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
            let poster = clip.video && !clip.audio && end - left > 178 && !clip.poster.is_empty();
            if poster {
                c.image(rect(left + 10, y + 7, 80, 45), &clip.poster, 96, 54);
            }
            let off = if poster { 101 } else { 13 };
            if end > left + off + 16 {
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
                        let v = (i32::from(peak) * i32::from(clip.gain) / 660).min(14);
                        c.block(rect(xx, y + 40 - v, 2, 2 * v + 1), MINT, 0);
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
        for (i, clip) in self.clips.iter().enumerate().skip(self.scroll) {
            let y = top + ROW * (i - self.scroll) as i32;
            if y + 42 >= h - 26 {
                break;
            }
            c.icon(
                rect(19, y + 12, 36, 30),
                if clip.video { "\u{e714}" } else { "\u{e8d6}" },
                if i == self.selected { GOLD } else { DIM },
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
                    format!("Capa {}", i + 1)
                },
                DIM,
                13,
            );
        }
        let head = self.px(self.player.pos);
        if head >= LEFT && head < w - 15 {
            c.block(rect(head - 1, top - 13, 2, h - top - 18), GOLD, 0);
            c.block(rect(head - 6, top - 18, 12, 10), GOLD, 3);
        }
        let tip = match self.hover {
            Some(0) => "Añadir vídeo    ·    Ctrl + I",
            Some(1) => "Deshacer    ·    Ctrl + Z",
            Some(2) => "Rehacer    ·    Ctrl + Y",
            Some(3) => "Exportar una copia sin cambiar los archivos originales",
            Some(4) => "Abrir proyecto    ·    Ctrl + O",
            Some(5) => "Guardar una versión nueva del proyecto    ·    Ctrl + S",
            Some(6) => "Reproducir o pausar    ·    Espacio",
            Some(7) => "Revisar almacenamiento y limpiar la caché",
            Some(8) => "Retroceder un segundo",
            Some(9) => "Avanzar un segundo",
            Some(10) => "Ajustar los bordes de las capas al cursor y a otras capas",
            Some(11 | 12) => "Zoom del montaje    ·    Ctrl + rueda del ratón",
            Some(13) => "Mostrar el montaje completo",
            Some(14) => "Abrir un proyecto reciente o vaciar la lista local",
            Some(20) => "Bajar el volumen un 5 %",
            Some(21) => "Subir el volumen un 5 %",
            _ => self.status,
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
    }
}
