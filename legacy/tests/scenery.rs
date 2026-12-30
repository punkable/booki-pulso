// A generated test frame for the window selector and timeline fixtures.
fn landscape(w: i32, h: i32) -> Vec<u8> {
    let mut data = Vec::with_capacity((w * h * 4) as usize);
    let ridge = |x: f32, j: f32| {
        (x * 15. + j).sin() * 0.037 + (x * 39. + j).sin() * 0.017 + (x * 65.).cos() * 0.008
    };
    for row in 0..h {
        let y = row as f32 / h as f32;
        for col in 0..w {
            let x = col as f32 / w as f32;
            let distance = ((x - 0.62) * 1.778).hypot(y - 0.41);
            let glow = (1. - distance * 1.85).max(0.);
            let mut rgb = [
                79. + 195. * y + glow * 100.,
                65. + 64. * y + glow * 70.,
                148. + 14. * y - glow * 32.,
            ];
            if distance < 0.181 {
                rgb = [255., 234. - y * 60., 155. - y * 55.]
            }
            for j in 0..4 {
                let z = j as f32;
                if y > 0.57 + z * 0.062 - (x - 0.59).abs() * (0.31 + 0.26 * z) + ridge(x, z * 17.) {
                    rgb = [172. - z * 47., 85. - z * 18., 132. - z * 13.];
                }
            }
            if y > 0.64 {
                let t = y - 0.64;
                let b = 0.58 - t * 0.32 + 0.039 * (t * 20.).sin();
                let edge = (x - b).abs();
                if edge < t * 0.94 {
                    rgb = if edge > t * 0.91 {
                        [236., 124., 118.]
                    } else if edge < t * 0.014 && (1. / (t + 0.015)) % 2. > 0.95 {
                        [255., 200., 131.]
                    } else {
                        [48. - t * 60., 36. - t * 30., 71. - t * 68.]
                    };
                }
            }
            data.extend([rgb[2] as u8, rgb[1] as u8, rgb[0] as u8, 255]);
        }
    }
    data
}
