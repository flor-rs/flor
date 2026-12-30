use flor_base::graphics::types::Svg;
use parking_lot::Mutex;
use std::sync::Arc;
use windows::Win32::Graphics::Direct2D::{ID2D1CommandList, ID2D1Effect, ID2D1SvgDocument};

#[derive(Debug)]
pub(crate) struct D2DSvgShadow {
    pub command_list: ID2D1CommandList,
    pub shadow_effect: ID2D1Effect,
    pub last_blur_radius: f32,
}

#[derive(Debug, Clone)]
pub struct D2DSvg {
    raw: ID2D1SvgDocument,
    pub(crate) shadow_cache: Arc<Mutex<Option<D2DSvgShadow>>>,
}

impl Svg for D2DSvg {}

impl D2DSvg {
    pub fn new(raw: ID2D1SvgDocument) -> Self {
        Self {
            raw,
            shadow_cache: Arc::new(Mutex::new(None)),
        }
    }

    pub fn raw(&self) -> &ID2D1SvgDocument {
        &self.raw
    }
}
