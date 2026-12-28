//! Keep one colour effect and one backing surface on the editor's D3D device.
use super::*;
use booki_estudio::color::{Color, EDGE};
use windows_numerics::Matrix3x2;
pub(super) struct Effect {
    pub color: Color,
    op: ID2D1Effect,
}
impl Effect {
    fn create(on: &ID2D1DeviceContext, color: &Color) -> Result<Self> {
        let rgba: Vec<u8> = color
            .table()
            .into_iter()
            .flat_map(|[r, g, b]| [r, g, b, 255])
            .collect();
        let n = EDGE as u32;
        unsafe {
            let ctx: ID2D1DeviceContext2 = on.cast()?;
            let lut = ctx.CreateLookupTable3D(
                D2D1_BUFFER_PRECISION_8BPC_UNORM,
                &[n; 3],
                &rgba,
                &[4 * n, 4 * n * n],
            )?;
            let op = on.CreateEffect(&CLSID_D2D1LookupTable3D)?;
            let raw = lut.as_raw() as usize;
            op.SetValue(
                D2D1_LOOKUPTABLE3D_PROP_LUT.0 as u32,
                D2D1_PROPERTY_TYPE_IUNKNOWN,
                &raw.to_ne_bytes(),
            )?;
            Ok(Self {
                color: color.clone(),
                op,
            })
        }
    }
}
impl Canvas<'_> {
    pub(super) fn graded(self, r: RECT, bitmap: &ID2D1Bitmap1, color: &Color) -> Result<()> {
        let on = &self.0.on;
        let mut slot = self.0.effect.borrow_mut();
        if !slot.as_ref().is_some_and(|s| &s.color == color) {
            *slot = Some(Effect::create(on, color)?);
        }
        let op = &slot.as_ref().unwrap().op;
        unsafe {
            let size = bitmap.GetSize();
            op.SetInput(0, bitmap, true);
            let image = op.GetOutput()?;
            let mut previous = Matrix3x2::default();
            on.GetTransform(&mut previous);
            on.SetTransform(&Matrix3x2 {
                M11: (r.right - r.left) as f32 / size.width,
                M22: (r.bottom - r.top) as f32 / size.height,
                M31: r.left as f32,
                M32: r.top as f32,
                ..Default::default()
            });
            on.DrawImage(
                &image,
                None,
                None,
                D2D1_INTERPOLATION_MODE_LINEAR,
                D2D1_COMPOSITE_MODE_SOURCE_OVER,
            );
            on.SetTransform(&previous);
        }
        Ok(())
    }

    // Only the changing image, transport, playhead, captions and FPS are
    // repainted on a clock tick. Other messages invalidate the backing surface.
    pub fn backdrop(self, draw: impl FnOnce(Self)) -> Result<()> {
        let r = self.0;
        let (width, height) = r.size;
        unsafe {
            let mut cache = r.chrome.borrow_mut();
            if cache.is_none() {
                let props = properties(D2D1_BITMAP_OPTIONS_TARGET, D2D1_ALPHA_MODE_IGNORE);
                *cache = Some(r.on.CreateBitmap(D2D_SIZE_U { width, height }, None, 0, &props)?);
                r.fresh.set(false);
            }
            let bitmap = cache.as_ref().unwrap();
            if !r.fresh.get() {
                let target = r.target.as_ref().ok_or_else(windows::core::Error::empty)?;
                r.on.SetTarget(bitmap);
                draw(self);
                r.on.SetTarget(target);
                r.fresh.set(true);
            }
            let viewport = r.on.GetSize();
            r.on.DrawBitmap(
                bitmap,
                Some(&D2D_RECT_F {
                    left: 0.,
                    top: 0.,
                    right: viewport.width,
                    bottom: viewport.height,
                }),
                1.,
                D2D1_INTERPOLATION_MODE_NEAREST_NEIGHBOR,
                None,
                None,
            );
        }
        Ok(())
    }
}
