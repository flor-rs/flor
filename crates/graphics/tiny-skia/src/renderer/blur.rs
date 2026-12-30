use crate::error::TinySkiaError;
use crate::TinySkiaRenderer;
use libblur::BlurError;
use tiny_skia::PremultipliedColorU8;

impl TinySkiaRenderer {
    pub(crate) fn fast_blur(
        pixels: &mut [PremultipliedColorU8],
        width: usize,
        height: usize,
        radius: u32,
    ) -> Result<(), TinySkiaError> {
        if radius == 0 || width == 0 || height == 0 {
            return Err(TinySkiaError::BlurError(BlurError::InvalidArguments));
        }

        let byte_slice = unsafe {
            std::slice::from_raw_parts_mut(pixels.as_mut_ptr() as *mut u8, pixels.len() * 4)
        };

        let mut dst_image = libblur::BlurImageMut::borrow(
            byte_slice,
            width as u32,
            height as u32,
            libblur::FastBlurChannels::Channels4,
        );

        libblur::fast_gaussian_next(
            &mut dst_image,
            libblur::AnisotropicRadius::new(radius),
            libblur::ThreadingPolicy::Adaptive,
            libblur::EdgeMode2D::new(libblur::EdgeMode::Clamp),
        )?;
        Ok(())
    }
}
