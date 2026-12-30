use crate::renderer::context::GlContext;
use glow::{HasContext, NativeTexture};
use parking_lot::Mutex;
use std::ops::Deref;
use std::sync::Arc;

#[derive(Debug)]
pub struct GlTexture {
    pub gl_context: Arc<GlContext>,
    pub texture: NativeTexture,
}

impl Deref for GlTexture {
    type Target = NativeTexture;

    fn deref(&self) -> &Self::Target {
        &self.texture
    }
}

impl Drop for GlTexture {
    fn drop(&mut self) {
        use glow::HasContext;
        unsafe {
            self.gl_context.delete_texture(self.texture);
        }
    }
}

#[derive(Debug)]
pub struct GlTextures {
    pub gl_context: Arc<GlContext>,
    pub textures: Mutex<Vec<NativeTexture>>,
}

impl GlTextures {
    pub fn new(gl_context: Arc<GlContext>) -> Self {
        Self {
            gl_context,
            textures: Mutex::new(Vec::new()),
        }
    }
}

impl Deref for GlTextures {
    type Target = Mutex<Vec<NativeTexture>>;

    fn deref(&self) -> &Self::Target {
        &self.textures
    }
}

impl Drop for GlTextures {
    fn drop(&mut self) {
        let mut textures = self.textures.lock();
        for &tex in textures.iter() {
            unsafe {
                use glow::HasContext;
                self.gl_context.delete_texture(tex);
            }
        }
        textures.clear();
    }
}
