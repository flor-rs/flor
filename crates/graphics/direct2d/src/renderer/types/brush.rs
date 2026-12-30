use flor_base::graphics::types::Brush;
use windows::Win32::Graphics::Direct2D::ID2D1Brush;

#[derive(Debug, Clone)]
pub struct D2DBrush {
    raw: ID2D1Brush,
}
impl Brush for D2DBrush {}

impl D2DBrush {
    pub fn new(raw: ID2D1Brush) -> Self {
        Self { raw }
    }

    pub fn raw(&self) -> &ID2D1Brush {
        &self.raw
    }
}
