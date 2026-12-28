use super::*;
use std::sync::{Arc, Mutex};

pub(super) struct Strip {
    pub i: usize,
    pub begin: u64,
    pub stride: u64,
    pub frames: Vec<u8>,
    pub source: Arc<Vec<u8>>,
    pub start: u64,
}
#[derive(Default)]
pub(super) struct Film {
    pub strips: Vec<Strip>,
    pub(super) pending: Option<Receiver<Vec<Strip>>>,
    ticket: Option<Arc<()>>,
}
impl Editor {
    pub fn schedule(&mut self, hwnd: HWND) {
        self.film.ticket = None;
        self.film.pending = None;
        unsafe {
            SetTimer(hwnd, 4, 130, None);
        }
    }
    pub fn frames(&mut self, hwnd: HWND) {
        if let Some(rx) = &self.film.pending {
            match rx.try_recv() {
                Ok(result) => self.film.strips = result,
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => {}
            }
            self.film.pending = None;
            unsafe {
                KillTimer(hwnd, 4);
            }
            return;
        }
        let stride = self.stride();
        let fps = self.notes.fps();
        let frame = move |ms: u64| (ms * fps + 500) / 1000;
        let time = move |i: u64| i * 1000 / fps;
        let origin = frame(self.origin());
        let last = frame(self.origin() + self.span / self.zoom) + 1;
        let rows = ((self.height - self.top()) / ROW + 1).max(0) as usize;
        let work = self
            .clips
            .iter()
            .enumerate()
            .filter(|(_, c)| {
                c.video
                    && (self.scroll..self.scroll + rows).contains(&(c.track.unwrap_or(0) as usize))
            })
            .map(|(i, c)| (i, c.clone()))
            .collect::<Vec<_>>();
        let exe = self.exe.clone();
        let (tx, rx) = mpsc::channel();
        let guard = Arc::new(());
        let ticket = Arc::downgrade(&guard);
        self.film.ticket = Some(guard);
        self.film.pending = Some(rx);
        unsafe {
            SetTimer(hwnd, 4, 80, None);
        }
        std::thread::spawn(move || {
            static SERIAL: Mutex<()> = Mutex::new(());
            let _lock = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
            let mut result = vec![];
            for (i, clip) in work {
                if ticket.strong_count() == 0 {
                    return;
                }
                let at = frame(clip.at);
                let first = origin.saturating_sub(at) / stride * stride;
                let end = last.min(frame(clip.finish()));
                if at + first >= end {
                    continue;
                }
                let count = (end - at - first).div_ceil(stride).min(64) as usize;
                let start = clip.start + time(first);
                let frames = if stride > fps {
                    let mut thumbnails = vec![];
                    for k in 0..count.min(12) {
                        if ticket.strong_count() == 0 {
                            return;
                        }
                        if let Ok(bytes) =
                            clip.strip_at(&exe, start + time(k as u64 * stride), 1, 1, fps)
                        {
                            thumbnails.extend(bytes)
                        } else {
                            break;
                        }
                    }
                    thumbnails
                } else {
                    clip.strip_at(&exe, start, stride, count, fps)
                        .unwrap_or_default()
                };
                result.push(Strip {
                    i,
                    begin: first,
                    stride,
                    frames,
                    source: clip.poster,
                    start: clip.start,
                });
            }
            let _ = tx.send(result);
        });
    }
    pub fn stride(&self) -> u64 {
        let step = (0.06 * self.notes.fps() as f64 / self.scale()).ceil() as u64;
        if step > self.notes.fps() {
            step.max((self.span / self.zoom).div_ceil(12000 / self.notes.fps()))
        } else {
            step.max(1)
        }
    }
    pub fn draw_strip(&self, c: Canvas, i: usize, y: i32, clip: &Clip) -> bool {
        let Some(strip) = self.film.strips.iter().find(|s| {
            s.i == i
                && s.stride == self.stride()
                && s.start == clip.start
                && Arc::ptr_eq(&s.source, &clip.poster)
                && !s.frames.is_empty()
        }) else {
            return false;
        };
        let (a, b) = self.bounds(clip);
        unsafe {
            SaveDC(c.0);
            IntersectClipRect(c.0, a + 5, y + 3, b - 5, y + ROW - 11);
        }
        for (j, pixels) in strip
            .frames
            .as_chunks::<{ 96 * 54 * 4 }>()
            .0
            .iter()
            .enumerate()
        {
            let f = strip.begin + strip.stride * j as u64;
            let x = self.px(clip.at + self.notes.time(f));
            let right = self.px(clip.at + self.notes.time(f + strip.stride));
            if right < LEFT || x > self.width {
                continue;
            }
            let width = (right - x - 1).max(1);
            let h = if clip.audio { 32 } else { 47 };
            let dw = width.min(h * 16 / 9);
            c.image(rect(x + (width - dw) / 2, y + 5, dw, h), pixels, 96, 54);
        }
        unsafe {
            RestoreDC(c.0, -1);
        }
        true
    }
}
