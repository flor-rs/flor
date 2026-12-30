#[derive(thiserror::Error, Debug)]
pub enum FlorRendererError {
    #[cfg(all(
        feature = "memory-font",
        any(feature = "opengl", feature = "tiny-skia")
    ))]
    #[error(transparent)]
    RegisterFont(#[from] base::graphics::RegisterFontError),
    #[cfg(feature = "direct2d")]
    #[error("D2D renderer backend error: `{0}`")]
    D2D(#[from] crate::graphics_gpu::error::D2DError),
    #[cfg(feature = "opengl")]
    #[error("GL renderer backend error: `{0}`")]
    Gl(#[from] crate::graphics_gpu::error::GlError),
    #[cfg(feature = "tiny-skia")]
    #[error("TinySkia renderer backend error: `{0}`")]
    TinySkia(#[from] crate::graphics_cpu::error::TinySkiaError),
    #[error("not found render instance")]
    RenderNotFound,
    #[error("Resource origin mismatch: Expected resources from current backend, found from different backend")]
    ResourceMismatch,
    #[error("Text chunks have overlapping ranges")]
    OverlappingTextChunks,
}

/// 布局层以 `Infallible` 表示永不失败，因此不存在需要转换的错误值。
impl From<std::convert::Infallible> for FlorRendererError {
    fn from(never: std::convert::Infallible) -> Self {
        match never {}
    }
}
