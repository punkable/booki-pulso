//! Project export settings and target-size estimation.
use booki_media::{Aspect, Resolution, dimensions};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Frame {
    FitBlur,
    Crop,
    FitColor,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Export {
    pub aspect: Aspect,
    pub resolution: Resolution,
    pub frame: Frame,
}
impl Export {
    pub fn vertical(resolution: Resolution) -> Self {
        Self {
            aspect: Aspect::Portrait,
            resolution,
            frame: Frame::FitBlur,
        }
    }
    pub fn size(self) -> (u32, u32) {
        dimensions(self.resolution, self.aspect)
    }
}
/// Decimal MB and kb/s. Leave 5% for muxing and rate variation.
/// The final file still needs to be checked against the requested limit.
pub fn video_kbps(limit_mb: u32, duration_ms: u64, audio_kbps: u32) -> Option<u32> {
    let budget = u64::from(limit_mb) * 7_600_000;
    let video = budget
        .checked_div(duration_ms)?
        .checked_sub(u64::from(audio_kbps))?;
    u32::try_from(video).ok().filter(|v| *v > 0)
}
#[test]
fn vertical_preserves_the_whole_image() {
    let e = Export::vertical(Resolution::FullHd);
    assert_eq!(e.frame, Frame::FitBlur);
    assert_eq!(e.size(), (1080, 1920));
}
#[test]
fn budget_accounts_for_sound_and_rejects_impossible_targets() {
    assert_eq!(video_kbps(50, 100_000, 192), Some(3608));
    assert_eq!(video_kbps(1, 100_000, 192), None);
    assert_eq!(video_kbps(50, 0, 192), None);
    assert_eq!(video_kbps(0, 1000, 0), None);
}
