use flor_base::graphics::types::Svg;
use slotmap::new_key_type;

#[derive(Clone)]
pub struct SvgCache {
    pub svg_pixmap: Option<(tiny_skia::Pixmap, (f32, f32))>, // (Pixmap, (scale_x, scale_y))
    pub shadow_pixmap: Option<(tiny_skia::Pixmap, (f32, f32), f32)>, // (Pixmap, (scale_x, scale_y), blur_radius)
}

#[derive(Clone)]
pub struct TinySkiaSvg {
    pub width: u32,
    pub height: u32,
    pub tree: std::sync::Arc<usvg::Tree>,
    pub cache: std::sync::Arc<parking_lot::RwLock<SvgCache>>,
}

impl std::fmt::Debug for TinySkiaSvg {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("TinySkiaSvgHandle")
            .field("width", &self.width)
            .field("height", &self.height)
            .finish()
    }
}

impl Svg for TinySkiaSvg {}

new_key_type! {
    pub struct SvgSlotId;
}
