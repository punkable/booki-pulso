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

mod paint;
const WIDTH: i32 = 1000;
const HEIGHT: i32 = 676;
const CAM: i32 = 101;
const SOFT: i32 = 115;
const STRONG: i32 = 116;
const GREEN: i32 = 117;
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
const CAM_CONTROLS: [i32; 3] = [CAM, QUALITY, GPU];
const MIC_CONTROLS: [i32; 3] = [MIC, ENGINE, DEST];
const BG: u32 = 0x202020;
const CARD: u32 = 0x292929;
const INK: u32 = 0xf4f3f1;
const SUB: u32 = 0xbebec6;
const GOLD: u32 = 0xe5af7b;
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
    effect: Arc<AtomicU32>,
}
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}
fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
unsafe fn control(hwnd: HWND, id: i32) -> HWND {
    GetDlgItem(hwnd, id)
}
#[derive(Clone)]
struct Choice {
    items: Vec<String>,
    current: usize,
}
thread_local! {static CHOICES:std::cell::RefCell<std::collections::BTreeMap<i32,Choice>>=const{std::cell::RefCell::new(std::collections::BTreeMap::new())};}
fn index(_: HWND, id: i32) -> usize {
    CHOICES.with(|m| m.borrow().get(&id).map_or(usize::MAX, |c| c.current))
}
unsafe fn options(hwnd: HWND, id: i32, labels: &[&str], selected: usize) {
    CHOICES.with(|m| {
        m.borrow_mut().insert(
            id,
            Choice {
                items: labels.iter().map(|s| s.to_string()).collect(),
                current: selected,
            },
        )
    });
    caption(
        hwnd,
        id,
        labels
            .get(selected)
            .copied()
            .unwrap_or("Elige un dispositivo"),
    );
}
unsafe fn picker(hwnd: HWND, id: i32) {
    let Some(choice) = CHOICES.with(|m| m.borrow().get(&id).cloned()) else {
        return;
    };
    let menu = CreatePopupMenu();
    if menu.is_null() {
        return;
    }
    for (i, label) in choice.items.iter().enumerate() {
        AppendMenuW(
            menu,
            if choice.current == i {
                MF_CHECKED
            } else {
                MF_STRING
            },
            i + 1,
            wide(&label.replace('&', "&&")).as_ptr(),
        );
    }
    let mut r = RECT::default();
    GetWindowRect(control(hwnd, id), &mut r);
    let selected = TrackPopupMenu(
        menu,
        TPM_RETURNCMD | TPM_NONOTIFY,
        r.left,
        r.bottom,
        0,
        hwnd,
        null(),
    );
    DestroyMenu(menu);
    if selected > 0 {
        let i = selected as usize - 1;
        if let Some(label) = choice.items.get(i) {
            CHOICES.with(|m| {
                if let Some(c) = m.borrow_mut().get_mut(&id) {
                    c.current = i;
                }
            });
            caption(hwnd, id, label);
        }
    }
}
unsafe fn mark(hwnd: HWND, id: i32, on: bool) {
    let item = control(hwnd, id);
    SetWindowLongPtrW(item, GWLP_USERDATA, on as isize);
    InvalidateRect(item, null(), 0);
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

const BUTTONS: &[(i32, i32, i32, i32, i32, &str)] = &[
    (QUALITY, 266, 21, 192, 40, "Modelo"),
    (GPU, 466, 21, 156, 40, "Procesamiento"),
    (REFRESH, 824, 21, 152, 40, "Actualizar lista"),
    (CAM, 232, 101, 348, 40, "Cámara"),
    (SOFT, 44, 493, 176, 39, "Difuso suave"),
    (STRONG, 224, 493, 176, 39, "Difuso intenso"),
    (GREEN, 404, 493, 176, 39, "Fondo verde"),
    (VIDEO, 44, 551, 220, 45, "Encender cámara"),
    (SHARE, 274, 551, 306, 45, "Compartir · OBS Virtual Camera"),
    (MIC, 636, 154, 320, 40, "Micrófono"),
    (ENGINE, 636, 365, 320, 40, "Filtro de voz"),
    (DEST, 636, 444, 320, 40, "Salida de voz"),
    (AUDIO, 636, 551, 320, 45, "Probar micrófono"),
    (CABLE, 778, 628, 198, 38, "Configurar audio"),
];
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
            effect: Arc::new(AtomicU32::new(0)),
        };
        for &(id, x, y, w, h, label) in BUTTONS {
            let item = CreateWindowExW(
                0,
                wide("BUTTON").as_ptr(),
                wide(label).as_ptr(),
                WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_OWNERDRAW as u32,
                x,
                y,
                w,
                h,
                hwnd,
                id as HMENU,
                GetModuleHandleW(null()),
                null(),
            );
            if !item.is_null() {
                SetWindowLongPtrW(item, GWLP_USERDATA, (id == SOFT) as isize);
            }
        }
        options(
            hwnd,
            QUALITY,
            &["Fondo ligero · 437 KiB", "Más detalle · 25 MiB"],
            0,
        );
        options(hwnd, GPU, &["GPU automática", "Solo CPU"], 0);
        let mut filters = vec!["Ligera · RNNoise"];
        if cfg!(feature = "quality") {
            filters.extend(["Equilibrada · DeepFilterNet3", "Intensa · DeepFilterNet3"]);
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
        self.cam_note = "Cámara apagada".into();
        self.mic_note = "Micrófono apagado".into();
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
        let mut outputs = vec!["Solo niveles · privado".to_string()];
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
        if d.cameras.is_empty() {
            self.cam_note = "Conecta una cámara y actualiza la lista".into();
        }
        if d.mics.is_empty() {
            self.mic_note = "Conecta un micrófono y actualiza la lista.".into();
        }
        enable(hwnd, &[VIDEO], !d.cameras.is_empty());
        enable(hwnd, &[AUDIO], !d.mics.is_empty());
    }
    unsafe fn end_share(&mut self) {
        self.obs = None;
        InvalidateRect(self.hwnd, null(), 0);
        mark(self.hwnd, SHARE, false);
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
            mark(self.hwnd, SHARE, true);
            caption(self.hwnd, SHARE, "Dejar de compartir vídeo");
        } else {
            MessageBoxW(self.hwnd,wide("No se pudo iniciar la salida. Comprueba que OBS Virtual Camera esté instalada y no se esté emitiendo desde otra aplicación.").as_ptr(),wide("Pulse").as_ptr(),MB_ICONINFORMATION);
        }
    }
    unsafe fn active_controls(&self, camera: bool) {
        let (items, id, title) = if camera {
            (&CAM_CONTROLS, VIDEO, "Apagar cámara")
        } else {
            (&MIC_CONTROLS, AUDIO, "Detener micrófono")
        };
        enable(self.hwnd, items, false);
        enable(self.hwnd, &[REFRESH], false);
        mark(self.hwnd, id, true);
        caption(self.hwnd, id, title);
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
            effect: self.effect.clone(),
        };
        let picture = self.frame.clone();
        self.cam_note = "Preparando el modelo y la cámara…".into();
        self.active_controls(true);
        SetTimer(hwnd, 1, 33, None);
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
        self.active_controls(false);
        SetTimer(hwnd, 1, 33, None);
        self.mic_note = note.into();
        for meter in self.meters.iter() {
            meter.store(0, Ordering::Relaxed);
        }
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
                mark(self.hwnd, VIDEO, false);
                self.end_share();
                ShowWindow(control(self.hwnd, SHARE), SW_HIDE);
                enable(self.hwnd, &CAM_CONTROLS, true);
                caption(self.hwnd, VIDEO, "Encender cámara");
            } else {
                self.mic_note = msg;
                mark(self.hwnd, AUDIO, false);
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
            InvalidateRect(self.hwnd, &rect(630, 200, 330, 130), 0);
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
            InvalidateRect(self.hwnd, &rect(40, 150, 544, 310), 0);
        }
    }
}

