//! Visibility controls the local preview only. A consumer always wins over
//! minimization. The selected microphone is independent of video demand.
use std::time::{Duration, Instant};
#[derive(Default)]
pub struct VideoDemand {
    idle_since: Option<Instant>,
}
impl VideoDemand {
    pub fn needed(&mut self, now: Instant, visible: bool, receiver: bool) -> bool {
        if visible || receiver {
            self.idle_since = None;
            return true;
        }
        // Avoid repeatedly tearing down the camera when Alt-Tabbing or
        // when a call negotiates a replacement stream.
        now.saturating_duration_since(*self.idle_since.get_or_insert(now)) < Duration::from_secs(2)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn hidden_without_a_reader_sleeps_and_resumes_in_the_same_session() {
        let mut d = VideoDemand::default();
        let t = Instant::now();
        let at = |ms| t + Duration::from_millis(ms);
        assert!(d.needed(t, false, false));
        assert!(d.needed(at(1999), false, false));
        assert!(!d.needed(at(2000), false, false));
        assert!(d.needed(at(2200), false, true));
        assert!(d.needed(at(20000), false, true));
        assert!(d.needed(at(20001), false, false));
        assert!(!d.needed(at(22001), false, false));
        assert!(d.needed(at(23000), true, false));
        assert!(d.needed(at(30000), true, false));
    }
}
