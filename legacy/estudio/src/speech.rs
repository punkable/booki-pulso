//! Timed speech suggestions from Booki. No network or secrets in the editor.
use crate::notes::{Caption, Notes};
use serde::Deserialize;
use std::io::{BufRead, Read, Write};
use std::sync::atomic::{AtomicBool, Ordering};

const SLICE: usize = 30_000 * 32;
pub const MAX_MS: u64 = 600_000;
pub const INVALID: &str = "Respuesta de voz no válida. Los subtítulos se conservan.";
const PIPE: &str = "Abre Estudio desde Booki para usar OpenCode.";
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Transcript {
    segments: Vec<Segment>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Segment {
    start_ms: u64,
    end_ms: u64,
    text: String,
}

fn parse(answer: &str, duration: u64, at: u64) -> Result<Vec<Caption>, &'static str> {
    let answer = answer.trim();
    let json = answer
        .strip_prefix("```json")
        .and_then(|s| s.strip_suffix("```"))
        .unwrap_or(answer);
    let parsed: Transcript = serde_json::from_str(json).map_err(|_| INVALID)?;
    let mut last = 0;
    parsed
        .segments
        .into_iter()
        .map(|s| {
            let text = s.text.trim();
            if s.start_ms < last
                || s.start_ms >= s.end_ms
                || s.end_ms > duration
                || text.is_empty()
                || text.len() > 2048
                || text.chars().any(char::is_control)
                || text.contains("-->")
            {
                return Err(INVALID);
            }
            last = s.end_ms;
            Ok(Caption {
                at: at.checked_add(s.start_ms).ok_or(INVALID)?,
                end: at.checked_add(s.end_ms).ok_or(INVALID)?,
                text: text.into(),
            })
        })
        .collect()
}

pub fn request(
    pcm: &[u8],
    at: u64,
    cancel: &AtomicBool,
    mut to: impl Write,
    mut from: impl BufRead,
) -> Result<Vec<Caption>, &'static str> {
    if pcm.is_empty() || !pcm.len().is_multiple_of(2) || pcm.len() > MAX_MS as usize * 32 {
        return Err(INVALID);
    }
    let mut all = vec![];
    for (i, chunk) in pcm.chunks(SLICE).enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return Err("Transcripción cancelada.");
        }
        to.write_all(b"PCM1")
            .and_then(|_| to.write_all(&(chunk.len() as u32).to_le_bytes()))
            .and_then(|_| to.write_all(chunk))
            .and_then(|_| to.flush())
            .map_err(|_| PIPE)?;
        let mut line = String::new();
        from.by_ref()
            .take(98304)
            .read_line(&mut line)
            .map_err(|_| PIPE)?;
        if !line.ends_with('\n') {
            return Err(PIPE);
        }
        let reply: serde_json::Value = serde_json::from_str(&line).map_err(|_| INVALID)?;
        if let Some(reason) = reply["error"].as_str() {
            return Err(match reason {
                "key" | "disabled" => {
                    "Activa el asistente y conecta tu cuenta de OpenCode Go en Booki."
                }
                "plan" | "limit" => "Revisa tu plan y la cuota disponible en OpenCode Go.",
                "unsupported" | "format" => {
                    "OpenCode Go no ofrece este formato de audio con tus ajustes de privacidad."
                }
                "offline" => "No se pudo conectar con OpenCode Go. Se conservan los subtítulos.",
                _ => INVALID,
            });
        }
        let start = at.checked_add(i as u64 * 30_000).ok_or(INVALID)?;
        let mut lines = parse(
            reply["answer"].as_str().ok_or(INVALID)?,
            chunk.len() as u64 / 32,
            start,
        )?;
        all.append(&mut lines);
        if all.len() > 2000 {
            return Err(INVALID);
        }
    }
    if all.is_empty() {
        return Err("No se detectó voz. No se modificó el proyecto.");
    }
    Ok(all)
}

// Preserve even the parts of existing lines that straddle the selected range.
pub fn merge(
    notes: &Notes,
    mut lines: Vec<Caption>,
    a: u64,
    b: u64,
) -> Result<Vec<Caption>, &'static str> {
    if lines.is_empty() || lines.iter().any(|s| s.at < a || s.end > b) {
        return Err(INVALID);
    }
    for old in &notes.captions {
        if old.at < a {
            let mut left = old.clone();
            left.end = left.end.min(a);
            lines.push(left);
        }
        if old.end > b {
            let mut right = old.clone();
            right.at = right.at.max(b);
            lines.push(right);
        }
    }
    lines.sort_by_key(|s| s.at);
    let next = Notes {
        captions: lines,
        ..notes.clone()
    };
    if !next.valid() || serde_json::to_vec(&next).map_err(|_| INVALID)?.len() > 160_000 {
        return Err("Demasiados subtítulos. Prueba con un recorte más corto.");
    }
    Ok(next.captions)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_segments_and_absolute_offsets() {
        let raw = r#"{"segments":[{"start_ms":5,"end_ms":30,"text":"Hola"}]}"#;
        let line = format!("{}\n", serde_json::json!({"answer":raw}));
        let reply = line.repeat(2);
        let mut written = vec![];
        let mut bytes = vec![0; SLICE + 3200];
        bytes[0] = 1;
        let cancel = AtomicBool::new(true);
        assert!(request(&bytes, 0, &cancel, &mut written, reply.as_bytes()).is_err());
        assert!(written.is_empty());
        cancel.store(false, Ordering::Relaxed);
        let lines = request(&bytes, 1200, &cancel, &mut written, reply.as_bytes()).unwrap();
        assert_eq!(&written[..4], b"PCM1");
        assert_eq!(written.len(), bytes.len() + 16);
        assert_eq!(lines[1].at, 31205);
        assert!(parse(raw, 29, 0).is_err());
        assert!(parse(&raw.replace("Hola", "a\\nb"), 100, 0).is_err());
        assert!(request(&bytes, 0, &cancel, Vec::new(), line.as_bytes()).is_err());
    }
    #[test]
    fn surrounding_text_survives() {
        let caption = |at, end| Caption {
            at,
            end,
            text: "Hola".into(),
        };
        let old = Notes {
            captions: vec![caption(0, 800)],
            ..Default::default()
        };
        let out = merge(&old, vec![caption(200, 310)], 100, 400).unwrap();
        assert_eq!(
            out.iter().map(|c| (c.at, c.end)).collect::<Vec<_>>(),
            [(0, 100), (200, 310), (400, 800)]
        );
    }
}
