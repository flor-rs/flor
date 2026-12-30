#[cfg(feature = "svg")]
use crate::render::FlorSvg;
use crate::render::{FlorImage, FlorRendererError};

pub trait LoadRenderResource {
    fn load_image(&self, image: &[u8]) -> Result<FlorImage, FlorRendererError>;
    fn load_raw_image(
        &self,
        raw_bytes: &Vec<Vec<u8>>,
        width: u32,
        height: u32,
        delays: Vec<u16>,
    ) -> Result<FlorImage, FlorRendererError>;
    #[cfg(feature = "svg")]
    fn load_svg(&self, svg: &[u8]) -> Result<FlorSvg, FlorRendererError>;
}
