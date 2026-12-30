#[cfg(feature = "tiny-skia")]
use crate::graphics_cpu::types::TinySkiaBrush;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::types::GlBrush;
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DBrush;
use base::graphics::types::Brush;

#[derive(Debug, Clone)]
pub enum FlorBrush {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DBrush,
        #[cfg(feature = "opengl")] GlBrush,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaBrush),
}

impl Brush for FlorBrush {}
