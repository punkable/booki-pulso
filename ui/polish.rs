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
pub fn stroke(dc: HDC, points: &[(f32, f32)], color: u32, width: f32) -> bool {
    if !TOKEN.with(|t| t.0 != 0) {
        return false;
    }
    let mut g = null_mut();
    let mut pen = null_mut();
    unsafe {
        if GdipCreateFromHDC(dc, &mut g) != 0 {
            return false;
        }
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let ok = GdipCreatePen1(argb(color), width, UnitPixel, &mut pen) == 0;
        if ok {
            GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
            for line in points.split(|p| p.0.is_nan()).filter(|p| p.len() >= 2) {
                let mut v = [PointF::default(); 32];
                for (dest, (x, y)) in v.iter_mut().zip(line) {
                    *dest = PointF { X: *x, Y: *y };
                }
                GdipDrawLines(g, pen, v.as_ptr(), line.len().min(32) as i32);
            }
            GdipDeletePen(pen);
        }
        GdipDeleteGraphics(g);
        ok
    }
}
