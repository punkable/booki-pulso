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
fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
fn paint(dc: HDC, p: &Picker) {
    unsafe {
        let block = |x, y, w, h, color| {
            let r = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + h,
            };
            SetDCBrushColor(dc, color);
            if w == 640 || w < 12 {
                FillRect(dc, &r, GetStockObject(DC_BRUSH));
            } else {
                let pen = SelectObject(dc, GetStockObject(NULL_PEN));
                let brush = SelectObject(dc, GetStockObject(DC_BRUSH));
                RoundRect(dc, x, y, x + w, y + h, 16, 16);
                SelectObject(dc, brush);
                SelectObject(dc, pen);
            }
        };
        block(0, 0, 640, 504, 0x201e1d);
        SetBkMode(dc, TRANSPARENT as i32);
        let label = |x, y, w, s: &str, color| {
            let mut r = RECT {
                left: x,
                top: y,
                right: x + w,
                bottom: y + 32,
            };
            SetTextColor(dc, color);
            DrawTextW(
                dc,
                wide(s).as_ptr(),
                -1,
                &mut r,
                DT_NOPREFIX | DT_END_ELLIPSIS | DT_SINGLELINE | DT_VCENTER,
            );
        };
        let font = CreateFontW(
            -17,
            0,
            0,
            0,
            500,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        );
        let old = SelectObject(dc, font);
        let tan = 0x75aadf;
        DrawIconEx(
            dc,
            24,
            10,
            LoadIconW(GetModuleHandleW(null()), 1usize as _),
            40,
            40,
            0,
            null_mut(),
            DI_NORMAL,
        );
        label(75, 16, 540, "Pulso     /     Ventana o juego", tan);
        label(
            24,
            53,
            580,
            "Elige una ventana visible. Para juegos, usa el modo sin bordes.",
            0xfaf9f8,
        );
        for (i, (_, s)) in p.rows.iter().enumerate().skip(p.scroll).take(6) {
            let y = 100 + 49 * (i - p.scroll) as i32;
            let on = p.selected == Some(i);
            block(24, y, 592, 44, if on { 0x634638 } else { 0x343231 });
            if on {
                block(24, y + 8, 4, 28, tan);
                label(556, y + 6, 48, "✓", tan)
            }
            label(42, y + 6, 500, s, if on { tan } else { 0xfaf9f8 });
        }
        if p.rows.is_empty() {
            label(
                24,
                125,
                590,
                "No hay ventanas disponibles. Abre o restaura una ventana.",
                tan,
            )
        }
        label(
            24,
            399,
            592,
            "El audio del PC, si está activo, incluye las demás aplicaciones.",
            0xbab3b1,
        );
        label(
            24,
            450,
            270,
            &format!("{} ventanas   ·   Esc para salir", p.rows.len()),
            0xbab3b1,
        );
        block(
            442,
            444,
            174,
            44,
            if p.selected.is_some() { tan } else { 0x393636 },
        );
        label(
            502,
            450,
            126,
            "Grabar",
            if p.selected.is_some() {
                0x201e1d
            } else {
                0xbab3b1
            },
        );
        SelectObject(dc, old);
        DeleteObject(font);
    }
}
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                APP.with(|p| paint(dc, &p.borrow()));
                EndPaint(hwnd, &ps);
            }
            WM_CLOSE => {
                DestroyWindow(hwnd);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
            }
            WM_MOUSEWHEEL | WM_LBUTTONDOWN | WM_KEYDOWN => {
                let (x, y) = (l as i16 as i32, (l >> 16) as i16 as i32);
                let close = APP.with(|p| {
                    let mut p = p.borrow_mut();
                    if msg == WM_MOUSEWHEEL {
                        p.scroll = p
                            .scroll
                            .saturating_add_signed(if (w >> 16) as i16 > 0 { -1 } else { 1 })
                            .min(p.rows.len().saturating_sub(6))
                    }
                    if msg == WM_LBUTTONDOWN && (24..616).contains(&x) && (100..394).contains(&y) {
                        let i = p.scroll + ((y - 100) / 49) as usize;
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
                    p.done = p.selected.is_some()
                        && ((msg == WM_LBUTTONDOWN
                            && (442..616).contains(&x)
                            && (444..488).contains(&y))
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
pub fn choose() -> io::Result<Option<Target>> {
    unsafe {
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
            right: 640,
            bottom: 504,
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
                Some(p.rows[p.selected?].0)
            } else {
                None
            }
        }))
    }
}

#[cfg(test)]
mod pictures {
    use super::*;
    include!("../../tests/snapshot.rs");
    #[test]
    #[ignore = "needs Windows and FFmpeg"]
    fn preview_picker() {
        let picker = Picker {
            rows: [
                "Carreras   ·   Circuito urbano",
                "Editor de vídeo",
                "Demostración de producto",
            ]
            .map(|s| (Target::default(), s.to_string()))
            .into(),
            selected: Some(0),
            ..Default::default()
        };
        screenshot("pulso.png", 640, 504, |dc| paint(dc, &picker));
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
        DestroyWindow(window);
        assert!(target.size().is_none());
        assert!(result.success());
    }
}
