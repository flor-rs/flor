use crate::renderer::context::GlContext;
use crate::renderer::types::GlTextures;
use flor_base::graphics::types::Image;
use image::codecs::gif::GifDecoder;
use image::codecs::webp::WebPDecoder;
use image::{AnimationDecoder, Frame, ImageFormat, ImageResult};
use std::io::{BufReader, Cursor};
use std::sync::Arc;

/// OpenGL 图片资源，支持静态图片及多帧动画图片。
#[derive(Debug, Clone)]
pub struct GlImage {
    pub id: u64,
    pub width: u32,
    pub height: u32,
    pub delays: Vec<u16>,
    pub total_delays: u128,

    /// 解码后的 RGBA 像素数据。
    pub frames: Arc<Vec<Vec<u8>>>,

    /// GPU 纹理资源，按需创建并在多个句柄间共享。
    pub textures: Arc<GlTextures>,
}

impl Image for GlImage {
    #[inline]
    fn frame_count(&self) -> usize {
        self.frames.len()
    }

    #[inline]
    fn delays(&self) -> &[u16] {
        &self.delays
    }

    #[inline]
    fn total_delays(&self) -> u128 {
        self.total_delays
    }

    #[inline]
    fn get_size(&self) -> (u32, u32) {
        (self.width, self.height)
    }

    #[inline]
    fn get_width(&self) -> u32 {
        self.width
    }

    #[inline]
    fn get_height(&self) -> u32 {
        self.height
    }
}

impl GlImage {
    /// 从编码后的图片数据创建图片资源。
    pub fn new(id: u64, bytes: &[u8], gl_context: Arc<GlContext>) -> ImageResult<Self> {
        let format = image::guess_format(bytes)?;

        match format {
            ImageFormat::Gif => {
                let decoder = GifDecoder::new(BufReader::new(Cursor::new(bytes)))?;

                return Self::build_handle(id, decoder.into_frames().collect_frames()?, gl_context);
            }

            ImageFormat::WebP => {
                let decoder = WebPDecoder::new(BufReader::new(Cursor::new(bytes)))?;

                if decoder.has_animation() {
                    return Self::build_handle(
                        id,
                        decoder.into_frames().collect_frames()?,
                        gl_context,
                    );
                }
            }

            _ => {}
        }

        // 静态图片统一解码为 RGBA8。
        let img = image::load_from_memory_with_format(bytes, format)?.into_rgba8();

        Ok(Self {
            id,
            width: img.width(),
            height: img.height(),
            delays: Vec::new(),
            total_delays: 0,
            frames: Arc::new(vec![img.into_raw()]),
            textures: Arc::new(GlTextures::new(gl_context)),
        })
    }

    /// 根据解码后的动画帧构建图片资源。
    fn build_handle(
        id: u64,
        collect_frames: Vec<Frame>,
        gl_context: Arc<GlContext>,
    ) -> ImageResult<Self> {
        let frame_count = collect_frames.len();

        let mut delays = Vec::with_capacity(frame_count);
        let mut frames = Vec::with_capacity(frame_count);

        let mut width = 0;
        let mut height = 0;
        let mut total_delays = 0u128;

        for (i, frame) in collect_frames.into_iter().enumerate() {
            // 使用首帧尺寸作为动画图片尺寸。
            if i == 0 {
                width = frame.buffer().width();
                height = frame.buffer().height();
            }

            // 将帧延迟转换为整数毫秒。
            let (numer, denom) = frame.delay().numer_denom_ms();

            let delay = if denom == 0 {
                0
            } else {
                (numer / denom).min(u16::MAX as u32) as u16
            };

            delays.push(delay);
            total_delays += u128::from(delay);

            // 直接取得像素缓冲的所有权，避免复制。
            frames.push(frame.into_buffer().into_raw());
        }

        Ok(Self {
            id,
            width,
            height,
            delays,
            total_delays,
            frames: Arc::new(frames),
            textures: Arc::new(GlTextures::new(gl_context)),
        })
    }
}
