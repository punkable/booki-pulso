//! Native private preview. The UI retains only the latest processed video frame
//! and two scalar peak levels. No unprocessed sensor buffer reaches the window.
#![allow(unsafe_op_in_unsafe_fn)]
use super::{Issue, Result, camera, direct, input, inventory};
use image::RgbImage;
use std::{
    ptr::{null, null_mut},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
    thread,
    time::{Duration, Instant},
};
use wasapi::Direction;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::*, Input::KeyboardAndMouse::EnableWindow, WindowsAndMessaging::*},
};

const WIDTH: i32 = 944;
const HEIGHT: i32 = 614;
const CAM: i32 = 101;
const EFFECT: i32 = 102;
const QUALITY: i32 = 103;
const GPU: i32 = 104;
const MIC: i32 = 105;
const ENGINE: i32 = 106;
const DEST: i32 = 107;
const VIDEO: i32 = 110;
const AUDIO: i32 = 111;
const REFRESH: i32 = 112;
const CABLE: i32 = 113;
const SHARE: i32 = 114;
const CAM_CONTROLS: [i32; 4] = [CAM, EFFECT, QUALITY, GPU];
const MIC_CONTROLS: [i32; 3] = [MIC, ENGINE, DEST];
const BG: u32 = 0x18191c;
const CARD: u32 = 0x25262a;
const INK: u32 = 0xf4f3f1;
const SUB: u32 = 0xbebec6;
const GOLD: u32 = 0xeeb479;
const MINT: u32 = 0x63d6ab;
type Devices = Vec<(String, String)>;
struct Sources {
    cameras: Devices,
    mics: Devices,
    outputs: Devices,
    cable: bool,
    extra: bool,
    route: Option<booki_pulse::cable::Route>,
}
impl Sources {
    fn read() -> Self {
        let inventory = wasapi::DeviceEnumerator::new()
            .ok()
            .and_then(|d| inventory::read(&d).ok());
        let route = inventory.map(|i| i.route());
        Self {
            cameras: camera::cameras().unwrap_or_default(),
            mics: input::devices(Direction::Capture).unwrap_or_default(),
            outputs: input::devices(Direction::Render).unwrap_or_default(),
            cable: route == Some(booki_pulse::cable::Route::Ready),
            extra: inventory.is_some_and(|i| i.extra == 1),
            route,
        }
    }
}
struct Picture {
    pixels: Vec<u8>,
    w: i32,
    h: i32,
    gpu: bool,
    updated: Instant,
    fps: u32,
}
impl Picture {
    fn new() -> Self {
        Self {
            pixels: vec![],
            w: 0,
            h: 0,
            gpu: false,
            updated: Instant::now(),
            fps: 0,
        }
    }
    fn update(&mut self, rgb: &RgbImage, gpu: bool) {
        self.w = rgb.width() as i32;
        self.h = rgb.height() as i32;
        self.pixels.resize((self.w * self.h * 4) as usize, 0);
        for (out, p) in self
            .pixels
            .as_chunks_mut::<4>()
            .0
            .iter_mut()
            .zip(rgb.pixels())
        {
            *out = [p[2], p[1], p[0], 255];
        }
        self.gpu = gpu;
        self.updated = Instant::now();
    }
}
struct Job {
    stop: Arc<AtomicBool>,
    task: Option<thread::JoinHandle<Result<()>>>,
}
impl Job {
    fn new(job: impl FnOnce(Arc<AtomicBool>) -> Result<()> + Send + 'static) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let cancel = stop.clone();
        Self {
            stop,
            task: Some(thread::spawn(move || job(cancel))),
        }
    }
    fn cancel(&self) {
        self.stop.store(true, Ordering::Release)
    }
}
impl Drop for Job {
    fn drop(&mut self) {
        self.cancel();
    }
}
struct Panel {
    hwnd: HWND,
    devices: Sources,
    frame: Arc<Mutex<Picture>>,
    meters: Arc<[AtomicU32; 2]>,
    levels: [u32; 2],
    cam: Option<Job>,
    obs: Option<super::obs::Output>,
    has_obs: bool,
    mic: Option<Job>,
    cam_note: String,
    mic_note: String,
    fixture: bool,
    regular: HFONT,
    bold: HFONT,
    title: HFONT,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn color(rgb: u32) -> u32 {
    rgb.swap_bytes() >> 8
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
unsafe fn block(dc: HDC, r: RECT, c: u32) {
    let brush = CreateSolidBrush(color(c));
    FillRect(dc, &r, brush);
    DeleteObject(brush);
}
unsafe fn text(dc: HDC, font: HFONT, s: &str, mut r: RECT, c: u32, align: u32) {
    let old = SelectObject(dc, font);
    SetTextColor(dc, color(c));
    SetBkMode(dc, TRANSPARENT as i32);
    DrawTextW(
        dc,
        wide(s).as_ptr(),
        -1,
        &mut r,
        align | DT_NOPREFIX | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS,
    );
    SelectObject(dc, old);
}
unsafe fn font(height: i32, weight: i32) -> HFONT {
    CreateFontW(
        -height,
        0,
        0,
        0,
        weight,
        0,
        0,
        0,
        1,
        0,
        0,
        5,
        0,
        wide("Segoe UI").as_ptr(),
    )
}
unsafe fn control(hwnd: HWND, id: i32) -> HWND {
    GetDlgItem(hwnd, id)
}
unsafe fn index(hwnd: HWND, id: i32) -> usize {
    SendMessageW(control(hwnd, id), CB_GETCURSEL, 0, 0) as usize
}
unsafe fn options(hwnd: HWND, id: i32, labels: &[&str], selected: usize) {
    let combo = control(hwnd, id);
    SendMessageW(combo, CB_RESETCONTENT, 0, 0);
    for label in labels {
        SendMessageW(combo, CB_ADDSTRING, 0, wide(label).as_ptr() as isize);
    }
    SendMessageW(combo, CB_SETCURSEL, selected, 0);
}
unsafe fn enable(hwnd: HWND, ids: &[i32], on: bool) {
    for id in ids {
        EnableWindow(control(hwnd, *id), on as i32);
    }
}
unsafe fn caption(hwnd: HWND, id: i32, label: &str) {
    SetWindowTextW(control(hwnd, id), wide(label).as_ptr());
}
unsafe fn confirm(hwnd: HWND, msg: &str) -> bool {
    MessageBoxW(
        hwnd,
        wide(msg).as_ptr(),
        wide("Pulse").as_ptr(),
        MB_OKCANCEL | MB_ICONINFORMATION | MB_DEFBUTTON2,
    ) == IDOK
}
fn error(e: Issue, cam: bool) -> String {
    match (e, cam) {
        (Issue::NotInstalled, true) => "Modelo no disponible. Revisa la conexión.",
        (Issue::NotInstalled, false) => "Este motor no está instalado. Prueba RNNoise.",
        (Issue::Model | Issue::Processing, true) => "Falló el efecto. Prueba Ligero y CPU.",
        (Issue::Model | Issue::Processing, false) => "Falló el filtro. Se silenció la salida.",
        (_, true) => "Revisa la cámara y los permisos de Windows.",
        (_, false) => "Revisa el micrófono, los permisos y la salida.",
    }
    .into()
}

impl Panel {
    unsafe fn new(hwnd: HWND, fixture: bool) -> Self {
        let mut p = Self {
            hwnd,
            devices: Sources {
                cameras: vec![],
                mics: vec![],
                outputs: vec![],
                cable: false,
                extra: false,
                route: None,
            },
            frame: Arc::new(Mutex::new(Picture::new())),
            meters: Arc::new([AtomicU32::new(0), AtomicU32::new(0)]),
            levels: [0, 0],
            cam: None,
            obs: None,
            has_obs: !fixture && super::obs::installed(),
            mic: None,
            fixture,
            cam_note: "Cámara apagada".into(),
            mic_note: "Micrófono apagado".into(),
            regular: font(15, 400),
            bold: font(16, 600),
            title: font(26, 700),
        };
        for (id, x, y, w, h, label) in [
            (CAM, 38, 113, 504, 260, "Cámara"),
            (EFFECT, 38, 465, 182, 180, "Fondo"),
            (QUALITY, 230, 465, 162, 180, "Modelo"),
            (GPU, 402, 465, 140, 180, "Procesamiento"),
            (MIC, 594, 145, 312, 260, "Micrófono"),
            (ENGINE, 594, 211, 312, 220, "Filtro"),
            (DEST, 594, 277, 312, 240, "Salida"),
            (VIDEO, 38, 528, 199, 40, "Encender cámara"),
            (SHARE, 252, 528, 290, 40, "Compartir · OBS Virtual Camera"),
            (AUDIO, 594, 458, 312, 40, "Probar micrófono"),
            (REFRESH, 739, 17, 183, 33, "Actualizar dispositivos"),
            (CABLE, 594, 532, 312, 36, "Dispositivos de sonido"),
        ] {
            let button = id >= VIDEO;
            let item = CreateWindowExW(
                0,
                wide(if button { "BUTTON" } else { "COMBOBOX" }).as_ptr(),
                wide(label).as_ptr(),
                WS_CHILD
                    | WS_VISIBLE
                    | WS_TABSTOP
                    | if button {
                        BS_OWNERDRAW as u32
                    } else {
                        (CBS_DROPDOWNLIST | CBS_OWNERDRAWFIXED | CBS_HASSTRINGS) as u32 | WS_VSCROLL
                    },
                x,
                y,
                w,
                h,
                hwnd,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            SendMessageW(item, WM_SETFONT, p.regular as usize, 1);
            if !button {
                SendMessageW(item, CB_SETITEMHEIGHT, usize::MAX, 25);
                SendMessageW(item, CB_SETITEMHEIGHT, 0, 26);
            }
        }
        options(
            hwnd,
            EFFECT,
            &["Difuso suave", "Difuso intenso", "Verde"],
            0,
        );
        options(hwnd, QUALITY, &["Ligero · 437 KiB", "MODNet · 25 MiB"], 0);
        options(hwnd, GPU, &["GPU auto", "Solo CPU"], 0);
        let mut filters = vec!["RNNoise · Ligero"];
        if cfg!(feature = "quality") {
            filters.extend(["DeepFilterNet3 · Suave", "DeepFilterNet3 · Intenso"]);
        }
        if super::root(super::Effect::Mic).is_ok() {
            filters.push("NVIDIA Audio Effects");
        }
        let profile = if cfg!(feature = "quality") {
            match direct::profile() {
                Ok("balanced") => 1,
                Ok("strong") => 2,
                _ => 0,
            }
        } else {
            0
        };
        options(hwnd, ENGINE, &filters, profile);
        ShowWindow(control(hwnd, SHARE), SW_HIDE);
        p.refresh();
        p
    }

    unsafe fn refresh(&mut self) {
        if self.cam.is_some() || self.mic.is_some() {
            return;
        }
        self.devices = if self.fixture {
            Sources {
                cameras: vec![("Imagen pública de prueba".into(), String::new())],
                mics: vec![("Señal de prueba".into(), String::new())],
                outputs: vec![],
                cable: false,
                extra: false,
                route: None,
            }
        } else {
            Sources::read()
        };
        let d = &self.devices;
        let hwnd = self.hwnd;
        let selected = std::env::var("BOOKI_PULSE_INPUT").unwrap_or_default();
        let mut preferred = d.mics.iter().position(|(_, id)| *id == selected);
        if !self.fixture
            && preferred.is_none()
            && matches!(selected.as_str(), "" | "communications")
        {
            preferred = wasapi::DeviceEnumerator::new()
                .ok()
                .and_then(|dev| input::selected(&dev).ok())
                .and_then(|mic| input::key(&mic).ok())
                .and_then(|k| d.mics.iter().position(|(_, id)| *id == k));
        }
        for (id, items, active) in [
            (CAM, &d.cameras, 0),
            (MIC, &d.mics, preferred.unwrap_or(usize::MAX)),
        ] {
            let labels: Vec<_> = items.iter().map(|(name, _)| name.as_str()).collect();
            if labels.is_empty() {
                options(hwnd, id, &["Sin dispositivo disponible"], 0);
            } else {
                options(hwnd, id, &labels, if self.fixture { 0 } else { active });
            }
        }
        let mut outputs = vec!["Solo medidores · privado".to_string()];
        outputs.extend(
            d.outputs
                .iter()
                .map(|(name, _)| format!("Escuchar · {name}")),
        );
        if d.cable {
            outputs.push("Compartir · VB-CABLE".into());
        }
        options(
            hwnd,
            DEST,
            &outputs.iter().map(String::as_str).collect::<Vec<_>>(),
            0,
        );
        caption(hwnd, AUDIO, "Probar micrófono");
        caption(
            hwnd,
            CABLE,
            if d.cable {
                "Organizar VB-CABLE"
            } else {
                "Configurar audio"
            },
        );
        enable(hwnd, &[VIDEO], !d.cameras.is_empty() && !self.fixture);
        enable(hwnd, &[AUDIO], !d.mics.is_empty() && !self.fixture);
    }
    unsafe fn end_share(&mut self) {
        self.obs = None;
        caption(self.hwnd, SHARE, "Compartir · OBS Virtual Camera");
    }
    unsafe fn toggle_share(&mut self) {
        if self.obs.is_some() {
            self.end_share();
            return;
        }
        if !self.has_obs
            || self.cam.is_none()
            || !confirm(
                self.hwnd,
                "Se compartirá la imagen con el efecto activo en OBS Virtual Camera. Otras aplicaciones de esta sesión podrán verla. El recorte puede mostrar partes del fondo. ¿Compartir vídeo?",
            )
        {
            return;
        }
        let slot = self.frame.lock().unwrap_or_else(|e| e.into_inner());
        if slot.pixels.is_empty() || slot.updated.elapsed() > Duration::from_millis(800) {
            return;
        }
        self.obs = super::obs::Output::start(slot.w, slot.h);
        drop(slot);
        if self.obs.is_some() {
            caption(self.hwnd, SHARE, "Dejar de compartir vídeo");
        } else {
            MessageBoxW(self.hwnd,wide("No se pudo iniciar la salida. Comprueba que OBS Virtual Camera esté instalada y no se esté emitiendo desde otra aplicación.").as_ptr(),wide("Pulse").as_ptr(),MB_ICONINFORMATION);
        }
    }
    unsafe fn toggle_camera(&mut self) {
        if let Some(job) = &self.cam {
            job.cancel();
            self.end_share();
            ShowWindow(control(self.hwnd, SHARE), SW_HIDE);
            self.cam_note = "Deteniendo…".into();
            self.frame = Arc::new(Mutex::new(Picture::new()));
            return;
        }
        let hwnd = self.hwnd;
        let Some((_, camera)) = self.devices.cameras.get(index(hwnd, CAM)) else {
            return;
        };
        let options = camera::Options {
            camera: camera.clone(),
            planar: index(hwnd, QUALITY) == 1,
            gpu: index(hwnd, GPU) == 0,
            blur: match index(hwnd, EFFECT) {
                0 => Some(2),
                1 => Some(5),
                _ => None,
            },
        };
        let picture = self.frame.clone();
        self.cam_note = "Preparando el modelo y la cámara…".into();
        enable(hwnd, &CAM_CONTROLS, false);
        enable(hwnd, &[REFRESH], false);
        SetTimer(hwnd, 1, 33, None);
        caption(hwnd, VIDEO, "Apagar cámara");
        self.cam = Some(Job::new(move |stop| {
            let mut frames = 0;
            let mut start = Instant::now();
            camera::run(
                options,
                || !stop.load(Ordering::Acquire),
                |rgb, gpu| {
                    let mut slot = picture.lock().unwrap_or_else(|e| e.into_inner());
                    slot.update(rgb, gpu);
                    frames += 1;
                    if start.elapsed() >= Duration::from_secs(1) {
                        slot.fps = (frames as f32 / start.elapsed().as_secs_f32()).round() as u32;
                        start = Instant::now();
                        frames = 0;
                    }
                },
            )
        }));
    }
    unsafe fn toggle_audio(&mut self) {
        if let Some(job) = &self.mic {
            job.cancel();
            self.mic_note = "Deteniendo…".into();
            return;
        }
        let hwnd = self.hwnd;
        let Some((_, mic)) = self.devices.mics.get(index(hwnd, MIC)) else {
            self.mic_note = "Elige una entrada de voz.".into();
            return;
        };
        let profile = match index(hwnd, ENGINE) {
            0 => "light",
            1 if cfg!(feature = "quality") => "balanced",
            2 if cfg!(feature = "quality") => "strong",
            _ => "nvidia",
        };
        let out = index(hwnd, DEST);
        let (sink, note) = if out == 0 {
            (direct::Sink::Meters, "Privado · Solo medidores")
        } else if let Some((_, id)) = self.devices.outputs.get(out - 1) {
            if !confirm(
                hwnd,
                "Se oirá tu voz filtrada en la salida elegida. Usa auriculares para evitar acoples. ¿Iniciar la escucha?",
            ) {
                return;
            }
            (
                direct::Sink::Listen(id.clone()),
                "Escucha activa · Volumen reducido",
            )
        } else if self.devices.cable && out == self.devices.outputs.len() + 1 {
            if !confirm(
                hwnd,
                "Todas las aplicaciones que escuchen CABLE Output recibirán tu voz filtrada. ¿Compartir?",
            ) {
                return;
            }
            (direct::Sink::Cable, "Compartiendo en CABLE Output")
        } else {
            return;
        };
        let opts = direct::Options {
            mic: mic.clone(),
            profile,
            sink,
        };
        enable(hwnd, &MIC_CONTROLS, false);
        enable(hwnd, &[REFRESH], false);
        SetTimer(hwnd, 1, 33, None);
        caption(hwnd, AUDIO, "Detener micrófono");
        self.mic_note = note.into();
        let meters = self.meters.clone();
        self.mic = Some(Job::new(move |stop| {
            direct::run(
                opts,
                || !stop.load(Ordering::Acquire),
                |a, b| {
                    for (m, v) in meters.iter().zip([a, b]) {
                        m.fetch_max((v.min(1.) * 32768.) as u32, Ordering::Relaxed);
                    }
                },
                || Ok(()),
            )
        }));
    }
    unsafe fn tick(&mut self) {
        for cam in [true, false] {
            let slot = if cam { &mut self.cam } else { &mut self.mic };
            if !slot
                .as_ref()
                .is_some_and(|j| j.task.as_ref().is_some_and(|t| t.is_finished()))
            {
                continue;
            }
            let mut job = slot.take().unwrap();
            let stopped = job.stop.load(Ordering::Acquire);
            let result = job
                .task
                .take()
                .unwrap()
                .join()
                .unwrap_or(Err(Issue::Processing));
            let msg = match result {
                Err(e) if !stopped => error(e, cam),
                _ if cam => "Cámara apagada".into(),
                _ => "Micrófono apagado".into(),
            };
            if cam {
                self.frame = Arc::new(Mutex::new(Picture::new()));
                self.cam_note = msg;
                self.end_share();
                ShowWindow(control(self.hwnd, SHARE), SW_HIDE);
                enable(self.hwnd, &CAM_CONTROLS, true);
                caption(self.hwnd, VIDEO, "Encender cámara");
            } else {
                self.mic_note = msg;
                self.levels = [0; 2];
                enable(self.hwnd, &MIC_CONTROLS, true);
                self.command(DEST);
            }
            enable(
                self.hwnd,
                &[REFRESH],
                self.cam.is_none() && self.mic.is_none(),
            );
            InvalidateRect(self.hwnd, null(), 0);
        }
        if self.mic.is_none() && self.cam.is_none() {
            KillTimer(self.hwnd, 1);
        }
        if self.mic.is_some() {
            for (level, meter) in self.levels.iter_mut().zip(self.meters.iter()) {
                *level = meter.swap(0, Ordering::Relaxed).max(*level * 7 / 8);
            }
            InvalidateRect(self.hwnd, &rect(585, 316, 330, 135), 0);
        }
        if self.cam.is_some() {
            if self.has_obs {
                let frame = self.frame.lock().unwrap_or_else(|e| e.into_inner());
                let valid = !frame.pixels.is_empty()
                    && frame.updated.elapsed() <= Duration::from_millis(800);
                let lost = self
                    .obs
                    .as_mut()
                    .is_some_and(|v| !valid || !v.send(&frame.pixels, frame.updated));
                drop(frame);
                if lost {
                    self.end_share();
                }
                let item = control(self.hwnd, SHARE);
                if (IsWindowVisible(item) != 0) != valid {
                    ShowWindow(item, if valid { SW_SHOWNA } else { SW_HIDE });
                }
            }
            InvalidateRect(self.hwnd, &rect(34, 151, 512, 277), 0);
        }
    }
}

impl Panel {
    unsafe fn draw(&self, dc: HDC) {
        block(dc, rect(0, 0, WIDTH, HEIGHT), BG);
        block(dc, rect(18, 67, 544, 520), CARD);
        block(dc, rect(574, 67, 352, 520), CARD);
        let t = |font, x, y, w, s: &str, c| text(dc, font, s, rect(x, y, w, 24), c, DT_LEFT);
        t(self.title, 23, 20, 105, "Pulse", GOLD);
        t(
            self.regular,
            108,
            21,
            535,
            if self.fixture {
                "Prueba de interfaz   /   Imagen pública y niveles de ejemplo"
            } else {
                "por Booki    /    Vista previa local"
            },
            SUB,
        );
        t(self.bold, 38, 80, 300, "Cámara", INK);
        let pic = self.frame.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = !pic.pixels.is_empty()
            && (self.fixture || pic.updated.elapsed() < Duration::from_millis(800));
        let r = rect(38, 154, 504, 270);
        block(dc, r, 0x101114);
        if fresh {
            let info = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: pic.w,
                    biHeight: -pic.h,
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    ..Default::default()
                },
                ..Default::default()
            };
            let scale = (504. / pic.w as f32).min(270. / pic.h as f32);
            let (w, h) = ((pic.w as f32 * scale) as i32, (pic.h as f32 * scale) as i32);
            SetStretchBltMode(dc, COLORONCOLOR);
            StretchDIBits(
                dc,
                38 + (504 - w) / 2,
                154 + (270 - h) / 2,
                w,
                h,
                0,
                0,
                pic.w,
                pic.h,
                pic.pixels.as_ptr().cast(),
                &info,
                DIB_RGB_COLORS,
                SRCCOPY,
            );
            let status = if self.fixture {
                "WinML · Prueba".into()
            } else {
                format!("{} · {} fps", if pic.gpu { "GPU" } else { "CPU" }, pic.fps)
            };
            block(dc, rect(47, 163, 156, 26), 0x151718);
            t(self.regular, 56, 164, 144, &status, MINT);
        } else {
            text(
                dc,
                self.bold,
                &self.cam_note,
                rect(42, 259, 496, 32),
                INK,
                DT_CENTER,
            );
            text(
                dc,
                self.regular,
                "Primer uso · Se descarga el modelo elegido.",
                rect(42, 291, 496, 25),
                SUB,
                DT_CENTER,
            );
        }
        drop(pic);
        t(self.regular, 38, 433, 180, "Fondo", SUB);
        t(self.regular, 230, 433, 160, "Modelo", SUB);
        t(self.regular, 402, 433, 142, "Procesamiento", SUB);
        t(
            self.regular,
            252,
            536,
            294,
            if self.has_obs {
                "Solo vista previa"
            } else {
                "Vista privada · Sin cámara virtual OBS"
            },
            SUB,
        );
        t(self.bold, 594, 80, 284, "Micrófono", INK);
        t(self.regular, 594, 113, 310, "Entrada de voz", SUB);
        t(self.regular, 594, 181, 310, "Reducción de ruido", SUB);
        t(
            self.regular,
            594,
            247,
            310,
            "Destino de la voz filtrada",
            SUB,
        );
        for (i, label) in ["Entrada", "Filtrada"].into_iter().enumerate() {
            let y = 323 + 46 * i as i32;
            let peak = self.levels[i];
            let db = 20. * (peak as f32 / 32768.).max(0.001).log10();
            let length = ((db + 60.) / 60. * 312.).round() as i32;
            t(self.regular, 594, y, 128, label, SUB);
            text(
                dc,
                self.regular,
                &if peak == 0 {
                    "— dBFS".into()
                } else {
                    format!("{db:.1} dBFS")
                },
                rect(765, y, 141, 24),
                INK,
                DT_RIGHT,
            );
            block(dc, rect(594, y + 27, 312, 6), 0x45474a);
            block(
                dc,
                rect(594, y + 27, length, 6),
                if peak > 32000 {
                    0xff735e
                } else if i == 0 {
                    GOLD
                } else {
                    MINT
                },
            );
        }
        t(
            self.regular,
            594,
            420,
            312,
            &self.mic_note,
            if self.mic.is_some() { MINT } else { SUB },
        );
        t(
            self.regular,
            594,
            504,
            316,
            if self.devices.cable {
                "En otras apps elige CABLE Output."
            } else {
                "VB-CABLE solo para compartir en otras apps."
            },
            SUB,
        );
    }

    unsafe fn command(&mut self, id: i32) {
        if self.fixture {
            return;
        }
        match id {
            VIDEO => self.toggle_camera(),
            SHARE => self.toggle_share(),
            AUDIO => self.toggle_audio(),
            REFRESH => self.refresh(),

            DEST => {
                let i = index(self.hwnd, DEST);
                caption(
                    self.hwnd,
                    AUDIO,
                    if i == 0 {
                        "Probar micrófono"
                    } else if i <= self.devices.outputs.len() {
                        "Escuchar voz"
                    } else {
                        "Compartir voz"
                    },
                );
            }
            _ => {}
        }
        InvalidateRect(self.hwnd, null(), 0);
    }
}
impl Drop for Panel {
    fn drop(&mut self) {
        unsafe {
            for font in [self.title, self.regular, self.bold] {
                DeleteObject(font);
            }
        }
    }
}
thread_local! {static UI:std::cell::RefCell<Option<Panel>>=const{std::cell::RefCell::new(None)};}
unsafe fn sound_menu(hwnd: HWND, route: Option<booki_pulse::cable::Route>, extra: bool) {
    use booki_pulse::cable::Route;
    let m = CreatePopupMenu();
    if m.is_null() {
        return;
    }
    let add = |id, label: &str| {
        AppendMenuW(
            m,
            if id == 0 { MF_DISABLED } else { MF_STRING },
            id,
            wide(label).as_ptr(),
        );
    };
    match route {
        Some(Route::Ready) => {
            add(1, "Micrófono para apps · CABLE Output → Pulse");
            add(2, "Envío a Pulse · CABLE Input → Pulse Link");
            if extra {
                add(3, "Opcional · CABLE In 16 Ch → No permitir");
            }
        }
        Some(Route::Default) => add(0, "Elige dispositivos físicos como predeterminados"),
        Some(Route::Absent) => add(0, "Para compartir la voz, activa VB-CABLE en Booki"),
        _ => add(0, "Revisa el audio antes de instalar otro cable"),
    }
    add(4, "Todos los dispositivos de sonido");
    let mut r = RECT::default();
    GetWindowRect(control(hwnd, CABLE), &mut r);
    let choice = TrackPopupMenu(
        m,
        TPM_RETURNCMD | TPM_NONOTIFY | TPM_BOTTOMALIGN,
        r.left,
        r.top,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(m);
    let mode = match choice {
        1 => "mic",
        2 => "send",
        3 => "extra",
        4 => "list",
        _ => return,
    };
    thread::spawn(move || {
        if inventory::settings(mode).is_err() && mode != "list" {
            let _ = inventory::settings("list");
        }
    });
}
unsafe extern "system" fn handler(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    match msg {
        WM_COMMAND if w == CABLE as usize => {
            let state = UI.with(|u| {
                u.try_borrow().ok().and_then(|ui| {
                    ui.as_ref()
                        .filter(|p| !p.fixture)
                        .map(|p| (p.devices.route, p.devices.extra))
                })
            });
            if let Some((route, extra)) = state {
                sound_menu(hwnd, route, extra);
            }
            0
        }
        WM_COMMAND => {
            if w >> 16 == 0 || ((w & 65535) as i32 == DEST && w >> 16 == CBN_SELCHANGE as usize) {
                UI.with(|u| {
                    if let Ok(mut ui) = u.try_borrow_mut()
                        && let Some(p) = ui.as_mut()
                    {
                        p.command((w & 65535) as i32);
                    }
                });
            }
            0
        }
        WM_TIMER => {
            UI.with(|u| {
                if let Ok(mut ui) = u.try_borrow_mut()
                    && let Some(p) = ui.as_mut()
                {
                    p.tick();
                }
            });
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            let mut ps = PAINTSTRUCT::default();
            let dc = BeginPaint(hwnd, &mut ps);
            UI.with(|u| {
                if let Ok(ui) = u.try_borrow()
                    && let Some(p) = ui.as_ref()
                {
                    let mem = CreateCompatibleDC(dc);
                    let bitmap = CreateCompatibleBitmap(dc, WIDTH, HEIGHT);
                    let prev = SelectObject(mem, bitmap);
                    p.draw(mem);
                    BitBlt(dc, 0, 0, WIDTH, HEIGHT, mem, 0, 0, SRCCOPY);
                    SelectObject(mem, prev);
                    DeleteObject(bitmap);
                    DeleteDC(mem);
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM if l != 0 => {
            let s = &*(l as *const DRAWITEMSTRUCT);
            if s.CtlType == ODT_COMBOBOX {
                let mut area = s.rcItem;
                let focused = s.itemState & ODS_SELECTED != 0;
                block(s.hDC, area, if focused { 0x47403b } else { 0x303136 });
                area.left += 7;
                area.right -= 4;
                let choice = if s.itemID == u32::MAX {
                    String::from("Elige un dispositivo…")
                } else {
                    let i = s.itemID as usize;
                    let len = SendMessageW(s.hwndItem, CB_GETLBTEXTLEN, i, 0);
                    if !(0..=1024).contains(&len) {
                        return 1;
                    }
                    let mut buf = vec![0u16; len as usize + 1];
                    SendMessageW(s.hwndItem, CB_GETLBTEXT, i, buf.as_mut_ptr() as isize);
                    String::from_utf16_lossy(&buf[..len as usize])
                };
                text(
                    s.hDC,
                    SendMessageW(s.hwndItem, WM_GETFONT, 0, 0) as HFONT,
                    &choice,
                    area,
                    if focused { GOLD } else { INK },
                    DT_LEFT,
                );
                return 1;
            }
            let mut buf = [0u16; 100];
            let count = GetWindowTextW(s.hwndItem, buf.as_mut_ptr(), 100) as usize;
            let name = String::from_utf16_lossy(&buf[..count]);
            let primary = matches!(s.CtlID as i32, VIDEO | AUDIO);
            let bg = if s.itemState & ODS_SELECTED != 0 {
                0x8a725c
            } else if primary {
                GOLD
            } else {
                0x38393f
            };
            let fg = if primary { 0x211c16 } else { INK };
            block(s.hDC, s.rcItem, bg);
            let f = font(15, 600);
            text(s.hDC, f, &name, s.rcItem, fg, DT_CENTER);
            DeleteObject(f);
            if s.itemState & ODS_FOCUS != 0 {
                DrawFocusRect(s.hDC, &s.rcItem);
            }
            1
        }
        WM_DESTROY => {
            KillTimer(hwnd, 1);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, w, l),
    }
}

#[cfg(test)]
unsafe fn screenshot(hwnd: HWND) -> Result<()> {
    let dc = GetDC(hwnd);
    let mem = CreateCompatibleDC(dc);
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: WIDTH,
            biHeight: -HEIGHT,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut data = null_mut();
    let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut data, null_mut(), 0);
    if bmp.is_null() || data.is_null() {
        return Err(Issue::Device);
    }
    let prev = SelectObject(mem, bmp);
    UI.with(|u| u.borrow().as_ref().unwrap().draw(mem));
    for id in [
        CAM, EFFECT, QUALITY, GPU, MIC, ENGINE, DEST, VIDEO, AUDIO, REFRESH, CABLE,
    ] {
        let button = control(hwnd, id);
        let mut pt = POINT::default();
        ClientToScreen(button, &mut pt);
        ScreenToClient(hwnd, &mut pt);
        let saved = SaveDC(mem);
        SetViewportOrgEx(mem, pt.x, pt.y, null_mut());
        SendMessageW(
            button,
            WM_PRINT,
            mem as usize,
            (PRF_CLIENT | PRF_NONCLIENT | PRF_ERASEBKGND | PRF_CHILDREN) as isize,
        );
        RestoreDC(mem, saved);
    }
    GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(data.cast::<u8>(), (WIDTH * HEIGHT * 4) as usize);
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    let result = image::save_buffer(
        "pulse-live.png",
        pixels,
        WIDTH as u32,
        HEIGHT as u32,
        image::ColorType::Rgba8,
    )
    .map_err(|_| Issue::Device);
    SelectObject(mem, prev);
    DeleteObject(bmp);
    DeleteDC(mem);
    ReleaseDC(hwnd, dc);
    result
}

pub fn open(fixture: bool) -> Result<()> {
    let _apt = camera::Apartment::enter()?;
    if fixture && std::env::var("RUNNER_ENVIRONMENT").as_deref() != Ok("github-hosted") {
        return Err(Issue::Usage);
    }
    unsafe {
        let name = wide("BookiPulseLive");
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(handler),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(Issue::Device);
        }
        let style = WS_CAPTION | WS_SYSMENU | WS_MINIMIZEBOX | WS_CLIPCHILDREN;
        let mut area = rect(0, 0, WIDTH, HEIGHT);
        AdjustWindowRect(&mut area, style, 0);
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            wide("Pulse · Booki").as_ptr(),
            style,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            area.right - area.left,
            area.bottom - area.top,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        if hwnd.is_null() {
            return Err(Issue::Device);
        }
        let panel = Panel::new(hwnd, fixture);
        #[cfg(test)]
        let mut panel = panel;
        #[cfg(test)]
        if fixture {
            use sha2::{Digest, Sha256};

            let bytes = std::fs::read("hopper.jpg").map_err(|_| Issue::Usage)?;
            if format!("{:x}", Sha256::digest(&bytes))
                != "a8ca6d734765703b09728ab47fe59f473d93ae3967fc24c7c0288c3c7adb7130"
            {
                return Err(Issue::Usage);
            }
            let rgb = image::load_from_memory(&bytes)
                .map_err(|_| Issue::Format)?
                .to_rgb8();
            for planar in [false, true] {
                let file = if planar {
                    super::models::MODNET
                } else {
                    super::models::SELFIE
                };
                println!(
                    "Verifying model {}",
                    if planar { "MODNet" } else { "Selfie" }
                );
                let mut engine = camera::Engine::new(file.load()?, planar, true, rgb.dimensions())?;
                for blur in [None, Some(2)] {
                    let (result, _) = engine.apply(&rgb, blur)?;
                    if result == &rgb {
                        return Err(Issue::Processing);
                    }
                    if !planar && blur.is_some() {
                        panel.frame.lock().unwrap().update(result, false);
                    }
                }
            }
            panel.levels = [8000, 2700];
        }
        UI.with(|u| *u.borrow_mut() = Some(panel));
        if fixture {
            #[cfg(test)]
            {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
                for id in [CAM, EFFECT, QUALITY, GPU, MIC, ENGINE, DEST] {
                    assert_eq!(index(hwnd, id), 0);
                }
                screenshot(hwnd)?;
            }
            DestroyWindow(hwnd);
        } else {
            ShowWindow(hwnd, SW_SHOW);

            let mut message = MSG::default();
            while GetMessageW(&mut message, null_mut(), 0, 0) > 0 {
                if IsDialogMessageW(hwnd, &message) == 0 {
                    TranslateMessage(&message);
                    DispatchMessageW(&message);
                }
            }
        }
        UI.with(|u| u.borrow_mut().take());
        Ok(())
    }
}

#[test]
#[ignore = "Windows runner only, verified public portrait, no hardware"]
fn hosted_panel() {
    open(true).expect("WinML and native preview");
}
