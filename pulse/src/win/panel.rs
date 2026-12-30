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
const CALLS: usize = 1;
const DEST: i32 = 107;
const VIDEO: i32 = 110;
const AUDIO: i32 = 111;
const REFRESH: i32 = 112;
const CABLE: i32 = 113;
const REMOVE: i32 = 118;
const SHARE: i32 = 114;
const RATE: i32 = 119;
const LIGHT: i32 = 120;
const CAM_CONTROLS: [i32; 4] = [CAM, QUALITY, GPU, RATE];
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
pub(super) struct Frames {
    pub(super) latest: Mutex<Picture>,
    pub(super) consent: AtomicBool,
    pub(super) listed: AtomicBool,
    pub(super) changed: std::sync::Condvar,
}
impl Frames {
    fn new() -> Self {
        Self {
            latest: Mutex::new(Picture::new()),
            consent: AtomicBool::new(false),
            listed: AtomicBool::new(false),
            changed: std::sync::Condvar::new(),
        }
    }
    fn swap(&self, back: &mut Picture) {
        {
            let mut slot = self.latest.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::swap(&mut *slot, back);
        }
        self.changed.notify_one();
    }
}
#[derive(Clone)]
pub(super) struct Picture {
    pub(super) pixels: Arc<Vec<u8>>,
    pub(super) w: i32,
    pub(super) h: i32,
    gpu: bool,
    pub(super) updated: Instant,
    fps: u32,
    nominal: u32,
}
impl Picture {
    fn new() -> Self {
        Self {
            pixels: Arc::default(),
            w: 0,
            h: 0,
            gpu: false,
            updated: Instant::now(),
            fps: 0,
            nominal: 0,
        }
    }
    fn update(&mut self, rgb: &RgbImage, gpu: bool, light: bool) {
        self.w = rgb.width() as i32;
        self.h = rgb.height() as i32;
        // Rotate two buffers in the common case. If a slow reader still
        // owns the older one, keep it immutable until that reader finishes.
        if Arc::get_mut(&mut self.pixels).is_none() {
            self.pixels = Arc::default()
        }
        let target = Arc::get_mut(&mut self.pixels).unwrap();
        target.resize((self.w * self.h * 4) as usize, 0);
        booki_pulse::motion::bgra(rgb.as_raw(), target, light);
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
    frame: Arc<Frames>,
    meters: Arc<[AtomicU32; 2]>,
    levels: [u32; 2],
    check_level: booki_pulse::voice::CheckLevel,
    audio_ready: Arc<AtomicBool>,
    chosen_camera: Option<String>,
    chosen_mic: Option<String>,
    cam: Option<Job>,
    share: Option<Job>,
    setup: Option<Job>,
    installed: bool,
    legacy_camera: bool,
    physical_blur: Arc<std::sync::OnceLock<Option<bool>>>,
    status: Arc<AtomicU32>,
    receiver_rate: Arc<AtomicU32>,
    fill: Arc<AtomicBool>,
    visible: Arc<AtomicBool>,
    drawn: Option<Instant>,
    share_state: u32,
    receiver: String,
    notice: String,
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
        (Issue::NotInstalled, false) => "Este motor no está instalado. Prueba Ligera.",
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
    (CAM, 204, 101, 256, 40, "Cámara"),
    (RATE, 468, 101, 112, 40, "Velocidad"),
    (SOFT, 44, 493, 142, 39, "Difuso suave"),
    (STRONG, 190, 493, 149, 39, "Difuso intenso"),
    (GREEN, 343, 493, 136, 39, "Fondo verde"),
    (LIGHT, 483, 493, 97, 39, "Luz +"),
    (VIDEO, 44, 551, 220, 45, "Encender cámara"),
    (SHARE, 274, 551, 306, 45, "Activar cámara virtual"),
    (MIC, 636, 154, 320, 40, "Micrófono"),
    (ENGINE, 636, 365, 320, 40, "Filtro de voz"),
    (DEST, 636, 444, 320, 40, "Salida de voz"),
    (AUDIO, 636, 551, 320, 45, "Probar micrófono"),
    (CABLE, 778, 628, 198, 38, "Dispositivos"),
];
impl Panel {
    unsafe fn new(hwnd: HWND, fixture: bool) -> Self {
        let registered = if fixture {
            None
        } else {
            super::camera_install::registered_rate()
        };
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
            frame: Arc::new(Frames::new()),
            meters: Arc::new([AtomicU32::new(0), AtomicU32::new(0)]),
            levels: [0, 0],
            check_level: Default::default(),
            audio_ready: Arc::new(AtomicBool::new(false)),
            chosen_camera: None,
            chosen_mic: None,
            cam: None,
            share: None,
            setup: None,
            installed: registered.is_some(),
            physical_blur: Arc::default(),
            legacy_camera: registered == Some(30),
            status: Arc::new(AtomicU32::new(0)),
            receiver_rate: Arc::new(AtomicU32::new(0)),
            fill: Arc::new(AtomicBool::new(false)),
            visible: Arc::new(AtomicBool::new(true)),
            drawn: None,
            share_state: u32::MAX,
            notice: String::new(),
            receiver: String::new(),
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
        options(hwnd, RATE, &["30 fps", "60 fps"], 0);
        options(hwnd, QUALITY, &["Modelo · Ligero", "Modelo · Detallado"], 0);
        options(hwnd, GPU, &["GPU automática", "Solo CPU"], 0);
        let mut filters = vec!["Ligera · llamadas"];
        if cfg!(feature = "quality") {
            filters.extend(["Equilibrada · voz natural", "Intensa · mucho ruido"]);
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

        p.refresh();
        p.share_controls();
        p
    }

    unsafe fn refresh(&mut self) {
        if self.cam.is_some() || self.mic.is_some() {
            return;
        }
        self.cam_note = "Cámara apagada".into();
        self.mic_note = "Micrófono apagado".into();
        if let Some((_, id)) = self.devices.cameras.get(index(self.hwnd, CAM)) {
            self.chosen_camera = Some(id.clone())
        }
        if let Some((_, id)) = self.devices.mics.get(index(self.hwnd, MIC)) {
            self.chosen_mic = Some(id.clone())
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
        let selected = self
            .chosen_mic
            .clone()
            .unwrap_or_else(|| std::env::var("BOOKI_PULSE_INPUT").unwrap_or_default());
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
            (
                CAM,
                &d.cameras,
                self.chosen_camera.as_ref().map_or(0, |id| {
                    d.cameras
                        .iter()
                        .position(|(_, v)| v == id)
                        .unwrap_or(usize::MAX)
                }),
            ),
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
            self.receiver = inventory::receiver_label().unwrap_or_else(|| "CABLE Output".into());
            outputs.insert(CALLS, "Enviar a llamadas".into());
        } else {
            outputs.insert(CALLS, "Enviar a llamadas · Configurar…".into());
        }
        options(
            hwnd,
            DEST,
            &outputs.iter().map(String::as_str).collect::<Vec<_>>(),
            0,
        );
        caption(hwnd, AUDIO, "Probar micrófono");
        if d.cameras.is_empty() {
            self.cam_note = "Conecta una cámara y actualiza la lista".into();
        }
        if d.mics.is_empty() {
            self.mic_note = "Conecta un micrófono y actualiza la lista.".into();
        }
        enable(hwnd, &[VIDEO], !d.cameras.is_empty());
        enable(hwnd, &[AUDIO], !d.mics.is_empty());
    }
    unsafe fn share_controls(&mut self) {
        let state = if self.setup.is_some() {
            1
        } else if self
            .share
            .as_ref()
            .is_some_and(|j| j.stop.load(Ordering::Acquire))
        {
            2
        } else if self.share.is_some() {
            let status = self.status.load(Ordering::Acquire);
            if status == 0 || self.frame.consent.load(Ordering::Acquire) {
                3 + status
            } else if self.ready() {
                11
            } else if self.frame.listed.load(Ordering::Acquire) {
                13
            } else {
                10
            }
        } else if !super::camera_install::bundled() {
            6
        } else if !self.installed {
            7
        } else if self.ready() {
            8
        } else if self.cam.is_none() {
            12
        } else {
            9
        };
        if self.share_state == state {
            return;
        }
        self.share_state = state;
        let text = match state {
            1 => "Configurando cámara…",
            2 => "Deteniendo vídeo…",
            3 => "Iniciando salida…",
            4 | 5 => "Dejar de compartir",
            6 => "Solo vista previa",
            7 => "Activar cámara virtual",
            8 | 11 => "Compartir cámara Pulse",
            10 | 13 => "Retirar cámara de la lista",
            12 => "Preparar para llamadas",
            _ => "Cámara virtual lista",
        };
        enable(
            self.hwnd,
            &[SHARE],
            matches!(state, 3..=5 | 7 | 8 | 10..=13),
        );
        mark(self.hwnd, SHARE, matches!(state, 3..=5));
        caption(self.hwnd, SHARE, text);
        InvalidateRect(self.hwnd, null(), 0);
    }
    fn ready(&self) -> bool {
        self.cam
            .as_ref()
            .is_some_and(|j| !j.stop.load(Ordering::Acquire))
            && self.frame.latest.lock().is_ok_and(|pic| {
                !pic.pixels.is_empty()
                    && pic.updated.elapsed() < Duration::from_millis(pulse_wire::MAX_AGE)
            })
    }
    unsafe fn setup_camera(&mut self, remove: bool) {
        if self.setup.is_some()
            || self.share.is_some()
            || remove != self.installed
            || !super::camera_install::bundled()
        {
            return;
        }
        let message = if remove {
            "Se quitará la cámara virtual Pulse de Windows. Cierra antes tus videollamadas. ¿Continuar?"
        } else {
            "Windows pedirá permiso para registrar el componente de cámara de Pulse en Archivos de programa. Es solo para este equipo con Windows 11. No se activará la webcam ni se compartirá vídeo. ¿Continuar?"
        };
        if !confirm(self.hwnd, message) {
            return;
        }
        self.notice.clear();
        self.setup = Some(Job::new(move |_| super::camera_install::request(remove)));
        self.share_controls();
        SetTimer(self.hwnd, 1, self.interval(), None);
    }
    unsafe fn end_share(&mut self) {
        if let Some(job) = &self.share {
            self.frame.consent.store(false, Ordering::Release);
            job.cancel();
            self.frame.changed.notify_one();
        }
        self.share_controls();
    }
    unsafe fn toggle_share(&mut self) {
        if self.share.is_some() && self.share_state != 11 {
            self.end_share();
            return;
        }
        if !self.installed {
            self.setup_camera(false);
            return;
        }
        if self.setup.is_some() {
            return;
        }
        let private = self.cam.is_none();
        if !private && !self.ready() {
            return;
        }
        let question = if private {
            "La cámara virtual enviará negro y la webcam seguirá apagada. Algunas aplicaciones solo muestran la cámara física. En ese caso, abre Dispositivos para ver otras opciones. ¿Preparar la cámara?"
        } else {
            "Las aplicaciones de tu sesión podrán ver la imagen filtrada. El recorte puede mostrar parte del fondo. ¿Compartir vídeo?"
        };
        if !confirm(self.hwnd, question) {
            return;
        }
        if !private && !self.ready() {
            return;
        }
        self.notice.clear();
        self.frame.consent.store(!private, Ordering::Release);
        if self.share.is_some() {
            self.share_controls();
            return;
        }
        self.frame.listed.store(false, Ordering::Release);
        SetTimer(self.hwnd, 1, self.interval(), None);
        let picture = self.frame.clone();
        self.status.store(0, Ordering::Release);
        let status = self.status.clone();
        let rate = self.receiver_rate.clone();
        self.share = Some(Job::new(move |stop| {
            super::virtual_camera::run(&stop, &status, &picture, &rate)
        }));
        self.share_controls();
    }
    unsafe fn poll_output(&mut self) {
        for setup in [true, false] {
            let slot = if setup {
                &mut self.setup
            } else {
                &mut self.share
            };
            if !slot
                .as_ref()
                .is_some_and(|j| j.task.as_ref().is_some_and(|t| t.is_finished()))
            {
                continue;
            }
            let mut job = slot.take().unwrap();
            let failed = !job.task.take().unwrap().join().is_ok_and(|r| r.is_ok());
            let cancelled = job.stop.load(Ordering::Acquire);
            if !setup {
                self.frame.consent.store(false, Ordering::Release);
                self.frame.listed.store(false, Ordering::Release);
                self.receiver_rate.store(0, Ordering::Release);
                self.status.store(0, Ordering::Release);
            }
            if setup {
                let registered = super::camera_install::registered_rate();
                self.installed = registered.is_some();
                self.legacy_camera = registered == Some(30);
                self.notice = if failed {
                    "Cambio cancelado o sin permiso. Usa una cuenta administradora de Windows 11."
                } else if self.installed {
                    "Si WhatsApp solo muestra la webcam, consulta Dispositivos antes de compartir."
                } else {
                    "Cámara virtual retirada. La vista previa sigue disponible."
                }
                .into();
            } else if failed && !cancelled {
                self.notice="Se detuvo la salida. Revisa el efecto, los permisos de cámara y otras instancias de Pulse.".into();
            } else {
                self.notice.clear()
            }
        }
        self.share_controls();
    }
    unsafe fn active_controls(&self, camera: bool) {
        let (items, id, title) = if camera {
            (&CAM_CONTROLS[..], VIDEO, "Apagar cámara")
        } else {
            (&MIC_CONTROLS[..], AUDIO, "Detener micrófono")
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

            self.cam_note = "Deteniendo…".into();
            self.frame = Arc::new(Frames::new());
            return;
        }
        let hwnd = self.hwnd;
        let Some((_, camera)) = self.devices.cameras.get(index(hwnd, CAM)) else {
            self.cam_note = "Elige una cámara para continuar.".into();
            return;
        };
        let light = self.fill.clone();
        self.physical_blur = Arc::default();
        let options = camera::Options {
            physical_blur: self.physical_blur.clone(),
            fast: index(hwnd, RATE) == 1,
            receiver: self.receiver_rate.clone(),
            camera: camera.clone(),
            planar: index(hwnd, QUALITY) == 1,
            gpu: index(hwnd, GPU) == 0,
            effect: self.effect.clone(),
            visible: self.visible.clone(),
            status: self.status.clone(),
        };
        let picture = self.frame.clone();
        self.cam_note = "Preparando el modelo y la cámara…".into();
        self.active_controls(true);
        SetTimer(hwnd, 1, if options.fast { 16 } else { 33 }, None);
        self.cam = Some(Job::new(move |stop| {
            let mut frames = 0;
            let mut fps = 0;
            let mut back = Picture::new();
            let mut start = Instant::now();
            camera::run(
                options,
                || !stop.load(Ordering::Acquire),
                |event| {
                    let Some((rgb, gpu, captured, nominal)) = event else {
                        back = Picture::new();
                        picture.swap(&mut Picture::new());
                        start = Instant::now();
                        fps = 0;
                        frames = 0;
                        return;
                    };
                    back.update(rgb, gpu, light.load(Ordering::Acquire));
                    back.nominal = nominal;
                    back.updated = captured;
                    if frames == 0 && fps == 0 {
                        start = Instant::now();
                    }
                    frames += 1;
                    if start.elapsed() >= Duration::from_secs(1) {
                        fps = (frames as f32 / start.elapsed().as_secs_f32()).round() as u32;
                        start = Instant::now();
                        frames = 0;
                    }
                    back.fps = fps;
                    picture.swap(&mut back);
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
        if !self.devices.cable && index(hwnd, DEST) == CALLS {
            if self.devices.route == Some(booki_pulse::cable::Route::Absent) {
                voice_help(hwnd)
            } else {
                thread::spawn(|| {
                    let _ = inventory::settings("list");
                });
            }
            return;
        }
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
        } else if let Some((_, id)) = out.checked_sub(2).and_then(|i| self.devices.outputs.get(i)) {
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
        } else if self.devices.cable && out == CALLS {
            if !confirm(
                hwnd,
                &format!(
                    "Todas las aplicaciones que escuchen «{}» recibirán tu voz filtrada. ¿Compartir?",
                    self.receiver
                ),
            ) {
                return;
            }
            (direct::Sink::Cable, "Enviando voz filtrada a llamadas")
        } else {
            return;
        };
        let opts = direct::Options {
            mic: mic.clone(),
            profile,
            sink,
        };
        self.active_controls(false);
        SetTimer(hwnd, 1, self.interval(), None);
        self.mic_note = note.into();
        for meter in self.meters.iter() {
            meter.store(0, Ordering::Relaxed);
        }
        self.check_level = Default::default();
        self.audio_ready.store(false, Ordering::Release);
        let ready = self.audio_ready.clone();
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
                || {
                    ready.store(true, Ordering::Release);
                    Ok(())
                },
            )
        }));
    }
    unsafe fn interval(&self) -> u32 {
        if !self.visible.load(Ordering::Acquire) {
            150
        } else if self.cam.is_some() && index(self.hwnd, RATE) == 1 {
            16
        } else {
            33
        }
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
                self.end_share();
                self.frame = Arc::new(Frames::new());
                self.cam_note = msg;
                mark(self.hwnd, VIDEO, false);

                enable(self.hwnd, &CAM_CONTROLS, true);
                SetTimer(self.hwnd, 1, self.interval(), None);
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
        let visible = IsIconic(self.hwnd) == 0;
        if self.visible.swap(visible, Ordering::AcqRel) != visible {
            SetTimer(self.hwnd, 1, self.interval(), None);
            if !visible {
                paint::release_preview();
            } else {
                InvalidateRect(self.hwnd, null(), 0);
            }
        }
        self.poll_output();
        if self.mic.is_none() && self.cam.is_none() && self.setup.is_none() && self.share.is_none()
        {
            KillTimer(self.hwnd, 1);
        }
        if self.mic.is_some() {
            for (i, (level, meter)) in self.levels.iter_mut().zip(self.meters.iter()).enumerate() {
                let peak = meter.swap(0, Ordering::Relaxed);
                if i == 0 && self.audio_ready.load(Ordering::Acquire) {
                    self.check_level.observe(Instant::now(), peak);
                }
                *level = peak.max(*level * 7 / 8);
            }
            if visible {
                InvalidateRect(self.hwnd, &rect(630, 103, 330, 438), 0);
            }
        }
        if visible && self.cam.is_some() {
            let latest = self.frame.latest.lock().ok().and_then(|pic| {
                (!pic.pixels.is_empty()
                    && pic.updated.elapsed() < Duration::from_millis(pulse_wire::MAX_AGE))
                .then_some(pic.updated)
            });
            if self.drawn != latest {
                self.drawn = latest;
                InvalidateRect(self.hwnd, &rect(40, 150, 544, 310), 0);
            }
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
            REMOVE => self.setup_camera(true),
            AUDIO => self.toggle_audio(),
            REFRESH => self.refresh(),
            LIGHT => {
                let enabled = !self.fill.fetch_xor(true, Ordering::AcqRel);
                mark(self.hwnd, LIGHT, enabled);
            }
            RATE if self.cam.is_none() => {
                self.cam_note = if index(self.hwnd, RATE) == 1 {
                    "60 fps si tu webcam lo permite"
                } else {
                    "Cámara apagada"
                }
                .into();
            }
            SOFT | STRONG | GREEN => {
                self.effect.store((id - SOFT) as u32, Ordering::Release);
                for fx in [SOFT, STRONG, GREEN] {
                    mark(self.hwnd, fx, id == fx);
                }
            }

            MIC if self.mic.is_none() => self.mic_note = "Micrófono apagado".into(),
            CAM if self.cam.is_none() => self.cam_note = "Cámara apagada".into(),
            DEST => {
                let i = index(self.hwnd, DEST);
                caption(
                    self.hwnd,
                    AUDIO,
                    if i == 0 {
                        "Probar micrófono"
                    } else if i > CALLS {
                        "Escuchar mi voz"
                    } else if !self.devices.cable {
                        if self.devices.route == Some(booki_pulse::cable::Route::Absent) {
                            "Cómo conectar la voz"
                        } else {
                            "Abrir sonido de Windows"
                        }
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
unsafe fn voice_help(hwnd: HWND) {
    let text = "Para enviar tu voz filtrada a otras aplicaciones basta con VB-CABLE estándar. Si tu Booki incluye Pulse, cierra este panel y usa Ajustes → Pulse → Instalar VB-CABLE.\n\nEl controlador añade un micrófono y dos salidas. Reinicia Windows y comprueba tus dispositivos predeterminados. La cámara y la escucha privada funcionan sin el cable.\n\n¿Abrir la página oficial de VB-Audio?";
    if MessageBoxW(
        hwnd,
        wide(text).as_ptr(),
        wide("Voz para llamadas").as_ptr(),
        MB_YESNO | MB_ICONINFORMATION | MB_DEFBUTTON2,
    ) == IDYES
    {
        windows_sys::Win32::UI::Shell::ShellExecuteW(
            hwnd,
            wide("open").as_ptr(),
            wide("https://vb-audio.com/Cable/").as_ptr(),
            null(),
            null(),
            SW_SHOWNORMAL,
        );
    }
}
unsafe fn camera_settings(hwnd: HWND, id: Option<&str>, active: bool, blur: Option<bool>) {
    let report = match blur {
        Some(true) => "Al encenderla, la cámara indicaba que su desenfoque estaba activo.",
        Some(false) => "La cámara admite desenfoque propio. Estaba desactivado al encenderla.",
        None => "En Windows, busca Efectos de estudio o las opciones del fabricante.",
    };
    let stop = if active {
        "Apaga la cámara en Pulse antes de usar la webcam en WhatsApp. "
    } else {
        ""
    };
    let text = format!(
        "Si WhatsApp solo ofrece la webcam original, no recibe los efectos de Pulse. {report}\n\n{stop}Activa el desenfoque en Windows si está disponible. Puede afectar a otras aplicaciones. Comprueba el fondo antes de iniciar el vídeo. Sin esa opción, la webcam puede mostrar tu entorno.\n\n¿Abrir los ajustes de cámara de Windows? Pueden encender la vista previa."
    );
    if !confirm(hwnd, &text) {
        return;
    }
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let uri = booki_pulse::system_camera::settings(id);
    if ShellExecuteW(
        hwnd,
        wide("open").as_ptr(),
        wide(&uri).as_ptr(),
        null(),
        null(),
        SW_SHOWNORMAL,
    ) as isize
        <= 32
    {
        MessageBoxW(
            hwnd,
            wide("Abre Configuración → Bluetooth y dispositivos → Cámaras.").as_ptr(),
            wide("Pulse").as_ptr(),
            MB_OK | MB_ICONINFORMATION,
        );
    }
}

unsafe fn device_menu(
    hwnd: HWND,
    route: Option<booki_pulse::cable::Route>,
    extra: bool,
    remove: bool,
    physical: (Option<String>, bool, Option<bool>),
) {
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
    add(7, "WhatsApp solo muestra mi webcam…");
    add(8, "Permisos de cámara de Windows…");
    if remove {
        add(5, "Quitar cámara virtual Pulse…");
    }
    AppendMenuW(m, MF_SEPARATOR, 0, null());
    match route {
        Some(Route::Ready) => {
            add(1, "Renombrar el micrófono para llamadas…");
            add(2, "Renombrar la conexión de audio…");
            if extra {
                add(3, "Ocultar la salida de 16 canales en Windows…");
            }
        }
        Some(Route::Default) => add(0, "Elige dispositivos físicos como predeterminados"),
        Some(Route::Absent) => add(6, "Cómo enviar mi voz a llamadas…"),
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
        7 => return camera_settings(hwnd, physical.0.as_deref(), physical.1, physical.2),
        8 => {
            windows_sys::Win32::UI::Shell::ShellExecuteW(
                hwnd,
                wide("open").as_ptr(),
                wide("ms-settings:privacy-webcam").as_ptr(),
                null(),
                null(),
                SW_SHOWNORMAL,
            );
            return;
        }
        5 => {
            PostMessageW(hwnd, WM_COMMAND, REMOVE as usize, 0);
            return;
        }
        6 => {
            voice_help(hwnd);
            return;
        }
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
                    ui.as_ref().filter(|p| !p.fixture).map(|p| {
                        (
                            p.devices.route,
                            p.devices.extra,
                            p.installed && p.share.is_none() && p.setup.is_none(),
                            (
                                p.devices
                                    .cameras
                                    .get(index(hwnd, CAM))
                                    .map(|(_, id)| id.clone()),
                                p.cam.is_some(),
                                if p.cam.is_some() {
                                    p.physical_blur.get().copied().flatten()
                                } else {
                                    None
                                },
                            ),
                        )
                    })
                })
            });
            if let Some((route, extra, remove, physical)) = state {
                device_menu(hwnd, route, extra, remove, physical);
            }
            0
        }
        WM_COMMAND => {
            if w >> 16 == 0 {
                let id = (w & 65535) as i32;
                if matches!(id, CAM | QUALITY | GPU | RATE | MIC | ENGINE | DEST) {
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
                        panel
                            .frame
                            .latest
                            .lock()
                            .unwrap()
                            .update(result, false, false);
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
                for id in [CAM, QUALITY, GPU, RATE, MIC, ENGINE, DEST] {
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
        let mut panel = UI.with(|u| u.borrow_mut().take());
        if let Some(p) = &mut panel {
            for job in [&p.share, &p.cam, &p.mic].into_iter().flatten() {
                job.cancel()
            }
            if let Some(job) = &mut p.share
                && let Some(task) = job.task.take()
            {
                // Give the publisher a bounded window to clear both slots before exit.
                for _ in 0..40 {
                    if task.is_finished() {
                        break;
                    }
                    thread::sleep(Duration::from_millis(5));
                }
            }
        }
        Ok(())
    }
}

#[test]
#[ignore = "Windows runner only, verified public portrait, no hardware"]
fn hosted_panel() {
    open(true).expect("WinML and native preview");
}
