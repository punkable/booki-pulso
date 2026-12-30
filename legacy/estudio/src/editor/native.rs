//! The editor owns one D3D11 device and one flip chain, including on WARP.
//! No screen DC is used for rendering or for test captures.
mod brush;
#[path = "../../../ui/fade.rs"]
mod fade;
#[path = "../../../ui/look.rs"]
mod look;
mod playback;
mod typeface;
#[path = "../../../ui/vectors.rs"]
mod vectors;
pub use fade::Fade;
impl Fade {
    pub fn preview(&mut self, hwnd: windows_sys::Win32::Foundation::HWND) {
        self.start(hwnd);
        self.1 = 680;
    }
    pub fn phase(&self) -> Option<f32> {
        self.0
            .filter(|_| self.1 == 680)
            .map(|v| (v.elapsed().as_secs_f32() / 0.68).min(1.))
    }
}
use look::Look;
use std::{cell::RefCell, collections::HashMap};
use windows::{
    Win32::{
        Foundation::{HMODULE, HWND},
        Graphics::{
            Direct2D::{Common::*, *},
            Direct3D::{D3D_DRIVER_TYPE_HARDWARE, D3D_DRIVER_TYPE_WARP},
            Direct3D11::{
                D3D11_CREATE_DEVICE_BGRA_SUPPORT, D3D11_SDK_VERSION, D3D11CreateDevice,
                ID3D11Device,
            },
            DirectWrite::*,
            Dxgi::{Common::*, *},
        },
    },
    core::{Interface, Result},
};
use windows_numerics::Vector2;
use windows_sys::Win32::{Foundation::RECT, UI::WindowsAndMessaging::*};
pub const BG: u32 = 0x110d0a;
pub const PANEL: u32 = 0x211a17;
pub const CARD: u32 = 0x322821;
pub const LINE: u32 = 0x54443a;
pub const INK: u32 = 0xfbf8f6;
pub const DIM: u32 = 0xc9bcb4;
pub const GOLD: u32 = 0xe2eba1;
pub const MINT: u32 = 0xd7e18a;
pub const LILAC: u32 = 0xffc8a6;
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub const fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT {
        left: x,
        top: y,
        right: x + w,
        bottom: y + h,
    }
}
pub fn inside(r: RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn properties(options: D2D1_BITMAP_OPTIONS, alpha: D2D1_ALPHA_MODE) -> D2D1_BITMAP_PROPERTIES1 {
    D2D1_BITMAP_PROPERTIES1 {
        pixelFormat: D2D1_PIXEL_FORMAT {
            format: DXGI_FORMAT_B8G8R8A8_UNORM,
            alphaMode: alpha,
        },
        dpiX: 96.,
        dpiY: 96.,
        bitmapOptions: options,
        ..Default::default()
    }
}
#[derive(Clone, Copy)]
pub struct Canvas<'a>(&'a Renderer);

