use super::output::Output;
use super::*;
use booki_estudio::timeline::{Preview, View, length, project_preview};
use std::{sync::Arc, time::Instant};

#[derive(Default)]
pub(super) struct Player {
    pub pos: u64,
    pub playing: bool,
    rate: u64,
    clock: Option<Arc<AtomicBool>>,
    reduced: bool,
    slow: u8,
    measure: Option<(Instant, u64, u64)>,
    pub measured: u64,
    levels: Vec<[u16; 2]>,
    upcoming: Vec<[u16; 2]>,
    drag_at: Option<Instant>,
    pub drag_dirty: bool,
    requested: Option<Instant>,
    pub current: Option<Preview>,
    started: Option<Instant>,
    pending: Option<Receiver<io::Result<Preview>>>,
    sound: Option<Output>,
    next: Option<Preview>,
    ticket: Option<Arc<()>>,
}
pub const TICK: u32 = WM_APP + 2;

impl Player {
    // A coalescing clock, active only during playback. A late GPU cannot
    // accumulate a queue of stale frame messages behind input or paint.
    fn run_clock(&mut self, hwnd: HWND, rate: u64) {
        let sent = Arc::new(AtomicBool::new(false));
        let ticket = Arc::downgrade(&sent);
        self.clock = Some(sent);
        let hwnd = hwnd as usize;
        std::thread::spawn(move || {
            use windows_sys::Win32::Media::{timeBeginPeriod, timeEndPeriod};
            let precise = unsafe { timeBeginPeriod(1) } == 0;
            // Recheck the transport halfway through a 60 Hz interval. An early
            // wakeup no longer costs a full frame. Unchanged samples skip painting.
            let step = std::time::Duration::from_secs_f64(
                1. / if rate == 60 { 120. } else { rate as f64 },
            );
            let mut next = Instant::now();
            loop {
                next += step;
                std::thread::sleep(next.saturating_duration_since(Instant::now()));
                let Some(flag) = ticket.upgrade() else { break };
                if !flag.swap(true, Ordering::Relaxed)
                    && unsafe { PostMessageW(hwnd as HWND, TICK, 0, 0) } == 0
                {
                    flag.store(false, Ordering::Relaxed);
                }
                if Instant::now().saturating_duration_since(next) > step {
                    next = Instant::now();
                }
            }
            if precise {
                unsafe {
                    timeEndPeriod(1);
                }
            }
        });
    }
    pub fn received(&self) {
        if let Some(clock) = &self.clock {
            clock.store(false, Ordering::Relaxed);
        }
    }
    pub fn peaks(&self) -> [u16; 2] {
        if self.playing
            && let Some(v) = &self.current
        {
            let i = (self.pos.saturating_sub(v.at) / 20) as usize;
            if let Some(peak) = self.levels.get(i) {
                return *peak;
            }
        }
        [0; 2]
    }
    pub fn frame_index(&self) -> Option<(u64, u64)> {
        self.current.as_ref().map(|v| (v.at, v.sample(self.pos)))
    }
    pub fn presented(&mut self) {
        if !self.playing || self.started.is_none() {
            return;
        }
        let Some((at, frame)) = self.frame_index() else {
            return;
        };
        let id = at * 1000 + frame;
        let (since, total, prev) = self.measure.get_or_insert((Instant::now(), 0, u64::MAX));
        if id != *prev {
            *total += 1;
            *prev = id;
        }
        if since.elapsed().as_secs() >= 1 {
            self.measured = (*total as f64 / since.elapsed().as_secs_f64()).round() as u64;
            *since = Instant::now();
            *total = 0;
        }
    }
    #[cfg(test)]
    pub fn ready(&self) -> bool {
        self.pending.is_none() && self.current.is_some()
    }
    fn silence(&mut self) {
        self.sound = None;
        self.next = None;
    }
    pub fn pause(&mut self, hwnd: HWND) {
        self.silence();
        self.started = None;
        self.playing = false;
        self.clock = None;
        self.measure = None;
        self.measured = 0;
        self.pending = None;
        self.ticket = None;
        unsafe {
            KillTimer(hwnd, 2);
        }
    }
}
impl Editor {
    pub fn seek(&mut self, hwnd: HWND, pos: u64, play: bool) {
        self.player.pause(hwnd);
        self.player.drag_dirty = false;
        self.player.drag_at = None;
        unsafe {
            KillTimer(hwnd, 7);
        }
        self.schedule(hwnd);
        let len = length(&self.clips);
        if len == 0 {
            self.player.pos = 0;
            self.player.current = None;
            return;
        }
        self.player.pos = if pos >= len && play {
            0
        } else {
            pos.min(len - 1)
        };
        self.player.playing = play;
        self.player.slow = 0;
        self.player.rate = if self.layout.preview == 0 {
            self.notes.fps()
        } else {
            self.layout.preview
        };
        // The halo requires a full RGB split, blur and screen blend on CPU.
        // Reserve the 60 Hz frame budget for motion. Paused frames and output
        // keep full quality even when the transport is smaller.
        self.player.reduced = play && self.player.rate == 60 && self.notes.grade.glow > 0;
        self.request(self.player.pos);
        self.status = "Preparando vista previa…";
        if play {
            self.player.run_clock(hwnd, self.player.rate);
        } else {
            unsafe {
                SetTimer(hwnd, 2, 16, None);
            }
        }
    }
    pub fn start_scrub(&mut self, hwnd: HWND, x: i32) {
        if self.clips.is_empty() {
            return;
        }
        self.scrub = Some(self.origin());
        self.player.pause(hwnd);
        self.player.drag_at = None;
        unsafe {
            SetCapture(hwnd);
        }
        self.scrub_to(hwnd, x);
    }
    pub fn scrub_to(&mut self, hwnd: HWND, x: i32) {
        let at = self.origin() + (((x - LEFT).max(0) as f64 / self.scale()).round() as u64);
        let mut f = self.notes.frame(at);
        // The entire thumbnail between two ruler ticks represents the frame
        // starting at the left tick. Match pixel boundaries even at 59/60.
        if self.stride() == 1 {
            if x < self.px(self.notes.time(f)) {
                f = f.saturating_sub(1);
            } else if x >= self.px(self.notes.time(f + 1)) {
                f += 1;
            }
        }
        let last = (length(&self.clips) * self.notes.fps())
            .div_ceil(1000)
            .saturating_sub(1);
        let at = self.notes.time(f.min(last));
        let ready = self.player.current.as_ref().is_some_and(|p| {
            self.player.drag_at.is_some()
                && p.w.max(p.h) == 640
                && p.rate == self.notes.fps()
                && (p.at..p.end).contains(&at)
        });
        self.player.pos = at;
        self.player.drag_dirty = !ready;
        self.drag_preview(hwnd);
    }
    // At most one in-flight preview and one latest transform. Slow devices
    // naturally limit the refresh rate without building a queue of decodes.
    pub fn drag_preview(&mut self, hwnd: HWND) {
        if self.transform.is_none() && self.scrub.is_none() && self.drag.is_none() {
            self.player.drag_dirty = false;
            self.player.drag_at = None;
            unsafe {
                KillTimer(hwnd, 7);
            }
            return;
        }
        if !self.player.drag_dirty {
            return;
        }
        if self.player.drag_at.is_none() {
            unsafe {
                SetTimer(hwnd, 7, 75, None);
            }
        }
        if self.player.pending.is_none()
            && self
                .player
                .drag_at
                .is_none_or(|t| t.elapsed().as_millis() >= 100)
        {
            self.player.drag_dirty = false;
            self.player.drag_at = Some(Instant::now());
            self.request(self.player.pos);
            unsafe {
                SetTimer(hwnd, 2, 32, None);
            }
        }
    }
    fn request(&mut self, at: u64) {
        let (tx, rx) = mpsc::sync_channel(1);
        self.player.pending = Some(rx);
        let owner = Arc::new(());
        let ticket = Arc::downgrade(&owner);
        self.player.ticket = Some(owner);
        let jog = self.scrub.is_some().then(|| self.notes.fps());
        let playing = self.player.playing;
        self.player.requested = Some(Instant::now());
        let rate = self.player.rate;
        let mut grade = self.notes.grade.clone();
        grade.color = Default::default();
        let wide =
            !self.player.reduced && !self.software && (self.focus_view || self.width >= 1440);
        let focus = self.focus_view
            || (self.width >= 1440
                && self.transform.is_none()
                && self.scrub.is_none()
                && self.drag.is_none());
        let (exe, format, mut clips) = (self.exe.clone(), self.format, self.clips.clone());
        let proxies = self.proxies.copies();
        if playing && let Some(track) = self.solo {
            for clip in &mut clips {
                if clip.track != Some(track) {
                    clip.muted = true;
                }
            }
        }
        std::thread::spawn(move || {
            static DECODE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _guard = DECODE.lock().unwrap_or_else(|e| e.into_inner());
            if ticket.strong_count() == 0 {
                return;
            }
            if playing || jog.is_some() {
                for c in clips.iter_mut().filter(|c| c.video) {
                    for proxy in &proxies {
                        if proxy.attach(c) {
                            break;
                        }
                    }
                }
            }
            if playing {
                let stream = booki_estudio::timeline::Stream { rate, wide, grade };
                if let Err(e) = stream.pump(&exe, format, &clips, at, &tx) {
                    let _ = tx.send(Err(e));
                }
                return;
            }
            let (from, mode) = if let Some(rate) = jog {
                (at / 200 * 200, View::Jog(rate))
            } else if focus {
                (at, View::Inspect)
            } else {
                (at, View::Frame)
            };
            let _ = tx.send(project_preview(&exe, format, &clips, from, mode, grade));
        });
    }
    pub fn tick(&mut self, hwnd: HWND) {
        let p = &mut self.player;
        let len = length(&self.clips);
        if p.next.is_none()
            && let Some(rx) = &p.pending
        {
            match rx.try_recv() {
                Ok(Ok(mut v)) => {
                    let mut resize = false;
                    if p.playing
                        && self.layout.preview == 0
                        && p.current
                            .as_ref()
                            .is_some_and(|previous| previous.end == v.at)
                        && v.end - v.at >= 190
                        && let Some(start) = p.requested.take()
                    {
                        p.slow = if start.elapsed().as_millis() as u64 > (v.end - v.at) * 9 / 10 {
                            p.slow + 1
                        } else {
                            0
                        };
                        if p.slow >= 2 {
                            if !p.reduced && v.w.max(v.h) > 640 {
                                p.reduced = true;
                                resize = true;
                            } else {
                                p.rate = if p.rate == 60 { 30 } else { 24 };
                            }
                            p.slow = 0;
                        }
                    }
                    p.upcoming = v
                        .pcm
                        .chunks(192 * 20)
                        .map(|data| {
                            let mut peak = [0u16; 2];
                            for s in data.as_chunks::<4>().0 {
                                for i in 0..2 {
                                    peak[i] = peak[i].max(
                                        i16::from_le_bytes([s[i * 2], s[i * 2 + 1]]).unsigned_abs(),
                                    )
                                }
                            }
                            peak
                        })
                        .collect();
                    if let Some(sound) = &p.sound {
                        sound.queue(std::mem::take(&mut v.pcm), v.end - v.at);
                    }
                    if !p.playing || v.end >= len || v.rate != p.rate || resize {
                        p.pending = None;
                    }
                    p.next = Some(v);
                }
                Err(mpsc::TryRecvError::Empty) => {}
                _ => {
                    p.pause(hwnd);
                    self.status = "No se pudo reproducir este tramo.";
                    return;
                }
            }
        }
        if p.sound.as_ref().is_some_and(Output::failed) {
            self.status = "Reproduciendo sin salida de audio.";
        }
        let mut anchor = Instant::now();
        if let (Some(start), Some(chunk)) = (p.started, &p.current) {
            p.pos = (chunk.at + start.elapsed().as_millis() as u64).min(chunk.end);
            // Match Preview::sample's nearest frame rounding at block boundaries.
            // Wakeups can be slightly early at block boundaries. Retain
            // the original audio clock instead of adding the jitter to it.
            if p.pos < chunk.end {
                if p.next.is_none() || (chunk.end - p.pos) * chunk.rate > 500 {
                    return;
                }
                p.pos = chunk.end;
            }
            if p.pos >= len {
                p.pause(hwnd);
                self.schedule(hwnd);
                self.status = "Fin de la reproducción.";
                return;
            }
            if p.next.is_none() {
                p.started = None;
                return;
            }
            anchor = start + std::time::Duration::from_millis(chunk.end - chunk.at);
        }
        let Some(mut chunk) = p.next.take() else {
            return;
        };
        let end = chunk.end;
        if !p.playing {
            if self.scrub.is_some() {
                p.drag_dirty = !(chunk.at..chunk.end).contains(&p.pos);
            }
            p.current = Some(chunk);
            p.pause(hwnd);
            self.status = "Pausa    ·    Espacio para reproducir";
            return;
        }
        p.levels = std::mem::take(&mut p.upcoming);
        if p.sound.is_none() && self.clips.iter().any(|c| c.audio) {
            let sound = Output::start();
            sound.queue(std::mem::take(&mut chunk.pcm), chunk.end - chunk.at);
            p.sound = Some(sound);
        }
        p.current = Some(chunk);
        // Rebuild the sampled histogram at block cadence, not every frame.
        if self.grade.open
            && let Some(renderer) = &self.renderer
        {
            renderer.fresh.set(false);
        }
        self.status = if self.layout.preview == 0 && p.rate < self.notes.fps() {
            "Vista previa adaptada a la carga. La exportación conserva su cadencia."
        } else if p.reduced {
            "Visor ligero para mantener la fluidez. El MP4 conserva la resolución elegida."
        } else {
            "Reproduciendo    ·    Espacio para pausar"
        };
        p.started = Some(anchor);
        // Refresh the strip ahead of the moving viewport at frame zoom.
        if self.zoom > 1 && self.film.pending.is_none() && self.scrub.is_none() {
            unsafe {
                SetTimer(hwnd, 4, 60, None);
            }
        }
        if end < len {
            if p.pending.is_none() {
                self.request(end)
            } else {
                p.requested = Some(Instant::now())
            }
        }
    }
}
