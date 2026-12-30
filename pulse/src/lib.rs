//! Pulse has no recorder, editor, network client or persistent device log.
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Effect {
    Mic,
    Green,
    Blur,
}
impl Effect {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "mic" => Some(Self::Mic),
            "green" => Some(Self::Green),
            "blur" => Some(Self::Blur),
            _ => None,
        }
    }
}
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Issue {
    NotInstalled,
    Library,
    Model,
    Format,
    Processing,
    Device,
    Usage,
}
impl Issue {
    pub fn code(self) -> &'static str {
        match self {
            Self::NotInstalled => "MISSING",
            Self::Library => "LIBRARY",
            Self::Model => "MODEL",
            Self::Format => "FORMAT",
            Self::Processing => "PROCESSING",
            Self::Device => "DEVICE",
            Self::Usage => "USAGE",
        }
    }
}
pub type Result<T> = std::result::Result<T, Issue>;

/// Straight alpha, BGR24. A missing/invalid mask must not expose the camera.
pub fn green(image: &[u8], mask: &[u8], output: &mut [u8]) -> Result<()> {
    if image.len() != output.len()
        || mask.len().checked_mul(3) != Some(image.len())
        || image.is_empty()
    {
        output.fill(0);
        return Err(Issue::Format);
    }
    for ((pixel, dst), &alpha) in image
        .as_chunks::<3>()
        .0
        .iter()
        .zip(output.as_chunks_mut::<3>().0.iter_mut())
        .zip(mask)
    {
        let a = u32::from(alpha);
        for k in 0..3 {
            let background = if k == 1 { 255 } else { 0 };
            dst[k] = ((a * u32::from(pixel[k]) + (255 - a) * background + 127) / 255) as u8;
        }
    }
    Ok(())
}

