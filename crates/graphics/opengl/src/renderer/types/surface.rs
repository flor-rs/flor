use crate::renderer::types::GlTexture;
use flor_base::graphics::types::SurfaceId;
use glow::HasContext;
use std::sync::Arc;

#[derive(Debug, Clone)]
pub struct GlSurfaceId {
    pub texture: Arc<GlTexture>,
    pub width: u32,
    pub height: u32,
    pub fbo: Arc<glow::Framebuffer>,
    pub rbo: Option<Arc<glow::Renderbuffer>>,
}

impl Drop for GlSurfaceId {
    fn drop(&mut self) {
        let gl = &self.texture.gl_context;

        unsafe {
            // 先释放帧缓冲，解除附件引用。
            gl.delete_framebuffer(*self.fbo);

            if let Some(rbo) = self.rbo.take() {
                gl.delete_renderbuffer(*rbo);
            }
        }

        // GlTexture 随后自动释放。
    }
}

impl SurfaceId for GlSurfaceId {}
