//! Shared Win32 drawing primitives. Fonts are allocated once per UI thread.
use std::{
    cell::RefCell,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::RECT, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
pub const BG: u32 = 0x141211;
pub const PANEL: u32 = 0x211e1c;
pub const CARD: u32 = 0x302c29;
pub const LINE: u32 = 0x413b37;
pub const INK: u32 = 0xfbf8f6;
pub const DIM: u32 = 0xbcb4ad;
pub const GOLD: u32 = 0x82bbfa;
pub const MINT: u32 = 0xc5e575;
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
    FONTS.with(|fonts| {
        let mut fonts = fonts.borrow_mut();
        if let Some((_, f)) = fonts.0.iter().find(|(s, _)| *s == size) {
            return *f;
        }
        let (name, height) = if size > 100 {
            ("Segoe MDL2 Assets", size - 100)
        } else if size < 0 {
            ("Segoe UI Semibold", -size)
        } else {
            ("Segoe UI", size)
        };
        let f = unsafe {
            CreateFontW(
                -height,
                0,
                0,
                0,
                if size < 0 { 600 } else { 400 },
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
    pub fn block(self, r: RECT, c: u32, radius: i32) {
        unsafe {
            SetDCBrushColor(self.0, c);
            let brush = GetStockObject(DC_BRUSH);
            if radius == 0 {
                FillRect(self.0, &r, brush);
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
            SetTextColor(self.0, c);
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
        self.center(r, s, c, 100 + size)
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
            SetStretchBltMode(self.0, COLORONCOLOR);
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
