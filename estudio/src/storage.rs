//! Disposable waveforms and private snapshots live outside the installation.
use crate::{
    Export,
    notes::Notes,
    timeline::{Clip, save_document},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};
pub fn root() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    path.is_absolute().then(|| {
        path.join(
            if std::env::var("BOOKI_MEDIA_ALPHA").as_deref() == Ok("1") {
                "Booki Alpha"
            } else {
                "Booki"
            },
        )
        .join("Estudio")
    })
}
pub(crate) fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
    let mut items = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.file_type().is_ok_and(|t| t.is_file()))
        .map(|e| e.path())
        .filter(|p| {
            p.extension().is_some_and(|v| v == ext)
                && p.file_stem()
                    .and_then(|s| s.to_str())
                    .is_some_and(|s| s.len() >= 16 && s.bytes().all(|b| b.is_ascii_hexdigit()))
        })
        .collect::<Vec<_>>();
    items.sort_unstable();
    items
}
pub fn recent() -> Option<PathBuf> {
    files(&root()?.join("recovery"), "pulso").pop()
}
pub fn snapshot(format: Export, clips: &[Clip]) -> io::Result<()> {
    snapshot_document(format, clips, &Notes::default())
}
pub fn snapshot_document(format: Export, clips: &[Clip], notes: &Notes) -> io::Result<()> {
    let dir = root().ok_or(io::ErrorKind::NotFound)?.join("recovery");
    fs::create_dir_all(&dir)?;
    let id = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    save_document(&dir.join(format!("{id:032x}.pulso")), format, clips, notes)?;
    for stale in files(&dir, "pulso").into_iter().rev().skip(30) {
        let _ = fs::remove_file(stale);
    }
    Ok(())
}
pub fn waveform(clip: &Clip, path: &Path, exe: &Path) -> io::Result<Vec<u8>> {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let Some(dir) = root().map(|p| p.join("cache")) else {
        return clip.waveform(exe);
    };
    let info = path.metadata()?;
    let mut hash = DefaultHasher::new();
    let bins = clip.waveform_len();
    (
        path,
        info.len(),
        info.modified().ok(),
        clip.duration(),
        bins,
    )
        .hash(&mut hash);
    let file = dir.join(format!("{:016x}.peaks", hash.finish()));
    if file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == bins as u64)
        && let Ok(data) = fs::read(&file)
        && data.len() == bins
    {
        return Ok(data);
    }
    let data = clip.waveform(exe)?;
    if !data.is_empty() && fs::create_dir_all(&dir).is_ok() {
        use std::io::Write;
        if let Ok(mut f) = fs::File::create_new(&file) {
            let written = f.write_all(&data).is_ok();
            drop(f);
            if written {
                prune(&dir, 2048, 4 * 1024 * 1024);
            } else {
                let _ = fs::remove_file(file);
            }
        }
    }
    Ok(data)
}
pub fn report() -> io::Result<String> {
    let dir = root().ok_or(io::ErrorKind::NotFound)?;
    let usage = |sub: &str, ext: &str| {
        files(&dir.join(sub), ext)
            .iter()
            .filter_map(|p| p.metadata().ok())
            .map(|m| m.len())
            .sum::<u64>() as f64
            / 1024.
    };
    // Booki knows which versioned slots are active. Only sizes are passed,
    // never paths from preferences or projects.
    let size = |name| {
        std::env::var(name)
            .ok()?
            .parse::<u64>()
            .ok()
            .filter(|n| *n > 0)
    };
    let mut report = String::new();
    for (label, bytes) in [
        ("Booki", size("PULSO_DOCK_BYTES")),
        ("Pulso", size("PULSO_WORKER_BYTES")),
        ("Estudio", Some(std::env::current_exe()?.metadata()?.len())),
    ] {
        if let Some(bytes) = bytes {
            report.push_str(&format!("{label}    {:.2} MiB\n", bytes as f64 / 1048576.));
        }
    }
    if let Some(folder) = std::env::var_os("PULSO_LIBRARY")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
    {
        report.push_str(&format!(
            "Tomas de Pulso    {:.2} MiB (estimación)\n",
            recordings(&folder) as f64 / 1048576.
        ));
    }
    Ok(format!(
        "{report}\nRecuperación    {:.1} KiB\nCaché de ondas    {:.1} KiB de 4096 KiB\nProxies    {:.1} MiB de 4096 MiB\n\nSe cuentan los ejecutables y hasta 20 000 entradas en las carpetas de grabación activas. Los proyectos y exportaciones quedan aparte.\n\n¿Vaciar solo la caché de ondas?",
        usage("recovery", "pulso"),
        usage("cache", "peaks"),
        usage("proxies", "mp4") / 1024.
    ))
}
pub fn clear() -> io::Result<()> {
    let dir = root().ok_or(io::ErrorKind::NotFound)?.join("cache");
    for file in files(&dir, "peaks") {
        fs::remove_file(file)?
    }
    Ok(())
}

