use crate::renderer::types::GlTexture;
use flor_base::graphics::types::Svg;
use lru::LruCache;
use parking_lot::Mutex;
use std::sync::Arc;
use usvg::Tree;

/// OpenGL SVG 资源。
#[derive(Debug, Clone)]
pub struct GlSvg {
    pub tree: Arc<Tree>,
    pub texture: Arc<Mutex<LruCache<(u32, u32), GlTexture>>>,
}

impl Svg for GlSvg {}
