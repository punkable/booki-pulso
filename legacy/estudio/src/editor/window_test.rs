// Read the editor swap chain before Present. No desktop access.
use super::*;
use std::{
    cell::Cell,
    time::{Duration, Instant},
};
thread_local! {
    static CAPTURE:Cell<bool>=const{Cell::new(false)};
    static FRAME:RefCell<Option<Vec<u8>>>=const{RefCell::new(None)};
}
pub fn requested() -> bool {
    CAPTURE.get()
}
pub fn painted(bytes: Vec<u8>) {
    FRAME.with(|slot| *slot.borrow_mut() = Some(bytes));
    CAPTURE.set(false);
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
fn shell_drop(hwnd: HWND, paths: &[PathBuf]) {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::System::Memory::{GHND, GlobalAlloc, GlobalLock, GlobalUnlock};
    let names: Vec<u16> = paths
        .iter()
        .flat_map(|p| p.as_os_str().encode_wide().chain([0]))
        .chain([0])
        .collect();
    // DROPFILES with fWide=TRUE, followed by a double-NUL-terminated list.
    unsafe {
        let handle = GlobalAlloc(GHND, 20 + 2 * names.len());
        assert!(!handle.is_null());
        let data = GlobalLock(handle).cast::<u32>();
        assert!(!data.is_null());
        *data = 20;
        *data.add(4) = 1;
        std::ptr::copy_nonoverlapping(names.as_ptr(), data.add(5).cast::<u16>(), names.len());
        GlobalUnlock(handle);
        SendMessageW(hwnd, WM_DROPFILES, handle as usize, 0);
    }
}
pub(super) fn run(mut ui: Editor, tracks: Vec<Clip>, files: [PathBuf; 2]) {
    // Retain only the synthetic clips from the fixture.
    ui.layout = Default::default();
    ui.layout.manual_width = true;
    ui.zoom = 1;
    ui.animation = false;
    ui.film = Default::default();
    ui.player = Default::default();
    ui.selected = 0;
    ui.notes.captions = [
        (0, 1900, "La ruta empieza aquí."),
        (2100, 3600, "Seguimos hacia el oeste."),
        (3700, 5400, "Cae el sol en el valle."),
        (5600, 7800, "Una curva más."),
    ]
    .into_iter()
    .map(|(at, end, text)| booki_estudio::notes::Caption {
        at,
        end,
        text: text.into(),
    })
    .collect();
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
        windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1);
        UpdateWindow(hwnd);
        let mut r = RECT::default();
        GetClientRect(hwnd, &mut r);
        let (w, h) = (r.right, r.bottom);
        let top = APP.with(|app| app.borrow().as_ref().unwrap().top());
        let take = |file| {
            CAPTURE.set(true);
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            let frame = FRAME
                .with(|cell| cell.borrow_mut().take())
                .expect("Direct2D frame");
            super::pictures::png(file, w, h, &frame);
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
        // Exercise a resize on a live swap chain and inspect the new layout.
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            1456,
            939,
            SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
        );
        UpdateWindow(hwnd);
        GetClientRect(hwnd, &mut r);
        let (w, h) = (r.right, r.bottom);
        let top = APP.with(|app| app.borrow().as_ref().unwrap().top());
        let take = |file| {
            SendMessageW(hwnd, WM_MOUSEMOVE, 0, 0);
            CAPTURE.set(true);
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            let frame = FRAME
                .with(|cell| cell.borrow_mut().take())
                .expect("resized frame");
            super::pictures::png(file, w, h, &frame);
        };
        click(hwnd, 39, top + ROW + 21);
        assert!(check(|ui| ui.clips[ui.selected].audio));
        click(hwnd, 242, top - 138);
        click(hwnd, 125, 84);
        click(hwnd, 65, 224);
        assert!(check(|ui| ui.text_panel && ui.player.pos == 2100));
        pump_until(|ui| ui.player.ready());
        take("text.png");
        click(hwnd, 53, 84);
        click(hwnd, 58, 214);
        click(hwnd, w - 58, 88);
        assert!(check(|ui| ui.animation && ui.selected == 0));
        click(hwnd, w - 36, 130);
        pump_until(|ui| ui.player.ready());
        assert!(check(|ui| ui.player.pos == 2600));
        let p = |x: i32, y: i32| ((y << 16) | x) as isize;
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, p(w - 114, 166));
        SendMessageW(hwnd, WM_MOUSEMOVE, 1, p(w - 132, 166));
        SendMessageW(hwnd, WM_LBUTTONUP, 0, p(w - 132, 166));
        assert!(check(|ui| ui.clips[0].key(2600).zoom == 82));
        pump_until(|ui| ui.player.ready());
        take("inspector.png");
        click(hwnd, w - 170, 302);
        assert!(check(|ui| ui.graph_open));
        take("motion.png");
        click(hwnd, w - 139, top - 57);
        assert!(check(|ui| ui.stride() == 1));
        pump_until(|ui| ui.film.pending.is_none() && ui.film.strips.iter().any(|s| s.stride == 1));
        take("zoom.png");
        click(hwnd, w - 45, top - 57);
        click(hwnd, 39, top + ROW + 21);
        assert!(check(|ui| !ui.clips[ui.selected].video));
        pump_until(|ui| ui.film.pending.is_none() && ui.film.strips.iter().any(|s| s.stride > 1));
        take("audio.png");
        SendMessageW(hwnd, WM_KEYDOWN, 70, 0);
        assert!(check(|ui| ui.focus_view));
        pump_until(|ui| ui.player.ready());
        assert!(check(|ui| ui
            .player
            .current
            .as_ref()
            .is_some_and(|v| v.w == 1280 && v.h == 720 && v.pcm.is_empty())));
        take("format.png");
        SendMessageW(hwnd, WM_KEYDOWN, 27, 0);
        assert!(check(|ui| !ui.focus_view));
        click(hwnd, w - 346, 27);
        assert!(check(|ui| ui.layout.swapped));
        let drag = |x, y, end_x, end_y| {
            SendMessageW(hwnd, WM_LBUTTONDOWN, 1, p(x, y));
            SendMessageW(hwnd, WM_MOUSEMOVE, 1, p(end_x, end_y));
            SendMessageW(hwnd, WM_LBUTTONUP, 0, p(end_x, end_y));
        };
        drag(220, 150, 270, 150);
        drag(w / 2, top - 82, w / 2, top - 36);
        assert!(check(|ui| ui.side() == 50 && ui.top() == top + 46));
        let y = top + 46 + ROW + 39;
        drag(375, y, 375, y + 10);
        assert!(check(|ui| ui.clips[ui.selected].gain == 50));
        pump_until(|ui| ui.player.ready());
        take("layout.png");
        click(hwnd, w - 303, 27);
        assert!(check(|ui| !ui.layout.swapped
            && !ui.layout.manual_width
            && ui.top() == top));
        // Exercise F11 on the runner, then size the real borderless swap chain
        // to a QHD work surface even on a small virtual display.
        SendMessageW(hwnd, WM_KEYDOWN, 122, 0);
        assert!(check(|ui| ui.restore.is_some()));
        SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            2560,
            1440,
            SWP_NOZORDER | SWP_NOACTIVATE,
        );
        InvalidateRect(hwnd, null(), 0);
        UpdateWindow(hwnd);
        GetClientRect(hwnd, &mut r);
        assert_eq!((r.right, r.bottom), (2560, 1440));
        let snap = |file| {
            if !matches!(file, "qhd-drop.png" | "f060.png" | "f061.png" | "f066.png") {
                SendMessageW(hwnd, WM_MOUSEMOVE, 0, 0);
            }
            CAPTURE.set(true);
            InvalidateRect(hwnd, null(), 0);
            UpdateWindow(hwnd);
            let frame = FRAME.with(|cell| cell.borrow_mut().take()).unwrap();
            assert_eq!(frame.len(), 2560 * 1440 * 4);
            super::pictures::png(file, 2560, 1440, &frame);
        };
        let point = |x: i32, y: i32| {
            APP.with(|app| {
                let state = app.borrow();
                let ui = state.as_ref().unwrap();
                (ui.physical(x), ui.physical(y))
            })
        };
        let press = |id: usize| {
            let (px, py) = APP.with(|app| {
                let state = app.borrow();
                let ui = state.as_ref().unwrap();
                let r = ui
                    .control_area(id)
                    .unwrap_or_else(|| panic!("missing control {id}"));
                ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
            });
            let (x, y) = point(px, py);
            click(hwnd, x, y);
        };
        press(16);
        pump_until(|ui| ui.library.as_ref().is_some_and(library::Library::ready));
        SendMessageW(hwnd, WM_KEYDOWN, 39, 0);
        assert!(check(|ui| ui.library.as_ref().unwrap().selection == 1));
        let browse = |id: usize| {
            let (x, y) = APP.with(|app| {
                let state = app.borrow();
                let ui = state.as_ref().unwrap();
                let r = library::Library::boxes(ui.width, ui.height)[id];
                ((r.left + r.right) / 2, (r.top + r.bottom) / 2)
            });
            let (x, y) = point(x, y);
            click(hwnd, x, y);
        };
        snap("library.png");
        browse(13);
        assert!(check(|ui| ui.library.as_ref().unwrap().count() > 0));
        browse(13);
        browse(1);
        assert!(check(|ui| ui.library.as_ref().unwrap().selection == 1));
        SendMessageW(hwnd, WM_CHAR, 'u' as usize, 0);
        assert!(check(|ui| ui.library.as_ref().unwrap().count() == 3));
        SendMessageW(hwnd, WM_KEYDOWN, 27, 0);
        press(19);
        press(201);
        press(67);
        press(73);
        press(75);
        press(27);
        pump_until(|ui| ui.player.ready());
        assert!(check(|ui| ui.notes.burn
            && ui.notes.grade.lift == 4
            && ui.notes.grade.grain == 6
            && ui.notes.grade.face
                == booki_estudio::cinema::Type::Editorial));
        pump_until(|ui| {
            ui.film.pending.is_none()
                && ui
                    .film
                    .strips
                    .iter()
                    .any(|s| s.stride == ui.stride() && !s.frames.is_empty())
        });
        press(93);
        assert!(check(|ui| ui.notes.grade.motion == 2));
        snap("qhd-text.png");
        press(91);
        press(3001);
        press(3004);
        assert!(check(|ui| ui.grade.open && ui.notes.grade.color.enabled()));
        press(3029);
        press(3030);
        pump_until(|ui| ui.player.ready());
        assert!(check(
            |ui| ui.notes.grade.glow > 0 && ui.notes.grade.vignette > 0
        ));
        snap("color.png");
        press(3009);
        assert!(check(|ui| ui.grade.compare));
        snap("before.png");
        press(3009);
        press(3011);
        press(3005);
        snap("rgb.png");
        press(3032);
        press(3002);
        press(75);
        pump_until(|ui| ui.player.ready());
        press(18);
        press(101);
        assert!(check(|ui| ui.clips[ui.selected].video));
        let (start, end) = APP.with(|app| {
            let state = app.borrow();
            let ui = state.as_ref().unwrap();
            let r = ui.control_area(80).unwrap();
            let clip = &ui.clips[ui.selected];
            let (a, b) = ui.bounds(clip);
            let row = clip.track.unwrap() as i32 - ui.scroll as i32;
            (
                ((r.left + r.right) / 2, (r.top + r.bottom) / 2),
                ((a + b) / 2, ui.top() + row * ROW + 24),
            )
        });
        let (sx, sy) = point(start.0, start.1);
        let (ex, ey) = point(end.0, end.1);
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, p(sx, sy));
        SendMessageW(hwnd, WM_MOUSEMOVE, 1, p(ex, ey));
        assert!(check(
            |ui| ui.entry_drag.is_some() && ui.transition_at(end.0, end.1) == Some(ui.selected)
        ));
        snap("qhd-drop.png");
        SendMessageW(hwnd, WM_LBUTTONUP, 0, p(ex, ey));
        assert!(check(|ui| ui.entry_drag.is_none()
            && ui.clips[ui.selected].entry
                == booki_estudio::cinema::Entry::Dissolve));
        press(84);
        pump_until(|ui| ui.player.ready());
        assert!(check(|ui| ui.clips[ui.selected].entry
            == booki_estudio::cinema::Entry::Dissolve
            && ui.clips[ui.selected].entry_ms == 700));
        snap("qhd-transition.png");
        press(100);
        if !check(|ui| ui.animation) {
            press(39);
        }
        if check(|ui| ui.graph_open) {
            press(54);
        }
        press(59);
        pump_until(|ui| ui.player.ready());
        snap("qhd-inspector.png");
        press(54);
        press(38);
        pump_until(|ui| ui.film.pending.is_none() && ui.film.strips.iter().any(|s| s.stride == 1));
        snap("qhd-curve.png");
        press(13);
        press(64);
        assert!(check(|ui| ui.layout.preview == 60));
        press(6);
        pump_until(|ui| {
            ui.player.playing
                && ui.player.current.as_ref().is_some_and(|v| v.rate == 60)
                && ui.player.measured > 0
                && ui.player.pos > 3900
        });
        check(|ui| {
            let v = ui.player.current.as_ref().unwrap();
            println!(
                "Editor playback: {}x{} stream {} fps, {} fps presented, chunk {} ms",
                v.w,
                v.h,
                v.rate,
                ui.player.measured,
                v.end - v.at
            );
            true
        });
        snap("qhd-play.png");
        press(6);
        SendMessageW(hwnd, WM_KEYDOWN, 70, 0);
        pump_until(|ui| ui.player.ready());
        snap("qhd-focus.png");
        SendMessageW(hwnd, WM_KEYDOWN, 27, 0);
        APP.with(|app| {
            let mut app = app.borrow_mut();
            let ui = app.as_mut().unwrap();
            ui.clips = tracks;
            ui.notes = booki_estudio::notes::Notes {
                sixty: true,
                ..Default::default()
            };
            ui.selected = 2;
            ui.scroll = 0;
            ui.media_scroll = 0;
            ui.animation = false;
            ui.graph_open = false;
            ui.film = Default::default();
            ui.player = Default::default();
            ui.zoom = 1;
            ui.fit();
            ui.seek(hwnd, 1000, false);
        });
        pump_until(|ui| {
            ui.player.ready() && ui.film.waves.len() == 3 && !ui.film.strips.is_empty()
        });
        let top = APP.with(|app| app.borrow().as_ref().unwrap().top());
        let button = |x, y| {
            let (x, y) = point(x, y);
            click(hwnd, x, y);
        };
        button(81, top + 38);
        assert!(check(|ui| ui.clips[0].muted));
        button(81, top + 38);
        button(112, top + 2 * ROW + 38);
        assert!(check(|ui| ui.solo == Some(2) && !ui.clips[0].muted));
        pump_until(|ui| ui.player.ready());
        snap("qhd-mix.png");
        button(112, top + 2 * ROW + 38);
        press(38);
        pump_until(|ui| {
            ui.player.ready()
                && ui.film.pending.is_none()
                && ui.film.strips.iter().any(|s| s.stride == 1)
        });
        let coordinate = |f: u64| {
            let x = APP.with(|app| {
                let app = app.borrow();
                let ui = app.as_ref().unwrap();
                ui.px(ui.notes.time(f)) + 14
            });
            let (x, y) = point(x, top + ROW + 16);
            p(x, y)
        };
        SendMessageW(hwnd, WM_LBUTTONDOWN, 1, coordinate(60));
        for (index, file) in [(60, "f060.png"), (61, "f061.png"), (66, "f066.png")] {
            SendMessageW(hwnd, WM_MOUSEMOVE, 1, coordinate(index));
            pump_until(|ui| {
                ui.player.ready()
                    && ui.scrub.is_some()
                    && ui
                        .player
                        .current
                        .as_ref()
                        .is_some_and(|v| v.w == 640 && v.at == 1000)
            });
            assert!(check(|ui| {
                let v = ui.player.current.as_ref().unwrap();
                ui.player.pos == ui.notes.time(index) && v.sample(ui.player.pos) == index - 60
            }));
            snap(file);
        }
        SendMessageW(hwnd, WM_LBUTTONUP, 0, coordinate(66));
        pump_until(|ui| ui.player.ready());
        SendMessageW(hwnd, WM_KEYDOWN, 39, 0);
        pump_until(|ui| ui.player.ready() && ui.player.pos == ui.notes.time(67));
        snap("f067.png");
        press(38);
        press(97);
        assert!(check(|ui| ui.proxies.panel));
        let (cw, ch) = APP.with(|app| {
            let app = app.borrow();
            let ui = app.as_ref().unwrap();
            (ui.width / 2, ui.height / 2)
        });
        button(cw - 140, ch + 76);
        pump_until(|ui| !ui.proxies.busy);
        assert!(check(|ui| ui.proxies.enabled));
        snap("proxy.png");
        SendMessageW(hwnd, WM_KEYDOWN, 27, 0);
        press(3100);
        assert!(check(|ui| ui.mixer.open));
        let (graph, strip, b) = APP.with(|app| {
            let app = app.borrow();
            let ui = app.as_ref().unwrap();
            (ui.mix_graph(), ui.strips()[0].1, ui.top() - 162)
        });
        button(strip.left + 31, strip.top + 66);
        button(strip.left + 55, (strip.top + 100 + strip.bottom - 71) / 2);
        assert!(check(
            |ui| ui.clips[0].mix.pan < 0 && ui.clips[0].mix.level < 80
        ));
        let ww = graph.right - graph.left;
        button(graph.left + 30, b - 20);
        button(graph.left + ww / 3, b - 20);
        for (t, g) in [(33, 115), (46, 45), (62, 45), (72, 123)] {
            button(
                graph.left + t * ww / 100,
                graph.bottom - g * (graph.bottom - graph.top) / 200,
            );
        }
        assert!(check(|ui| ui.clips[0].mix.points.len() == 8));
        pump_until(|ui| ui.player.ready());
        snap("automation.png");
        press(6);
        pump_until(|ui| ui.player.playing && ui.player.pos > 1390 && ui.player.peaks()[0] > 0);
        snap("mixer.png");
        press(6);
        press(3000);
        assert!(check(|ui| !ui.mixer.open));
        pump_until(|ui| ui.player.ready());
        assert!(check(
            |ui| ui.player.pos == ui.notes.time(ui.notes.frame(ui.player.pos))
        ));
        snap("mix-edit.png");
        APP.with(|app| {
            let mut state = app.borrow_mut();
            let ui = state.as_mut().unwrap();
            ui.notes = Notes::default();
            ui.clips.clear();
            ui.media_scroll = 0;
            ui.scroll = 0;
            ui.zoom = 1;
            ui.selected = 0;
            ui.player = Default::default();
            ui.film = Default::default();
            ui.fit();
            ui.background(hwnd, 0x152341);
        });
        shell_drop(hwnd, &files);
        pump_until(|ui| ui.job.is_none());
        assert!(check(|ui| ui.clips.len() == 3
            && !ui.clips[1].still_image()
            && ui.clips[2].still_image()
            && ui.clips[2].track == Some(2)));
        APP.with(|app| app.borrow_mut().as_mut().unwrap().action(hwnd, 1));
        assert!(check(|ui| ui.clips.len() == 1));
        shell_drop(hwnd, &files[1..]);
        pump_until(|ui| ui.job.is_none() && ui.player.ready());
        assert!(check(|ui| ui.clips.len() == 2 && ui.selected == 1));
        snap("green.png");
        press(99);
        assert!(check(|ui| ui.clips[1].chroma == 20));
        pump_until(|ui| ui.player.ready());
        snap("keyed.png");
        SendMessageW(hwnd, WM_KEYDOWN, 122, 0);
        assert!(check(|ui| ui.restore.is_none()));
        DestroyWindow(hwnd);
        UnregisterClassW(name.as_ptr(), instance);
    }
    APP.with(|state| state.borrow_mut().take());
}