fn recent_file() -> Option<PathBuf> {
    Some(root()?.join("recent.json"))
}
pub fn projects() -> Vec<PathBuf> {
    let read = || {
        let path = recent_file()?;
        let meta = path.symlink_metadata().ok()?;
        if !meta.is_file() || meta.len() > 131072 {
            return None;
        }
        let mut paths: Vec<PathBuf> = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
        paths.retain(|p| {
            p.is_absolute()
                && p.extension()
                    .is_some_and(|v| v.eq_ignore_ascii_case("pulso"))
        });
        paths.truncate(10);
        Some(paths)
    };
    read().unwrap_or_default()
}
pub fn remember(path: &Path) -> io::Result<()> {
    let dest = recent_file().ok_or(io::ErrorKind::NotFound)?;
    let parent = dest.parent().ok_or(io::ErrorKind::InvalidInput)?;
    if path.starts_with(parent) {
        return Ok(());
    }
    fs::create_dir_all(parent)?;
    let mut paths = projects();
    paths.retain(|p| p != path);
    paths.insert(0, path.into());
    paths.truncate(10);
    let bytes = serde_json::to_vec(&paths)?;
    if bytes.len() > 131072 {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let work = booki_media::folder(parent, ".recent")?;
    let temp = work.join("index");
    let result = fs::write(&temp, bytes).and_then(|_| fs::rename(&temp, dest));
    let _ = fs::remove_file(temp);
    let _ = fs::remove_dir(work);
    result
}
pub fn forget() -> io::Result<()> {
    fs::remove_file(recent_file().ok_or(io::ErrorKind::NotFound)?)
}
fn prune(dir: &Path, limit: usize, bytes: u64) {
    let mut all = files(dir, "peaks")
        .into_iter()
        .filter_map(|p| {
            let meta = p.symlink_metadata().ok()?;
            Some((meta.modified().ok(), meta.len(), p))
        })
        .collect::<Vec<_>>();
    let mut used: u64 = all.iter().map(|entry| entry.1).sum();
    if all.len() <= limit && used <= bytes {
        return;
    }
    all.sort_unstable_by_key(|entry| entry.0);
    let mut count = all.len();
    for (_, size, path) in all {
        if count <= limit && used <= bytes {
            break;
        }
        if fs::remove_file(path).is_ok() {
            used -= size;
            count -= 1;
        }
    }
}

/// Count only media from Pulso sessions, never descend through junctions.
fn recordings(dir: &Path) -> u64 {
    takes(dir)
        .iter()
        .filter_map(|p| p.metadata().ok())
        .map(|m| m.len())
        .sum()
}
pub fn takes(dir: &Path) -> Vec<PathBuf> {
    let alternate = std::env::var_os("PULSO_LIBRARY_ALT").map(PathBuf::from);
    combined_takes(dir, alternate.as_deref())
}

fn combined_takes(dir: &Path, alternate: Option<&Path>) -> Vec<PathBuf> {
    fn scan(dir: &Path, level: u8, budget: &mut usize, all: &mut Vec<(SystemTime, PathBuf)>) {
        for e in fs::read_dir(dir).into_iter().flatten().flatten() {
            if *budget == 0 {
                break;
            }
            *budget -= 1;
            let Ok(meta) = e.path().symlink_metadata() else {
                continue;
            };
            #[cfg(windows)]
            {
                use std::os::windows::fs::MetadataExt;
                if meta.file_attributes() & 0x400 != 0 {
                    continue;
                }
            }
            let name = e.file_name();
            let s = name.to_string_lossy();
            if level == 2 && meta.is_file() && s.ends_with(".mp4") && s.contains(" · Toma ") {
                all.push((meta.modified().unwrap_or(SystemTime::UNIX_EPOCH), e.path()));
            } else if level < 2 && meta.is_dir() {
                if s.starts_with("Pantalla ")
                    || s.starts_with("Ventana ")
                    || s.starts_with("Ensayo ")
                {
                    scan(&e.path(), 2, budget, all);
                } else if level == 0
                    && s.len() == 7
                    && s.as_bytes()[4] == b'-'
                    && s.bytes().filter(u8::is_ascii_digit).count() == 6
                {
                    scan(&e.path(), 1, budget, all);
                }
            }
        }
    }
    let mut all = Vec::new();
    let mut budget = 20000;
    scan(dir, 0, &mut budget, &mut all);
    if let Some(second) = alternate.filter(|p| p.is_absolute() && *p != dir) {
        scan(second, 0, &mut budget, &mut all);
    }
    all.sort_unstable_by(|a, b| b.cmp(a));
    all.into_iter().map(|(_, p)| p).collect()
}
#[test]
fn storage_only_counts_takes_and_prunes_waveforms() {
    let root = booki_media::folder(&std::env::temp_dir(), "session-test").unwrap();
    let session = root.join("2026-04").join("Ventana 2026-04-06");
    fs::create_dir_all(&session).unwrap();
    fs::write(session.join("Ventana · Día · Toma 001.mp4"), [0; 23]).unwrap();
    fs::write(session.join("other.mp4"), [1; 128]).unwrap();
    for i in 0..5 {
        fs::write(root.join(format!("{i:016x}.peaks")), [0; 16]).unwrap();
    }
    prune(&root, 2, 1024);
    assert_eq!(files(&root, "peaks").len(), 2);
    prune(&root, 100, 16);
    assert_eq!(files(&root, "peaks").len(), 1);
    assert_eq!(recordings(&root), 23);
    fs::remove_dir_all(root).unwrap();
}
#[test]
fn cache_listing_never_includes_projects_or_unrelated_files() {
    let dir = booki_media::folder(&std::env::temp_dir(), "wave-cache-test").unwrap();
    for name in [
        "0000000000000001.peaks",
        "0000000000000002.pulso",
        "music.peaks",
        "keep.mp4",
    ] {
        fs::write(dir.join(name), []).unwrap();
    }
    let found = files(&dir, "peaks");
    assert_eq!(found, vec![dir.join("0000000000000001.peaks")]);
    fs::remove_dir_all(dir).unwrap();
}
pub fn clear_proxies() -> io::Result<()> {
    let dir = root().ok_or(io::ErrorKind::NotFound)?.join("proxies");
    for f in files(&dir, "mp4") {
        if f.file_stem()
            .and_then(|s| s.to_str())
            .is_some_and(|s| s.len() == 16)
        {
            fs::remove_file(f)?
        }
    }
    Ok(())
}

#[test]
fn library_includes_local_sessions_only_once() {
    let root = booki_media::folder(&std::env::temp_dir(), "takes-test").unwrap();
    let alt = root.join("alternate");
    for path in [&root, &alt] {
        let session = path.join("Pantalla 2026-12-28");
        fs::create_dir_all(&session).unwrap();
        fs::write(session.join("Pantalla · Día · Toma 001.mp4"), [0; 42]).unwrap();
    }
    assert_eq!(combined_takes(&root, Some(&alt)).len(), 2);
    assert_eq!(combined_takes(&root, Some(&root)).len(), 1);
    assert_eq!(combined_takes(&root, Some(Path::new("relative"))).len(), 1);
    fs::remove_dir_all(root).unwrap();
}
