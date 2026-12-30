use crate::error::TinySkiaError;
use crate::types::{
    SurfaceSlotId, TinySkiaBrush, TinySkiaFont, TinySkiaImage, TinySkiaSurfaceId,
    TinySkiaTextFormat,
};
use flor_base::graphics::parley::ParleyTextLayout;
use flor_base::graphics::{
    Gradient, ImageDrawOptions, LayoutText, ParagraphAlignment, Path, PathDrawOptions, Render,
    RenderContext, SurfaceDrawOptions, TextDrawOptions,
};
use flor_base::types::{Color, Rect, Transform2D};
use slotmap::SlotMap;
use std::fmt::{Debug, Formatter};
use std::sync::Arc;
use swash::scale::image::{Content as SwashContent, Image as SwashImage};
use swash::scale::Source as SwashSource;
use tiny_skia::{Paint, Pixmap, PixmapMut, PixmapPaint, PremultipliedColorU8};
#[cfg(feature = "svg")]
use {
    crate::renderer::types::{SvgSlotId, TinySkiaSvg},
    flor_base::graphics::SvgDrawOptions,
};

pub mod blur;
mod config;
pub mod glyph_cache;
pub mod growing_pixmap;
pub mod scratch_buffer;
pub mod text;
pub mod types;

use crate::display_context::{DisplayContext, NativeDisplayContext};
use crate::has_transform::HasTransform;
use crate::scratch_buffer::ScratchBuffer;
use crate::to_tiny_skia::ToTinySkia;
pub use config::*;
use flor_base::graphics;
use glyph_cache::{GlyphCache, GlyphKey, GLYPH_PPEM_QUANTIZATION};
use growing_pixmap::{GrowingPixmap, TEXT_SHADOW_ALPHA_MAX_BYTES};

pub struct TinySkiaRenderer {
    pub context: NativeDisplayContext,
    pub default_pixmap: Pixmap,
    pub surface_pixmap: SlotMap<SurfaceSlotId, Pixmap>,
    #[cfg(feature = "svg")]
    pub svg_pixmap: SlotMap<SvgSlotId, Pixmap>,
    pub wait_v_sync: bool,
    pub transform_stack: Vec<tiny_skia::Transform>,
    pub current_render_target: Option<SurfaceSlotId>,

    // Clipping state
    pub clip_stack: Vec<(tiny_skia::Path, Option<tiny_skia::Mask>)>,
    pub active_clip: Option<tiny_skia::Mask>,
    pub clip_suspended: bool,
    /// 与 clip_stack 一一对应的屏幕矩形交集，供文本绘制做行/字形级视口剔除
    pub clip_rect_stack: Vec<(f32, f32, f32, f32)>,

    // font / swash 缓存
    /// 字形缓存及光栅化管理器
    glyph_cache: GlyphCache,

    /// 文本特效的动态 RGBA 图层
    text_effect_pixmap: GrowingPixmap,

    /// 文本阴影的 Alpha 临时缓冲
    text_shadow_alpha: ScratchBuffer,

    /// 渐变字形局部颜色缓冲
    glyph_gradient_pixels: ScratchBuffer,

    /// 仿射字形局部颜色缓冲（与渐变缓冲独立，可同时借用）
    glyph_affine_pixels: ScratchBuffer,

    // Scale factor
    pub dpi_scale: (f32, f32),
}

/// 防止异常字号导致过大的字形光栅化分配
const GLYPH_MAX_PPEM: f32 = 1024.0;

/// 单个字形临时 RGBA 缓冲的缩容保留容量。
const GLYPH_SCRATCH_RETAIN_BYTES: usize = 256 * 1024;

impl Debug for TinySkiaRenderer {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("TinySkiaRenderer")
    }
}

impl Render for TinySkiaRenderer {
    #[cfg(target_os = "windows")]
    type HWND = windows::Win32::Foundation::HWND;
    type Render = TinySkiaRenderer;
    type Config = TinySkiaConfig;

    fn create(
        hwnd: impl Into<Self::HWND>,
        width: u32,
        height: u32,
        wait_v_sync: bool,
        config: Self::Config,
    ) -> Result<Self::Render, Self::Error> {
        let hwnd = hwnd.into();
        let context = NativeDisplayContext::create(hwnd, config)?;

        Ok(TinySkiaRenderer {
            context,
            default_pixmap: Pixmap::new(width.max(1), height.max(1))
                .unwrap_or_else(|| unreachable!()),
            surface_pixmap: Default::default(),
            #[cfg(feature = "svg")]
            svg_pixmap: Default::default(),
            wait_v_sync,
            transform_stack: vec![tiny_skia::Transform::identity()],
            current_render_target: None,
            clip_stack: Vec::new(),
            active_clip: None,
            clip_suspended: false,
            clip_rect_stack: Vec::new(),
            glyph_cache: GlyphCache::new(),
            text_effect_pixmap: GrowingPixmap::new(),
            text_shadow_alpha: ScratchBuffer::new(ScratchBuffer::TEXT_SHADOW_RETAIN_BYTES),
            glyph_gradient_pixels: ScratchBuffer::new(GLYPH_SCRATCH_RETAIN_BYTES),
            glyph_affine_pixels: ScratchBuffer::new(GLYPH_SCRATCH_RETAIN_BYTES),
            dpi_scale: (1.0, 1.0),
        })
    }
}

impl TinySkiaRenderer {
    fn get_current_transform(&self) -> tiny_skia::Transform {
        self.transform_stack
            .last()
            .copied()
            .unwrap_or(tiny_skia::Transform::identity())
    }

    fn get_options_transform<T: HasTransform>(&self, options: Option<&T>) -> tiny_skia::Transform {
        let current = self.get_current_transform();
        options
            .and_then(|opts| opts.get_transform())
            .map(|t| current.pre_concat(t.to_tiny_skia()))
            .unwrap_or(current)
    }

    /// Run a closure with the current render target PixmapMut and the active ClipMask
    fn with_current_pixmap<F, R>(&mut self, f: F) -> R
    where
        F: FnOnce(&mut PixmapMut, Option<&tiny_skia::Mask>) -> R,
    {
        let clip = self.active_clip.as_ref();
        if let Some(target) = self.current_render_target {
            if let Some(surface) = self.surface_pixmap.get_mut(target) {
                return f(&mut surface.as_mut(), clip);
            }
        }
        f(&mut self.default_pixmap.as_mut(), clip)
    }

