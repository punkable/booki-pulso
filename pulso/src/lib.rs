//! Recorder profile decisions. Capture and hardware negotiation are separate.
use booki_media::{Aspect, Resolution, dimensions};
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Preview {
    Normal,
    Reduced,
    Off,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rate {
    Fps60,
    Fps30,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Profile {
    pub resolution: Resolution,
    pub rate: Rate,
    pub preview: Preview,
    pub adaptive: bool,
}
impl Profile {
    pub fn size(self) -> (u32, u32) {
        dimensions(self.resolution, Aspect::Landscape)
    }
    /// Call once per sustained overload interval, never once per frame.
    pub fn lower_load(self) -> Self {
        if !self.adaptive {
            return self;
        }
        match self.preview {
            Preview::Normal => Self {
                preview: Preview::Reduced,
                ..self
            },
            Preview::Reduced => Self {
                preview: Preview::Off,
                ..self
            },
            Preview::Off => Self {
                rate: Rate::Fps30,
                ..self
            },
        }
    }
}
#[test]
fn protects_recording_before_changing_rate() {
    let p = Profile {
        resolution: Resolution::Qhd,
        rate: Rate::Fps60,
        preview: Preview::Normal,
        adaptive: false,
    };
    assert_eq!(p.lower_load(), p);
    let p = Profile {
        adaptive: true,
        ..p
    }
    .lower_load();
    assert_eq!(p.preview, Preview::Reduced);
    let p = p.lower_load();
    assert_eq!((p.preview, p.rate), (Preview::Off, Rate::Fps60));
    let p = p.lower_load();
    assert_eq!(p.rate, Rate::Fps30);
    assert_eq!(p.size(), (2560, 1440));
    assert_eq!(p.lower_load(), p);
}
