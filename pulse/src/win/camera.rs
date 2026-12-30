use super::{Issue, Result, models};
use booki_pulse::portrait::Pipeline;
use image::RgbImage;
use std::{
    thread,
    time::{Duration, Instant},
};
use windows::{
    AI::MachineLearning::*,
    Devices::Enumeration::{DeviceClass, DeviceInformation},
    Media::{
        Capture::{Frames::*, *},
        MediaProperties::MediaEncodingSubtypes,
    },
    Storage::Streams::*,
    Win32::{Foundation::LUID, Graphics::Dxgi::*, System::WinRT::*},
    core::{HSTRING, Interface, Result as Win, h},
};
pub struct Apartment;
impl Apartment {
    pub fn enter() -> Result<Self> {
        unsafe { RoInitialize(RO_INIT_MULTITHREADED) }.map_err(|_| Issue::Device)?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { RoUninitialize() }
    }
}
pub fn cameras() -> Win<Vec<(String, String)>> {
    let set = DeviceInformation::FindAllAsyncDeviceClass(DeviceClass::VideoCapture)?.join()?;
    let mut list = Vec::new();
    for i in 0..set.Size()?.min(64) {
        let info = set.GetAt(i)?;
        let name = booki_pulse::inputs::label(&info.Name()?.to_string());
        if !name.is_empty()
            && !name.to_ascii_lowercase().starts_with("pulse")
            && !name.eq_ignore_ascii_case("OBS Virtual Camera")
            && !name.to_ascii_lowercase().contains("nvidia broadcast")
        {
            list.push((name, info.Id()?.to_string()));
        }
    }
    Ok(list)
}
fn hardware(device: &LearningModelDevice) -> Win<bool> {
    let id = device.AdapterId()?;
    unsafe {
        let factory: IDXGIFactory4 = CreateDXGIFactory1()?;
        let adapter: IDXGIAdapter1 = factory.EnumAdapterByLuid(LUID {
            HighPart: id.HighPart,
            LowPart: id.LowPart,
        })?;
        Ok(adapter.GetDesc1()?.Flags & DXGI_ADAPTER_FLAG_SOFTWARE.0 as u32 == 0)
    }
}

struct Session {
    session: LearningModelSession,
    binding: LearningModelBinding,
    planar: bool,
    gpu: bool,
}
impl Session {
    fn new(bytes: &[u8], planar: bool, gpu: bool) -> Win<Self> {
        let stream = InMemoryRandomAccessStream::new()?;
        let writer = DataWriter::CreateDataWriter(&stream)?;
        writer.WriteBytes(bytes)?;
        if writer.StoreAsync()?.join()? as usize != bytes.len() {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80004005u32 as i32,
            )));
        }
        writer.DetachStream()?;
        stream.Seek(0)?;
        let reference = RandomAccessStreamReference::CreateFromStream(&stream)?;
        let model = LearningModel::LoadFromStream(&reference)?;
        let device = LearningModelDevice::Create(if gpu {
            LearningModelDeviceKind::DirectXHighPerformance
        } else {
            LearningModelDeviceKind::Cpu
        })?;
        if gpu && !hardware(&device)? {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80004005u32 as i32,
            )));
        }
        let session = if planar {
            let opts = LearningModelSessionOptions::new()?;
            opts.OverrideNamedDimension(h!("height"), 256)?;
            opts.OverrideNamedDimension(h!("width"), 256)?;
            opts.SetBatchSizeOverride(1)?;
            LearningModelSession::CreateFromModelOnDeviceWithSessionOptions(&model, &device, &opts)?
        } else {
            LearningModelSession::CreateFromModelOnDevice(&model, &device)?
        };
        let binding = LearningModelBinding::CreateFromSession(&session)?;
        Ok(Self {
            session,
            binding,
            planar,
            gpu,
        })
    }
    fn eval(&self, input: &[f32], mask: &mut [f32]) -> Win<()> {
        let (shape, key, value) = if self.planar {
            ([1, 3, 256, 256], h!("input"), h!("output"))
        } else {
            ([1, 256, 256, 3], h!("input_1:0"), h!("activation_10"))
        };
        let tensor = TensorFloat::CreateFromShapeArrayAndDataArray(&shape, input)?;
        self.binding.Bind(key, &tensor)?;
        let result = self.session.Evaluate(&self.binding, &HSTRING::new())?;
        let output = result.Outputs()?.Lookup(value)?.cast::<TensorFloat>()?;
        let values = output.GetAsVectorView()?;
        if values.Size()? as usize != mask.len() || values.GetMany(0, mask)? as usize != mask.len()
        {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(
                0x80004005u32 as i32,
            )));
        }
        Ok(())
    }
}

