//! Read only recognized takes, one page at a time. Dropping the receiver
//! cancels outstanding thumbnails without blocking the window procedure.
use super::*;
use booki_estudio::timeline::Cover;
const PAGE: usize = 6;
pub(super) struct Library {
    pub items: Vec<PathBuf>,
    pub page: usize,
    pub thumbs: Vec<Option<Cover>>,
    pending: Option<Receiver<Event>>,
    pub hot: Option<usize>,
}
enum Event {
    Paths(Vec<PathBuf>),
    Image(usize, Option<Cover>),
}
impl Library {
    pub fn start(hwnd: HWND, exe: PathBuf, page: usize) -> Self {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let Some(dir) = std::env::var_os("PULSO_LIBRARY")
                .map(PathBuf::from)
                .filter(|p| p.is_absolute())
            else {
                return;
            };
            let paths = storage::takes(&dir);
            let work = paths
                .iter()
                .skip(page * PAGE)
                .take(PAGE)
                .cloned()
                .collect::<Vec<_>>();
            if tx.send(Event::Paths(paths)).is_err() {
                return;
            }
            for (i, path) in work.into_iter().enumerate() {
                let cover = Cover::open(&exe, &path).ok();
                if tx.send(Event::Image(i, cover)).is_err() {
                    break;
                }
            }
        });
        unsafe {
            SetTimer(hwnd, 8, 80, None);
        }
        Self {
            items: vec![],
            page,
            thumbs: (0..PAGE).map(|_| None).collect(),
            pending: Some(rx),
            hot: None,
        }
    }
    pub fn poll(&mut self, hwnd: HWND) {
        if let Some(rx) = &self.pending {
            loop {
                match rx.try_recv() {
                    Ok(Event::Paths(p)) => self.items = p,
                    Ok(Event::Image(i, clip)) => self.thumbs[i] = clip,
                    Err(mpsc::TryRecvError::Empty) => return,
                    Err(_) => break,
                }
            }
        }
        self.pending = None;
        unsafe {
            KillTimer(hwnd, 8);
        }
    }
    fn boxes(w: i32, h: i32) -> [RECT; 9] {
        let (x, y) = ((w - 876) / 2, (h - 530) / 2);
        std::array::from_fn(|i| match i {
            6 => rect(x + 813, y + 17, 40, 34),
            7 => rect(x + 751, y + 476, 44, 34),
            8 => rect(x + 806, y + 476, 44, 34),
            _ => rect(
                x + 25 + 279 * (i % 3) as i32,
                y + 74 + 199 * (i / 3) as i32,
                266,
                186,
            ),
        })
    }
    pub fn hit(&self, w: i32, h: i32, x: i32, y: i32) -> Option<usize> {
        Self::boxes(w, h).into_iter().position(|r| inside(r, x, y))
    }
    pub fn draw(&self, c: Canvas, w: i32, h: i32) {
        let (x, y) = ((w - 876) / 2, (h - 530) / 2);
        c.surface(rect(x, y, 876, 530), PANEL, LINE, 18);
        c.icon(rect(x + 21, y + 14, 36, 38), "\u{e8b9}", GOLD, 20);
        c.text(rect(x + 65, y + 14, 480, 38), "Tomas de Pulso", INK, -21);
        c.block(rect(x + 26, y + 59, 824, 1), LINE, 0);
        if self.items.is_empty() {
            c.center(
                rect(x + 26, y + 140, 824, 200),
                if self.pending.is_some() {
                    "Buscando tomas…"
                } else {
                    "Aquí aparecerán las tomas de la carpeta elegida en Pulso."
                },
                DIM,
                16,
            );
        }
        for (i, r) in Self::boxes(w, h).into_iter().enumerate() {
            let hot = self.hot == Some(i);
            if i >= PAGE {
                let enabled = match i {
                    7 => self.page > 0,
                    8 => (self.page + 1) * PAGE < self.items.len(),
                    _ => true,
                };
                c.block(r, if hot && enabled { LINE } else { CARD }, 8);
                c.icon(
                    r,
                    ["\u{e711}", "\u{e76b}", "\u{e76c}"][i - PAGE],
                    if enabled { INK } else { LINE },
                    15,
                );
            } else if let Some(path) = self.items.get(self.page * PAGE + i) {
                c.surface(r, CARD, if hot { GOLD } else { LINE }, 10);
                let (a, b) = (r.left, r.top);
                let image = rect(a + 9, b + 9, 248, 139);
                c.block(image, BG, 5);
                if let Some(clip) = &self.thumbs[i] {
                    c.image(image, &clip.pixels, Cover::WIDTH, Cover::HEIGHT);
                    c.block(rect(a + 168, b + 116, 80, 24), BG, 5);
                    c.center(
                        rect(a + 168, b + 116, 80, 24),
                        &format!("{:.1} s", clip.duration_ms as f32 / 1000.),
                        INK,
                        -12,
                    );
                } else {
                    c.center(
                        image,
                        if self.pending.is_some() {
                            "…"
                        } else {
                            "Sin vista previa"
                        },
                        DIM,
                        14,
                    );
                }
                let name = path.file_stem().unwrap_or_default().to_string_lossy();
                let (title, take) = name.rsplit_once(" · ").unwrap_or((&name, ""));
                c.text(rect(a + 11, b + 150, 162, 30), title, INK, -12);
                c.center(rect(a + 170, b + 150, 90, 30), take, GOLD, -12);
            }
        }
        c.text(rect(x+26,y+474,710,39),&format!("{} tomas     /     Página {} de {}      ·      Pulsa una miniatura para añadirla al final.",self.items.len(),self.page+1,self.items.len().div_ceil(PAGE).max(1)),DIM,13);
    }
}
impl Editor {
    pub fn browse(&mut self, hwnd: HWND, x: i32, y: i32) {
        let Some(lib) = &self.library else { return };
        let Some(i) = lib.hit(self.width, self.height, x, y) else {
            return;
        };
        let page = lib.page;
        match i {
            6 => self.close_library(hwnd),
            7 | 8 => {
                if i == 7 && page == 0 || i == 8 && (page + 1) * PAGE >= lib.items.len() {
                    return;
                }
                self.library = Some(Library::start(
                    hwnd,
                    self.exe.clone(),
                    if i == 7 { page - 1 } else { page + 1 },
                ));
            }
            _ => {
                let Some(path) = lib.items.get(page * PAGE + i).cloned() else {
                    return;
                };
                self.close_library(hwnd);
                if self.clips.len() >= MAX {
                    self.status = "Límite de 48 fragmentos.";
                    return;
                }
                let exe = self.exe.clone();
                let at = length(&self.clips);
                self.status = "Añadiendo la toma…";
                self.job(hwnd, move || {
                    let mut c = Clip::open(&exe, &path, false)?;
                    c.peaks = storage::waveform(&c, &path, &exe)?.into();
                    c.at = at;
                    c.track = Some(0);
                    Ok(Done::Clip(c))
                });
            }
        }
    }
    pub fn close_library(&mut self, hwnd: HWND) {
        self.library = None;
        unsafe {
            KillTimer(hwnd, 8);
        }
    }
}

#[cfg(test)]
impl Library {
    pub fn fixture(exe: &std::path::Path, path: &std::path::Path) -> Self {
        let thumbs: Vec<_> = (0..2)
            .map(|_| Some(Cover::open(exe, path).unwrap()))
            .collect();
        let items = (1..=thumbs.len())
            .map(|i| PathBuf::from(format!("Ensayo · 18-04 · Toma {i:03}.mp4")))
            .collect();
        Self {
            items,
            page: 0,
            thumbs,
            pending: None,
            hot: Some(0),
        }
    }
}
