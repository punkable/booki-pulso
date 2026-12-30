//! Fixed NV12 transport. A frame never comes from a file or a network endpoint.
pub const CLSID: u128 = 0x7cbb182b_547b_47a6_aadf_44dee814669d;
pub const SOURCE: &str = "{7CBB182B-547B-47A6-AADF-44DEE814669D}";
pub const WIDTH: usize = 1280;
pub const HEIGHT: usize = 720;
pub const Y: usize = WIDTH * HEIGHT;
pub const SIZE: usize = Y * 3 / 2;
/// MF packs numerator and denominator into a UINT64.
pub fn frame_rate(ratio: u64) -> Option<u32> {
    let numerator = ratio >> 32;
    let denominator = ratio & 0xffff_ffff;
    [30u32, 60]
        .into_iter()
        .find(|&rate| denominator != 0 && numerator == rate as u64 * denominator)
}
#[test]
fn only_exact_supported_rates_are_accepted() {
    let rate = |n: u64, d: u64| frame_rate(n << 32 | d);
    assert_eq!(rate(30, 1), Some(30));
    assert_eq!(rate(6000, 100), Some(60));
    for (n, d) in [
        (0, 0),
        (30, 0),
        (60000, 1001),
        (120, 1),
        (1, u32::MAX as u64),
    ] {
        assert_eq!(rate(n, d), None);
    }
}
pub const MAX_AGE: u64 = 500;
pub fn blank(dst: &mut [u8]) {
    let (luma, uv) = dst.split_at_mut(Y);
    luma.fill(16);
    uv.fill(128);
}
pub fn fresh(at: u64, now: u64) -> bool {
    at != 0 && now.checked_sub(at).is_some_and(|age| age < MAX_AGE)
}

