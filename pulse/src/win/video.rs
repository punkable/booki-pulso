//! Native Video Effects 0.7.6 smoke test. Only synthetic BGR frames.
//! All images are allocated by the SDK, reused and destroyed on this thread.
use super::*;
const W: u32 = 1280;
const H: u32 = 720;
const N: usize = W as usize * H as usize;
const BGR: u32 = 5;
const ALPHA: u32 = 2;
type Create = unsafe extern "C" fn(u32, u32, u32, u32, u32, u32, u32, *mut Handle) -> i32;
type Set = unsafe extern "C" fn(Handle, Key, Handle) -> i32;
type Number = unsafe extern "C" fn(Handle, Key, u32) -> i32;
type Destroy = unsafe extern "C" fn(Handle);
struct Owned(Handle, Destroy);
impl Drop for Owned {
    fn drop(&mut self) {
        unsafe { (self.1)(self.0) }
    }
}
struct State {
    owner: Handle,
    ptr: Box<Handle>,
    free: unsafe extern "C" fn(Handle, Handle) -> i32,
}
impl Drop for State {
    fn drop(&mut self) {
        unsafe {
            (self.free)(self.owner, *self.ptr);
        }
    }
}
// Public NvCVImage prefix through the pixels field on Windows x64.
// Never interpret pixels of a GPU image as host memory.
#[repr(C)]
struct Header {
    width: u32,
    height: u32,
    pitch: i32,
    format: u32,
    component: u32,
    pixel_bytes: u8,
    component_bytes: u8,
    channels: u8,
    layout: u8,
    memory: u8,
    reserved: [u8; 3],
    pixels: *mut u8,
}
struct Host(Owned, usize);
impl Host {
    fn new(image: Owned, format: u32) -> Result<Self> {
        let h = unsafe { &*image.0.cast::<Header>() };
        let channels = if format == BGR { 3 } else { 1 };
        if h.width != W
            || h.height != H
            || h.component != 1
            || h.memory != 0
            || h.layout != 0
            || h.format != format
            || h.pixel_bytes != channels
            || h.component_bytes != 1
            || h.channels != channels
            || h.pitch != (W * channels as u32) as i32
            || h.pixels.is_null()
        {
            return Err(Issue::Format);
        }
        // Host allocations are not guaranteed to be zeroed by NvCVImage.
        unsafe { std::ptr::write_bytes(h.pixels, 0, N * channels as usize) };
        Ok(Self(image, N * channels as usize))
    }
    fn bytes(&mut self) -> &mut [u8] {
        // Only after synchronization. Host images were created with alignment 1.
        unsafe { std::slice::from_raw_parts_mut((*self.0.0.cast::<Header>()).pixels, self.1) }
    }
}

