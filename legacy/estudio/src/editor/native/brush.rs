use super::*;
use std::hash::{DefaultHasher, Hasher};
fn bounds(r: RECT) -> D2D_RECT_F {
    D2D_RECT_F {
        left: r.left as _,
        top: r.top as _,
        right: r.right as _,
        bottom: r.bottom as _,
    }
}
fn pt(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
impl Canvas<'_> {
    fn color(&self, c: u32, opacity: f32) -> &ID2D1SolidColorBrush {
        let [r, g, b, _] = Look::current().color(c).to_le_bytes();
        unsafe {
            self.0.brush.SetColor(&D2D1_COLOR_F {
                r: r as f32 / 255.,
                g: g as f32 / 255.,
                b: b as f32 / 255.,
                a: opacity,
            })
        }
        &self.0.brush
    }
    pub fn clip(self, r: RECT) {
        unsafe {
            self.0
                .on
                .PushAxisAlignedClip(&bounds(r), D2D1_ANTIALIAS_MODE_ALIASED)
        }
    }
    pub fn unclip(self) {
        unsafe { self.0.on.PopAxisAlignedClip() }
    }
    pub fn block(self, r: RECT, c: u32, radius: i32) {
        self.tint(r, c, radius, 1.)
    }
    pub fn tint(self, r: RECT, c: u32, radius: i32, opacity: f32) {
        if r.right <= r.left || r.bottom <= r.top {
            return;
        }
        let a = radius as f32;
        let brush = self.color(c, opacity);
        unsafe {
            if radius <= 0 {
                self.0.on.FillRectangle(&bounds(r), brush)
            } else {
                self.0.on.FillRoundedRectangle(
                    &D2D1_ROUNDED_RECT {
                        rect: bounds(r),
                        radiusX: a,
                        radiusY: a,
                    },
                    brush,
                )
            }
        }
    }
    pub fn surface(self, r: RECT, c: u32, edge: u32, radius: i32) {
        let radius = Look::current().radius(radius);
        self.block(r, edge, radius);
        self.block(
            rect(
                r.left + 1,
                r.top + 1,
                r.right - r.left - 2,
                r.bottom - r.top - 2,
            ),
            c,
            (radius - 1).max(0),
        );
    }
    pub fn switch(self, x: i32, y: i32, on: bool) {
        self.block(rect(x, y, 32, 18), if on { MINT } else { LINE }, 9);
        self.block(
            rect(x + if on { 17 } else { 3 }, y + 3, 12, 12),
            if on { BG } else { INK },
            6,
        );
    }
    fn label(self, r: RECT, s: &str, c: u32, size: i32, center: bool) {
        if r.right <= r.left || r.bottom <= r.top || s.is_empty() {
            return;
        }
        if let Ok(layout) = self
            .0
            .fonts
            .layout(s, size, r.right - r.left, r.bottom - r.top, center)
        {
            unsafe {
                self.0.on.DrawTextLayout(
                    pt(r.left as _, r.top as _),
                    &layout,
                    self.color(c, 1.),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
        }
    }
    pub fn text(self, r: RECT, s: &str, c: u32, size: i32) {
        self.label(r, s, c, size, false)
    }
    pub fn center(self, r: RECT, s: &str, c: u32, size: i32) {
        self.label(r, s, c, size, true)
    }
    pub fn line(self, a: (i32, i32), b: (i32, i32), c: u32, width: f32) {
        unsafe {
            self.0.on.DrawLine(
                pt(a.0 as f32 + 0.5, a.1 as f32 + 0.5),
                pt(b.0 as f32 + 0.5, b.1 as f32 + 0.5),
                self.color(c, 1.),
                width,
                None,
            )
        }
    }
    pub fn icon(self, r: RECT, s: &str, c: u32, size: i32) {
        if !vectors::icon(r, s, size, |path, width| {
            let brush = self.color(c, 1.);
            for pair in path.windows(2) {
                let ((x, y), (a, b)) = (pair[0], pair[1]);
                if x.is_finite() && a.is_finite() {
                    unsafe { self.0.on.DrawLine(pt(x, y), pt(a, b), brush, width, None) }
                }
            }
            true
        }) {
            self.center(r, s, c, size + 100)
        }
    }
    pub fn logo(self, x: i32, y: i32) {
        // Reuse the embedded, uncompressed 32-bit DIB in the branded ICO.
        static MARK: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let bytes = MARK.get_or_init(|| {
            let ico = include_bytes!("../../../../assets/brand/Estudio.ico");
            let mut out = Vec::with_capacity(32 * 32 * 4);
            for entry in ico[6..].as_chunks::<16>().0.iter().take(ico[4] as usize) {
                if entry[0] != 32 || entry[1] != 32 {
                    continue;
                }
                let offset = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize + 40;
                if let Some(data) = ico.get(offset..offset + 32 * 32 * 4) {
                    for row in data.as_chunks::<128>().0.iter().rev() {
                        for px in row.as_chunks::<4>().0 {
                            out.extend(
                                px[..3]
                                    .iter()
                                    .map(|v| (*v as u16 * px[3] as u16 / 255) as u8),
                            );
                            out.push(px[3]);
                        }
                    }
                }
                break;
            }
            out
        });
        self.image(rect(x, y, 32, 32), bytes, 32, 32);
    }
    pub fn image(self, r: RECT, bytes: &[u8], w: i32, h: i32) {
        self.display(r, bytes, w, h, None)
    }
    pub fn display(
        self,
        r: RECT,
        bytes: &[u8],
        w: i32,
        h: i32,
        color: Option<&booki_estudio::color::Color>,
    ) {
        if bytes.len() != (w * h * 4) as usize || r.right <= r.left || r.bottom <= r.top {
            return;
        }
        let size = D2D_SIZE_U {
            width: w as u32,
            height: h as u32,
        };
        let on = &self.0.on;
        let props = properties(
            D2D1_BITMAP_OPTIONS_NONE,
            if w == 32 && h == 32 {
                D2D1_ALPHA_MODE_PREMULTIPLIED
            } else {
                D2D1_ALPHA_MODE_IGNORE
            },
        );
        let stride = w as u32 * 4;
        unsafe {
            let make = || on.CreateBitmap(size, Some(bytes.as_ptr().cast()), stride, &props);
            let bitmap = if w.max(h) > 256 {
                // One upload slot for moving video, never cache a stream of frames.
                let mut frame = self.0.frame.borrow_mut();
                if let Some(old) = frame.as_ref()
                    && old.GetPixelSize() == size
                {
                    if old
                        .CopyFromMemory(None, bytes.as_ptr().cast(), stride)
                        .is_err()
                    {
                        return;
                    }
                    old.clone()
                } else {
                    let Ok(b) = make() else { return };
                    *frame = Some(b.clone());
                    b
                }
            } else {
                let mut cache = self.0.images.borrow_mut();
                let mut hash = DefaultHasher::new();
                hash.write(bytes);
                let key = (w, h, hash.finish());
                if let Some(b) = cache.get(&key) {
                    b.clone()
                } else {
                    let Ok(b) = make() else { return };
                    if cache.len() >= 256 {
                        cache.clear()
                    }
                    cache.insert(key, b.clone());
                    b
                }
            };
            if let Some(grade) = color.filter(|c| c.enabled()) {
                if self.graded(r, &bitmap, grade).is_ok() {
                    return;
                }
                let mut cpu = bytes.to_vec();
                for px in cpu.as_chunks_mut::<4>().0 {
                    let [red, g, b] = grade.rgb([px[2], px[1], px[0]].map(|v| v as f32 / 255.));
                    px[..3].copy_from_slice(&[b, g, red]);
                }
                if bitmap
                    .CopyFromMemory(None, cpu.as_ptr().cast(), stride)
                    .is_err()
                {
                    return;
                }
            }
            on.DrawBitmap(
                &bitmap,
                Some(&bounds(r)),
                1.,
                D2D1_INTERPOLATION_MODE_LINEAR,
                None,
                None,
            );
        }
    }
}

impl Canvas<'_> {
    pub fn subtitle(self, r: RECT, s: &str, face: booki_estudio::cinema::Type, em: i32) {
        self.subtitle_fx(r, s, face, em, 1., None)
    }
    pub fn subtitle_fx(
        self,
        r: RECT,
        s: &str,
        face: booki_estudio::cinema::Type,
        em: i32,
        alpha: f32,
        word: Option<std::ops::Range<usize>>,
    ) {
        let Ok(layout) = self
            .0
            .fonts
            .subtitle(s, face, em, r.right - r.left, r.bottom - r.top)
        else {
            return;
        };
        unsafe {
            if face == booki_estudio::cinema::Type::Contrast {
                let mut m = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut m).is_ok() {
                    self.tint(
                        rect(
                            r.left + m.left as i32 - 7,
                            r.top + m.top as i32 - 4,
                            m.width as i32 + 14,
                            m.height as i32 + 8,
                        ),
                        0,
                        4,
                        0.84 * alpha,
                    );
                }
            }
            let edge = (em as f32 / 25.).max(0.75);
            for (dx, dy) in [(-1., 0.), (1., 0.), (0., -1.), (0., 1.), (0., 2.)] {
                self.0.on.DrawTextLayout(
                    pt(r.left as f32 + dx * edge, r.top as f32 + dy * edge),
                    &layout,
                    self.color(0, 0.5 * alpha),
                    D2D1_DRAW_TEXT_OPTIONS_CLIP,
                );
            }
            let accent = word.and_then(|r| {
                let span = DWRITE_TEXT_RANGE {
                    startPosition: s[..r.start].encode_utf16().count() as u32,
                    length: s[r].encode_utf16().count() as u32,
                };
                let [red, green, blue, _] = booki_estudio::cinema::EMPHASIS.to_le_bytes();
                let brush = self
                    .0
                    .on
                    .CreateSolidColorBrush(
                        &D2D1_COLOR_F {
                            r: red as f32 / 255.,
                            g: green as f32 / 255.,
                            b: blue as f32 / 255.,
                            a: alpha,
                        },
                        None,
                    )
                    .ok()?;
                layout.SetDrawingEffect(&brush, span).ok()?;
                Some(span)
            });
            self.0.on.DrawTextLayout(
                pt(r.left as f32, r.top as f32),
                &layout,
                self.color(face.ink(), alpha),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
            );
            // Layouts are shared with future frames. Restore the plain brush.
            if let Some(span) = accent {
                let _ = layout.SetDrawingEffect(None, span);
            }
        }
    }
}
