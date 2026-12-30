use super::brush::D2DBrush;
use super::font::D2DFont;
use super::text_format::D2DTextFormat;
use crate::encode::encode_unicode;
use crate::error::D2DError;
use crate::render_factory::RenderFactory;
use flor_base::graphics::{Font as _, HitTestResult, LayoutText, TextChunk};
use flor_base::types::Rect;
use parking_lot::Mutex;
use std::sync::Arc;
use windows::core::BOOL;
use windows::Win32::Graphics::DirectWrite::{
    IDWriteTextFormat, IDWriteTextLayout, DWRITE_HIT_TEST_METRICS, DWRITE_TEXT_METRICS,
    DWRITE_TEXT_RANGE,
};

#[derive(Debug)]
pub struct D2DTextLayout {
    text: String,
    bounds: Rect<f32>,
    default_font: D2DFont,
    default_text_format: D2DTextFormat,
    chunks: Option<Vec<TextChunk<D2DBrush, D2DTextFormat>>>,
    /// 缓存的 DirectWrite TextLayout
    d2d_text_layout: Arc<Mutex<Option<IDWriteTextLayout>>>,
    /// DPI 缩放
    dpi_scale: (f32, f32),
    /// 已排版的字体集合版本，None 表示需要重新创建布局。
    layout_revision: Mutex<Option<u64>>,
}

impl D2DTextLayout {
    pub fn new(text: String, bounds: Rect<f32>, default_text_format: D2DTextFormat) -> Self {
        Self {
            text,
            bounds,
            default_font: D2DFont::default(),
            default_text_format,
            chunks: None,
            d2d_text_layout: Arc::new(Mutex::new(None)),
            dpi_scale: (1.0, 1.0),
            layout_revision: Mutex::new(None),
        }
    }

    /// 设置布局的 `Font` 描述；与 `TextFormat` 一起组成全局缓存键。
    pub fn set_font(&mut self, font: &D2DFont) {
        self.default_font = font.clone();
        self.mark_dirty();
    }

    fn ensure_layout(&self) -> Result<(), D2DError> {
        #[cfg(feature = "memory-font")]
        let revision = super::font::font_revision();
        #[cfg(not(feature = "memory-font"))]
        let revision = 0;
        let mut layout_revision = self.layout_revision.lock();
        if *layout_revision == Some(revision) {
            return Ok(());
        }

        let text_utf16 = encode_unicode(&self.text);

        // 由全局缓存按字体、格式和字体集合版本解析出 IDWriteTextFormat。
        let default_format = self.default_dwrite_format()?;

        let dwrite_layout = unsafe {
            RenderFactory::write_factory()?.CreateTextLayout(
                &text_utf16,
                &default_format,
                self.bounds.w,
                self.bounds.h,
            )?
        };

        // 应用 chunks
        if let Some(chunks) = &self.chunks {
            Self::apply_chunks(&dwrite_layout, &self.text, chunks)?;
        }

        *self.d2d_text_layout.lock() = Some(dwrite_layout);
        *layout_revision = Some(revision);
        Ok(())
    }

    /// 应用文本块
    fn apply_chunks(
        text_layout: &IDWriteTextLayout,
        text: &str,
        chunks: &[TextChunk<D2DBrush, D2DTextFormat>],
    ) -> Result<(), D2DError> {
        // UTF-8 字节偏移 -> UTF-16 位置的一次性映射。
        // 原实现对每个 chunk 的 start/end 都从文本开头 `chars()` 线性扫描，
        // 数千个高亮块时是 O(N * chunks)，长文件粘贴会退化到上亿次迭代。
        let mut utf16_at = Vec::with_capacity(text.len() + 1);
        let mut u16_pos = 0u32;
        for c in text.chars() {
            for _ in 0..c.len_utf8() {
                utf16_at.push(u16_pos);
            }
            u16_pos += c.len_utf16() as u32;
        }
        utf16_at.push(u16_pos);
        let utf8_to_utf16 =
            |utf8_idx: usize| -> u32 { utf16_at.get(utf8_idx).copied().unwrap_or(u16_pos) };

        unsafe {
            for chunk in chunks {
                let end = chunk.start + chunk.length;
                if end <= text.len() {
                    let start_utf16 = utf8_to_utf16(chunk.start);
                    let end_utf16 = utf8_to_utf16(end);
                    let chunk_range = DWRITE_TEXT_RANGE {
                        startPosition: start_utf16,
                        length: end_utf16 - start_utf16,
                    };

                    // 设置画笔（对应 parley 的 `StyleProperty::Brush`）。
                    // 字形属性由独立的 `D2DFont` 通过 `CreateTextLayout` 的默认
                    // `IDWriteTextFormat` 统一提供，chunk 不再覆盖字形。
                    text_layout.SetDrawingEffect(chunk.brush.raw(), chunk_range)?;
                }
            }
        }
        Ok(())
    }

