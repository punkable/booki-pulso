// Windows message-loop smoke test. Only the app's own memory bitmap may be
// copied. Never read from the display, a window DC or an external process.
use super::*;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
thread_local! { static DEST: Cell<HDC> = const { Cell::new(null_mut()) }; }

pub(super) fn painted(dc: HDC, width: i32, height: i32) {
    let dest = DEST.get();
    if !dest.is_null() {
        unsafe {
            if GetObjectType(dc) == OBJ_MEMDC as u32
                && BitBlt(dest, 0, 0, width, height, dc, 0, 0, SRCCOPY) != 0
            {
                DEST.set(null_mut());
            }
        }
    }
}

fn check(f: impl FnOnce(&Editor) -> bool) -> bool {
    APP.with(|state| f(state.borrow().as_ref().unwrap()))
}
fn pump_until(f: impl Fn(&Editor) -> bool) {
    let start = Instant::now();
    while !check(&f) {
        assert!(
            start.elapsed() < Duration::from_secs(40),
            "window did not reach expected state"
        );
        let mut m = MSG::default();
        unsafe {
            // A costly WM_PAINT can overlap the next playback tick on CI.
            // Observe each message instead of waiting for an empty queue.
            if PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                TranslateMessage(&m);
                DispatchMessageW(&m);
                continue;
            }
        }
        std::thread::sleep(Duration::from_millis(12));
    }
}
fn click(hwnd: HWND, x: i32, y: i32) {
    let pt = ((y << 16) | x) as isize;
    unsafe {
        SendMessageW(hwnd, WM_MOUSEMOVE, 0, pt);
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, pt);
        SendMessageW(hwnd, WM_LBUTTONUP, 0, pt);
    }
}
pub(super) fn run(mut ui: Editor) {
    // Retain only the synthetic clips from the fixture.
    ui.layout = Default::default();
    ui.zoom = 1;
    ui.animation = false;
    ui.film = Default::default();
    ui.player = Default::default();
    ui.selected = 0;
    ui.fit();
    APP.with(|app| *app.borrow_mut() = Some(ui));
    let name = wide("PulsoEditorWindowTest");
    unsafe {
        let instance = GetModuleHandleW(null());
        let class = WNDCLASSW {
            lpfnWndProc: Some(window),
            hInstance: instance,
            lpszClassName: name.as_ptr(),
            ..Default::default()
        };
        assert_ne!(RegisterClassW(&class), 0);
        let hwnd = CreateWindowExW(
            0,
            name.as_ptr(),
            name.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE,
            0,
            0,
            1296,
            839,
            null_mut(),
            null_mut(),
            instance,
            null(),
        );
        assert!(!hwnd.is_null());
        UpdateWindow(hwnd);
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let (w, h) = (r.right, r.bottom);
        let top = h * 3 / 5;
        let take = |file| {
            super::pictures::screenshot(file, w, h, |dc| {
                DEST.set(dc);
                InvalidateRect(hwnd, null(), 0);
                UpdateWindow(hwnd);
                assert!(DEST.replace(null_mut()).is_null());
            });
        };
        pump_until(|ui| ui.film.strips.len() >= 2);
        click(hwnd, w / 2, top - 110);
        assert!(check(|ui| ui.player.playing));
        pump_until(|ui| ui.player.pos >= 3750 || !ui.player.playing);
        check(|ui| {
            println!("playback at {} ms, status {}", ui.player.pos, ui.status);
            true
        });
        assert!(check(|ui| ui.player.playing));
        take("playing.png");
        click(hwnd, w / 2, top - 110);
        assert!(check(|ui| !ui.player.playing));
        click(hwnd, 302, top - 57);
        assert!(check(|ui| ui.clips.len() == 4));
        pump_until(|ui| ui.film.pending.is_none() && ui.film.strips.len() >= 3);
        take("split.png");
        DestroyWindow(hwnd);
        UnregisterClassW(name.as_ptr(), instance);
    }
    APP.with(|state| state.borrow_mut().take());
}
