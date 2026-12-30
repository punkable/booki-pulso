use super::*;
/// A short, interruptible hover transition. Never keep an idle paint timer.
#[derive(Default)]
pub struct Fade(pub(super) Option<std::time::Instant>, pub(super) u128);
impl Fade {
    pub fn start(&mut self, hwnd: windows_sys::Win32::Foundation::HWND) {
        self.1 = 120;
        let mut enabled = 0i32;
        unsafe {
            SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut enabled).cast(), 0);
            if Look::current().animate && enabled != 0 && SetTimer(hwnd, 6, 16, None) != 0 {
                self.0 = Some(std::time::Instant::now());
            }
        }
    }
    pub fn tick(&mut self, hwnd: windows_sys::Win32::Foundation::HWND) {
        if self.0.is_none_or(|t| t.elapsed().as_millis() >= self.1) {
            self.0 = None;
            unsafe {
                KillTimer(hwnd, 6);
            }
        }
    }
    pub fn tint(&self, base: u32, target: u32) -> u32 {
        let Some(start) = self.0 else {
            return target;
        };
        let t = 1. - (1. - (start.elapsed().as_secs_f32() / 0.12).min(1.)).powi(3);
        let mut c = 0;
        for shift in [0, 8, 16] {
            let a = ((base >> shift) & 255) as f32;
            let b = ((target >> shift) & 255) as f32;
            c |= ((a + (b - a) * t).round() as u32) << shift;
        }
        c
    }
}
