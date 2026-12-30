//! Local synthetic benchmark. No device, network or recording APIs.
use deep_filter_rt::tract::DfTract;
use ndarray::Array2;
use nnnoiseless::DenoiseState;
use std::{fs, io::Write, time::Instant};
const HOP: usize = 480;
const RATE: usize = 48_000;
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn output(file: &str, samples: &[f32]) -> Result<()> {
    let mut stream = std::io::BufWriter::new(fs::File::create_new(file)?);
    for v in samples {
        stream.write_all(&v.to_le_bytes())?;
    }
    stream.flush()?;
    Ok(())
}

fn rms_db(samples: &[f32]) -> f64 {
    let power = samples.iter().map(|&x| f64::from(x).powi(2)).sum::<f64>() / samples.len() as f64;
    10. * power.max(1e-15).log10()
}

fn evaluate(
    name: &str,
    signal: &[f32],
    delay: usize,
    mut apply: impl FnMut(&[f32], &mut [f32]) -> Result<()>,
) -> Result<()> {
    let mut processed = vec![0.; signal.len() + delay];
    let mut times = Vec::new();
    let silence = [0.; HOP];
    for (i, dst) in processed.as_chunks_mut::<HOP>().0.iter_mut().enumerate() {
        let src = signal.get(i * HOP..(i + 1) * HOP).unwrap_or(&silence);
        let now = Instant::now();
        apply(src, dst)?;
        if i >= 10 {
            times.push(now.elapsed().as_nanos());
        }
        if !dst.iter().all(|x| x.is_finite()) {
            return Err("Invalid output".into());
        }
    }
    times.sort_unstable();
    let result = &processed[delay..];
    let quiet = RATE / 2..RATE;
    println!(
        "{name} CPU p50={}us p95={}us per 10ms, noise-only interval {:.1} dBFS to {:.1} dBFS",
        times[times.len() / 2] / 1000,
        times[times.len() * 95 / 100] / 1000,
        rms_db(&signal[quiet.clone()]),
        rms_db(&result[quiet])
    );
    let voice = RATE * 2..RATE * 6;
    let end = RATE * 8..RATE * 9;
    println!(
        "{name} speech interval {:.1} to {:.1} dBFS, trailing noise {:.1} to {:.1} dBFS",
        rms_db(&signal[voice.clone()]),
        rms_db(&result[voice]),
        rms_db(&signal[end.clone()]),
        rms_db(&result[end])
    );
    output(&format!("{name}.f32"), result)
}

fn main() -> Result<()> {
    let engine = std::env::args()
        .nth(1)
        .ok_or("Choose noisy, rnnoise, df3-soft or df3")?;
    let raw = fs::read("voice.f32")?;
    if raw.len() != RATE * 10 * 4 {
        return Err("Expected a 10 second 48 kHz mono float fixture".into());
    }
    let mut seed = 16_u32;
    let mut noisy = Vec::with_capacity(RATE * 10);
    for b in raw.as_chunks::<4>().0 {
        let v = f32::from_le_bytes(*b);
        if !v.is_finite() || v.abs() > 1.0 {
            return Err("Invalid input".into());
        }
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let hiss = 0.018 * ((seed >> 8) as f32 / 8388608. - 1.);
        noisy.push((v + hiss).clamp(-1., 1.));
    }
    match engine.as_str() {
        "noisy" => output("noisy.f32", &noisy),
        "rnnoise" => {
            assert_eq!(DenoiseState::FRAME_SIZE, HOP);
            let mut model = DenoiseState::new();
            let mut pcm = [0.; HOP];
            evaluate(&engine, &noisy, HOP, |src, dst| {
                for (x, y) in pcm.iter_mut().zip(src) {
                    *x = *y * 32767.;
                }
                model.process_frame(dst, &pcm);
                for x in dst {
                    *x /= 32767.;
                }
                Ok(())
            })
        }
        "df3" | "df3-soft" => {
            let mut model = DfTract::default();
            if engine == "df3-soft" {
                model.set_atten_lim(9.);
            }
            assert_eq!((model.ch, model.hop_size), (1, HOP));
            let mut input = Array2::<f32>::zeros((1, HOP));
            let mut out = input.clone();
            evaluate(&engine, &noisy, model.delay(), |src, dst| {
                input
                    .as_slice_mut()
                    .ok_or("Invalid buffer")?
                    .copy_from_slice(src);
                model.process(input.view(), out.view_mut())?;
                dst.copy_from_slice(out.as_slice().ok_or("Invalid output")?);
                Ok(())
            })
        }
        _ => Err("Unknown engine".into()),
    }
}
