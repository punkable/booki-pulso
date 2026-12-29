//! Accept local shell files only. Decode batches off the message thread, in shell order.
use super::*;
use std::path::{Component, Prefix};
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW, HDROP};

fn paths(drop: HDROP, remaining: usize) -> Option<Vec<PathBuf>> {
    let count = unsafe { DragQueryFileW(drop, u32::MAX, null_mut(), 0) };
    if count == 0 || count as usize > remaining.max(1) {
        return None;
    }
    (0..count).map(|i|{
        let n=unsafe{DragQueryFileW(drop,i,null_mut(),0)};
        if !(1..32768).contains(&n){return None}
        let mut buf=vec![0;n as usize+1];
        if unsafe{DragQueryFileW(drop,i,buf.as_mut_ptr(),n+1)}!=n{return None}
        let path=PathBuf::from(OsString::from_wide(&buf[..n as usize]));
        (path.is_absolute()&&matches!(path.components().next(),Some(Component::Prefix(p)) if matches!(p.kind(),Prefix::Disk(_)|Prefix::VerbatimDisk(_)))).then_some(path)
    }).collect()
}
impl Editor {
    pub(super) fn drop_files(&mut self, hwnd: HWND, drop: HDROP) {
        if drop.is_null() {
            return;
        }
        let files = paths(drop, MAX.saturating_sub(self.clips.len()));
        unsafe { DragFinish(drop) };
        if self.job.is_some()
            || self.library.is_some()
            || self.input.is_some()
            || self.proxies.panel
            || self.focus_view
            || self.resizing != 0
            || self.drag.is_some()
            || self.scrub.is_some()
            || self.transform.is_some()
            || self.entry_drag.is_some()
            || self.curve_drag.is_some()
            || self.zoom_drag.is_some()
            || self.mixer.drag.is_some()
            || self.grade.drag.is_some()
        {
            return;
        }
        let Some(files) = files else {
            self.status = "Suelta archivos locales. Límite de 48 fragmentos.";
            return;
        };
        if files.len() == 1
            && files[0]
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("pulso"))
        {
            self.replace_project(hwnd, files[0].clone());
            return;
        }
        if self.clips.len() + files.len() > MAX
            || !files.iter().all(|p| booki_estudio::timeline::media_file(p))
        {
            self.status = "Usa fotos, vídeos y audio locales. Máximo 48 fragmentos.";
            return;
        }
        self.player.pause(hwnd);
        self.status = "Importando archivos del Explorador…";
        let exe = self.exe.clone();
        let at = if self.player.pos >= length(&self.clips) {
            0
        } else {
            self.player.pos
        };
        self.job(hwnd, move || {
            let mut clips = Vec::new();
            for path in files {
                if !path.is_file() {
                    return Err(io::ErrorKind::InvalidInput.into());
                }
                let mut c = Clip::open(&exe, &path, false)?;
                c.at = at.min(86400000);
                if c.audio {
                    c.peaks = storage::waveform(&c, &path, &exe)?.into();
                }
                clips.push(c);
            }
            Ok(Done::Dropped(clips))
        });
    }

    pub(super) fn color_dialog(&mut self, hwnd: HWND) {
        let start = self
            .clips
            .get(self.selected)
            .and_then(|v| v.solid)
            .unwrap_or(0x183661);
        let bgr = |rgb: u32| rgb.swap_bytes() >> 8;
        let mut palette = [
            0x13161b, 0xffffff, 0x00ff00, 0x1664ff, 0xffaa34, 0x8061ea, 0xff4571, 0x00c4ab,
            0x2c3647, 0xe4ddcf, 0x163d32, 0x143054, 0xa54529, 0x481742, 0x631a31, 0x0f535c,
        ]
        .map(bgr);
        let mut dialog = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as _,
            hwndOwner: hwnd,
            rgbResult: bgr(start),
            lpCustColors: palette.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN,
            ..Default::default()
        };
        if unsafe { ChooseColorW(&mut dialog) } != 0 {
            self.background(hwnd, bgr(dialog.rgbResult))
        }
    }
    pub(super) fn background(&mut self, hwnd: HWND, rgb: u32) {
        let mut c = Clip::solid(rgb);
        if self
            .clips
            .get(self.selected)
            .is_some_and(|v| v.solid.is_some())
        {
            self.checkpoint();
            let old = &mut self.clips[self.selected];
            old.solid = c.solid;
            old.poster = c.poster;
        } else {
            if self.clips.len() >= MAX {
                self.status = "Límite de 48 fragmentos.";
                return;
            }
            self.checkpoint();
            self.fit();
            for v in &mut self.clips {
                v.track = v.track.map(|t| t + 1)
            }
            c.track = Some(0);
            if !self.clips.is_empty() {
                c.end = length(&self.clips).min(c.duration());
            }
            self.selected = self.clips.len();
            self.clips.push(c);
            self.scroll = 0;
        }
        self.film = Default::default();
        self.fit();
        self.seek(
            hwnd,
            self.player.pos.min(length(&self.clips).saturating_sub(1)),
            false,
        );
        self.status = "Fondo de color · Selecciona la capa y pulsa Color para cambiarlo.";
    }
    pub(super) fn chroma(&mut self, hwnd: HWND, options: bool) {
        let Some(c) = self
            .clips
            .get(self.selected)
            .filter(|v| v.video && v.solid.is_none())
        else {
            self.status = "Selecciona una foto o un vídeo con fondo verde.";
            return;
        };
        let value = if options {
            unsafe {
                let menu = CreatePopupMenu();
                if menu.is_null() {
                    return;
                }
                for (v, s) in [
                    (0, "Sin croma"),
                    (10, "Suave · 10 %"),
                    (20, "Normal · 20 %"),
                    (30, "Amplio · 30 %"),
                    (40, "Intenso · 40 %"),
                ] {
                    AppendMenuW(
                        menu,
                        if v == c.chroma { MF_CHECKED } else { MF_STRING },
                        v as usize + 1,
                        wide(s).as_ptr(),
                    );
                }
                let mut pt = POINT::default();
                GetCursorPos(&mut pt);
                let result = TrackPopupMenu(menu, TPM_RETURNCMD, pt.x, pt.y, 0, hwnd, null());
                DestroyMenu(menu);
                if result == 0 {
                    return;
                }
                result as u8 - 1
            }
        } else if c.chroma > 0 {
            0
        } else {
            20
        };
        self.checkpoint();
        self.clips[self.selected].chroma = value;
        let c = &self.clips[self.selected];
        self.seek(hwnd, self.player.pos.clamp(c.at, c.finish() - 1), false);
        self.status = if value == 0 {
            "Croma desactivado."
        } else {
            "Croma verde activo · Ajusta la tolerancia en la flecha."
        };
    }
}
