//! A native, on-demand timeline. No blocking decodes on the message thread.
use booki_estudio::{
    Export,
    timeline::{Clip, Handle, MAX, render_document},
};
use std::{
    cell::RefCell,
    ffi::OsString,
    io,
    os::windows::ffi::OsStringExt,
    path::PathBuf,
    ptr::{null, null_mut},
    sync::mpsc::{self, Receiver},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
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
const LEFT: i32 = 142;
mod curves;
mod film;
mod imports;
mod layout;
mod library;
mod output;
mod player;
mod stage;
mod tools;
mod tracks;
use booki_estudio::{
    notes::Notes,
    storage,
    timeline::{length, load_document, save_document},
};
const ROW: i32 = 66;
mod grade;
mod inspector;
mod mixer;
mod monitor;
mod native;
mod proxies;
use native::*;
mod view;
#[cfg(test)]
mod window_test;
fn choose(hwnd: HWND, save: bool, project: bool) -> Option<PathBuf> {
    choose_at(hwnd, save, project, None)
}
fn choose_at(hwnd: HWND, save: bool, project: bool, folder: Option<PathBuf>) -> Option<PathBuf> {
    choose_kind(hwnd, save, project, folder, false)
}
fn choose_kind(
    hwnd: HWND,
    save: bool,
    project: bool,
    folder: Option<PathBuf>,
    subtitle: bool,
) -> Option<PathBuf> {
    let initial = folder.map(|d| wide(&d.to_string_lossy()));
    let mut path = [0u16; 32768];
    let filter = wide(if subtitle && project {
        "LUT 3D\0*.cube\0"
    } else if subtitle {
        "SubRip\0*.srt\0"
    } else if project {
        "Proyecto de Estudio\0*.pulso\0"
    } else if save {
        "MP4\0*.mp4\0"
    } else {
        "Vídeo, foto y audio\0*.png;*.jpg;*.jpeg;*.bmp;*.webp;*.mp4;*.mkv;*.webm;*.mov;*.wav;*.flac;*.mp3;*.m4a;*.aac;*.ogg;*.opus\0Fotos\0*.png;*.jpg;*.jpeg;*.bmp;*.webp\0Vídeo\0*.mp4;*.mkv;*.webm;*.mov\0Audio\0*.wav;*.flac;*.mp3;*.m4a;*.aac;*.ogg;*.opus\0"
    });
    let ext = wide(if subtitle && project {
        "cube"
    } else if subtitle {
        "srt"
    } else if project {
        "pulso"
    } else {
        "mp4"
    });
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrInitialDir: initial.as_ref().map_or(null(), |d| d.as_ptr()),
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
    slider: bool,
    px_ms: f64,
    origin: u64,
    playhead: u64,
    handle: Handle,
}
enum Done {
    Dropped(Vec<Clip>),
    Clip(Clip),
    Saved,
    Played,
    Alignment(usize, Option<u64>),
    Transcript(Vec<booki_estudio::notes::Caption>),
    Speech(
        Result<Vec<booki_estudio::notes::Caption>, &'static str>,
        u64,
        u64,
    ),
    Project(Export, Vec<Clip>, Notes),
    Lut(booki_estudio::color::Color),
    Written,
    Usage(String),
    Cleared,
}
struct Revision {
    clips: Vec<Clip>,
    notes: Notes,
    selected: usize,
    at: u64,
    media_scroll: usize,
    scroll: usize,
}
struct Editor {
    renderer: Option<Renderer>,
    density: f32,
    restore: Option<WINDOWPLACEMENT>,
    software: bool,
    exe: PathBuf,
    format: Export,
    clips: Vec<Clip>,
    notes: Notes,
    undo: Vec<Revision>,
    redo: Vec<Revision>,
    speech_cancel: Option<Arc<AtomicBool>>,
    job: Option<Receiver<io::Result<Done>>>,
    transform: Option<stage::Transform>,
    drag: Option<Drag>,
    media_scroll: usize,
    caption_scroll: usize,
    text_panel: bool,
    effects: bool,
    grade: grade::Grading,
    entry_drag: Option<inspector::EntryDrag>,
    solo: Option<u8>,
    mixer: mixer::Mixer,
    proxies: proxies::Proxies,
    focus_view: bool,
    zoom_drag: Option<u64>,
    scroll: usize,
    status: &'static str,
    selected: usize,
    span: u64,
    zoom: u64,
    snap: bool,
    library: Option<library::Library>,
    library_dir: Option<PathBuf>,
    layout: layout::Layout,
    resizing: u8,
    scrub: Option<u64>,
    input: Option<(HWND, Option<usize>)>,
    graph_open: bool,
    curve_drag: Option<(booki_estudio::timeline::Curve, bool)>,
    animation: bool,
    film: film::Film,
    fade: Fade,
    hover: Option<usize>,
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
        if self.mixer.drag.is_some()
            || self.grade.drag.is_some()
            || self.curve_drag.is_some()
            || self.transform.is_some()
            || self.drag.is_some()
            || self.auto == 0
            || !self.pending_save
            || self.clips.is_empty()
        {
            return true;
        }
        if storage::snapshot_document(self.format, &self.clips, &self.notes).is_err() {
            self.status = "Error de autoguardado. Guarda una copia con Ctrl+S.";
            return false;
        }
        self.pending_save = false;
        true
    }
    fn replace_project(&mut self, hwnd: HWND, path: PathBuf) {
        if self.dirty
            && unsafe {
                MessageBoxW(
                    hwnd,
                    wide("¿Reemplazar el montaje sin guardar una copia manual?").as_ptr(),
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
    fn load(&mut self, hwnd: HWND, path: PathBuf) {
        let exe = self.exe.clone();
        self.status = "Abriendo proyecto…";
        self.job(hwnd, move || {
            let (format, clips, notes) = load_document(&exe, &path)?;
            let _ = storage::remember(&path);
            Ok(Done::Project(format, clips, notes))
        });
    }
    fn checkpoint(&mut self) {
        if self.undo.len() == 60 {
            self.undo.remove(0);
        }
        self.undo.push(Revision {
            clips: self.clips.clone(),
            notes: self.notes.clone(),
            selected: self.selected,
            at: self.player.pos,
            media_scroll: self.media_scroll,
            scroll: self.scroll,
        });
        self.redo.clear();
        self.dirty = true;
        self.pending_save = true;
    }
    fn fit(&mut self) {
        self.solo = None;
        // Legacy documents and new imports each start on an independent track.
        let mut used: Vec<_> = self.clips.iter().filter_map(|c| c.track).collect();
        used.sort_unstable();
        used.dedup();
        let mut next = used.len() as u8;
        for c in &mut self.clips {
            c.track = Some(c.track.map_or_else(
                || {
                    next += 1;
                    next - 1
                },
                |t| used.binary_search(&t).unwrap() as u8,
            ));
        }
        let max = self.clips.iter().map(Clip::finish).max().unwrap_or(10000);
        self.span = (max + max / 8).max(1000);
        self.zoom = self.zoom.min(self.max_zoom());
        self.player.pos = self.player.pos.min(length(&self.clips));
        self.selected = self.selected.min(self.clips.len().saturating_sub(1));
        self.scroll = self.scroll.min(next.saturating_sub(1) as usize);
        self.media_scroll = self.media_scroll.min(self.clips.len().saturating_sub(1));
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
        let result = rx.try_recv();
        if matches!(result, Err(mpsc::TryRecvError::Empty)) {
            return;
        }
        let cancelled = self
            .speech_cancel
            .take()
            .is_some_and(|c| c.load(Ordering::Relaxed));
        match result {
            _ if cancelled => self.status = "Transcripción cancelada. Se conservan tus subtítulos.",
            Ok(Ok(Done::Dropped(clips))) => {
                self.checkpoint();
                self.player.pos = clips[0].at;
                self.clips.extend(clips);
                self.selected = self.clips.len() - 1;
                self.scroll = self
                    .clips
                    .len()
                    .saturating_sub(((self.height - self.top() - 30) / ROW).max(1) as usize);
                self.fit();
                self.seek(hwnd, self.player.pos, false);
                self.status = "Importación lista · Una capa por archivo en el cabezal.";
            }
            Ok(Ok(Done::Clip(clip))) => {
                self.checkpoint();
                self.selected = self.clips.len();
                let append = clip.track.is_some();
                let pos = clip.at;
                self.clips.push(clip);
                self.scroll = self
                    .clips
                    .len()
                    .saturating_sub(((self.height - self.top() - 30) / ROW).max(1) as usize);
                if append {
                    self.scroll = 0;
                }
                if append || pos > 0 {
                    self.player.pos = pos;
                }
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
            Ok(Ok(Done::Alignment(i, Some(at)))) => {
                let v = &self.clips[i];
                let delta = at as i64 - v.at as i64;
                let next = v.drag(Handle::Move, delta);
                if self.clips.iter().enumerate().any(|(k, c)| {
                    k != i && c.track == v.track && c.at < next.finish() && c.finish() > at
                }) {
                    self.status = "La posición coincide con otro clip en esta pista.";
                } else if delta == 0 {
                    self.status = "El audio ya está sincronizado."
                } else if unsafe {
                    MessageBoxW(
                        hwnd,
                        wide(&format!(
                            "¿Desplazar el audio {delta:+} ms para alinearlo con el vídeo?"
                        ))
                        .as_ptr(),
                        wide("Sincronizar por sonido").as_ptr(),
                        MB_YESNO,
                    )
                } == IDYES
                {
                    self.checkpoint();
                    self.clips[i] = next;
                    self.fit();
                    self.seek(hwnd, at, false);
                    self.status = "Audio alineado. Ctrl + Z deshace el ajuste.";
                } else {
                    self.status = "Se mantuvo el audio en su posición."
                }
            }
            Ok(Ok(Done::Alignment(_, None))) => {
                self.status = "No hay una coincidencia clara. Usa Ctrl y las flechas para ajustar."
            }
            Ok(Ok(Done::Cleared)) => self.status = "Caché seleccionada vaciada.",
            Ok(Ok(Done::Lut(color))) => {
                self.checkpoint();
                self.notes.grade.color = color;
                self.grade.compare = false;
                self.status = "LUT aplicada. El proyecto guardará una copia compacta de la tabla."
            }
            Ok(Ok(Done::Written)) => {
                self.dirty = false;
                self.status =
                    "Proyecto guardado. Puede incluir rutas locales. Conserva los originales.";
            }
            Ok(Ok(Done::Project(format, clips, notes))) => {
                self.grade = Default::default();
                self.notes = notes;
                self.clips = clips;
                self.proxies = Default::default();
                self.mixer = Default::default();
                self.zoom = 1;
                self.format = format;
                self.undo.clear();
                self.redo.clear();
                self.player = Default::default();
                self.media_scroll = 0;
                self.scroll = 0;
                self.selected = 0;
                self.fit();
                self.dirty = false;
                self.pending_save = false;
                self.seek(hwnd, 0, false);
            }
            Ok(Ok(Done::Speech(Ok(lines), a, b))) => self.review_speech(hwnd, lines, a, b),
            Ok(Ok(Done::Speech(Err(reason), _, _))) => self.status = reason,
            Ok(Ok(Done::Transcript(captions))) => {
                self.checkpoint();
                self.notes.captions = captions;
                self.status = "Transcripción local lista. Revisa los subtítulos antes de exportar.";
            }
            Ok(Ok(Done::Played)) => self.status = "Prueba finalizada. No se guardó el audio.",
            Ok(Ok(Done::Saved)) => {
                self.status = if self.notes.captions.is_empty() || self.notes.burn {
                    "Copia exportada. El proyecto sigue abierto."
                } else {
                    "MP4 exportado. Guarda los subtítulos aparte como SRT."
                };
            }
            _ => self.status = "No se pudo completar. Revisa el archivo y el espacio disponible.",
        }
        self.job = None;
        unsafe {
            KillTimer(hwnd, 1);
        }
    }
    fn action(&mut self, hwnd: HWND, id: usize) {
        if self.mixer.drag.is_some()
            || self.grade.drag.is_some()
            || self.curve_drag.is_some()
            || self.transform.is_some()
            || self.job.is_some()
            || self.drag.is_some()
            || self.scrub.is_some()
        {
            return;
        }
        if id == 98 {
            return self.color_dialog(hwnd);
        }
        if id == 99 || id == 96 {
            return self.chroma(hwnd, id == 96);
        }
        if id == 97 {
            self.proxies.panel = true;
            return;
        }
        if id == 3100 {
            self.mixer.open = !self.mixer.open;
            self.grade.open = false;
            self.grade.compare = false;
            self.text_panel = false;
            self.animation = false;
            if self.mixer.open
                && !self.clips.get(self.selected).is_some_and(|v| v.audio)
                && let Some(i) = self.clips.iter().position(|v| v.audio)
            {
                self.selected = i;
            }
            self.schedule(hwnd);
            return;
        }
        if matches!(id, 3000..=3002 | 18 | 19 | 37) {
            self.mixer.open = false;
        }
        if id >= 3000 {
            self.grade_action(hwnd, id);
            return;
        }
        if id >= 200 {
            if let Some(line) = self.notes.captions.get(id - 200) {
                self.seek(hwnd, line.at, false);
            }
            return;
        }
        if id >= 100 {
            let index = id - 100;
            let Some(clip) = self.clips.get(index) else {
                return;
            };
            self.selected = index;
            self.scroll = self.scroll.min(clip.track.unwrap_or(0) as usize);
            if !(clip.at..clip.finish()).contains(&self.player.pos) {
                self.seek(hwnd, clip.at, false);
            }
            return;
        }
        match id {
            65..=93 => {
                self.adjust(hwnd, id);
                return;
            }
            63 => {
                self.fullscreen(hwnd);
                return;
            }
            64 => {
                self.layout.preview = match self.layout.preview {
                    0 => 60,
                    60 => 30,
                    30 => 24,
                    _ => 0,
                };
                self.save_layout();
                if self.player.playing {
                    self.seek(hwnd, self.player.pos, true);
                }
                return;
            }
            61 => {
                self.focus_view = !self.focus_view;
                if self.focus_view && !self.player.playing && !self.clips.is_empty() {
                    self.seek(hwnd, self.player.pos, false);
                }
                self.hover = None;
                return;
            }
            18 | 19 => {
                self.grade.open = false;
                self.grade.compare = false;
                self.text_panel = id == 19;
                if self.text_panel {
                    self.caption_scroll = self
                        .notes
                        .captions
                        .partition_point(|s| s.end <= self.player.pos)
                        .min(self.notes.captions.len().saturating_sub(1));
                }
                return;
            }
            28 => {
                self.speech(hwnd);
                return;
            }
            26 => {
                self.edit_text(hwnd);
                return;
            }
            27 => {
                if !self.notes.captions.is_empty() {
                    self.checkpoint();
                    self.notes.burn = !self.notes.burn;
                }
                return;
            }
            17 => {
                self.layout.list = !self.layout.list;
                self.media_scroll = 0;
                self.save_layout();
                return;
            }
            10 => {
                self.snap = !self.snap;
                self.status = if self.snap {
                    "Imán activo. Los bordes se ajustan al cursor y a otras capas."
                } else {
                    "Movimiento libre"
                };
                return;
            }
            11..=13 => {
                self.zoom = match id {
                    11 => (self.zoom / 2).max(1),
                    12 => (self.zoom * 2).min(self.max_zoom()),
                    _ => 1,
                };
                self.schedule(hwnd);
                return;
            }
            _ => {}
        }
        let playing = self.player.playing;
        self.player.pause(hwnd);
        match id {
            30..=59 => self.tools(hwnd, id),
            8 | 9 => {
                let index = self
                    .notes
                    .frame(self.player.pos)
                    .saturating_add_signed(if id == 8 { -1 } else { 1 });
                self.seek(hwnd, self.notes.time(index), false);
            }
            16 => {
                self.library = Some(library::Library::start(
                    hwnd,
                    self.exe.clone(),
                    self.library_dir.clone(),
                ));
            }
            14 => {
                let paths = storage::projects();
                if paths.is_empty() {
                    self.status = "Los proyectos abiertos o guardados aparecerán aquí.";
                    return;
                }
                let item = unsafe {
                    let menu = CreatePopupMenu();
                    for (idx, path) in paths.iter().enumerate() {
                        let name = path
                            .file_name()
                            .unwrap_or_default()
                            .to_string_lossy()
                            .replace('&', "&&");
                        AppendMenuW(menu, MF_STRING, idx + 1, wide(&name).as_ptr());
                    }
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                    AppendMenuW(
                        menu,
                        MF_STRING,
                        50,
                        wide("Olvidar la lista sin borrar proyectos").as_ptr(),
                    );
                    let mut point = POINT { x: 458, y: 48 };
                    ClientToScreen(hwnd, &mut point);
                    let result =
                        TrackPopupMenu(menu, TPM_RETURNCMD, point.x, point.y, 0, hwnd, null());
                    DestroyMenu(menu);
                    result
                };
                if item == 50 {
                    self.status = if storage::forget().is_ok() {
                        "Lista vaciada. Se conservan los proyectos."
                    } else {
                        "No se pudo vaciar la lista."
                    }
                } else if item > 0
                    && let Some(path) = paths.get(item as usize - 1)
                {
                    self.replace_project(hwnd, path.clone())
                }
            }
            15 => {
                if let Some(folder) = storage::root()
                    .map(|d| d.join("recovery"))
                    .filter(|d| d.is_dir())
                {
                    if let Some(path) = choose_at(hwnd, false, true, Some(folder)) {
                        self.replace_project(hwnd, path);
                    }
                } else {
                    self.status = "Todavía no hay autoguardados locales."
                }
            }
            20..=24 if self.selected < self.clips.len() => {
                self.checkpoint();
                let c = &mut self.clips[self.selected];
                match id {
                    20 => c.gain = c.gain.saturating_sub(5),
                    21 => c.gain = (c.gain + 5).min(200),
                    22 => c.denoise = !c.denoise,
                    23 => c.voice = !c.voice,
                    _ => c.inset = !c.inset,
                }
                self.seek(hwnd, self.player.pos, false);
            }
            25 if self.selected < self.clips.len() => self.menu(hwnd, self.selected),
            4 => {
                if let Some(path) = choose(hwnd, false, true) {
                    self.replace_project(hwnd, path);
                }
            }
            5 if !self.clips.is_empty() => {
                if let Some(path) = choose(hwnd, true, true) {
                    if path.exists() {
                        self.status = "Elige un nombre nuevo para conservar la versión anterior.";
                        return;
                    }
                    let (format, clips, notes) =
                        (self.format, self.clips.clone(), self.notes.clone());
                    self.job(hwnd, move || {
                        save_document(&path, format, &clips, &notes)?;
                        let _ = storage::remember(&path);
                        Ok(Done::Written)
                    });
                }
            }
            6 => {
                if playing {
                    let last = (length(&self.clips) * self.notes.fps())
                        .div_ceil(1000)
                        .saturating_sub(1);
                    let frame = self.notes.frame(self.player.pos).min(last);
                    self.seek(hwnd, self.notes.time(frame), false);
                } else {
                    self.seek(hwnd, self.player.pos, true)
                }
            }
            7 => self.job(hwnd, || storage::report().map(Done::Usage)),
            0 => {
                if self.clips.len() >= MAX {
                    self.status = "Límite de 48 fragmentos.";
                    return;
                }
                if let Some(path) = choose(hwnd, false, false) {
                    self.status = "Leyendo archivo y forma de onda…";
                    let exe = self.exe.clone();
                    let at = self.player.pos;
                    let inset = self.clips.iter().any(|c| c.video && c.solid.is_none());
                    self.job(hwnd, move || {
                        let mut c = Clip::open(&exe, &path, inset)?;
                        if !c.video {
                            c.at = at.min(86_400_000);
                        }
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
                    to.push(Revision {
                        clips: std::mem::replace(&mut self.clips, prev.clips),
                        notes: std::mem::replace(&mut self.notes, prev.notes),
                        selected: std::mem::replace(&mut self.selected, prev.selected),
                        at: std::mem::replace(&mut self.player.pos, prev.at),
                        media_scroll: std::mem::replace(&mut self.media_scroll, prev.media_scroll),
                        scroll: std::mem::replace(&mut self.scroll, prev.scroll),
                    });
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
                    let notes = self.notes.clone();
                    let (exe, clips, format) = (self.exe.clone(), self.clips.clone(), self.format);
                    self.job(hwnd, move || {
                        render_document(&exe, &path, format, &clips, &notes).map(|_| Done::Saved)
                    });
                }
            }
            _ => {}
        }
    }
    fn seek_fraction(&mut self, hwnd: HWND, x: i32) {
        let r = self.transport_bar();
        let ms =
            (x - r.left).max(0) as u64 * length(&self.clips) / (r.right - r.left).max(1) as u64;
        self.seek(hwnd, self.notes.time(self.notes.frame(ms)), false);
    }
    fn zoom_bar(&self) -> RECT {
        rect(self.width - 199, self.top() - 74, 64, 32)
    }
    fn move_zoom(&mut self, x: i32) {
        let t = f64::from((x - self.zoom_bar().left - 4).clamp(0, 56)) / 56.;
        self.zoom = (self.max_zoom() as f64).powf(t).round() as u64;
    }
    fn max_zoom(&self) -> u64 {
        (self.span * 80 * self.notes.fps())
            .div_ceil((self.width - LEFT - 24).max(100) as u64 * 1000)
            .max(1)
    }
    fn scale(&self) -> f64 {
        f64::from((self.width - LEFT - 24).max(1)) * self.zoom as f64 / self.span as f64
    }
    fn origin(&self) -> u64 {
        if let Some(drag) = &self.drag {
            return drag.origin;
        }
        if let Some(origin) = self.scrub {
            return origin;
        }
        let visible = self.span / self.zoom;
        self.player
            .pos
            .saturating_sub(visible / 2)
            .min(self.span - visible)
    }
    fn px(&self, time: u64) -> i32 {
        LEFT + ((time as f64 - self.origin() as f64) * self.scale()).round() as i32
    }
    fn bounds(&self, c: &Clip) -> (i32, i32) {
        let px = |ms| self.px(ms);
        (px(c.at), px(c.finish()).max(px(c.at) + 8))
    }
    fn down(&mut self, hwnd: HWND, x: i32, y: i32, right: bool) {
        if self.mixer.drag.is_some()
            || self.grade.drag.is_some()
            || self.curve_drag.is_some()
            || self.transform.is_some()
            || self.job.is_some()
            || self.drag.is_some()
            || self.scrub.is_some()
        {
            return;
        }
        let top = self.top();
        if self.mixer.open && (54..top - 146).contains(&y) {
            self.mixer_click(hwnd, x, y, right);
            return;
        }
        if right
            && self.grade.open
            && let Some(id @ 3020..=3031) = self.hit(x, y)
        {
            self.reset_grade(hwnd, id - 3020);
            return;
        }
        if !right {
            if inside(self.transport_bar(), x, y) {
                self.seek_fraction(hwnd, x);
                return;
            }
            if inside(self.zoom_bar(), x, y) {
                self.zoom_drag = Some(self.zoom);
                self.move_zoom(x);
                unsafe {
                    SetCapture(hwnd);
                }
                return;
            }
            let (_, panel, delta) = self.columns();
            if !self.text_panel
                && !self.grade.open
                && !self.detail_only()
                && inside(rect(panel, 201, 180 + delta, 11), x, y)
                && let Some(clip) = self.clips.get(self.selected)
                && clip.audio
                && !(clip.video && self.animation)
            {
                self.player.pause(hwnd);
                self.drag = Some(Drag {
                    index: self.selected,
                    clip: clip.clone(),
                    x: panel,
                    y,
                    handle: Handle::Volume,
                    origin: self.origin(),
                    playhead: self.player.pos,
                    slider: true,
                    px_ms: 1.,
                });
                self.moved(x, y);
                unsafe {
                    SetCapture(hwnd);
                }
                return;
            }
            if let Some(id) = self.hit(x, y).filter(|id| !matches!(id, 94 | 95)) {
                if (78..=81).contains(&id) {
                    self.entry_drag = Some(inspector::EntryDrag {
                        id,
                        from: (x, y),
                        pointer: None,
                    });
                    unsafe {
                        SetCapture(hwnd);
                    }
                    return;
                }
                if (3020..=3031).contains(&id) {
                    self.grade_down(hwnd, id, x);
                    return;
                }
                self.action(hwnd, id);
                return;
            }
            if !self.text_panel
                && !self.grade.open
                && !self.detail_only()
                && (self.grab_curve(hwnd, x, y) || self.grab(hwnd, x, y))
            {
                return;
            }
            if (62..top - 83).contains(&y)
                && ((x - 220 - self.side()).abs() < 5
                    || (x - self.width + 220 + self.side()).abs() < 5)
            {
                self.resizing = if x < self.width / 2 { 2 } else { 3 };
                unsafe {
                    SetCapture(hwnd);
                }
                return;
            }
            if (top - 85..top - 79).contains(&y) {
                self.resizing = 1;
                unsafe {
                    SetCapture(hwnd);
                }
                return;
            }
            if (top - 34..top).contains(&y) && x >= LEFT {
                self.start_scrub(hwnd, x);
                return;
            }
        }
        if y < top || y >= self.height - 30 {
            return;
        }
        let track = self.scroll + ((y - top) / ROW) as usize;
        if !right && self.track_button(hwnd, x, y, track) {
            return;
        }
        let Some((i, c)) = self.clips.iter().enumerate().find(|(_, c)| {
            let (a, b) = self.bounds(c);
            c.track == Some(track as u8) && (x < LEFT || (a..b).contains(&x))
        }) else {
            return;
        };
        self.player.pause(hwnd);
        self.selected = i;
        self.status = if c.video {
            "Arrastra el fragmento para moverlo o usa los bordes para recortar."
        } else {
            "Arrastra la onda para ajustar el volumen o la parte superior para mover el audio."
        };
        let (a, b) = self.bounds(c);
        if right {
            self.menu(hwnd, i);
            return;
        }
        if x < LEFT || x < a || x > b {
            return;
        }
        let handle = if x - a < 7 {
            Handle::Left
        } else if b - x < 7 {
            Handle::Right
        } else if c.audio && (y - top) % ROW >= 25 {
            Handle::Volume
        } else {
            Handle::Move
        };
        if self.stride() == 1
            && c.video
            && matches!(handle, Handle::Move)
            && unsafe { GetKeyState(16) } >= 0
        {
            self.start_scrub(hwnd, x);
            return;
        }
        self.drag = Some(Drag {
            index: i,
            clip: c.clone(),
            handle,
            x,
            y,
            origin: self.origin(),
            playhead: self.player.pos,
            slider: false,
            px_ms: self.scale(),
        });
        unsafe {
            SetCapture(hwnd);
        }
    }
    fn moved(&mut self, x: i32, y: i32) {
        if let Some(d) = &self.drag {
            let delta = if d.slider {
                i64::from((x - d.x) * 200 / (180 + self.side())) - i64::from(d.clip.gain)
            } else if matches!(d.handle, Handle::Volume) {
                i64::from(d.y - y) * 3
            } else {
                let raw = (f64::from(x - d.x) / d.px_ms).round() as i64;
                let edge = if matches!(d.handle, Handle::Right) {
                    d.clip.finish()
                } else {
                    d.clip.at
                };
                if !d.clip.video && d.clip.audio {
                    raw
                } else if raw == 0 {
                    0
                } else {
                    self.notes
                        .time(self.notes.frame(edge.saturating_add_signed(raw)))
                        as i64
                        - edge as i64
                }
            };
            let mut next = d.clip.drag(d.handle, delta);
            if self.snap && unsafe { GetKeyState(18) } >= 0 && !matches!(d.handle, Handle::Volume) {
                let mut best = 7. / d.px_ms;
                let mut correction = 0;
                let edges = [next.at, next.finish()];
                let handles = match d.handle {
                    Handle::Move => &edges[..],
                    Handle::Left => &edges[..1],
                    _ => &edges[1..],
                };
                for mark in [0, d.playhead]
                    .into_iter()
                    .chain(self.notes.marks.iter().copied())
                    .chain(
                        self.clips
                            .iter()
                            .enumerate()
                            .filter(|(i, _)| *i != d.index)
                            .flat_map(|(_, c)| [c.at, c.finish()]),
                    )
                {
                    for edge in handles {
                        let distance = mark.abs_diff(*edge) as f64;
                        if distance < best {
                            best = distance;
                            correction = mark as i64 - *edge as i64;
                        }
                    }
                }
                next = next.drag(d.handle, correction);
            }
            if matches!(d.handle, Handle::Move) {
                let track = (self.scroll as i32 + (y - self.top()).div_euclid(ROW))
                    .clamp(0, (MAX - 1) as i32) as u8;
                if next.track != Some(track)
                    && next.audio
                    && let Some(other) = self
                        .clips
                        .iter()
                        .find(|c| c.audio && c.track == Some(track))
                {
                    next.mix.pan = other.mix.pan;
                    next.mix.level = other.mix.level;
                    next.muted = other.muted;
                }
                next.track = Some(track);
            }
            if self.clips.iter().enumerate().any(|(i, c)| {
                i != d.index
                    && c.track == next.track
                    && c.at < next.finish()
                    && c.finish() > next.at
            }) {
                self.status = "Hay otro fragmento aquí. Busca un hueco o una pista libre.";
                return;
            }
            if next.video && next != self.clips[d.index] && !matches!(d.handle, Handle::Volume) {
                self.player.pos = match d.handle {
                    Handle::Left => next.at,
                    Handle::Right => self
                        .notes
                        .time(self.notes.frame(next.finish()).saturating_sub(1))
                        .max(next.at),
                    _ => d.playhead.min(length(&self.clips).saturating_sub(1)),
                };
                self.player.drag_dirty = true;
            }
            self.clips[d.index] = next;
        }
    }
    fn up(&mut self, hwnd: HWND) {
        if let Some(d) = self.drag.take() {
            if d.clip != self.clips[d.index] {
                let next = std::mem::replace(&mut self.clips[d.index], d.clip);
                let position = std::mem::replace(&mut self.player.pos, d.playhead);
                self.checkpoint();
                self.player.pos = position;
                self.clips[d.index] = next;
                self.fit();
                self.seek(hwnd, self.player.pos, false);
            } else if matches!(d.handle, Handle::Left | Handle::Right) && d.clip.video {
                self.seek(hwnd, d.playhead, false);
            } else if matches!(d.handle, Handle::Move) && d.x >= LEFT {
                let at = self.origin() + ((d.x - LEFT) as f64 / self.scale()) as u64;
                self.seek(hwnd, self.notes.time(self.notes.frame(at)), false);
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
                if !c.video && self.clips.iter().any(|t| t.audio && t.video) {
                    item(10, "Sincronizar con el sonido del vídeo", false)
                }
                item(9, "Escuchar esta capa · 4 s", false);
                item(2, "Reducir ruido de fondo", c.denoise);
                item(3, "Mejorar voz", c.voice);
                item(4, "Restablecer volumen", false);
            }
            if c.video {
                item(5, "Superponer en una esquina", c.inset);
            }
            if c.track.unwrap_or(0) > 0 {
                item(6, "Mover la pista hacia arriba en la lista", false);
            }
            if self.clips.iter().any(|other| other.track > c.track) {
                item(7, "Mover la pista hacia abajo en la lista", false);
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
        if choice == 10
            && let Some(guide) = self
                .clips
                .iter()
                .filter(|t| t.video && t.audio)
                .min_by_key(|v| v.at.abs_diff(c.at))
        {
            let (exe, video, voice) = (self.exe.clone(), guide.clone(), c.clone());
            self.status = "Buscando coincidencias en los primeros 30 segundos…";
            self.job(hwnd, move || {
                booki_estudio::timeline::align_audio(&exe, &video, &voice)
                    .map(|at| Done::Alignment(i, at))
            });
            return;
        }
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
            6 | 7 => {
                let track = c.track.unwrap_or(0);
                let target = if choice == 6 { track - 1 } else { track + 1 };
                for other in &mut self.clips {
                    if other.track == Some(track) {
                        other.track = Some(target)
                    } else if other.track == Some(target) {
                        other.track = Some(track)
                    }
                }
            }
            8 => {
                self.clips.remove(i);
            }
            _ => {}
        }
        self.fit();
        self.seek(hwnd, self.player.pos, false);
    }
    fn paint(&mut self, hwnd: HWND) {
        unsafe {
            let mut ps = PAINTSTRUCT::default();
            BeginPaint(hwnd, &mut ps);
            let mut r = RECT::default();
            GetClientRect(hwnd, &mut r);
            self.density = monitor::scale(r.right, r.bottom, GetDpiForWindow(hwnd));
            self.width = self.logical(r.right);
            self.height = self.logical(r.bottom);
            self.zoom = self.zoom.min(self.max_zoom());
            if r.right > 0 && r.bottom > 0 {
                let mut last = None;
                for attempt in 0..2 {
                    let result = self
                        .renderer
                        .take()
                        .map(Ok)
                        .unwrap_or_else(|| Renderer::new(hwnd, self.software))
                        .and_then(|mut renderer| {
                            renderer.scaled(r.right, r.bottom, self.density, |c| self.draw(c))?;
                            Ok(renderer)
                        });
                    match result {
                        Ok(renderer) => {
                            self.player.presented();
                            self.renderer = Some(renderer);
                            last = None;
                            break;
                        }
                        Err(e) => {
                            last = Some(e);
                            if attempt == 0 {
                                self.software = true;
                            }
                        }
                    }
                }
                if let Some(err) = last {
                    #[cfg(test)]
                    eprintln!("Direct2D error {err:?}");
                    let _ = err;
                    SetWindowTextW(hwnd, wide("Estudio · Direct2D no disponible").as_ptr());
                }
            }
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
    if !matches!(
        msg,
        WM_PAINT | WM_ERASEBKGND | player::TICK | WM_NCHITTEST | WM_SETCURSOR | WM_GETMINMAXINFO
    ) && let Some(renderer) = &ui.renderer
    {
        renderer.fresh.set(false);
    }
    let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
    let (x, y) = if msg == WM_MOUSEWHEEL {
        (x, y)
    } else {
        (ui.logical(x), ui.logical(y))
    };
    match msg {
        WM_DPICHANGED if l != 0 && ui.restore.is_none() => {
            unsafe {
                let r = *(l as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
            ui.schedule(hwnd);
        }
        WM_GETMINMAXINFO if l != 0 => {
            unsafe {
                if cfg!(test) && ui.restore.is_some() {
                    (*(l as *mut MINMAXINFO)).ptMaxTrackSize = POINT { x: 4096, y: 2160 };
                }
                (*(l as *mut MINMAXINFO)).ptMinTrackSize = POINT { x: 1120, y: 635 };
            }
            return true;
        }
        WM_ERASEBKGND => return true,
        WM_PAINT => {
            ui.paint(hwnd);
            return true;
        }
        WM_DROPFILES => ui.drop_files(hwnd, w as _),
        WM_SIZE => ui.schedule(hwnd),
        WM_KEYDOWN if w == 27 && ui.speech_cancel.is_some() => {
            if let Some(cancel) = &ui.speech_cancel {
                cancel.store(true, Ordering::Relaxed);
                ui.status = "Cancelando. Se descartará la respuesta en curso.";
            }
        }
        WM_KEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEWHEEL
            if ui.speech_cancel.is_some() =>
        {
            return true;
        }
        WM_TIMER if w == 9 => ui.check_copies(hwnd),
        WM_KEYDOWN if ui.proxies.panel => {
            if w == 27 {
                ui.proxies.panel = false
            }
        }
        WM_LBUTTONDOWN if ui.proxies.panel => ui.proxy_click(hwnd, x, y),
        WM_RBUTTONUP | WM_MOUSEWHEEL | WM_MOUSEMOVE if ui.proxies.panel => return true,
        WM_MOUSEMOVE if ui.mixer.drag.is_some() => ui.move_mix(x, y, false),
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE if ui.mixer.drag.is_some() => {
            ui.end_mix(hwnd, msg == WM_LBUTTONUP)
        }
        WM_KEYDOWN | WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_RBUTTONUP if ui.mixer.drag.is_some() => {
            if msg == WM_KEYDOWN && w == 27 {
                ui.end_mix(hwnd, false)
            }
        }
        WM_MOUSEMOVE if ui.entry_drag.is_some() => {
            if let Some(drag) = ui.entry_drag.as_mut()
                && (drag.pointer.is_some() || (x - drag.from.0).abs() + (y - drag.from.1).abs() > 6)
            {
                drag.pointer = Some((x, y))
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_CANCELMODE if ui.entry_drag.is_some() => {
            ui.release_entry(hwnd, x, y, msg == WM_LBUTTONUP)
        }
        WM_KEYDOWN | WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_RBUTTONUP if ui.entry_drag.is_some() => {
            if msg == WM_KEYDOWN && w == 27 {
                ui.release_entry(hwnd, x, y, false)
            }
        }
        WM_TIMER if w == 8 => {
            if let Some(lib) = &mut ui.library {
                lib.poll(hwnd);
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED
            if ui.library.as_ref().is_some_and(|l| l.anchor.is_some()) =>
        {
            ui.drop_take(hwnd, x, y, msg == WM_LBUTTONUP)
        }
        WM_KEYDOWN | WM_CHAR | WM_MOUSEWHEEL | WM_LBUTTONDOWN
            if ui.library.as_ref().is_some_and(|l| l.anchor.is_some()) =>
        {
            if msg == WM_KEYDOWN && w == 27 {
                ui.drop_take(hwnd, 0, 0, false)
            }
        }
        WM_MOUSEMOVE if ui.library.is_some() => {
            if let Some(lib) = &mut ui.library {
                if let Some((a, b)) = lib.anchor
                    && (lib.drag.is_some() || (x - a).abs() + (y - b).abs() > 8)
                {
                    lib.drag = Some((x, y));
                } else {
                    let next = lib.hit(ui.width, ui.height, x, y);
                    if next.is_some() {
                        unsafe {
                            SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                        }
                    }
                    if next == lib.hot {
                        return true;
                    }
                    lib.hot = next;
                }
            }
        }
        WM_LBUTTONDOWN if ui.library.is_some() => ui.browse(hwnd, x, y),
        WM_KEYDOWN if ui.library.is_some() => ui.library_key(hwnd, w),
        WM_MOUSEWHEEL if ui.library.is_some() => {
            ui.library_key(hwnd, if (w >> 16) as i16 > 0 { 33 } else { 34 })
        }
        WM_CHAR if ui.library.is_some() => {
            if let (Some(lib), Some(ch)) = (&mut ui.library, char::from_u32(w as u32)) {
                lib.input(hwnd, ch);
            }
        }
        WM_RBUTTONUP if ui.library.is_some() => return true,
        WM_MOUSEMOVE if ui.grade.drag.is_some() => ui.move_grade(x),
        WM_LBUTTONUP | WM_CAPTURECHANGED if ui.grade.drag.is_some() => {
            ui.end_grade(hwnd, msg == WM_LBUTTONUP)
        }
        WM_KEYDOWN | WM_LBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEWHEEL if ui.grade.drag.is_some() => {
            if msg == WM_KEYDOWN && w == 27 {
                ui.end_grade(hwnd, false)
            }
        }
        WM_KEYDOWN
            if w == 65
                && !ui.focus_view
                && l & (1 << 30) == 0
                && unsafe { GetKeyState(17) } >= 0 =>
        {
            ui.action(hwnd, 3100)
        }
        WM_KEYDOWN if w == 27 && ui.mixer.open && !ui.focus_view => ui.action(hwnd, 3100),
        WM_KEYDOWN
            if w == 67
                && !ui.focus_view
                && l & (1 << 30) == 0
                && unsafe { GetKeyState(17) } >= 0 =>
        {
            ui.action(hwnd, 3001)
        }
        WM_LBUTTONDOWN | WM_RBUTTONUP | WM_MOUSEWHEEL if ui.zoom_drag.is_some() => return true,
        WM_KEYDOWN
            if w == 70
                && ui.scrub.is_none()
                && ui.resizing == 0
                && ui.input.is_none()
                && l & (1 << 30) == 0
                && unsafe { GetKeyState(17) } >= 0 =>
        {
            ui.action(hwnd, 61)
        }
        WM_KEYDOWN if w == 122 && l & (1 << 30) == 0 => ui.action(hwnd, 63),
        WM_KEYDOWN
            if w == 27 && !ui.focus_view && ui.restore.is_some() && ui.zoom_drag.is_none() =>
        {
            ui.action(hwnd, 63)
        }
        WM_KEYDOWN if ui.focus_view && w == 27 => ui.action(hwnd, 61),
        WM_KEYDOWN if ui.focus_view && !matches!(w, 32 | 37 | 39) => return true,
        WM_LBUTTONDOWN if ui.focus_view => {
            if inside(ui.transport_bar(), x, y) {
                ui.seek_fraction(hwnd, x);
            } else {
                ui.action(hwnd, ui.focus_action(x, y).unwrap_or(6));
            }
        }
        WM_MOUSEMOVE if ui.focus_view => {
            let next = ui.focus_action(x, y);
            if next == ui.hover {
                return true;
            }
            ui.hover = next;
        }
        WM_RBUTTONUP | WM_MOUSEWHEEL if ui.focus_view => return true,
        WM_LBUTTONDOWN | WM_RBUTTONUP if ui.input.is_some() => ui.finish_text(hwnd, true),
        WM_LBUTTONDOWN | WM_RBUTTONUP => ui.down(hwnd, x, y, msg == WM_RBUTTONUP),
        WM_MOUSEMOVE if ui.zoom_drag.is_some() => ui.move_zoom(x),
        WM_LBUTTONUP | WM_CAPTURECHANGED | WM_KEYDOWN if ui.zoom_drag.is_some() => {
            if msg == WM_KEYDOWN && w != 27 {
                return true;
            }
            if let Some(old) = ui.zoom_drag.take()
                && msg != WM_LBUTTONUP
            {
                ui.zoom = old;
            }
            unsafe {
                ReleaseCapture();
            }
            ui.schedule(hwnd);
        }
        WM_MOUSEMOVE if ui.curve_drag.is_some() => ui.move_curve(y),
        WM_LBUTTONUP | WM_CAPTURECHANGED if ui.curve_drag.is_some() => {
            ui.end_curve(hwnd, msg == WM_LBUTTONUP)
        }
        WM_KEYDOWN if ui.curve_drag.is_some() => {
            if w == 27 {
                ui.end_curve(hwnd, false);
            }
        }
        WM_MOUSEMOVE if ui.transform.is_some() => {
            ui.transform_move(x, y);
            ui.drag_preview(hwnd);
        }
        WM_TIMER if w == 7 => {
            ui.drag_preview(hwnd);
            return true;
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED if ui.transform.is_some() => {
            ui.release_transform(hwnd, msg == WM_LBUTTONUP)
        }
        WM_KEYDOWN if ui.transform.is_some() => {
            if w == 27 {
                ui.release_transform(hwnd, false);
            }
        }
        WM_MOUSEMOVE if ui.scrub.is_some() => ui.scrub_to(hwnd, x),
        WM_TIMER if w == 6 => ui.fade.tick(hwnd),
        WM_LBUTTONUP | WM_CAPTURECHANGED if ui.scrub.is_some() => {
            if msg == WM_LBUTTONUP {
                ui.scrub_to(hwnd, x);
            }
            ui.scrub = None;
            unsafe {
                KillTimer(hwnd, 7);
                ReleaseCapture();
            }
            ui.seek(hwnd, ui.player.pos, false);
        }
        WM_MOUSEMOVE if ui.resizing == 1 => {
            ui.layout.split = (y + 82).clamp(370, (ui.height - 108).max(370)) - ui.base_top();
        }
        WM_MOUSEMOVE if ui.resizing > 1 => {
            ui.layout.manual_width = true;
            ui.layout.side = (if ui.resizing == 2 {
                x - 220
            } else {
                ui.width - x - 220
            })
            .clamp(0, 300);
        }
        WM_MOUSEMOVE if ui.drag.is_none() => {
            let next = ui.hit(x, y);
            let (_, panel, d) = ui.columns();
            if ui.animation
                && !ui.text_panel
                && !ui.detail_only()
                && !ui.graph_open
                && (panel + 63 + d..panel + 117 + d).contains(&x)
                && (154..282).contains(&y)
            {
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                }
            }
            if (ui.top() - 85..ui.top() - 79).contains(&y) {
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZENS));
                }
            }
            if (62..ui.top() - 83).contains(&y)
                && ((x - 220 - ui.side()).abs() < 5 || (x - ui.width + 220 + ui.side()).abs() < 5)
            {
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
                }
            }
            if next.is_some() {
                unsafe {
                    SetCursor(LoadCursorW(null_mut(), IDC_HAND));
                }
            }
            if ui.hover == next {
                return true;
            }
            ui.hover = next;
            if matches!(next, Some(78..=81)) {
                ui.fade.preview(hwnd)
            } else if next.is_some() {
                ui.fade.start(hwnd);
            }
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED if ui.resizing != 0 => {
            ui.resizing = 0;
            ui.save_layout();
            ui.schedule(hwnd);
            unsafe {
                ReleaseCapture();
            }
        }
        WM_MOUSEMOVE if ui.drag.is_some() => {
            ui.moved(x, y);
            if ui.player.drag_dirty {
                ui.drag_preview(hwnd);
            }
        }
        WM_KEYDOWN if ui.drag.is_some() && w == 27 => {
            let drag = ui.drag.take().unwrap();
            ui.clips[drag.index] = drag.clip;
            unsafe {
                ReleaseCapture();
            }
            ui.seek(hwnd, drag.playhead, false);
        }
        WM_LBUTTONUP | WM_CAPTURECHANGED => ui.up(hwnd),
        WM_MOUSEWHEEL if w & 8 != 0 => ui.action(hwnd, if (w >> 16) as i16 > 0 { 12 } else { 11 }),
        WM_MOUSEWHEEL if ui.drag.is_none() => {
            ui.schedule(hwnd);
            let mut pt = POINT { x, y };
            unsafe {
                ScreenToClient(hwnd, &mut pt);
                pt.x = ui.logical(pt.x);
                pt.y = ui.logical(pt.y);
            }
            let (m, _, d) = ui.columns();
            let media = (m..m + 180 + d).contains(&pt.x) && pt.y < ui.top() - 80;
            if media && ui.text_panel {
                let last = ui.notes.captions.len().saturating_sub(1);
                ui.caption_scroll = ui
                    .caption_scroll
                    .saturating_add_signed(if (w >> 16) as i16 > 0 { -1 } else { 1 })
                    .min(last);
                unsafe {
                    InvalidateRect(hwnd, null(), 0);
                }
                return true;
            }
            let last = if media {
                ui.clips.len().saturating_sub(1)
            } else {
                ui.clips.iter().filter_map(|c| c.track).max().unwrap_or(0) as usize
            };
            let offset = if media {
                &mut ui.media_scroll
            } else {
                &mut ui.scroll
            };
            *offset = if (w >> 16) as i16 > 0 {
                offset.saturating_sub(1)
            } else {
                (*offset + 1).min(last)
            };
        }
        WM_KEYDOWN if unsafe { GetKeyState(17) } < 0 => match w {
            37 | 39 => ui.nudge(hwnd, if w == 37 { -1 } else { 1 }),
            84 => ui.edit_text(hwnd),
            66 => ui.action(hwnd, 32),
            81 => ui.action(hwnd, 56),
            69 => ui.action(hwnd, 57),
            68 if unsafe { GetKeyState(16) } < 0 => ui.action(hwnd, 55),
            68 => ui.action(hwnd, 33),
            90 => ui.action(hwnd, 1),
            89 => ui.action(hwnd, 2),
            79 => ui.action(hwnd, 4),
            83 => ui.action(hwnd, 5),
            73 => ui.action(hwnd, 0),
            _ => return false,
        },
        WM_KEYDOWN if matches!(w, 37 | 39 | 46 | 77 | 219 | 221) => ui.action(
            hwnd,
            match w {
                37 => 8,
                39 => 9,
                77 => 36,
                219 => 50,
                221 => 51,
                _ => {
                    if unsafe { GetKeyState(16) } < 0 {
                        35
                    } else {
                        34
                    }
                }
            },
        ),
        WM_TIMER if w == 4 => ui.frames(hwnd),
        WM_KEYDOWN if w == 32 && l & (1 << 30) == 0 => ui.action(hwnd, 6),
        player::TICK if !ui.player.playing => return true,
        player::TICK | WM_TIMER if msg == player::TICK || w == 2 => {
            ui.player.received();
            let before = (
                ui.player.frame_index(),
                ui.player.playing,
                ui.status,
                ui.player.current.is_some(),
            );
            ui.tick(hwnd);
            if (before.1 != ui.player.playing
                || before.2 != ui.status
                || before.3 != ui.player.current.is_some())
                && let Some(renderer) = &ui.renderer
            {
                renderer.fresh.set(false);
            }
            if ui.transform.is_none()
                && ui.drag.is_none()
                && ui.scrub.is_none()
                && before
                    == (
                        ui.player.frame_index(),
                        ui.player.playing,
                        ui.status,
                        ui.player.current.is_some(),
                    )
            {
                return true;
            }
        }
        WM_TIMER if w == 3 => {
            if ui.drag.is_none() {
                ui.autosave();
            }
        }
        WM_TIMER => ui.poll(hwnd),
        WM_CLOSE => {
            ui.finish_text(hwnd, true);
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
        renderer: None,
        density: 1.,
        restore: None,
        software: false,
        exe,
        format,
        clips: vec![],
        undo: vec![],
        redo: vec![],
        speech_cancel: None,
        job: None,
        transform: None,
        drag: None,
        media_scroll: 0,
        caption_scroll: 0,
        text_panel: false,
        effects: false,
        grade: Default::default(),
        entry_drag: None,
        solo: None,
        mixer: Default::default(),
        proxies: Default::default(),
        focus_view: false,
        zoom_drag: None,
        scroll: 0,
        selected: 0,
        width: 1000,
        height: 640,
        span: 10000,
        zoom: 1,
        snap: true,
        library: None,
        library_dir: std::env::var_os("PULSO_LIBRARY").map(PathBuf::from),
        layout: layout::Layout::load(),
        resizing: 0,
        scrub: None,
        input: None,
        graph_open: false,
        curve_drag: None,
        animation: false,
        film: Default::default(),
        notes: Default::default(),
        fade: Default::default(),
        hover: None,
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
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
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
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | WS_MAXIMIZE,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            1280,
            820,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error());
        }
        windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1);
        APP.with(|state| {
            let mut state = state.borrow_mut();
            let ui = state.as_mut().unwrap();
            let takes = std::env::var("PULSO_SHOW_TAKES").as_deref() == Ok("1");
            if takes {
                ui.action(hwnd, 16);
            }
            if ui.auto > 0 {
                SetTimer(hwnd, 3, ui.auto * 1000, None);
                if !takes
                    && let Some(path) = storage::recent()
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
            if message.message == WM_KEYDOWN
                && matches!(message.wParam, 13 | 27)
                && APP.with(|state| {
                    let mut guard = state.borrow_mut();
                    let Some(ui) = guard.as_mut() else {
                        return false;
                    };
                    if ui.input.is_some() {
                        ui.finish_text(hwnd, message.wParam == 13);
                        true
                    } else {
                        false
                    }
                })
            {
                continue;
            }
            TranslateMessage(&message);
            DispatchMessageW(&message);
        }
    }
    Ok(())
}

#[cfg(test)]
mod pictures {
    use super::*;
    pub(super) fn png(name: &str, w: i32, h: i32, bytes: &[u8]) {
        use std::io::Write;
        use std::process::{Command, Stdio};
        assert_eq!(bytes.len(), (w * h * 4) as usize);
        let mut process = Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-y",
                "-f",
                "rawvideo",
                "-pix_fmt",
                "bgra",
                "-s",
                &format!("{w}x{h}"),
                "-i",
                "pipe:0",
                "-frames:v",
                "1",
                "-pix_fmt",
                "rgb24",
            ])
            .arg(std::env::temp_dir().join(name))
            .stdin(Stdio::piped())
            .spawn()
            .unwrap();
        process.stdin.take().unwrap().write_all(bytes).unwrap();
        assert!(process.wait().unwrap().success());
    }
    fn screenshot(name: &str, w: i32, h: i32, draw: impl FnOnce(Canvas)) {
        let mut gpu = Renderer::new(null_mut(), true).unwrap();
        gpu.paint(w, h, draw).unwrap();
        png(name, w, h, &gpu.pixels().unwrap());
    }
    include!("../../tests/scenery.rs");
    include!("../../tests/precision.rs");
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
        let video = dir.join("Ruta del sol.mp4");
        let raw = dir.join("frame.bgra");
        std::fs::write(&raw, landscape(1280, 720)).unwrap();
        assert!(
            std::process::Command::new(&exe)
                .args([
                    "-v",
                    "error",
                    "-stream_loop",
                    "-1",
                    "-f",
                    "rawvideo",
                    "-pix_fmt",
                    "bgra",
                    "-s",
                    "1280x720",
                    "-r",
                    "60",
                    "-i",
                    raw.to_str().unwrap(),
                    "-f",
                    "lavfi",
                    "-i",
                    "sine=duration=8:frequency=440",
                    "-vf",
                    "scale=1408:792,crop=1280:720:60+56*sin(t):36,format=yuv420p",
                    "-t",
                    "8",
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
        inset.at = 3600;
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
        ui.width = 1280;
        ui.height = 800;
        ui.player.pos = 2600;
        ui.player.current = Some(preview(&ui.exe, ui.format, &ui.clips, 2600).unwrap());
        ui.status = "Pausa    ·    Espacio para reproducir";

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
        let strips = |ui: &mut Editor| {
            ui.schedule(hwnd);
            ui.frames(hwnd);
            let wait = std::time::Instant::now();
            while ui.film.pending.is_some() {
                assert!(wait.elapsed().as_secs() < 30);
                std::thread::sleep(std::time::Duration::from_millis(40));
                ui.frames(hwnd);
            }
            assert!(!ui.film.strips.is_empty());
        };
        ui.notes.marks = vec![1500, 5200];
        // Show and exercise two pieces of the same track in the overview.
        let original = ui.clips.clone();
        let (left, right) = ui.clips[0].split(4000).unwrap();
        ui.clips[0] = left;
        ui.clips.push(right);
        strips(&mut ui);
        screenshot("estudio.png", ui.width, ui.height, |dc| ui.draw(dc));
        ui.clips = original;
        let session = dir.join("Ensayo 2026-04-10");
        std::fs::create_dir(&session).unwrap();
        for i in 1..=6 {
            let name = if i <= 3 { "Ruta del sol" } else { "Horizonte" };
            let filter = [
                "scale=480:270",
                "hflip,hue=h=-30,scale=480:270",
                "crop=704:396,hue=h=22,scale=480:270",
                "hue=s=0,scale=480:270",
                "hflip,crop=640:360,hue=h=-65,scale=480:270",
                "hue=h=35,scale=480:270",
            ][i - 1];
            assert!(
                std::process::Command::new(&ui.exe)
                    .args(["-v", "error", "-i"])
                    .arg(&video)
                    .args(["-vf", filter, "-t", &i.to_string(), "-r", "24", "-an"])
                    .arg(session.join(format!("{name} · 2026-04-10 17-0{i} · Toma {i:03}.mp4")))
                    .status()
                    .unwrap()
                    .success()
            );
        }
        ui.library_dir = Some(dir.clone());
        ui.down(hwnd, ui.width - 180, 183, false);
        assert_eq!(ui.clips[1].gain, 75);
        ui.down(hwnd, ui.width - 38, 183, false);
        assert_eq!(ui.clips[1].gain, 80);
        ui.down(hwnd, ui.width - 113, 206, false);
        ui.up(hwnd);
        assert_eq!(ui.clips[1].gain, 100);
        ui.action(hwnd, 1);
        assert_eq!(ui.clips[1].gain, 80);
        ui.down(hwnd, 260, ui.top() - 62, false);
        assert!(!ui.snap);
        ui.down(hwnd, 260, ui.top() - 62, false);
        assert!(ui.snap);
        ui.down(hwnd, ui.width - 118, ui.top() - 62, false);
        assert_eq!(ui.zoom, 2);
        ui.down(hwnd, ui.width - 60, ui.top() - 62, false);
        assert_eq!(ui.zoom, 1);
        ui.down(hwnd, LEFT, ui.top() - 20, false);
        ui.scrub = None;
        unsafe {
            ReleaseCapture();
        }
        ui.action(hwnd, 6);
        let start = std::time::Instant::now();
        while ui.player.pos < 2200 {
            assert!(start.elapsed().as_secs() < 30 && ui.player.playing);
            std::thread::sleep(std::time::Duration::from_millis(32));
            ui.tick(hwnd);
        }
        ui.action(hwnd, 6);
        assert!(!ui.player.playing);
        ui.selected = 2;
        ui.format = Export::vertical(Resolution::FullHd);
        ui.player.pos = 4700;
        ui.player.current =
            Some(booki_estudio::timeline::still(&ui.exe, ui.format, &ui.clips, 4700).unwrap());
        ui.zoom = 2;
        ui.layout.split = 50;
        strips(&mut ui);
        screenshot("vertical.png", ui.width, ui.height, |dc| ui.draw(dc));
        ui.selected = 0;
        ui.animation = true;
        ui.format = Export {
            aspect: Aspect::Landscape,
            frame: Frame::FitColor,
            resolution: Resolution::FullHd,
        };
        ui.layout.split = 0;
        ui.action(hwnd, 52);
        assert!(ui.notes.sixty);
        ui.layout.swapped = true;
        ui.layout.side = 32;
        ui.player.pos = 2600;
        ui.tools(hwnd, 40);
        ui.player.pos = 2800;
        ui.tools(hwnd, 41);
        ui.tools(hwnd, 41);
        ui.tools(hwnd, 53);
        ui.tools(hwnd, 44);
        assert_eq!(ui.clips[0].keys.len(), 2);
        ui.player.pause(hwnd);
        ui.action(hwnd, 38);
        assert_eq!(ui.stride(), 1);
        ui.player.current = Some(
            booki_estudio::timeline::still(&ui.exe, ui.format, &ui.clips, ui.player.pos).unwrap(),
        );
        ui.status = "Flechas para avanzar o retroceder un fotograma";
        strips(&mut ui);
        screenshot("detalle.png", ui.width, ui.height, |dc| ui.draw(dc));
        ui.tools(hwnd, 54);
        let (_, panel, _) = ui.columns();
        assert!(ui.grab_curve(hwnd, panel + 50, 235));
        ui.end_curve(hwnd, true);
        screenshot("curves.png", ui.width, ui.height, |dc| ui.draw(dc));
        ui.tools(hwnd, 54);
        let r = ui.screen();
        let x = (r.left + r.right) / 2;
        let y = (r.top + r.bottom) / 2;
        assert!(ui.grab(hwnd, x, y));
        ui.transform_move(x + 40, y);
        ui.release_transform(hwnd, true);
        assert!(ui.clips[0].key(2800).x > 2);
        ui.action(hwnd, 1);
        let before = ui.clips.len();
        ui.tools(hwnd, 32);
        assert_eq!(ui.clips.len(), before + 1);
        assert_eq!(ui.clips[0].track, ui.clips[1].track);
        ui.action(hwnd, 1);
        assert_eq!(ui.clips.len(), before);
        assert_eq!(ui.selected, 0);
        ui.tools(hwnd, 55);
        assert_eq!(ui.clips[before].at, 8000);
        ui.action(hwnd, 1);
        assert_eq!(ui.clips.len(), before);
        assert_eq!(ui.selected, 0);
        ui.player.pos = 2800;
        ui.tools(hwnd, 56);
        assert_eq!(ui.clips[0].at, 2800);
        ui.action(hwnd, 1);
        ui.tools(hwnd, 57);
        assert_eq!(ui.clips[0].finish(), 2800);
        ui.action(hwnd, 1);
        ui.player.pause(hwnd);
        unsafe {
            DestroyWindow(hwnd);
        }
        let tracks = precision_clips(&ui.exe, &dir);
        let mut photo = landscape(960, 540);
        for (i, pixel) in photo.as_chunks_mut::<4>().0.iter_mut().enumerate() {
            let x = (i % 960) as i32 - 480;
            let y = (i / 960) as i32 - 270;
            if x * x + y * y > 226 * 226 {
                *pixel = [0, 255, 0, 255];
            }
        }
        let photo_path = dir.join("Atardecer.png");
        png(photo_path.to_str().unwrap(), 960, 540, &photo);
        window_test::run(ui, tracks, [dir.join("Reloj 60.mp4"), photo_path]);
        // A cancelled preview may still have its MP4 open on Windows.
        for attempt in 0..=100 {
            match std::fs::remove_dir_all(&dir) {
                Ok(()) => break,
                Err(e) if matches!(e.raw_os_error(), Some(32 | 145)) && attempt < 100 => {
                    std::thread::sleep(std::time::Duration::from_millis(50));
                }
                Err(e) => panic!("fixture cleanup failed: {e}"),
            }
        }
    }
}
