use super::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Default)]
pub(super) struct Layout {
    pub split: i32,
    pub side: i32,
    pub swapped: bool,
    #[serde(default)]
    pub list: bool,
    #[serde(default)]
    pub preview: u64,
    #[serde(default)]
    pub manual_width: bool,
}
impl Layout {
    fn file() -> Option<PathBuf> {
        Some(storage::root()?.join("workspace.json"))
    }
    pub fn load() -> Self {
        let get = || {
            let file = Self::file()?;
            if file.metadata().ok()?.len() > 4096 {
                return None;
            }
            serde_json::from_slice::<Self>(&std::fs::read(file).ok()?).ok()
        };
        let mut layout = get().unwrap_or_default();
        if !matches!(layout.preview, 0 | 24 | 30 | 60) {
            layout.preview = 0;
        }
        layout.split = layout.split.clamp(-2000, 2000);
        layout.side = layout.side.clamp(0, 300);
        layout
    }
    pub fn store(&self) -> io::Result<()> {
        let file = Self::file().ok_or(io::ErrorKind::NotFound)?;
        let dir = file.parent().ok_or(io::ErrorKind::InvalidInput)?;
        std::fs::create_dir_all(dir)?;
        let tmp = booki_media::folder(dir, ".layout")?;
        let src = tmp.join("layout");
        let res = std::fs::write(&src, serde_json::to_vec(self)?)
            .and_then(|_| std::fs::rename(&src, file));
        let _ = std::fs::remove_file(src);
        let _ = std::fs::remove_dir(tmp);
        res
    }
}
impl Editor {
    pub fn side(&self) -> i32 {
        let base = if self.layout.manual_width || self.layout.side > 0 {
            self.layout.side
        } else {
            ((self.width - 1340) * 2 / 7).clamp(0, 230)
        };
        base.min(((self.width - 940) / 2).max(0))
    }
    pub fn columns(&self) -> (i32, i32, i32) {
        let delta = self.side();
        let right = self.width - 203 - delta;
        if self.layout.swapped {
            (right, 23, delta)
        } else {
            (23, right, delta)
        }
    }
    pub fn save_layout(&mut self) {
        // The automated window exercises the splitters without changing user preferences.
        if !cfg!(test) && self.layout.store().is_err() {
            self.status = "No se pudo guardar la distribución local."
        }
    }
}