pub(super) fn test(dir: &Path, fx: Effect) -> Result<()> {
    let model_dir = model(&dir.join("models"))?;
    let cv = Dll::load(&dir.join("NVCVImage.dll"))?;
    let sdk = Dll::load(&dir.join("NVVideoEffects.dll"))?;
    // The driver is resolved from System32, not from PATH or the SDK directory.
    let driver = Dll(unsafe {
        LoadLibraryExW(
            wide(Path::new("nvcuda.dll")).as_ptr(),
            null_mut(),
            LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    });
    if driver.0.is_null() {
        mem::forget(driver);
        return Err(Issue::Library);
    }
    // Symbols use the 64-bit Windows C ABI documented by the Video Effects,
    // CUDA Driver and NvCVImage APIs. Only fixed effect names are permitted.
    unsafe {
        let sync: unsafe extern "system" fn(Handle) -> i32 =
            driver.symbol(c"cuStreamSynchronize")?;
        let stream_new: unsafe extern "C" fn(*mut Handle) -> i32 =
            sdk.symbol(c"NvVFX_CudaStreamCreate")?;
        let stream_free = sdk.symbol(c"NvVFX_CudaStreamDestroy")?;
        let create: Create = cv.symbol(c"NvCVImage_Create")?;
        let destroy = cv.symbol(c"NvCVImage_Destroy")?;
        let transfer: unsafe extern "C" fn(Handle, Handle, f32, Handle, Handle) -> i32 =
            cv.symbol(c"NvCVImage_Transfer")?;
        let create_fx: unsafe extern "C" fn(Key, *mut Handle) -> i32 =
            sdk.symbol(c"NvVFX_CreateEffect")?;
        let destroy_fx = sdk.symbol(c"NvVFX_DestroyEffect")?;
        let set_path: unsafe extern "C" fn(Handle, Key, Key) -> i32 =
            sdk.symbol(c"NvVFX_SetString")?;
        let image: Set = sdk.symbol(c"NvVFX_SetImage")?;
        let bind: Set = sdk.symbol(c"NvVFX_SetCudaStream")?;
        let number: Number = sdk.symbol(c"NvVFX_SetU32")?;
        let strength: unsafe extern "C" fn(Handle, Key, f32) -> i32 =
            sdk.symbol(c"NvVFX_SetF32")?;
        let load: unsafe extern "C" fn(Handle) -> i32 = sdk.symbol(c"NvVFX_Load")?;
        let run: unsafe extern "C" fn(Handle, i32) -> i32 = sdk.symbol(c"NvVFX_Run")?;
        let alloc_state: unsafe extern "C" fn(Handle, *mut Handle) -> i32 =
            sdk.symbol(c"NvVFX_AllocateState")?;
        let set_state: unsafe extern "C" fn(Handle, Key, *mut Handle) -> i32 =
            sdk.symbol(c"NvVFX_SetStateObjectHandleArray")?;
        let free = sdk.symbol(c"NvVFX_DeallocateState")?;
        let owned = |ptr: Handle, dropper: Destroy| {
            if ptr.is_null() {
                Err(Issue::Model)
            } else {
                Ok(Owned(ptr, dropper))
            }
        };
        let mut raw = null_mut();
        ok(stream_new(&mut raw))?;
        let stream = owned(raw, stream_free)?;
        let allocate = |format, space| {
            let mut ptr = null_mut();
            ok(create(W, H, format, 1, 0, space, 1, &mut ptr))?;
            owned(ptr, destroy)
        };
        let mut input = Host::new(allocate(BGR, 0)?, BGR)?;
        let source = allocate(BGR, 1)?;
        let mask = allocate(ALPHA, 1)?;
        let blur = if fx == Effect::Blur {
            Some(allocate(BGR, 1)?)
        } else {
            None
        };
        let format = if blur.is_some() { BGR } else { ALPHA };
        let mut output = Host::new(allocate(format, 0)?, format)?;
        let new_fx = |name: &CStr| -> Result<Owned> {
            let mut ptr = null_mut();
            ok(create_fx(name.as_ptr(), &mut ptr))?;
            let handle = owned(ptr, destroy_fx)?;
            ok(bind(ptr, c"CudaStream".as_ptr(), stream.0))?;
            ok(image(ptr, c"SrcImage0".as_ptr(), source.0))?;
            Ok(handle)
        };
        let seg = new_fx(c"GreenScreen")?;
        ok(set_path(seg.0, c"ModelDir".as_ptr(), model_dir.as_ptr()))?;
        ok(number(seg.0, c"Mode".as_ptr(), 1))?;
        ok(image(seg.0, c"DstImage0".as_ptr(), mask.0))?;
        ok(load(seg.0))?;
        let mut ptr = Box::new(null_mut());
        ok(alloc_state(seg.0, &mut *ptr))?;
        let mut state = State {
            owner: seg.0,
            ptr,
            free,
        };
        ok(set_state(seg.0, c"State".as_ptr(), &mut *state.ptr))?;
        let blur_fx = if let Some(dst) = &blur {
            let b = new_fx(c"BackgroundBlur")?;
            ok(image(b.0, c"SrcImage1".as_ptr(), mask.0))?;
            ok(image(b.0, c"DstImage0".as_ptr(), dst.0))?;
            ok(strength(b.0, c"Strength".as_ptr(), 0.55))?;
            ok(load(b.0))?;
            Some(b)
        } else {
            None
        };
        let mut result = vec![0u8; if blur.is_some() { 0 } else { 3 * N }];
        usage("LOADED");
        for (i, pixel) in input.bytes().as_chunks_mut::<3>().0.iter_mut().enumerate() {
            pixel.copy_from_slice(&[(i % 256) as u8, 35, (i / W as usize % 256) as u8]);
        }
        for _ in 0..30 {
            let frame = || -> Result<()> {
                ok(transfer(input.0.0, source.0, 1., stream.0, null_mut()))?;
                ok(run(seg.0, 0))?;
                if let Some(b) = &blur_fx {
                    ok(run(b.0, 0))?;
                }
                let dst = blur.as_ref().unwrap_or(&mask);
                ok(transfer(dst.0, output.0.0, 1., stream.0, null_mut()))
            };
            let status = frame();
            if sync(stream.0) != 0 || status.is_err() {
                return Err(Issue::Processing);
            }
            if blur.is_none() {
                booki_pulse::green(input.bytes(), output.bytes(), &mut result)?;
            } else {
                std::hint::black_box(output.bytes());
            }
        }
        usage("ACTIVE");
        Ok(())
    }
}
