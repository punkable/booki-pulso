//! Scan the session tree once. Only decode visible, uncached covers. A new
//! query drops the old receiver and cancels work beyond the current frame.
use super::*;
use booki_estudio::timeline::Cover;
use std::{collections::HashMap, path::Path};
const PAGE: usize = 6;
struct Take {
    path: PathBuf,
    title: String,
    key: String,
}
impl Take {
    fn new(path: PathBuf) -> Self {
        let title = path
            .file_stem()
            .unwrap_or_default()
            .to_string_lossy()
            .into_owned();
        let key = title.to_lowercase();
        Self { title, key, path }
    }
}
struct Page {
    work: Vec<(usize, PathBuf)>,
    result: mpsc::Sender<Event>,
}
pub(super) struct Library {
    pages: mpsc::Sender<Page>,
    items: Vec<Take>,
    filtered: Vec<usize>,
    pub selection: usize,
    cache: HashMap<usize, Option<Cover>>,
    pending: Option<Receiver<Event>>,
    query: String,
    names: bool,
    pub hot: Option<usize>,
}
enum Event {
    Paths(Vec<Take>),
    Image(usize, Option<Cover>),
}
fn area(w: i32, h: i32) -> RECT {
    let width = (w - 116).clamp(965, 1450);
    let height = (h - 100).clamp(506, 790);
    rect((w - width) / 2, (h - height) / 2, width, height)
}
impl Library {
    pub fn start(hwnd: HWND, exe: PathBuf, root: Option<PathBuf>) -> Self {
        let (tx, rx) = mpsc::channel();
        let (pages, requests) = mpsc::channel::<Page>();
        std::thread::spawn(move || {
            let Some(dir) = root.filter(|p| p.is_absolute()) else {
                return;
            };
            let takes = storage::takes(&dir).into_iter().map(Take::new).collect();
            if tx.send(Event::Paths(takes)).is_err() {
                return;
            }
            drop(tx);
            // One worker per open library. Typing while FFmpeg is busy
            // supersedes queued pages without starting more processes.
            while let Ok(page) = requests.recv() {
                let latest = requests.try_iter().last().unwrap_or(page);
                for (i, path) in latest.work {
                    let cover = Cover::open(&exe, &path).ok();
                    if latest.result.send(Event::Image(i, cover)).is_err() {
                        break;
                    }
                }
            }
        });
        unsafe {
            SetTimer(hwnd, 8, 60, None);
        }
        Self {
            pages,
            items: vec![],
            filtered: vec![],
            selection: 0,
            cache: HashMap::new(),
            pending: Some(rx),
            query: String::new(),
            names: false,
            hot: None,
        }
    }
    fn page(&self) -> usize {
        self.selection / PAGE
    }
    fn populate(&mut self, hwnd: HWND) {
        if self.items.is_empty() {
            return;
        }
        let visible = self
            .filtered
            .iter()
            .skip(self.page() * PAGE)
            .take(PAGE)
            .copied()
            .collect::<Vec<_>>();
        if self.cache.len() > PAGE * 3 {
            self.cache.retain(|i, _| visible.contains(i));
        }
        let work = visible
            .iter()
            .filter(|i| !self.cache.contains_key(i))
            .map(|&i| (i, self.items[i].path.clone()))
            .collect::<Vec<_>>();
        self.pending = None;
        if work.is_empty() {
            unsafe {
                KillTimer(hwnd, 8);
            }
            return;
        }
        let (tx, rx) = mpsc::channel();
        self.pending = Some(rx);
        let _ = self.pages.send(Page { work, result: tx });
        unsafe {
            SetTimer(hwnd, 8, 70, None);
        }
    }
    fn refresh(&mut self, hwnd: HWND) {
        let filter = self.query.to_lowercase();
        self.filtered = (0..self.items.len())
            .filter(|&i| self.items[i].key.contains(&filter))
            .collect();
        if self.names {
            self.filtered
                .sort_by(|&a, &b| self.items[a].key.cmp(&self.items[b].key));
        }
        self.selection = 0;
        self.populate(hwnd);
    }
    pub fn poll(&mut self, hwnd: HWND) {
        while let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(Event::Paths(paths)) => {
                    self.items = paths;
                    self.refresh(hwnd);
                }
                Ok(Event::Image(i, img)) => {
                    self.cache.insert(i, img);
                }
                Err(mpsc::TryRecvError::Empty) => return,
                Err(_) => break,
            }
        }
        self.pending = None;
        unsafe {
            KillTimer(hwnd, 8);
        }
    }
    fn boxes(w: i32, h: i32) -> [RECT; 12] {
        let r = area(w, h);
        let (x, y) = (r.left + 26, r.top + 111);
        let width = (r.right - r.left - 88) / 4;
        let height = (r.bottom - 64 - y - 12) / 2;
        std::array::from_fn(|i| match i {
            6 => rect(r.right - 64, r.top + 17, 38, 34),
            7 => rect(r.right - 115, r.bottom - 52, 40, 34),
            8 => rect(r.right - 66, r.bottom - 52, 40, 34),
            9 => rect(r.right - 26 - width, r.bottom - 111, width, 41),
            10 => rect(r.right - 235, r.top + 17, 150, 34),
            11 => rect(r.right - 64, r.top + 64, 38, 32),
            _ => rect(
                x + (width + 12) * (i % 3) as i32,
                y + (height + 12) * (i / 3) as i32,
                width,
                height,
            ),
        })
    }
    pub fn hit(&self, w: i32, h: i32, x: i32, y: i32) -> Option<usize> {
        Self::boxes(w, h).into_iter().position(|r| inside(r, x, y))
    }
    fn cover(&self, c: Canvas, index: usize, r: RECT) {
        c.block(r, BG, 6);
        if let Some(Some(cover)) = self.cache.get(&index) {
            let w = (r.right - r.left).min((r.bottom - r.top) * 16 / 9);
            let h = w * 9 / 16;
            c.image(
                rect((r.left + r.right - w) / 2, (r.top + r.bottom - h) / 2, w, h),
                &cover.pixels,
                Cover::WIDTH,
                Cover::HEIGHT,
            );
            let badge = rect(r.right - 79, r.bottom - 30, 71, 23);
            c.tint(badge, 0, 6, 0.8);
            c.center(
                badge,
                &format!(
                    "{:02}:{:02}",
                    cover.duration_ms / 60000,
                    cover.duration_ms / 1000 % 60
                ),
                INK,
                -13,
            );
        } else {
            c.center(
                r,
                if self.pending.is_some() {
                    "Cargando…"
                } else {
                    "Sin imagen"
                },
                DIM,
                13,
            );
        }
    }
    pub fn draw(&self, c: Canvas, w: i32, h: i32) {
        let r = area(w, h);
        let (x, y) = (r.left + 26, r.top);
        c.surface(r, PANEL, LINE, 18);
        c.icon(rect(x, y + 15, 27, 38), "\u{e8b9}", GOLD, 21);
        c.text(rect(x + 38, y + 14, 214, 38), "Tomas de Pulso", INK, -21);
        c.text(
            rect(x + 257, y + 16, 230, 35),
            &format!("{} de {} archivos", self.filtered.len(), self.items.len()),
            DIM,
            14,
        );
        let search = rect(x, y + 61, r.right - x - 26, 36);
        c.surface(search, BG, LINE, 8);
        c.icon(rect(x + 3, y + 61, 36, 36), "\u{e721}", DIM, 15);
        c.text(
            rect(x + 45, y + 61, r.right - x - 124, 36),
            if self.query.is_empty() {
                "Escribe para buscar por nombre, fecha o toma"
            } else {
                &self.query
            },
            if self.query.is_empty() { DIM } else { INK },
            14,
        );
        let boxes = Self::boxes(w, h);
        if self.filtered.is_empty() {
            c.center(
                rect(x, y + 112, r.right - x - 26, r.bottom - y - 184),
                if self.pending.is_some() {
                    "Buscando tomas…"
                } else if self.query.is_empty() {
                    "Las grabaciones de Pulso aparecerán aquí."
                } else {
                    "Sin coincidencias. Borra la búsqueda para ver todas las tomas."
                },
                DIM,
                16,
            );
        }
        for (i, cell) in boxes.into_iter().enumerate() {
            let hot = self.hot == Some(i);
            if i < PAGE {
                let row = self.page() * PAGE + i;
                let Some(&index) = self.filtered.get(row) else {
                    continue;
                };
                let active = row == self.selection;
                c.surface(
                    cell,
                    if active { 0x293240 } else { CARD },
                    if active {
                        GOLD
                    } else if hot {
                        DIM
                    } else {
                        LINE
                    },
                    11,
                );
                self.cover(
                    c,
                    index,
                    rect(
                        cell.left + 7,
                        cell.top + 7,
                        cell.right - cell.left - 14,
                        cell.bottom - cell.top - 62,
                    ),
                );
                let (name, take) = self.items[index]
                    .title
                    .rsplit_once(" · ")
                    .unwrap_or((&self.items[index].title, ""));
                let (label, date) = name.split_once(" · ").unwrap_or((name, ""));
                c.text(
                    rect(
                        cell.left + 12,
                        cell.bottom - 52,
                        cell.right - cell.left - 117,
                        26,
                    ),
                    label,
                    INK,
                    -14,
                );
                c.center(
                    rect(cell.right - 100, cell.bottom - 52, 91, 26),
                    take,
                    if active { GOLD } else { MINT },
                    -12,
                );
                c.text(
                    rect(
                        cell.left + 12,
                        cell.bottom - 29,
                        cell.right - cell.left - 24,
                        23,
                    ),
                    date,
                    DIM,
                    12,
                );
                continue;
            }
            if i == 11 && self.query.is_empty() {
                continue;
            }
            if i == 9 {
                let Some(&index) = self.filtered.get(self.selection) else {
                    continue;
                };
                let side = rect(
                    cell.left - 2,
                    y + 111,
                    cell.right - cell.left + 2,
                    cell.top - y - 119,
                );
                c.surface(side, BG, LINE, 11);
                let sx = side.left + 12;
                let sw = side.right - sx - 12;
                c.text(rect(sx, side.top + 7, sw, 30), "Selección", DIM, -13);
                let ph = (sw * 9 / 16).min(side.bottom - side.top - 114);
                self.cover(c, index, rect(sx, side.top + 43, sw, ph));
                let ty = side.top + ph + 51;
                let item = &self.items[index];
                c.text(rect(sx, ty, sw, 28), &item.title, INK, -14);
                c.text(
                    rect(sx, ty + 28, sw, 24),
                    "MP4    ·    Vídeo local",
                    MINT,
                    13,
                );
                if side.bottom - ty > 120 {
                    c.block(rect(sx, ty + 70, sw, 1), LINE, 0);
                    c.text(rect(sx, ty + 79, sw, 25), "Sesión", DIM, 12);
                    c.text(
                        rect(sx, ty + 105, sw, 24),
                        &item
                            .path
                            .parent()
                            .and_then(Path::file_name)
                            .unwrap_or_default()
                            .to_string_lossy(),
                        INK,
                        13,
                    );
                }
            }
            let enabled = match i {
                7 => self.page() > 0,
                8 => (self.page() + 1) * PAGE < self.filtered.len(),
                _ => true,
            };
            c.block(
                cell,
                if i == 9 {
                    if hot { 0xbadeff } else { GOLD }
                } else if hot && enabled {
                    LINE
                } else {
                    CARD
                },
                9,
            );
            match i {
                9 => c.center(cell, "Añadir al montaje", BG, -14),
                10 => c.center(
                    cell,
                    if self.names {
                        "Nombre A–Z"
                    } else {
                        "Más recientes"
                    },
                    INK,
                    -13,
                ),
                _ => c.icon(
                    cell,
                    match i {
                        7 => "\u{e76b}",
                        8 => "\u{e76c}",
                        _ => "\u{e711}",
                    },
                    if enabled { INK } else { LINE },
                    14,
                ),
            }
        }
        c.text(rect(x,r.bottom-52,r.right-x-174,36),&format!("Página {} de {}      ·      Flechas para elegir     /     Intro para añadir     /     Esc para cerrar",self.page()+1,self.filtered.len().div_ceil(PAGE).max(1)),DIM,13);
    }
    pub fn input(&mut self, hwnd: HWND, c: char) {
        if c == '\u{8}' {
            self.query.pop();
        } else if !c.is_control() && self.query.len() < 100 {
            self.query.push(c);
        } else {
            return;
        }
        self.refresh(hwnd);
    }
    fn shift(&mut self, hwnd: HWND, by: isize) {
        let page = self.page();
        self.selection = self
            .selection
            .saturating_add_signed(by)
            .min(self.filtered.len().saturating_sub(1));
        if self.page() != page {
            self.populate(hwnd);
        }
    }
}
impl Editor {
    pub fn library_key(&mut self, hwnd: HWND, w: usize) {
        let Some(lib) = &mut self.library else { return };
        match w {
            27 => self.close_library(hwnd),
            13 => self.add_take(hwnd),
            37 => lib.shift(hwnd, -1),
            39 => lib.shift(hwnd, 1),
            38 => lib.shift(hwnd, -3),
            40 => lib.shift(hwnd, 3),
            33 => lib.shift(hwnd, -6),
            34 => lib.shift(hwnd, 6),
            _ => {}
        }
    }
    pub fn browse(&mut self, hwnd: HWND, x: i32, y: i32) {
        let Some(lib) = &mut self.library else { return };
        let Some(i) = lib.hit(self.width, self.height, x, y) else {
            return;
        };
        match i {
            6 => self.close_library(hwnd),
            7 | 8 => {
                let next = if i == 7 {
                    lib.page().saturating_sub(1)
                } else {
                    lib.page() + 1
                };
                if next * PAGE < lib.filtered.len() && next != lib.page() {
                    lib.selection = next * PAGE;
                    lib.populate(hwnd);
                }
            }
            9 => self.add_take(hwnd),
            10 => {
                lib.names = !lib.names;
                lib.refresh(hwnd);
            }
            11 => {
                lib.query.clear();
                lib.refresh(hwnd);
            }
            _ => {
                let index = lib.page() * PAGE + i;
                if index < lib.filtered.len() {
                    lib.selection = index;
                }
            }
        }
    }
    fn add_take(&mut self, hwnd: HWND) {
        let Some(lib) = &self.library else { return };
        let Some(&i) = lib.filtered.get(lib.selection) else {
            return;
        };
        let path = lib.items[i].path.clone();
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
    pub fn close_library(&mut self, hwnd: HWND) {
        self.library = None;
        unsafe {
            KillTimer(hwnd, 8);
        }
    }
}
#[cfg(test)]
impl Library {
    pub fn ready(&self) -> bool {
        self.pending.is_none() && self.cache.values().filter(|c| c.is_some()).count() >= 2
    }
    pub fn count(&self) -> usize {
        self.filtered.len()
    }
}
