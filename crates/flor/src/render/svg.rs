#[cfg(feature = "tiny-skia")]
use crate::graphics_cpu::types::TinySkiaSvg;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::types::GlSvg;
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DSvg;
use flor_base::graphics::types::Svg;

#[derive(Debug, Clone)]
pub enum FlorSvg {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DSvg,
        #[cfg(feature = "opengl")] GlSvg,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaSvg),
}

impl Svg for FlorSvg {}
