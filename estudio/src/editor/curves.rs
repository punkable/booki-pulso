//! Two vertical Bézier handles. Equal horizontal spacing keeps x(t)=t.
use super::*;
use booki_estudio::timeline::Curve;

impl Editor {
    fn graph(&self) -> RECT {
        let (_, x, d) = self.columns();
        rect(x + 13, 167, 154 + d, 100)
    }
    pub fn draw_curve(&self, c: Canvas, clip: &Clip) {
        let (_, x, d) = self.columns();
        let r = self.graph();
        let w = r.right - r.left;
        c.surface(rect(x, 119, 180 + d, 166), BG, LINE, 11);
        c.text(
            rect(x + 12, 124, 150 + d, 27),
            "Curva de movimiento",
            INK,
            -13,
        );
        for j in 0..=4 {
            c.block(rect(r.left, r.top + 25 * j, w, 1), CARD, 0);
            c.block(rect(r.left + w * j / 4, r.top, 1, 101), CARD, 0);
        }
        let (a, b) = clip.curve.handles();
        let mut prior = r.bottom;
        for i in 0..=w {
            let y = r.bottom - (clip.curve.sample(i as f64 / w as f64) * 100.).round() as i32;
            c.block(
                rect(r.left + i, prior.min(y), 2, 2 + (prior - y).abs()),
                MINT,
                0,
            );
            prior = y;
        }
        for (i, v) in [(1, a), (2, b)] {
            let dx = r.left + i * w / 3;
            let dy = r.bottom - v as i32;
            unsafe {
                let old = SelectObject(c.0, GetStockObject(DC_PEN));
                SetDCPenColor(c.0, GOLD);
                MoveToEx(
                    c.0,
                    if i == 1 { r.left } else { r.right },
                    if i == 1 { r.bottom } else { r.top },
                    null_mut(),
                );
                LineTo(c.0, dx, dy);
                SelectObject(c.0, old);
            }
            c.block(rect(dx - 6, dy - 6, 13, 13), GOLD, 7);
            c.block(rect(dx - 3, dy - 3, 7, 7), BG, 4);
        }
    }
    pub fn grab_curve(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        if !self.graph_open || !self.animation {
            return false;
        }
        let Some(c) = self.clips.get(self.selected).filter(|c| c.video) else {
            return false;
        };
        let r = self.graph();
        if !inside(r, x, y) {
            return false;
        }
        self.curve_drag = Some((c.curve, x < (r.left + r.right) / 2));
        self.player.pause(hwnd);
        unsafe {
            SetCapture(hwnd);
        }
        self.move_curve(y);
        true
    }
    pub fn move_curve(&mut self, y: i32) {
        let Some((old, first)) = self.curve_drag else {
            return;
        };
        let v = (self.graph().bottom - y).clamp(0, 100) as u8;
        let (a, b) = old.handles();
        self.clips[self.selected].curve = if first {
            Curve::Bezier(v, b)
        } else {
            Curve::Bezier(a, v)
        };
    }
    pub fn end_curve(&mut self, hwnd: HWND, commit: bool) {
        let Some((old, _)) = self.curve_drag.take() else {
            return;
        };
        let new = std::mem::replace(&mut self.clips[self.selected].curve, old);
        if commit && old != new {
            self.checkpoint();
            self.clips[self.selected].curve = new;
            self.changed(hwnd);
        }
        unsafe {
            ReleaseCapture();
        }
    }
}
