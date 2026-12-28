//! Shared Win32 drawing primitives. Fonts are allocated once per UI thread.
mod look;
mod polish;
mod vectors;
use look::Look;
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::RECT, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
pub const BG: u32 = 0x100e0d;
pub const PANEL: u32 = 0x201d1b;
pub const CARD: u32 = 0x2e2927;
pub const LINE: u32 = 0x453f3c;
pub const INK: u32 = 0xfbf8f6;
pub const DIM: u32 = 0xbcb4ad;
pub const GOLD: u32 = 0x89c4fa;
pub const MINT: u32 = 0xd9df80;
pub const LILAC: u32 = 0xfac6bc;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub fn inside(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}
struct Fonts(Vec<(i32, HFONT)>);
impl Drop for Fonts {
    fn drop(&mut self) {
        for (_, f) in &self.0 {
            unsafe {
                DeleteObject(*f);
            }
        }
    }
}
thread_local! {static FONTS:RefCell<Fonts>=const{RefCell::new(Fonts(Vec::new()))};}
fn font(size: i32) -> HFONT {
    static REGISTER: std::sync::Once = std::sync::Once::new();
    REGISTER.call_once(|| {
        for face in [
            include_bytes!("fonts/text-400.ttf").as_slice(),
            include_bytes!("fonts/text-600.ttf"),
            include_bytes!("fonts/display-600.ttf"),
        ] {
            let mut count = 0;
            unsafe {
                AddFontMemResourceEx(
                    face.as_ptr().cast(),
                    face.len() as u32,
                    null(),
                    &raw mut count,
                );
            }
        }
    });
    FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        if let Some((_, f)) = fonts.0.iter().find(|(s, _)| *s == size) {
            return *f;
        }
        let (name, height) = if size > 100 {
            ("Segoe MDL2 Assets", size - 100)
        } else if size < 0 {
            (
                if size <= -18 {
                    "Booki Display SemiBold"
                } else {
                    "Booki Text SemiBold"
                },
                -size,
            )
        } else {
            ("Booki Text", size)
        };
        let f = unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                400,
                0,
                0,
                0,
                1,
                0,
                0,
                5,
                0,
                wide(name).as_ptr(),
            )
        };
        fonts.0.push((size, f));
        f
    })
}
#[derive(Clone, Copy)]
pub struct Canvas(pub HDC);
impl Canvas {
    /// A fine reflected edge and a soft falloff, matching the dock's polished finish.
    pub fn surface(self, r: RECT, base: u32, edge: u32, radius: i32) {
        let base = Look::current().color(base);
        let radius = Look::current().radius(radius);
        if radius < 2 {
            self.block(r, base, 0);
            return;
        }
        self.block(r, edge, radius);
        let w = r.right - r.left;
        let h = r.bottom - r.top;
        let inner = rect(r.left + 1, r.top + 1, w - 2, h - 2);
        if !polish::fill(self.0, inner, base, radius - 1, true) {
            self.block(inner, base, radius - 1);
        }
    }
    pub fn switch(self, x: i32, y: i32, on: bool) {
        self.block(rect(x, y, 32, 18), if on { MINT } else { LINE }, 9);
        self.block(
            rect(x + if on { 17 } else { 3 }, y + 3, 12, 12),
            if on { BG } else { INK },
            6,
        );
    }
    pub fn block(self, r: RECT, c: u32, radius: i32) {
        let c = Look::current().color(c);
        unsafe {
            SetDCBrushColor(self.0, c);
            let brush = GetStockObject(DC_BRUSH);
            if radius == 0 {
                FillRect(self.0, &r, brush);
                return;
            }
            if polish::fill(self.0, r, c, radius, false) {
                return;
            }
            let pen = SelectObject(self.0, GetStockObject(NULL_PEN));
            let old = SelectObject(self.0, brush);
            RoundRect(
                self.0,
                r.left,
                r.top,
                r.right + 1,
                r.bottom + 1,
                radius * 2,
                radius * 2,
            );
            SelectObject(self.0, old);
            SelectObject(self.0, pen);
        }
    }
    fn label(self, r: RECT, s: &str, c: u32, size: i32, align: u32) {
        unsafe {
            let prev = SelectObject(self.0, font(size));
            SetTextColor(self.0, Look::current().color(c));
            let mut bounds = r;
            DrawTextW(
                self.0,
                wide(s).as_ptr(),
                -1,
                &mut bounds,
                DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS | align,
            );
            SelectObject(self.0, prev);
        }
    }
    pub fn text(self, r: RECT, s: &str, c: u32, size: i32) {
        self.label(r, s, c, size, DT_LEFT)
    }
    pub fn center(self, r: RECT, s: &str, c: u32, size: i32) {
        self.label(r, s, c, size, DT_CENTER)
    }
    pub fn icon(self, r: RECT, s: &str, c: u32, size: i32) {
        if !vectors::icon(self.0, r, s, Look::current().color(c), size) {
            self.center(r, s, c, 100 + size)
        }
    }
    pub fn logo(self, x: i32, y: i32) {
        unsafe {
            DrawIconEx(
                self.0,
                x,
                y,
                LoadIconW(GetModuleHandleW(null()), 1usize as _),
                32,
                32,
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
    }
    #[allow(dead_code)]
    pub fn image(self, r: RECT, bytes: &[u8], w: i32, h: i32) {
        if bytes.len() != (w * h * 4) as usize {
            return;
        }
        let info = BITMAPINFO {
            bmiHeader: BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..Default::default()
            },
            ..Default::default()
        };
        unsafe {
            if w > 100 {
                SetStretchBltMode(self.0, HALFTONE);
                SetBrushOrgEx(self.0, 0, 0, null_mut());
            } else {
                SetStretchBltMode(self.0, COLORONCOLOR);
            }
            StretchDIBits(
                self.0,
                r.left,
                r.top,
                r.right - r.left,
                r.bottom - r.top,
                0,
                0,
                w,
                h,
                bytes.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}

/// Reuse the back buffer across playback frames. Each worker owns one UI thread.
struct Buffer {
    dc: HDC,
    old: HGDIOBJ,
    bitmap: HBITMAP,
    size: (i32, i32),
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
pub fn buffered(window: HDC, w: i32, h: i32, draw: impl FnOnce(HDC)) {
    thread_local! {static CACHE:RefCell<Option<Buffer>>= const {RefCell::new(None)};}
    if w <= 0 || h <= 0 {
        return;
    }
    CACHE.with(|cache| {
        let mut slot = cache.borrow_mut();
        unsafe {
            if slot.as_ref().is_none_or(|b| b.size != (w, h)) {
                let dc = CreateCompatibleDC(window);
                let bitmap = CreateCompatibleBitmap(window, w, h);
                if dc.is_null() || bitmap.is_null() {
                    if !dc.is_null() {
                        DeleteDC(dc);
                    }
                    if !bitmap.is_null() {
                        DeleteObject(bitmap);
                    }
                    SetBkMode(window, TRANSPARENT as i32);
                    draw(window);
                    return;
                }
                let old = SelectObject(dc, bitmap);
                SetBkMode(dc, TRANSPARENT as i32);
                *slot = Some(Buffer {
                    dc,
                    old,
                    bitmap,
                    size: (w, h),
                });
            }
            let dc = slot.as_ref().unwrap().dc;
            draw(dc);
            BitBlt(window, 0, 0, w, h, dc, 0, 0, SRCCOPY);
        }
    })
}

/// A short, interruptible hover transition. Never keep an idle paint timer.
#[derive(Default)]
pub struct Fade(Option<std::time::Instant>);
impl Fade {
    pub fn start(&mut self, hwnd: windows_sys::Win32::Foundation::HWND) {
        let mut enabled = 0i32;
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0);
            if Look::current().animate && enabled != 0 && SetTimer(hwnd, 6, 16, None) != 0 {
                self.0 = Some(std::time::Instant::now());
            }
        }
    }
    pub fn tick(&mut self, hwnd: windows_sys::Win32::Foundation::HWND) {
        if self.0.is_none_or(|t| t.elapsed().as_millis() >= 120) {
            self.0 = None;
            unsafe {
                KillTimer(hwnd, 6);
            }
        }
    }
    pub fn tint(&self, base: u32, target: u32) -> u32 {
        let Some(start) = self.0 else {
            return target;
        };
        let t = 1. - (1. - (start.elapsed().as_secs_f32() / 0.12).min(1.)).powi(3);
        let mut c = 0;
        for shift in [0, 8, 16] {
            let a = ((base >> shift) & 255) as f32;
            let b = ((target >> shift) & 255) as f32;
            c |= ((a + (b - a) * t).round() as u32) << shift;
        }
        c
    }
}
