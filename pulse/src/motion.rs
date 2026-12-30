//! Timing and color helpers, independent of the capture device.
use std::time::Duration;

/// Prefer native 720p. Accept 59.94 as well as 60 without equating 30 with 60.
pub fn fast_format(w: u32, h: u32, n: u32, d: u32) -> Option<u64> {
    let (n, d) = (u64::from(n), u64::from(d));
    if d == 0
        || n * 100 < 5990 * d
        || n > 60 * d
        || !(640..=1920).contains(&w)
        || !(360..=1080).contains(&h)
        || !w.is_multiple_of(2)
        || !h.is_multiple_of(2)
    {
        return None;
    }
    let aspect = (w * 9).abs_diff(h * 16);
    Some(u64::from(aspect) * 10_000_000 + u64::from((w * h).abs_diff(1280 * 720)))
}

pub fn interval(fast: bool, visible: bool, receiver: u32) -> Duration {
    let fps = if fast && (visible || receiver == 60) {
        60
    } else {
        30
    };
    Duration::from_nanos(1_000_000_000 / fps)
}

/// Lift midtones without clipping highlights or changing the chroma key.
const fn fill_curve() -> [u8; 256] {
    let mut curve = [0; 256];
    let mut i = 0;
    while i < 256 {
        curve[i] = (i + (i * (255 - i) + 340) / 680) as u8;
        i += 1;
    }
    curve
}
const FILL: [u8; 256] = fill_curve();
pub fn bgra(rgb: &[u8], dst: &mut [u8], light: bool) {
    let pairs = dst
        .as_chunks_mut::<4>()
        .0
        .iter_mut()
        .zip(rgb.as_chunks::<3>().0);
    if light {
        for (out, &[r, g, b]) in pairs {
            *out = [FILL[b as usize], FILL[g as usize], FILL[r as usize], 255];
        }
    } else {
        for (out, &[r, g, b]) in pairs {
            *out = [b, g, r, 255];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ranks_native_modes_and_validates_ratios() {
        assert!(
            fast_format(1280, 720, 60000, 1001).unwrap() < fast_format(1920, 1080, 60, 1).unwrap()
        );
        for (n, d) in [(0, 0), (30, 1), (30000, 1001), (120, 1), (1, u32::MAX)] {
            assert_eq!(fast_format(1280, 720, n, d), None);
        }
        assert_eq!(fast_format(0, 720, 60, 1), None);
        assert_eq!(fast_format(3840, 2160, 60, 1), None);
    }
    #[test]
    fn low_power_or_a_hidden_30_fps_client_caps_the_work() {
        for (fast, visible, receiver, ms) in [
            (false, true, 60, 33),
            (true, false, 30, 33),
            (true, false, 60, 16),
            (true, true, 0, 16),
            (true, false, 0, 33),
        ] {
            assert_eq!(interval(fast, visible, receiver).as_millis(), ms);
        }
    }
    #[test]
    fn lift_preserves_chroma_and_highlights() {
        let src = [0, 255, 0, 255, 255, 255, 56, 80, 90];
        let mut dst = [0; 12];
        bgra(&src, &mut dst, false);
        assert_eq!(dst, [0, 255, 0, 255, 255, 255, 255, 255, 90, 80, 56, 255]);
        bgra(&src, &mut dst, true);
        assert_eq!(&dst[..8], &[0, 255, 0, 255, 255, 255, 255, 255]);
        assert!(dst[8] > 90 && dst[10] > 56 && dst[11] == 255);
        assert!(FILL.windows(2).all(|pair| pair[0] <= pair[1]));
    }
}

/// Host-only estimate. Mask is synthetic. Camera, WinML, display and NV12 excluded.
#[test]
#[ignore = "manual 720p CPU timing in release mode"]
fn timing_composite_720p() {
    use std::{hint::black_box, time::Instant};
    let image = image::RgbImage::from_fn(1280, 720, |x, y| {
        image::Rgb([x as u8, y as u8, (x + y) as u8])
    });
    let mut bytes = vec![0; 1280 * 720 * 4];
    let mut pipe = crate::portrait::Pipeline::new(image.dimensions()).unwrap();
    let mask: Vec<_> = (0..256 * 256)
        .map(|p| {
            let x = (p % 256) as f32 - 128.;
            let y = (p / 256) as f32 - 130.;
            ((90. - (x * x + y * y).sqrt()) / 10.).clamp(0., 1.)
        })
        .collect();
    for (mode, light) in [(None, false), (Some(2), false), (Some(2), true)] {
        let mut times = Vec::new();
        for i in 0..130 {
            let now = Instant::now();
            let frame = pipe
                .process(black_box(&image), mode, false, &mut |_, out| {
                    out.copy_from_slice(&mask);
                    Ok(())
                })
                .unwrap();
            bgra(frame, &mut bytes, light);
            black_box(&bytes);
            if i >= 10 {
                times.push(now.elapsed().as_micros());
            }
        }
        times.sort_unstable();
        println!(
            "blur {mode:?} fill {light} p50 {} us p95 {} us",
            times[59], times[113]
        );
    }
}
