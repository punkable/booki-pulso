//! Windows AFX, one mono stream. No SDK buffers leave the worker.
use super::*;
use booki_pulse::denoise;
use wasapi::{DeviceEnumerator, Direction};
type Run = unsafe extern "C" fn(Handle, *const *const f32, *mut *mut f32, u32, u32) -> i32;
pub(super) struct Voice {
    handle: Handle,
    run: Run,
    destroy: unsafe extern "C" fn(Handle) -> i32,
    pub(super) size: usize,
    _dll: Dll,
}
impl Drop for Voice {
    fn drop(&mut self) {
        unsafe {
            (self.destroy)(self.handle);
        }
    }
}
impl Voice {
    pub(super) fn new(dir: &Path) -> Result<Self> {
        let dll = Dll::load(&dir.join("NVAudioEffects.dll"))?;
        let path = model(&dir.join("models/denoiser_48k.trtpkg"))?;
        // NVIDIA AFX Windows API. AFX owns the handle and writes one block
        // into the buffer whose shape we verify immediately after loading.
        unsafe {
            let create: unsafe extern "C" fn(Key, *mut Handle) -> i32 =
                dll.symbol(c"NvAFX_CreateEffect")?;
            let set: unsafe extern "C" fn(Handle, Key, Key) -> i32 =
                dll.symbol(c"NvAFX_SetString")?;
            let value: unsafe extern "C" fn(Handle, Key, u32) -> i32 =
                dll.symbol(c"NvAFX_SetU32")?;
            let load: unsafe extern "C" fn(Handle) -> i32 = dll.symbol(c"NvAFX_Load")?;
            let read: unsafe extern "C" fn(Handle, Key, *mut u32) -> i32 =
                dll.symbol(c"NvAFX_GetU32")?;
            let strength: unsafe extern "C" fn(Handle, Key, f32) -> i32 =
                dll.symbol(c"NvAFX_SetFloat")?;
            let run = dll.symbol(c"NvAFX_Run")?;
            let destroy = dll.symbol(c"NvAFX_DestroyEffect")?;
            let mut handle = null_mut();
            ok(create(c"denoiser".as_ptr(), &mut handle))?;
            if handle.is_null() {
                return Err(Issue::Model);
            }
            let mut effect = Self {
                handle,
                run,
                destroy,
                size: 0,
                _dll: dll,
            };
            ok(set(handle, c"model_path".as_ptr(), path.as_ptr()))?;
            ok(value(handle, c"use_default_gpu".as_ptr(), 1))?;
            ok(value(handle, c"input_sample_rate".as_ptr(), 48000))?;
            let ratio = booki_pulse::inputs::intensity(
                &std::env::var("BOOKI_PULSE_DENOISE").unwrap_or_default(),
            )
            .ok_or(Issue::Usage)?;
            ok(strength(handle, c"intensity_ratio".as_ptr(), ratio))?;
            ok(load(handle))?;
            let get = |name: &CStr| -> Result<u32> {
                let mut n = 0;
                ok(read(handle, name.as_ptr(), &mut n))?;
                Ok(n)
            };
            let samples = get(c"num_input_samples_per_frame")?;
            if !matches!(samples, 480 | 960)
                || get(c"num_output_samples_per_frame")? != samples
                || get(c"num_input_channels")? != 1
                || get(c"num_output_channels")? != 1
                || get(c"input_sample_rate")? != 48000
                || get(c"output_sample_rate")? != 48000
            {
                return Err(Issue::Format);
            }
            effect.size = samples as usize;
            Ok(effect)
        }
    }
    pub(super) fn run_block(&mut self, input: &[f32], out: &mut [f32]) -> Result<()> {
        if input.len() != self.size || out.len() != self.size {
            return Err(Issue::Format);
        }
        let source = input.as_ptr();
        let mut target = out.as_mut_ptr();
        ok(unsafe { (self.run)(self.handle, &source, &mut target, self.size as u32, 1) })
    }
}
pub(super) fn test(dir: &Path) -> Result<()> {
    let mut voice = Voice::new(dir)?;
    let mut input = vec![0f32; voice.size];
    let mut output = vec![0f32; voice.size];
    usage("LOADED");
    for i in 0..100 {
        input.fill(0.);
        if i % 10 == 0 {
            input[10] = 0.05;
        }
        denoise(&input, &mut output, |src, dst| voice.run_block(src, dst))?;
    }
    usage("ACTIVE");
    Ok(())
}

