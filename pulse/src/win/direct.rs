//! One microphone session, one explicitly selected sink. No files or loopback.
use super::{Effect, Issue, Result, audio, input, inventory, restrict, root};
use booki_pulse::{
    Blocks,
    cable::{Pin, Route},
    voice::{Filter, HOP},
};
use wasapi::{Device, DeviceEnumerator, Direction, SampleType, StreamMode, WaveFormat};
pub enum Sink {
    Meters,
    Listen(String),
    Cable,
}
pub struct Options {
    pub mic: String,
    pub profile: &'static str,
    pub sink: Sink,
}
enum Engine {
    Nvidia(audio::Voice),
    Local(Filter),
}
impl Engine {
    fn new(profile: &str) -> Result<(Self, usize)> {
        if profile == "nvidia" {
            let dir = root(Effect::Mic)?;
            restrict(&dir)?;
            let voice = audio::Voice::new(&dir)?;
            let size = voice.size;
            Ok((Self::Nvidia(voice), size))
        } else {
            Ok((Self::Local(Filter::new(profile)?), HOP))
        }
    }
    fn process(&mut self, src: &[f32], dst: &mut [f32]) -> Result<()> {
        match self {
            Self::Local(f) => f.process(src, dst),
            Self::Nvidia(v) => v.run_block(src, dst),
        }
    }
}
fn output(devices: &DeviceEnumerator, sink: &Sink) -> Result<Option<Device>> {
    if matches!(sink, Sink::Meters) {
        return Ok(None);
    }
    if matches!(sink, Sink::Cable) && inventory::read(devices)?.route() != Route::Ready {
        return Err(Issue::Device);
    }
    let set = devices
        .get_device_collection(Direction::Render)
        .map_err(|_| Issue::Device)?;
    let mut chosen = None;
    for i in 0..set.get_nbr_devices().map_err(|_| Issue::Device)? {
        let d = set.get_device_at_index(i).map_err(|_| Issue::Device)?;
        let matched = match sink {
            Sink::Cable => inventory::pin(&d, true) == Some(Pin::Send),
            Sink::Listen(id) => input::eligible(&d) && input::key(&d)? == *id,
            Sink::Meters => false,
        };
        if matched && chosen.replace(d).is_some() {
            return Err(Issue::Device);
        }
    }
    chosen.map(Some).ok_or(Issue::Device)
}
pub fn run(
    opts: Options,
    running: impl Fn() -> bool,
    mut meter: impl FnMut(f32, f32),
    ready: impl FnOnce() -> Result<()>,
) -> Result<()> {
    let _apt = super::camera::Apartment::enter()?;
    let map = |_| Issue::Device;
    let devices = DeviceEnumerator::new().map_err(map)?;
    let mic = input::all(&devices)?
        .into_iter()
        .find(|d| input::key(d).as_ref() == Ok(&opts.mic))
        .ok_or(Issue::Device)?;
    let (mut engine, size) = Engine::new(opts.profile)?;
    if !running() {
        return Ok(());
    }
    let mut blocks = Blocks::new(size)?;
    let mut capture = mic.get_iaudioclient().map_err(map)?;
    capture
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
    let event = capture.set_get_eventhandle().map_err(map)?;
    let source = capture.get_audiocaptureclient().map_err(map)?;
    let frames = capture.get_buffer_size().map_err(map)? as usize;
    if !(1..=48000).contains(&frames) {
        return Err(Issue::Format);
    }
    let mut packet = vec![0; frames * 4];
    let mut stereo = vec![0; size * 8];
    let output = if let Some(device) = output(&devices, &opts.sink)? {
        let mut render = device.get_iaudioclient().map_err(map)?;
        render
            .initialize_client(
                &WaveFormat::new(32, 32, SampleType::Float, 48000, 2, None),
                Direction::Render,
                StreamMode::PollingShared {
                    autoconvert: true,
                    buffer_duration_hns: 400_000,
                },
                None,
            )
            .map_err(map)?;
        if (render.get_buffer_size().map_err(map)? as usize) < size {
            return Err(Issue::Format);
        }
        let sink = render.get_audiorenderclient().map_err(map)?;
        render.start_stream().map_err(map)?;
        Some((render, sink))
    } else {
        None
    };
    if !running() {
        return Ok(());
    }
    capture.start_stream().map_err(map)?;
    let peak = |v: &[f32]| v.iter().map(|s| s.abs()).fold(0., f32::max);
    let result = (|| {
        ready()?;
        let mut lost = 0;
        let priming = match &engine {
            Engine::Local(model) => model.priming_blocks(),
            Engine::Nvidia(_) => 1,
        };
        let mut warm = priming;
        while running() {
            event.wait_for_event(1000).map_err(map)?;
            while running() && source.get_next_packet_size().map_err(map)?.unwrap_or(0) > 0 {
                let (count, info) = source.read_from_device(&mut packet).map_err(map)?;
                if count == 0 {
                    break;
                }
                let data = packet.get_mut(..count as usize * 4).ok_or(Issue::Format)?;
                if info.flags.silent {
                    data.fill(0);
                }
                // Discard stale state on a discontinuity instead of inserting old samples.
                if info.flags.data_discontinuity {
                    blocks.discard();
                    warm = priming;
                }
                blocks.feed(
                    data,
                    |src, dst| {
                        engine.process(src, dst)?;
                        if warm != 0 {
                            dst.fill(0.);
                            warm -= 1;
                        }
                        meter(peak(src), peak(dst));
                        Ok(())
                    },
                    |processed| {
                        let Some((render, sink)) = &output else {
                            return Ok(());
                        };
                        if !running() {
                            return Ok(());
                        }
                        if render.get_available_space_in_frames().map_err(map)?
                            < processed.len() as u32
                        {
                            lost += 1;
                            return if lost > 10 {
                                Err(Issue::Device)
                            } else {
                                Ok(())
                            };
                        }
                        lost = 0;
                        let gain = if matches!(opts.sink, Sink::Listen(_)) {
                            0.35
                        } else {
                            1.
                        };
                        for (pair, v) in stereo.as_chunks_mut::<8>().0.iter_mut().zip(processed) {
                            let b = (v * gain).to_le_bytes();
                            pair[..4].copy_from_slice(&b);
                            pair[4..].copy_from_slice(&b);
                        }
                        sink.write_to_device(&stereo, None).map_err(map)
                    },
                )?;
            }
        }
        Ok(())
    })();
    let _ = capture.stop_stream();
    if let Some((render, _)) = output {
        let _ = render.stop_stream();
    }
    result
}

