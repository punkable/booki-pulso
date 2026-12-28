//! Disposable waveforms and private snapshots live outside the installation.
use crate::{
    Export,
    timeline::{Clip, save_project},
};
use std::{
    fs, io,
    path::{Path, PathBuf},
    time::SystemTime,
};
pub fn root() -> Option<PathBuf> {
    let path = PathBuf::from(std::env::var_os("LOCALAPPDATA")?);
    path.is_absolute()
        .then(|| path.join("Booki").join("Estudio"))
}
fn files(dir: &Path, ext: &str) -> Vec<PathBuf> {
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
    let dir = root().ok_or(io::ErrorKind::NotFound)?.join("recovery");
    fs::create_dir_all(&dir)?;
    let id = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map_err(io::Error::other)?
        .as_nanos();
    save_project(&dir.join(format!("{id:032x}.pulso")), format, clips)?;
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
    (path, info.len(), info.modified().ok(), clip.duration()).hash(&mut hash);
    let file = dir.join(format!("{:016x}.peaks", hash.finish()));
    if file
        .symlink_metadata()
        .is_ok_and(|m| m.is_file() && m.len() == 2048)
        && let Ok(data) = fs::read(&file)
    {
        return Ok(data);
    }
    let data = clip.waveform(exe)?;
    if !data.is_empty() && fs::create_dir_all(&dir).is_ok() {
        use std::io::Write;
        if let Ok(mut f) = fs::File::create_new(file) {
            let _ = f.write_all(&data);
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
    let install = std::env::current_exe()?;
    let mut report = String::new();
    for (label, file) in [
        ("Booki", "../booki-dock.exe"),
        ("Pulso", "booki-pulso.exe"),
        ("Estudio", "booki-estudio.exe"),
    ] {
        if let Ok(meta) = install.with_file_name(file).metadata() {
            report.push_str(&format!(
                "{label}    {:.2} MiB\n",
                meta.len() as f64 / 1048576.
            ));
        }
    }
    Ok(format!(
        "{report}\nRecuperación    {:.1} KiB\nCaché de ondas    {:.1} KiB\n\nSe cuentan los ejecutables y los datos locales de Estudio. Las grabaciones, proyectos manuales y exportaciones quedan aparte.\n\n¿Vaciar solo la caché de ondas?",
        usage("recovery", "pulso"),
        usage("cache", "peaks")
    ))
}
pub fn clear() -> io::Result<()> {
    let dir = root().ok_or(io::ErrorKind::NotFound)?.join("cache");
    for file in files(&dir, "peaks") {
        fs::remove_file(file)?
    }
    Ok(())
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
