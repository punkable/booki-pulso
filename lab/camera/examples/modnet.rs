//! Secondary CPU comparison on the non-Windows ONNX Runtime test host.
#[cfg(windows)]
fn main() {
    eprintln!(
        "This comparison uses the non-Windows ORT dependency. Use the main WinML test on Windows."
    );
    std::process::exit(2);
}
#[cfg(not(windows))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    use image::{
        GrayImage, Rgb, RgbImage,
        imageops::{self, FilterType::Triangle},
    };
    use ort::{session::Session, value::TensorRef};
    use sha2::{Digest, Sha256};
    use std::{fs, time::Instant};
    let model = fs::read("modnet.onnx")?;
    let sample = fs::read("hopper.jpg")?;
    if format!("{:x}", Sha256::digest(&model))
        != "07c308cf0fc7e6e8b2065a12ed7fc07e1de8febb7dc7839d7b7f15dd66584df9"
        || format!("{:x}", Sha256::digest(&sample))
            != "a8ca6d734765703b09728ab47fe59f473d93ae3967fc24c7c0288c3c7adb7130"
    {
        return Err("Unexpected test asset".into());
    }
    let frame = image::load_from_memory(&sample)?.to_rgb8();
    let mut model = Session::builder()?
        .with_intra_threads(2)?
        .commit_from_memory(&model)?;
    for (w, h) in [(256usize, 288usize), (512, 576)] {
        let scaled = imageops::resize(&frame, w as u32, h as u32, Triangle);
        let mut input = vec![0.; w * h * 3];
        for (i, p) in scaled.pixels().enumerate() {
            for c in 0..3 {
                input[c * w * h + i] = p[c] as f32 / 127.5 - 1.;
            }
        }
        let mut alpha = vec![0.; w * h];
        let mut timings = [0u128; 21];
        for t in &mut timings {
            let start = Instant::now();
            let tensor = TensorRef::from_array_view(([1usize, 3, h, w], input.as_slice()))?;
            let result = model.run(ort::inputs![tensor])?;
            let (_, data) = result[0].try_extract_tensor::<f32>()?;
            if data.len() != alpha.len() || data.iter().any(|x| !x.is_finite()) {
                return Err("Invalid matte".into());
            }
            alpha.copy_from_slice(data);
            *t = start.elapsed().as_micros();
        }
        timings[1..].sort_unstable();
        println!("MODNet {w}x{h} p50={}us p95={}us", timings[10], timings[19]);
        let mask = GrayImage::from_fn(w as u32, h as u32, |x, y| {
            image::Luma([(alpha[y as usize * w + x as usize] * 255.).round() as u8])
        });
        let mask = imageops::resize(&mask, frame.width(), frame.height(), Triangle);
        let result = RgbImage::from_fn(frame.width(), frame.height(), |x, y| {
            let a = mask[(x, y)][0] as u32;
            Rgb(std::array::from_fn(|c| {
                ((a * frame[(x, y)][c] as u32 + (255 - a) * [0, 255, 0][c] + 127) / 255) as u8
            }))
        });
        result.save(format!("modnet-{w}.png"))?;
    }
    Ok(())
}