pub fn dock() -> Result<()> {
    use std::io::{self, IsTerminal, Read, Write};
    use std::sync::mpsc;
    if io::stdin().is_terminal() || io::stdout().is_terminal() {
        return Err(Issue::Usage);
    }
    let mut consent = [0; 8];
    io::stdin()
        .read_exact(&mut consent)
        .map_err(|_| Issue::Usage)?;
    if &consent != b"START 1\n" {
        return Err(Issue::Usage);
    }
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = io::stdin().read(&mut [0]);
        let _ = tx.send(());
    });
    let mic = std::env::var("BOOKI_PULSE_INPUT").map_err(|_| Issue::Usage)?;
    let profile = profile()?;
    run(
        Options {
            mic,
            profile,
            sink: Sink::Cable,
        },
        || matches!(rx.try_recv(), Err(mpsc::TryRecvError::Empty)),
        |_, _| {},
        || {
            let mut out = io::stdout().lock();
            out.write_all(b"ACTIVE\n")
                .and_then(|_| out.flush())
                .map_err(|_| Issue::Device)
        },
    )
}
pub fn profile() -> Result<&'static str> {
    match std::env::var("BOOKI_PULSE_DENOISE").as_deref() {
        Ok("light") | Err(std::env::VarError::NotPresent) => Ok("light"),
        Ok("balanced" | "") => Ok(if cfg!(feature = "quality") {
            "balanced"
        } else {
            "light"
        }),
        Ok("strong") => Ok(if cfg!(feature = "quality") {
            "strong"
        } else {
            "light"
        }),
        _ => Err(Issue::Usage),
    }
}