/// AFX consumes fixed blocks. Never pass the original microphone through
/// to the virtual source if initialization or processing fails.
pub fn denoise(
    input: &[f32],
    output: &mut [f32],
    process: impl FnOnce(&[f32], &mut [f32]) -> Result<()>,
) -> Result<()> {
    output.fill(0.);
    if input.is_empty() || input.len() != output.len() || input.iter().any(|x| !x.is_finite()) {
        return Err(Issue::Format);
    }
    if process(input, output).is_err() || output.iter().any(|x| !x.is_finite()) {
        output.fill(0.);
        return Err(Issue::Processing);
    }
    for x in output {
        *x = x.clamp(-1., 1.);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn person_background_and_edges() {
        let mut out = [0; 9];
        green(
            &[255, 0, 20, 255, 0, 20, 255, 0, 20],
            &[255, 0, 128],
            &mut out,
        )
        .unwrap();
        assert_eq!(out, [255, 0, 20, 0, 255, 0, 128, 127, 10]);
    }
    #[test]
    fn invalid_mask_closes_picture() {
        let mut out = [255; 9];
        assert!(green(&[12; 9], &[1], &mut out).is_err());
        assert_eq!(out, [0; 9]);
    }
    #[test]
    fn broken_processor_does_not_pass_audio() {
        let mut out = [1.; 480];
        for fail in [false, true] {
            assert!(
                denoise(&[0.5; 480], &mut out, |_, dst| {
                    dst[0] = 0.8;
                    if fail {
                        return Err(Issue::Processing);
                    }
                    dst[1] = f32::NAN;
                    Ok(())
                })
                .is_err()
            );
            assert_eq!(out, [0.; 480]);
        }
    }
    #[test]
    fn audio_limited_and_bounded() {
        let mut out = [0.; 3];
        denoise(&[0.1; 3], &mut out, |_, dst| {
            dst.copy_from_slice(&[-2., 0.3, 2.]);
            Ok(())
        })
        .unwrap();
        assert_eq!(out, [-1., 0.3, 1.]);
    }
    #[test]
    fn legacy_commands_never_start_sensors() {
        for old in [
            "--primary",
            "--window",
            "--practice",
            "START",
            "EDITOR",
            "--devices",
        ] {
            assert_eq!(Effect::parse(old), None)
        }
    }
}

/// WASAPI packets are not necessarily the same size as an AFX block.
/// Accumulate exactly one block and pass only the filtered samples to the sink.
#[cfg(feature = "vb-cable")]
pub struct Blocks {
    input: Vec<f32>,
    filtered: Vec<f32>,
    used: usize,
}

#[cfg(feature = "vb-cable")]
impl Blocks {
    pub fn new(size: usize) -> Result<Self> {
        if !matches!(size, 480 | 960) {
            return Err(Issue::Format);
        }
        Ok(Self {
            input: vec![0.; size],
            filtered: vec![0.; size],
            used: 0,
        })
    }

    pub fn discard(&mut self) {
        self.input.fill(0.);
        self.filtered.fill(0.);
        self.used = 0;
    }

    pub fn feed(
        &mut self,
        bytes: &[u8],
        mut process: impl FnMut(&[f32], &mut [f32]) -> Result<()>,
        mut send: impl FnMut(&[f32]) -> Result<()>,
    ) -> Result<()> {
        let (samples, tail) = bytes.as_chunks::<4>();
        if !tail.is_empty() {
            return Err(Issue::Format);
        }
        for sample in samples {
            self.input[self.used] = f32::from_le_bytes(*sample);
            self.used += 1;
            if self.used == self.input.len() {
                self.used = 0;
                denoise(&self.input, &mut self.filtered, &mut process)?;
                send(&self.filtered)?;
            }
        }
        Ok(())
    }
}

#[cfg(all(test, feature = "vb-cable"))]
mod stream_tests {
    use super::*;
    #[test]
    fn discontinuity_drops_the_old_partial_block() {
        let mut b = Blocks::new(480).unwrap();
        b.feed(&[0; 479 * 4], |_, _| unreachable!(), |_| unreachable!())
            .unwrap();
        b.discard();
        let new = 0.25f32.to_le_bytes().repeat(480);
        let mut called = false;
        b.feed(
            &new,
            |src, dst| {
                assert!(src.iter().all(|x| *x == 0.25));
                dst.fill(0.1);
                Ok(())
            },
            |_| {
                called = true;
                Ok(())
            },
        )
        .unwrap();
        assert!(called);
    }
    #[test]
    fn uneven_packets_preserve_sequence_and_only_send_processed_audio() {
        let mut blocks = Blocks::new(480).unwrap();
        let mut sent = Vec::new();
        let bytes: Vec<_> = (0..999)
            .flat_map(|i| (i as f32 / 1000.).to_le_bytes())
            .collect();
        for packet in bytes.chunks(4 * 213) {
            blocks
                .feed(
                    packet,
                    |src, dst| {
                        for (x, y) in src.iter().zip(dst) {
                            *y = -*x;
                        }
                        Ok(())
                    },
                    |block| {
                        sent.extend_from_slice(block);
                        Ok(())
                    },
                )
                .unwrap();
        }
        assert_eq!(sent.len(), 960);
        for (i, x) in sent.iter().enumerate() {
            assert_eq!(*x, -(i as f32 / 1000.));
        }
    }
    #[test]
    fn no_audio_on_engine_failure_or_malformed_packets() {
        let mut blocks = Blocks::new(960).unwrap();
        for n in [1, 3840] {
            assert!(
                blocks
                    .feed(
                        &vec![0; n],
                        |_, _| Err(Issue::Processing),
                        |_| panic!("unfiltered")
                    )
                    .is_err()
            );
        }
    }
}

pub mod cable;

pub mod inputs;

#[cfg(feature = "live")]
pub mod voice;

#[cfg(feature = "live")]
pub mod portrait;

#[cfg(feature = "live")]
pub mod demand;

#[cfg(feature = "live")]
pub mod motion;

#[cfg(feature = "live")]
pub mod system_camera;
