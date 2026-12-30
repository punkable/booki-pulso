//! Only the selected live handle and owner are retained. No titles on disk or IPC.
use std::{
    cell::RefCell,
    io,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};
#[derive(Clone, Copy, Default)]
pub struct Target {
    pub id: usize,
    pid: u32,
}
impl Target {
    pub fn size(self) -> Option<(i32, i32)> {
        let hwnd = self.id as HWND;
        let mut pid = 0;
        let mut r = RECT::default();
        unsafe {
            if IsWindowVisible(hwnd) == 0
                || IsIconic(hwnd) != 0
                || GetWindowThreadProcessId(hwnd, &mut pid) == 0
                || pid != self.pid
                || GetClientRect(hwnd, &mut r) == 0
                || r.right < 2
                || r.bottom < 2
            {
                return None;
            }
        }
        Some((r.right, r.bottom))
    }
}
#[derive(Default)]
struct Picker {
    rows: Vec<(Target, String)>,
    scroll: usize,
    selected: Option<usize>,
    done: bool,
    wgc: bool,
    available: bool,
    thumb: isize,
    fade: Fade,
    hover: Option<usize>,
    quality: String,
    sound: String,
    silent: bool,
    #[cfg(test)]
    demo: bool,
}
thread_local! {static APP:RefCell<Picker>=RefCell::new(Picker::default());}
unsafe extern "system" fn collect(hwnd: HWND, _: LPARAM) -> i32 {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(hwnd, &mut pid);
        let target = Target {
            id: hwnd as usize,
            pid,
        };
        if pid != std::process::id()
            && target.size().is_some()
            && GetWindowLongW(hwnd, GWL_EXSTYLE) & WS_EX_TOOLWINDOW as i32 == 0
        {
            let mut title = [0; 180];
            let len = GetWindowTextW(hwnd, title.as_mut_ptr(), 180);
            if len > 0 {
                APP.with(|p| {
                    p.borrow_mut()
                        .rows
                        .push((target, String::from_utf16_lossy(&title[..len as usize])))
                });
            }
        }
    }
    1
}
#[path = "../../ui/native.rs"]
mod native;
use native::*;
use windows_sys::Win32::Graphics::Dwm::*;
const ENGINE: RECT = rect(342, 19, 282, 32);
const START: RECT = rect(610, 432, 190, 44);
const REFRESH: RECT = rect(276, 94, 36, 34);
const SCREEN: RECT = rect(358, 110, 416, 234);
fn thumbnail(hwnd: HWND, p: &mut Picker) {
    unsafe {
        if p.thumb != 0 {
            DwmUnregisterThumbnail(p.thumb);
            p.thumb = 0;
        }
        let Some((target, _)) = p.selected.and_then(|i| p.rows.get(i)) else {
            return;
        };
        let Some((w, h)) = target.size() else { return };
        if DwmRegisterThumbnail(hwnd, target.id as HWND, &mut p.thumb) < 0 {
            p.thumb = 0;
            return;
        }
        let scale = (416. / w as f32).min(234. / h as f32);
        let (width, height) = ((w as f32 * scale) as i32, (h as f32 * scale) as i32);
        let props = DWM_THUMBNAIL_PROPERTIES {
            dwFlags: DWM_TNP_RECTDESTINATION | DWM_TNP_VISIBLE | DWM_TNP_SOURCECLIENTAREAONLY,
            rcDestination: rect(566 - width / 2, 227 - height / 2, width, height),
            fVisible: 1,
            fSourceClientAreaOnly: 1,
            ..Default::default()
        };
        if DwmUpdateThumbnailProperties(p.thumb, &props) < 0 {
            DwmUnregisterThumbnail(p.thumb);
            p.thumb = 0;
        }
    }
}
fn paint(dc: HDC, p: &Picker) {
    let c = Canvas(dc);
    unsafe {
        SetBkMode(dc, TRANSPARENT as i32);
    }
    c.block(rect(0, 0, 824, 500), BG, 0);
    c.logo(25, 19);
    c.text(rect(66, 14, 90, 40), "Pulso", INK, -22);
    c.text(rect(144, 14, 156, 40), "Vídeo por Booki", DIM, 13);
    if p.available {
        c.surface(ENGINE, CARD, LINE, 16);
        c.switch(355, 26, p.wgc);
        c.text(
            rect(399, 19, 211, 32),
            "Captura de Windows · Beta",
            INK,
            -13,
        );
    }
    c.block(rect(641, 19, 159, 32), 0x2e2d20, 16);
    c.block(rect(655, 31, 8, 8), MINT, 4);
    c.center(
        rect(669, 19, 124, 32),
        if p.selected.is_some() {
            "En espera"
        } else {
            "Elige una fuente"
        },
        MINT,
        -13,
    );
    c.block(rect(24, 69, 776, 1), CARD, 0);
    c.surface(rect(12, 89, 313, 315), PANEL, LINE, 16);
    c.text(rect(29, 86, 237, 44), "Ventana o juego", INK, -17);
    c.block(REFRESH, if p.hover == Some(6) { LINE } else { CARD }, 8);
    c.icon(REFRESH, "\u{e72c}", DIM, 16);
    for (i, (_, title)) in p.rows.iter().enumerate().skip(p.scroll).take(6) {
        let n = i - p.scroll;
        let y = 139 + n as i32 * 44;
        let on = Some(i) == p.selected;
        c.surface(
            rect(24, y, 288, 39),
            if on {
                0x26303d
            } else if p.hover == Some(n) {
                p.fade.tint(PANEL, LINE)
            } else {
                0x262321
            },
            if on { 0x536f94 } else { CARD },
            10,
        );
        c.icon(
            rect(29, y, 38, 39),
            "\u{e8a7}",
            if on { GOLD } else { DIM },
            16,
        );
        c.text(
            rect(71, y, 204, 39),
            title,
            if on { GOLD } else { INK },
            -14,
        );
        if on {
            c.icon(rect(277, y, 30, 39), "\u{e73e}", GOLD, 14);
        }
    }
    if p.rows.is_empty() {
        c.text(
            rect(24, 140, 280, 40),
            "Abre una ventana y actualiza la lista.",
            DIM,
            14,
        );
    }
    if p.rows.len() > 6 {
        c.block(rect(319, 139, 3, 259), CARD, 1);
        c.block(
            rect(
                319,
                139 + (p.scroll * 259 / p.rows.len()) as i32,
                3,
                (1554 / p.rows.len()) as i32,
            ),
            DIM,
            1,
        );
    }
    c.surface(rect(332, 89, 468, 315), PANEL, LINE, 16);
    c.block(SCREEN, 0x100e0c, 0);
    if p.thumb == 0 {
        c.icon(rect(540, 183, 52, 44), "\u{e7f4}", LILAC, 29);
        c.center(
            rect(362, 232, 408, 26),
            if p.selected.is_some() {
                "Vista previa no disponible"
            } else {
                "Selecciona una ventana para verla aquí"
            },
            DIM,
            15,
        );
    }
    #[cfg(test)]
    if p.demo {
        c.image(SCREEN, &landscape(416, 234), 416, 234);
    }
    let name = p
        .selected
        .and_then(|i| p.rows.get(i))
        .map_or("Sin selección", |r| &r.1);
    c.text(rect(357, 353, 239, 38), name, INK, -15);
    c.block(rect(610, 358, 164, 29), CARD, 14);
    c.center(rect(610, 358, 164, 29), &p.quality, GOLD, -13);
    c.icon(
        rect(13, 427, 36, 28),
        if p.silent { "\u{e74f}" } else { "\u{e767}" },
        GOLD,
        16,
    );
    c.text(rect(54, 426, 510, 28), &p.sound, INK, -14);
    c.text(
        rect(54, 455, 531, 23),
        if p.wgc {
            "Usa esta opción en juegos. Una imagen estática puede detener el vídeo."
        } else {
            "Para juegos, usa el modo sin bordes. Esc para salir."
        },
        DIM,
        13,
    );
    let active = p.selected.is_some();
    c.block(
        START,
        if !active {
            CARD
        } else if p.hover == Some(7) {
            p.fade.tint(GOLD, 0xa4d7ff)
        } else {
            GOLD
        },
        22,
    );
    c.block(rect(640, 447, 14, 14), if active { BG } else { DIM }, 7);
    c.text(
        rect(663, 432, 130, 44),
        "Iniciar captura",
        if active { BG } else { DIM },
        -15,
    );
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_TIMER if w == 6 => {
                APP.with(|p| p.borrow_mut().fade.tick(hwnd));
                InvalidateRect(hwnd, null(), 0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                buffered(dc, 824, 500, |memory| {
                    APP.with(|p| paint(memory, &p.borrow()))
                });
                EndPaint(hwnd, &ps);
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_DESTROY => {
                APP.with(|state| {
                    let mut p = state.borrow_mut();
                    if p.thumb != 0 {
                        DwmUnregisterThumbnail(p.thumb);
                        p.thumb = 0;
                    }
                });
                PostQuitMessage(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                let hover = if inside(REFRESH, x, y) {
                    Some(6)
                } else if inside(START, x, y) {
                    Some(7)
                } else if inside(rect(24, 139, 288, 264), x, y) {
                    Some(((y - 139) / 44) as usize)
                } else {
                    None
                };
                APP.with(|state| {
                    let mut p = state.borrow_mut();
                    if p.hover != hover {
                        p.hover = hover;
                        if hover.is_some() {
                            p.fade.start(hwnd);
                        }
                        InvalidateRect(hwnd, null(), 0);
                    }
                });
            }
            WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_KEYDOWN => {
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                if (msg == WM_LBUTTONDOWN && inside(REFRESH, x, y))
                    || (msg == WM_KEYDOWN && w == 116)
                {
                    APP.with(|state| {
                        let mut p = state.borrow_mut();
                        p.rows.clear();
                        p.selected = None;
                        p.scroll = 0;
                        thumbnail(hwnd, &mut p);
                    });
                    EnumWindows(Some(collect), 0);
                    InvalidateRect(hwnd, null(), 0);
                    return 0;
                }
                let close = APP.with(|p| {
                    let mut p = p.borrow_mut();
                    if p.available && msg == WM_LBUTTONDOWN && inside(ENGINE, x, y) {
                        p.wgc = !p.wgc;
                    }
                    let before = p.selected;
                    if msg == WM_MOUSEWHEEL {
                        p.scroll = p
                            .scroll
                            .saturating_add_signed(if (w >> 16) as i16 > 0 { -1 } else { 1 })
                            .min(p.rows.len().saturating_sub(6))
                    }
                    if msg == WM_LBUTTONDOWN
                        && inside(rect(24, 139, 288, 264), x, y)
                        && (y - 139) % 44 < 39
                    {
                        let i = p.scroll + ((y - 139) / 44) as usize;
                        p.selected = (i < p.rows.len()).then_some(i)
                    }
                    if msg == WM_KEYDOWN && matches!(w, 38 | 40) && !p.rows.is_empty() {
                        let i = p.selected.map_or(0, |i| {
                            i.saturating_add_signed(if w == 38 { -1 } else { 1 })
                                .min(p.rows.len() - 1)
                        });
                        p.selected = Some(i);
                        p.scroll = p.scroll.min(i).max(i.saturating_sub(5));
                    }
                    if before != p.selected {
                        thumbnail(hwnd, &mut p);
                    }
                    p.done = p.selected.is_some()
                        && ((msg == WM_LBUTTONDOWN && inside(START, x, y))
                            || (msg == WM_KEYDOWN && w == 13));
                    p.done || (msg == WM_KEYDOWN && w == 27)
                });
                if close {
                    DestroyWindow(hwnd);
                } else {
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            _ => return DefWindowProcW(hwnd, msg, w, l),
        }
        0
    }
}
pub fn choose(
    fps: &str,
    height: &str,
    sound: &str,
    available: bool,
) -> io::Result<Option<(Target, bool)>> {
    unsafe {
        APP.with(|v| {
            let mut p = v.borrow_mut();
            p.available = available;
            p.quality = format!("{height}p    /    {fps} fps");
            p.silent = sound == "silent";
            p.sound = match sound {
                "silent" => "Sin audio",
                "mix" => "Todo el audio del PC y micrófono",
                _ => "Todo el audio del PC, incluidas las demás aplicaciones",
            }
            .into();
        });
        EnumWindows(Some(collect), 0);
        let instance = GetModuleHandleW(null());
        let name = wide("Pulso");
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            hIcon: LoadIconW(instance, 1usize as _),
            ..Default::default()
        };
        let style = WS_CAPTION | WS_SYSMENU | WS_VISIBLE;
        let mut r = RECT {
            right: 824,
            bottom: 500,
            ..Default::default()
        };
        AdjustWindowRect(&mut r, style, 0);
        if RegisterClassW(&class) == 0
            || CreateWindowExW(
                WS_EX_TOPMOST,
                name.as_ptr(),
                name.as_ptr(),
                style,
                CW_USEDEFAULT,
                CW_USEDEFAULT,
                r.right - r.left,
                r.bottom - r.top,
                null_mut(),
                null_mut(),
                instance,
                null(),
            )
            .is_null()
        {
            return Err(io::Error::last_os_error());
        }
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        Ok(APP.with(|p| {
            let p = p.borrow();
            if p.done {
                Some((p.rows[p.selected?].0, p.wgc))
            } else {
                None
            }
        }))
    }
}

#[cfg(test)]
include!("../../tests/scenery.rs");
#[cfg(test)]
mod pictures {
    use super::*;
    include!("../../tests/snapshot.rs");
    #[test]
    #[ignore = "needs Windows and FFmpeg"]
    fn preview_picker() {
        let picker = Picker {
            rows: [
                "Carreras · Ruta del sol",
                "Editor de vídeo",
                "Demostración de producto",
            ]
            .map(|s| (Target::default(), s.to_string()))
            .into(),
            selected: Some(0),
            quality: "1440p    /    60 fps".into(),
            sound: "Todo el audio del PC y micrófono".into(),
            demo: true,
            available: true,
            ..Default::default()
        };
        screenshot("pulso.png", 824, 500, |dc| paint(dc, &picker));
    }
}

#[test]
#[ignore = "needs Windows and FFmpeg"]
fn preview_window_capture() {
    unsafe {
        let window = CreateWindowExW(
            WS_EX_TOPMOST,
            wide("STATIC").as_ptr(),
            null(),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            320,
            180,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!window.is_null());
        let target = Target {
            id: window as usize,
            pid: std::process::id(),
        };
        assert_eq!(target.size(), Some((320, 180)));
        let result = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-f",
                "gdigrab",
                "-framerate",
                "30",
                "-video_size",
                "320x180",
                "-i",
                &format!("hwnd=0x{:x}", target.id),
                "-frames:v",
                "3",
                "-f",
                "null",
                "-",
            ])
            .status()
            .unwrap();
        let graphics = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-init_hw_device",
                "d3d11va",
                "-f",
                "lavfi",
                "-i",
                "color=s=320x180",
                "-frames:v",
                "1",
                "-f",
                "null",
                "-",
            ])
            .status()
            .unwrap();
        println!("D3D11 device available: {}", graphics.success());
        let graph = super::capture_filter(false, target.id, "30", 1920, "1080").unwrap();
        let mut probe = std::process::Command::new("ffmpeg")
            .args([
                "-v",
                "error",
                "-filter_complex",
                &graph,
                "-frames:v",
                "3",
                "-f",
                "null",
                "-",
            ])
            .spawn()
            .unwrap();
        let mut supported = false;
        for frame in 0..100 {
            if let Some(done) = probe.try_wait().unwrap() {
                supported = done.success();
                break;
            }
            let mut message = MSG::default();
            while PeekMessageW(&mut message, window, 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&message);
                DispatchMessageW(&message);
            }
            let dc = GetDC(window);
            SetDCBrushColor(dc, if frame % 2 == 0 { GOLD } else { CARD });
            FillRect(dc, &rect(0, 0, 320, 180), GetStockObject(DC_BRUSH));
            ReleaseDC(window, dc);
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let _ = probe.kill();
        let _ = probe.wait();
        println!("Synthetic WGC three-frame capture: {supported}");
        DestroyWindow(window);
        assert!(target.size().is_none());
        assert!(result.success());
    }
}
