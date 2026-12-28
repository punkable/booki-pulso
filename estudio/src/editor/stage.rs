//! Direct manipulation. Dragging uses a throttled, single-flight preview.
use super::*;
pub(super) struct Transform {
    clip: Clip,
    start: (i32, i32),
    center: (i32, i32),
    action: u8,
}
impl Editor {
    pub fn screen(&self) -> RECT {
        let (w, h) = self.format.size();
        let available = (self.width - 476 - 2 * self.side(), self.top() - 242);
        let ratio = (available.0 as f64 / w as f64).min(available.1 as f64 / h as f64);
        let (dw, dh) = ((w as f64 * ratio) as i32, (h as f64 * ratio) as i32);
        rect((self.width - dw) / 2, 103 + (available.1 - dh) / 2, dw, dh)
    }
    fn handles(&self) -> Option<(RECT, i32)> {
        let clip = self.clips.get(self.selected)?;
        if !clip.video
            || self.player.playing
            || !(clip.at..clip.finish()).contains(&self.player.pos)
        {
            return None;
        }
        let k = clip.key(self.notes.time(self.notes.frame(self.player.pos)));
        let s = self.screen();
        let (w, h) = (s.right - s.left, s.bottom - s.top);
        let (mut dw, mut dh) = (w * k.zoom / 100, h * k.zoom / 100);
        let (dx, dy) = (w * k.x / 100, h * k.y / 100);
        let (left, top) = if clip.inset {
            dw /= 3;
            dh /= 3;
            let pad = 32 * w / self.format.size().0 as i32;
            (s.right - dw - pad, s.bottom - dh - pad)
        } else {
            (s.left + (w - dw) / 2, s.top + (h - dh) / 2)
        };
        Some((rect(left + dx, top + dy, dw, dh), clip.angle))
    }
    fn rotate_point(r: RECT, angle: i32, x: i32, y: i32) -> (i32, i32) {
        let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let (sn, cs) = (angle as f64).to_radians().sin_cos();
        let (x, y) = ((x - cx) as f64, (y - cy) as f64);
        (
            cx + (x * cs - y * sn).round() as i32,
            cy + (x * sn + y * cs).round() as i32,
        )
    }
    pub fn outline(&self, c: Canvas) {
        if !self.animation && self.transform.is_none() {
            return;
        }
        let Some((r, a)) = self.handles() else { return };
        let pts = [
            (r.left, r.top),
            (r.right, r.top),
            (r.right, r.bottom),
            (r.left, r.bottom),
        ]
        .map(|(x, y)| Self::rotate_point(r, a, x, y));
        let middle = (r.left + r.right) / 2;
        let knob = Self::rotate_point(r, a, middle, r.top + 19);
        let anchor = Self::rotate_point(r, a, middle, r.top);
        unsafe {
            SaveDC(c.0);
            IntersectClipRect(
                c.0,
                232 + self.side(),
                98,
                self.width - 232 - self.side(),
                self.top() - 134,
            );
            SelectObject(c.0, GetStockObject(DC_PEN));
            SetDCPenColor(c.0, GOLD);
            MoveToEx(c.0, anchor.0, anchor.1, null_mut());
            LineTo(c.0, knob.0, knob.1);
            MoveToEx(c.0, pts[3].0, pts[3].1, null_mut());
            for (x, y) in pts {
                LineTo(c.0, x, y);
            }
            for (x, y) in pts {
                c.block(rect(x - 4, y - 4, 9, 9), GOLD, 2);
                c.block(rect(x - 2, y - 2, 5, 5), BG, 1);
            }
            c.block(rect(knob.0 - 9, knob.1 - 9, 19, 19), GOLD, 10);
            c.icon(rect(knob.0 - 9, knob.1 - 9, 19, 19), "\u{e72c}", BG, 11);
            RestoreDC(c.0, -1);
        }
    }
    pub fn grab(&mut self, hwnd: HWND, x: i32, y: i32) -> bool {
        let Some((r, a)) = self.handles() else {
            return false;
        };
        if !(232 + self.side()..self.width - 232 - self.side()).contains(&x)
            || !(98..self.top() - 134).contains(&y)
        {
            return false;
        }
        let (xx, yy) = Self::rotate_point(r, -a, x, y);
        let center = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
        let action = if self.animation && (xx - center.0).abs() < 11 && (yy - r.top - 19).abs() < 11
        {
            2
        } else if self.animation
            && (xx - r.left).abs().min((xx - r.right).abs()) < 10
            && (yy - r.top).abs().min((yy - r.bottom).abs()) < 10
        {
            1
        } else if inside(r, xx, yy) {
            0
        } else {
            return false;
        };
        self.animation = true;
        self.player.pause(hwnd);
        self.transform = Some(Transform {
            clip: self.clips[self.selected].clone(),
            start: (x, y),
            center,
            action,
        });
        unsafe {
            SetCapture(hwnd);
        }
        true
    }
    pub fn transform_move(&mut self, x: i32, y: i32) {
        let Some(t) = &self.transform else { return };
        let s = self.screen();
        let (dx, dy) = (x - t.start.0, y - t.start.1);
        let mut next = t.clip.clone();
        let mut k = next.key(self.notes.time(self.notes.frame(self.player.pos)));
        let vector = |(x, y): (i32, i32)| ((x - t.center.0) as f64, (y - t.center.1) as f64);
        let (u, v) = vector(t.start);
        let (a, b) = vector((x, y));
        match t.action {
            2 => {
                let deg = next.angle + (b.atan2(a) - v.atan2(u)).to_degrees().round() as i32;
                next.angle = (deg + 180).rem_euclid(360) - 180;
            }
            1 => {
                k.zoom = (k.zoom as f64 * a.hypot(b) / u.hypot(v).max(1.))
                    .round()
                    .clamp(10., 200.) as i32
            }
            _ => {
                k.x = (k.x + 100 * dx / (s.right - s.left)).clamp(-100, 100);
                k.y = (k.y + 100 * dy / (s.bottom - s.top)).clamp(-100, 100);
            }
        }
        if t.action == 2 || next.put_key(k) {
            self.player.drag_dirty |= self.clips[self.selected] != next;
            self.clips[self.selected] = next;
        } else {
            self.status = "Máximo de 16 claves por fragmento.";
        }
    }
    pub fn release_transform(&mut self, hwnd: HWND, apply: bool) {
        let Some(t) = self.transform.take() else {
            return;
        };
        let next = std::mem::replace(&mut self.clips[self.selected], t.clip);
        self.drag_preview(hwnd);
        if apply && next != self.clips[self.selected] {
            self.checkpoint();
            self.clips[self.selected] = next;
            self.changed(hwnd);
        } else {
            self.seek(hwnd, self.player.pos, false);
        }
        unsafe {
            ReleaseCapture();
        }
    }
}