    fn build_tiny_skia_path(path: &Path) -> Option<tiny_skia::Path> {
        use flor_base::graphics::PathCommand;
        let mut pb = tiny_skia::PathBuilder::new();
        for cmd in path.commands() {
            match cmd {
                PathCommand::MoveTo(x, y) => pb.move_to(*x, *y),
                PathCommand::LineTo(x, y) => pb.line_to(*x, *y),
                PathCommand::Bezier(pts) => {
                    match pts.len() {
                        2 => {
                            pb.quad_to(pts[0].0, pts[0].1, pts[1].0, pts[1].1);
                        }
                        3 => {
                            pb.cubic_to(pts[0].0, pts[0].1, pts[1].0, pts[1].1, pts[2].0, pts[2].1);
                        }
                        _ => {
                            // Unsupported bezier degree, fallback to line to endpoint
                            if let Some(last) = pts.last() {
                                pb.line_to(last.0, last.1);
                            }
                        }
                    }
                }
                PathCommand::Close => pb.close(),
            }
        }
        pb.finish()
    }

    fn draw_shadow(
        &mut self,
        path: &Path,
        shadow: &graphics::Shadow,
        options_transform: Option<&Transform2D>,
    ) -> Result<(), TinySkiaError> {
        let ts_path = if let Some(p) = Self::build_tiny_skia_path(path) {
            p
        } else {
            return Ok(());
        };

        if shadow.blur_radius <= 0.0 {
            return Ok(());
        }

        let transform = if let Some(t) = options_transform {
            self.get_current_transform().pre_concat(t.to_tiny_skia())
        } else {
            self.get_current_transform()
        };
        let transform = transform.post_translate(shadow.offset_x, shadow.offset_y);

        let mut paint = Paint::default();
        paint.anti_alias = true;
        paint.set_color(shadow.color.to_tiny_skia());

        let bounds = ts_path.bounds();
        let pad = shadow.blur_radius.ceil() * 2.0;

        let left = (bounds.left() - pad).floor();
        let top = (bounds.top() - pad).floor();
        let right = (bounds.right() + pad).ceil();
        let bottom = (bounds.bottom() + pad).ceil();

        let width = (right - left) as u32;
        let height = (bottom - top) as u32;

        if width == 0 || height == 0 {
            return Ok(());
        }

        if let Some(mut blur_pixmap) = Pixmap::new(width, height) {
            let mut local_transform = transform;
            local_transform = local_transform.post_translate(-left, -top);

            blur_pixmap.fill_path(
                &ts_path,
                &paint,
                tiny_skia::FillRule::Winding,
                local_transform,
                None,
            );

            Self::fast_blur(
                blur_pixmap.pixels_mut(),
                width as usize,
                height as usize,
                shadow.blur_radius.round() as u32,
            )?;

            let mut draw_transform = tiny_skia::Transform::identity();
            draw_transform = draw_transform.post_translate(left, top);

            self.with_current_pixmap(|p, clip| {
                p.draw_pixmap(
                    0,
                    0,
                    blur_pixmap.as_ref(),
                    &PixmapPaint::default(),
                    draw_transform,
                    clip,
                );
            });
        }

        Ok(())
    }

    fn target_size(&self) -> (u32, u32) {
        let target = self
            .current_render_target
            .and_then(|id| self.surface_pixmap.get(id))
            .unwrap_or(&self.default_pixmap);
        (target.width(), target.height())
    }

    fn build_clip_mask(
        size: (u32, u32),
        path: &tiny_skia::Path,
        previous: Option<&tiny_skia::Mask>,
    ) -> Option<tiny_skia::Mask> {
        let transform = tiny_skia::Transform::identity();
        let mut mask = if let Some(previous) = previous {
            previous.clone()
        } else {
            tiny_skia::Mask::new(size.0, size.1)?
        };
        if previous.is_some() {
            mask.intersect_path(path, tiny_skia::FillRule::Winding, true, transform);
        } else {
            mask.fill_path(path, tiny_skia::FillRule::Winding, true, transform);
        }
        Some(mask)
    }

    fn refresh_target_clip(&mut self) {
        let size = self.target_size();
        if self.clip_stack.last().is_some_and(|(_, mask)| {
            mask.as_ref()
                .is_none_or(|mask| (mask.width(), mask.height()) != size)
        }) {
            // 每层遮罩都包含上层的交集，切换尺寸时从原始路径重新生成。
            let mut previous = None;
            for (path, mask) in &mut self.clip_stack {
                *mask = Self::build_clip_mask(size, path, previous);
                previous = mask.as_ref();
            }
        }
        self.update_clip_mask();
    }

    fn update_clip_mask(&mut self) {
        if self.clip_suspended || self.clip_stack.is_empty() {
            self.active_clip = None;
            return;
        }

        if let Some((_, Some(ref mask))) = self.clip_stack.last() {
            self.active_clip = Some(mask.clone());
        } else {
            self.active_clip = None;
        }
    }

    /// 按 clip_stack 逐层求交重建矩形栈，保证长度与内容严格对应。
    fn rebuild_clip_rect_stack(&mut self) {
        self.clip_rect_stack.clear();
        for (path, _) in &self.clip_stack {
            let b = path.bounds();
            let rect = match self.clip_rect_stack.last().copied() {
                Some((pl, pt, pr, pb)) => (
                    pl.max(b.left()),
                    pt.max(b.top()),
                    pr.min(b.right()),
                    pb.min(b.bottom()),
                ),
                None => (b.left(), b.top(), b.right(), b.bottom()),
            };
            self.clip_rect_stack.push(rect);
        }
    }

