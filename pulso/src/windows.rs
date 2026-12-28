//! Native endpoint capture. A silent endpoint can stop delivering packets.
//! Insert the missing interval instead of shifting subsequent speech earlier.
use std::{
    fs::File,
    io::{self, BufWriter, Write},
    sync::mpsc::Receiver,
    time::{Duration, Instant},
};
use wasapi::{DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
use windows_sys::Win32::{
    System::{JobObjects::*, Threading::GetCurrentProcess},
    UI::{HiDpi::*, WindowsAndMessaging::*},
};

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
        let size = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        if size.0 <= 0 || size.1 <= 0 {
            return Err(io::Error::other("monitor unavailable"));
        }
        Ok(size)
    }
}

pub fn capture(
    file: File,
    mic: bool,
    stop: Receiver<()>,
    start: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    windows_core::init_mta()?;
    let device = DeviceEnumerator::new()?.get_default_device(if mic {
        Direction::Capture
    } else {
        Direction::Render
    })?;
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
    let mut out = BufWriter::new(file);
    let mut written = 0;
    client.start_stream()?;
    while matches!(
        stop.recv_timeout(Duration::from_millis(10)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout)
    ) {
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
            out.write_all(bytes)?;
            written += n as usize;
        }
    }
    client.stop_stream()?;
    if written == 0 {
        out.write_all(&[0; 4096])?
    }
    out.flush()?;
    Ok(())
}
