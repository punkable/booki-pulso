//! Local engines work at 48 kHz, mono. Never mix a failed result with the original.
use crate::{Issue, Result};
pub const HOP: usize = 480;

pub enum Filter {
    Fast(Box<nnnoiseless::DenoiseState<'static>>),
    #[cfg(feature = "quality")]
    Deep(Box<deep_filter_rt::tract::DfTract>),
}

impl Filter {
    pub fn new(profile: &str) -> Result<Self> {
        match profile {
            "light" => Ok(Self::Fast(nnnoiseless::DenoiseState::new())),
            #[cfg(feature = "quality")]
            "balanced" | "strong" => {
                let mut df = deep_filter_rt::tract::DfTract::default();
                if df.hop_size != HOP || df.ch != 1 {
                    return Err(Issue::Format);
                }
                if profile == "balanced" {
                    df.set_atten_lim(9.);
                }
                Ok(Self::Deep(Box::new(df)))
            }
            #[cfg(not(feature = "quality"))]
            "balanced" | "strong" => Err(Issue::NotInstalled),
            _ => Err(Issue::Usage),
        }
    }

    pub fn process(&mut self, src: &[f32], dst: &mut [f32]) -> Result<()> {
        dst.fill(0.);
        if src.len() != HOP || dst.len() != HOP || src.iter().any(|v| !v.is_finite()) {
            return Err(Issue::Format);
        }
        match self {
            Self::Fast(model) => {
                let mut input = [0f32; HOP];
                for (v, x) in input.iter_mut().zip(src) {
                    *v = x.clamp(-1., 1.) * 32767.;
                }
                model.process_frame(dst, &input);
                for y in dst.iter_mut() {
                    *y /= 32767.;
                }
            }
            #[cfg(feature = "quality")]
            Self::Deep(model) => {
                let input =
                    ndarray::ArrayView2::from_shape((1, HOP), src).map_err(|_| Issue::Format)?;
                let out = ndarray::ArrayViewMut2::from_shape((1, HOP), &mut *dst)
                    .map_err(|_| Issue::Format)?;
                if model.process(input, out).is_err() {
                    dst.fill(0.);
                    return Err(Issue::Processing);
                }
            }
        }
        if dst.iter().any(|v| !v.is_finite()) {
            dst.fill(0.);
            return Err(Issue::Processing);
        }
        for y in dst {
            *y = y.clamp(-1., 1.);
        }
        Ok(())
    }
}

pub fn check(profile: &str) -> Result<()> {
    let mut filter = Filter::new(profile)?;
    let mut target = [0.; HOP];
    let mut input = [0.; HOP];
    for n in 0..20 {
        input[n] = 0.02;
        filter.process(&input, &mut target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_filters_handle_real_blocks_and_reject_corruption() {
        for profile in ["light", "balanced", "strong"] {
            if !cfg!(feature = "quality") && profile != "light" {
                continue;
            }
            check(profile).unwrap();
            let mut model = Filter::new(profile).unwrap();
            let mut output = [0.1; HOP];
            assert!(model.process(&[f32::NAN; HOP], &mut output).is_err());
            assert_eq!(output, [0.; HOP]);
        }
        assert!(Filter::new("bypass").is_err());
    }
}
