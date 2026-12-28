//! A project owns its compact SDR colour table. Never resolve a file path from a grade.
use serde::{Deserialize, Serialize};
use std::{fmt::Write, io, io::Read, path::Path};
pub const EDGE: usize = 17;
pub const N: usize = EDGE * EDGE * EDGE;
pub const NAMES: [&str; 5] = ["Original", "Ámbar", "Índigo", "Plata", "Bosque"];
pub const PRESETS: [[i8; 9]; 5] = [
    [0; 9],
    [5, 18, 29, -10, 19, -22, 4, 0, -6],
    [-4, 28, -28, 12, 10, -12, -6, 1, 7],
    [8, 38, 0, -100, 13, -18, 0, 0, 0],
    [2, 15, -8, -21, 15, -18, -5, 6, -1],
];
#[derive(Default, Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Color {
    // Exposure, contrast, temperature, saturation, shadows, highlights and RGB midpoints.
    pub adjust: [i8; 9],
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub lut: Vec<[u8; 3]>,
}
fn bad() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn coords(i: usize) -> [f32; 3] {
    [i % EDGE, i / EDGE % EDGE, i / EDGE / EDGE].map(|v| v as f32 / (EDGE - 1) as f32)
}
fn sample(values: &[[u8; 3]], n: usize, rgb: [f32; 3]) -> [f32; 3] {
    let x = rgb.map(|c| c.clamp(0., 1.) * (n - 1) as f32);
    let base = x.map(|c| (c as usize).min(n - 2));
    let mut out = [0.; 3];
    for mask in 0..8 {
        let mut weight = 1.;
        let mut index = 0;
        for k in (0..3).rev() {
            let t = x[k] - base[k] as f32;
            let hi = (mask >> k) & 1;
            weight *= if hi == 1 { t } else { 1. - t };
            index = index * n + base[k] + hi;
        }
        for (to, v) in out.iter_mut().zip(values[index]) {
            *to += weight * v as f32 / 255.;
        }
    }
    out
}
impl Color {
    pub fn valid(&self) -> bool {
        (self.lut.is_empty() || self.lut.len() == N)
            && self.adjust.iter().all(|v| (-100..=100).contains(v))
    }
    pub fn enabled(&self) -> bool {
        self.adjust != [0; 9] || !self.lut.is_empty()
    }
    pub fn rgb(&self, mut x: [f32; 3]) -> [u8; 3] {
        if self.lut.len() == N {
            x = sample(&self.lut, EDGE, x)
        }
        let a = self.adjust.map(|v| v as f32 / 100.);
        let gain = (a[0] * 2.).exp2();
        for (v, t) in x.iter_mut().zip([0.14, 0.02, -0.16]) {
            *v = ((*v * gain - 0.5) * (1. + a[1] * 0.8) + 0.5 + t * a[2]).clamp(0., 1.);
            *v += 0.36 * (a[4] * (1. - *v).powi(2) + a[5] * v.powi(2));
        }
        let l = x[0] * 0.2126 + x[1] * 0.7152 + x[2] * 0.0722;
        std::array::from_fn(|i| {
            let t = (l + (x[i] - l) * (1. + a[3])).clamp(0., 1.);
            ((t + a[6 + i] * t * (1. - t)) * 255.).round() as u8
        })
    }
    pub fn table(&self) -> Vec<[u8; 3]> {
        (0..N).map(|i| self.rgb(coords(i))).collect()
    }
    pub fn cube(&self) -> String {
        let mut s = format!("LUT_3D_SIZE {EDGE}\n");
        for [r, g, b] in self.table() {
            let _ = writeln!(
                s,
                "{:.6} {:.6} {:.6}",
                r as f32 / 255.,
                g as f32 / 255.,
                b as f32 / 255.
            );
        }
        s
    }
    pub fn import(path: &Path) -> io::Result<Self> {
        if !path
            .extension()
            .is_some_and(|s| s.eq_ignore_ascii_case("cube"))
        {
            return Err(bad());
        }
        let mut body = String::new();
        std::fs::File::open(path)?
            .take(12_000_001)
            .read_to_string(&mut body)?;
        if body.len() > 12_000_000 {
            return Err(bad());
        }
        Self::parse(&body)
    }
    fn parse(body: &str) -> io::Result<Self> {
        let mut n = 0usize;
        let mut v = Vec::new();
        for line in body.lines() {
            let line = line.split('#').next().unwrap_or("").trim();
            if line.is_empty() || line.starts_with("TITLE ") {
                continue;
            }
            let mut words = line.split_whitespace();
            let first = words.next().ok_or_else(bad)?;
            if first == "LUT_3D_SIZE" && n == 0 {
                n = words.next().and_then(|s| s.parse().ok()).ok_or_else(bad)?;
                if !(2..=65).contains(&n) || words.next().is_some() {
                    return Err(bad());
                }
                continue;
            }
            let domain = matches!(first, "DOMAIN_MIN" | "DOMAIN_MAX");
            let mut fields = (!domain).then_some(first).into_iter().chain(words);
            let mut triple = [0; 3];
            for ch in &mut triple {
                let val = fields
                    .next()
                    .and_then(|s| s.parse::<f32>().ok())
                    .filter(|v| v.is_finite())
                    .ok_or_else(bad)?;
                if domain && val != if first == "DOMAIN_MIN" { 0. } else { 1. } {
                    return Err(bad());
                }
                *ch = (val.clamp(0., 1.) * 255.).round() as u8;
            }
            if fields.next().is_some() {
                return Err(bad());
            }
            if !domain {
                if v.len() >= n.pow(3) {
                    return Err(bad());
                }
                v.push(triple);
            }
        }
        if n < 2 || v.len() != n.pow(3) {
            return Err(bad());
        }
        Ok(Self {
            adjust: [0; 9],
            lut: (0..N)
                .map(|i| sample(&v, n, coords(i)).map(|c| (c * 255.).round() as u8))
                .collect(),
        })
    }
}
#[test]
fn cubes_are_bounded_and_round_trip() {
    for s in [
        "LUT_3D_SIZE 66",
        "LUT_3D_SIZE 17\nNaN 0 0",
        "LUT_3D_SIZE 3\n0 1 2",
        "LUT_1D_SIZE 256",
    ] {
        assert!(Color::parse(s).is_err());
    }
    let tone = Color {
        adjust: PRESETS[2],
        ..Default::default()
    };
    assert_eq!(Color::parse(&tone.cube()).unwrap().lut, tone.table());
    assert!(Color::default().rgb([0.5; 3]) == [128; 3]);
}