pub struct Renderer {
    on: ID2D1DeviceContext,
    brush: ID2D1SolidColorBrush,
    fonts: typeface::Fonts,
    images: RefCell<HashMap<(i32, i32, u64), ID2D1Bitmap1>>,
    frame: RefCell<Option<ID2D1Bitmap1>>,
    effect: RefCell<Option<playback::Effect>>,
    chrome: RefCell<Option<ID2D1Bitmap1>>,
    pub fresh: std::cell::Cell<bool>,
    target: Option<ID2D1Bitmap1>,
    chain: Option<IDXGISwapChain1>,
    size: (u32, u32),
}
impl Renderer {
    pub fn new(hwnd: windows_sys::Win32::Foundation::HWND, soft: bool) -> Result<Self> {
        unsafe {
            let mut device: Option<ID3D11Device> = None;
            D3D11CreateDevice(
                None,
                if soft {
                    D3D_DRIVER_TYPE_WARP
                } else {
                    D3D_DRIVER_TYPE_HARDWARE
                },
                HMODULE::default(),
                D3D11_CREATE_DEVICE_BGRA_SUPPORT,
                None,
                D3D11_SDK_VERSION,
                Some(&mut device),
                None,
                None,
            )?;
            let device = device.ok_or_else(windows::core::Error::empty)?;
            let dxgi: IDXGIDevice = device.cast()?;
            let factory: ID2D1Factory1 =
                D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let d2d = factory.CreateDevice(&dxgi)?;
            d2d.SetMaximumTextureMemory(24 * 1024 * 1024);
            let on = d2d.CreateDeviceContext(D2D1_DEVICE_CONTEXT_OPTIONS_NONE)?;
            on.SetDpi(96., 96.);
            on.SetTextAntialiasMode(D2D1_TEXT_ANTIALIAS_MODE_GRAYSCALE);
            let brush = on.CreateSolidColorBrush(&D2D1_COLOR_F::default(), None)?;
            let fonts = typeface::Fonts::new()?;
            let chain = if hwnd.is_null() {
                None
            } else {
                let factory: IDXGIFactory2 = dxgi.GetAdapter()?.GetParent()?;
                let desc = DXGI_SWAP_CHAIN_DESC1 {
                    Format: DXGI_FORMAT_B8G8R8A8_UNORM,
                    BufferUsage: DXGI_USAGE_RENDER_TARGET_OUTPUT,
                    BufferCount: 2,
                    SampleDesc: DXGI_SAMPLE_DESC {
                        Count: 1,
                        Quality: 0,
                    },
                    SwapEffect: DXGI_SWAP_EFFECT_FLIP_SEQUENTIAL,
                    AlphaMode: DXGI_ALPHA_MODE_IGNORE,
                    ..Default::default()
                };
                let chain =
                    factory.CreateSwapChainForHwnd(&device, HWND(hwnd), &desc, None, None)?;
                let _ = factory.MakeWindowAssociation(HWND(hwnd), DXGI_MWA_NO_ALT_ENTER);
                Some(chain)
            };
            Ok(Self {
                chain,
                on,
                brush,
                fonts,
                images: RefCell::default(),
                frame: RefCell::default(),
                effect: Default::default(),
                chrome: Default::default(),
                fresh: Default::default(),
                target: None,
                size: (0, 0),
            })
        }
    }
    fn resize(&mut self, w: u32, h: u32) -> Result<()> {
        if self.size == (w, h) && self.target.is_some() {
            return Ok(());
        }
        unsafe {
            self.on.SetTarget(None);
            self.target = None;
            self.chrome.get_mut().take();
            let props = properties(
                D2D1_BITMAP_OPTIONS_TARGET | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                D2D1_ALPHA_MODE_IGNORE,
            );
            let bitmap = if let Some(chain) = &self.chain {
                if self.size != (0, 0) {
                    chain.ResizeBuffers(0, w, h, DXGI_FORMAT_UNKNOWN, DXGI_SWAP_CHAIN_FLAG(0))?;
                }
                let surface: IDXGISurface = chain.GetBuffer(0)?;
                self.on
                    .CreateBitmapFromDxgiSurface(&surface, Some(&props))?
            } else {
                self.on.CreateBitmap(
                    D2D_SIZE_U {
                        width: w,
                        height: h,
                    },
                    None,
                    0,
                    &props,
                )?
            };
            self.on.SetTarget(&bitmap);
            self.target = Some(bitmap);
            self.size = (w, h);
            Ok(())
        }
    }
    #[cfg(test)]
    pub fn paint(&mut self, w: i32, h: i32, draw: impl FnOnce(Canvas)) -> Result<()> {
        self.scaled(w, h, 1., draw)
    }
    pub fn scaled(
        &mut self,
        w: i32,
        h: i32,
        density: f32,
        draw: impl FnOnce(Canvas),
    ) -> Result<()> {
        if w <= 0 || h <= 0 {
            return Ok(());
        }
        self.resize(w as _, h as _)?;
        unsafe {
            self.on.SetDpi(96. * density, 96. * density);
            self.on.BeginDraw();
            draw(Canvas(self));
            self.on.EndDraw(None, None)?;
            if let Some(chain) = &self.chain {
                #[cfg(test)]
                if super::window_test::requested() {
                    super::window_test::painted(self.pixels()?);
                }
                chain.Present(0, DXGI_PRESENT(0)).ok()?;
            }
        }
        Ok(())
    }
    #[cfg(test)]
    pub fn pixels(&self) -> Result<Vec<u8>> {
        let (width, height) = self.size;
        unsafe {
            let bitmap = self
                .target
                .as_ref()
                .ok_or_else(windows::core::Error::empty)?;
            let props = properties(
                D2D1_BITMAP_OPTIONS_CPU_READ | D2D1_BITMAP_OPTIONS_CANNOT_DRAW,
                D2D1_ALPHA_MODE_IGNORE,
            );
            let cpu = self
                .on
                .CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &props)?;
            self.on.SetTarget(None);
            let copied = cpu.CopyFromBitmap(None, bitmap, None);
            self.on.SetTarget(bitmap);
            copied?;
            let map = cpu.Map(D2D1_MAP_OPTIONS_READ)?;
            let mut bytes = Vec::with_capacity((width * height * 4) as usize);
            for y in 0..height {
                bytes.extend_from_slice(std::slice::from_raw_parts(
                    map.bits.add((y * map.pitch) as usize),
                    width as usize * 4,
                ));
            }
            cpu.Unmap()?;
            Ok(bytes)
        }
    }
}
