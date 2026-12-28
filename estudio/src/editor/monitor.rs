//! All interaction uses the same logical units as Direct2D. The swap chain
//! remains at the physical monitor resolution, even across mixed DPI screens.
use super::*;
pub(super) fn scale(w: i32, h: i32, dpi: u32) -> f32 {
    let fit = (w as f32 / 1104.).min(h as f32 / 600.).max(1.);
    (dpi as f32 / 96.)
        .max((w as f32 / 1920.).min(h as f32 / 1080.))
        .clamp(1., fit)
}
impl Editor {
    pub fn logical(&self, n: i32) -> i32 {
        (n as f32 / self.density).round() as i32
    }
    pub fn physical(&self, n: i32) -> i32 {
        (n as f32 * self.density).round() as i32
    }
    pub fn fullscreen(&mut self, hwnd: HWND) {
        unsafe {
            if let Some(original) = self.restore.take() {
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_VISIBLE | WS_OVERLAPPEDWINDOW) as isize);
                SetWindowPlacement(hwnd, &original);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    0,
                    0,
                    0,
                    0,
                    SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
                );
            } else {
                let mut placement = WINDOWPLACEMENT {
                    length: size_of::<WINDOWPLACEMENT>() as u32,
                    ..Default::default()
                };
                let mut screen = MONITORINFO {
                    cbSize: size_of::<MONITORINFO>() as u32,
                    ..Default::default()
                };
                let monitor = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
                if GetWindowPlacement(hwnd, &mut placement) == 0
                    || GetMonitorInfoW(monitor, &mut screen) == 0
                {
                    return;
                }
                self.restore = Some(placement);
                let r = screen.rcMonitor;
                SetWindowLongPtrW(hwnd, GWL_STYLE, (WS_VISIBLE | WS_POPUP) as isize);
                SetWindowPos(
                    hwnd,
                    HWND_TOP,
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_FRAMECHANGED | SWP_SHOWWINDOW,
                );
            }
            self.hover = None;
            self.schedule(hwnd);
        }
    }
}
#[test]
fn dpi_keeps_a_usable_editing_area() {
    for (w, h, dpi) in [
        (1920, 1080, 96),
        (2560, 1440, 144),
        (3840, 2160, 192),
        (1366, 768, 144),
    ] {
        let k = scale(w, h, dpi);
        assert!(w as f32 / k >= 1103.9 && h as f32 / k >= 599.9);
    }
}
