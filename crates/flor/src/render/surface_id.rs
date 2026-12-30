#[cfg(feature = "tiny-skia")]
use crate::graphics_cpu::types::TinySkiaSurfaceId;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::types::GlSurfaceId;
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DSurfaceId;
use flor_base::graphics::types::SurfaceId;

#[derive(Debug, Clone)]
pub enum FlorSurfaceId {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DSurfaceId,
        #[cfg(feature = "opengl")] GlSurfaceId,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaSurfaceId),
}
impl SurfaceId for FlorSurfaceId {}
