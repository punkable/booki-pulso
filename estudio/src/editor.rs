//! A native, on-demand timeline. No blocking decodes on the message thread.
use booki_estudio::{
    Export,
    timeline::{Clip, Handle, MAX, render},
};
use std::{
    cell::RefCell,
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        Controls::Dialogs::*,
        HiDpi::*,
        Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture},
        WindowsAndMessaging::*,
    },
};
const LEFT: i32 = 106;
mod player;
use booki_estudio::{
    storage,
    timeline::{length, load_project, save_project},
};
const TOP: i32 = 310;
const ROW: i32 = 96;
const TAN: u32 = 0x75aadf;
const WHITE: u32 = 0xfaf9f8;
const MUTED: u32 = 0xbab3b1;
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
fn text(dc: HDC, s: &str, mut r: RECT, color: u32) {
    let raw = wide(s);
    unsafe {
        SetTextColor(dc, color);
        DrawTextW(
            dc,
            raw.as_ptr(),
            -1,
            &mut r,
            DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS,
        );
    }
}
fn rounded(dc: HDC, r: RECT, color: u32) {
    unsafe {
        let pen = SelectObject(dc, GetStockObject(NULL_PEN));
        let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, color);
        RoundRect(dc, r.left, r.top, r.right, r.bottom, 14, 14);
        SelectObject(dc, brush);
        SelectObject(dc, pen);
    }
}
fn fill(dc: HDC, r: RECT, color: u32) {
    unsafe {
        let brush = GetStockObject(DC_BRUSH);
        SetDCBrushColor(dc, color);
        FillRect(dc, &r, brush);
    }
}
fn choose(hwnd: HWND, save: bool, project: bool) -> Option<PathBuf> {
    let mut path = [0u16; 32768];
    let filter = wide(if project {
        "Proyecto de Estudio\0*.pulso\0"
    } else if save {
        "MP4\0*.mp4\0"
    } else {
        "Vídeo\0*.mp4;*.mkv;*.webm;*.mov\0"
    });
    let ext = wide(if project { "pulso" } else { "mp4" });
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: filter.as_ptr(),
        lpstrFile: path.as_mut_ptr(),
        nMaxFile: path.len() as u32,
        lpstrDefExt: ext.as_ptr(),
        Flags: OFN_EXPLORER
            | OFN_NOCHANGEDIR
            | OFN_PATHMUSTEXIST
            | OFN_DONTADDTORECENT
            | if save { 0 } else { OFN_FILEMUSTEXIST },
        ..Default::default()
    };
    let ok = unsafe {
        if save {
            GetSaveFileNameW(&mut dialog)
        } else {
            GetOpenFileNameW(&mut dialog)
        }
    };
    if ok == 0 {
        return None;
    }
    let n = path.iter().position(|&v| v == 0)?;
    Some(OsString::from_wide(&path[..n]).into())
}

