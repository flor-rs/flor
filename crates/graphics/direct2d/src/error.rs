use thiserror::Error;

#[derive(Error, Debug)]
pub enum D2DError {
    #[cfg(feature = "memory-font")]
    #[error(transparent)]
    RegisterFont(#[from] flor_base::graphics::RegisterFontError),
    #[error("window core error: `{0}`")]
    WindowCore(#[from] windows::core::Error),
    #[error("renderer error: `{0}`")]
    RendererBaseError(#[from] flor_base::graphics::Error),
}
