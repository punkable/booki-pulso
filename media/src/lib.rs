//! Shared output dimensions, expressed in pixels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Resolution {
    FullHd,
    Qhd,
}
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Aspect {
    Landscape,
    Portrait,
}

pub fn dimensions(res: Resolution, aspect: Aspect) -> (u32, u32) {
    let (long, short) = match res {
        Resolution::FullHd => (1920, 1080),
        Resolution::Qhd => (2560, 1440),
    };
    match aspect {
        Aspect::Landscape => (long, short),
        Aspect::Portrait => (short, long),
    }
}
#[test]
fn all_formats() {
    use Aspect::*;
    use Resolution::*;
    assert_eq!(dimensions(FullHd, Landscape), (1920, 1080));
    assert_eq!(dimensions(FullHd, Portrait), (1080, 1920));
    assert_eq!(dimensions(Qhd, Portrait), (1440, 2560));
    assert_eq!(dimensions(Qhd, Landscape), (2560, 1440));
}