    /// 标记为需要重新创建
    fn mark_dirty(&self) {
        *self.layout_revision.lock() = None;
    }

    /// 获取底层的 DirectWrite TextLayout
    pub fn dwrite_layout(&self) -> Result<IDWriteTextLayout, D2DError> {
        self.ensure_layout()?;
        let guard = self.d2d_text_layout.lock();
        guard.as_ref().cloned().ok_or_else(|| {
            windows::core::Error::from(windows::Win32::Foundation::E_UNEXPECTED).into()
        })
    }

    /// 设置 DPI 缩放
    pub fn set_dpi_scale(&mut self, dpi_x: f32, dpi_y: f32) {
        self.dpi_scale = (dpi_x, dpi_y);
    }

    /// 获取文本内容
    pub fn text(&self) -> &str {
        &self.text
    }

    /// 获取默认文本格式
    pub fn default_text_format(&self) -> &D2DTextFormat {
        &self.default_text_format
    }

    /// 获取默认字体描述
    pub fn default_font(&self) -> &D2DFont {
        &self.default_font
    }

    /// 用 `(font.hash, text_format.hash)` 从全局缓存解析底层 `IDWriteTextFormat`
    pub fn default_dwrite_format(&self) -> Result<IDWriteTextFormat, D2DError> {
        self.default_text_format.resolve(&self.default_font)
    }

    /// 获取文本块
    pub fn chunks(&self) -> Option<&[TextChunk<D2DBrush, D2DTextFormat>]> {
        self.chunks.as_deref()
    }

    /// `[start, end)` 字节区间的逐行选区矩形（布局坐标），由 DirectWrite 的
    /// `HitTestTextRange` 生成，语义与 parley 的 `Selection::geometry_with` 对齐。
    pub fn selection_rects(&self, start: usize, end: usize) -> Result<Vec<Rect<f32>>, D2DError> {
        let text_len = self.text.len();
        let mut start = start.min(text_len);
        let mut end = end.min(text_len);
        while start > 0 && !self.text.is_char_boundary(start) {
            start -= 1;
        }
        while end < text_len && !self.text.is_char_boundary(end) {
            end += 1;
        }
        if start >= end {
            return Ok(Vec::new());
        }

        // UTF-8 字节索引 -> UTF-16 位置
        let mut utf16_start = 0u32;
        let mut utf16_end = 0u32;
        let mut utf8_index = 0usize;
        while utf8_index < end && utf8_index < text_len {
            let c = self.text[utf8_index..].chars().next().unwrap();
            if utf8_index < start {
                utf16_start += c.len_utf16() as u32;
            }
            utf16_end += c.len_utf16() as u32;
            utf8_index += c.len_utf8();
        }

        self.ensure_layout()?;
        let layout = self.dwrite_layout()?;
        unsafe {
            let mut count = 0u32;
            let length = utf16_end - utf16_start;
            // 空缓冲区用于查询所需数量：DirectWrite 返回 E_NOT_SUFFICIENT_BUFFER 并写入数量。
            let _ = layout.HitTestTextRange(utf16_start, length, 0.0, 0.0, None, &mut count);
            if count == 0 {
                return Ok(Vec::new());
            }
            let mut metrics = vec![DWRITE_HIT_TEST_METRICS::default(); count as usize];
            layout.HitTestTextRange(
                utf16_start,
                length,
                0.0,
                0.0,
                Some(&mut metrics),
                &mut count,
            )?;
            metrics.truncate(count as usize);
            Ok(metrics
                .iter()
                .map(|m| Rect {
                    x: m.left,
                    y: m.top,
                    w: m.width,
                    h: m.height,
                })
                .collect())
        }
    }
}

