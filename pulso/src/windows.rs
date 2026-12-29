//! Native endpoint capture. A silent endpoint can stop delivering packets.
//! Insert the missing interval instead of shifting subsequent speech earlier.
use std::{
    io::{self, BufWriter, Write},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint},
    System::{JobObjects::*, Threading::GetCurrentProcess},
    UI::HiDpi::*,
};

// A monitor handle identifies the primary display even if another display
// comes first in enumeration order, or is positioned left of the origin.
pub fn primary() -> io::Result<(usize, (i32, i32))> {
    unsafe {
        let handle = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if handle.is_null() || GetMonitorInfoW(handle, &mut info) == 0 {
            return Err(io::Error::last_os_error());
        }
        let rect = info.rcMonitor;
        if rect.left != 0 || rect.top != 0 || rect.right < 2 || rect.bottom < 2 {
            return Err(io::Error::other("monitor unavailable"));
        }
        Ok((handle as usize, (rect.right, rect.bottom)))
    }
}

pub fn prepare() -> io::Result<(i32, i32)> {
    // An unnamed, non-inheritable job is owned only by this worker. The last
    // handle closes even on an abnormal exit, terminating any live encoders.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if job.is_null()
            || SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of_val(&limits) as u32,
            ) == 0
            || AssignProcessToJobObject(job, GetCurrentProcess()) == 0
        {
            return Err(io::Error::last_os_error());
        }
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        primary().map(|(_, size)| size)
    }
}

pub fn capture(
    file: impl Write,
    mic: bool,
    stop: Receiver<()>,
    start: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    windows_core::init_mta()?;
    let id = std::env::var(if mic { "PULSO_INPUT" } else { "PULSO_OUTPUT" }).unwrap_or_default();
    let mut out = BufWriter::new(file);
    let mut written = 0;
    let policy = std::env::var(if mic {
        "PULSO_MIC_LOSS"
    } else {
        "PULSO_PC_LOSS"
    })
    .unwrap_or_default();
    let mut fallback = false;
    loop {
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            let device = selected(
                mic,
                if fallback && policy == "default" {
                    ""
                } else {
                    &id
                },
            )?;
            let mut client = device.get_iaudioclient()?;
            let format = WaveFormat::new(16, 16, SampleType::Int, 48000, 2, None);
            client.initialize_client(
                &format,
                Direction::Capture,
                StreamMode::PollingShared {
                    autoconvert: true,
                    buffer_duration_hns: 1_000_000,
                },
                None,
            )?;
            let stream = client.get_audiocaptureclient()?;
            let mut buffer = vec![0; client.get_buffer_size()? as usize * 4];

            let mut peak = 0u16;
            let mut reported = Instant::now();
            client.start_stream()?;
            if fallback {
                println!("RESTORED {}", if mic { "mic" } else { "pc" });
            }
            while matches!(
                stop.recv_timeout(Duration::from_millis(10)),
                Err(std::sync::mpsc::RecvTimeoutError::Timeout)
            ) {
                if reported.elapsed() >= Duration::from_millis(200) {
                    println!("LEVEL {} {}", if mic { "mic" } else { "pc" }, peak);
                    reported = Instant::now();
                    peak = 0;
                }
                while stream.get_next_packet_size()?.unwrap_or(0) > 0 {
                    let (n, info) = stream.read_from_device(&mut buffer)?;
                    if n == 0 {
                        break;
                    }
                    let end = (start.elapsed().as_secs_f64() * 48000.) as usize;
                    let gap = end.saturating_sub(written + n as usize);
                    if gap > 2400 {
                        io::copy(
                            &mut io::Read::take(io::repeat(0), (gap * 4) as u64),
                            &mut out,
                        )?;
                        written += gap;
                    }
                    let bytes = &mut buffer[..n as usize * 4];
                    if info.flags.silent {
                        bytes.fill(0)
                    }
                    peak = bytes.as_chunks::<2>().0.iter().fold(peak, |v, b| {
                        v.max(i16::from_le_bytes([b[0], b[1]]).unsigned_abs())
                    });
                    out.write_all(bytes)?;
                    written += n as usize;
                }
            }
            let _ = client.stop_stream();
            Ok(())
        })();
        match result {
            Ok(()) => break,
            Err(e) if e.is::<io::Error>() || !matches!(policy.as_str(), "default" | "retry") => {
                return Err(e);
            }
            Err(_) => {
                if !fallback {
                    println!("LOST {}", if mic { "mic" } else { "pc" });
                }
                fallback = true;
                if !matches!(
                    stop.recv_timeout(Duration::from_millis(800)),
                    Err(std::sync::mpsc::RecvTimeoutError::Timeout)
                ) {
                    break;
                }
            }
        }
    }
    if written == 0 {
        out.write_all(&[0; 4096])?
    }
    out.flush()?;
    Ok(())
}

