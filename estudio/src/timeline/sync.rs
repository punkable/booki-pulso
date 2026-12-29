//! Local alignment of a separate recording to the guide sound on a video.
use super::*;
fn energy(exe: &Path, c: &Clip) -> io::Result<Vec<f64>> {
    if !c.audio {
        return Err(invalid());
    }
    let out = ffmpeg(exe)?
        .args([
            "-nostdin",
            "-ss",
            &format!("{}ms", c.start),
            "-protocol_whitelist",
            "file",
            "-i",
        ])
        .arg(&c.path)
        .args([
            "-t",
            &format!("{}ms", (c.end - c.start).min(30000)),
            "-map",
            "0:a:0",
            "-vn",
            "-ac",
            "1",
            "-ar",
            "8000",
            "-f",
            "s16le",
            "pipe:1",
        ])
        .stdout(Stdio::piped())
        .output()?;
    if !out.status.success() {
        return Err(invalid());
    }
    Ok(out
        .stdout
        .as_chunks::<16>()
        .0
        .iter()
        .map(|chunk| {
            let power = chunk
                .as_chunks::<2>()
                .0
                .iter()
                .map(|v| f64::from(i16::from_le_bytes(*v)).powi(2))
                .sum::<f64>();
            (1. + power / 4096.).ln()
        })
        .collect())
}
fn offset(a: &[f64], b: &[f64]) -> Option<i64> {
    let n = a.len().min(b.len());
    if n < 1200 {
        return None;
    }
    let score = |a: &[f64], b: &[f64], shift: i64| {
        let a = a.get(shift.max(0) as usize..).unwrap_or_default();
        let b = b.get((-shift).max(0) as usize..).unwrap_or_default();
        let len = a.len().min(b.len()) as f64;
        if len < 1. {
            return -1.;
        }
        let (mut x, mut y, mut xx, mut yy, mut xy) = (0., 0., 0., 0., 0.);
        for (&u, &v) in a.iter().zip(b) {
            x += u;
            y += v;
            xx += u * u;
            yy += v * v;
            xy += u * v
        }
        let variance = (xx - x * x / len) * (yy - y * y / len);
        if variance < len * len * 0.0025 {
            return -1.;
        }
        (xy - x * y / len) / variance.sqrt()
    };
    let reduce = |v: &[f64]| {
        v.as_chunks::<10>()
            .0
            .iter()
            .map(|s| s.iter().sum::<f64>() / 10.)
            .collect::<Vec<_>>()
    };
    let (u, v) = (reduce(a), reduce(b));
    let overlap = (n / 2).max(1000);
    let lo = -((b.len() - overlap).min(10000) as i64 / 10);
    let hi = (a.len() - overlap).min(10000) as i64 / 10;
    let best = (lo..=hi)
        .map(|d| (d, score(&u, &v, d)))
        .max_by(|x, y| x.1.total_cmp(&y.1))?;
    if best.1 < 0.65
        || (lo..=hi).any(|d| d.abs_diff(best.0) > 8 && score(&u, &v, d) > best.1 - 0.08)
    {
        return None;
    }
    let base = 10 * best.0;
    let (ms, confidence) = (base - 10..=base + 10)
        .map(|d| (d, score(a, b, d)))
        .max_by(|x, y| x.1.total_cmp(&y.1))?;
    (confidence >= 0.50).then_some(ms)
}
pub fn align_audio(exe: &Path, guide: &Clip, voice: &Clip) -> io::Result<Option<u64>> {
    let Some(delta) = offset(&energy(exe, guide)?, &energy(exe, voice)?) else {
        return Ok(None);
    };
    Ok(guide
        .at
        .checked_add_signed(delta)
        .filter(|v| *v <= 86400000))
}
#[test]
fn aligns_both_directions_and_declines_ambiguous_audio() {
    let mut seed = 53u32;
    let a = (0..4000)
        .map(|_| {
            seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            f64::from(seed % 100)
        })
        .collect::<Vec<_>>();
    let b = &a[237..];
    assert_eq!(offset(&a, b), Some(237));
    assert_eq!(offset(b, &a), Some(-237));
    assert_eq!(offset(&[1.; 2500], &[1.; 2500]), None);
    let repeating: Vec<_> = (0..4000).map(|x| f64::from(x % 100)).collect();
    assert_eq!(offset(&repeating, &repeating), None);
}
