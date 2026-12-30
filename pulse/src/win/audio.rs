//! Windows AFX, one mono stream. No SDK buffers leave the worker.
use super::*;
use booki_pulse::denoise;
use wasapi::{DeviceEnumerator, Direction};
type Run = unsafe extern "C" fn(Handle, *const *const f32, *mut *mut f32, u32, u32) -> i32;
struct Voice {
    handle: Handle,
    run: Run,
    destroy: unsafe extern "C" fn(Handle) -> i32,
    size: usize,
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
    fn new(dir: &Path) -> Result<Self> {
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
            ok(strength(handle, c"intensity_ratio".as_ptr(), 1.0))?;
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
    fn process(&mut self, src: &[f32], dst: &mut [f32]) -> Result<()> {
        denoise(src, dst, |input, out| {
            if input.len() != self.size {
                return Err(Issue::Format);
            }
            let source = input.as_ptr();
            let mut target = out.as_mut_ptr();
            ok(unsafe { (self.run)(self.handle, &source, &mut target, self.size as u32, 1) })
        })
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
        voice.process(&input, &mut output)?;
    }
    usage("ACTIVE");
    Ok(())
}

/// The check only enumerates endpoints. Never open or record a microphone.
pub(super) fn endpoints() -> Result<(bool, bool)> {
    windows_core::init_mta().map_err(|_| Issue::Device)?;
    let devices = DeviceEnumerator::new().map_err(|_| Issue::Device)?;
    let mic = devices.get_default_device(Direction::Capture).is_ok();
    let outputs = devices
        .get_device_collection(Direction::Render)
        .map_err(|_| Issue::Device)?;
    let cable = (0..outputs.get_nbr_devices().map_err(|_| Issue::Device)?).any(|i| {
        outputs
            .get_device_at_index(i)
            .and_then(|d| d.get_friendlyname())
            .is_ok_and(|s| cable_input(&s))
    });
    Ok((mic, cable))
}
fn cable_input(s: &str) -> bool {
    s.to_ascii_lowercase()
        .starts_with("cable input (vb-audio virtual cable")
}