fn direction(mic: bool) -> Direction {
    if mic {
        Direction::Capture
    } else {
        Direction::Render
    }
}
fn key(device: &wasapi::Device) -> Result<String, Box<dyn std::error::Error>> {
    use sha2::{Digest, Sha256};
    Ok(format!("{:x}", Sha256::digest(device.get_id()?.as_bytes())))
}
fn selected(mic: bool, id: &str) -> Result<wasapi::Device, Box<dyn std::error::Error>> {
    let list = DeviceEnumerator::new()?;
    if id.is_empty() {
        return Ok(list.get_default_device(direction(mic))?);
    }
    let all = list.get_device_collection(direction(mic))?;
    for i in 0..all.get_nbr_devices()? {
        let d = all.get_device_at_index(i)?;
        if key(&d)? == id {
            return Ok(d);
        }
    }
    Err("endpoint unavailable".into())
}
pub fn list() -> Result<(), Box<dyn std::error::Error>> {
    windows_core::init_mta()?;
    let enumerator = DeviceEnumerator::new()?;
    for mic in [false, true] {
        let all = enumerator.get_device_collection(direction(mic))?;
        for i in 0..all.get_nbr_devices()? {
            let d = all.get_device_at_index(i)?;
            let name = d.get_friendlyname()?.replace(char::is_control, " ");
            println!("{}\t{}\t{}", if mic { "mic" } else { "pc" }, key(&d)?, name);
        }
    }
    Ok(())
}
fn play(samples: &[i16]) -> io::Result<()> {
    use windows_sys::Win32::Media::Audio::{PlaySoundW, SND_MEMORY, SND_NODEFAULT, SND_SYNC};
    let size = (samples.len() * 2) as u32;
    let mut wav = b"RIFF".to_vec();
    wav.extend((36 + size).to_le_bytes());
    wav.extend(b"WAVEfmt ");
    for v in [16u32, 0x20001, 48000, 192000, 0x100004] {
        wav.extend(v.to_le_bytes())
    }
    wav.extend(b"data");
    wav.extend(size.to_le_bytes());
    for sample in samples {
        wav.extend(sample.to_le_bytes())
    }
    // Synchronous playback keeps the buffer alive until Windows has finished.
    if unsafe {
        PlaySoundW(
            wav.as_ptr().cast(),
            std::ptr::null_mut(),
            SND_MEMORY | SND_NODEFAULT | SND_SYNC,
        )
    } == 0
    {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}
pub fn test(mix: bool, listen: bool) -> io::Result<()> {
    let start = Instant::now();
    let mut all = Vec::new();
    for mic in [false, true].into_iter().take(if mix { 2 } else { 1 }) {
        let (tx, rx) = std::sync::mpsc::channel();
        let worker = std::thread::spawn(move || {
            let mut data = Vec::new();
            capture(&mut data, mic, rx, start).ok().map(|_| data)
        });
        all.push((tx, worker))
    }
    std::thread::sleep(Duration::from_secs(4));
    for (tx, _) in &all {
        let _ = tx.send(());
    }
    let n = all.len() as i32;
    let mut samples = vec![0i16; 48000 * 2 * 4];
    for (_, worker) in all {
        let data = worker.join().ok().flatten().ok_or_else(super::error)?;
        for (to, pair) in samples.iter_mut().zip(data.as_chunks::<2>().0.iter()) {
            *to += (i16::from_le_bytes([pair[0], pair[1]]) as i32 / n) as i16
        }
    }
    if listen {
        play(&samples)?
    }
    Ok(())
}
