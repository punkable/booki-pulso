use super::output::Output;
use super::*;
use booki_estudio::timeline::{Preview, length, preview};
use std::{sync::Arc, time::Instant};

#[derive(Default)]
pub(super) struct Player {
    pub pos: u64,
    pub playing: bool,
    reduced: bool,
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
impl Player {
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
        self.player.reduced = false;
        self.request(self.player.pos);
        self.status = "Preparando vista previa…";
        unsafe {
            SetTimer(hwnd, 2, 33, None);
        }
    }
    // At most one in-flight preview and one latest transform. Slow devices
    // naturally limit the refresh rate without building a queue of decodes.
    pub fn drag_preview(&mut self, hwnd: HWND) {
        if self.transform.is_none() {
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
        let (tx, rx) = mpsc::channel();
        self.player.pending = Some(rx);
        let owner = Arc::new(());
        let ticket = Arc::downgrade(&owner);
        self.player.ticket = Some(owner);
        let playing = self.player.playing;
        self.player.requested = Some(Instant::now());
        let reduced = self.player.reduced;
        let focus = self.focus_view;
        let (exe, format, clips) = (self.exe.clone(), self.format, self.clips.clone());
        std::thread::spawn(move || {
            static DECODE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _guard = DECODE.lock().unwrap_or_else(|e| e.into_inner());
            if ticket.strong_count() == 0 {
                return;
            }
            let _ = tx.send(if playing && reduced {
                booki_estudio::timeline::reduced(&exe, format, &clips, at)
            } else if playing {
                preview(&exe, format, &clips, at)
            } else if focus {
                booki_estudio::timeline::inspect_frame(&exe, format, &clips, at)
            } else {
                booki_estudio::timeline::still(&exe, format, &clips, at)
            });
        });
    }
    pub fn tick(&mut self, hwnd: HWND) {
        let p = &mut self.player;
        let len = length(&self.clips);
        if let Some(rx) = &p.pending {
            match rx.try_recv() {
                Ok(Ok(mut v)) => {
                    if p.playing
                        && p.requested
                            .take()
                            .is_some_and(|t| t.elapsed().as_millis() > 1600)
                    {
                        p.reduced = true;
                    }
                    if let Some(sound) = &p.sound {
                        sound.queue(std::mem::take(&mut v.pcm), v.end - v.at);
                    }
                    p.next = Some(v);
                    p.pending = None;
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
            if p.pos < chunk.end {
                return;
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
            p.current = Some(chunk);
            p.pause(hwnd);
            self.status = "Pausa    ·    Espacio para reproducir";
            return;
        }
        if p.sound.is_none() && self.clips.iter().any(|c| c.audio) {
            let sound = Output::start();
            sound.queue(std::mem::take(&mut chunk.pcm), chunk.end - chunk.at);
            p.sound = Some(sound);
        }
        p.current = Some(chunk);
        self.status = if p.reduced {
            "Vista previa ligera   ·   12 fps   ·   La exportación conserva su calidad"
        } else {
            "Reproduciendo    ·    Espacio para pausar"
        };
        p.started = Some(anchor);
        if end < len {
            self.request(end)
        }
    }
}