struct Drag {
    index: usize,
    clip: Clip,
    x: i32,
    y: i32,
    px_ms: f64,
    handle: Handle,
}
enum Done {
    Clip(Clip),
    Saved,
    Played,
    Project(Export, Vec<Clip>),
    Written,
    Usage(String),
    Cleared,
}
struct Editor {
    exe: PathBuf,
    format: Export,
    clips: Vec<Clip>,
    undo: Vec<Vec<Clip>>,
    redo: Vec<Vec<Clip>>,
    job: Option<Receiver<io::Result<Done>>>,
    drag: Option<Drag>,
    scroll: usize,
    status: &'static str,
    selected: usize,
    span: u64,
    width: i32,
    height: i32,
    dirty: bool,
    pending_save: bool,
    player: player::Player,
    auto: u32,
}
thread_local! {static APP:RefCell<Option<Editor>>=const{RefCell::new(None)};}
impl Editor {
    fn autosave(&mut self) -> bool {
        if self.auto == 0 || !self.pending_save || self.clips.is_empty() {
            return true;
        }
        if storage::snapshot(self.format, &self.clips).is_err() {
            self.status = "Error de autoguardado. Guarda una copia con Ctrl+S.";
            return false;
        }
        self.pending_save = false;
        true
    }
    fn load(&mut self, hwnd: HWND, path: PathBuf) {
        let exe = self.exe.clone();
        self.status = "Abriendo proyecto…";
        self.job(hwnd, move || {
            let (format, clips) = load_project(&exe, &path)?;
            Ok(Done::Project(format, clips))
        });
    }
    fn checkpoint(&mut self) {
        if self.undo.len() == 60 {
            self.undo.remove(0);
        }
        self.undo.push(self.clips.clone());
        self.redo.clear();
        self.dirty = true;
        self.pending_save = true;
        self.player.current = None;
    }
    fn fit(&mut self) {
        let max = self.clips.iter().map(Clip::finish).max().unwrap_or(10000);
        self.span = (max + max / 8).max(1000);
        self.player.pos = self.player.pos.min(length(&self.clips));
        self.selected = self.selected.min(self.clips.len().saturating_sub(1));
        self.scroll = self.scroll.min(self.clips.len().saturating_sub(1));
    }
    fn job(&mut self, hwnd: HWND, work: impl FnOnce() -> io::Result<Done> + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        self.job = Some(rx);
        std::thread::spawn(move || {
            let _ = tx.send(work());
        });
        unsafe {
            SetTimer(hwnd, 1, 80, None);
        }
    }
    fn poll(&mut self, hwnd: HWND) {
        let Some(rx) = self.job.as_ref() else {
            return;
        };
        match rx.try_recv() {
            Err(mpsc::TryRecvError::Empty) => return,
            Ok(Ok(Done::Clip(clip))) => {
                self.checkpoint();
                self.selected = self.clips.len();
                self.clips.push(clip);
                self.scroll = self
                    .clips
                    .len()
                    .saturating_sub(((self.height - TOP) / ROW).max(1) as usize);
                self.fit();
                self.seek(hwnd, self.player.pos, false);
                self.status =
                    "Capa añadida. Clic derecho para separar el audio o cambiar la superposición.";
            }
            Ok(Ok(Done::Usage(report))) => {
                if unsafe {
                    MessageBoxW(
                        hwnd,
                        wide(&report).as_ptr(),
                        wide("Almacenamiento").as_ptr(),
                        MB_YESNO | MB_DEFBUTTON2,
                    )
                } == IDYES
                {
                    self.job(hwnd, || storage::clear().map(|_| Done::Cleared));
                    return;
                }
            }
            Ok(Ok(Done::Cleared)) => self.status = "Caché de ondas vaciada.",
            Ok(Ok(Done::Written)) => {
                self.dirty = false;
                self.status =
                    "Proyecto guardado. Puede incluir rutas locales. Conserva los originales.";
            }
            Ok(Ok(Done::Project(format, clips))) => {
                self.clips = clips;
                self.format = format;
                self.undo.clear();
                self.redo.clear();
                self.player = Default::default();
                self.scroll = 0;
                self.selected = 0;
                self.fit();
                self.dirty = false;
                self.pending_save = false;
                self.seek(hwnd, 0, false);
            }
            Ok(Ok(Done::Played)) => self.status = "Prueba finalizada. No se guardó el audio.",
            Ok(Ok(Done::Saved)) => {
                self.status = "Copia exportada. El proyecto sigue abierto.";
            }
            _ => self.status = "No se pudo completar. Revisa el archivo y el espacio disponible.",
        }
        self.job = None;
        unsafe {
            KillTimer(hwnd, 1);
        }
    }
    fn action(&mut self, hwnd: HWND, id: usize) {
        if self.job.is_some() || self.drag.is_some() {
            return;
        }
        let playing = self.player.playing;
        self.player.pause(hwnd);
        match id {
            4 => {
                if let Some(path) = choose(hwnd, false, true) {
                    if self.dirty
                        && unsafe {
                            MessageBoxW(
                                hwnd,
                                wide("¿Reemplazar el montaje actual sin guardar una copia manual?")
                                    .as_ptr(),
                                wide("Estudio").as_ptr(),
                                MB_YESNO | MB_DEFBUTTON2,
                            )
                        } != IDYES
                    {
                        return;
                    }
                    if self.autosave() {
                        self.load(hwnd, path);
                    }
                }
            }
            5 if !self.clips.is_empty() => {
                if let Some(path) = choose(hwnd, true, true) {
                    if path.exists() {
                        self.status = "Elige un nombre nuevo para conservar la versión anterior.";
                        return;
                    }
                    let (format, clips) = (self.format, self.clips.clone());
                    self.job(hwnd, move || {
                        save_project(&path, format, &clips).map(|_| Done::Written)
                    });
                }
            }
            6 => {
                if playing {
                    self.status = "Pausa"
                } else {
                    self.seek(hwnd, self.player.pos, true)
                }
            }
            7 => self.job(hwnd, || storage::report().map(Done::Usage)),
            0 => {
                if self.clips.len() >= MAX {
                    self.status = "Límite de 12 capas.";
                    return;
                }
                if let Some(path) = choose(hwnd, false, false) {
                    self.status = "Leyendo vídeo y forma de onda…";
                    let exe = self.exe.clone();
                    let inset = self.clips.iter().any(|c| c.video);
                    self.job(hwnd, move || {
                        let mut c = Clip::open(&exe, &path, inset)?;
                        c.peaks = storage::waveform(&c, &path, &exe)?.into();
                        Ok(Done::Clip(c))
                    });
                }
            }
            1 | 2 => {
                let (from, to) = if id == 1 {
                    (&mut self.undo, &mut self.redo)
                } else {
                    (&mut self.redo, &mut self.undo)
                };
                if let Some(prev) = from.pop() {
                    to.push(std::mem::replace(&mut self.clips, prev));
                    self.dirty = true;
                    self.pending_save = true;
                    self.player.current = None;
                    self.fit();
                    self.seek(hwnd, self.player.pos, false);
                    self.status = if id == 1 {
                        "Cambio deshecho"
                    } else {
                        "Cambio restaurado"
                    };
                }
            }
            3 if !self.clips.is_empty() => {
                if let Some(path) = choose(hwnd, true, false) {
                    if path.exists()
                        || !path
                            .extension()
                            .is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
                    {
                        self.status = "Usa un nombre nuevo terminado en .mp4.";
                        return;
                    }
                    self.status = "Exportando una copia…";
                    let (exe, clips, format) = (self.exe.clone(), self.clips.clone(), self.format);
                    self.job(hwnd, move || {
                        render(&exe, &path, format, &clips).map(|_| Done::Saved)
                    });
                }
            }
            _ => {}
        }
    }
    fn scale(&self) -> f64 {
        f64::from((self.width - LEFT - 24).max(1)) / self.span as f64
    }
    fn bounds(&self, c: &Clip) -> (i32, i32) {
        let px = |ms: u64| LEFT + (ms as f64 * self.scale()).round() as i32;
        (px(c.at), px(c.finish()).max(px(c.at) + 8))
    }
    fn down(&mut self, hwnd: HWND, x: i32, y: i32, right: bool) {
        if self.job.is_some() || self.drag.is_some() {
            return;
        }
        if (14..50).contains(&y) && (18..898).contains(&x) && !right {
            self.action(hwnd, [0, 4, 5, 1, 2, 7, 3][((x - 18) / 126) as usize]);
            return;
        }
        if (155..201).contains(&y) && (22..166).contains(&x) && !right {
            self.action(hwnd, 6);
            return;
        }
        if (TOP - 34..TOP).contains(&y) && x >= LEFT && !right {
            self.seek(
                hwnd,
                ((x - LEFT) as f64 / self.scale()) as u64,
                self.player.playing,
            );
            return;
        }
        if y < TOP {
            return;
        }
        let i = self.scroll + ((y - TOP) / ROW) as usize;
        let Some(c) = self.clips.get(i) else {
            return;
        };
        self.player.pause(hwnd);
        self.selected = i;
        let (a, b) = self.bounds(c);
        if right {
            self.menu(hwnd, i);
            return;
        }
        if x < a || x > b {
            return;
        }
        let handle = if x - a < 7 {
            Handle::Left
        } else if b - x < 7 {
            Handle::Right
        } else if c.audio && (y - TOP) % ROW >= 40 {
            Handle::Volume
        } else {
            Handle::Move
        };
        self.drag = Some(Drag {
            index: i,
            clip: c.clone(),
            handle,
            x,
            y,
            px_ms: self.scale(),
        });
        unsafe {
            SetCapture(hwnd);
        }
    }
    fn moved(&mut self, x: i32, y: i32) {
        if let Some(d) = &self.drag {
            let delta = if matches!(d.handle, Handle::Volume) {
                i64::from(d.y - y) * 3
            } else {
                (f64::from(x - d.x) / d.px_ms).round() as i64
            };
            self.clips[d.index] = d.clip.drag(d.handle, delta);
        }
    }
    fn up(&mut self, hwnd: HWND) {
        if let Some(d) = self.drag.take() {
            if d.clip != self.clips[d.index] {
                let next = std::mem::replace(&mut self.clips[d.index], d.clip);
                self.checkpoint();
                self.clips[d.index] = next;
                self.fit();
                self.seek(hwnd, self.player.pos, false);
            }
            unsafe {
                ReleaseCapture();
            }
        }
    }
    fn menu(&mut self, hwnd: HWND, i: usize) {
        let c = &self.clips[i];
        let choice = unsafe {
            let menu = CreatePopupMenu();
            let item = |id, s: &str, checked| {
                AppendMenuW(
                    menu,
                    MF_STRING | if checked { MF_CHECKED } else { 0 },
                    id,
                    wide(s).as_ptr(),
                );
            };
            if c.audio && c.video && self.clips.len() < MAX {
                item(1, "Separar audio", false);
            }
            if c.audio {
                item(9, "Escuchar esta capa · 4 s", false);
                item(2, "Reducir ruido de fondo", c.denoise);
                item(3, "Mejorar voz", c.voice);
                item(4, "Restablecer volumen", false);
            }
            if c.video {
                item(5, "Superponer en una esquina", c.inset);
            }
            if i > 0 {
                item(6, "Bajar en la composición", false);
            }
            if i + 1 < self.clips.len() {
                item(7, "Subir en la composición", false);
            }
            item(8, "Quitar capa", false);
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            let v = TrackPopupMenu(
                menu,
                TPM_RETURNCMD | TPM_RIGHTBUTTON,
                pt.x,
                pt.y,
                0,
                hwnd,
                null(),
            );
            DestroyMenu(menu);
            v
        };
        if choice == 9 {
            let exe = self.exe.clone();
            let clip = c.clone();
            self.status = "Reproduciendo la pista seleccionada…";
            self.job(hwnd, move || {
                super::cues::audition(&clip.audition(&exe)?)?;
                Ok(Done::Played)
            });
            return;
        }
        if choice == 0 {
            return;
        }
        self.checkpoint();
        let c = &mut self.clips[i];
        match choice {
            1 => {
                if let Some(sound) = c.detach() {
                    self.clips.insert(i + 1, sound);
                    self.selected = i + 1;
                }
            }
            2 => c.denoise = !c.denoise,
            3 => c.voice = !c.voice,
            4 => c.gain = 100,
            5 => c.inset = !c.inset,
            6 => {
                self.clips.swap(i, i - 1);
                self.selected = i - 1;
            }
            7 => {
                self.clips.swap(i, i + 1);
                self.selected = i + 1;
            }
            8 => {
                self.clips.remove(i);
            }
            _ => {}
        }
        self.fit();
        self.seek(hwnd, self.player.pos, false);
    }
    fn draw(&self, dc: HDC) {
        fill(dc, rect(0, 0, self.width, self.height), 0x201e1d);
        for (i, s) in [
            "+ Añadir vídeo",
            "Abrir proyecto",
            "Guardar como",
            "Deshacer",
            "Rehacer",
            "Espacio en PC",
            "Exportar MP4",
        ]
        .iter()
        .enumerate()
        {
            let x = 18 + i as i32 * 126;
            rounded(
                dc,
                rect(x, 14, 116, 36),
                if i == 6 { TAN } else { 0x393636 },
            );
            text(
                dc,
                s,
                rect(x + 10, 14, 100, 36),
                if i == 6 { 0x201e1d } else { WHITE },
            );
        }
        fill(dc, rect(0, 92, self.width, self.height - 92), 0x171616);
        let (w, h) = self.format.size();
        text(
            dc,
            &format!("Salida     ·     {w} × {h}"),
            rect(self.width - 225, 128, 215, 32),
            TAN,
        );
        text(dc, self.status, rect(18, 55, self.width - 36, 30), MUTED);

        rounded(dc, rect(22, 155, 144, 46), TAN);
        text(
            dc,
            if self.player.playing {
                "Pausar"
            } else {
                "Reproducir"
            },
            rect(42, 155, 120, 46),
            0x201e1d,
        );
        unsafe {
            DrawIconEx(
                dc,
                22,
                108,
                LoadIconW(GetModuleHandleW(null()), 1usize as _),
                36,
                36,
                0,
                null_mut(),
                DI_NORMAL,
            );
        }
        text(dc, "Pulso    /    Estudio", rect(69, 111, 210, 32), TAN);
        let clock = |t: u64| format!("{:02}:{:02}.{:01}", t / 60000, t / 1000 % 60, t / 100 % 10);
        text(
            dc,
            &format!(
                "{}   /   {}",
                clock(self.player.pos),
                clock(length(&self.clips))
            ),
            rect(22, 209, 240, 30),
            WHITE,
        );
        text(
            dc,
            &if self.auto == 0 {
                "Autoguardado apagado".into()
            } else {
                format!("Autoguardado   ·   {} s", self.auto)
            },
            rect(self.width - 225, 168, 220, 30),
            MUTED,
        );
        text(
            dc,
            if self.dirty {
                "Cambios sin guardar"
            } else {
                "Proyecto local"
            },
            rect(self.width - 225, 203, 220, 30),
            if self.dirty { TAN } else { MUTED },
        );
        fill(dc, rect(self.width / 2 - 160, 90, 320, 180), 0x101010);
        self.player.draw(dc, self.width);
        let ticks = ((self.width - LEFT) / 96).clamp(1, 14);
        for i in 0..ticks {
            let t = self.span * i as u64 / ticks as u64;
            let x = LEFT + (self.scale() * t as f64) as i32;
            fill(dc, rect(x, TOP - 11, 1, self.height - TOP + 11), 0x353130);
            text(
                dc,
                &format!("{:02}:{:02}.{:01}", t / 60000, t / 1000 % 60, t / 100 % 10),
                rect(x, TOP - 34, 88, 24),
                MUTED,
            );
        }
        if self.clips.is_empty() {
            text(
                dc,
                "Añade un vídeo para comenzar. El segundo aparece sobre el primero.",
                rect(LEFT, TOP + 20, self.width - LEFT - 20, 40),
                WHITE,
            );
        }
        for (i, c) in self.clips.iter().enumerate().skip(self.scroll) {
            let y = TOP + ROW * (i - self.scroll) as i32;
            if y >= self.height {
                break;
            }
            let (a, b) = self.bounds(c);
            let width = b - a;
            let color = if i == self.selected { TAN } else { MUTED };
            let kind = if c.video { "Vídeo" } else { "Audio" };
            text(
                dc,
                &format!("{}  {}", i + 1, kind),
                rect(14, y, 90, 32),
                color,
            );
            if c.audio {
                text(
                    dc,
                    &format!("{} %", c.gain),
                    rect(22, y + 44, 74, 32),
                    color,
                );
            }
            fill(
                dc,
                rect(a, y, width, 84),
                if c.video { 0x634638 } else { 0x453528 },
            );
            let mut title = format!(
                "{}    ·    {:.2} s → {:.2} s",
                c.name(),
                c.start as f64 / 1000.,
                c.end as f64 / 1000.
            );
            if c.video && c.inset {
                title.push_str("   /   Superposición");
            }
            if c.denoise {
                title.push_str("   /   Ruido −");
            }
            if c.voice {
                title.push_str("   /   Voz +");
            }
            if width > 22 {
                text(dc, &title, rect(a + 10, y + 2, width - 20, 36), WHITE);
            }
            if c.audio {
                fill(dc, rect(a, y + 39, width, 45), 0x45392a);
                if !c.peaks.is_empty() {
                    let len = c.peaks.len() as u64;
                    for x in (a..b.min(self.width)).step_by(3) {
                        let pos = c.start + (x - a) as u64 * (c.end - c.start) / width as u64;
                        let peak = c.peaks[((pos * len / c.duration()).min(len - 1)) as usize];
                        let v = (i32::from(peak) * i32::from(c.gain) / 560).min(20);
                        fill(dc, rect(x, y + 61 - v, 2, v * 2 + 1), 0xbcc682);
                    }
                }
                fill(dc, rect(a, y + 81 - i32::from(c.gain) / 5, width, 2), TAN);
            }
            for x in [a, b - 5] {
                fill(dc, rect(x, y, 5, 84), color);
            }
        }
        if !self.clips.is_empty() {
            let x = LEFT + (self.scale() * self.player.pos as f64) as i32;
            fill(dc, rect(x, TOP - 9, 2, self.height - TOP + 9), WHITE);
            fill(dc, rect(x - 4, TOP - 10, 10, 6), WHITE);
        }
    }
    fn paint(&mut self, hwnd: HWND) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            let window = BeginPaint(hwnd, &mut ps);
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            self.width = r.right;
            self.height = r.bottom;
            let dc = CreateCompatibleDC(window);
            let bitmap = CreateCompatibleBitmap(window, r.right, r.bottom);
            let old = SelectObject(dc, bitmap);
            let font = CreateFontW(
                -15,
                0,
                0,
                0,
                500,
                0,
                0,
                0,
                DEFAULT_CHARSET.into(),
                0,
                0,
                CLEARTYPE_QUALITY.into(),
                0,
                wide("Segoe UI").as_ptr(),
            );
            let prev = SelectObject(dc, font);
            SetBkMode(dc, TRANSPARENT as i32);
            self.draw(dc);
            BitBlt(window, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, prev);
            DeleteObject(font);
            SelectObject(dc, old);
            DeleteObject(bitmap);
            DeleteDC(dc);
            EndPaint(hwnd, &ps);
        }
    }
}

