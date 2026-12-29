//! Audio is summed independently of image order. M is a project edit, S only
//! affects playback. Both act on the entire row, including split fragments.
use super::*;
use std::sync::Arc;
impl Editor {
    pub fn track_head(&self, c: Canvas, row: usize, y: i32) {
        let clips = || self.clips.iter().filter(|c| c.track == Some(row as u8));
        let audio = clips().any(|v| v.audio);
        let video = clips().any(|v| v.video);
        let selected = self
            .clips
            .get(self.selected)
            .is_some_and(|v| v.track == Some(row as u8));
        let ink = if selected { GOLD } else { INK };
        let kind = if video && audio {
            "Vídeo + audio"
        } else if video {
            "Vídeo"
        } else {
            "Audio"
        };
        c.text(
            rect(20, y + 2, 113, 23),
            &format!("{:02}  {kind}", row + 1),
            ink,
            -12,
        );
        if audio {
            let muted = clips().filter(|v| v.audio).all(|v| v.muted);
            let active = clips()
                .find(|v| v.audio && (v.at..v.finish()).contains(&self.player.pos))
                .or_else(|| clips().find(|v| v.audio))
                .unwrap();
            let gain = u32::from(active.gain) * u32::from(active.mix.level) / 100;
            c.center(
                rect(16, y + 27, 51, 25),
                &format!("{}%", gain),
                if muted { DIM } else { MINT },
                12,
            );
            for (x, t, on) in [(69, "M", muted), (100, "S", self.solo == Some(row as u8))] {
                let r = rect(x, y + 27, 27, 25);
                c.surface(
                    r,
                    if on {
                        if x == 69 { 0x899aff } else { GOLD }
                    } else {
                        CARD
                    },
                    LINE,
                    6,
                );
                c.center(r, t, if on { BG } else { INK }, -12)
            }
        } else {
            c.text(
                rect(20, y + 26, 111, 24),
                if clips().any(|v| v.inset) {
                    "Superposición"
                } else {
                    "Sin audio"
                },
                DIM,
                12,
            );
        }
    }
    pub fn track_button(&mut self, hwnd: HWND, x: i32, y: i32, row: usize) -> bool {
        if !(27..52).contains(&((y - self.top()) % ROW))
            || !((69..96).contains(&x) || (100..127).contains(&x))
        {
            return false;
        }
        let track = Some(row as u8);
        if !self.clips.iter().any(|v| v.track == track && v.audio) {
            return false;
        }
        let play = self.player.playing;
        if x < 100 {
            let mute = self
                .clips
                .iter()
                .any(|v| v.track == track && v.audio && !v.muted);
            self.checkpoint();
            for clip in &mut self.clips {
                if clip.audio && clip.track == track {
                    clip.muted = mute;
                }
            }
        } else {
            self.solo = if self.solo == track { None } else { track };
        }
        self.seek(hwnd, self.player.pos, play);
        self.status = if x < 100 {
            "M · El silencio de la pista también se aplica al exportar."
        } else if self.solo.is_some() {
            "S · Escucha aislada en el visor. El MP4 conserva la mezcla."
        } else {
            "Mezcla completa."
        };
        true
    }
    pub fn nudge(&mut self, hwnd: HWND, step: i64) {
        if self.job.is_some()
            || self.drag.is_some()
            || self.scrub.is_some()
            || self.transform.is_some()
        {
            return;
        }
        let Some(clip) = self.clips.get(self.selected) else {
            return;
        };
        let to = if clip.video {
            self.notes
                .time(self.notes.frame(clip.at).saturating_add_signed(step))
        } else {
            clip.at.saturating_add_signed(step)
        };
        if to == clip.at || to > 86_400_000 {
            return;
        }
        let next = clip.drag(Handle::Move, to as i64 - clip.at as i64);
        if self.clips.iter().enumerate().any(|(i, c)| {
            i != self.selected && c.track == clip.track && c.at < next.finish() && c.finish() > to
        }) {
            self.status = "No hay espacio en esta pista.";
            return;
        }
        self.checkpoint();
        self.clips[self.selected] = next;
        self.fit();
        self.seek(hwnd, to, false);
    }
    pub fn draw_wave(&self, c: Canvas, clip: &Clip, (a, end, y): (i32, i32, i32), film: bool) {
        let peaks = &clip.peaks;
        if peaks.is_empty() {
            return;
        }
        let detail = self.film.waves.iter().find(|v| {
            Arc::ptr_eq(&v.source, peaks)
                && v.from <= clip.start + self.origin().saturating_sub(clip.at) + 1
                && v.from + v.peaks.len() as u64 / 8
                    > clip.start + self.origin().saturating_sub(clip.at)
        });
        let step = if self.stride() == 1 { 1 } else { 3 };
        let muted = clip.muted || self.solo.is_some() && clip.track != self.solo;
        let centre = y + if film { 47 } else { 40 };
        let n = (end - a).max(1) as u64;
        // At frame zoom a millisecond can span several pixels. Keep
        // intermediate positions in eighths until the final lookup.
        let lo = (a + 7).max(LEFT);
        let hi = (end - 6).min(self.width);
        let position = |xx: i32| clip.start * 8 + (xx - a) as u64 * (clip.end - clip.start) * 8 / n;
        for xx in (lo..hi).step_by(step) {
            let start = position(xx);
            let finish = position(xx + step as i32).max(start + 1);
            let peak = detail
                .and_then(|v| {
                    let i = start.checked_sub(v.from * 8)? as usize;
                    let j = (finish - v.from * 8) as usize;
                    v.peaks.get(i..j)?.iter().max().copied()
                })
                .unwrap_or_else(|| {
                    let len = peaks.len() as u64;
                    let i = (start * len / (clip.duration() * 8)).min(len - 1);
                    let j = (finish * len)
                        .div_ceil(clip.duration() * 8)
                        .max(i + 1)
                        .min(len);
                    peaks[i as usize..j as usize]
                        .iter()
                        .max()
                        .copied()
                        .unwrap_or(0)
                });
            let amp = i32::from(peak)
                * if clip.muted {
                    100
                } else {
                    clip.level_at(start / 8).round() as i32
                };
            let height = if film { 8 } else { 14 };
            // Compress the *drawing* range only, so quieter dialogue is visible.
            let v = ((amp as f32 / 12800.).sqrt() * height as f32 * 1.45)
                .round()
                .min(height as f32) as i32;
            let color = if muted {
                0x86786a
            } else if amp >= 12700 {
                0x899aff
            } else {
                MINT
            };
            c.block(
                rect(xx, centre - v, if step == 1 { 1 } else { 2 }, 2 * v + 1),
                color,
                0,
            );
        }
        if !clip.mix.points.is_empty() && hi - lo > 10 && !film {
            let at = |x: i32| {
                (
                    x,
                    centre + 13 - (clip.mix.at(position(x) / 8) * 0.13) as i32,
                )
            };
            let mut last = at(lo);
            for &(ms, level) in &clip.mix.points {
                if !(clip.start..clip.end).contains(&ms) {
                    continue;
                }
                let x = self.px(clip.at + ms - clip.start);
                if x <= lo || x >= hi {
                    continue;
                }
                let next = (x, centre + 13 - (level as f32 * 0.13) as i32);
                c.line(last, next, INK, 1.3);
                c.block(rect(x - 3, next.1 - 3, 7, 7), INK, 4);
                last = next;
            }
            c.line(last, at(hi), INK, 1.3);
        }
    }
}