impl LayoutText for D2DTextLayout {
    type Error = D2DError;
    type Brush = D2DBrush;
    type TextFormat = D2DTextFormat;

    fn create_text_layout(text: String, bounds: Rect<f32>) -> Self {
        Self::new(text, bounds, D2DTextFormat::default())
    }

    fn set_font_size(&mut self, size: f32) {
        self.default_font.set_size(size);
        self.mark_dirty();
    }

    fn set_default_text_format(&mut self, text_format: Self::TextFormat) {
        self.default_text_format = text_format;
        self.mark_dirty();
    }

    fn set_left(&mut self, left: f32) {
        // 绘制原点只由 DrawTextLayout 的 Vector2 使用，不属于 IDWriteTextLayout 的内容，
        // 位置变化无需重建布局（与 base parley 实现一致）。
        self.bounds.x = left;
    }

    fn set_top(&mut self, top: f32) {
        self.bounds.y = top;
    }

    fn set_width(&mut self, width: f32) {
        self.bounds.w = width;
        self.mark_dirty();
    }

    fn set_height(&mut self, height: f32) {
        self.bounds.h = height;
        self.mark_dirty();
    }

    fn set_text(&mut self, text: String) {
        self.text = text;
        self.mark_dirty();
    }

    fn set_chunks(&mut self, chunks: Option<Vec<TextChunk<Self::Brush, Self::TextFormat>>>) {
        self.chunks = chunks;
        self.mark_dirty();
    }

    fn bounds(&self) -> Rect<f32> {
        self.bounds
    }

    fn measure_text(&self) -> Result<(f32, f32), Self::Error> {
        self.ensure_layout()?;
        let layout = self.dwrite_layout()?;

        unsafe {
            let mut metrics = DWRITE_TEXT_METRICS::default();
            layout.GetMetrics(&mut metrics)?;
            Ok((metrics.width, metrics.height))
        }
    }

    fn hit_test_point(&self, x: f32, y: f32) -> Result<Option<HitTestResult>, Self::Error> {
        self.ensure_layout()?;
        let layout = self.dwrite_layout()?;

        unsafe {
            let mut is_trailing = BOOL(0);
            let mut is_inside = BOOL(0);
            let mut metrics = DWRITE_HIT_TEST_METRICS::default();

            layout.HitTestPoint(x, y, &mut is_trailing, &mut is_inside, &mut metrics)?;

            // 将 UTF-16 位置转换回 UTF-8
            let mut utf8_index = 0;
            let mut utf16_index = 0;

            while utf16_index < metrics.textPosition as usize && utf8_index < self.text.len() {
                let c = self.text[utf8_index..].chars().next().unwrap();
                utf16_index += c.len_utf16();
                utf8_index += c.len_utf8();
            }

            Ok(Some(HitTestResult {
                global_index: utf8_index,
                line: 0,                 // 暂时简化
                line_offset: utf8_index, // 暂时简化
                is_trailing: is_trailing.as_bool(),
                bounds: Some(Rect {
                    x: metrics.left,
                    y: metrics.top,
                    w: metrics.width,
                    h: metrics.height,
                }),
                is_inside: is_inside.as_bool(),
            }))
        }
    }

    fn hit_test_text_position(
        &self,
        text_index: usize,
        trailing: bool,
    ) -> Result<(f32, f32), Self::Error> {
        self.ensure_layout()?;
        let layout = self.dwrite_layout()?;

        // 将 UTF-8 索引转换为 UTF-16
        let mut utf16_index = 0;
        let mut utf8_index = 0;

        while utf8_index < text_index && utf8_index < self.text.len() {
            let c = self.text[utf8_index..].chars().next().unwrap();
            utf16_index += c.len_utf16();
            utf8_index += c.len_utf8();
        }

        unsafe {
            let mut x = 0.0f32;
            let mut y = 0.0f32;
            let mut metrics = DWRITE_HIT_TEST_METRICS::default();

            layout.HitTestTextPosition(
                utf16_index as u32,
                trailing,
                &mut x,
                &mut y,
                &mut metrics,
            )?;

            Ok((x, y))
        }
    }
}
