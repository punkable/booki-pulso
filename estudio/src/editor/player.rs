use super::*;
use booki_estudio::timeline::{Preview, length, preview};
use std::{sync::Arc, time::Instant};
use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};

#[derive(Default)]
pub(super) struct Player {
    pub pos: u64,
    pub playing: bool,
    pub current: Option<Preview>,
    started: Option<Instant>,
    pending: Option<Receiver<io::Result<Preview>>>,
    sound: Vec<u8>,
    ticket: Option<Arc<()>>,
}
impl Drop for Player {
    fn drop(&mut self) {
        self.silence()
    }
}
impl Player {
    fn silence(&mut self) {
        if !self.sound.is_empty() {
            unsafe {
                PlaySoundW(null(), null_mut(), 0);
            }
            self.sound.clear();
        }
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
    pub fn draw(&self, dc: HDC, width: i32) {
        let Some(chunk) = &self.current else { return };
        let (w, h) = (chunk.w as i32, chunk.h as i32);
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
        let dw = 180 * w / h;
        unsafe {
            SetStretchBltMode(dc, HALFTONE);
            StretchDIBits(
                dc,
                (width - dw) / 2,
                90,
                dw,
                180,
                0,
                0,
                w,
                h,
                chunk.frame(self.pos).as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
        }
    }
}
impl Editor {
    pub fn seek(&mut self, hwnd: HWND, pos: u64, play: bool) {
        self.player.pause(hwnd);
        let len = length(&self.clips);
        if len == 0 {
            return;
        }
        self.player.pos = if pos >= len && play {
            0
        } else {
            pos.min(len - 1)
        };
        self.player.playing = play;
        self.request(self.player.pos);
        self.status = "Preparando vista previa…";
        unsafe {
            SetTimer(hwnd, 2, 33, None);
        }
    }
    fn request(&mut self, at: u64) {
        let (tx, rx) = mpsc::channel();
        self.player.pending = Some(rx);
        let owner = Arc::new(());
        let ticket = Arc::downgrade(&owner);
        self.player.ticket = Some(owner);
        let playing = self.player.playing;
        let (exe, format, clips) = (self.exe.clone(), self.format, self.clips.clone());
        std::thread::spawn(move || {
            static DECODE: std::sync::Mutex<()> = std::sync::Mutex::new(());
            let _guard = DECODE.lock().unwrap_or_else(|e| e.into_inner());
            if ticket.strong_count() == 0 {
                return;
            }
            let _ = tx.send(if playing {
                preview(&exe, format, &clips, at)
            } else {
                booki_estudio::timeline::still(&exe, format, &clips, at)
            });
        });
    }
    pub fn tick(&mut self, hwnd: HWND) {
        let p = &mut self.player;
        let len = length(&self.clips);
        if let (Some(start), Some(chunk)) = (p.started, &p.current) {
            p.pos = (chunk.at + start.elapsed().as_millis() as u64).min(chunk.end);
            if p.pos < chunk.end {
                return;
            }
            p.silence();
            p.started = None;
            if p.pos >= len {
                p.pause(hwnd);
                self.status = "Fin de la reproducción.";
                return;
            }
        }
        let Some(rx) = &p.pending else { return };
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => (),
            Ok(Ok(chunk)) => {
                p.pending = None;
                let end = chunk.end;
                p.current = Some(chunk);
                if !p.playing {
                    p.pause(hwnd);
                    self.status = "Pausa";
                    return;
                }
                let pcm = &p.current.as_ref().unwrap().pcm;
                self.status = "Reproduciendo    ·    Espacio para pausar";
                if !pcm.is_empty() {
                    p.sound = crate::cues::header((pcm.len() / 2) as u32);
                    p.sound.extend_from_slice(pcm);
                    // The allocation is kept alive until PlaySoundW is stopped.
                    if unsafe {
                        PlaySoundW(
                            p.sound.as_ptr().cast(),
                            null_mut(),
                            SND_ASYNC | SND_MEMORY | SND_NODEFAULT,
                        )
                    } == 0
                    {
                        self.status = "Reproduciendo sin salida de audio.";
                    }
                }
                p.started = Some(Instant::now());
                if end < len {
                    self.request(end)
                }
            }
            _ => {
                p.pause(hwnd);
                self.status = "No se pudo reproducir este tramo."
            }
        }
    }
}
