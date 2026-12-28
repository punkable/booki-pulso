//! Rounded surfaces. Keep the GDI path for rectangular spans and unavailable GDI+.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
struct Token(usize);
impl Drop for Token {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe {
                GdiplusShutdown(self.0);
            }
        }
    }
}
thread_local! {
    static TOKEN: Token = {
        let mut token=0;
        let settings=GdiplusStartupInput{GdiplusVersion:1,SuppressExternalCodecs:1,..Default::default()};
        unsafe {GdiplusStartup(&mut token,&settings,null_mut());}
        Token(token)
    };
}
fn argb(c: u32) -> u32 {
    0xff000000 | ((c & 255) << 16) | (c & 0xff00) | (c >> 16)
}
pub fn fill(dc: HDC, r: RECT, c: u32, radius: i32, lit: bool) -> bool {
    let diameter = (radius * 2).min(r.right - r.left).min(r.bottom - r.top) as f32;
    if diameter < 2. || r.right - r.left > 16000 || !TOKEN.with(|v| v.0 != 0) {
        return false;
    }
    let mut g = null_mut();
    let mut path = null_mut();
    let brush: *mut GpBrush;
    let (x, y) = (r.left as f32, r.top as f32);
    let (end, bottom) = (r.right as f32 - diameter, r.bottom as f32 - diameter);
    unsafe {
        if GdipCreateFromHDC(dc, &mut g) != 0 {
            return false;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let mut ok = false;
        if GdipCreatePath(0, &mut path) == 0 {
            for (a, b, angle) in [
                (x, y, 180.),
                (end, y, 270.),
                (end, bottom, 0.),
                (x, bottom, 90.),
            ] {
                GdipAddPathArc(path, a, b, diameter, diameter, angle, 90.);
            }
            GdipClosePathFigure(path);
            if lit {
                let mut gradient = null_mut();
                GdipCreateLineBrush(
                    &PointF { X: x, Y: y },
                    &PointF {
                        X: x,
                        Y: r.bottom as f32,
                    },
                    argb(c + 0x070707),
                    argb(c),
                    WrapModeTileFlipXY,
                    &mut gradient,
                );
                brush = gradient.cast();
            } else {
                let mut solid = null_mut();
                GdipCreateSolidFill(argb(c), &mut solid);
                brush = solid.cast();
            }
            if !brush.is_null() {
                ok = GdipFillPath(g, brush, path) == 0;
                GdipDeleteBrush(brush);
            }
            GdipDeletePath(path);
        }
        GdipDeleteGraphics(g);
        ok
    }
}