/// The check only enumerates endpoints. Never open or record a microphone.
pub(super) fn endpoints() -> Result<(bool, bool, bool)> {
    windows_core::init_mta().map_err(|_| Issue::Device)?;
    let devices = DeviceEnumerator::new().map_err(|_| Issue::Device)?;
    let mic = devices.get_default_device(Direction::Capture).is_ok();
    let inputs = devices
        .get_device_collection(Direction::Capture)
        .map_err(|_| Issue::Device)?;
    let broadcast = (0..inputs.get_nbr_devices().map_err(|_| Issue::Device)?).any(|i| {
        inputs
            .get_device_at_index(i)
            .is_ok_and(|d| is_broadcast(&d))
    });
    let outputs = devices
        .get_device_collection(Direction::Render)
        .map_err(|_| Issue::Device)?;
    let cable = (0..outputs.get_nbr_devices().map_err(|_| Issue::Device)?).any(|i| {
        outputs
            .get_device_at_index(i)
            .is_ok_and(|d| cable_input(&d))
    });
    Ok((mic, broadcast, cable))
}
fn is_broadcast(d: &wasapi::Device) -> bool {
    [d.get_interface_friendlyname(), d.get_friendlyname()]
        .into_iter()
        .flatten()
        .any(|s| s.to_ascii_lowercase().contains("nvidia broadcast"))
}
fn cable_input(d: &wasapi::Device) -> bool {
    super::inventory::pin(d, true) == Some(booki_pulse::cable::Pin::Send)
}

#[cfg(feature = "vb-cable")]
impl From<wasapi::WasapiError> for AudioFailure {
    fn from(_: wasapi::WasapiError) -> Self {
        Self(Issue::Device)
    }
}
#[cfg(feature = "vb-cable")]
struct AudioFailure(Issue);
#[cfg(feature = "vb-cable")]
impl From<Issue> for AudioFailure {
    fn from(e: Issue) -> Self {
        Self(e)
    }
}

#[cfg(feature = "vb-cable")]
pub(super) fn live(dir: &Path, dock: bool) -> Result<()> {
    windows_core::init_mta().map_err(|_| Issue::Device)?;
    route(dir, dock).map_err(|e| e.0)
}

