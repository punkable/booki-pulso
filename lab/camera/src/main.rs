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

use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};

struct Pipeline {
    scale: Resizer,
    reduced: RgbImage,
    input: Vec<f32>,
    probs: Vec<f32>,
    small: GrayImage,
    mask: GrayImage,
    output: RgbImage,
}

impl Pipeline {
    fn new((w, h): (u32, u32)) -> Self {
        Self {
            scale: Resizer::new(),
            reduced: RgbImage::new(SIDE, SIDE),
            input: vec![0.; COUNT * 3],
            probs: vec![0.; COUNT],
            small: GrayImage::new(SIDE, SIDE),
            mask: GrayImage::new(w, h),
            output: RgbImage::new(w, h),
        }
    }

    fn process(
        &mut self,
        frame: &RgbImage,
        blur: bool,
        infer: &mut impl FnMut(&[f32], &mut [f32]) -> Result<()>,
    ) -> Result<&RgbImage> {
        // The output is private and only handed off after a complete successful evaluation.
        if self.output.dimensions() != frame.dimensions() {
            return Err("Unexpected frame size".into());
        }
        let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
        self.scale.resize(frame, &mut self.reduced, &options)?;
        for (x, y) in self.input.iter_mut().zip(self.reduced.as_raw()) {
            *x = *y as f32 / 255.;
        }
        self.probs.fill(f32::NAN);
        infer(&self.input, &mut self.probs)?;
        for (dst, &p) in self.small.iter_mut().zip(&self.probs) {
            if !(0.0..=1.0).contains(&p) {
                return Err("Invalid or incomplete mask".into());
            }
            let a = ((p - 0.18) / 0.70).clamp(0., 1.);
            *dst = (255. * a * a * (3. - 2. * a)).round() as u8;
        }
        self.scale.resize(&self.small, &mut self.mask, &options)?;
        if blur {
            // Use the existing model input, not a second full-size downsample.
            // Normalize by background coverage to limit color bleed at the silhouette.
            let weighted = image::Rgba32FImage::from_fn(64, 64, |x, y| {
                let mut sum = [0.; 4];
                for i in 0..4 {
                    for j in 0..4 {
                        let pos = (4 * x + i, 4 * y + j);
                        let weight = (255 - self.small[pos][0]) as f32 / (255. * 16.);
                        for (c, v) in sum.iter_mut().zip(self.reduced[pos].0) {
                            *c += v as f32 * weight / 255.;
                        }
                        sum[3] += weight;
                    }
                }
                image::Rgba(sum)
            });
            let soft = imageops::blur(&weighted, 2.4);
            let back = RgbImage::from_fn(64, 64, |x, y| {
                let [r, g, b, a] = soft[(x, y)].0;
                Rgb([r, g, b].map(|v| (255. * v / a.max(1e-6)).round() as u8))
            });
            self.scale.resize(&back, &mut self.output, &options)?;
        }
        for ((dst, src), &a) in self
            .output
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(frame.as_chunks::<3>().0)
            .zip(self.mask.iter())
        {
            if !blur {
                dst.copy_from_slice(&[0, 255, 0]);
            }
            if a == 255 {
                dst.copy_from_slice(src);
            } else if a != 0 {
                for (v, &fg) in dst.iter_mut().zip(src) {
                    *v =
                        ((a as u16 * fg as u16 + (255 - a) as u16 * (*v as u16) + 127) / 255) as u8;
                }
            }
        }
        Ok(&self.output)
    }
}

#[cfg(windows)]
fn memory() -> Result<()> {
    use windows::Win32::System::{
        ProcessStatus::{GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::GetCurrentProcess,
    };
    let mut stats = PROCESS_MEMORY_COUNTERS::default();
    let size = std::mem::size_of_val(&stats) as u32;
    unsafe {
        GetProcessMemoryInfo(GetCurrentProcess(), &mut stats, size)?;
    }
    println!(
        "Test process working set={} KiB peak={} KiB",
        stats.WorkingSetSize / 1024,
        stats.PeakWorkingSetSize / 1024
    );
    Ok(())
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
    let mut still = Pipeline::new(frame.dimensions());
    still
        .process(&frame, false, &mut infer)?
        .save("pulse-green.png")?;
    still
        .process(&frame, true, &mut infer)?
        .save("pulse-blur.png")?;
    // A fixed synthetic 720p workload with no camera access. Exclude disk and decoding.
    let mut hd = RgbImage::from_pixel(1280, 720, Rgb([36, 72, 106]));
    imageops::overlay(&mut hd, &frame, 384, 120);
    let mut pipeline = Pipeline::new(hd.dimensions());
    for blur in [false, true] {
        pipeline.process(&hd, blur, &mut infer)?;
        for t in &mut times {
            let start = Instant::now();
            std::hint::black_box(pipeline.process(&hd, blur, &mut infer)?);
            *t = start.elapsed().as_micros();
        }
        times.sort_unstable();
        println!(
            "CPU 720p RGB to RGB blur={blur} (40 samples) p50={}us p95={}us",
            times[19], times[37]
        );
    }
    #[cfg(windows)]
    memory()?;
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_output_for_invalid_or_incomplete_mask() {
        let frame = RgbImage::from_pixel(32, 32, Rgb([87, 2, 100]));
        let mut pipe = Pipeline::new(frame.dimensions());
        let output = pipe
            .process(&frame, false, &mut |_, m| {
                m.fill(0.);
                Ok(())
            })
            .unwrap();
        assert!(output.pixels().all(|p| p.0 == [0, 255, 0]));
        assert!(
            pipe.process(&frame, true, &mut |_, _| Err("lost".into()))
                .is_err()
        );
        assert!(
            pipe.process(&frame, false, &mut |_, m| {
                m[0] = 1.;
                Ok(())
            })
            .is_err()
        );
        assert!(
            pipe.process(&frame, true, &mut |_, m| {
                m.fill(1.1);
                Ok(())
            })
            .is_err()
        );
        let output = pipe
            .process(&frame, true, &mut |_, m| {
                m.fill(1.);
                Ok(())
            })
            .unwrap();
        assert_eq!(output, &frame);
    }
}
