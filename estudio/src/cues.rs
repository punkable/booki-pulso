//! Short, locally synthesized interface cues and optional editing effects.
//! No decoder or audio engine is started by the dock at idle.
use std::{
    f32::consts::{PI, TAU},
    io,
};
pub fn wave(name: &str) -> io::Result<Vec<u8>> {
    let seconds = match name {
        "ready" => 0.46,
        "error" => 0.4,
        "swoosh" => 0.7,
        "impact" => 1.5,
        _ => return Err(io::ErrorKind::InvalidInput.into()),
    };
    let count = (48000. * seconds) as u32;
    let mut wav = header(count);
    let (mut seed, mut low) = (1979u32, 0f32);
    for i in 0..count {
        let t = i as f32 / 48000.;
        let x = t / seconds;
        let bell = |delay: f32, hz: f32| {
            let dt = (t - delay).max(0.);
            let a = dt * TAU * hz;
            (a.sin() + 0.13 * (2.01 * a).sin()) * (1. - (-380. * dt).exp()) * (-14. * dt).exp()
        };
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = seed as f32 / u32::MAX as f32 * 2. - 1.;
        low += (noise - low) * (0.02 + 0.28 * x);
        let y = match name {
            "ready" => 0.24 * (bell(0., 660.) + bell(0.092, 990.)),
            "error" => 0.21 * (bell(0., 440.) + bell(0.11, 330.)),
            "swoosh" => low * (PI * x).sin().powi(4),
            _ => {
                (0.68 * (TAU * (48. * t + 4. * (1. - (-25. * t).exp()))).sin() + low)
                    * (-3.6 * t).exp()
            }
        };
        let fade = (t * 300.).min(1.) * ((seconds - t) * 40.).min(1.);
        wav.extend((((y * fade).clamp(-1., 1.) * 32767.) as i16).to_le_bytes());
    }
    Ok(wav)
}
#[cfg(windows)]
pub fn play(name: &str) -> io::Result<()> {
    play_bytes(&wave(name)?)
}
#[cfg(windows)]
pub fn audition(pcm: &[u8]) -> io::Result<()> {
    let mut bytes = header((pcm.len() / 2) as u32);
    bytes.extend_from_slice(pcm);
    play_bytes(&bytes)
}
#[cfg(windows)]
fn play_bytes(bytes: &[u8]) -> io::Result<()> {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    // Play synchronously on this short-lived worker, preserving the memory buffer.
    if unsafe {
        PlaySoundW(
            bytes.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_NODEFAULT | SND_SYNC,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
#[test]
fn headers_and_lengths() {
    for effect in ["ready", "error", "swoosh", "impact"] {
        let bytes = wave(effect).unwrap();
        assert_eq!(&bytes[..4], b"RIFF");
        assert_eq!(
            u32::from_le_bytes(bytes[40..44].try_into().unwrap()) as usize + 44,
            bytes.len()
        );
    }
}

pub fn header(count: u32) -> Vec<u8> {
    pcm_header(count, 1)
}
pub fn pcm_header(count: u32, channels: u32) -> Vec<u8> {
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + count * 2).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for v in [
        16u32,
        1 + (channels << 16),
        48000,
        96000 * channels,
        0x100000 + 2 * channels,
    ] {
        wav.extend(v.to_le_bytes())
    }
    wav.extend(b"data");
    wav.extend((count * 2).to_le_bytes());
    wav
}