// Letterbox the processed preview. BGRA to limited-range BT.601 with 2x2 chroma.
pub fn convert(src: &[u8], w: usize, h: usize, dst: &mut [u8]) -> bool {
    if dst.len() != SIZE {
        return false;
    }
    #[cfg(feature = "simd")]
    if (w, h) == (WIDTH, HEIGHT) && src.len() == 4 * Y {
        use yuv::{
            BufferStoreMut::Borrowed, YuvBiPlanarImageMut, YuvConversionMode, YuvRange,
            YuvStandardMatrix,
        };
        let (luma, uv) = dst.split_at_mut(Y);
        let mut planes = YuvBiPlanarImageMut {
            y_plane: Borrowed(luma),
            uv_plane: Borrowed(uv),
            y_stride: WIDTH as u32,
            uv_stride: WIDTH as u32,
            width: WIDTH as u32,
            height: HEIGHT as u32,
        };
        if yuv::bgra_to_yuv_nv12(
            &mut planes,
            src,
            (WIDTH * 4) as u32,
            YuvRange::Limited,
            YuvStandardMatrix::Bt601,
            YuvConversionMode::Balanced,
        )
        .is_ok()
        {
            return true;
        }
    }
    scalar(src, w, h, dst)
}
fn scalar(src: &[u8], w: usize, h: usize, dst: &mut [u8]) -> bool {
    blank(dst);
    if !(2..=1920).contains(&w) || !(2..=1080).contains(&h) || src.len() != w * h * 4 {
        return false;
    }
    let (rw, rh) = if w * HEIGHT > h * WIDTH {
        (WIDTH, (WIDTH * h / w) & !1)
    } else {
        ((HEIGHT * w / h) & !1, HEIGHT)
    };
    if rw < 2 || rh < 2 {
        return false;
    }
    let x0 = ((WIDTH - rw) / 2) & !1;
    let y0 = ((HEIGHT - rh) / 2) & !1;
    let mut xs = [0; WIDTH];
    for (i, x) in xs[..rw].iter_mut().enumerate() {
        *x = i * w / rw * 4;
    }
    let (luma, uv) = dst.split_at_mut(Y);
    for y in (0..rh).step_by(2) {
        let offsets = [y * h / rh * w * 4, (y + 1) * h / rh * w * 4];
        for x in (0..rw).step_by(2) {
            let (mut red, mut green, mut blue) = (0, 0, 0);
            for (dy, row) in offsets.into_iter().enumerate() {
                for dx in 0..2 {
                    let i = row + xs[x + dx];
                    let (b, g, r) = (src[i] as i32, src[i + 1] as i32, src[i + 2] as i32);
                    luma[(y + y0 + dy) * WIDTH + x + x0 + dx] =
                        (16 + ((66 * r + 129 * g + 25 * b + 128) >> 8)) as u8;
                    red += r;
                    green += g;
                    blue += b;
                }
            }
            let i = (y + y0) / 2 * WIDTH + x + x0;
            uv[i] = (128 + ((-38 * red - 74 * green + 112 * blue + 512) >> 10)) as u8;
            uv[i + 1] = (128 + ((112 * red - 94 * green - 18 * blue + 512) >> 10)) as u8;
        }
    }
    true
}
#[cfg(windows)]
pub mod channel;
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn never_use_stale_or_future_frames() {
        assert!(fresh(100, 599));
        for (at, now) in [(0, 1), (500, 490), (100, 600)] {
            assert!(!fresh(at, now));
        }
    }
    #[test]
    fn private_black_and_fit() {
        let mut buf = vec![0; SIZE];
        assert!(convert(&[255; 16], 2, 2, &mut buf));
        assert_eq!(buf[0], 16);
        assert_eq!(buf[Y / 2 + WIDTH / 2], 235);
        assert!(buf[Y..].iter().all(|&x| x == 128));
        assert!(!convert(&[1; 15], 2, 2, &mut buf));
        assert!(buf[..Y].iter().all(|&x| x == 16));
        assert!(convert(&[0, 0, 255, 255].repeat(16 * 9), 16, 9, &mut buf));
        assert_eq!((buf[0], buf[Y - 1], buf[Y], buf[Y + 1]), (82, 82, 90, 240));
        assert!(!convert(&[], usize::MAX, 10, &mut buf));
    }

    #[test]
    #[cfg(feature = "simd")]
    fn accelerated_conversion_respects_planes_range_and_chroma() {
        let mut expected = vec![0; SIZE];
        let mut actual = vec![0; SIZE];
        let mut seed = 91u32;
        let pixels: Vec<u8> = (0..Y * 4)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                (seed >> 24) as u8
            })
            .collect();
        assert!(scalar(&pixels, WIDTH, HEIGHT, &mut expected));
        assert!(convert(&pixels, WIDTH, HEIGHT, &mut actual));
        let difference = actual
            .iter()
            .zip(expected)
            .map(|(a, b)| a.abs_diff(b))
            .max()
            .unwrap();
        assert!(difference <= 2, "maximum channel difference {difference}");
        assert!(!convert(&pixels[4..], WIDTH, HEIGHT, &mut actual));
        assert!(actual[..Y].iter().all(|v| *v == 16));
        assert!(actual[Y..].iter().all(|v| *v == 128));
    }
    #[test]
    #[ignore = "manual synthetic timing in release mode"]
    fn timing_720p() {
        use std::{hint::black_box, time::Instant};
        let input: Vec<u8> = (0..Y * 4).map(|x| x.wrapping_mul(53) as u8).collect();
        let mut output = vec![0; SIZE];
        for (name, op) in [
            (
                "scalar",
                scalar as fn(&[u8], usize, usize, &mut [u8]) -> bool,
            ),
            ("active", convert),
        ] {
            let mut times = Vec::new();
            for i in 0..130 {
                let start = Instant::now();
                assert!(op(black_box(&input), WIDTH, HEIGHT, black_box(&mut output)));
                if i >= 10 {
                    times.push(start.elapsed())
                }
            }
            times.sort_unstable();
            println!("{name} median {:?} p95 {:?}", times[59], times[113]);
        }
    }
}
