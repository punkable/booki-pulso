//! Booki sends only resolved colour, radius, opacity and motion. Keep the
//! viewing surround neutral and dark, including with a light desktop.
use super::*;
pub struct Look {
    accent: u32,
    surface: u32,
    radius: i32,
    pub animate: bool,
}
fn rgb(c: u32) -> [u8; 3] {
    let [r, g, b, _] = c.to_le_bytes();
    [r, g, b]
}
fn mix(a: u32, b: u32, k: f32) -> u32 {
    let (a, b) = (rgb(a), rgb(b));
    let mut out = [0; 4];
    for i in 0..3 {
        out[i] = ((1. - k) * a[i] as f32 + k * b[i] as f32).round() as u8;
    }
    u32::from_le_bytes(out)
}
impl Look {
    pub fn current() -> &'static Self {
        static STYLE: std::sync::OnceLock<Look> = std::sync::OnceLock::new();
        STYLE.get_or_init(|| {
            let mut look = Look {
                accent: GOLD,
                surface: PANEL,
                radius: 14,
                animate: true,
            };
            if let Ok(s) = std::env::var("PULSO_LOOK") {
                let v = s
                    .split(',')
                    .filter_map(|n| n.parse::<f32>().ok().filter(|n| n.is_finite()))
                    .collect::<Vec<_>>();
                if let [r, g, b, x, y, z, radius, opacity, motion] = v[..] {
                    let color = u32::from_le_bytes([r as u8, g as u8, b as u8, 0]);
                    look.accent = mix(
                        color,
                        0xffffff,
                        if r * 0.21 + g * 0.72 + b * 0.07 < 145. {
                            0.54
                        } else {
                            0.14
                        },
                    );
                    let fill = u32::from_le_bytes([x as u8, y as u8, z as u8, 0]);
                    look.surface = mix(PANEL, fill, 0.06 + 0.06 * opacity.clamp(0., 1.));
                    look.radius = (radius as i32).clamp(0, 21);
                    look.animate = motion != 0.;
                }
            }
            look
        })
    }
    pub fn color(&self, c: u32) -> u32 {
        match c {
            GOLD => self.accent,
            PANEL => self.surface,
            CARD => mix(self.surface, 0xffffff, 0.065),
            0x293240 | 0x26303d | 0x2a3039 => mix(self.surface, self.accent, 0.155),
            0x3d5063 | 0x536f94 => mix(self.surface, self.accent, 0.40),
            _ => c,
        }
    }
    pub fn radius(&self, r: i32) -> i32 {
        if (6..=16).contains(&r) {
            (self.radius * r / 14).min(18)
        } else {
            r
        }
    }
}
