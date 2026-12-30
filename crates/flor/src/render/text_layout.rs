#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DTextLayout;
use crate::render::{FlorBrush, FlorFont, FlorRendererError, FlorTextFormat};
use flor_base::graphics::{HitTestResult, LayoutText, TextChunk};
use flor_base::types::Rect;
#[cfg(feature = "tiny-skia")]
use graphics_cpu::types::TinySkiaTextLayout;
#[cfg(feature = "opengl")]
use graphics_gpu::renderer::types::GlTextLayout;

#[derive(Debug)]
pub enum FlorLayoutText {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DTextLayout,
        #[cfg(feature = "opengl")] GlTextLayout,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaTextLayout),
}

impl FlorLayoutText {
    /// 门面层布局静态构造入口：一次性完成「创建 → 注入字体 → 注入默认格式」，
    /// 不依赖 `FlorRenderer` 实例。
    ///
    /// 各后端的 `create_text_layout` 本身已是关联函数，字体与格式注入只改
    /// 布局自己的描述状态（DirectWrite 的 `IDWriteTextLayout` 同样延迟到
    /// `ensure_layout` 才创建），因此整条链路都不需要渲染器。
    pub fn create(
        text: String,
        bounds: Rect<f32>,
        font: FlorFont,
        text_format: FlorTextFormat,
    ) -> Result<Self, FlorRendererError> {
        match (font, text_format) {
            #[cfg(feature = "gpu-render-backend")]
            (FlorFont::GPU(inner_font), FlorTextFormat::GPU(inner_fmt)) => Ok(Self::GPU(
                #[cfg(feature = "direct2d")]
                {
                    let mut layout = D2DTextLayout::create_text_layout(text, bounds);
                    layout.set_font(&inner_font);
                    layout.set_default_text_format(inner_fmt);
                    layout
                },
                #[cfg(feature = "opengl")]
                {
                    let mut layout = GlTextLayout::create_text_layout(text, bounds);
                    layout.set_font(&inner_font);
                    layout.set_default_text_format(inner_fmt);
                    layout
                },
            )),
            #[cfg(feature = "cpu-render-backend")]
            (FlorFont::CPU(inner_font), FlorTextFormat::CPU(inner_fmt)) => {
                let mut layout = TinySkiaTextLayout::create_text_layout(text, bounds);
                layout.set_font(&inner_font);
                layout.set_default_text_format(inner_fmt);
                Ok(Self::CPU(layout))
            }
            #[cfg(all(feature = "gpu-render-backend", feature = "cpu-render-backend"))]
            _ => Err(FlorRendererError::ResourceMismatch),
        }
    }

    /// `[start, end)` 字节区间的逐行选区矩形（布局坐标）。
    ///
    /// CPU 后端由 parley 的 `Selection::geometry_with` 生成，GPU(d2d) 后端由
    /// `IDWriteTextLayout::HitTestTextRange` 生成；调用方自行加上 `bounds.x/y` 绘制。
    pub fn selection_rects(
        &self,
        start: usize,
        end: usize,
    ) -> Result<Vec<Rect<f32>>, FlorRendererError> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Ok(h.selection_rects(start, end)?),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Ok(h.selection_rects(start, end)?),
        }
    }
}

impl LayoutText for FlorLayoutText {
    type Error = FlorRendererError;
    type Brush = FlorBrush;
    type TextFormat = FlorTextFormat;

    fn create_text_layout(text: String, bounds: Rect<f32>) -> Self {
        // 同时启用 GPU/CPU 后端时优先 GPU，与 `FlorRenderer::create` 的选择顺序一致。
        #[cfg(feature = "gpu-render-backend")]
        let this = Self::GPU(
            #[cfg(feature = "direct2d")]
            D2DTextLayout::create_text_layout(text, bounds),
            #[cfg(feature = "opengl")]
            GlTextLayout::create_text_layout(text, bounds),
        );
        #[cfg(all(feature = "cpu-render-backend", not(feature = "gpu-render-backend")))]
        let this = Self::CPU(
            #[cfg(feature = "tiny-skia")]
            TinySkiaTextLayout::create_text_layout(text, bounds),
        );
        this
    }

    fn set_font_size(&mut self, size: f32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_font_size(size),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_font_size(size),
        }
    }

    fn set_default_text_format(&mut self, text_format: Self::TextFormat) {
        match (self, text_format) {
            #[cfg(feature = "gpu-render-backend")]
            (Self::GPU(h), FlorTextFormat::GPU(fmt)) => {
                h.set_default_text_format(fmt);
            }
            #[cfg(feature = "cpu-render-backend")]
            (Self::CPU(h), FlorTextFormat::CPU(fmt)) => {
                h.set_default_text_format(fmt);
            }
            #[cfg(all(feature = "gpu-render-backend", feature = "cpu-render-backend"))]
            _ => {}
        }
    }

    fn set_left(&mut self, left: f32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_left(left),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_left(left),
        }
    }

    fn set_top(&mut self, top: f32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_top(top),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_top(top),
        }
    }

    fn set_width(&mut self, width: f32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_width(width),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_width(width),
        }
    }

    fn set_height(&mut self, height: f32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_height(height),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_height(height),
        }
    }

    fn set_text(&mut self, text: String) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_text(text),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_text(text),
        }
    }

    fn set_chunks(&mut self, chunks: Option<Vec<TextChunk<Self::Brush, Self::TextFormat>>>) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => {
                h.set_chunks(chunks.map(|c| {
                    c.into_iter()
                        .filter_map(|chunk| match (chunk.brush, chunk.text_format) {
                            (FlorBrush::GPU(brush), FlorTextFormat::GPU(text_format)) => {
                                Some(TextChunk {
                                    brush,
                                    text_format,
                                    start: chunk.start,
                                    length: chunk.length,
                                })
                            }
                            #[cfg(all(
                                feature = "gpu-render-backend",
                                feature = "cpu-render-backend"
                            ))]
                            _ => None,
                        })
                        .collect()
                }));
            }
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => {
                h.set_chunks(chunks.map(|c| {
                    c.into_iter()
                        .filter_map(|chunk| match (chunk.brush, chunk.text_format) {
                            (FlorBrush::CPU(brush), FlorTextFormat::CPU(text_format)) => {
                                Some(TextChunk {
                                    brush,
                                    text_format,
                                    start: chunk.start,
                                    length: chunk.length,
                                })
                            }
                            #[cfg(all(
                                feature = "gpu-render-backend",
                                feature = "cpu-render-backend"
                            ))]
                            _ => None,
                        })
                        .collect()
                }));
            }
        }
    }

    fn bounds(&self) -> Rect<f32> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.bounds(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.bounds(),
        }
    }

    fn measure_text(&self) -> Result<(f32, f32), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Ok(h.measure_text()?),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Ok(h.measure_text()?),
        }
    }

    fn hit_test_point(&self, x: f32, y: f32) -> Result<Option<HitTestResult>, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Ok(h.hit_test_point(x, y)?),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Ok(h.hit_test_point(x, y)?),
        }
    }

    fn hit_test_text_position(
        &self,
        text_index: usize,
        trailing: bool,
    ) -> Result<(f32, f32), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Ok(h.hit_test_text_position(text_index, trailing)?),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Ok(h.hit_test_text_position(text_index, trailing)?),
        }
    }
}