#[cfg(feature = "vb-cable")]
fn route(dir: &Path, dock: bool) -> std::result::Result<(), AudioFailure> {
    use std::{io, sync::mpsc, thread};
    use wasapi::{SampleType, StreamMode, WaveFormat};
    let devices = DeviceEnumerator::new()?;
    if super::inventory::read(&devices)?.route() != booki_pulse::cable::Route::Ready {
        return Err(Issue::Device.into());
    }
    let mic = super::input::selected(&devices)?;
    let outputs = devices.get_device_collection(Direction::Render)?;
    let mut destination = None;
    for i in 0..outputs.get_nbr_devices()? {
        let d = outputs.get_device_at_index(i)?;
        if cable_input(&d) {
            if destination.is_some() {
                return Err(Issue::Device.into());
            }
            destination = Some(d);
        }
    }
    let cable = destination.ok_or(Issue::Device)?;
    if dock {
        use std::io::Read;
        let mut consent = [0u8; 8];
        io::stdin()
            .read_exact(&mut consent)
            .map_err(|_| Issue::Usage)?;
        if &consent != b"START 1\n" {
            return Err(Issue::Usage.into());
        }
    } else {
        // Display the selected input only to the attached local console.
        let label: String = mic
            .get_friendlyname()?
            .chars()
            .filter(|c| !c.is_control())
            .take(90)
            .collect();
        println!("Pulse · Entrada: {label} → NVIDIA → CABLE Input");
        println!(
            "Las aplicaciones que escuchen CABLE Output recibirán tu voz. No se guarda audio."
        );
        println!("Para activar escribe PULSE y pulsa Intro. Para cancelar pulsa solo Intro.");
        let mut line = String::new();
        io::stdin().read_line(&mut line).map_err(|_| Issue::Usage)?;
        if line.trim() != "PULSE" {
            return Ok(());
        }
    }
    let mut voice = Voice::new(dir)?;
    let mut blocks = booki_pulse::Blocks::new(voice.size)?;
    if super::inventory::read(&devices)?.route() != booki_pulse::cable::Route::Ready {
        return Err(Issue::Device.into());
    }
    let mut capture = mic.get_iaudioclient()?;
    let mut render = cable.get_iaudioclient()?;
    let mono = WaveFormat::new(32, 32, SampleType::Float, 48000, 1, None);
    let stereo = WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None);
    capture.initialize_client(
        &mono,
        Direction::Capture,
        StreamMode::EventsShared {
            autoconvert: true,
            buffer_duration_hns: 400_000,
        },
        None,
    )?;
    let event = capture.set_get_eventhandle()?;
    render.initialize_client(
        &stereo,
        Direction::Render,
        StreamMode::PollingShared {
            autoconvert: true,
            buffer_duration_hns: 400_000,
        },
        None,
    )?;
    let source = capture.get_audiocaptureclient()?;
    let sink = render.get_audiorenderclient()?;
    let frames = capture.get_buffer_size()? as usize;
    if !(1..=48000).contains(&frames) || (render.get_buffer_size()? as usize) < voice.size {
        return Err(Issue::Format.into());
    }
    let mut packet = vec![0u8; frames * 4];
    let mut stereo_packet = vec![0u8; voice.size * 8];
    let (stop, signal) = mpsc::channel();
    let _reader = thread::spawn(move || {
        let _ = io::stdin().read_line(&mut String::new());
        let _ = stop.send(());
    });
    if !dock {
        println!("Micrófono en directo · Intro para detener");
        usage("LOADED");
    }
    if !matches!(signal.try_recv(), Err(mpsc::TryRecvError::Empty)) {
        return Ok(());
    }
    render.start_stream()?;
    capture.start_stream()?;
    if dock {
        use std::io::Write;
        let mut pipe = io::stdout().lock();
        pipe.write_all(b"ACTIVE\n")
            .and_then(|_| pipe.flush())
            .map_err(|_| Issue::Device)?;
    }
    let mut first = true;
    let running = || matches!(signal.try_recv(), Err(mpsc::TryRecvError::Empty));
    let result = (|| -> std::result::Result<(), AudioFailure> {
        while running() {
            event.wait_for_event(1000)?;
            while running() && source.get_next_packet_size()?.unwrap_or_default() > 0 {
                let (count, info) = source.read_from_device(&mut packet)?;
                if count == 0 {
                    break;
                }
                if !first && info.flags.data_discontinuity {
                    return Err(Issue::Device.into());
                }
                first = false;
                blocks.feed(
                    &packet[..count as usize * 4],
                    |src, dst| voice.run_block(src, dst),
                    |processed| {
                        // No queue growth on clock drift. Drop a late block instead of
                        // replaying stale voice, and never route to default speakers.
                        if render
                            .get_available_space_in_frames()
                            .map_err(|_| Issue::Device)?
                            < processed.len() as u32
                        {
                            return Ok(());
                        }
                        for (value, pair) in processed
                            .iter()
                            .zip(stereo_packet.as_chunks_mut::<8>().0.iter_mut())
                        {
                            let bytes = value.to_le_bytes();
                            pair[..4].copy_from_slice(&bytes);
                            pair[4..].copy_from_slice(&bytes);
                        }
                        sink.write_to_device(&stereo_packet, None)
                            .map_err(|_| Issue::Device)
                    },
                )?;
            }
        }
        Ok(())
    })();
    let _ = capture.stop_stream();
    let _ = render.stop_stream();
    if !dock {
        usage("STOPPED");
    }
    result
}
