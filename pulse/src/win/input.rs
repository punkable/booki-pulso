use super::*;
use booki_pulse::inputs;
#[cfg(feature = "vb-cable")]
use booki_pulse::inputs::Input;
use sha2::{Digest, Sha256};
use wasapi::{Device, DeviceEnumerator, Direction, Role};
pub(super) fn key(d: &Device) -> Result<String> {
    let id = d.get_id().map_err(|_| Issue::Device)?;
    Ok(format!("{:x}", Sha256::digest(id.as_bytes())))
}
pub(super) fn eligible(d: &Device) -> bool {
    let Ok(a) = d.get_interface_friendlyname() else {
        return false;
    };
    let Ok(n) = d.get_friendlyname() else {
        return false;
    };
    let names = format!("{a} {n}").to_ascii_lowercase();
    ![
        "vb-audio",
        "nvidia broadcast",
        "voicemeeter",
        "cable output",
    ]
    .iter()
    .any(|bad| names.contains(bad))
}
pub(super) fn all(devices: &DeviceEnumerator) -> Result<Vec<Device>> {
    let set = devices
        .get_device_collection(Direction::Capture)
        .map_err(|_| Issue::Device)?;
    let mut inputs = Vec::new();
    for i in 0..set.get_nbr_devices().map_err(|_| Issue::Device)?.min(128) {
        if let Ok(device) = set.get_device_at_index(i)
            && eligible(&device)
        {
            inputs.push(device);
        }
    }
    Ok(inputs)
}
#[cfg(feature = "vb-cable")]
pub(super) fn selected(devices: &DeviceEnumerator) -> Result<Device> {
    let value = match std::env::var("BOOKI_PULSE_INPUT") {
        Ok(v) => v,
        Err(std::env::VarError::NotPresent) => String::new(),
        _ => return Err(Issue::Usage),
    };
    let mic = match inputs::selection(&value).ok_or(Issue::Usage)? {
        Input::Console => devices
            .get_default_device(Direction::Capture)
            .map_err(|_| Issue::Device)?,
        Input::Communications => devices
            .get_default_device_for_role(Direction::Capture, Role::Communications)
            .map_err(|_| Issue::Device)?,
        Input::Fixed(id) => all(devices)?
            .into_iter()
            .find(|d| key(d).as_deref() == Ok(id))
            .ok_or(Issue::Device)?,
    };
    if !eligible(&mic) {
        return Err(Issue::Device);
    }
    Ok(mic)
}
pub fn list() -> Result<()> {
    windows_core::init_mta().map_err(|_| Issue::Device)?;
    let devices = DeviceEnumerator::new().map_err(|_| Issue::Device)?;
    let default = |role| {
        devices
            .get_default_device_for_role(Direction::Capture, role)
            .ok()
            .and_then(|d| key(&d).ok())
    };
    let console = default(Role::Console);
    let comm = default(Role::Communications);
    for d in all(&devices)? {
        let Ok(id) = key(&d) else { continue };
        let Ok(name) = d.get_friendlyname() else {
            continue;
        };
        let name = inputs::label(&name);
        if name.is_empty() {
            continue;
        }
        let flags =
            u8::from(console.as_ref() == Some(&id)) + 2 * u8::from(comm.as_ref() == Some(&id));
        println!("{flags}\t{id}\t{name}");
    }
    Ok(())
}

// The test opens only the selected source. Keep a single bounded packet in RAM.
// No loopback, playback, audio file, model download or automatic fallback.
#[cfg(feature = "vb-cable")]
pub fn meter() -> Result<()> {
    use std::time::{Duration, Instant};
    use wasapi::{SampleType, StreamMode, WaveFormat};
    windows_core::init_mta().map_err(|_| Issue::Device)?;
    let map = |_| Issue::Device;
    let devices = DeviceEnumerator::new().map_err(map)?;
    let mic = selected(&devices)?;
    let mut client = mic.get_iaudioclient().map_err(map)?;
    client
        .initialize_client(
            &WaveFormat::new(32, 32, SampleType::Float, 48000, 1, None),
            Direction::Capture,
            StreamMode::EventsShared {
                autoconvert: true,
                buffer_duration_hns: 400_000,
            },
            None,
        )
        .map_err(map)?;
    let event = client.set_get_eventhandle().map_err(map)?;
    let source = client.get_audiocaptureclient().map_err(map)?;
    let size = client.get_buffer_size().map_err(map)? as usize;
    if !(1..=48000).contains(&size) {
        return Err(Issue::Format);
    }
    let mut packet = vec![0; size * 4];
    let mut peak = 0f32;
    let mut seen = false;
    client.start_stream().map_err(map)?;
    let deadline = Instant::now() + Duration::from_secs(3);
    while Instant::now() < deadline {
        event.wait_for_event(500).map_err(map)?;
        while Instant::now() < deadline
            && source.get_next_packet_size().map_err(map)?.unwrap_or(0) > 0
        {
            let (count, _) = source.read_from_device(&mut packet).map_err(map)?;
            if count == 0 {
                break;
            }
            seen = true;
            for &sample in packet[..count as usize * 4].as_chunks::<4>().0 {
                let s = f32::from_le_bytes(sample);
                if s.is_finite() {
                    peak = peak.max(s.abs());
                }
            }
        }
    }
    client.stop_stream().map_err(map)?;
    if !seen {
        return Err(Issue::Device);
    }
    println!("PEAK {}", (peak.min(1.) * 32768.).round() as u32);
    Ok(())
}

#[cfg(feature = "live")]
pub(super) fn devices(direction: Direction) -> Result<Vec<(String, String)>> {
    let devices = DeviceEnumerator::new().map_err(|_| Issue::Device)?;
    let set = devices
        .get_device_collection(direction)
        .map_err(|_| Issue::Device)?;
    let mut found = Vec::new();
    for i in 0..set.get_nbr_devices().map_err(|_| Issue::Device)?.min(128) {
        if let Ok(device) = set.get_device_at_index(i)
            && eligible(&device)
            && let (Ok(id), Ok(name)) = (key(&device), device.get_friendlyname())
        {
            found.push((inputs::label(&name), id));
        }
    }
    Ok(found)
}
