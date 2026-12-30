use crate::error::GlError;
use flor_base::graphics::parley::{GlyphSynthesis, ParleyTextLayout};
use flor_base::graphics::{
    Gradient, ImageDrawOptions, LayoutText, ParagraphAlignment, Path, PathDrawOptions, Render,
    RenderContext, ScaleMode, Shadow, SurfaceDrawOptions, TextDrawOptions,
};
use flor_base::types::{Color, Rect, Transform2D};
use glow::{HasContext, NativeTexture, PixelUnpackData, Texture};
use lru::LruCache;
use parking_lot::Mutex;
use parley::{FontData, PositionedLayoutItem, Run};
use rustc_hash::{FxBuildHasher, FxHashMap, FxHashSet};
use std::num::{NonZeroU32, NonZeroUsize};
use std::slice;
use std::sync::Arc;
use swash::scale::image::Content as SwashContent;
use swash::scale::{ScaleContext, Source as SwashSource, StrikeWith};
use swash::zeno::Format as ZenoFormat;
use swash::FontRef as SwashFontRef;
use windows::Win32::Foundation::HWND;

use crate::display_context::{DisplayContext, NativeDisplayContext};
use crate::shader::builtin::{
    BLUR_FRAGMENT_SHADER, COLOR_FRAGMENT_SHADER, COLOR_VERTEX_SHADER, TEXTURE_FRAGMENT_SHADER,
    TEXTURE_VERTEX_SHADER, TEXT_FRAGMENT_SHADER,
};
use crate::shader::tessellator::{Tessellator, Vertex};
use crate::shader::ShaderProgram;

#[cfg(feature = "svg")]
use {crate::renderer::types::GlSvg, flor_base::graphics::SvgDrawOptions};

mod config;
use crate::renderer::context::GlContext;
use crate::renderer::types::{
    GlBrush, GlFont, GlGradientData, GlImage, GlSurfaceId, GlTextFormat, GlTexture, GlTextures,
};
pub use config::*;

pub mod context;
pub mod types;

macro_rules! time_it {
    ($name:literal) => {
        let _timer = crate::renderer::utils::Timer::new($name);
    };
}

pub struct GlRenderer {
    display_context: NativeDisplayContext,
    pub gl_context: Arc<GlContext>,

    pub dpi_scale: (f32, f32),
    pub window_size: (u32, u32),

    pub proj_transform: Transform2D,
    pub transform_stack: Vec<Transform2D>,

    // swash 缩放器 / 已上传 GPU 的字形纹理缓存
    swash_scale_context: ScaleContext,
    /// 已上传 GPU 的字形纹理缓存。无固定容量：帧末按活跃工作集自适应调整保留量，
    /// 从 LRU 尾部逐条淘汰并释放对应纹理。
    swash_glyph_cache: LruCache<SwashGlyphKey, (glow::Texture, GlyphPlacement), FxBuildHasher>,
    /// 本帧实际用到的字形键，用于估算活跃工作集
    frame_glyph_keys: FxHashSet<SwashGlyphKey>,
    /// 活跃工作集的平滑估计：扩容立即、缩容缓慢
    glyph_workset: f32,

    pub text_program: ShaderProgram,
    pub texture_program: ShaderProgram,
    pub color_program: ShaderProgram,
    pub blur_program: ShaderProgram,
    pub text_vao: glow::VertexArray,
    pub text_vbo: glow::Buffer,
    pub color_vao: glow::VertexArray,
    pub color_vbo: glow::Buffer,
    pub tessellator: Tessellator,

    pub wait_v_sync: bool,

    pub msaa_fbo: Option<glow::Framebuffer>,
    pub msaa_color: Option<glow::Renderbuffer>,
    pub msaa_depth_stencil: Option<glow::Renderbuffer>,

    pub image_texture_cache: FxHashMap<(u64, usize), glow::Texture>,
    pub next_image_id: u64,
    pub current_surface: Option<GlSurfaceId>,
    pub clip_stack_depth: u32,
    /// 每层 clip 的矩形交集（屏幕逻辑坐标），用于文本绘制时提前剔除视口外的行。
    /// 与 clip_stack_depth 一一对应；不可裁剪的层用全无限矩形占位。
    pub clip_rect_stack: Vec<(f32, f32, f32, f32)>,
    pub saved_clip_rect_stack: Vec<(f32, f32, f32, f32)>,
    /// suspend_clip 期间 stencil 被禁用，文本裁剪也必须一并禁用。
    pub clip_suspended: bool,
    pub saved_transform_stack: Vec<Transform2D>,
    pub saved_clip_stack_depth: u32,
}

impl std::fmt::Debug for GlRenderer {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GlRenderer")
            .field("dpi_scale", &self.dpi_scale)
            .field("transform_stack", &self.transform_stack)
            .finish()
    }
}

/// 字形纹理缓存键，与 `ScaleContext::builder_with_id` 的稳定字体 id 保持一致。
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
struct SwashGlyphKey {
    font: [u64; 2],
    glyph_id: u16,
    ppem: u32,
    coords_hash: u64,
    synthesis: GlyphSynthesis,
}

const GLYPH_PPEM_QUANTIZATION: f32 = 64.0;
const GLYPH_MAX_PPEM: f32 = 1024.0;

impl SwashGlyphKey {
    fn for_run(run: &Run<'_, GlBrush>, raster_scale: f32) -> Self {
        let font = run.font();
        Self {
            font: [font.data.id(), font.index as u64],
            glyph_id: 0,
            ppem: (run.font_size() * raster_scale * GLYPH_PPEM_QUANTIZATION)
                .round()
                .max(1.0) as u32,
            coords_hash: hash_coords(run.normalized_coords()),
            synthesis: run.synthesis().into(),
        }
    }

    fn pixels_per_em(self) -> f32 {
        self.ppem as f32 / GLYPH_PPEM_QUANTIZATION
    }

    fn rasterize(
        self,
        context: &mut ScaleContext,
        font_data: &FontData,
        coords: &[i16],
    ) -> Option<swash::scale::image::Image> {
        let font_ref = SwashFontRef::from_index(font_data.data.data(), font_data.index as usize)?;
        let ppem = self.pixels_per_em();
        let mut builder = context
            .builder_with_id(font_ref, self.font)
            .size(ppem)
            .hint(true);
        if !coords.is_empty() {
            builder = builder.normalized_coords(coords.iter().copied());
        }
        let mut scaler = builder.build();
        let sources = [
            SwashSource::ColorOutline(0),
            SwashSource::ColorBitmap(StrikeWith::BestFit),
            SwashSource::Outline,
        ];
        let mut render = swash::scale::Render::new(&sources);
        render.format(ZenoFormat::Alpha);
        self.synthesis.apply(&mut render, ppem);
        render.render(&mut scaler, self.glyph_id)
    }
}

#[cfg(all(test, target_os = "windows"))]
mod glyph_tests {
    use super::*;
    use flor_base::graphics::{Font, FontStyle, FontWeight};

    #[test]
    fn font_style_row_uses_distinct_synthesized_glyphs() {
        let mut context = ScaleContext::new();
        let mut rasterize = |style, weight| {
            let font = GlFont::create("Microsoft YaHei")
                .with_size(20.0)
                .with_style(style)
                .with_weight(weight);
            let mut text = ParleyTextLayout::<GlBrush>::borrowed(
                "Sample Text",
                Rect::new(0.0, 0.0, 200.0, 100.0),
            );
            text.set_font(&font);
            let layout = text.layout();
            let run = layout.get(0).unwrap().runs().next().unwrap();
            let mut key = SwashGlyphKey::for_run(&run, 1.0);
            let glyph = run.clusters().next().unwrap().glyphs().next().unwrap();
            key.glyph_id = u16::try_from(glyph.id).unwrap();
            let image = key
                .rasterize(&mut context, run.font(), run.normalized_coords())
                .unwrap();
            (key, image.data)
        };
        let (normal, pixels) = rasterize(FontStyle::Normal, FontWeight::NORMAL);
        for style in [FontStyle::Italic, FontStyle::Oblique(None)] {
            let (slanted, mask) = rasterize(style, FontWeight::NORMAL);
            assert_eq!(slanted.font, normal.font);
            assert_eq!(slanted.glyph_id, normal.glyph_id);
            assert_ne!(slanted, normal);
            assert_ne!(mask, pixels);
        }
        let (heavy, mask) = rasterize(FontStyle::Normal, FontWeight::EXTRA_BLACK);
        let (bold, bold_mask) = rasterize(FontStyle::Normal, FontWeight::BOLD);
        assert_ne!(heavy, bold);
        assert_ne!(mask, bold_mask);
    }
}

#[derive(Clone, Copy)]
struct GlyphPlacement {
    left: i32,
    top: i32,
    width: u32,
    height: u32,
}

