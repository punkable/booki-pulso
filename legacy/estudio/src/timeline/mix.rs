//! Audio automation uses source milliseconds so cuts and seeks retain the same ramp.
use super::*;
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Mix {
    pub level: u16,
    pub pan: i16,
    pub points: Vec<(u64, u16)>,
}
impl Default for Mix {
    fn default() -> Self {
        Self {
            level: 100,
            pan: 0,
            points: vec![],
        }
    }
}
impl Mix {
    pub fn flat(&self) -> bool {
        self.level == 100 && self.pan == 0 && self.points.is_empty()
    }
    pub fn valid(&self, duration: u64) -> bool {
        self.level <= 200
            && (-100..=100).contains(&self.pan)
            && self.points.len() <= 24
            && self.points.windows(2).all(|p| p[0].0 < p[1].0)
            && self
                .points
                .iter()
                .all(|&(ms, level)| ms < duration && level <= 200)
    }
    pub fn point(&mut self, ms: u64, level: u16) -> bool {
        if level > 200 {
            return false;
        }
        match self.points.binary_search_by_key(&ms, |p| p.0) {
            Ok(i) => self.points[i].1 = level,
            Err(i) if self.points.len() < 24 => self.points.insert(i, (ms, level)),
            _ => return false,
        }
        true
    }
    pub fn at(&self, ms: u64) -> f32 {
        let i = self.points.partition_point(|p| p.0 <= ms);
        match (
            i.checked_sub(1).and_then(|j| self.points.get(j)),
            self.points.get(i),
        ) {
            (Some(&(a, u)), Some(&(b, v))) => {
                u as f32 + (v as f32 - u as f32) * (ms - a) as f32 / (b - a) as f32
            }
            (Some(p), _) | (_, Some(p)) => p.1 as f32,
            _ => 100.,
        }
    }
    pub(super) fn filter(&self, start: u64) -> String {
        let mut s = String::new();
        if self.pan != 0 {
            let l = 100 - self.pan.max(0);
            let r = 100 + self.pan.min(0);
            s.push_str(&format!(
                ",aformat=channel_layouts=stereo,pan=stereo|c0={:.2}*c0|c1={:.2}*c1",
                l as f32 / 100.,
                r as f32 / 100.
            ));
        }
        if let Some(&(_, first)) = self.points.first() {
            // FFmpeg normally evaluates volume per decoder packet. Reframe only
            // automated clips into 1 ms blocks at 48 kHz without padding the end.
            let mut expr = first.to_string();
            for pair in self.points.windows(2) {
                let [(a, u), (b, v)] = [pair[0], pair[1]];
                let delta = i32::from(v) - i32::from(u);
                if delta != 0 {
                    expr += &format!("+({delta})*clip((t*1000+{start}-{a})/{},0,1)", b - a);
                }
            }
            s += &format!(
                ",asetnsamples=n=48:p=0,volume='({expr})/100':eval=frame,asetnsamples=n=960:p=0"
            );
        }
        s
    }
}
impl Clip {
    pub fn level_at(&self, ms: u64) -> f32 {
        if self.muted {
            0.
        } else {
            self.mix.at(ms) * self.mix.level as f32 * self.gain as f32 / 10000.
        }
    }
    pub fn fade_audio(&mut self, enter: bool, ms: u64) -> bool {
        let n = ms.min((self.end - self.start - 1) / 2);
        if n == 0 {
            return false;
        }
        let (a, b) = if enter {
            (self.start, self.start + n)
        } else {
            (self.end - 1 - n, self.end - 1)
        };
        let mut mix = self.mix.clone();
        let level = mix.at(if enter { b } else { a }).round() as u16;
        mix.points.retain(|p| p.0 < a || p.0 > b);
        if !mix.point(a, if enter { 0 } else { level })
            || !mix.point(b, if enter { level } else { 0 })
        {
            return false;
        }
        self.mix = mix;
        true
    }
}
#[test]
fn automation_is_bounded_and_interpolated() {
    let mut mix = Mix::default();
    assert_eq!(mix.at(0), 100.);
    for i in (0..24).rev() {
        assert!(mix.point(i * 20 + 20, i as u16 * 8));
    }
    assert!(!mix.point(1, 80));
    assert!(mix.point(20, 0));
    assert!(mix.valid(500));
    assert_eq!((mix.at(0), mix.at(30), mix.at(490)), (0., 4., 184.));
    assert!(!mix.valid(480));
    mix.pan = 101;
    assert!(!mix.valid(500));
}
