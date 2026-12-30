//! Only a complete, current mask can produce a frame. Input and output are RGB.
use crate::{Issue, Result};
use image::{GrayImage, Rgb, RgbImage, imageops};
const SIDE: u32 = 256;
const COUNT: usize = 256 * 256;
use fast_image_resize::{FilterType, ResizeAlg, ResizeOptions, Resizer};

pub struct Pipeline {
    scale: Resizer,
    reduced: RgbImage,
    input: Vec<f32>,
    probs: Vec<f32>,
    small: GrayImage,
    mask: GrayImage,
    output: RgbImage,
}

impl Pipeline {
    pub fn new((w, h): (u32, u32)) -> Result<Self> {
        if w == 0 || h == 0 || w > 1920 || h > 1080 {
            return Err(Issue::Format);
        }
        Ok(Self {
            scale: Resizer::new(),
            reduced: RgbImage::new(SIDE, SIDE),
            input: vec![0.; COUNT * 3],
            probs: vec![0.; COUNT],
            small: GrayImage::new(SIDE, SIDE),
            mask: GrayImage::new(w, h),
            output: RgbImage::new(w, h),
        })
    }

    pub fn process(
        &mut self,
        frame: &RgbImage,
        effect: Option<u8>,
        planar: bool,
        infer: &mut impl FnMut(&[f32], &mut [f32]) -> Result<()>,
    ) -> Result<&RgbImage> {
        // The output is private and only handed off after a complete successful evaluation.
        if self.output.dimensions() != frame.dimensions() {
            return Err(Issue::Format);
        }
        let options = ResizeOptions::new().resize_alg(ResizeAlg::Convolution(FilterType::Bilinear));
        self.scale
            .resize(frame, &mut self.reduced, &options)
            .map_err(|_| Issue::Format)?;
        if planar {
            for (i, pixel) in self.reduced.pixels().enumerate() {
                for c in 0..3 {
                    self.input[c * COUNT + i] = pixel[c] as f32 / 127.5 - 1.;
                }
            }
        } else {
            for (x, y) in self.input.iter_mut().zip(self.reduced.as_raw()) {
                *x = *y as f32 / 255.;
            }
        }
        self.probs.fill(f32::NAN);
        infer(&self.input, &mut self.probs)?;
        for (dst, &p) in self.small.iter_mut().zip(&self.probs) {
            if !(0.0..=1.0).contains(&p) {
                return Err(Issue::Processing);
            }
            let a = if planar {
                p
            } else {
                ((p - 0.18) / 0.70).clamp(0., 1.)
            };
            *dst = (255. * a * a * (3. - 2. * a)).round() as u8;
        }
        self.scale
            .resize(&self.small, &mut self.mask, &options)
            .map_err(|_| Issue::Format)?;
        if let Some(strength) = effect {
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
            let soft = imageops::blur(&weighted, f32::from(strength.clamp(1, 6)));
            let back = RgbImage::from_fn(64, 64, |x, y| {
                let [r, g, b, a] = soft[(x, y)].0;
                Rgb([r, g, b].map(|v| (255. * v / a.max(1e-6)).round() as u8))
            });
            self.scale
                .resize(&back, &mut self.output, &options)
                .map_err(|_| Issue::Format)?;
        }
        for ((dst, src), &a) in self
            .output
            .as_chunks_mut::<3>()
            .0
            .iter_mut()
            .zip(frame.as_chunks::<3>().0)
            .zip(self.mask.iter())
        {
            if effect.is_none() {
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn invalid_masks_never_publish_a_previous_or_raw_frame() {
        assert!(Pipeline::new((0, 0)).is_err());
        let mut pipeline = Pipeline::new((80, 60)).unwrap();
        let input = RgbImage::from_pixel(80, 60, Rgb([255, 0, 0]));
        let green = pipeline
            .process(&input, None, false, &mut |rgb, a| {
                assert_eq!(&rgb[..3], &[1., 0., 0.]);
                a.fill(0.);
                Ok(())
            })
            .unwrap();
        assert!(green.pixels().all(|p| p.0 == [0, 255, 0]));
        assert!(
            pipeline
                .process(&input, None, false, &mut |_, a| {
                    a[0] = 1.;
                    Ok(())
                })
                .is_err()
        );
        assert!(
            pipeline
                .process(&input, Some(2), true, &mut |_, _| Err(Issue::Device))
                .is_err()
        );
        assert!(
            pipeline
                .process(&input, None, true, &mut |_, a| {
                    a.fill(1.01);
                    Ok(())
                })
                .is_err()
        );
        let foreground = pipeline
            .process(&input, Some(2), true, &mut |rgb, a| {
                assert_eq!(rgb[COUNT], -1.);
                a.fill(1.);
                Ok(())
            })
            .unwrap();
        assert_eq!(foreground, &input);
    }
}
