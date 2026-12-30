//! Jobs stay separate from rendering, project history and media export.
use super::*;
use booki_estudio::timeline::Proxy;
#[derive(Default)]
pub(super) struct Proxies {
    ready: Vec<Proxy>,
    pub enabled: bool,
    pub panel: bool,
    pub busy: bool,
    cancel: Arc<AtomicBool>,
    rx: Option<Receiver<io::Result<Proxy>>>,
    errors: usize,
    total: usize,
    count: usize,
}
impl Drop for Proxies {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed)
    }
}
impl Proxies {
    pub fn copies(&self) -> Vec<Proxy> {
        if self.enabled {
            self.ready.clone()
        } else {
            vec![]
        }
    }
    pub fn label(&self) -> &'static str {
        if self.busy {
            "Creando…"
        } else if self.enabled && !self.ready.is_empty() {
            "Proxy · Sí"
        } else {
            "Proxies"
        }
    }
}
impl Editor {
    pub fn start_proxies(&mut self, hwnd: HWND) {
        let Some(dir) = storage::root().map(|d| d.join("proxies")) else {
            return;
        };
        let clips: Vec<_> = self
            .clips
            .iter()
            .filter(|c| c.video && !c.still_image())
            .cloned()
            .collect();
        if clips.is_empty() || self.proxies.busy {
            return;
        }
        let exe = self.exe.clone();
        let (tx, rx) = mpsc::channel();
        let cancel = Arc::new(AtomicBool::new(false));
        let p = &mut self.proxies;
        p.busy = true;
        p.total = clips.len();
        p.count = 0;
        p.errors = 0;
        p.enabled = true;
        p.ready.clear();
        p.rx = Some(rx);
        p.cancel = cancel.clone();
        unsafe {
            SetTimer(hwnd, 9, 160, None);
        }
        std::thread::spawn(move || {
            let mut done: Vec<Proxy> = vec![];
            for clip in clips {
                if cancel.load(Ordering::Relaxed) {
                    break;
                }
                let copy = if let Some(p) = done.iter().find(|p| p.applies(&clip)) {
                    Ok(p.clone())
                } else {
                    Proxy::build(&exe, &clip, &dir, &cancel)
                };
                if let Ok(p) = &copy {
                    done.push(p.clone())
                }
                if tx.send(copy).is_err() {
                    break;
                }
            }
        });
    }
    pub fn check_copies(&mut self, hwnd: HWND) {
        let p = &mut self.proxies;
        if let Some(rx) = &p.rx {
            loop {
                match rx.try_recv() {
                    Ok(result) => {
                        p.count += 1;
                        match result {
                            Ok(copy) => p.ready.push(copy),
                            Err(_) => p.errors += 1,
                        }
                    }
                    Err(mpsc::TryRecvError::Empty) => return,
                    Err(_) => break,
                }
            }
        }
        p.busy = false;
        p.rx = None;
        p.enabled = !p.ready.is_empty();
        unsafe {
            KillTimer(hwnd, 9);
        }
        self.status = if p.errors > 0 || p.cancel.load(Ordering::Relaxed) {
            "Proxies incompletos. Los clips pendientes usan originales."
        } else {
            "Proxies listos para la próxima reproducción. Exportación con originales."
        };
    }
    fn proxy_box(&self) -> RECT {
        rect((self.width - 492) / 2, (self.height - 304) / 2, 492, 304)
    }
    pub fn proxy_overlay(&self, c: Canvas) {
        let p = &self.proxies;
        let box_ = self.proxy_box();
        let (x, y) = (box_.left + 24, box_.top + 18);
        c.tint(rect(0, 0, self.width, self.height), BG, 0, 0.65);
        c.surface(box_, PANEL, LINE, 16);
        c.text(rect(x, y, 350, 33), "Proxies locales", INK, -23);
        c.center(rect(x + 408, y, 36, 32), "×", DIM, 21);
        c.text(
            rect(x, y + 42, 448, 25),
            "Copias ligeras para reproducir y recorrer la secuencia.",
            INK,
            15,
        );
        c.text(
            rect(x, y + 68, 448, 24),
            "Audio y exportación siempre desde los originales.",
            DIM,
            14,
        );
        let count = p.ready.len();
        let size = Proxy::total(&p.ready) as f64 / 1048576.;
        let label = if p.busy {
            format!("Procesando  ·  {} de {}", p.count, p.total)
        } else {
            format!(
                "{}    ·    {:.2} MiB",
                if count == 1 {
                    "1 clip preparado".into()
                } else {
                    format!("{count} clips preparados")
                },
                size
            )
        };
        c.text(rect(x, y + 104, 440, 25), &label, GOLD, -14);
        c.block(rect(x, y + 140, 444, 5), LINE, 2);
        c.block(
            rect(x, y + 140, (444 * count / p.total.max(1)) as i32, 5),
            GOLD,
            2,
        );
        c.text(
            rect(x, y + 155, 445, 24),
            if p.errors > 0 {
                "Alguna copia falló. Se mantiene el original."
            } else {
                "H.264  ·  Hasta 960 px  ·  Caché de 4 GiB"
            },
            DIM,
            13,
        );
        for (i, label) in [
            if p.busy {
                "Cancelar"
            } else {
                "Preparar vídeos"
            },
            if p.enabled {
                "Usar originales"
            } else {
                "Usar proxies"
            },
            "Vaciar caché",
        ]
        .into_iter()
        .enumerate()
        {
            let r = rect(x + i as i32 * 152, y + 194, 140, 38);
            c.block(r, if i == 0 { GOLD } else { CARD }, 8);
            c.center(
                r,
                label,
                if i == 0 {
                    BG
                } else if p.busy || i == 1 && count == 0 {
                    DIM
                } else {
                    INK
                },
                -14,
            )
        }
        c.text(
            rect(x, y + 244, 444, 24),
            "Puedes cerrar este panel y seguir editando.",
            DIM,
            13,
        );
    }
    pub fn proxy_click(&mut self, hwnd: HWND, x: i32, y: i32) {
        let r = self.proxy_box();
        let (xx, yy) = (x - r.left - 24, y - r.top - 18);
        if !inside(r, x, y) || (xx > 402 && yy < 40) {
            self.proxies.panel = false;
            return;
        }
        if !(194..232).contains(&yy) {
            return;
        }
        match xx {
            0..140 if self.proxies.busy => self.proxies.cancel.store(true, Ordering::Relaxed),
            0..140 => self.start_proxies(hwnd),
            152..292 if !self.proxies.busy && !self.proxies.ready.is_empty() => {
                self.proxies.enabled = !self.proxies.enabled;
                if self.player.playing {
                    self.seek(hwnd, self.player.pos, true);
                }
            }
            304..444
                if !self.proxies.busy
                    && unsafe {
                        MessageBoxW(hwnd,wide("¿Eliminar las copias ligeras de todos los proyectos? Se conservan los originales.").as_ptr(),wide("Proxies locales").as_ptr(),MB_YESNO|MB_DEFBUTTON2)
                    } == IDYES =>
            {
                self.proxies = Default::default();
                self.player.pause(hwnd);
                self.job(hwnd, || storage::clear_proxies().map(|_| Done::Cleared));
            }
            _ => {}
        }
    }
}
