// Adapted for Pulse from Patina (MIT), see camera/LICENSE-MIT.
//! The single video stream exposed by the media source.

use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};

use windows::Win32::Foundation::{ERROR_SET_NOT_FOUND, E_POINTER, S_OK};
use windows::Win32::Media::KernelStreaming::{
    IKsControl, IKsControl_Impl, KSIDENTIFIER, PINNAME_VIDEO_CAPTURE,
};
use windows::Win32::Media::MediaFoundation::*;
use windows::Win32::System::Com::StructuredStorage::PROPVARIANT;
use windows_core::{implement, IUnknown, Interface, Ref, Result, GUID, HRESULT};

use crate::attributes::delegate_attributes;
use pulse_wire::{blank, channel::Channel, HEIGHT, SIZE, WIDTH};
const ALLOCATOR_SAMPLES: u32 = 4;
#[implement(IMFMediaStream2, IKsControl, IMFAttributes)]
pub struct MediaStream {
    attributes: IMFAttributes,
    queue: IMFMediaEventQueue,
    descriptor: IMFStreamDescriptor,
    consumer: Channel,
    state: Mutex<StreamState>,
}

struct StreamState {
    /// Back-reference returned by `GetMediaSource`; cleared on shutdown to break the cycle.
    source: Option<IMFMediaSource>,
    stream_state: MF_STREAM_STATE,
    rate: u32,
    generation: u64,
    /// When the next frame may be delivered at the negotiated rate.
    next_due: Option<Instant>,
    /// Sample allocator provided by the Frame Server through
    /// `IMFSampleAllocatorControl`.
    allocator: Option<IMFVideoSampleAllocator>,
    initialized: bool,
    staging: Vec<u8>,
    shutdown: bool,
}

impl MediaStream {
    pub fn new(index: u32, source: IMFMediaSource) -> Result<Self> {
        let media_types = [Some(create_media_type(30)?), Some(create_media_type(60)?)];
        let descriptor = unsafe { MFCreateStreamDescriptor(index, &media_types)? };
        let handler = unsafe { descriptor.GetMediaTypeHandler()? };
        unsafe { handler.SetCurrentMediaType(media_types[0].as_ref())? };

        let mut attributes = None;
        unsafe { MFCreateAttributes(&mut attributes, 8)? };
        let attributes = attributes.ok_or_else(|| windows_core::Error::from(E_POINTER))?;
        unsafe {
            attributes.SetGUID(&MF_DEVICESTREAM_STREAM_CATEGORY, &PINNAME_VIDEO_CAPTURE)?;
            attributes.SetUINT32(&MF_DEVICESTREAM_STREAM_ID, index)?;
            attributes.SetUINT32(&MF_DEVICESTREAM_FRAMESERVER_SHARED, 1)?;
            attributes.SetUINT32(
                &MF_DEVICESTREAM_ATTRIBUTE_FRAMESOURCE_TYPES,
                MFFrameSourceTypes_Color.0 as u32,
            )?;
            // The stream descriptor carries the same attributes the Frame Server inspects.
            attributes.CopyAllItems(&descriptor)?;
        }

        let queue = unsafe { MFCreateEventQueue()? };
        let consumer = Channel::service().ok_or(windows::Win32::Foundation::E_ACCESSDENIED)?;
        Ok(Self {
            attributes,
            queue,
            descriptor,
            consumer,
            state: Mutex::new(StreamState {
                source: Some(source),
                stream_state: MF_STREAM_STATE_STOPPED,
                rate: 30,
                generation: 0,
                next_due: None,
                allocator: None,
                initialized: false,
                staging: vec![0; SIZE],
                shutdown: false,
            }),
        })
    }

    pub fn descriptor(&self) -> &IMFStreamDescriptor {
        &self.descriptor
    }

    pub fn attributes(&self) -> &IMFAttributes {
        &self.attributes
    }