/// 保留容量相对活跃工作集的余量系数，给滚动、换行、字号抖动留空间
const GLYPH_CACHE_WORKSET_FACTOR: f32 = 1.5;
/// 工作集缩容的平滑系数（越大收缩越慢），避免偶尔一帧空闲就清掉热字形
const GLYPH_CACHE_DECAY: f32 = 0.9;
/// 保留容量下限，避免窗口刚创建或空文本时缓存被压到 0
const GLYPH_CACHE_MIN_CAPACITY: usize = 256;

/// FNV-1a：把可变字体归一化坐标折叠进字形缓存键
fn hash_coords(coords: &[i16]) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for &coord in coords {
        hash ^= coord as u16 as u64;
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

#[inline]
fn compose_transform(stack: &[Transform2D], local: Option<&Transform2D>) -> Transform2D {
    let parent = stack.last().copied().unwrap_or(Transform2D::IDENTITY);
    // Transform2D 使用行向量，局部变换先执行，外层滚动偏移最后应用。
    local.map_or(parent, |local| local.multiply(&parent))
}

#[cfg(test)]
#[test]
fn local_transform_preserves_scrolled_center() {
    let scroll = Transform2D::translation(-40.0, -800.0);
    let center = (620.0, 1100.0);
    for local in [
        Transform2D::scale_at(1.2, 1.2, center.0, center.1),
        Transform2D::rotate_at_degrees(-15.0, center.0, center.1),
    ] {
        let combined = compose_transform(&[scroll], Some(&local));
        let (x, y) = combined.transform_point(center.0, center.1);
        assert!((x - 580.0).abs() < 0.001 && (y - 300.0).abs() < 0.001);
    }
}

impl Render for GlRenderer {
    #[cfg(target_os = "windows")]
    type HWND = HWND;
    type Render = GlRenderer;
    type Config = GlConfig;

    fn create(
        hwnd: impl Into<Self::HWND>,
        width: u32,
        height: u32,
        wait_v_sync: bool,
        config: Self::Config,
    ) -> Result<Self::Render, Self::Error> {
        let display_context = NativeDisplayContext::create(hwnd.into(), config)?;
        let gl_context = Arc::new(GlContext::from_context(display_context.get_gl_context()));
        unsafe {
            display_context.set_v_sync(wait_v_sync);
            gl_context.viewport(0, 0, width as i32, height as i32);

            gl_context.enable(glow::BLEND);
            gl_context.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
        }

        let text_program =
            ShaderProgram::new(&gl_context, TEXTURE_VERTEX_SHADER, TEXT_FRAGMENT_SHADER)?;

        let texture_program =
            ShaderProgram::new(&gl_context, TEXTURE_VERTEX_SHADER, TEXTURE_FRAGMENT_SHADER)?;

        let text_vao = unsafe { gl_context.create_vertex_array()? };
        let text_vbo = unsafe { gl_context.create_buffer()? };

        let color_program =
            ShaderProgram::new(&gl_context, COLOR_VERTEX_SHADER, COLOR_FRAGMENT_SHADER)?;

        let blur_program =
            ShaderProgram::new(&gl_context, COLOR_VERTEX_SHADER, BLUR_FRAGMENT_SHADER)?;

        let color_vao = unsafe { gl_context.create_vertex_array()? };
        let color_vbo = unsafe { gl_context.create_buffer()? };

        unsafe {
            gl_context.bind_vertex_array(Some(text_vao));
            gl_context.bind_buffer(glow::ARRAY_BUFFER, Some(text_vbo));
            let stride = 4 * size_of::<f32>() as i32;
            gl_context.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, stride, 0);
            gl_context.enable_vertex_attrib_array(0);
            gl_context.vertex_attrib_pointer_f32(
                1,
                2,
                glow::FLOAT,
                false,
                stride,
                2 * size_of::<f32>() as i32,
            );
            gl_context.enable_vertex_attrib_array(1);
            gl_context.bind_vertex_array(None);

            gl_context.bind_vertex_array(Some(color_vao));
            gl_context.bind_buffer(glow::ARRAY_BUFFER, Some(color_vbo));
            let stride = size_of::<Vertex>() as i32;
            gl_context.vertex_attrib_pointer_f32(0, 2, glow::FLOAT, false, stride, 0);
            gl_context.enable_vertex_attrib_array(0);
            gl_context.bind_vertex_array(None);
        }

        let proj_transform = Transform2D::ortho(width as f32, height as f32);

        let mut renderer = GlRenderer {
            display_context,
            gl_context,
            dpi_scale: (1.0, 1.0),
            window_size: (width, height),
            proj_transform,
            transform_stack: vec![],
            swash_scale_context: ScaleContext::new(),
            swash_glyph_cache: LruCache::unbounded_with_hasher(FxBuildHasher),
            frame_glyph_keys: FxHashSet::default(),
            glyph_workset: 0.0,
            text_program,
            texture_program,
            color_program,
            blur_program,
            text_vao,
            text_vbo,
            color_vao,
            color_vbo,
            tessellator: Tessellator::new(),
            wait_v_sync,

            msaa_fbo: None,
            msaa_color: None,
            msaa_depth_stencil: None,

            image_texture_cache: FxHashMap::default(),
            next_image_id: 1,
            current_surface: None,
            clip_stack_depth: 0,
            clip_rect_stack: vec![],
            saved_clip_rect_stack: vec![],
            clip_suspended: false,
            saved_transform_stack: vec![],
            saved_clip_stack_depth: 0,
        };

        let _ = renderer.update_window_size(width, height);

        Ok(renderer)
    }
}

impl GlRenderer {
    /// 按 swash 缓存键光栅化字形并把 alpha 遮罩上传成 GPU 纹理。
    fn swash_glyph_texture(
        &mut self,
        font_data: &FontData,
        key: SwashGlyphKey,
        coords: &[i16],
    ) -> Result<Option<(glow::Texture, GlyphPlacement)>, GlError> {
        self.frame_glyph_keys.insert(key);
        if let Some(entry) = self.swash_glyph_cache.get(&key) {
            return Ok(Some(*entry));
        }

        let Some(image) = key.rasterize(&mut self.swash_scale_context, font_data, coords) else {
            return Ok(None);
        };

        let (w, h) = (image.placement.width, image.placement.height);
        if w == 0 || h == 0 {
            return Ok(None);
        }
        let mut rgba_data = Vec::with_capacity((w * h * 4) as usize);
        match image.content {
            SwashContent::Mask => {
                for &a in &image.data {
                    rgba_data.extend_from_slice(&[255, 255, 255, a]);
                }
            }
            SwashContent::SubpixelMask => {
                for chunk in image.data.chunks_exact(4) {
                    let a = ((chunk[0] as u32 + chunk[1] as u32 + chunk[2] as u32) / 3) as u8;
                    rgba_data.extend_from_slice(&[255, 255, 255, a]);
                }
            }
            SwashContent::Color => rgba_data.extend_from_slice(&image.data),
        }

        let texture = self.gl_context.create_texture_tex_image_2d(
            w as i32,
            h as i32,
            PixelUnpackData::Slice(Some(&rgba_data[..])),
        )?;
        let placement = GlyphPlacement {
            left: image.placement.left,
            top: image.placement.top,
            width: w,
            height: h,
        };
        self.swash_glyph_cache.put(key, (texture, placement));
        Ok(Some((texture, placement)))
    }
}

impl RenderContext for GlRenderer {
    type Error = GlError;
    type Image = GlImage;
    type SurfaceId = GlSurfaceId;
    type Brush = GlBrush;
    #[cfg(feature = "svg")]
    type Svg = GlSvg;
    type Font = GlFont;
    type TextFormat = GlTextFormat;
    type LayoutText<'a> = ParleyTextLayout<'a, GlBrush>;

    fn begin(&mut self) -> Result<(), Self::Error> {
        time_it!("begin");
        Ok(())
    }

    fn end(&mut self) -> Result<(), Self::Error> {
        time_it!("end");
        // 帧末结算字形缓存：容量随活跃工作集自适应，扩容立即、缩容平滑。
        // 本帧用过的键在 swash_glyph_texture 里都经过 LruCache::get 提到最前，
        // 因此从尾部逐条淘汰不会误伤热字形；淘汰时同步释放 GPU 纹理。
        let active = self.frame_glyph_keys.len() as f32;
        self.glyph_workset = if active > self.glyph_workset {
            active
        } else {
            self.glyph_workset * GLYPH_CACHE_DECAY + active * (1.0 - GLYPH_CACHE_DECAY)
        };
        let capacity = ((self.glyph_workset * GLYPH_CACHE_WORKSET_FACTOR).ceil() as usize)
            .max(GLYPH_CACHE_MIN_CAPACITY);
        while self.swash_glyph_cache.len() > capacity {
            let Some((_, (texture, _))) = self.swash_glyph_cache.pop_lru() else {
                break;
            };
            unsafe {
                self.gl_context.delete_texture(texture);
            }
        }
        self.frame_glyph_keys.clear();

        let gl = &self.gl_context;
        unsafe {
            let (dpi_x, dpi_y) = self.dpi_scale;
            let phys_w = (self.window_size.0 as f32 * dpi_x).ceil() as i32;
            let phys_h = (self.window_size.1 as f32 * dpi_y).ceil() as i32;

            if phys_w > 0 && phys_h > 0 && self.msaa_fbo.is_some() {
                // 1. Resolve MSAA directly to screen
                gl.bind_framebuffer(glow::READ_FRAMEBUFFER, self.msaa_fbo);
                gl.bind_framebuffer(glow::DRAW_FRAMEBUFFER, None);
                gl.blit_framebuffer(
                    0,
                    0,
                    phys_w,
                    phys_h,
                    0,
                    0,
                    phys_w,
                    phys_h,
                    glow::COLOR_BUFFER_BIT,
                    glow::NEAREST,
                );
            }
        }
        self.display_context.present();
        Ok(())
    }