unsafe extern "system" fn window(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        unsafe { PostQuitMessage(0) };
        return 0;
    }
    // Modal file pickers and menus can re-enter this procedure. Let Windows
    // handle nested paint requests without borrowing the timeline twice.
    let handled = APP.with(|app| {
        let Ok(mut borrow) = app.try_borrow_mut() else {
            return matches!(msg, WM_CLOSE | WM_TIMER);
        };
        let Some(ui) = borrow.as_mut() else {
            return false;
        };
        dispatch(ui, hwnd, msg, w, l)
    });
    if handled {
        0
    } else {
        unsafe { DefWindowProcW(hwnd, msg, w, l) }
    }
}
fn dispatch(ui: &mut Editor, hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> bool {
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    match msg {
        WM_GETMINMAXINFO if l != 0 => {
            unsafe {
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 930, y: 490 };
            }
            return true;
        }
        WM_ERASEBKGND => return true,
        WM_PAINT => {
            ui.paint(hwnd);
            return true;
        }
        WM_SIZE => {}
        WM_LBUTTONDOWN | WM_RBUTTONUP => ui.down(hwnd, x, y, msg == WM_RBUTTONUP),
        WM_MOUSEMOVE if ui.drag.is_some() => ui.moved(x, y),
        WM_LBUTTONUP | WM_CAPTURECHANGED => ui.up(hwnd),
        WM_MOUSEWHEEL if ui.drag.is_none() => {
            ui.scroll = if (w >> 16) as i16 > 0 {
                ui.scroll.saturating_sub(1)
            } else {
                (ui.scroll + 1).min(ui.clips.len().saturating_sub(1))
            };
        }
        WM_KEYDOWN if unsafe { GetKeyState(17) } < 0 => match w {
            90 => ui.action(hwnd, 1),
            89 => ui.action(hwnd, 2),
            79 => ui.action(hwnd, 4),
            83 => ui.action(hwnd, 5),
            73 => ui.action(hwnd, 0),
            _ => return false,
        },
        WM_KEYDOWN if w == 32 && l & (1 << 30) == 0 => ui.action(hwnd, 6),
        WM_TIMER if w == 2 => ui.tick(hwnd),
        WM_TIMER if w == 3 => {
            if ui.drag.is_none() {
                ui.autosave();
            }
        }
        WM_TIMER => ui.poll(hwnd),
        WM_CLOSE => {
            ui.player.pause(hwnd);
            if ui.drag.is_none() {
                ui.autosave();
            }
            if ui.job.is_some() {
                ui.status = "Espera a que termine la operación para cerrar.";
            } else if !ui.dirty
                || unsafe {
                    MessageBoxW(hwnd,wide("Hay cambios sin guardar en un proyecto manual. ¿Cerrar de todas formas?").as_ptr(),wide("Estudio").as_ptr(),MB_YESNO|MB_ICONWARNING|MB_DEFBUTTON2)
                } == IDYES
            {
                return false;
            }
        }
        _ => return false,
    }
    unsafe {
        InvalidateRect(hwnd, null(), 0);
    }
    true
}
fn new_editor(exe: PathBuf, format: Export) -> Editor {
    Editor {
        exe,
        format,
        clips: vec![],
        undo: vec![],
        redo: vec![],
        job: None,
        drag: None,
        scroll: 0,
        selected: 0,
        width: 1000,
        height: 640,
        span: 10000,
        dirty: false,
        pending_save: false,
        player: Default::default(),
        auto: match std::env::var("PULSO_AUTOSAVE").as_deref() {
            Ok("off") => 0,
            Ok("15") => 15,
            Ok("120") => 120,
            Ok("300") => 300,
            _ => 60,
        },
        status: "Arrastra la cabecera para mover, los bordes para recortar y la onda para ajustar el volumen.",
    }
}
pub fn open(exe: PathBuf, format: Export) -> io::Result<()> {
    let class = wide("BookiPulsoTimeline");
    let editor = new_editor(exe, format);
    APP.with(|state| *state.borrow_mut() = Some(editor));
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_SYSTEM_AWARE);
        let instance = GetModuleHandleW(null());
        let kind = WNDCLASSW {
            lpfnWndProc: Some(window),
            hInstance: instance,
            lpszClassName: class.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(instance, 1usize as _),
            ..Default::default()
        };
        if RegisterClassW(&kind) == 0 {
            return Err(io::Error::last_os_error());
        }
        let hwnd = CreateWindowExW(
            0,
            class.as_ptr(),
            wide("Pulso   /   Estudio").as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1080,
            680,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        APP.with(|state| {
            let mut state = state.borrow_mut();
            let ui = state.as_mut().unwrap();
            if ui.auto > 0 {
                SetTimer(hwnd, 3, ui.auto * 1000, None);
                if let Some(path) = storage::recent()
                    && MessageBoxW(
                        hwnd,
                        wide("¿Abrir el último autoguardado local?").as_ptr(),
                        wide("Recuperar montaje").as_ptr(),
                        MB_YESNO,
                    ) == IDYES
                {
                    ui.load(hwnd, path);
                }
            }
        });
        let mut message = MSG::default();
        while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod pictures {
    use super::*;
    include!("../../tests/snapshot.rs");
    #[test]
    #[ignore = "needs Windows and FFmpeg"]
    fn preview_editor() {
        use booki_estudio::{Frame, timeline::preview};
        use booki_media::{Aspect, Resolution};
        let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|d| d.join("ffmpeg.exe"))
            .find(|p| p.is_file())
            .unwrap();
        let dir = booki_media::folder(&std::env::temp_dir(), "montaje").unwrap();
        let video = dir.join("Circuito.mp4");
        assert!(
            std::process::Command::new(&exe)
                .args([
                    "-v",
                    "error",
                    "-f",
                    "lavfi",
                    "-i",
                    "testsrc2=size=640x360:duration=8:rate=30",
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=8:frequency=440",
                    "-af",
                    "volume=5*abs(sin(t*5)):eval=frame",
                    "-c:a",
                    "aac"
                ])
                .arg(&video)
                .status()
                .unwrap()
                .success()
        );
        let mut base = Clip::open(&exe, &video, false).unwrap();
        base.peaks = base.waveform(&exe).unwrap().into();
        let mut sound = base
            .detach()
            .unwrap()
            .drag(Handle::Left, 300)
            .drag(Handle::Volume, -20);
        sound.voice = true;
        sound.denoise = true;
        let mut inset = base.drag(Handle::Right, -3800).drag(Handle::Move, 1200);
        inset.inset = true;
        let mut ui = new_editor(
            exe,
            Export {
                frame: Frame::FitColor,
                aspect: Aspect::Landscape,
                resolution: Resolution::FullHd,
            },
        );
        ui.clips = vec![base, sound, inset];
        ui.selected = 1;
        ui.fit();
        ui.width = 1080;
        ui.height = 640;
        ui.player.pos = 2600;
        ui.player.current = Some(preview(&ui.exe, ui.format, &ui.clips, 2600).unwrap());
        ui.status = "Pausa    ·    Espacio para reproducir";
        screenshot("estudio.png", ui.width, ui.height, |dc| ui.draw(dc));
        // Play across the first block boundary and pause using the same controls as the window.
        let hwnd = unsafe {
            CreateWindowExW(
                0,
                wide("STATIC").as_ptr(),
                null(),
                WS_POPUP,
                0,
                0,
                320,
                180,
                null_mut(),
                null_mut(),
                GetModuleHandleW(null()),
                null(),
            )
        };
        assert!(!hwnd.is_null());
        ui.down(hwnd, LEFT, TOP - 20, false);
        ui.action(hwnd, 6);
        let start = std::time::Instant::now();
        while ui.player.pos < 2200 {
            assert!(start.elapsed().as_secs() < 30 && ui.player.playing);
            std::thread::sleep(std::time::Duration::from_millis(32));
            ui.tick(hwnd);
        }
        ui.action(hwnd, 6);
        assert!(!ui.player.playing);
        unsafe {
            DestroyWindow(hwnd);
        }
        std::fs::remove_dir_all(dir).unwrap();
    }
}