    fn lock(&self) -> MutexGuard<'_, StreamState> {
        self.state
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    /// Starts streaming using the media type currently selected on `selected`,
    /// the stream descriptor from the presentation descriptor passed to `Start`.
    pub fn start(&self, selected: &IMFStreamDescriptor, time: i64) -> Result<()> {
        let rate = validate(selected)?;
        {
            let mut state = self.lock();
            if state.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }

            if state.rate != rate {
                if state.initialized {
                    if let Some(allocator) = state.allocator.as_ref() {
                        unsafe {
                            allocator.UninitializeSampleAllocator()?;
                        }
                    }
                    state.initialized = false;
                }
                state.rate = rate;
            }
            state.generation = state.generation.wrapping_add(1);
            state.stream_state = MF_STREAM_STATE_RUNNING;
            state.next_due = None;
        }
        let value = PROPVARIANT::from(time);
        unsafe {
            self.queue
                .QueueEventParamVar(MEStreamStarted.0 as u32, &GUID::zeroed(), S_OK, &value)
        }
    }

    pub fn stop(&self) -> Result<()> {
        {
            let mut state = self.lock();
            if state.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            state.stream_state = MF_STREAM_STATE_STOPPED;
        }

        unsafe {
            self.queue.QueueEventParamVar(
                MEStreamStopped.0 as u32,
                &GUID::zeroed(),
                S_OK,
                &PROPVARIANT::default(),
            )
        }
    }

    pub fn shutdown(&self) {
        let mut state = self.lock();
        state.shutdown = true;
        state.source = None;
        release_allocator(&mut state);
        let _ = unsafe { self.queue.Shutdown() };
    }

    /// Takes the allocator the Frame Server provides for this stream.
    pub fn set_allocator(&self, allocator: IMFVideoSampleAllocator) -> Result<()> {
        let mut state = self.lock();
        if state.shutdown {
            return Err(MF_E_SHUTDOWN.into());
        }
        release_allocator(&mut state);
        state.allocator = Some(allocator);
        Ok(())
    }

    /// Allocates a sample from the Frame Server's allocator, initializing it
    /// for the current format first. `None` if there is no allocator or it
    /// cannot supply a sample; the caller then uses a plain memory buffer.
    fn allocate_sample(state: &mut StreamState) -> Option<IMFSample> {
        let allocator = state.allocator.clone()?;
        if !state.initialized {
            let mt = create_media_type(state.rate).ok()?;
            unsafe { allocator.InitializeSampleAllocator(ALLOCATOR_SAMPLES, &mt) }.ok()?;
            state.initialized = true;
        }
        unsafe { allocator.AllocateSample() }.ok()
    }

    fn create_sample(&self, state: &mut StreamState) -> Result<IMFSample> {
        let sample = if let Some(s) = Self::allocate_sample(state) {
            s
        } else {
            let s = unsafe { MFCreateSample()? };
            unsafe { s.AddBuffer(&MFCreateMemoryBuffer(SIZE as u32)?)? };
            s
        };
        // Never return an old image if the publisher stops, stalls or is writing.
        if !self.consumer.read(&mut state.staging, state.rate) {
            blank(&mut state.staging);
        }
        unsafe {
            let buffer = sample.GetBufferByIndex(0)?;
            if let Ok(surface) = buffer.cast::<IMF2DBuffer>() {
                surface.ContiguousCopyFrom(&state.staging)?;
            } else {
                let mut dst = std::ptr::null_mut();
                let mut max = 0;
                buffer.Lock(&mut dst, Some(&mut max), None)?;
                if dst.is_null() || max < SIZE as u32 {
                    buffer.Unlock()?;
                    return Err(MF_E_BUFFERTOOSMALL.into());
                }
                std::ptr::copy_nonoverlapping(state.staging.as_ptr(), dst, SIZE);
                buffer.Unlock()?;
            }
            buffer.SetCurrentLength(SIZE as u32)?;
            sample.SetSampleTime(MFGetSystemTime())?;
            sample.SetSampleDuration(10_000_000 / i64::from(state.rate))?;
        }
        Ok(sample)
    }
}

fn release_allocator(state: &mut StreamState) {
    if let Some(allocator) = state.allocator.take() {
        if state.initialized {
            let _ = unsafe { allocator.UninitializeSampleAllocator() };
        }
    }
    state.initialized = false;
}
const DIMENSIONS: u64 = ((WIDTH as u64) << 32) | HEIGHT as u64;
fn create_media_type(rate: u32) -> Result<IMFMediaType> {
    unsafe {
        let t = MFCreateMediaType()?;
        t.SetGUID(&MF_MT_MAJOR_TYPE, &MFMediaType_Video)?;
        t.SetGUID(&MF_MT_SUBTYPE, &MFVideoFormat_NV12)?;
        t.SetUINT64(&MF_MT_FRAME_SIZE, DIMENSIONS)?;
        t.SetUINT64(&MF_MT_FRAME_RATE, ((rate as u64) << 32) | 1)?;
        t.SetUINT64(&MF_MT_PIXEL_ASPECT_RATIO, (1 << 32) | 1)?;
        t.SetUINT32(&MF_MT_INTERLACE_MODE, MFVideoInterlace_Progressive.0 as u32)?;
        t.SetUINT32(&MF_MT_ALL_SAMPLES_INDEPENDENT, 1)?;
        t.SetUINT32(&MF_MT_FIXED_SIZE_SAMPLES, 1)?;
        t.SetUINT32(&MF_MT_SAMPLE_SIZE, SIZE as u32)?;
        t.SetUINT32(&MF_MT_DEFAULT_STRIDE, WIDTH as u32)?;
        Ok(t)
    }
}