    fn clear(&mut self, color: Color) -> Result<(), Self::Error> {
        time_it!("clear");
        unsafe {
            // Ensure we are targeting the msaa_fbo if no surface is bound
            if self.current_surface.is_none() {
                self.gl_context
                    .bind_framebuffer(glow::FRAMEBUFFER, self.msaa_fbo);
            }
            self.gl_context.clear_color(
                color.r as f32 / 255.0,
                color.g as f32 / 255.0,
                color.b as f32 / 255.0,
                color.a as f32 / 255.0,
            );
            self.gl_context.clear_stencil(0);
            self.gl_context
                .clear(glow::COLOR_BUFFER_BIT | glow::STENCIL_BUFFER_BIT);
        }
        Ok(())
    }

    fn test(&mut self) -> Result<(), Self::Error> {
        Ok(())
    }

    fn update_window_size(&mut self, width: u32, height: u32) -> Result<(), Self::Error> {
        time_it!("update_window_size");
        self.window_size = (width, height);
        unsafe {
            let gl = &self.gl_context;
            let proj_transform = Transform2D::ortho(width as f32, height as f32);
            self.proj_transform = proj_transform;

            let (dpi_x, dpi_y) = self.dpi_scale;
            let phys_w = (width as f32 * dpi_x).ceil() as i32;
            let phys_h = (height as f32 * dpi_y).ceil() as i32;

            gl.viewport(0, 0, phys_w, phys_h);

            if let Some(fbo) = self.msaa_fbo.take() {
                gl.delete_framebuffer(fbo);
            }
            if let Some(rbo) = self.msaa_color.take() {
                gl.delete_renderbuffer(rbo);
            }
            if let Some(rbo) = self.msaa_depth_stencil.take() {
                gl.delete_renderbuffer(rbo);
            }

            if phys_w > 0 && phys_h > 0 {
                let samples = 4;

                let msaa_fbo = gl.create_framebuffer()?;
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(msaa_fbo));

                let msaa_color = gl.create_renderbuffer()?;
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(msaa_color));
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    samples,
                    glow::RGBA8,
                    phys_w,
                    phys_h,
                );
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::COLOR_ATTACHMENT0,
                    glow::RENDERBUFFER,
                    Some(msaa_color),
                );

                let msaa_depth_stencil = gl.create_renderbuffer()?;
                gl.bind_renderbuffer(glow::RENDERBUFFER, Some(msaa_depth_stencil));
                gl.renderbuffer_storage_multisample(
                    glow::RENDERBUFFER,
                    samples,
                    glow::DEPTH24_STENCIL8,
                    phys_w,
                    phys_h,
                );
                gl.framebuffer_renderbuffer(
                    glow::FRAMEBUFFER,
                    glow::DEPTH_STENCIL_ATTACHMENT,
                    glow::RENDERBUFFER,
                    Some(msaa_depth_stencil),
                );

                if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                    log::warn!("MSAA Framebuffer is not complete!");
                }

                self.msaa_fbo = Some(msaa_fbo);
                self.msaa_color = Some(msaa_color);
                self.msaa_depth_stencil = Some(msaa_depth_stencil);

                gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            }
        }
        Ok(())
    }

    fn set_scale_factor(&mut self, dpi_x: f32, dpi_y: f32) -> Result<(), Self::Error> {
        self.dpi_scale = (dpi_x, dpi_y);
        let (w, h) = self.window_size;
        self.update_window_size(w, h)?;
        Ok(())
    }

    fn create_surface(&mut self, width: u32, height: u32) -> Result<Self::SurfaceId, Self::Error> {
        let (dpi_x, dpi_y) = self.dpi_scale;
        let physical_w = (width as f32 * dpi_x).ceil() as i32;
        let physical_h = (height as f32 * dpi_y).ceil() as i32;

        unsafe {
            let gl = &self.gl_context;

            let texture = gl.create_texture_tex_image_2d(
                physical_w,
                physical_h,
                PixelUnpackData::Slice(None),
            )?;

            let fbo = gl.create_framebuffer()?;
            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(texture),
                0,
            );

            let rbo = gl.create_renderbuffer()?;
            gl.bind_renderbuffer(glow::RENDERBUFFER, Some(rbo));
            gl.renderbuffer_storage(
                glow::RENDERBUFFER,
                glow::DEPTH24_STENCIL8,
                physical_w,
                physical_h,
            );
            gl.framebuffer_renderbuffer(
                glow::FRAMEBUFFER,
                glow::DEPTH_STENCIL_ATTACHMENT,
                glow::RENDERBUFFER,
                Some(rbo),
            );

            if gl.check_framebuffer_status(glow::FRAMEBUFFER) != glow::FRAMEBUFFER_COMPLETE {
                return Err(GlError::CustomError(
                    "Framebuffer is not complete".to_string(),
                ));
            }

            gl.bind_framebuffer(glow::FRAMEBUFFER, None);
            gl.bind_texture(glow::TEXTURE_2D, None);

            Ok(GlSurfaceId {
                texture: Arc::new(GlTexture {
                    gl_context: self.gl_context.clone(),
                    texture,
                }),
                width,
                height,
                fbo: Arc::new(fbo),
                rbo: Some(Arc::new(rbo)),
            })
        }
    }

    fn set_render_target(&mut self, surface_id: &Self::SurfaceId) -> Result<(), Self::Error> {
        let (dpi_x, dpi_y) = self.dpi_scale;
        let physical_w = (surface_id.width as f32 * dpi_x).ceil() as i32;
        let physical_h = (surface_id.height as f32 * dpi_y).ceil() as i32;

        unsafe {
            self.gl_context
                .bind_framebuffer(glow::FRAMEBUFFER, Some(*surface_id.fbo));
            self.gl_context.viewport(0, 0, physical_w, physical_h);
            self.proj_transform =
                Transform2D::ortho(surface_id.width as f32, surface_id.height as f32);
        }

        self.saved_transform_stack = std::mem::take(&mut self.transform_stack);
        self.saved_clip_stack_depth = self.clip_stack_depth;
        self.saved_clip_rect_stack = std::mem::take(&mut self.clip_rect_stack);
        self.clip_stack_depth = 0;

        self.current_surface = Some(surface_id.clone());
        Ok(())
    }

    fn reset_render_target(&mut self) -> Result<(), Self::Error> {
        let (win_w, win_h) = self.window_size;
        unsafe {
            let (dpi_x, dpi_y) = self.dpi_scale;
            let phys_w = (win_w as f32 * dpi_x).ceil() as i32;
            let phys_h = (win_h as f32 * dpi_y).ceil() as i32;

            self.gl_context
                .bind_framebuffer(glow::FRAMEBUFFER, self.msaa_fbo);
            self.gl_context.viewport(0, 0, phys_w, phys_h);
            self.proj_transform = Transform2D::ortho(win_w as f32, win_h as f32);
        }

        self.transform_stack = std::mem::take(&mut self.saved_transform_stack);
        self.clip_rect_stack = std::mem::take(&mut self.saved_clip_rect_stack);
        self.clip_stack_depth = self.saved_clip_stack_depth;

        unsafe {
            if self.clip_stack_depth == 0 {
                self.gl_context.disable(glow::STENCIL_TEST);
            } else {
                self.gl_context.enable(glow::STENCIL_TEST);
                self.gl_context
                    .stencil_func(glow::LEQUAL, self.clip_stack_depth as i32, 0xFF);
                self.gl_context
                    .stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
            }
        }

        self.current_surface = None;
        Ok(())
    }

    fn create_image_from_bytes(&mut self, bytes: &[u8]) -> Result<Self::Image, Self::Error> {
        time_it!("create_image_from_bytes");
        let id = self.next_image_id;
        self.next_image_id += 1;

        Ok(GlImage::new(id, bytes, self.gl_context.clone())?)
    }

    fn create_image_from_raw_bytes(
        &mut self,
        raw_bytes: &[Vec<u8>],
        width: u32,
        height: u32,
        delays: Vec<u16>,
    ) -> Result<Self::Image, Self::Error> {
        let id = self.next_image_id;
        self.next_image_id += 1;
        let total_delays = delays.iter().map(|&d| d as u128).sum();

        Ok(GlImage {
            id,
            width,
            height,
            delays,
            total_delays,
            frames: Arc::new(raw_bytes.into()),
            textures: Arc::new(GlTextures {
                gl_context: self.gl_context.clone(),
                textures: Mutex::new(Vec::new()),
            }),
        })
    }

    #[cfg(feature = "svg")]
    fn create_svg(&mut self, bytes: &[u8]) -> Result<Self::Svg, Self::Error> {
        time_it!("create_svg");
        let opt = usvg::Options::default();
        let tree = usvg::Tree::from_data(bytes, &opt)
            .map_err(|e| GlError::CustomError(format!("SVG parse error: {:?}", e)))?;

        Ok(GlSvg {
            texture: Arc::new(Mutex::new(LruCache::new(
                const { NonZeroUsize::new(32).unwrap() },
            ))),
            tree: Arc::new(tree),
        })
    }

    fn create_solid_color_brush(&mut self, color: Color) -> Result<Self::Brush, Self::Error> {
        Ok(GlBrush::Solid(color))
    }

    fn create_gradient_brush(&mut self, gradient: &Gradient) -> Result<Self::Brush, Self::Error> {
        Ok(GlBrush::Gradient {
            gradient: gradient.clone(),
        })
    }

    fn draw_image_ex(
        &mut self,
        image: &Self::Image,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&ImageDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_image");
        let local_transform = options.and_then(|o| o.transform.as_ref());

        let target_w = width.unwrap_or(image.width as f32);
        let target_h = height.unwrap_or(image.height as f32);

        if target_w <= 0.0 || target_h <= 0.0 || image.width == 0 || image.height == 0 {
            return Ok(());
        }

        let scale_mode = options
            .and_then(|o| o.scale_mode)
            .unwrap_or(ScaleMode::None);

        let img_w = image.width as f32;
        let img_h = image.height as f32;

        let (draw_x, draw_y, draw_w, draw_h) =
            scale_mode.calc_draw_rect(x, y, target_w, target_h, img_w, img_h);

        let frame_index = options
            .and_then(|o| o.frame_index)
            .unwrap_or(0)
            .min(image.frames.len().saturating_sub(1));

        let texture = {
            let mut cache = image.textures.textures.lock();
            if cache.is_empty() {
                for frame_data in image.frames.iter() {
                    let tex = self.gl_context.create_texture_tex_image_2d(
                        img_w as i32,
                        img_h as i32,
                        PixelUnpackData::Slice(Some(frame_data)),
                    )?;
                    cache.push(tex);
                }
            }
            cache[frame_index]
        };

        let opacity = options.and_then(|o| o.opacity);
        let shadow = options.and_then(|o| o.shadow.as_ref());

        let need_clip = matches!(scale_mode, ScaleMode::Cover);
        if need_clip {
            self.push_clip((x, y, target_w, target_h))?;
        }

        self.draw_texture(
            draw_x,
            draw_y,
            draw_w,
            draw_h,
            texture,
            opacity,
            None,
            local_transform,
            shadow,
        )?;

        if need_clip {
            self.pop_clip(None)?;
        }

        Ok(())
    }

    #[cfg(feature = "svg")]
    fn draw_svg_ex(
        &mut self,
        svg: &Self::Svg,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SvgDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_svg");
        let local_transform = options.and_then(|o| o.transform.as_ref());

        let scale_mode = options
            .and_then(|o| o.scale_mode)
            .unwrap_or(ScaleMode::None);

        // 分辨率无关适配，实际的像素尺寸映射
        let img_w = svg.tree.size().width();
        let img_h = svg.tree.size().height();

        let target_w = width.unwrap_or(img_w);
        let target_h = height.unwrap_or(img_h);

        if target_w <= 0.0 || target_h <= 0.0 || img_w <= 0.0 || img_h <= 0.0 {
            return Ok(());
        }

        let (draw_x, draw_y, draw_w, draw_h) =
            scale_mode.calc_draw_rect(x, y, target_w, target_h, img_w, img_h);

        let physical_w = (draw_w * self.dpi_scale.0).ceil() as u32;
        let physical_h = (draw_h * self.dpi_scale.1).ceil() as u32;

        let texture = {
            let key = (physical_w, physical_h);
            let mut textures = svg.texture.lock();
            if let Some(gl_texture) = textures.get(&key) {
                // 缓存命中，get 会自动更新 LRU 使用顺序。
                gl_texture.texture
            } else {
                // 缓存未命中，重新光栅化 SVG。
                let mut pixmap = resvg::tiny_skia::Pixmap::new(physical_w, physical_h).unwrap();

                let sx = physical_w as f32 / img_w;
                let sy = physical_h as f32 / img_h;

                let transform = resvg::tiny_skia::Transform::from_scale(sx, sy);

                resvg::render(&svg.tree, transform, &mut pixmap.as_mut());

                // 将光栅化结果上传至 GPU。
                let native_texture = self.gl_context.create_texture_tex_image_2d(
                    physical_w as i32,
                    physical_h as i32,
                    PixelUnpackData::Slice(Some(pixmap.data())),
                )?;

                let gl_texture = GlTexture {
                    gl_context: self.gl_context.clone(),
                    texture: native_texture,
                };

                // 插入缓存，如果发生 LRU 淘汰，则释放被淘汰的纹理。
                textures.push(key, gl_texture);

                native_texture
            }
        };

        let opacity = options.and_then(|o| o.opacity);
        let shadow = options.and_then(|o| o.shadow.as_ref());

        let need_clip = matches!(scale_mode, ScaleMode::Cover);
        if need_clip {
            self.push_clip((x, y, target_w, target_h))?;
        }

        self.draw_texture(
            draw_x,
            draw_y,
            draw_w,
            draw_h,
            texture,
            opacity,
            None,
            local_transform,
            shadow,
        )?;

        if need_clip {
            self.pop_clip(None)?;
        }

        Ok(())
    }

    fn draw_surface_ex(
        &mut self,
        surface_id: &Self::SurfaceId,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SurfaceDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_surface");
        let local_transform = options.and_then(|o| o.transform.as_ref());

        let target_w = width.unwrap_or(surface_id.width as f32);
        let target_h = height.unwrap_or(surface_id.height as f32);

        if target_w <= 0.0 || target_h <= 0.0 || surface_id.width == 0 || surface_id.height == 0 {
            return Ok(());
        }

        let scale_mode = options
            .and_then(|o| o.scale_mode)
            .unwrap_or(ScaleMode::None);

        let img_w = surface_id.width as f32;
        let img_h = surface_id.height as f32;

        let (draw_x, draw_y, draw_w, draw_h) =
            scale_mode.calc_draw_rect(x, y, target_w, target_h, img_w, img_h);

        let opacity = options.and_then(|o| o.opacity);
        let shadow = options.and_then(|o| o.shadow.as_ref());

        let need_clip = matches!(scale_mode, ScaleMode::Cover);
        if need_clip {
            self.push_clip((x, y, target_w, target_h))?;
        }

        self.draw_texture(
            draw_x,
            draw_y,
            draw_w,
            draw_h,
            surface_id.texture.texture,
            opacity,
            None,
            local_transform,
            shadow,
        )?;

        if need_clip {
            self.pop_clip(None)?;
        }

        Ok(())
    }

    fn draw_text_ex<'a>(
        &mut self,
        text: &'a str,
        font: &Self::Font,
        text_format: &Self::TextFormat,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_text");

        // 便捷入口：按给定矩形创建一次性布局，再走同一套字形绘制流程。
        let mut text_layout: <Self as RenderContext>::LayoutText<'a> =
            ParleyTextLayout::borrowed(text, Rect::new(left, top, width, height));
        text_layout.set_font(font);
        text_layout.set_default_text_format(text_format.clone());

        self.draw_layout_text_ex(&text_layout, brush, options)
    }

    fn draw_layout_text_ex<'a>(
        &mut self,
        layout_text: &Self::LayoutText<'a>,
        brush: &Self::Brush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_layout_text");
        let local_transform = options.and_then(|o| o.transform.as_ref());
        let shadow = options.and_then(|o| o.shadow.as_ref());
        let bounds = layout_text.bounds();
        let layout = layout_text.layout();
        let (dpi_x, dpi_y) = self.dpi_scale;
        // 按最终屏幕尺寸栅格化。平移只影响位置，不能改变字号或缓存键。
        let screen =
            compose_transform(&self.transform_stack, local_transform).then_scale(dpi_x, dpi_y);
        let scale_x = screen.m11.hypot(screen.m12);
        let scale_y = screen.m21.hypot(screen.m22);
        let raster_scale = scale_x.max(scale_y);
        if !raster_scale.is_finite() || raster_scale <= 0.0 {
            return Ok(());
        }
        let snap_pixels =
            screen.m12 == 0.0 && screen.m21 == 0.0 && screen.m11 > 0.0 && screen.m22 > 0.0;

        // 段落垂直对齐偏移（与 ParleyTextLayout::vertical_offset / hit_test 保持一致）
        let total_h = layout.height();
        let vertical_offset = match layout_text.default_text_format().paragraph_alignment {
            ParagraphAlignment::Center if bounds.h > total_h => (bounds.h - total_h) * 0.5,
            ParagraphAlignment::Bottom if bounds.h > total_h => bounds.h - total_h,
            _ => 0.0,
        };

        struct BrushBatch {
            brush_data: GlGradientData,
            glyphs: Vec<(Texture, f32, f32, f32, f32)>,
        }

        let mut batches: Vec<BrushBatch> = Vec::new();

        // 当前 clip 栈的矩形交集就是文本可见视口（屏幕逻辑坐标）。
        // clip 挂起、存在局部变换或变换栈时不剔除，避免误裁。
        let view = self.clip_rect_stack.last().copied();
        let can_cull = shadow.is_none()
            && !self.clip_suspended
            && self.transform_stack.is_empty()
            && local_transform.is_none()
            && view.is_some_and(|(l, t, r, b)| {
                l.is_finite() && t.is_finite() && r.is_finite() && b.is_finite() && r > l && b > t
            });
        let (view_l, view_t, view_r, view_b) = view.unwrap_or((
            0.0,
            0.0,
            self.window_size.0 as f32,
            self.window_size.1 as f32,
        ));

        for line in layout.lines() {
            let metrics = line.metrics();
            if can_cull {
                // block_min/max_coord 是布局坐标，加上 bounds.y + vertical_offset 换算到屏幕。
                let margin = metrics.line_height.max(32.0);
                let top = bounds.y + vertical_offset + metrics.block_min_coord - margin;
                let bottom = bounds.y + vertical_offset + metrics.block_max_coord + margin;
                if bottom < view_t || top > view_b {
                    continue;
                }
            }
            for item in line.items() {
                let PositionedLayoutItem::GlyphRun(item) = item else {
                    continue;
                };
                let run = item.run();
                let font_data = run.font();
                let font_size = run.font_size();
                if !font_size.is_finite() || font_size <= 0.0 {
                    continue;
                }
                let run_key =
                    SwashGlyphKey::for_run(&run, raster_scale.min(GLYPH_MAX_PPEM / font_size));
                let actual_scale = run_key.pixels_per_em() / font_size;
                let coords = run.normalized_coords();
                let glyph_brush = if matches!(item.style().brush, GlBrush::Inherit) {
                    brush
                } else {
                    &item.style().brush
                };
                let brush_data = glyph_brush.to_shader_data();

                // 一个 GlyphRun 共享画笔：批量查找提到 run 级。原实现对每个 glyph
                // 都线性扫描 batches，长文件下是数百万次结构体比较。
                let batch_idx = batches
                    .iter()
                    .position(|b| {
                        b.brush_data.gradient_type == brush_data.gradient_type
                            && b.brush_data.stop_count == brush_data.stop_count
                            && b.brush_data.start == brush_data.start
                            && b.brush_data.end == brush_data.end
                            && b.brush_data.stops == brush_data.stops
                            && b.brush_data.colors == brush_data.colors
                            && b.brush_data.overflow_texture_data
                                == brush_data.overflow_texture_data
                    })
                    .unwrap_or_else(|| {
                        batches.push(BrushBatch {
                            brush_data: brush_data.clone(),
                            glyphs: Vec::new(),
                        });
                        batches.len() - 1
                    });

                for glyph in item.positioned_glyphs() {
                    let Some(glyph_id) = u16::try_from(glyph.id).ok() else {
                        continue;
                    };
                    let Some((texture, placement)) = self.swash_glyph_texture(
                        font_data,
                        SwashGlyphKey {
                            glyph_id,
                            ..run_key
                        },
                        coords,
                    )?
                    else {
                        continue;
                    };

                    // 光栅化按物理像素进行，绘制坐标换回逻辑坐标。
                    let w = placement.width as f32 / actual_scale;
                    let h = placement.height as f32 / actual_scale;
                    let mut gx = bounds.x + glyph.x + placement.left as f32 / actual_scale;
                    let mut gy =
                        bounds.y + vertical_offset + glyph.y - placement.top as f32 / actual_scale;
                    if snap_pixels {
                        // 对齐最终屏幕坐标，再换回绘制坐标，保留滚动和缩放中心。
                        let (px, py) = screen.transform_point(gx, gy);
                        gx += (px.round() - px) / screen.m11;
                        gy += (py.round() - py) / screen.m22;
                    }
                    if can_cull
                        && (gx + w < view_l || gx > view_r || gy + h < view_t || gy > view_b)
                    {
                        continue;
                    }
                    batches[batch_idx].glyphs.push((texture, gx, gy, w, h));
                }
            }
        }

        for batch in batches.iter_mut() {
            unsafe {
                self.render_text_glyphs(
                    &mut batch.glyphs,
                    &batch.brush_data,
                    local_transform,
                    shadow,
                    bounds,
                )?;
            }
        }
        Ok(())
    }

    fn draw_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        stroke_width: f32,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_path");
        let local_transform = options.and_then(|o| o.transform.as_ref());

        let brush_data = brush.to_shader_data();
        let geometry = self.tessellator.tessellate_stroke(
            path,
            stroke_width,
            self.dpi_scale.0,
            self.dpi_scale.1,
        )?;

        let shadow = options.and_then(|o| o.shadow.as_ref());
        let (min_x, min_y, max_x, max_y) = path.get_bounds();
        let bounds = Rect {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        };

        unsafe {
            self.render_tessellated_geometry(
                &geometry,
                &brush_data,
                local_transform,
                shadow,
                Some(path),
                bounds,
            )?;
        }

        Ok(())
    }

    fn fill_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("fill_path");
        let local_transform = options.and_then(|o| o.transform.as_ref());

        let brush_data = brush.to_shader_data();
        let geometry =
            self.tessellator
                .tessellate_fill(path, self.dpi_scale.0, self.dpi_scale.1)?;

        let shadow = options.and_then(|o| o.shadow.as_ref());
        let (min_x, min_y, max_x, max_y) = path.get_bounds();
        let bounds = Rect {
            x: min_x,
            y: min_y,
            w: max_x - min_x,
            h: max_y - min_y,
        };

        unsafe {
            self.render_tessellated_geometry(
                &geometry,
                &brush_data,
                local_transform,
                shadow,
                Some(path),
                bounds,
            )?;
        }

        Ok(())
    }

    fn draw_quad_ex(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        border_width: f32,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("draw_quad");
        let path = Path::from_rect(left, top, width, height);

        self.draw_path_ex(&path, brush, border_width, options)
    }

    fn fill_quad_ex(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
        corner_radius: Option<f32>,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        time_it!("fill_quad");
        let path = if let Some(r) = corner_radius {
            Path::from_rounded_rect(left, top, width, height, r)
        } else {
            Path::from_rect(left, top, width, height)
        };

        self.fill_path_ex(&path, brush, options)
    }

    fn blur_quad(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        corner_radius: f32,
        blur_radius: f32,
        transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error> {
        time_it!("blur_quad");
        let path = if corner_radius > 0.0 {
            Path::from_rounded_rect(left, top, width, height, corner_radius)
        } else {
            Path::from_rect(left, top, width, height)
        };
        self.blur_path(&path, blur_radius, transform)
    }

    fn blur_path(
        &mut self,
        path: &Path,
        blur_radius: f32,
        options_transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error> {
        time_it!("blur_path");
        if blur_radius <= 0.0 {
            return Ok(());
        }

        let geometry =
            self.tessellator
                .tessellate_fill(path, self.dpi_scale.0, self.dpi_scale.1)?;

        if geometry.vertices.is_empty() || geometry.indices.is_empty() {
            return Ok(());
        }

        let (fbo_w, fbo_h) = self.get_fbo_size();

        if fbo_w <= 0 || fbo_h <= 0 {
            return Ok(());
        }

        unsafe {
            let gl = &self.gl_context;

            // 准备两个 FBO 级纹理（全屏大小）进行 Ping-Pong 渲染
            let screen_texture = gl.create_texture()?;
            gl.bind_texture(glow::TEXTURE_2D, Some(screen_texture));
            // 将整个屏幕当前的画面 Copy 下来作为底层模糊输入 (系统可能无 Alpha 通道，使用 RGB 默认 Alpha = 1.0)
            gl.copy_tex_image_2d(glow::TEXTURE_2D, 0, glow::RGB, 0, 0, fbo_w, fbo_h, 0);

            // 创建用于存放横向模糊结果的中间纹理和 FBO
            let pingpong_fbo = gl.create_framebuffer()?;
            let pingpong_texture =
                gl.create_texture_tex_image_2d(fbo_w, fbo_h, PixelUnpackData::Slice(None))?;

            gl.bind_framebuffer(glow::FRAMEBUFFER, Some(pingpong_fbo));
            gl.framebuffer_texture_2d(
                glow::FRAMEBUFFER,
                glow::COLOR_ATTACHMENT0,
                glow::TEXTURE_2D,
                Some(pingpong_texture),
                0,
            );

            let scaled_radius = blur_radius * self.dpi_scale.0;

            // ================= Pass 1: Horizontal Blur =================
            // FBO 内的渲染不应该叠加背景混合，而是完全替换
            gl.disable(glow::BLEND);

            self.blur_program.use_program(gl);
            // PASS 1 的矩阵使用全屏直出投影，因为我们只做缓冲复制
            self.blur_program.bind_transform(gl, Transform2D::IDENTITY);
            self.blur_program.bind_texture(gl, 0);
            self.blur_program
                .bind_resolution(gl, fbo_w as f32, fbo_h as f32);
            self.blur_program.bind_blur_radius(gl, scaled_radius);
            self.blur_program.bind_direction(gl, 1.0, 0.0); // 水平

            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(screen_texture));

            // 构建全屏四边形用于拷贝 (stride=8 也就是 2 个 floats, [x, y])
            let fullscreen_vertices: [f32; 12] = [
                -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0,
            ];

            self.render_arrays(&fullscreen_vertices, glow::TRIANGLES, 6)?;

            // ================= Pass 2: Vertical Blur to Final Shape =================
            // 切回目标帧缓冲并开回混合
            if let Some(surface) = &self.current_surface {
                gl.bind_framebuffer(glow::FRAMEBUFFER, Some(*surface.fbo));
            } else {
                gl.bind_framebuffer(glow::FRAMEBUFFER, self.msaa_fbo);
            }
            gl.enable(glow::BLEND);

            self.blur_program
                .bind_transform(gl, self.get_final_transform(options_transform));
            self.blur_program.bind_direction(gl, 0.0, 1.0); // 垂直

            // 输入纹理变为从 FBO 生成的刚刚只经历横向模糊的 Pingpong
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(pingpong_texture));

            // 这次我们用真正的路径网格来约束输出结果和裁剪！
            self.render_elements(&geometry.vertices, &geometry.indices)?;

            // 清理临时对象
            gl.delete_texture(screen_texture);
            gl.delete_texture(pingpong_texture);
            gl.delete_framebuffer(pingpong_fbo);

            self.blur_program.unbind(gl);
        }

        Ok(())
    }

    fn push_clip(&mut self, rect: (f32, f32, f32, f32)) -> Result<(), Self::Error> {
        let path = Path::from_rect(rect.0, rect.1, rect.2, rect.3);
        self.push_path_clip(&path)
    }

    fn push_rounded_clip(
        &mut self,
        rect: (f32, f32, f32, f32),
        radius: f32,
    ) -> Result<(), Self::Error> {
        let path = Path::from_rounded_rect(rect.0, rect.1, rect.2, rect.3, radius);
        self.push_path_clip(&path)
    }

    fn push_path_clip(&mut self, path: &Path) -> Result<(), Self::Error> {
        time_it!("push_path_clip");
        let brush = self.create_solid_color_brush(Color::rgba(0, 0, 0, 0))?;

        unsafe {
            if self.clip_stack_depth == 0 {
                self.gl_context.enable(glow::STENCIL_TEST);
            }

            self.gl_context.color_mask(false, false, false, false);
            self.gl_context.depth_mask(false);

            self.gl_context
                .stencil_func(glow::LEQUAL, self.clip_stack_depth as i32, 0xFF);
            self.gl_context
                .stencil_op(glow::KEEP, glow::KEEP, glow::INCR);

            self.fill_path_ex(path, &brush, None)?;

            self.clip_stack_depth += 1;

            // 记录本层 clip 的屏幕矩形（与上层求交），供文本绘制做行级视口剔除。
            // 存在变换栈时路径会被变换，无法用原始 bounds 精确推断，退化为不可裁剪。
            let rect = if self.transform_stack.is_empty() {
                let (l, t, r, b) = path.get_bounds();
                match self.clip_rect_stack.last().copied() {
                    Some((pl, pt, pr, pb)) => (pl.max(l), pt.max(t), pr.min(r), pb.min(b)),
                    None => (l, t, r, b),
                }
            } else {
                (
                    f32::NEG_INFINITY,
                    f32::NEG_INFINITY,
                    f32::INFINITY,
                    f32::INFINITY,
                )
            };
            self.clip_rect_stack.push(rect);

            self.gl_context.color_mask(true, true, true, true);
            self.gl_context.depth_mask(true);
            self.gl_context
                .stencil_func(glow::LEQUAL, self.clip_stack_depth as i32, 0xFF);
            self.gl_context
                .stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
        }

        Ok(())
    }

    fn pop_clip(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error> {
        time_it!("pop_clip");
        let target = target_depth.unwrap_or_else(|| self.clip_stack_depth.saturating_sub(1));

        if self.clip_stack_depth <= target {
            return Ok(());
        }
        self.clip_rect_stack.truncate(target as usize);

        let brush = self.create_solid_color_brush(Color::rgba(0, 0, 0, 0))?;
        let brush_data = brush.to_shader_data();

        unsafe {
            self.gl_context.color_mask(false, false, false, false);
            self.gl_context.depth_mask(false);

            let gl = &self.gl_context;
            self.color_program.use_program(gl);
            self.color_program.bind_transform(gl, Transform2D::IDENTITY);
            self.color_program.bind_brush_data(gl, &brush_data, 0);

            let fullscreen_vertices: [f32; 12] = [
                -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0,
            ];

            while self.clip_stack_depth > target {
                self.gl_context
                    .stencil_func(glow::LEQUAL, self.clip_stack_depth as i32, 0xFF);
                self.gl_context
                    .stencil_op(glow::KEEP, glow::KEEP, glow::DECR);

                self.render_arrays(&fullscreen_vertices, glow::TRIANGLES, 6)?;

                self.clip_stack_depth -= 1;
            }

            self.color_program.unbind(gl);

            self.gl_context.color_mask(true, true, true, true);
            self.gl_context.depth_mask(true);

            if self.clip_stack_depth == 0 {
                self.gl_context.disable(glow::STENCIL_TEST);
            } else {
                self.gl_context
                    .stencil_func(glow::LEQUAL, self.clip_stack_depth as i32, 0xFF);
                self.gl_context
                    .stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
            }
        }

        Ok(())
    }

    fn get_clip_depth(&mut self) -> Result<u32, Self::Error> {
        Ok(self.clip_stack_depth)
    }

    fn suspend_clip(&mut self) -> Result<(), Self::Error> {
        self.clip_suspended = true;
        unsafe {
            self.gl_context.disable(glow::STENCIL_TEST);
        }
        Ok(())
    }

    fn resume_clip(&mut self) -> Result<(), Self::Error> {
        self.clip_suspended = false;
        if self.clip_stack_depth > 0 {
            unsafe {
                self.gl_context.enable(glow::STENCIL_TEST);
                self.gl_context
                    .stencil_func(glow::LEQUAL, self.clip_stack_depth as i32, 0xFF);
                self.gl_context
                    .stencil_op(glow::KEEP, glow::KEEP, glow::KEEP);
            }
        }
        Ok(())
    }

    fn push_transform(&mut self, transform: &Transform2D) -> Result<(), Self::Error> {
        time_it!("push_transform");
        let combined = compose_transform(&self.transform_stack, Some(transform));
        self.transform_stack.push(combined);
        Ok(())
    }

    fn pop_transform(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error> {
        time_it!("pop_transform");
        if let Some(depth) = target_depth {
            if depth < self.transform_stack.len() as u32 {
                self.transform_stack.truncate(depth as usize);
            }
        } else if !self.transform_stack.is_empty() {
            self.transform_stack.pop();
        }
        Ok(())
    }

    fn get_transform_depth(&mut self) -> Result<u32, Self::Error> {
        Ok(self.transform_stack.len() as u32)
    }

    fn capture_snapshot(
        &mut self,
        _rect: Option<(f32, f32, u32, u32)>,
    ) -> Result<Vec<u8>, Self::Error> {
        Ok(vec![])
    }
}

mod utils {
    pub struct Timer {
        name: &'static str,
        start: std::time::Instant,
    }

    impl Timer {
        pub fn new(name: &'static str) -> Self {
            Self {
                name,
                start: std::time::Instant::now(),
            }
        }
    }

    impl Drop for Timer {
        fn drop(&mut self) {
            println!(
                "[GlRenderer Flow] {} took {:?}",
                self.name,
                self.start.elapsed()
            );
        }
    }
}

impl GlRenderer {
    #[inline]
    fn get_fbo_size(&self) -> (i32, i32) {
        if let Some(surface) = &self.current_surface {
            let (dpi_x, dpi_y) = self.dpi_scale;
            (
                (surface.width as f32 * dpi_x).ceil() as i32,
                (surface.height as f32 * dpi_y).ceil() as i32,
            )
        } else {
            (self.window_size.0 as i32, self.window_size.1 as i32)
        }
    }

    #[inline]
    fn apply_shadow_clip(
        &mut self,
        shadow: &Shadow,
        bounds: (f32, f32, f32, f32),
        clip_path: Option<&Path>,
    ) -> Result<(), GlError> {
        if shadow.inset {
            if let Some(p) = clip_path {
                self.push_path_clip(p)?;
            } else if bounds.2 > 0.0 && bounds.3 > 0.0 {
                self.push_clip(bounds)?;
            }
        }
        Ok(())
    }

    unsafe fn render_shadow<F>(
        &mut self,
        shadow: &Shadow,
        bounds: Rect<f32>,        // x, y, w, h
        clip_path: Option<&Path>, // for clipping inset
        base_transform: Option<&Transform2D>,
        draw_mask: F,
    ) -> Result<(), GlError>
    where
        F: FnOnce(&mut Self, Option<&Transform2D>) -> Result<(), GlError>,
    {
        let (x, y, w, h) = (bounds.x, bounds.y, bounds.w, bounds.h);

        // 1. Calculate transforms
        let spread = shadow.spread;
        let sx = if w > 0.0 { (w + 2.0 * spread) / w } else { 1.0 };
        let sy = if h > 0.0 { (h + 2.0 * spread) / h } else { 1.0 };
        let cx = x + w / 2.0;
        let cy = y + h / 2.0;

        let spread_transform = Transform2D::scale_at(sx, sy, cx, cy);
        let offset_transform = Transform2D::translation(shadow.offset_x, shadow.offset_y);
        let shadow_transform = spread_transform.multiply(&offset_transform);

        let combined_transform = if let Some(base) = base_transform {
            base.multiply(&shadow_transform)
        } else {
            shadow_transform
        };

        if shadow.blur_radius <= 0.0 {
            self.apply_shadow_clip(shadow, (x, y, w, h), clip_path)?;

            draw_mask(self, Some(&combined_transform))?;

            if shadow.inset {
                self.gl_context.blend_func_separate(
                    glow::SRC_ALPHA,
                    glow::ONE_MINUS_SRC_ALPHA,
                    glow::ONE,
                    glow::ONE_MINUS_SRC_ALPHA,
                );
                self.pop_clip(None)?;
            }
            return Ok(());
        }

        let (fbo_w, fbo_h) = self.get_fbo_size();

        // --- FBO Blur Path ---
        let mask_texture = self.gl_context.create_texture_tex_image_2d(
            fbo_w,
            fbo_h,
            PixelUnpackData::Slice(None),
        )?;
        let mask_fbo = self.gl_context.create_framebuffer()?;
        self.gl_context
            .bind_framebuffer(glow::FRAMEBUFFER, Some(mask_fbo));
        self.gl_context.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(mask_texture),
            0,
        );
        self.gl_context.clear_color(0.0, 0.0, 0.0, 0.0);
        self.gl_context.clear(glow::COLOR_BUFFER_BIT);

        if shadow.inset {
            self.gl_context.clear_color(
                shadow.color.r as f32 / 255.0,
                shadow.color.g as f32 / 255.0,
                shadow.color.b as f32 / 255.0,
                shadow.color.a as f32 / 255.0,
            );
            self.gl_context.clear(glow::COLOR_BUFFER_BIT);
            self.gl_context.blend_func_separate(
                glow::ZERO,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ZERO,
                glow::ONE_MINUS_SRC_ALPHA,
            );
        }

        draw_mask(self, Some(&combined_transform))?;

        if shadow.inset {
            self.gl_context.blend_func_separate(
                glow::SRC_ALPHA,
                glow::ONE_MINUS_SRC_ALPHA,
                glow::ONE,
                glow::ONE_MINUS_SRC_ALPHA,
            );
        }

        let pingpong_texture = self.gl_context.create_texture_tex_image_2d(
            fbo_w,
            fbo_h,
            PixelUnpackData::Slice(None),
        )?;
        let pingpong_fbo = self.gl_context.create_framebuffer()?;
        self.gl_context
            .bind_framebuffer(glow::FRAMEBUFFER, Some(pingpong_fbo));
        self.gl_context.framebuffer_texture_2d(
            glow::FRAMEBUFFER,
            glow::COLOR_ATTACHMENT0,
            glow::TEXTURE_2D,
            Some(pingpong_texture),
            0,
        );

        let scaled_radius = shadow.blur_radius * self.dpi_scale.0;

        self.gl_context.disable(glow::BLEND);
        self.blur_program.use_program(&self.gl_context);
        self.blur_program
            .bind_transform(&self.gl_context, Transform2D::IDENTITY);
        self.blur_program
            .bind_resolution(&self.gl_context, fbo_w as f32, fbo_h as f32);
        self.blur_program
            .bind_blur_radius(&self.gl_context, scaled_radius);
        self.blur_program.bind_texture(&self.gl_context, 0);

        self.blur_program.bind_direction(&self.gl_context, 1.0, 0.0);
        self.gl_context.active_texture(glow::TEXTURE0);
        self.gl_context
            .bind_texture(glow::TEXTURE_2D, Some(mask_texture));
        let fullscreen_vertices: [f32; 12] = [
            -1.0, -1.0, 1.0, -1.0, 1.0, 1.0, -1.0, -1.0, 1.0, 1.0, -1.0, 1.0,
        ];
        self.render_arrays(&fullscreen_vertices, glow::TRIANGLES, 6)?;

        if let Some(surface) = &self.current_surface {
            self.gl_context
                .bind_framebuffer(glow::FRAMEBUFFER, Some(*surface.fbo));
        } else {
            self.gl_context
                .bind_framebuffer(glow::FRAMEBUFFER, self.msaa_fbo);
        }
        self.gl_context.enable(glow::BLEND);
        // Pingpong texture has premultiplied alpha, so we must use ONE for source color
        self.gl_context.blend_func_separate(
            glow::ONE,
            glow::ONE_MINUS_SRC_ALPHA,
            glow::ONE,
            glow::ONE_MINUS_SRC_ALPHA,
        );

        if shadow.inset {
            if let Some(p) = clip_path {
                self.push_path_clip(p)?;
            } else if w > 0.0 && h > 0.0 {
                self.push_clip((x, y, w, h))?;
            }
        }

        self.blur_program.bind_direction(&self.gl_context, 0.0, 1.0);
        self.gl_context
            .bind_texture(glow::TEXTURE_2D, Some(pingpong_texture));
        self.render_arrays(&fullscreen_vertices, glow::TRIANGLES, 6)?;

        // Restore normal blend func
        self.gl_context.blend_func_separate(
            glow::SRC_ALPHA,
            glow::ONE_MINUS_SRC_ALPHA,
            glow::ONE,
            glow::ONE_MINUS_SRC_ALPHA,
        );

        if shadow.inset {
            self.pop_clip(None)?;
        }

        self.gl_context.delete_texture(mask_texture);
        self.gl_context.delete_framebuffer(mask_fbo);
        self.gl_context.delete_texture(pingpong_texture);
        self.gl_context.delete_framebuffer(pingpong_fbo);
        self.blur_program.unbind(&self.gl_context);

        Ok(())
    }

    unsafe fn render_text_glyphs(
        &mut self,
        glyphs_to_draw: &mut Vec<(glow::Texture, f32, f32, f32, f32)>,
        brush_data: &GlGradientData,
        local_transform: Option<&Transform2D>,
        shadow: Option<&Shadow>,
        bounds: Rect<f32>,
    ) -> Result<(), GlError> {
        if glyphs_to_draw.is_empty() {
            return Ok(());
        }

        if let Some(shadow) = shadow {
            self.render_shadow(shadow, bounds, None, local_transform, |this, shadow_t| {
                let shadow_brush = this.create_solid_color_brush(shadow.color)?;
                let shadow_brush_data = shadow_brush.to_shader_data();
                this.render_text_glyphs_inner(glyphs_to_draw, &shadow_brush_data, shadow_t)
            })?;
        }

        self.render_text_glyphs_inner(glyphs_to_draw, brush_data, local_transform)
    }

    unsafe fn render_text_glyphs_inner(
        &self,
        glyphs_to_draw: &mut Vec<(glow::Texture, f32, f32, f32, f32)>,
        brush_data: &GlGradientData,
        local_transform: Option<&Transform2D>,
    ) -> Result<(), GlError> {
        if glyphs_to_draw.is_empty() {
            return Ok(());
        }

        glyphs_to_draw.sort_by_key(|&(tex, ..)| tex);

        let gl = &self.gl_context;
        self.text_program.use_program(gl);

        let tex = self.create_gradient_texture(brush_data).unwrap_or(None);

        self.text_program
            .bind_transform(gl, self.get_final_transform(local_transform));

        if let Some(t_id) = tex {
            self.text_program.bind_brush_data(gl, brush_data, 1);
            gl.active_texture(glow::TEXTURE1);
            gl.bind_texture(glow::TEXTURE_2D, Some(t_id));
        } else {
            self.text_program.bind_brush_data(gl, brush_data, 0);
        }

        self.text_program.bind_texture(gl, 0);
        gl.active_texture(glow::TEXTURE0);

        gl.bind_vertex_array(Some(self.text_vao));

        let mut batch_vertices = Vec::new();

        for chunk in glyphs_to_draw.chunk_by(|a, b| a.0 == b.0) {
            let (tex, _, _, _, _) = chunk[0];

            batch_vertices.clear();
            batch_vertices.reserve(chunk.len() * 24);

            for &(_, gx, gy, w, h) in chunk {
                batch_vertices.extend_from_slice(&[
                    gx,
                    gy,
                    0.0,
                    0.0,
                    gx + w,
                    gy,
                    1.0,
                    0.0,
                    gx + w,
                    gy + h,
                    1.0,
                    1.0,
                    gx,
                    gy,
                    0.0,
                    0.0,
                    gx + w,
                    gy + h,
                    1.0,
                    1.0,
                    gx,
                    gy + h,
                    0.0,
                    1.0,
                ]);
            }

            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.text_vbo));

            let vertex_bytes = slice::from_raw_parts(
                batch_vertices.as_ptr() as *const u8,
                batch_vertices.len() * size_of::<f32>(),
            );

            gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertex_bytes, glow::DYNAMIC_DRAW);
            gl.draw_arrays(glow::TRIANGLES, 0, (batch_vertices.len() / 4) as i32);
        }

        if let Some(t_id) = tex {
            gl.delete_texture(t_id);
        }
        self.text_program.unbind(gl);

        Ok(())
    }

    unsafe fn create_gradient_texture(
        &self,
        brush_data: &GlGradientData,
    ) -> Result<Option<glow::Texture>, GlError> {
        let num_pixels = 256;
        let pixels = brush_data.get_texture_pixels(num_pixels);
        if pixels.is_empty() {
            return Ok(None);
        }
        let gl = &self.gl_context;
        let tex = gl.create_texture()?;
        gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        gl.tex_image_2d(
            glow::TEXTURE_2D,
            0,
            glow::RGBA32F as i32,
            num_pixels as i32,
            1,
            0,
            glow::RGBA,
            glow::FLOAT,
            PixelUnpackData::Slice(Some(slice::from_raw_parts(
                pixels.as_ptr() as *const u8,
                pixels.len() * size_of::<f32>(),
            ))),
        );
        Ok(Some(tex))
    }

    #[inline]
    fn get_final_transform(&self, local_transform: Option<&Transform2D>) -> Transform2D {
        let transform = compose_transform(&self.transform_stack, local_transform);
        // 视口已按 DPI 放大，正交投影使用逻辑尺寸。
        transform.multiply(&self.proj_transform)
    }

    #[inline]
    unsafe fn render_tessellated_geometry(
        &mut self,
        geometry: &lyon_tessellation::VertexBuffers<Vertex, u32>,
        brush_data: &GlGradientData,
        local_transform: Option<&Transform2D>,
        shadow: Option<&Shadow>,
        clip_path: Option<&Path>,
        bounds: Rect<f32>,
    ) -> Result<(), GlError> {
        if geometry.vertices.is_empty() || geometry.indices.is_empty() {
            return Ok(());
        }

        if let Some(shadow) = shadow {
            self.render_shadow(
                shadow,
                bounds,
                clip_path,
                local_transform,
                |this, shadow_t| {
                    let shadow_brush = this.create_solid_color_brush(shadow.color)?;
                    let shadow_brush_data = shadow_brush.to_shader_data();
                    this.render_tessellated_geometry_inner(geometry, &shadow_brush_data, shadow_t)
                },
            )?;
        }

        self.render_tessellated_geometry_inner(geometry, brush_data, local_transform)
    }

    #[inline]
    unsafe fn render_tessellated_geometry_inner(
        &self,
        geometry: &lyon_tessellation::VertexBuffers<Vertex, u32>,
        brush_data: &GlGradientData,
        local_transform: Option<&Transform2D>,
    ) -> Result<(), GlError> {
        let gl = &self.gl_context;
        self.color_program.use_program(gl);
        self.color_program
            .bind_transform(gl, self.get_final_transform(local_transform));

        let tex_opt = self.create_gradient_texture(brush_data)?;
        if let Some(tex) = tex_opt {
            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(tex));
        }

        self.color_program.bind_brush_data(gl, brush_data, 0);

        self.render_elements(&geometry.vertices, &geometry.indices)?;

        if let Some(tex) = tex_opt {
            gl.delete_texture(tex);
        }
        self.color_program.unbind(gl);

        Ok(())
    }
    #[inline]
    unsafe fn render_elements<V>(&self, vertices: &[V], indices: &[u32]) -> Result<(), GlError> {
        let gl = &self.gl_context;
        gl.bind_vertex_array(Some(self.color_vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.color_vbo));

        let vertex_bytes = slice::from_raw_parts(
            vertices.as_ptr() as *const u8,
            vertices.len() * size_of::<V>(),
        );
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertex_bytes, glow::DYNAMIC_DRAW);

        let ebo = gl.create_buffer()?;
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, Some(ebo));

        let index_bytes = slice::from_raw_parts(
            indices.as_ptr() as *const u8,
            indices.len() * size_of::<u32>(),
        );
        gl.buffer_data_u8_slice(glow::ELEMENT_ARRAY_BUFFER, index_bytes, glow::DYNAMIC_DRAW);

        gl.draw_elements(glow::TRIANGLES, indices.len() as i32, glow::UNSIGNED_INT, 0);

        gl.bind_vertex_array(None);
        gl.bind_buffer(glow::ELEMENT_ARRAY_BUFFER, None);
        gl.delete_buffer(ebo);
        Ok(())
    }

    #[inline]
    unsafe fn render_arrays<V>(
        &self,
        vertices: &[V],
        mode: u32,
        count: i32,
    ) -> Result<(), GlError> {
        let gl = &self.gl_context;
        gl.bind_vertex_array(Some(self.color_vao));
        gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.color_vbo));

        let vertex_bytes = slice::from_raw_parts(
            vertices.as_ptr() as *const u8,
            vertices.len() * size_of::<V>(),
        );
        gl.buffer_data_u8_slice(glow::ARRAY_BUFFER, vertex_bytes, glow::DYNAMIC_DRAW);

        gl.draw_arrays(mode, 0, count);

        gl.bind_vertex_array(None);
        Ok(())
    }

    pub fn draw_texture(
        &mut self,
        draw_x: f32,
        draw_y: f32,
        draw_w: f32,
        draw_h: f32,
        texture: NativeTexture,
        opacity: Option<f32>,
        tint: Option<Color>,
        local_transform: Option<&Transform2D>,
        shadow: Option<&Shadow>,
    ) -> Result<(), GlError> {
        if let Some(shadow) = shadow {
            unsafe {
                self.render_shadow(
                    shadow,
                    Rect {
                        x: draw_x,
                        y: draw_y,
                        w: draw_w,
                        h: draw_h,
                    },
                    None,
                    local_transform,
                    |this, shadow_t| {
                        this.draw_texture_inner(
                            draw_x,
                            draw_y,
                            draw_w,
                            draw_h,
                            texture,
                            opacity,
                            Some(shadow.color),
                            shadow_t,
                        );
                        Ok(())
                    },
                )?;
            }
        }
        self.draw_texture_inner(
            draw_x,
            draw_y,
            draw_w,
            draw_h,
            texture,
            opacity,
            tint,
            local_transform,
        );
        Ok(())
    }

    #[inline]
    fn draw_texture_inner(
        &self,
        draw_x: f32,
        draw_y: f32,
        draw_w: f32,
        draw_h: f32,
        texture: NativeTexture,
        opacity: Option<f32>,
        tint: Option<Color>,
        local_transform: Option<&Transform2D>,
    ) {
        let vertices: [f32; 24] = [
            draw_x,
            draw_y,
            0.0,
            0.0, // 左上角点 (在原图上的抓取坐标为 0,0)
            draw_x + draw_w,
            draw_y,
            1.0,
            0.0, // 右上角点 (原图 U 拉满 = 1，V 未动 = 0)
            draw_x + draw_w,
            draw_y + draw_h,
            1.0,
            1.0, // 右下角点 (两边拉满)
            draw_x,
            draw_y,
            0.0,
            0.0, // 第二个三角形的起点（左上）
            draw_x + draw_w,
            draw_y + draw_h,
            1.0,
            1.0, // 结尾点（右下）
            draw_x,
            draw_y + draw_h,
            0.0,
            1.0, // 左下角点
        ];

        unsafe {
            let gl = &self.gl_context;

            self.texture_program.use_program(gl);
            self.texture_program
                .bind_transform(gl, self.get_final_transform(local_transform));
            self.texture_program.bind_texture(gl, 0);
            self.texture_program.bind_opacity(gl, opacity);
            self.texture_program.bind_tint(gl, tint);

            gl.active_texture(glow::TEXTURE0);
            gl.bind_texture(glow::TEXTURE_2D, Some(texture));

            gl.bind_vertex_array(Some(self.text_vao));
            gl.bind_buffer(glow::ARRAY_BUFFER, Some(self.text_vbo));
            gl.buffer_data_u8_slice(
                glow::ARRAY_BUFFER,
                vertices.align_to::<u8>().1,
                glow::DYNAMIC_DRAW,
            );

            gl.draw_arrays(glow::TRIANGLES, 0, 6);

            // 恢复环境解绑
            gl.bind_vertex_array(None);
            gl.bind_texture(glow::TEXTURE_2D, None);
            gl.use_program(None);
        }
    }
}
