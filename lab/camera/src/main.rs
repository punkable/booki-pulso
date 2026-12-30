//! Reproducible still-frame experiment. No microphone or camera access.
use image::{
    GrayImage, Rgb, RgbImage,
    imageops::{self, FilterType::Triangle},
};
use sha2::{Digest, Sha256};
use std::{fs, time::Instant};
type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;
const SIDE: u32 = 256;
const COUNT: usize = (SIDE * SIDE) as usize;
const MODEL: &str = "selfie.onnx";
fn checked(path: &str, digest: &str) -> Result<Vec<u8>> {
    let bytes = fs::read(path)?;
    if format!("{:x}", Sha256::digest(&bytes)) != digest {
        return Err("Unrecognized test asset".into());
    }
    Ok(bytes)
}

#[cfg(not(windows))]
fn engine(model: &[u8]) -> Result<impl FnMut(&[f32], &mut [f32]) -> Result<()>> {
    use ort::{session::Session, value::TensorRef};
    let mut session = Session::builder()?
        .with_intra_threads(2)?
        .commit_from_memory(model)?;
    Ok(move |input: &[f32], mask: &mut [f32]| {
        let tensor = TensorRef::from_array_view(([1usize, 256, 256, 3], input))?;
        let result = session.run(ort::inputs![tensor])?;
        let (_, data) = result[0].try_extract_tensor::<f32>()?;
        if data.len() != mask.len() {
            return Err("Unexpected output size".into());
        }
        mask.copy_from_slice(data);
        Ok(())
    })
}

#[cfg(windows)]
fn engine(_: &[u8]) -> Result<impl FnMut(&[f32], &mut [f32]) -> Result<()>> {
    use windows::{
        AI::MachineLearning::*,
        core::{HSTRING, Interface, h},
    };
    let path = std::env::current_dir()?.join(MODEL);
    let model = LearningModel::LoadFromFilePath(&HSTRING::from(path.as_os_str()))?;
    let device = LearningModelDevice::Create(LearningModelDeviceKind::Cpu)?;
    let session = LearningModelSession::CreateFromModelOnDevice(&model, &device)?;
    let binding = LearningModelBinding::CreateFromSession(&session)?;
    Ok(move |input: &[f32], mask: &mut [f32]| {
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&[1, 256, 256, 3], input)?;
        binding.Bind(h!("input_1:0"), &tensor)?;
        let result = session.Evaluate(&binding, &HSTRING::new())?;
        let output = result
            .Outputs()?
            .Lookup(h!("activation_10"))?
            .cast::<TensorFloat>()?;
        let values = output.GetAsVectorView()?;
        if values.Size()? != COUNT as u32 || values.GetMany(0, mask)? != COUNT as u32 {
            return Err("Unexpected output size".into());
        }
        Ok(())
    })
}

fn composite(frame: &RgbImage, mask: &GrayImage, blur: bool) -> RgbImage {
    let (w, h) = frame.dimensions();
    let bg = blur.then(|| {
        // Downsample first. Normalize by background coverage to avoid dark outlines.
        let tiny = imageops::resize(frame, 64, 75, Triangle);
        let weights = imageops::resize(mask, 64, 75, Triangle);
        let weighted = image::Rgba32FImage::from_fn(64, 75, |x, y| {
            let weight = 1.0 - weights[(x, y)][0] as f32 / 255.;
            let [r, g, b] = tiny[(x, y)].0.map(|v| v as f32 * weight / 255.);
            image::Rgba([r, g, b, weight])
        });
        let soft = imageops::blur(&weighted, 2.6);
        let normalized = RgbImage::from_fn(64, 75, |x, y| {
            let [r, g, b, a] = soft[(x, y)].0;
            Rgb([r, g, b].map(|v| (255. * v / a.max(1e-6)).round() as u8))
        });
        imageops::resize(&normalized, w, h, Triangle)
    });
    RgbImage::from_fn(w, h, |x, y| {
        let a = mask[(x, y)][0] as u32;
        let color = bg.as_ref().map_or([0, 255, 0], |b| b[(x, y)].0);
        Rgb(std::array::from_fn(|i| {
            ((a * frame[(x, y)][i] as u32 + (255 - a) * color[i] as u32 + 127) / 255) as u8
        }))
    })
}

fn experiment() -> Result<()> {
    // Keep a read-only handle open while WinML loads the verified file.
    #[cfg(windows)]
    let _guard = {
        use std::os::windows::fs::OpenOptionsExt;
        fs::OpenOptions::new()
            .read(true)
            .share_mode(1)
            .open(MODEL)?
    };
    let model = checked(
        MODEL,
        "1511ab5564cb0ae179cba9bcad6ad931003ccc71656f11fd270967023678c6a5",
    )?;
    let sample = checked(
        "hopper.jpg",
        "a8ca6d734765703b09728ab47fe59f473d93ae3967fc24c7c0288c3c7adb7130",
    )?;
    let frame = image::load_from_memory(&sample)?.to_rgb8();
    let input: Vec<_> = imageops::resize(&frame, SIDE, SIDE, Triangle)
        .as_raw()
        .iter()
        .map(|v| *v as f32 / 255.)
        .collect();
    let mut infer = engine(&model)?;
    let mut probs = vec![0.; COUNT];
    for _ in 0..3 {
        infer(&input, &mut probs)?;
    }
    let mut times = [0u128; 40];
    for t in &mut times {
        let start = Instant::now();
        infer(&input, &mut probs)?;
        *t = start.elapsed().as_micros();
    }
    times.sort_unstable();
    if probs
        .iter()
        .any(|p| !p.is_finite() || !(0.0..=1.0).contains(p))
    {
        return Err("Invalid mask".into());
    }
    let fg = probs.iter().filter(|&&p| p > 0.9).count();
    let bg = probs.iter().filter(|&&p| p < 0.1).count();
    if fg < COUNT / 10 || bg < COUNT / 10 {
        return Err("Degenerate mask".into());
    }
    println!(
        "CPU inference only (40 samples) p50={}us p95={}us person={fg} background={bg}",
        times[19], times[37]
    );
    let small = GrayImage::from_fn(SIDE, SIDE, |x, y| {
        let a = ((probs[(y * SIDE + x) as usize] - 0.1) / 0.8).clamp(0., 1.);
        image::Luma([(255. * a * a * (3. - 2. * a)).round() as u8])
    });
    let mask = imageops::resize(&small, frame.width(), frame.height(), Triangle);
    composite(&frame, &mask, false).save("pulse-green.png")?;
    composite(&frame, &mask, true).save("pulse-blur.png")?;
    Ok(())
}

fn main() -> Result<()> {
    #[cfg(windows)]
    unsafe {
        use windows::Win32::System::WinRT::*;
        RoInitialize(RO_INIT_MULTITHREADED)?;
    }
    let result = experiment();
    #[cfg(windows)]
    unsafe {
        windows::Win32::System::WinRT::RoUninitialize()
    }
    result
}