    fn push_path_internal(&mut self, ts_path: tiny_skia::Path) {
        let prev_mask = self.clip_stack.last().and_then(|(_, m)| m.as_ref());

        // 本层 clip 的屏幕矩形（与上层求交），供文本绘制做视口剔除。
        // mask 一律以 identity 填充，故 ts_path.bounds() 就是屏幕坐标；
        // 变换栈非空时路径语义不确定，退化为不可剔除的无穷矩形。
        let t = self.get_current_transform();
        let identity_transform =
            t.sx == 1.0 && t.sy == 1.0 && t.kx == 0.0 && t.ky == 0.0 && t.tx == 0.0 && t.ty == 0.0;
        let rect = if identity_transform {
            let b = ts_path.bounds();
            match self.clip_rect_stack.last().copied() {
                Some((pl, pt, pr, pb)) => (
                    pl.max(b.left()),
                    pt.max(b.top()),
                    pr.min(b.right()),
                    pb.min(b.bottom()),
                ),
                None => (b.left(), b.top(), b.right(), b.bottom()),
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

        let mask = Self::build_clip_mask(self.target_size(), &ts_path, prev_mask);
        self.clip_stack.push((ts_path, mask));

        self.update_clip_mask();
    }

    /// 普通图形绘制使用的画笔设置。
    fn set_brush(brush: &TinySkiaBrush, paint: &mut Paint) {
        Self::set_brush_with_transform(brush, paint, tiny_skia::Transform::identity());
    }

    /// 设置画笔，并指定画笔自身的坐标变换。
    ///
    /// shader_transform 只影响渐变坐标，
    /// 不影响实际绘制的几何图形。
    fn set_brush_with_transform(
        brush: &TinySkiaBrush,
        paint: &mut Paint,
        shader_transform: tiny_skia::Transform,
    ) {
        match brush {
            TinySkiaBrush::Inherit => paint.set_color(tiny_skia::Color::WHITE),
            TinySkiaBrush::Solid(color) => {
                paint.set_color(*color);
            }

            TinySkiaBrush::Gradient { gradient } => match gradient {
                Gradient::Linear { start, end, colors } => {
                    let stops = colors
                        .iter()
                        .map(|(pos, color)| {
                            tiny_skia::GradientStop::new(*pos, color.to_tiny_skia())
                        })
                        .collect();

                    if let Some(shader) = tiny_skia::LinearGradient::new(
                        tiny_skia::Point::from_xy(start.0, start.1),
                        tiny_skia::Point::from_xy(end.0, end.1),
                        stops,
                        tiny_skia::SpreadMode::Pad,
                        shader_transform,
                    ) {
                        paint.shader = shader;
                    } else {
                        paint.set_color_rgba8(0, 0, 0, 255);
                    }
                }

                Gradient::Radial {
                    center,
                    radius,
                    colors,
                } => {
                    let stops = colors
                        .iter()
                        .map(|(pos, color)| {
                            tiny_skia::GradientStop::new(*pos, color.to_tiny_skia())
                        })
                        .collect();

                    if let Some(shader) = tiny_skia::RadialGradient::new(
                        tiny_skia::Point::from_xy(center.0, center.1),
                        0.0,
                        tiny_skia::Point::from_xy(center.0, center.1),
                        *radius,
                        stops,
                        tiny_skia::SpreadMode::Pad,
                        shader_transform,
                    ) {
                        paint.shader = shader;
                    } else {
                        paint.set_color_rgba8(0, 0, 0, 255);
                    }
                }
            },
        }
    }

    fn convert_rgba_to_premultiplied(src_rgba: &[u8], dst_premultiplied: &mut [u8]) {
        for (src, dst) in src_rgba
            .chunks_exact(4)
            .zip(dst_premultiplied.chunks_exact_mut(4))
        {
            let r = src[0];
            let g = src[1];
            let b = src[2];
            let a = src[3];
            let color = tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply();
            dst[0] = color.red();
            dst[1] = color.green();
            dst[2] = color.blue();
            dst[3] = color.alpha();
        }
    }

    fn recolor_shadow(pixmap: &mut Pixmap, color_r: u32, color_g: u32, color_b: u32, color_a: f32) {
        for pixel in pixmap.pixels_mut() {
            let a = pixel.alpha() as f32 / 255.0;
            let final_a = a * color_a;
            if final_a > 0.0 {
                let fa8 = (final_a * 255.0).round() as u8;
                let fr8 = (color_r as f32 * final_a).round() as u8;
                let fg8 = (color_g as f32 * final_a).round() as u8;
                let fb8 = (color_b as f32 * final_a).round() as u8;

                *pixel = PremultipliedColorU8::from_rgba(fr8, fg8, fb8, fa8)
                    .unwrap_or(PremultipliedColorU8::TRANSPARENT);
            } else {
                *pixel = PremultipliedColorU8::TRANSPARENT;
            }
        }
    }

    fn fill_rect_with_transform(
        &mut self,
        offset_x: f32,
        offset_y: f32,
        sw: f32,
        sh: f32,
        paint: &Paint,
        transform: tiny_skia::Transform,
    ) {
        if let Some(rect) = tiny_skia::Rect::from_xywh(offset_x, offset_y, sw, sh) {
            self.with_current_pixmap(|p, clip| {
                p.fill_rect(rect, paint, transform, clip);
            });
        }
    }

    fn apply_opacity(paint: &mut Paint, opacity: Option<f32>) {
        if let Some(op) = opacity {
            paint.set_color_rgba8(255, 255, 255, (op * 255.0).clamp(0.0, 255.0) as u8);
        }
    }

    #[cfg(feature = "svg")]
    fn clone_pixmap(pixmap: &Pixmap) -> Option<Pixmap> {
        let mut clone = Pixmap::new(pixmap.width(), pixmap.height())?;
        clone.data_mut().copy_from_slice(pixmap.data());
        Some(clone)
    }
}

struct FuncTimer(&'static str, std::time::Instant);
impl FuncTimer {
    fn new(name: &'static str) -> Self {
        Self(name, std::time::Instant::now())
    }
}
impl Drop for FuncTimer {
    fn drop(&mut self) {
        let elapsed = self.1.elapsed();
        // 只打印明显耗时的方法，避免每帧刷屏；需要全量时把阈值调成 0。
        if elapsed.as_micros() >= 100 {
            println!("[RC] {} took {:?}", self.0, elapsed);
        }
    }
}
impl RenderContext for TinySkiaRenderer {
    type Error = TinySkiaError;
    type Image = TinySkiaImage;
    type SurfaceId = TinySkiaSurfaceId;
    type Brush = TinySkiaBrush;
    #[cfg(feature = "svg")]
    type Svg = TinySkiaSvg;
    type Font = TinySkiaFont;
    type TextFormat = TinySkiaTextFormat;
    type LayoutText<'a> = ParleyTextLayout<'a, TinySkiaBrush>;

    fn begin(&mut self) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("begin");
        Ok(())
    }

    fn end(&mut self) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("end");
        // 字形缓存及各临时像素缓冲在帧末统一维护。
        self.glyph_cache.finish_frame();
        self.text_effect_pixmap.finish_frame();
        self.text_shadow_alpha.finish_frame();
        self.glyph_gradient_pixels.finish_frame();
        self.glyph_affine_pixels.finish_frame();

        self.context.present(
            self.default_pixmap.width(),
            self.default_pixmap.height(),
            self.default_pixmap.data(),
        )?;
        if self.wait_v_sync {
            self.context.wait_v_sync();
        }
        Ok(())
    }

    fn clear(&mut self, color: Color) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("clear");
        self.with_current_pixmap(|p, clip| {
            if let Some(c) = clip {
                let mut paint = Paint::default();
                paint.set_color(color.to_tiny_skia());
                p.fill_rect(
                    tiny_skia::Rect::from_xywh(0.0, 0.0, p.width() as f32, p.height() as f32)
                        .unwrap(),
                    &paint,
                    tiny_skia::Transform::identity(),
                    Some(c),
                );
            } else {
                p.fill(color.to_tiny_skia());
            }
        });
        Ok(())
    }