pub struct Engine {
    session: Session,
    bytes: Vec<u8>,
    pipeline: Pipeline,
}
impl Engine {
    pub fn new(data: models::Loaded, planar: bool, gpu: bool, size: (u32, u32)) -> Result<Self> {
        let models::Loaded { bytes, cached } = data;
        let session = Session::new(&bytes, planar, gpu)
            .or_else(|err| {
                if gpu {
                    Session::new(&bytes, planar, false)
                } else {
                    Err(err)
                }
            })
            .map_err(|_| Issue::Model)?;
        Ok(Self {
            bytes: if session.gpu && !cached {
                bytes
            } else {
                Vec::new()
            },
            session,
            pipeline: Pipeline::new(size)?,
        })
    }
    pub fn apply(&mut self, frame: &RgbImage, blur: Option<u8>) -> Result<(&RgbImage, bool)> {
        let session = &mut self.session;
        let bytes = &self.bytes;
        let output = self
            .pipeline
            .process(frame, blur, session.planar, &mut |input, mask| {
                if session.eval(input, mask).is_err() {
                    if !session.gpu {
                        return Err(Issue::Processing);
                    }
                    // Never download with the camera open. Verify the on-disk model
                    // again on GPU failure. Keep RAM weights only without a cache.
                    let restored;
                    let weights = if bytes.is_empty() {
                        let model = if session.planar {
                            models::MODNET
                        } else {
                            models::SELFIE
                        };
                        restored = model.cached().ok_or(Issue::Model)?;
                        &restored
                    } else {
                        bytes
                    };
                    *session =
                        Session::new(weights, session.planar, false).map_err(|_| Issue::Model)?;
                    mask.fill(f32::NAN);
                    session.eval(input, mask).map_err(|_| Issue::Processing)?;
                }
                Ok(())
            })?;
        if !session.gpu && !self.bytes.is_empty() {
            self.bytes = Vec::new();
        }
        Ok((output, session.gpu))
    }
}
// Release exclusive control even when no format works, before a shared retry.
struct Capture(MediaCapture);
impl Drop for Capture {
    fn drop(&mut self) {
        let _ = self.0.Close();
    }
}
struct Reader {
    frames: MediaFrameReader,
    token: i64,
    arrivals: std::sync::mpsc::Receiver<()>,
    nominal: u32,
    _capture: Capture,
}
impl Drop for Reader {
    fn drop(&mut self) {
        let _ = self.frames.RemoveFrameArrived(self.token);
        if let Ok(stop) = self.frames.StopAsync() {
            let _ = stop.join();
        }
        let _ = self.frames.Close();
    }
}
impl Reader {
    fn open(id: &str, fast: bool) -> Win<Self> {
        // Exclusive control is requested only for an explicit 60 fps selection.
        // If the camera is busy or unsupported, reopen the same device shared.
        if fast && let Ok(reader) = Self::start(id, true) {
            return Ok(reader);
        }
        Self::start(id, false)
    }
    fn start(id: &str, fast: bool) -> Win<Self> {
        let settings = MediaCaptureInitializationSettings::new()?;
        settings.SetStreamingCaptureMode(StreamingCaptureMode::Video)?;
        settings.SetMemoryPreference(MediaCaptureMemoryPreference::Cpu)?;
        settings.SetVideoDeviceId(&HSTRING::from(id))?;
        settings.SetSharingMode(if fast {
            MediaCaptureSharingMode::ExclusiveControl
        } else {
            MediaCaptureSharingMode::SharedReadOnly
        })?;
        let lease = Capture(MediaCapture::new()?);
        let capture = &lease.0;
        capture.InitializeWithSettingsAsync(&settings)?.join()?;
        for entry in capture.FrameSources()? {
            let source = entry.Value()?;
            if source.Info()?.SourceKind()? != MediaFrameSourceKind::Color {
                continue;
            }
            if fast {
                let mut candidates = Vec::new();
                for mode in source.SupportedFormats()? {
                    let (Ok(v), Ok(r)) = (mode.VideoFormat(), mode.FrameRate()) else {
                        continue;
                    };
                    if let Some(rank) = booki_pulse::motion::fast_format(
                        v.Width()?,
                        v.Height()?,
                        r.Numerator()?,
                        r.Denominator()?,
                    ) {
                        candidates.push((rank, mode));
                    }
                }
                candidates.sort_by_key(|(rank, _)| *rank);
                if !candidates.into_iter().take(8).any(|(_, mode)| {
                    source
                        .SetFormatAsync(&mode)
                        .and_then(|op| op.join())
                        .is_ok()
                }) {
                    continue;
                }
            }
            let current = source.CurrentFormat()?;
            let nominal = current
                .FrameRate()
                .ok()
                .and_then(|r| {
                    let (n, d) = (
                        u64::from(r.Numerator().ok()?),
                        u64::from(r.Denominator().ok()?),
                    );
                    (n + d / 2)
                        .checked_div(d)
                        .filter(|&v| v <= 1000)
                        .map(|v| v as u32)
                })
                .unwrap_or(0);
            let fmt = current.VideoFormat()?;
            let (w, h) = (fmt.Width()?, fmt.Height()?);
            if w == 0 || h == 0 {
                continue;
            }
            let k = (1280. / w as f64).min(720. / h as f64).min(1.);
            let size = windows::Graphics::Imaging::BitmapSize {
                Width: (w as f64 * k) as u32 & !1,
                Height: (h as f64 * k) as u32 & !1,
            };
            let reader = capture
                .CreateFrameReaderWithSubtypeAndSizeAsync(
                    &source,
                    &MediaEncodingSubtypes::Bgra8()?,
                    size,
                )
                .and_then(|op| op.join())
                .or_else(|_| {
                    capture
                        .CreateFrameReaderWithSubtypeAsync(
                            &source,
                            &MediaEncodingSubtypes::Bgra8()?,
                        )?
                        .join()
                });
            let Ok(reader) = reader else { continue };
            reader.SetAcquisitionMode(MediaFrameReaderAcquisitionMode::Realtime)?;
            // Queue a single notification, never a frame. Slow inference must
            // not accumulate camera frames or add a backlog to a call.
            let (tx, rx) = std::sync::mpsc::sync_channel(1);
            let token = reader.FrameArrived(&windows::Foundation::TypedEventHandler::<
                MediaFrameReader,
                MediaFrameArrivedEventArgs,
            >::new(move |_, _| {
                let _ = tx.try_send(());
                Ok(())
            }))?;
            if reader.StartAsync()?.join()? == MediaFrameReaderStartStatus::Success {
                return Ok(Self {
                    _capture: lease,
                    frames: reader,
                    token,
                    arrivals: rx,
                    nominal,
                });
            }
            let _ = reader.RemoveFrameArrived(token);
            let _ = reader.Close();
        }
        Err(windows::core::Error::from_hresult(windows::core::HRESULT(
            0x80004005u32 as i32,
        )))
    }
}
// Query once on the already-open stream. No additional camera or controls are opened.
fn device_blur(capture: &MediaCapture) -> Option<bool> {
    use windows::{
        Foundation::IPropertyValue, Media::Devices::VideoDeviceControllerGetDevicePropertyStatus,
        Win32::Media::KernelStreaming::*,
    };
    let mut request = [0u8; 24];
    let guid = KSPROPERTYSETID_ExtendedCameraControl;
    request[..4].copy_from_slice(&guid.data1.to_le_bytes());
    request[4..6].copy_from_slice(&guid.data2.to_le_bytes());
    request[6..8].copy_from_slice(&guid.data3.to_le_bytes());
    request[8..16].copy_from_slice(&guid.data4);
    request[16..20].copy_from_slice(
        &KSPROPERTY_CAMERACONTROL_EXTENDED_BACKGROUNDSEGMENTATION
            .0
            .to_le_bytes(),
    );
    request[20..].copy_from_slice(&KSPROPERTY_TYPE_GET.to_le_bytes());
    let result = capture
        .VideoDeviceController()
        .ok()?
        .GetDevicePropertyByExtendedId(&request, None)
        .ok()?;
    if result.Status().ok()? != VideoDeviceControllerGetDevicePropertyStatus::Success {
        return None;
    }
    let value = result.Value().ok()?.cast::<IPropertyValue>().ok()?;
    let mut bytes = windows::core::Array::new();
    value.GetUInt8Array(&mut bytes).ok()?;
    booki_pulse::system_camera::blur(&bytes)
}