impl Panel {
    unsafe fn draw(&self, dc: HDC) {
        let _ = paint::page(self, dc);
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
            SOFT | STRONG | GREEN => {
                self.effect.store((id - SOFT) as u32, Ordering::Release);
                for fx in [SOFT, STRONG, GREEN] {
                    mark(self.hwnd, fx, id == fx);
                }
            }

            DEST => {
                let i = index(self.hwnd, DEST);
                caption(
                    self.hwnd,
                    AUDIO,
                    if i == 0 {
                        "Probar micrófono"
                    } else if i <= self.devices.outputs.len() {
                        "Escuchar mi voz"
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
unsafe fn paint_item(dc: HDC, r: RECT, item: HWND, id: i32, state: u32) {
    let mut buf = [0u16; 210];
    let n = GetWindowTextW(item, buf.as_mut_ptr(), 210) as usize;
    let mut pt = POINT::default();
    let hot = GetCursorPos(&mut pt) != 0 && WindowFromPoint(pt) == item;
    paint::button(
        dc,
        r,
        id,
        &String::from_utf16_lossy(&buf[..n]),
        state,
        GetWindowLongPtrW(item, GWLP_USERDATA) != 0,
        hot,
    );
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
            if w >> 16 == 0 {
                let id = (w & 65535) as i32;
                if matches!(id, CAM | QUALITY | GPU | MIC | ENGINE | DEST) {
                    picker(hwnd, id);
                }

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
                    // Direct2D buffers the bound DC until EndDraw.
                    p.draw(dc);
                }
            });
            EndPaint(hwnd, &ps);
            0
        }
        WM_DRAWITEM if l != 0 => {
            let item = &*(l as *const DRAWITEMSTRUCT);
            paint_item(
                item.hDC,
                item.rcItem,
                item.hwndItem,
                item.CtlID as i32,
                item.itemState,
            );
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
unsafe fn screenshot(hwnd: HWND, name: &str) -> Result<()> {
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
    for &(id, x, y, w, h, _) in BUTTONS {
        let item = control(hwnd, id);
        if IsWindowVisible(item) != 0 {
            let disabled =
                windows_sys::Win32::UI::Input::KeyboardAndMouse::IsWindowEnabled(item) == 0;
            paint_item(
                mem,
                rect(x, y, w, h),
                item,
                id,
                if disabled { ODS_DISABLED } else { 0 },
            );
        }
    }
    GdiFlush();
    let pixels = std::slice::from_raw_parts_mut(data.cast::<u8>(), (WIDTH * HEIGHT * 4) as usize);
    for p in pixels.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
        p[3] = 255;
    }
    let result = image::save_buffer(
        name,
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
        // The native 48 px DIB from the same multi-size capybara icon as the dock.
        let brand = include_bytes!("../../../legacy/assets/brand/Pulso.ico");
        let entry = brand[6..]
            .as_chunks::<16>()
            .0
            .iter()
            .take(brand[4] as usize)
            .find(|entry| entry[0] == 48 && entry[1] == 48)
            .ok_or(Issue::Format)?;
        let start = u32::from_le_bytes(entry[12..16].try_into().unwrap()) as usize;
        let len = u32::from_le_bytes(entry[8..12].try_into().unwrap()) as usize;
        let mark = brand.get(start..start + len).ok_or(Issue::Format)?;
        let logo =
            CreateIconFromResourceEx(mark.as_ptr(), mark.len() as u32, 1, 0x30000, 48, 48, 0);
        let class = WNDCLASSW {
            hIcon: logo,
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
        let dark = 1i32;
        let _ = windows::Win32::Graphics::Dwm::DwmSetWindowAttribute(
            windows::Win32::Foundation::HWND(hwnd),
            windows::Win32::Graphics::Dwm::DWMWA_USE_IMMERSIVE_DARK_MODE,
            (&dark as *const i32).cast(),
            4,
        );
        let panel = Panel::new(hwnd, fixture);
        #[cfg(test)]
        let mut panel = if fixture {
            UI.with(|u| *u.borrow_mut() = Some(panel));
            ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            UpdateWindow(hwnd);
            screenshot(hwnd, "pulse-idle.png")?;
            UI.with(|u| u.borrow_mut().take().unwrap())
        } else {
            panel
        };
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
            // Avoid opening any devices. Exercise the same active controls as a real session.
            let sample = || Job {
                stop: Arc::new(AtomicBool::new(false)),
                task: None,
            };
            panel.cam = Some(sample());
            panel.mic = Some(sample());
            panel.active_controls(true);
            panel.active_controls(false);
            panel.mic_note = "Privado · Solo medidores".into();
            panel.levels = [8000, 2700];
        }
        UI.with(|u| *u.borrow_mut() = Some(panel));
        if fixture {
            #[cfg(test)]
            {
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                UpdateWindow(hwnd);
                for id in [CAM, QUALITY, GPU, MIC, ENGINE, DEST] {
                    assert_eq!(index(hwnd, id), 0);
                }
                screenshot(hwnd, "pulse-live.png")?;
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
