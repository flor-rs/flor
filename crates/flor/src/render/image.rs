#[cfg(feature = "tiny-skia")]
use crate::graphics_cpu::types::TinySkiaImage;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::types::GlImage;
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DImage;
use flor_base::graphics::types::Image;

#[derive(Debug, Clone)]
pub enum FlorImage {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DImage,
        #[cfg(feature = "opengl")] GlImage,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaImage),
}

impl Image for FlorImage {
    fn frame_count(&self) -> usize {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorImage::GPU(handle) => handle.frame_count(),
            #[cfg(feature = "cpu-render-backend")]
            FlorImage::CPU(handle) => handle.frame_count(),
        }
    }

    fn delays(&self) -> &[u16] {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorImage::GPU(handle) => handle.delays(),
            #[cfg(feature = "cpu-render-backend")]
            FlorImage::CPU(handle) => handle.delays(),
        }
    }

    fn total_delays(&self) -> u128 {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorImage::GPU(handle) => handle.total_delays(),
            #[cfg(feature = "cpu-render-backend")]
            FlorImage::CPU(handle) => handle.total_delays(),
        }
    }

    fn get_size(&self) -> (u32, u32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorImage::GPU(handle) => handle.get_size(),
            #[cfg(feature = "cpu-render-backend")]
            FlorImage::CPU(handle) => handle.get_size(),
        }
    }

    fn get_width(&self) -> u32 {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorImage::GPU(handle) => handle.get_width(),
            #[cfg(feature = "cpu-render-backend")]
            FlorImage::CPU(handle) => handle.get_width(),
        }
    }

    fn get_height(&self) -> u32 {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorImage::GPU(handle) => handle.get_height(),
            #[cfg(feature = "cpu-render-backend")]
            FlorImage::CPU(handle) => handle.get_height(),
        }
    }
}