fn validate(d: &IMFStreamDescriptor) -> Result<u32> {
    unsafe {
        let t = d.GetMediaTypeHandler()?.GetCurrentMediaType()?;
        if t.GetGUID(&MF_MT_MAJOR_TYPE)? != MFMediaType_Video
            || t.GetGUID(&MF_MT_SUBTYPE)? != MFVideoFormat_NV12
            || t.GetUINT64(&MF_MT_FRAME_SIZE)? != DIMENSIONS
        {
            return Err(MF_E_INVALIDMEDIATYPE.into());
        }
        pulse_wire::frame_rate(t.GetUINT64(&MF_MT_FRAME_RATE)?)
            .ok_or_else(|| MF_E_INVALIDMEDIATYPE.into())
    }
}

impl IMFMediaEventGenerator_Impl for MediaStream_Impl {
    fn GetEvent(&self, flags: MEDIA_EVENT_GENERATOR_GET_EVENT_FLAGS) -> Result<IMFMediaEvent> {
        unsafe { self.queue.GetEvent(flags.0) }
    }

    fn BeginGetEvent(&self, callback: Ref<IMFAsyncCallback>, state: Ref<IUnknown>) -> Result<()> {
        unsafe { self.queue.BeginGetEvent(callback.as_ref(), state.as_ref()) }
    }

    fn EndGetEvent(&self, result: Ref<IMFAsyncResult>) -> Result<IMFMediaEvent> {
        unsafe { self.queue.EndGetEvent(result.as_ref()) }
    }

    fn QueueEvent(
        &self,
        met: u32,
        extended_type: *const GUID,
        status: HRESULT,
        value: *const PROPVARIANT,
    ) -> Result<()> {
        unsafe {
            self.queue
                .QueueEventParamVar(met, extended_type, status, value)
        }
    }
}

impl IMFMediaStream_Impl for MediaStream_Impl {
    fn GetMediaSource(&self) -> Result<IMFMediaSource> {
        let state = self.lock();
        if state.shutdown {
            return Err(MF_E_SHUTDOWN.into());
        }
        state.source.clone().ok_or_else(|| MF_E_SHUTDOWN.into())
    }

    fn GetStreamDescriptor(&self) -> Result<IMFStreamDescriptor> {
        if self.lock().shutdown {
            return Err(MF_E_SHUTDOWN.into());
        }
        Ok(self.descriptor.clone())
    }

    fn RequestSample(&self, token: Ref<IUnknown>) -> Result<()> {
        let (wait, generation) = {
            let mut state = self.lock();
            if state.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            let now = Instant::now();
            let due = state.next_due.unwrap_or(now).max(now);
            state.next_due =
                Some(due + Duration::from_nanos(1_000_000_000 / u64::from(state.rate)));
            (due - now, state.generation)
        };
        if !wait.is_zero() {
            std::thread::sleep(wait);
        }
        let sample = {
            let mut state = self.lock();
            if state.shutdown {
                return Err(MF_E_SHUTDOWN.into());
            }
            if state.stream_state != MF_STREAM_STATE_RUNNING || generation != state.generation {
                return Err(MF_E_MEDIA_SOURCE_WRONGSTATE.into());
            }
            self.create_sample(&mut state)?
        };
        if let Some(token) = token.as_ref() {
            unsafe { sample.SetUnknown(&MFSampleExtension_Token, token)? };
        }
        unsafe {
            self.queue
                .QueueEventParamUnk(MEMediaSample.0 as u32, &GUID::zeroed(), S_OK, &sample)
        }
    }
}

impl IMFMediaStream2_Impl for MediaStream_Impl {
    fn SetStreamState(&self, value: MF_STREAM_STATE) -> Result<()> {
        let mut state = self.lock();
        if state.shutdown {
            return Err(MF_E_SHUTDOWN.into());
        }
        state.stream_state = value;
        Ok(())
    }

    fn GetStreamState(&self) -> Result<MF_STREAM_STATE> {
        let state = self.lock();
        if state.shutdown {
            return Err(MF_E_SHUTDOWN.into());
        }
        Ok(state.stream_state)
    }
}

impl IKsControl_Impl for MediaStream_Impl {
    fn KsProperty(
        &self,
        _: *const KSIDENTIFIER,
        _: u32,
        _: *mut core::ffi::c_void,
        _: u32,
        _: *mut u32,
    ) -> Result<()> {
        Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into())
    }

    fn KsMethod(
        &self,
        _: *const KSIDENTIFIER,
        _: u32,
        _: *mut core::ffi::c_void,
        _: u32,
        _: *mut u32,
    ) -> Result<()> {
        Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into())
    }

    fn KsEvent(
        &self,
        _: *const KSIDENTIFIER,
        _: u32,
        _: *mut core::ffi::c_void,
        _: u32,
        _: *mut u32,
    ) -> Result<()> {
        Err(HRESULT::from_win32(ERROR_SET_NOT_FOUND.0).into())
    }
}

delegate_attributes!(MediaStream_Impl, attributes);
