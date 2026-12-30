//! Direct2D and DirectWrite for the panel and its native focusable buttons.
use super::*;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    Win32::{
        Foundation::RECT as Bounds,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
            Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM,
            Gdi,
        },
    },
    core::{Result as Win, w},
};
use windows_numerics::Vector2;
type Box4 = [f32; 4];
type Fonts = HashMap<(i32, bool, bool), IDWriteTextFormat>;
struct Brush {
    dc: ID2D1DCRenderTarget,
    ink: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    fonts: RefCell<Fonts>,
    bitmap: RefCell<Option<(ID2D1Bitmap, Option<Instant>)>>,
}
fn rgba(c: u32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a: 1.,
    }
}
fn area([x, y, w, h]: Box4) -> D2D_RECT_F {
    D2D_RECT_F {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn pixel() -> D2D1_PIXEL_FORMAT {
    D2D1_PIXEL_FORMAT {
        format: DXGI_FORMAT_B8G8R8A8_UNORM,
        alphaMode: D2D1_ALPHA_MODE_IGNORE,
    }
}
thread_local! {static DRAW:RefCell<[Option<Brush>;2]>=const{RefCell::new([None,None])};}
pub(super) fn release_preview() {
    DRAW.with(|d| {
        if let Some(b) = &d.borrow()[0] {
            b.bitmap.borrow_mut().take();
        }
    });
}
unsafe fn render(hdc: HDC, r: RECT, child: bool, f: impl FnOnce(&Brush)) -> Win<()> {
    DRAW.with(|d| {
        let mut state = d.borrow_mut();
        let slot = &mut state[child as usize];
        if slot.is_none() {
            *slot = Some(Brush::new()?);
        }
        let b = slot.as_ref().unwrap();
        b.dc.BindDC(
            Gdi::HDC(hdc),
            &Bounds {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
            },
        )?;
        b.dc.BeginDraw();
        f(b);
        let result = b.dc.EndDraw(None, None);
        if result.is_err() {
            *slot = None;
        }
        result
    })
}
impl Brush {
    unsafe fn new() -> Win<Self> {
        let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
        let dc = factory.CreateDCRenderTarget(&D2D1_RENDER_TARGET_PROPERTIES {
            pixelFormat: pixel(),
            dpiX: 96.,
            dpiY: 96.,
            ..Default::default()
        })?;
        let ink = dc.CreateSolidColorBrush(&rgba(INK), None)?;
        let write = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        Ok(Self {
            dc,
            ink,
            write,
            fonts: RefCell::default(),
            bitmap: RefCell::default(),
        })
    }
    fn pen(&self, c: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.ink.SetColor(&rgba(c));
        }
        &self.ink
    }
    fn box4(&self, r: Box4, radius: f32, c: u32) {
        unsafe {
            self.dc.FillRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: area(r),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.pen(c),
            );
        }
    }
    fn ring(&self, r: Box4, radius: f32, c: u32) {
        unsafe {
            self.dc.DrawRoundedRectangle(
                &D2D1_ROUNDED_RECT {
                    rect: area(r),
                    radiusX: radius,
                    radiusY: radius,
                },
                self.pen(c),
                1.,
                None,
            );
        }
    }
    fn line(&self, x: f32, y: f32, a: f32, b: f32, c: u32) {
        unsafe {
            self.dc.DrawLine(
                Vector2 { X: x, Y: y },
                Vector2 { X: a, Y: b },
                self.pen(c),
                1.6,
                None,
            );
        }
    }
    fn text(&self, s: &str, r: Box4, size: i32, c: u32, center: bool) {
        unsafe {
            let mut fonts = self.fonts.borrow_mut();
            let key = (size.abs(), size < 0, center);
            if let std::collections::hash_map::Entry::Vacant(e) = fonts.entry(key) {
                let Ok(fmt) = self.write.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    if size < 0 {
                        DWRITE_FONT_WEIGHT_SEMI_BOLD
                    } else {
                        DWRITE_FONT_WEIGHT_NORMAL
                    },
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    key.0 as f32,
                    w!("es"),
                ) else {
                    return;
                };
                let _ = fmt.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP);
                let _ = fmt.SetParagraphAlignment(DWRITE_PARAGRAPH_ALIGNMENT_CENTER);
                if center {
                    let _ = fmt.SetTextAlignment(DWRITE_TEXT_ALIGNMENT_CENTER);
                }
                if let Ok(end) = self.write.CreateEllipsisTrimmingSign(&fmt) {
                    let _ = fmt.SetTrimming(
                        &DWRITE_TRIMMING {
                            granularity: DWRITE_TRIMMING_GRANULARITY_CHARACTER,
                            ..Default::default()
                        },
                        &end,
                    );
                }
                e.insert(fmt);
            }
            self.dc.DrawText(
                &s.encode_utf16().collect::<Vec<_>>(),
                &fonts[&key],
                &area(r),
                self.pen(c),
                D2D1_DRAW_TEXT_OPTIONS_CLIP,
                DWRITE_MEASURING_MODE_NATURAL,
            );
        }
    }
    fn icon(&self, id: i32, x: f32, y: f32, c: u32) {
        let l = |a: f32, b: f32, d: f32, e: f32| self.line(x + a, y + b, x + d, y + e, c);
        match id {
            LIGHT => {
                self.ring([x - 4., y - 4., 8., 8.], 4., c);
                for i in 0..8 {
                    let (s, c) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                    l(6.5 * c, 6.5 * s, 9. * c, 9. * s);
                }
            }
            CAM | VIDEO => {
                self.ring([x - 10., y - 6.5, 13., 13.], 3., c);
                l(3., -2., 9., -5.5);
                l(9., -6., 9., 6.);
                l(9., 5.5, 3., 2.);
            }
            MIC | AUDIO => {
                self.ring([x - 3.5, y - 9., 7., 12.], 3.5, c);
                for i in 0..12 {
                    let a = i as f32 * std::f32::consts::PI / 12.;
                    let z = (i + 1) as f32 * std::f32::consts::PI / 12.;
                    l(7. * a.cos(), 6. * a.sin(), 7. * z.cos(), 6. * z.sin());
                }
                l(0., 6., 0., 10.);
                l(-3.5, 10., 3.5, 10.);
            }
            ENGINE => {
                for (i, h) in [4., 10., 16., 9., 5.].into_iter().enumerate() {
                    self.box4([x - 9. + 4. * i as f32, y - h / 2., 2., h], 1., c);
                }
            }
            DEST => {
                self.ring([x - 6., y - 2., 12., 10.], 2., c);
                self.ring([x - 3.5, y - 9., 7., 7.], 3.5, c);
                l(0., 1., 0., 5.);
            }
            REFRESH => {
                self.ring([x - 6.5, y - 6.5, 13., 13.], 6.5, c);
                l(2., -4., 7., -4.);
                l(6., -4., 6., -9.);
            }
            CABLE => {
                for (i, dx) in [-3., 4., -1.].into_iter().enumerate() {
                    let y = y - 6. + 6. * i as f32;
                    self.box4([x - 8., y, 16., 1.4], 0.7, c);
                    self.box4([x + dx - 2., y - 1.5, 4., 4.5], 2., c);
                }
            }
            GREEN => {
                self.ring([x - 9., y - 6., 18., 12.], 2., c);
                l(-4., 9., 4., 9.);
                l(0., 6., 0., 9.);
            }
            SOFT | STRONG => {
                for i in 0..5 {
                    for j in 0..5 {
                        if (i - 2) * (i - 2) + (j - 2) * (j - 2) > 5 {
                            continue;
                        }
                        let d = if id == SOFT {
                            1.1 + i as f32 * 0.39
                        } else {
                            2.7
                        };
                        self.box4(
                            [
                                x + (i - 2) as f32 * 4. - d / 2.,
                                y + (j - 2) as f32 * 4. - d / 2.,
                                d,
                                d,
                            ],
                            d / 2.,
                            c,
                        );
                    }
                }
            }
            _ => {}
        }
    }
    unsafe fn video(&self, pic: &Picture) -> Win<()> {
        let mut stored = self.bitmap.borrow_mut();
        let size = D2D_SIZE_U {
            width: pic.w as u32,
            height: pic.h as u32,
        };
        if stored
            .as_ref()
            .is_none_or(|(b, _)| b.GetPixelSize() != size)
        {
            *stored = Some((
                self.dc.CreateBitmap(
                    size,
                    None,
                    0,
                    &D2D1_BITMAP_PROPERTIES {
                        pixelFormat: pixel(),
                        dpiX: 96.,
                        dpiY: 96.,
                    },
                )?,
                None,
            ));
        }
        let (bitmap, last) = stored.as_mut().unwrap();
        if *last != Some(pic.updated) {
            bitmap.CopyFromMemory(None, pic.pixels.as_ptr().cast(), size.width * 4)?;
            *last = Some(pic.updated);
        }
        let bitmap = &*bitmap;
        let k = (536. / pic.w as f32).min(302. / pic.h as f32);
        let (w, h) = (pic.w as f32 * k, pic.h as f32 * k);
        self.dc.DrawBitmap(
            bitmap,
            Some(&area([312. - w / 2., 305. - h / 2., w, h])),
            1.,
            D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
            None,
        );
        Ok(())
    }
}
pub(super) unsafe fn button(
    hdc: HDC,
    r: RECT,
    id: i32,
    label: &str,
    state: u32,
    active: bool,
    hot: bool,
) {
    let _ = render(hdc, r, true, |b| {
        let w = (r.right - r.left) as f32;
        let h = (r.bottom - r.top) as f32;
        let picker = matches!(id, CAM | MIC | ENGINE | DEST | QUALITY | GPU | RATE);
        let primary = matches!(id, VIDEO | AUDIO);
        let effect = matches!(id, SOFT | STRONG | GREEN | LIGHT);
        let muted = state & ODS_DISABLED != 0;
        let pressed = state & ODS_SELECTED != 0;
        let base = if matches!(id, CABLE | REFRESH | QUALITY | GPU) {
            BG
        } else {
            CARD
        };
        b.dc.Clear(Some(&rgba(base)));
        let (bg, fg) = if muted && primary {
            (0x393939, 0xaaa8a5)
        } else if primary && active {
            (0x543532, 0xffb7a9)
        } else if primary {
            (
                if pressed {
                    0xcc9867
                } else if hot {
                    0xf3c191
                } else {
                    GOLD
                },
                0x291d13,
            )
        } else if effect && active {
            (0x493a2e, GOLD)
        } else if id == SHARE && active {
            (0x25473f, MINT)
        } else if muted {
            (0x303030, SUB)
        } else if pressed {
            (0x333333, INK)
        } else if hot {
            (0x484848, INK)
        } else {
            (if base == BG { 0x2e2e2e } else { 0x393939 }, INK)
        };
        let box4 = [1., 1., w - 2., h - 2.];
        b.box4(box4, 10., bg);
        if !primary {
            b.ring(
                [1.5, 1.5, w - 3., h - 3.],
                10.,
                if active && effect { 0x996c45 } else { 0x464646 },
            );
        }
        if picker {
            let icon = matches!(id, ENGINE | DEST);
            if icon {
                b.icon(
                    if id == DEST && !label.contains("privado") {
                        ENGINE
                    } else {
                        id
                    },
                    21.,
                    h / 2.,
                    SUB,
                );
            }
            let start = if icon { 40. } else { 14. };
            b.text(label, [start, 0., w - start - 31., h], 14, fg, false);
            if !muted {
                let y = h / 2.;
                b.line(w - 23., y - 2., w - 18., y + 3., SUB);
                b.line(w - 18., y + 3., w - 13., y - 2., SUB);
            }
        } else if effect || matches!(id, CABLE | REFRESH) {
            b.icon(id, 21., h / 2., if id == GREEN { MINT } else { fg });
            b.text(label, [37., 0., w - 42., h], -13, fg, false);
        } else {
            if primary {
                if active {
                    b.box4([19., h / 2. - 5., 10., 10.], 2., fg);
                } else {
                    b.icon(id, 24., h / 2., fg);
                }
            }
            b.text(
                label,
                [
                    if primary { 16. } else { 0. },
                    0.,
                    if primary { w - 19. } else { w },
                    h,
                ],
                -14,
                fg,
                true,
            );
        }
        if state & ODS_FOCUS != 0 {
            b.ring(
                [3., 3., w - 6., h - 6.],
                8.,
                if primary { 0x654224 } else { GOLD },
            );
        }
    });
}
pub(super) unsafe fn page(p: &Panel, dc: HDC) -> Win<()> {
    render(dc, rect(0, 0, WIDTH, HEIGHT), false, |b| {
        b.dc.Clear(Some(&rgba(BG)));
        let txt = |s: &str, x: f32, y: f32, w: f32, size: i32, c: u32| {
            b.text(s, [x, y, w, 26.], size, c, false)
        };
        txt("Pulse", 82., 27., 74., -26, INK);
        txt("por Booki", 159., 31., 103., 14, SUB);
        let public = p.share.is_some() && p.frame.consent.load(Ordering::Acquire);
        let sharing = public || (p.mic.is_some() && index(p.hwnd, DEST) == CALLS);
        let status = if p.fixture {
            "Prueba de interfaz"
        } else if public && p.mic.is_some() && index(p.hwnd, DEST) == CALLS {
            "Vídeo y voz"
        } else if public {
            "Vídeo activo"
        } else if sharing {
            if p.audio_ready.load(Ordering::Acquire) {
                "Voz en directo"
            } else {
                "Conectando…"
            }
        } else if p.share.is_some() {
            "Salida en negro"
        } else if p.mic.is_some() && index(p.hwnd, DEST) > 0 {
            "Escucha local"
        } else {
            "Sesión privada"
        };
        b.box4(
            [648., 24., 160., 34.],
            17.,
            if sharing { 0x4d3626 } else { 0x233a33 },
        );
        let tone = if sharing { GOLD } else { MINT };
        b.box4([663., 37., 8., 8.], 4., tone);
        txt(status, 681., 27., 122., -13, tone);
        for (x, w, id, label, back, tint) in [
            (24., 576., CAM, "Cámara", 0x513c2a, GOLD),
            (616., 360., MIC, "Micrófono", 0x25473f, MINT),
        ] {
            let r = [x + 0.5, 86.5, w - 1., 531.];
            b.box4(r, 18., CARD);
            b.ring(r, 18., 0x3b3b3b);
            b.box4([x + 20., 105., 32., 32.], 10., back);
            b.icon(id, x + 36., 121., tint);
            txt(label, x + 64., 107., 145., -18, INK);
        }
        let pic = p
            .frame
            .latest
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .clone();
        let fresh = !pic.pixels.is_empty()
            && (p.fixture || pic.updated.elapsed() < Duration::from_millis(pulse_wire::MAX_AGE));
        b.box4([44., 154., 536., 302.], 13., 0x161616);
        if fresh && b.video(&pic).is_ok() {
            let status = if p.fixture {
                "WinML · Prueba".into()
            } else {
                let path = if pic.gpu { "GPU" } else { "CPU" };
                if pic.fps == 0 {
                    format!("{path} · Midiendo")
                } else {
                    format!("{path}  ·  {} fps", pic.fps)
                }
            };
            b.box4([57., 167., 128., 28.], 14., 0x1c1c1c);
            b.box4([69., 178., 6., 6.], 3., MINT);
            txt(&status, 82., 167., 102., -12, INK);
            let (tag, ink) = match p.share_state {
                3 => ("Iniciando…", GOLD),
                4 => ("Lista para llamadas", GOLD),
                5 => ("En directo", MINT),
                10 | 11 | 13 => ("Salida en negro", GOLD),
                2 => ("Deteniendo…", GOLD),
                _ => ("Vista privada", INK),
            };
            b.box4([414., 167., 153., 28.], 14., 0x1c1c1c);
            b.text(tag, [416., 167., 149., 28.], -12, ink, true);
        } else {
            *b.bitmap.borrow_mut() = None;
            for (side, c) in [(86., 0x1c1c1c), (62., 0x252525), (44., 0x392f28)] {
                b.box4(
                    [312. - side / 2., 273. - side / 2., side, side],
                    side / 2.,
                    c,
                );
            }
            b.icon(CAM, 312., 273., GOLD);
            b.text(&p.cam_note, [48., 324., 528., 26.], -16, INK, true);
            b.text(
                if p.devices.cameras.is_empty() {
                    "Permite el acceso a la cámara en Windows."
                } else {
                    "La primera vez se descarga el modelo elegido."
                },
                [48., 351., 528., 21.],
                13,
                SUB,
                true,
            );
        }
        let fast = index(p.hwnd, RATE) == 1;
        let hint = if fresh && !p.fixture {
            let source = if pic.nominal > 0 {
                format!("Webcam · {} fps", pic.nominal)
            } else {
                "Webcam".into()
            };
            let rate = p.receiver_rate.load(Ordering::Acquire);
            if rate > 0 {
                format!("{source}    /    Salida · {rate} fps")
            } else if fast && pic.nominal > 0 && pic.nominal < 59 {
                format!("{source}    /    60 fps no disponibles")
            } else if fast && pic.fps > 0 && pic.fps < 45 && index(p.hwnd, QUALITY) == 1 {
                "Para más fluidez, prueba Ligero con GPU.".into()
            } else {
                source
            }
        } else if fast {
            "60 fps pide control de cámara y consume más.".into()
        } else {
            "30 fps · Menor consumo".into()
        };
        drop(pic);
        txt("Fondo y luz", 44., 463., 114., -13, SUB);
        b.text(&hint, [165., 463., 415., 26.], 12, SUB, true);
        let is_on = p.mic.is_some();
        let opening = is_on && !p.fixture && !p.audio_ready.load(Ordering::Acquire);
        let note = if opening {
            "Iniciando…"
        } else if p.fixture && is_on {
            "Ejemplo"
        } else if is_on {
            "Activo"
        } else {
            "Apagado"
        };
        txt(note, 846., 108., 111., -13, if is_on { MINT } else { SUB });
        b.box4([636., 207., 320., 117.], 13., 0x222222);
        for (i, label) in ["Entrada", "Voz filtrada"].into_iter().enumerate() {
            let y = 216. + i as f32 * 50.;
            let peak = p.levels[i];
            let db = 20. * (peak as f32 / 32768.).max(0.001).log10();
            txt(label, 650., y, 178., -13, INK);
            txt(
                &if peak == 0 {
                    "— dBFS".into()
                } else {
                    format!("{db:.1} dBFS")
                },
                859.,
                y,
                86.,
                12,
                SUB,
            );
            for j in 0..42 {
                let c = if (j as f32) >= 42. * (db + 60.) / 60. {
                    0x414141
                } else if j > 39 {
                    0xff897f
                } else if i == 0 {
                    GOLD
                } else {
                    MINT
                };
                b.box4([650. + j as f32 * 7., y + 29., 5., 9.], 2., c);
            }
        }
        txt("Reducción de ruido", 636., 336., 306., -14, INK);
        txt("Destino de la voz", 636., 415., 312., -14, INK);
        let destination = index(p.hwnd, DEST);
        let selected = format!("Micrófono en tu app → {}", p.receiver);
        let setup = destination == CALLS && !p.devices.cable;
        let hint = if opening {
            "Abriendo el dispositivo y el filtro…"
        } else if setup {
            use booki_pulse::cable::Route;
            match p.devices.route {
                Some(Route::Absent) => "Para llamadas necesitas VB-CABLE estándar.",
                Some(Route::Default) => "Usa tu audio físico por defecto en Windows.",
                _ => "No se detectó una conexión de audio segura.",
            }
        } else if is_on || p.mic_note != "Micrófono apagado" {
            &p.mic_note
        } else if destination == 0 {
            "Solo verás los niveles. No se guarda audio."
        } else if destination > CALLS {
            "Usa auriculares para evitar el eco."
        } else {
            &selected
        };
        txt(hint, 636., 492., 320., 13, if is_on { MINT } else { SUB });
        if is_on {
            txt(
                if opening {
                    "Espera a que se active el micrófono."
                } else if destination == 0 && !p.fixture {
                    p.check_level.guidance(Instant::now())
                } else if destination == CALLS {
                    &selected
                } else {
                    "Detén el micrófono para cambiar la salida."
                },
                636.,
                514.,
                320.,
                12,
                SUB,
            );
        } else {
            txt(
                if setup {
                    "Las pruebas privadas funcionan sin cable."
                } else if destination == CALLS {
                    "Mantén tus auriculares como salida habitual."
                } else if destination == 0 {
                    "Para usar tu voz en otra app, elige Enviar a llamadas."
                } else {
                    "Solo tú oirás la prueba. Volumen reducido."
                },
                636.,
                514.,
                320.,
                12,
                SUB,
            );
        }
        b.icon(DEST, 36., 647., SUB);
        txt(
            if p.fixture {
                if is_on {
                    "Prueba de Windows con un retrato público y niveles de ejemplo."
                } else {
                    "Prueba de Windows con dispositivos de ejemplo y sensores apagados."
                }
            } else {
                match p.share_state {
                    1 => "Acepta el permiso de Windows para completar el cambio.",
                    13 => {
                        "Windows detecta Pulse. Si WhatsApp solo muestra la webcam, abre Dispositivos."
                    }
                    10 => {
                        "Salida en negro. Si falta Pulse en la llamada, abre Dispositivos para ver las opciones."
                    }
                    11 => {
                        "Tu imagen sigue privada. Comprueba que elegiste Pulse en la llamada y pulsa Compartir."
                    }
                    12 if p.notice.is_empty() => {
                        "¿WhatsApp solo muestra la webcam? Abre Dispositivos para ver los efectos de Windows."
                    }
                    _ if fast && p.legacy_camera => {
                        "Salida antigua de 30 fps. Para usar 60, quita la cámara en Dispositivos y actívala de nuevo."
                    }
                    4 => {
                        "Elige Pulse en la llamada. Si solo ves tu webcam, consulta Dispositivos antes de usarla."
                    }
                    5 => {
                        "Una aplicación está usando la cámara Pulse. El micrófono se comparte por separado."
                    }
                    _ if !p.notice.is_empty() => &p.notice,
                    7 => {
                        "Vista previa privada. Activa la cámara virtual solo si quieres usar Pulse en llamadas."
                    }
                    8 => {
                        "Revisa el fondo antes de compartir. El micrófono se controla por separado."
                    }
                    _ => "Procesamiento local. La cámara y el micrófono se activan por separado.",
                }
            },
            56.,
            633.,
            672.,
            13,
            SUB,
        );
    })?;
    let icon = GetClassLongPtrW(p.hwnd, GCLP_HICON) as HICON;
    if !icon.is_null() {
        DrawIconEx(dc, 25, 17, icon, 46, 46, 0, null_mut(), DI_NORMAL);
    }
    Ok(())
}