    fn test(&mut self) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("test");
        Ok(())
    }

    fn update_window_size(&mut self, width: u32, height: u32) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("update_window_size");
        if let Some(pixmap) = Pixmap::new(width.max(1), height.max(1)) {
            self.default_pixmap = pixmap;
            self.clip_stack.clear();
            self.clip_rect_stack.clear();
            self.active_clip = None;
        }
        Ok(())
    }
    fn set_scale_factor(&mut self, dpi_x: f32, dpi_y: f32) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("set_scale_factor");
        self.dpi_scale = (dpi_x, dpi_y);
        Ok(())
    }

    fn create_surface(&mut self, width: u32, height: u32) -> Result<Self::SurfaceId, Self::Error> {
        let _timer = FuncTimer::new("create_surface");
        let pixmap =
            Pixmap::new(width.max(1), height.max(1)).ok_or(TinySkiaError::CreateSurfaceError)?;
        let id = self.surface_pixmap.insert(pixmap);
        Ok(TinySkiaSurfaceId { id })
    }

    fn set_render_target(&mut self, surface_id: &Self::SurfaceId) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("set_render_target");
        if self.surface_pixmap.contains_key(surface_id.id) {
            self.current_render_target = Some(surface_id.id);
            self.refresh_target_clip();
            // 离屏 surface 的尺寸/坐标系与主画布不同，禁用视口剔除
            self.clip_rect_stack.clear();
            Ok(())
        } else {
            Err(TinySkiaError::SurfaceNotFoundError)
        }
    }

    fn reset_render_target(&mut self) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("reset_render_target");
        self.current_render_target = None;
        self.refresh_target_clip();
        // 离屏期间 clip_stack 可能继续 push/pop，回到主画布时按它重建，保证一一对应
        self.rebuild_clip_rect_stack();
        Ok(())
    }

    fn create_image_from_bytes(&mut self, bytes: &[u8]) -> Result<Self::Image, Self::Error> {
        let _timer = FuncTimer::new("create_image_from_bytes");
        let img = image::load_from_memory(bytes).map_err(|_| TinySkiaError::ImageDecodeError)?;
        let rgba = img.to_rgba8();
        let width = rgba.width();
        let height = rgba.height();

        let mut pixmap = Pixmap::new(width, height).ok_or(TinySkiaError::CreateSurfaceError)?;

        let slice = pixmap.data_mut();
        Self::convert_rgba_to_premultiplied(&rgba, slice);

        Ok(TinySkiaImage {
            width,
            height,
            delays: vec![0],
            total_delays: 0,
            frames: Arc::new(vec![pixmap]),
        })
    }

    fn create_image_from_raw_bytes(
        &mut self,
        raw_bytes: &[Vec<u8>],
        width: u32,
        height: u32,
        delays: Vec<u16>,
    ) -> Result<Self::Image, Self::Error> {
        let _timer = FuncTimer::new("create_image_from_raw_bytes");
        let mut frames = Vec::with_capacity(raw_bytes.len());
        for frame_bytes in raw_bytes {
            let mut pixmap = Pixmap::new(width, height).ok_or(TinySkiaError::CreateSurfaceError)?;
            let slice = pixmap.data_mut();

            Self::convert_rgba_to_premultiplied(frame_bytes, slice);
            frames.push(pixmap);
        }

        let total_delays = delays.iter().map(|&d| d as u128).sum();

        Ok(TinySkiaImage {
            width,
            height,
            delays,
            total_delays,
            frames: Arc::new(frames),
        })
    }

    #[cfg(feature = "svg")]
    fn create_svg(&mut self, bytes: &[u8]) -> Result<Self::Svg, Self::Error> {
        let _timer = FuncTimer::new("create_svg");
        let opt = usvg::Options::default();
        let tree =
            usvg::Tree::from_data(bytes, &opt).map_err(|_| TinySkiaError::CreateSurfaceError)?;

        let size = tree.size();
        Ok(TinySkiaSvg {
            width: size.width().ceil() as u32,
            height: size.height().ceil() as u32,
            tree: Arc::new(tree),
            cache: Arc::new(parking_lot::RwLock::new(types::SvgCache {
                svg_pixmap: None,
                shadow_pixmap: None,
            })),
        })
    }

    fn create_solid_color_brush(&mut self, color: Color) -> Result<Self::Brush, Self::Error> {
        let _timer = FuncTimer::new("create_solid_color_brush");
        Ok(TinySkiaBrush::Solid(color.to_tiny_skia()))
    }

    fn create_gradient_brush(&mut self, gradient: &Gradient) -> Result<Self::Brush, Self::Error> {
        let _timer = FuncTimer::new("create_gradient_brush");
        Ok(TinySkiaBrush::Gradient {
            gradient: gradient.clone(),
        })
    }

    fn draw_image_ex(
        &mut self,
        handle: &Self::Image,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&ImageDrawOptions>,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("draw_image");
        let target_width = width.unwrap_or(handle.width as f32);
        let target_height = height.unwrap_or(handle.height as f32);

        let mut paint = Paint::default();
        paint.anti_alias = true;

        let mut shader_transform = tiny_skia::Transform::identity();
        let scale_x = target_width / handle.width as f32;
        let scale_y = target_height / handle.height as f32;
        shader_transform = shader_transform
            .pre_translate(x, y)
            .pre_scale(scale_x, scale_y);

        Self::apply_opacity(&mut paint, options.and_then(|o| o.opacity));

        let mut pb = tiny_skia::PathBuilder::new();
        if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, target_width, target_height) {
            pb.push_rect(rect);
        } else {
            return Ok(());
        }
        let path = if let Some(p) = pb.finish() {
            p
        } else {
            return Ok(());
        };

        let transform = self.get_options_transform(options);

        let frame_index = options.and_then(|o| o.frame_index).unwrap_or(0);
        let frames = &handle.frames;
        let pixmap = frames.get(frame_index).unwrap_or_else(|| &frames[0]);

        if let Some(opts) = options {
            if let Some(shadow) = &opts.shadow {
                let pad = (shadow.blur_radius.ceil() * 2.5).max(0.0);
                let sw = (target_width + pad * 2.0).ceil() as u32;
                let sh = (target_height + pad * 2.0).ceil() as u32;

                if sw > 0 && sh > 0 {
                    if let Some(mut shadow_pixmap) = Pixmap::new(sw, sh) {
                        shadow_pixmap.fill(tiny_skia::Color::TRANSPARENT);

                        let shadow_render_transform =
                            tiny_skia::Transform::from_translate(pad, pad)
                                .pre_scale(scale_x, scale_y);

                        let img_pattern = tiny_skia::Pattern::new(
                            pixmap.as_ref(),
                            tiny_skia::SpreadMode::Pad,
                            tiny_skia::FilterQuality::Bilinear,
                            1.0,
                            shadow_render_transform,
                        );

                        let mut img_paint = Paint::default();
                        img_paint.shader = img_pattern;
                        img_paint.anti_alias = true;

                        if let Some(rect) =
                            tiny_skia::Rect::from_xywh(pad, pad, target_width, target_height)
                        {
                            let p = tiny_skia::PathBuilder::from_rect(rect);
                            shadow_pixmap.fill_path(
                                &p,
                                &img_paint,
                                tiny_skia::FillRule::Winding,
                                tiny_skia::Transform::identity(),
                                None,
                            );
                        }

                        let color_r = shadow.color.r as u32;
                        let color_g = shadow.color.g as u32;
                        let color_b = shadow.color.b as u32;
                        let color_a = shadow.color.a as f32 / 255.0;

                        Self::recolor_shadow(
                            &mut shadow_pixmap,
                            color_r,
                            color_g,
                            color_b,
                            color_a,
                        );

                        if shadow.blur_radius > 0.0 {
                            Self::fast_blur(
                                shadow_pixmap.pixels_mut(),
                                sw as usize,
                                sh as usize,
                                shadow.blur_radius.round() as u32,
                            )?;
                        }

                        let offset_x = x - pad + shadow.offset_x;
                        let offset_y = y - pad + shadow.offset_y;

                        let pattern = tiny_skia::Pattern::new(
                            shadow_pixmap.as_ref(),
                            tiny_skia::SpreadMode::Pad,
                            tiny_skia::FilterQuality::Bilinear,
                            1.0,
                            tiny_skia::Transform::from_translate(offset_x, offset_y),
                        );

                        let mut paint = Paint::default();
                        paint.shader = pattern;
                        paint.anti_alias = true;

                        self.fill_rect_with_transform(
                            offset_x, offset_y, sw as f32, sh as f32, &paint, transform,
                        );
                    }
                }
            }
        }

        let pattern = tiny_skia::Pattern::new(
            pixmap.as_ref(),
            tiny_skia::SpreadMode::Pad,
            tiny_skia::FilterQuality::Bilinear,
            1.0,
            shader_transform,
        );
        paint.shader = pattern;

        if let Some(target) = self.current_render_target {
            if let Some(surface) = self.surface_pixmap.get_mut(target) {
                surface.fill_path(
                    &path,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    transform,
                    self.active_clip.as_ref(),
                );
                return Ok(());
            }
        }
        self.default_pixmap.fill_path(
            &path,
            &paint,
            tiny_skia::FillRule::Winding,
            transform,
            self.active_clip.as_ref(),
        );

        Ok(())
    }

    #[cfg(feature = "svg")]
    fn draw_svg_ex(
        &mut self,
        handle: &Self::Svg,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SvgDrawOptions>,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("draw_svg");
        let target_width = width.unwrap_or(handle.width as f32);
        let target_height = height.unwrap_or(handle.height as f32);

        if target_width <= 0.0 || target_height <= 0.0 {
            return Ok(());
        }

        let scale_x = target_width / handle.width as f32;
        let scale_y = target_height / handle.height as f32;

        let mut transform = self.get_current_transform();
        if let Some(opts) = options {
            if let Some(t) = &opts.transform {
                transform = transform.pre_concat(t.to_tiny_skia());
            }
        }

        if let Some(opts) = options {
            if let Some(shadow) = &opts.shadow {
                let pad = (shadow.blur_radius.ceil() * 2.5).max(0.0);

                let sw = (target_width + pad * 2.0).ceil() as u32;
                let sh = (target_height + pad * 2.0).ceil() as u32;

                if sw > 0 && sh > 0 {
                    let mut cached_shadow = None;

                    {
                        let cache = handle.cache.read();
                        if let Some((ref pixmap, (sx, sy), br)) = cache.shadow_pixmap {
                            if (sx - scale_x).abs() < 0.001
                                && (sy - scale_y).abs() < 0.001
                                && (br - shadow.blur_radius).abs() < 0.001
                            {
                                cached_shadow = Self::clone_pixmap(pixmap);
                            }
                        }
                    }

                    let shadow_pixmap_to_draw = if let Some(cached) = cached_shadow {
                        cached
                    } else {
                        let mut new_shadow_pixmap = Pixmap::new(sw, sh).unwrap();
                        new_shadow_pixmap.fill(tiny_skia::Color::TRANSPARENT);

                        let shadow_render_transform =
                            tiny_skia::Transform::from_translate(pad, pad)
                                .pre_scale(scale_x, scale_y);

                        resvg::render(
                            &handle.tree,
                            shadow_render_transform,
                            &mut new_shadow_pixmap.as_mut(),
                        );

                        let color_r = shadow.color.r as u32;
                        let color_g = shadow.color.g as u32;
                        let color_b = shadow.color.b as u32;
                        let color_a = shadow.color.a as f32 / 255.0;

                        Self::recolor_shadow(
                            &mut new_shadow_pixmap,
                            color_r,
                            color_g,
                            color_b,
                            color_a,
                        );

                        if shadow.blur_radius > 0.0 {
                            Self::fast_blur(
                                new_shadow_pixmap.pixels_mut(),
                                sw as usize,
                                sh as usize,
                                shadow.blur_radius.round() as u32,
                            )?;
                        }

                        {
                            let mut cache = handle.cache.write();
                            if let Some(mut clone_to_cache) = Pixmap::new(sw, sh) {
                                clone_to_cache
                                    .data_mut()
                                    .copy_from_slice(new_shadow_pixmap.data());
                                cache.shadow_pixmap =
                                    Some((clone_to_cache, (scale_x, scale_y), shadow.blur_radius));
                            }
                        }

                        new_shadow_pixmap
                    };

                    let offset_x = x - pad + shadow.offset_x;
                    let offset_y = y - pad + shadow.offset_y;

                    let pattern = tiny_skia::Pattern::new(
                        shadow_pixmap_to_draw.as_ref(),
                        tiny_skia::SpreadMode::Pad,
                        tiny_skia::FilterQuality::Bilinear,
                        1.0,
                        tiny_skia::Transform::from_translate(offset_x, offset_y),
                    );

                    let mut paint = Paint::default();
                    paint.shader = pattern;
                    paint.anti_alias = true;

                    self.fill_rect_with_transform(
                        offset_x, offset_y, sw as f32, sh as f32, &paint, transform,
                    );
                }
            }
        }

        let mut cached_body = None;
        let tw = target_width.ceil() as u32;
        let th = target_height.ceil() as u32;

        if tw > 0 && th > 0 {
            {
                let cache = handle.cache.read();
                if let Some((ref pixmap, (sx, sy))) = cache.svg_pixmap {
                    if (sx - scale_x).abs() < 0.001 && (sy - scale_y).abs() < 0.001 {
                        cached_body = Self::clone_pixmap(pixmap);
                    }
                }
            }

            let body_pixmap_to_draw = if let Some(cached) = cached_body {
                cached
            } else {
                let mut new_body_pixmap = Pixmap::new(tw, th).unwrap();
                new_body_pixmap.fill(tiny_skia::Color::TRANSPARENT);

                let svg_render_transform = tiny_skia::Transform::from_scale(scale_x, scale_y);
                resvg::render(
                    &handle.tree,
                    svg_render_transform,
                    &mut new_body_pixmap.as_mut(),
                );

                {
                    let mut cache = handle.cache.write();
                    if let Some(mut clone_to_cache) = Pixmap::new(tw, th) {
                        clone_to_cache
                            .data_mut()
                            .copy_from_slice(new_body_pixmap.data());
                        cache.svg_pixmap = Some((clone_to_cache, (scale_x, scale_y)));
                    }
                }

                new_body_pixmap
            };

            let final_transform = transform.pre_translate(x, y);

            let pattern = tiny_skia::Pattern::new(
                body_pixmap_to_draw.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Bilinear,
                1.0,
                final_transform,
            );

            let mut paint = Paint::default();
            paint.shader = pattern;
            paint.anti_alias = true;

            Self::apply_opacity(&mut paint, options.and_then(|o| o.opacity));

            self.fill_rect_with_transform(x, y, tw as f32, th as f32, &paint, transform);
        }

        Ok(())
    }

    fn draw_surface_ex(
        &mut self,
        handle: &Self::SurfaceId,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SurfaceDrawOptions>,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("draw_surface");

        let (surface_width, surface_height) = match self.surface_pixmap.get(handle.id) {
            Some(pm) => (pm.width() as f32, pm.height() as f32),
            None => return Ok(()),
        };

        let target_width = width.unwrap_or(surface_width);
        let target_height = height.unwrap_or(surface_height);

        let mut shader_transform = tiny_skia::Transform::identity();
        let scale_x = target_width / surface_width;
        let scale_y = target_height / surface_height;
        shader_transform = shader_transform
            .pre_translate(x, y)
            .pre_scale(scale_x, scale_y);

        let mut pb = tiny_skia::PathBuilder::new();
        if let Some(rect) = tiny_skia::Rect::from_xywh(x, y, target_width, target_height) {
            pb.push_rect(rect);
        } else {
            return Ok(());
        }

        let path = if let Some(p) = pb.finish() {
            p
        } else {
            return Ok(());
        };

        let current_transform = self.transform_stack.last().copied().unwrap_or_default();

        let mut paint = Paint::default();
        paint.anti_alias = true;
        Self::apply_opacity(&mut paint, options.and_then(|o| o.opacity));

        // 克隆 pixmap 以避免借用冲突（self 上同时需要可变和不可变借用）
        let pixmap_clone = self.surface_pixmap.get(handle.id).map(|p| {
            let mut clone = Pixmap::new(p.width(), p.height()).unwrap();
            clone.data_mut().copy_from_slice(p.data());
            clone
        });

        if let Some(surface_pixmap) = pixmap_clone {
            paint.shader = tiny_skia::Pattern::new(
                surface_pixmap.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Bicubic,
                1.0,
                shader_transform,
            );

            self.with_current_pixmap(|p, clip| {
                p.fill_path(
                    &path,
                    &paint,
                    tiny_skia::FillRule::Winding,
                    current_transform,
                    clip,
                );
            });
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
        let _timer = FuncTimer::new("draw_text");

        // draw_text 是便捷入口：按给定矩形创建一次性布局，再走同一套字形绘制流程。
        let mut layout_text: <Self as RenderContext>::LayoutText<'a> =
            ParleyTextLayout::borrowed(text, Rect::new(left, top, width, height));
        layout_text.set_font(font);
        layout_text.set_default_text_format(text_format.clone());
        self.draw_layout_text_ex(&layout_text, brush, options)
    }

    fn draw_layout_text_ex<'a>(
        &mut self,
        layout_text: &Self::LayoutText<'a>,
        brush: &Self::Brush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), Self::Error> {
        self.draw_layout_text_impl(layout_text, brush, options)
    }

    fn draw_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        stroke_width: f32,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("draw_path");
        let ts_path = if let Some(p) = Self::build_tiny_skia_path(path) {
            p
        } else {
            return Ok(());
        };

        let mut paint = Paint::default();
        paint.anti_alias = true;
        Self::set_brush(brush, &mut paint);

        let mut stroke = tiny_skia::Stroke::default();
        stroke.width = stroke_width;

        let transform = self.get_options_transform(options);

        self.with_current_pixmap(|p, clip| {
            p.stroke_path(&ts_path, &paint, &stroke, transform, clip);
        });
        Ok(())
    }

    fn fill_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("fill_path");
        let ts_path = if let Some(p) = Self::build_tiny_skia_path(path) {
            p
        } else {
            return Ok(());
        };

        let mut paint = Paint::default();
        paint.anti_alias = true;

        if let Some(opts) = options {
            if let Some(shadow) = &opts.shadow {
                let _ = self.draw_shadow(path, shadow, opts.transform.as_ref());
            }
        }

        Self::set_brush(brush, &mut paint);

        let transform = self.get_options_transform(options);

        self.with_current_pixmap(|p, clip| {
            p.fill_path(
                &ts_path,
                &paint,
                tiny_skia::FillRule::Winding,
                transform,
                clip,
            )
        });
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
        let _timer = FuncTimer::new("draw_quad");
        let mut stroke = tiny_skia::Stroke::default();
        stroke.width = border_width;

        let transform = self.get_options_transform(options);

        let mut paint = Paint::default();
        paint.anti_alias = true;

        Self::set_brush(brush, &mut paint);

        let path = Path::from_rect(left, top, width, height);
        if let Some(ts_path) = Self::build_tiny_skia_path(&path) {
            self.with_current_pixmap(|p, clip| {
                p.stroke_path(&ts_path, &paint, &stroke, transform, clip)
            });
        }
        Ok(())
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
        let _timer = FuncTimer::new("fill_quad");
        let transform = self.get_options_transform(options);

        let mut paint = Paint::default();
        paint.anti_alias = true;
        Self::set_brush(brush, &mut paint);

        let r = corner_radius.unwrap_or(0.0);

        if let Some(opts) = options {
            if let Some(shadow) = &opts.shadow {
                let path = Path::from_rounded_rect(left, top, width, height, r);
                let _ = self.draw_shadow(&path, shadow, opts.transform.as_ref());
            }
        }

        if r <= 0.0 {
            if let Some(rect) = tiny_skia::Rect::from_xywh(left, top, width, height) {
                self.with_current_pixmap(|p, clip| p.fill_rect(rect, &paint, transform, clip));
            }
        } else {
            let path = Path::from_rounded_rect(left, top, width, height, r);
            if let Some(ts_path) = Self::build_tiny_skia_path(&path) {
                self.with_current_pixmap(|p, clip| {
                    p.fill_path(
                        &ts_path,
                        &paint,
                        tiny_skia::FillRule::Winding,
                        transform,
                        clip,
                    )
                });
            }
        }

        Ok(())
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
        let _timer = FuncTimer::new("blur_quad");
        let path = Path::from_rounded_rect(left, top, width, height, corner_radius);
        self.blur_path(&path, blur_radius, transform)
    }

    fn blur_path(
        &mut self,
        path: &Path,
        blur_radius: f32,
        options_transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("blur_path");
        let ts_path = if let Some(p) = Self::build_tiny_skia_path(path) {
            p
        } else {
            return Ok(());
        };

        if blur_radius <= 0.0 {
            return Ok(());
        }

        let transform = if let Some(t) = options_transform {
            self.get_current_transform().pre_concat(t.to_tiny_skia())
        } else {
            self.get_current_transform()
        };

        let screen_path = if let Some(p) = ts_path.transform(transform) {
            p
        } else {
            return Ok(());
        };

        let bounds = screen_path.bounds();
        let pad = blur_radius.ceil() * 2.5;

        let left = (bounds.left() - pad).floor() as i32;
        let top = (bounds.top() - pad).floor() as i32;
        let right = (bounds.right() + pad).ceil() as i32;
        let bottom = (bounds.bottom() + pad).ceil() as i32;

        let mut extracted_pixels: Option<Pixmap> = None;
        let mut actual_left = 0.0;
        let mut actual_top = 0.0;

        let w = (right - left) as u32;
        let h = (bottom - top) as u32;

        if w > 0 && h > 0 {
            if let Some(mut pixmap) = Pixmap::new(w, h) {
                pixmap.fill(tiny_skia::Color::TRANSPARENT);

                self.with_current_pixmap(|p, _clip| {
                    let p_width = p.width() as i32;
                    let p_height = p.height() as i32;

                    let c_left = left.clamp(0, p_width);
                    let c_top = top.clamp(0, p_height);
                    let c_right = right.clamp(0, p_width);
                    let c_bottom = bottom.clamp(0, p_height);

                    let copy_w = (c_right - c_left) as usize;
                    let copy_h = (c_bottom - c_top) as usize;

                    if copy_w > 0 && copy_h > 0 {
                        let src_pixels = p.pixels_mut();
                        let dst_pixels = pixmap.pixels_mut();

                        let src_stride = p_width as usize;
                        let dst_stride = w as usize;

                        let src_start_x = c_left as usize;
                        let dst_start_x = (c_left - left) as usize;
                        let dst_start_y = (c_top - top) as usize;

                        for y in 0..copy_h {
                            let src_y = c_top as usize + y;
                            let dst_y = dst_start_y + y;

                            let src_offset = src_y * src_stride + src_start_x;
                            let dst_offset = dst_y * dst_stride + dst_start_x;

                            dst_pixels[dst_offset..dst_offset + copy_w]
                                .copy_from_slice(&src_pixels[src_offset..src_offset + copy_w]);
                        }
                    }
                });

                extracted_pixels = Some(pixmap);
                actual_left = left as f32;
                actual_top = top as f32;
            }
        }

        if let Some(mut blur_pixmap) = extracted_pixels {
            let bw = blur_pixmap.width() as usize;
            let bh = blur_pixmap.height() as usize;
            Self::fast_blur(blur_pixmap.pixels_mut(), bw, bh, blur_radius.round() as u32)?;

            let mut pattern_paint = Paint::default();
            pattern_paint.anti_alias = true;

            let pattern = tiny_skia::Pattern::new(
                blur_pixmap.as_ref(),
                tiny_skia::SpreadMode::Pad,
                tiny_skia::FilterQuality::Bilinear,
                1.0,
                tiny_skia::Transform::from_translate(actual_left, actual_top),
            );

            pattern_paint.shader = pattern;

            self.with_current_pixmap(|p, clip| {
                p.fill_path(
                    &screen_path,
                    &pattern_paint,
                    tiny_skia::FillRule::Winding,
                    tiny_skia::Transform::identity(),
                    clip,
                );
            });
        }

        Ok(())
    }

    fn push_clip(&mut self, rect: (f32, f32, f32, f32)) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("push_clip");
        let path = Path::from_rect(rect.0, rect.1, rect.2, rect.3);
        if let Some(ts_path) = Self::build_tiny_skia_path(&path) {
            self.push_path_internal(ts_path);
        }
        Ok(())
    }

    fn push_rounded_clip(
        &mut self,
        rect: (f32, f32, f32, f32),
        radius: f32,
    ) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("push_rounded_clip");
        let path = Path::from_rounded_rect(rect.0, rect.1, rect.2, rect.3, radius);
        if let Some(ts_path) = Self::build_tiny_skia_path(&path) {
            self.push_path_internal(ts_path);
        }
        Ok(())
    }

    fn push_path_clip(&mut self, path: &Path) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("push_path_clip");
        if let Some(ts_path) = Self::build_tiny_skia_path(path) {
            self.push_path_internal(ts_path);
        }
        Ok(())
    }

    fn pop_clip(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("pop_clip");
        if let Some(target) = target_depth {
            let target = target as usize;
            if self.clip_stack.len() > target {
                self.clip_stack.truncate(target);
                self.clip_rect_stack.truncate(target);
            }
        } else {
            if !self.clip_stack.is_empty() {
                self.clip_stack.pop();
                self.clip_rect_stack.pop();
            }
        }
        self.update_clip_mask();
        Ok(())
    }

    fn get_clip_depth(&mut self) -> Result<u32, Self::Error> {
        let _timer = FuncTimer::new("get_clip_depth");
        Ok(self.clip_stack.len() as u32)
    }

    fn suspend_clip(&mut self) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("suspend_clip");
        self.clip_suspended = true;
        self.update_clip_mask();
        Ok(())
    }

    fn resume_clip(&mut self) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("resume_clip");
        self.clip_suspended = false;
        self.update_clip_mask();
        Ok(())
    }

    fn push_transform(&mut self, transform: &Transform2D) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("push_transform");
        let ts = transform.to_tiny_skia();
        let current = self
            .transform_stack
            .last()
            .copied()
            .unwrap_or(tiny_skia::Transform::identity());
        self.transform_stack.push(current.pre_concat(ts));
        Ok(())
    }

    fn pop_transform(&mut self, _target_depth: Option<u32>) -> Result<(), Self::Error> {
        let _timer = FuncTimer::new("pop_transform");
        if let Some(target) = _target_depth {
            let target = target as usize;
            if self.transform_stack.len() > target && target > 0 {
                self.transform_stack.truncate(target);
            }
        } else {
            if self.transform_stack.len() > 1 {
                self.transform_stack.pop();
            }
        }
        Ok(())
    }

    fn get_transform_depth(&mut self) -> Result<u32, Self::Error> {
        let _timer = FuncTimer::new("get_transform_depth");
        Ok(self.transform_stack.len() as u32)
    }

    fn capture_snapshot(
        &mut self,
        _rect: Option<(f32, f32, u32, u32)>,
    ) -> Result<Vec<u8>, Self::Error> {
        let _timer = FuncTimer::new("capture_snapshot");
        let data = self.default_pixmap.data();
        let mut out = Vec::with_capacity(data.len());
        for chunk in data.chunks_exact(4) {
            let pr = chunk[0] as u32;
            let pg = chunk[1] as u32;
            let pb = chunk[2] as u32;
            let pa = chunk[3] as u32;

            if pa == 0 {
                out.push(0);
                out.push(0);
                out.push(0);
                out.push(0);
            } else {
                let r = (pr * 255 + pa / 2) / pa;
                let g = (pg * 255 + pa / 2) / pa;
                let b = (pb * 255 + pa / 2) / pa;
                out.push(r.min(255) as u8);
                out.push(g.min(255) as u8);
                out.push(b.min(255) as u8);
                out.push(pa as u8);
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 将预乘颜色转换成便于断言的元组。
    fn rgba(c: PremultipliedColorU8) -> (u8, u8, u8, u8) {
        (c.red(), c.green(), c.blue(), c.alpha())
    }

    /// 不透明背景上的灰度覆盖率混合。
    #[test]
    fn blend_glyph_pixel_blends_by_coverage() {
        let white = PremultipliedColorU8::from_rgba(255, 255, 255, 255).unwrap();

        let black = PremultipliedColorU8::from_rgba(0, 0, 0, 255).unwrap();

        let out = TinySkiaRenderer::blend_glyph_pixel(white, black, 127.5);

        assert_eq!(rgba(out), (128, 128, 128, 255));
    }

    /// 完全不透明的文字绘制到透明背景。
    #[test]
    fn blend_glyph_pixel_over_transparent_background() {
        let red = PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();

        let out =
            TinySkiaRenderer::blend_glyph_pixel(PremultipliedColorU8::TRANSPARENT, red, 255.0);

        assert_eq!(rgba(out), (255, 0, 0, 255));
    }

    /// 透明背景上的抗锯齿边缘。
    /// 原来的混合算法无法通过这个测试。
    #[test]
    fn blend_glyph_pixel_partial_coverage_on_transparent() {
        let red = PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();

        let out =
            TinySkiaRenderer::blend_glyph_pixel(PremultipliedColorU8::TRANSPARENT, red, 127.5);

        assert_eq!(rgba(out), (128, 0, 0, 128));
    }

    /// 画笔自身的透明度必须保留。
    #[test]
    fn blend_glyph_pixel_respects_brush_alpha() {
        let red = tiny_skia::ColorU8::from_rgba(255, 0, 0, 128).premultiply();

        let out =
            TinySkiaRenderer::blend_glyph_pixel(PremultipliedColorU8::TRANSPARENT, red, 255.0);

        assert_eq!(rgba(out), (128, 0, 0, 128));
    }

    /// 完全透明的画笔不能修改目标颜色。
    #[test]
    fn blend_glyph_pixel_transparent_brush_is_noop() {
        let dst = PremultipliedColorU8::from_rgba(10, 20, 30, 255).unwrap();

        let out =
            TinySkiaRenderer::blend_glyph_pixel(dst, PremultipliedColorU8::TRANSPARENT, 255.0);

        assert_eq!(rgba(out), rgba(dst));
    }

    /// 半透明前景与半透明背景进行混合。
    #[test]
    fn blend_glyph_pixel_over_translucent_background() {
        let dst = PremultipliedColorU8::from_rgba(0, 0, 128, 128).unwrap();

        let src = PremultipliedColorU8::from_rgba(128, 0, 0, 128).unwrap();

        let out = TinySkiaRenderer::blend_glyph_pixel(dst, src, 255.0);

        assert_eq!(rgba(out), (128, 0, 64, 192));
    }

    /// 字形覆盖率为零时，不允许修改目标像素。
    #[test]
    fn blend_glyph_pixel_zero_coverage_is_noop() {
        let dst = PremultipliedColorU8::from_rgba(10, 20, 30, 255).unwrap();

        let src = PremultipliedColorU8::from_rgba(255, 0, 0, 255).unwrap();

        let out = TinySkiaRenderer::blend_glyph_pixel(dst, src, 0.0);

        assert_eq!(rgba(out), rgba(dst));
    }
}