pub struct Options {
    pub physical_blur: std::sync::Arc<std::sync::OnceLock<Option<bool>>>,
    pub camera: String,
    pub fast: bool,
    pub receiver: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub planar: bool,
    pub gpu: bool,
    pub effect: std::sync::Arc<std::sync::atomic::AtomicU32>,
    pub visible: std::sync::Arc<std::sync::atomic::AtomicBool>,
    pub status: std::sync::Arc<std::sync::atomic::AtomicU32>,
}
pub fn run(
    options: Options,
    running: impl Fn() -> bool,
    mut publish: impl FnMut(Option<(&RgbImage, bool, Instant, u32)>),
) -> Result<()> {
    let _apt = Apartment::enter()?;
    use std::sync::atomic::Ordering::Acquire;
    let mut demand = booki_pulse::demand::VideoDemand::default();
    let mut needed = || {
        demand.needed(
            Instant::now(),
            options.visible.load(Acquire),
            options.status.load(Acquire) == 2,
        )
    };
    while running() {
        if !needed() {
            thread::sleep(Duration::from_millis(100));
            continue;
        }
        // Drop reader, buffers, weights and WinML session together on standby.
        session(
            &options,
            || running() && needed(),
            &mut |frame, gpu, time, rate| publish(Some((frame, gpu, time, rate))),
        )?;
        publish(None);
    }
    Ok(())
}
fn session(
    options: &Options,
    mut running: impl FnMut() -> bool,
    publish: &mut impl FnMut(&RgbImage, bool, Instant, u32),
) -> Result<()> {
    let model = if options.planar {
        models::MODNET
    } else {
        models::SELFIE
    };
    let mut bytes = Some(model.load()?);
    if !running() {
        return Ok(());
    }
    let reader = Reader::open(&options.camera, options.fast).map_err(|_| Issue::Device)?;
    options
        .physical_blur
        .get_or_init(|| device_blur(&reader._capture.0));
    let mut last = Instant::now();
    let mut engine = None;
    let mut frame = RgbImage::default();
    let mut pixels = Vec::new();
    let mut buffer = None;
    while running() {
        if reader
            .arrivals
            .recv_timeout(Duration::from_millis(100))
            .is_err()
        {
            if last.elapsed() > Duration::from_secs(5) {
                return Err(Issue::Device);
            }
            continue;
        }
        if !running() {
            break;
        }
        let start = Instant::now();
        let Ok(sample) = reader.frames.TryAcquireLatestFrame() else {
            if last.elapsed() > Duration::from_secs(5) {
                return Err(Issue::Device);
            }

            continue;
        };
        let image = sample
            .VideoMediaFrame()
            .and_then(|f| f.SoftwareBitmap())
            .map_err(|_| Issue::Format)?;
        let (w, h) = (
            image.PixelWidth().map_err(|_| Issue::Format)? as u32,
            image.PixelHeight().map_err(|_| Issue::Format)? as u32,
        );
        if let Some(data) = bytes.take() {
            // A cold model load can take longer than the lifetime of a frame.
            // Release that sample, then acquire a fresh one before publishing.
            let _ = image.Close();
            let _ = sample.Close();
            engine = Some(Engine::new(data, options.planar, options.gpu, (w, h))?);
            frame = RgbImage::new(w, h);
            pixels.resize((w * h * 4) as usize, 0u8);
            buffer = Some(Buffer::Create(pixels.len() as u32).map_err(|_| Issue::Format)?);
            last = Instant::now();
            continue;
        }
        if frame.dimensions() != (w, h) {
            return Err(Issue::Format);
        }
        let buffer = buffer.as_ref().ok_or(Issue::Format)?;
        image
            .CopyToBuffer(buffer)
            .and_then(|_| DataReader::FromBuffer(buffer)?.ReadBytes(&mut pixels))
            .map_err(|_| Issue::Format)?;
        let _ = image.Close();
        let _ = sample.Close();
        for (p, c) in frame.pixels_mut().zip(pixels.as_chunks::<4>().0) {
            p.0 = [c[2], c[1], c[0]];
        }
        let processor = engine.as_mut().ok_or(Issue::Model)?;
        let blur = match options.effect.load(std::sync::atomic::Ordering::Acquire) {
            0 => Some(2),
            1 => Some(5),
            _ => None,
        };
        let (result, gpu) = processor.apply(&frame, blur)?;
        if running() {
            publish(result, gpu, start, reader.nominal);
        }
        last = Instant::now();
        // Never queue past frames. If the device already caps delivery,
        // FrameArrived is the clock. Throttle faster sources to the requested rate.
        use std::sync::atomic::Ordering::Acquire;
        let period = booki_pulse::motion::interval(
            options.fast,
            options.visible.load(Acquire),
            options.receiver.load(Acquire),
        );
        if reader.nominal == 0
            || u64::from(reader.nominal) > (1_000_000_000 / period.as_nanos()) as u64
        {
            thread::sleep(period.saturating_sub(start.elapsed()));
        }
    }
    Ok(())
}
