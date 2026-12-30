use crate::graphics::types::Brush;
use crate::graphics::{
    Font, HitTestResult, LayoutText, ParagraphAlignment, TextAlignment, TextChunk, TextTrimming,
    WordWrapping,
};
use crate::types::Rect;
use parking_lot::{Mutex, MutexGuard};
use parlance::{FontStyle, FontWeight, FontWidth};
use parley::{
    Affinity, Alignment, AlignmentOptions, Cluster, ClusterSide, Cursor, Layout, LayoutContext,
    LineHeight, Selection, StyleProperty, TextWrapMode, WordBreak,
};
use std::borrow::Cow;
use std::convert::Infallible;
use std::fmt::Debug;
use std::ops::Range;
use std::sync::atomic::{AtomicU8, AtomicUsize, Ordering};

use super::{ParleyTextFormat, PARLEY_FONT_CONTEXT};

/// 文本内容或样式变化：需要用 builder 重新创建布局
const DIRTY: u8 = 1 << 0;
/// 仅换行宽度变化：复用已有布局，直接调用 break_all_lines
const BREAK_ALL_LINES_DIRTY: u8 = 1 << 1;

/// 基于 parley 的文本布局。
///
/// 文本与样式由 `LayoutContext` shaping 生成 `Layout<B>`；其字形/画笔缓存由 parley 的
/// `FontContext` 与 swash 共享，后端只需按 `Layout::lines()` 绘制即可。
#[derive(Debug)]
pub struct ParleyTextLayout<'a, B: Brush + Clone + PartialEq + Default + Debug> {
    text: Cow<'a, str>,
    font_family: String,
    fallbacks: Vec<String>,
    visible_end: AtomicUsize,
    font_size: f32,
    font_weight: FontWeight,
    font_style: FontStyle,
    font_width: FontWidth,
    bounds: Rect<f32>,
    chunks: Option<Vec<TextChunk<B, ParleyTextFormat>>>,
    default_text_format: ParleyTextFormat,
    /// 合并脏标记，热路径只需一次原子加载即可短路
    state: AtomicU8,
    #[cfg(feature = "memory-font")]
    font_revision: std::sync::atomic::AtomicU64,
    layout: Mutex<Layout<B>>,
}

impl<'a, B: Brush + Clone + PartialEq + Default + Debug> ParleyTextLayout<'a, B> {
    /// 借用式构造：`draw_text` 的栈帧内使用，不复制文本。
    pub fn borrowed(text: &'a str, bounds: Rect<f32>) -> Self {
        Self {
            text: Cow::Borrowed(text),
            font_family: String::new(),
            fallbacks: Vec::new(),
            visible_end: AtomicUsize::new(0),
            font_size: 0.0,
            font_weight: FontWeight::default(),
            font_style: FontStyle::default(),
            font_width: FontWidth::default(),
            bounds,
            chunks: None,
            default_text_format: Default::default(),
            state: AtomicU8::new(DIRTY | BREAK_ALL_LINES_DIRTY),
            #[cfg(feature = "memory-font")]
            font_revision: Default::default(),
            layout: Mutex::new(Layout::new()),
        }
    }

    /// 根据脏标记决定：创建布局、刷新已有布局，或完全不碰布局。
    ///
    /// - `DIRTY`：文本内容/样式已变化，先用 builder 重新创建 `Layout`，再换行与对齐；
    /// - 仅 `BREAK_ALL_LINES_DIRTY`：复用现有 `Layout`，直接调用 `break_all_lines`；
    /// - 无标记且字体集合未变化：直接返回，不获取布局锁。
    pub fn refresh_build(&self) {
        if self.is_current() {
            return;
        }
        drop(self.refresh_build_inner());
    }

    fn is_current(&self) -> bool {
        #[cfg(feature = "memory-font")]
        if self.font_revision.load(Ordering::Relaxed)
            != super::font::FONT_REVISION.load(Ordering::Relaxed)
        {
            self.mark_rebuild();
        }
        self.state.load(Ordering::Acquire) == 0
    }

    /// 确保布局为最新状态并返回锁，供后端绘制使用（脏路径只加锁一次）。
    pub fn layout(&self) -> MutexGuard<'_, Layout<B>> {
        if self.is_current() {
            return self.layout.lock();
        }
        self.refresh_build_inner()
    }

    fn refresh_build_inner(&self) -> MutexGuard<'_, Layout<B>> {
        let flags = self.state.swap(0, Ordering::AcqRel);
        let need_rebuild = flags & DIRTY != 0;
        let need_rebreak = flags & BREAK_ALL_LINES_DIRTY != 0;

        // 仅在需要重建时才创建 LayoutContext 并访问全局 FontContext；
        // 仅断行变化时不需要 rebuild，直接对已有布局调用 break_all_lines。
        let new_layout = need_rebuild.then(|| self.create_layout(&self.text, self.text.len()));

        let mut layout = self.layout.lock();
        if let Some(new_layout) = new_layout {
            *layout = new_layout;
            #[cfg(feature = "memory-font")]
            self.font_revision.store(
                super::font::FONT_REVISION.load(Ordering::Relaxed),
                Ordering::Relaxed,
            );
        }
        if need_rebuild || need_rebreak {
            layout.break_all_lines(self.max_advance());
            let visible_end = self.trim_overflow(&mut layout);
            self.visible_end.store(visible_end, Ordering::Relaxed);
            let alignment = self.parley_alignment();
            // break_all_lines 会重置 line.metrics.offset，非 Start 对齐或 RTL 需重新 align。
            if alignment != Alignment::Start || layout.is_rtl() {
                layout.align(
                    alignment,
                    AlignmentOptions {
                        align_when_overflowing: true,
                    },
                );
            }
        }
        layout
    }

    pub fn text(&self) -> &str {
        self.text.as_ref()
    }

    pub fn chunks(&self) -> Option<&[TextChunk<B, ParleyTextFormat>]> {
        self.chunks.as_deref()
    }

    pub fn default_text_format(&self) -> &ParleyTextFormat {
        &self.default_text_format
    }

    /// 应用字体属性（family / size / weight / style / width），有变化才标记重建布局。
    pub fn set_font<F: Font>(&mut self, font: &F) {
        let mut changed = false;
        if self.font_family != font.family() {
            self.font_family.clear();
            self.font_family.push_str(font.family());
            changed = true;
        }
        if self.fallbacks != font.fallbacks() {
            self.fallbacks = font.fallbacks().to_vec();
            changed = true;
        }
        if self.font_size != font.size() {
            self.font_size = font.size();
            changed = true;
        }
        if self.font_weight != font.weight() {
            self.font_weight = font.weight();
            changed = true;
        }
        if self.font_style != font.style() {
            self.font_style = font.style();
            changed = true;
        }
        if self.font_width != font.width() {
            self.font_width = font.width();
            changed = true;
        }
        if changed {
            self.mark_rebuild();
        }
    }

    fn mark_rebuild(&self) {
        self.state.fetch_or(DIRTY, Ordering::Release);
    }

    fn mark_break_all_lines(&self) {
        self.state
            .fetch_or(BREAK_ALL_LINES_DIRTY, Ordering::Release);
    }

    /// 使用 `RangedBuilder` 从当前文本和样式创建尚未断行的布局。
    fn trim_overflow(&self, layout: &mut Layout<B>) -> usize {
        let trimming = self.default_text_format.text_trimming;
        let fits = |layout: &Layout<B>| {
            self.max_advance()
                .is_none_or(|width| layout.width() <= width)
                && (self.bounds.h <= 0.0 || layout.height() <= self.bounds.h)
        };
        if trimming == TextTrimming::None || fits(layout) {
            return self.text.len();
        }

        let word = matches!(trimming, TextTrimming::Word | TextTrimming::EllipsisWord);
        let suffix = if matches!(
            trimming,
            TextTrimming::EllipsisChar | TextTrimming::EllipsisWord
        ) {
            "..."
        } else {
            ""
        };
        // 按逻辑顺序搜索字形簇边界，避免拆开组合字符或连字。
        let mut ends = vec![0];
        for line in layout.lines() {
            for run in line.runs() {
                for cluster in run.clusters() {
                    if !word || cluster.is_word_boundary() {
                        let end = cluster.text_range().start;
                        ends.push(self.text[..end].trim_end().len());
                    }
                }
            }
        }
        ends.sort_unstable();
        ends.dedup();
        let mut low = 0;
        let mut high = ends.len();
        let mut best = None;
        while low < high {
            let mid = low + (high - low) / 2;
            let end = ends[mid];
            let mut text = self.text[..end].to_owned();
            text.push_str(suffix);
            let mut candidate = self.create_layout(&text, end);
            candidate.break_all_lines(self.max_advance());
            if fits(&candidate) {
                best = Some((end, candidate));
                low = mid + 1;
            } else {
                high = mid;
            }
        }
        if let Some((end, candidate)) = best {
            *layout = candidate;
            end
        } else {
            *layout = self.create_layout("", 0);
            layout.break_all_lines(self.max_advance());
            0
        }
    }

    fn create_layout(&self, text: &str, visible_end: usize) -> Layout<B> {
        let mut font_context = PARLEY_FONT_CONTEXT.write();
        // 全局 LAYOUT_CONTEXT 固定为 LayoutContext<[u8; 4]>，无法承载任意画笔类型 B，
        // 因此这里按 B 创建上下文；其初始化几乎无开销。
        let mut layout_context = LayoutContext::<B>::new();
        let mut builder = layout_context.ranged_builder(&mut font_context, text, 1.0, true);

        builder.push_default(StyleProperty::Brush(B::default()));
        // 优先用 set_font 指定的 family；没有时回退到 TextFormat 携带的内存字体族。
        if !self.fallbacks.is_empty() {
            let families: Vec<_> = std::iter::once(&self.font_family)
                .chain(&self.fallbacks)
                .flat_map(|name| parlance::FontFamilyName::parse_css_list(name).flatten())
                .collect();
            builder.push_default(StyleProperty::FontFamily(parley::FontFamily::List(
                Cow::Owned(families),
            )));
        } else if !self.font_family.is_empty() {
            builder.push_default(StyleProperty::FontFamily(self.font_family.as_str().into()));
        }
        if self.font_size > 0.0 {
            builder.push_default(StyleProperty::FontSize(self.font_size));
        }
        builder.push_default(StyleProperty::FontWeight(self.font_weight));
        builder.push_default(StyleProperty::FontStyle(self.font_style));
        builder.push_default(StyleProperty::FontWidth(self.font_width));
        if self.default_text_format.line_height > 0.0 {
            builder.push_default(StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                self.default_text_format.line_height,
            )));
        }
        let (wrap_mode, word_break) = self.wrap_properties(
            self.default_text_format.word_wrapping,
            self.default_text_format.text_alignment,
        );
        builder.push_default(StyleProperty::TextWrapMode(wrap_mode));
        builder.push_default(StyleProperty::WordBreak(word_break));

        // 对齐和段落对齐是布局级属性，chunk 只能通过 StyleProperty 覆盖字形与断行相关样式。
        if let Some(chunks) = &self.chunks {
            for chunk in chunks {
                let Some(range) = clamp_range(&self.text[..visible_end], chunk.start, chunk.length)
                else {
                    continue;
                };
                builder.push(StyleProperty::Brush(chunk.brush.clone()), range.clone());
                if chunk.text_format.line_height > 0.0 {
                    builder.push(
                        StyleProperty::LineHeight(LineHeight::FontSizeRelative(
                            chunk.text_format.line_height,
                        )),
                        range.clone(),
                    );
                }
                let (wrap_mode, word_break) = self.wrap_properties(
                    chunk.text_format.word_wrapping,
                    self.default_text_format.text_alignment,
                );
                builder.push(StyleProperty::TextWrapMode(wrap_mode), range.clone());
                builder.push(StyleProperty::WordBreak(word_break), range);
            }
        }

        builder.build(text)
    }

    fn wrap_properties(
        &self,
        wrapping: WordWrapping,
        alignment: TextAlignment,
    ) -> (TextWrapMode, WordBreak) {
        if alignment == TextAlignment::Justified && wrapping == WordWrapping::NoWrap {
            // 两端对齐需要软换行点来拉伸行，因此即使设置了 NoWrap 也允许按词换行。
            return (TextWrapMode::Wrap, WordBreak::Normal);
        }
        match wrapping {
            WordWrapping::NoWrap => (TextWrapMode::NoWrap, WordBreak::Normal),
            WordWrapping::Wrap => (TextWrapMode::Wrap, WordBreak::Normal),
            WordWrapping::Character => (TextWrapMode::Wrap, WordBreak::BreakAll),
        }
    }

    fn max_advance(&self) -> Option<f32> {
        (self.bounds.w > 0.0 && self.bounds.w.is_finite()).then_some(self.bounds.w)
    }

    fn parley_alignment(&self) -> Alignment {
        match self.default_text_format.text_alignment {
            TextAlignment::Start => Alignment::Start,
            TextAlignment::End => Alignment::End,
            TextAlignment::Center => Alignment::Center,
            TextAlignment::Justified => Alignment::Justify,
        }
    }

    /// 段落垂直对齐产生的 y 偏移（布局坐标 -> UI 坐标）。
    fn vertical_offset(&self, layout: &Layout<B>) -> f32 {
        let total_h = layout.height();
        let bounds_h = self.bounds.h;
        match self.default_text_format.paragraph_alignment {
            ParagraphAlignment::Center if bounds_h > total_h => (bounds_h - total_h) * 0.5,
            ParagraphAlignment::Bottom if bounds_h > total_h => bounds_h - total_h,
            _ => 0.0,
        }
    }

    /// `[start, end)` 字节区间的逐行选区矩形，坐标为布局坐标（已含段落垂直对齐偏移）。
    ///
    /// 由 parley 的 `Selection::geometry_with` 生成：自动处理软/硬换行、换行符占位、
    /// RTL、以及首尾行的部分高亮，调用方只需逐个加上 `bounds.x/y` 绘制即可。
    pub fn selection_rects(&self, start: usize, end: usize) -> Result<Vec<Rect<f32>>, Infallible> {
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

        let layout = self.layout();
        let offset_y = self.vertical_offset(&layout);
        let visible_end = self.visible_end.load(Ordering::Relaxed);
        if start >= visible_end {
            return Ok(Vec::new());
        }
        let anchor = Cursor::from_byte_index(&layout, start, Affinity::Downstream);
        let end = end.min(visible_end);
        let focus = Cursor::from_byte_index(&layout, end, Affinity::Upstream);
        let mut rects = Vec::new();
        Selection::new(anchor, focus).geometry_with(&layout, |rect, _| {
            rects.push(Rect {
                x: rect.x0 as f32,
                y: rect.y0 as f32 + offset_y,
                w: rect.width() as f32,
                h: rect.height() as f32,
            });
        });
        Ok(rects)
    }
}

///
/// 两个类型确认为线程级，
/// 用swash缓存，后端各自实现绘制
///
impl<'a, B: Brush + Clone + PartialEq + Default + Debug> LayoutText for ParleyTextLayout<'a, B> {
    /// 布局层不会失败，用 `Infallible` 明确表达而不是塞一个占位错误类型。
    type Error = Infallible;
    type Brush = B;
    type TextFormat = ParleyTextFormat;

    fn create_text_layout(text: String, bounds: Rect<f32>) -> Self {
        Self {
            text: Cow::Owned(text),
            font_family: String::new(),
            fallbacks: Vec::new(),
            visible_end: AtomicUsize::new(0),
            font_size: 0.0,
            font_weight: FontWeight::default(),
            font_style: FontStyle::default(),
            font_width: FontWidth::default(),
            bounds,
            chunks: None,
            default_text_format: Default::default(),
            state: AtomicU8::new(DIRTY | BREAK_ALL_LINES_DIRTY),
            #[cfg(feature = "memory-font")]
            font_revision: Default::default(),
            layout: Mutex::new(Layout::new()),
        }
    }

    fn set_font_size(&mut self, size: f32) {
        if self.font_size == size {
            return;
        }
        self.font_size = size;
        self.mark_rebuild();
    }

    fn set_default_text_format(&mut self, default_text_format: Self::TextFormat) {
        if self.default_text_format == default_text_format {
            return;
        }
        self.default_text_format = default_text_format;
        self.mark_rebuild();
    }

    fn set_left(&mut self, left: f32) {
        self.bounds.x = left;
    }

    fn set_top(&mut self, top: f32) {
        self.bounds.y = top;
    }

    fn set_width(&mut self, width: f32) {
        if self.bounds.w == width {
            return;
        }
        self.bounds.w = width;
        // 截断后的布局只保留可见前缀，尺寸变化时须从原文重建。
        if self.default_text_format.text_trimming == TextTrimming::None {
            self.mark_break_all_lines();
        } else {
            self.mark_rebuild();
        }
    }

    fn set_height(&mut self, height: f32) {
        if self.bounds.h == height {
            return;
        }
        self.bounds.h = height;
        if self.default_text_format.text_trimming != TextTrimming::None {
            self.mark_rebuild();
        }
    }

    fn set_text(&mut self, text: String) {
        if self.text.as_ref() == text.as_str() {
            return;
        }
        self.text = Cow::Owned(text);
        self.mark_rebuild();
    }

    fn set_chunks(&mut self, chunks: Option<Vec<TextChunk<Self::Brush, Self::TextFormat>>>) {
        let unchanged = match (&self.chunks, &chunks) {
            (None, None) => true,
            (Some(current), Some(next)) => {
                current.len() == next.len()
                    && current.iter().zip(next).all(|(current, next)| {
                        current.start == next.start
                            && current.length == next.length
                            && current.brush == next.brush
                            && current.text_format == next.text_format
                    })
            }
            _ => false,
        };
        if unchanged {
            return;
        }
        self.chunks = chunks;
        self.mark_rebuild();
    }

    fn bounds(&self) -> Rect<f32> {
        self.bounds
    }

    fn measure_text(&self) -> Result<(f32, f32), Self::Error> {
        let layout = self.layout();
        Ok((layout.width(), layout.height()))
    }

    fn hit_test_point(&self, x: f32, y: f32) -> Result<Option<HitTestResult>, Self::Error> {
        let layout = self.layout();
        if layout.is_empty() {
            return Ok(None);
        }

        let offset_y = self.vertical_offset(&layout);
        let local_y = y - offset_y;

        let exact = Cluster::from_point_exact(&layout, x, local_y);
        let nearest = exact
            .clone()
            .or_else(|| Cluster::from_point(&layout, x, local_y));

        // 点在布局之外（例如文本下方的空白）时 parley 的 Cluster::from_point 返回 None，
        // 但 Cursor::from_point 仍会给出最近的插入位置。这里必须返回这个位置，
        // 不能返回 None 让调用方沿用上一次的光标，否则拖选起点会漂到旧位置。
        let cursor = Cursor::from_point(&layout, x, local_y);
        let visible_end = self.visible_end.load(Ordering::Relaxed);
        // 命中字符的起始字节与插入点分开表示，后半边由 is_trailing 标记。
        let global_index = nearest
            .as_ref()
            .map_or(cursor.index(), |(cluster, _)| cluster.text_range().start)
            .min(visible_end);

        let is_trailing = nearest
            .as_ref()
            .map(|(cluster, side)| {
                if cluster.is_rtl() {
                    *side == ClusterSide::Left
                } else {
                    *side == ClusterSide::Right
                }
            })
            .unwrap_or(false);
        let line = nearest.as_ref().map_or_else(
            || layout.lines().count().saturating_sub(1),
            |(cluster, _)| cluster.path().line_index(),
        );
        let line_offset = layout.get(line).map_or(global_index, |line| {
            global_index.saturating_sub(line.text_range().start)
        });

        let mut bounds = None;
        if let Some((cluster, _)) = &nearest {
            let range = cluster.text_range();
            let start = Cursor::from_byte_index(&layout, range.start, Affinity::Downstream);
            let end = Cursor::from_byte_index(&layout, range.end, Affinity::Upstream);
            Selection::new(start, end).geometry_with(&layout, |rect, _| {
                if bounds.is_some() {
                    return;
                }
                bounds = Some(Rect {
                    x: rect.x0 as f32,
                    y: rect.y0 as f32 + offset_y,
                    w: rect.width() as f32,
                    h: rect.height() as f32,
                });
            });
        }

        Ok(Some(HitTestResult {
            global_index,
            line,
            line_offset,
            is_trailing,
            bounds,
            is_inside: exact.is_some(),
        }))
    }

    fn hit_test_text_position(
        &self,
        text_index: usize,
        trailing: bool,
    ) -> Result<(f32, f32), Self::Error> {
        let layout = self.layout();
        if layout.is_empty() {
            return Ok((0.0, 0.0));
        }

        let offset_y = self.vertical_offset(&layout);
        let mut index = text_index.min(self.text.len());
        while index > 0 && !self.text.is_char_boundary(index) {
            index -= 1;
        }
        let visible_end = self.visible_end.load(Ordering::Relaxed);
        index = index.min(visible_end);
        if trailing && index < visible_end {
            if let Some(cluster) = Cluster::from_byte_index(&layout, index) {
                index = cluster.text_range().end.min(visible_end);
            }
        }
        let affinity = if trailing {
            Affinity::Upstream
        } else {
            Affinity::Downstream
        };
        let geometry = Cursor::from_byte_index(&layout, index, affinity).geometry(&layout, 0.0);
        Ok((geometry.x0 as f32, geometry.y0 as f32 + offset_y))
    }
}

/// 将字节区间裁剪到文本长度内并吸附到合法的 UTF-8 字符边界。
fn clamp_range(text: &str, start: usize, length: usize) -> Option<Range<usize>> {
    let len = text.len();
    let mut range_start = start.min(len);
    let mut range_end = start.saturating_add(length).min(len);
    if range_start >= range_end {
        return None;
    }
    while range_start > 0 && !text.is_char_boundary(range_start) {
        range_start -= 1;
    }
    while range_end < len && !text.is_char_boundary(range_end) {
        range_end += 1;
    }
    (range_start < range_end).then_some(range_start..range_end)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Clone, PartialEq, Default, Debug)]
    struct TestBrush([u8; 4]);
    impl Brush for TestBrush {}

    fn state_of(layout: &ParleyTextLayout<'_, TestBrush>) -> u8 {
        layout.state.load(Ordering::SeqCst)
    }

    fn large_bounds() -> Rect<f32> {
        Rect::new(0.0, 0.0, 1000.0, 1000.0)
    }

    #[cfg(target_os = "windows")]
    #[test]
    fn missing_glyph_uses_first_matching_fallback() {
        use crate::graphics::parley::ParleyFont;
        let mut layout = ParleyTextLayout::<TestBrush>::borrowed("A中", large_bounds());
        let font = ParleyFont::create("Arial")
            .with_fallback("Microsoft YaHei")
            .with_fallback("SimSun");
        layout.set_font(&font);
        let layout = layout.layout();
        let line = layout.get(0).unwrap();
        let runs: Vec<_> = line.runs().collect();
        assert_eq!(runs.len(), 2);
        assert_ne!(runs[0].font().data.id(), runs[1].font().data.id());
        let mut expected = ParleyTextLayout::<TestBrush>::borrowed("中", large_bounds());
        expected.set_font(&ParleyFont::create("Microsoft YaHei"));
        let expected = expected.layout();
        let expected_run = expected.get(0).unwrap().runs().next().unwrap();
        assert_eq!(runs[1].font().data.id(), expected_run.font().data.id());
    }

    #[test]
    fn hit_test_round_trips_trailing_edge_of_first_cluster() {
        let mut layout = ParleyTextLayout::<TestBrush>::borrowed("ab", large_bounds());
        layout.set_font_size(16.0);
        let (left, y) = layout.hit_test_text_position(0, false).unwrap();
        let (right, _) = layout.hit_test_text_position(0, true).unwrap();
        assert!(right > left);
        let hit = layout
            .hit_test_point(left + (right - left) * 0.75, y + 1.0)
            .unwrap()
            .unwrap();
        assert_eq!(hit.global_index, 0);
        assert!(hit.is_trailing);
        assert_eq!(
            layout
                .hit_test_text_position(hit.global_index, hit.is_trailing)
                .unwrap(),
            (right, y)
        );
    }

    #[test]
    fn trimming_on_height_change_keeps_utf8_boundaries() {
        let text = "中文\n第二行";
        let mut layout = ParleyTextLayout::<TestBrush>::borrowed(text, large_bounds());
        layout.set_font_size(16.0);
        layout.set_default_text_format(ParleyTextFormat {
            text_trimming: TextTrimming::EllipsisChar,
            ..Default::default()
        });
        let height = layout.measure_text().unwrap().1;
        layout.set_height(height * 0.75);
        assert_eq!(layout.layout().lines().count(), 1);
        assert_eq!(layout.visible_end.load(Ordering::Relaxed), "中文".len());
        assert!(layout
            .selection_rects("中文".len(), text.len())
            .unwrap()
            .is_empty());
        layout.set_height(height);
        assert_eq!(layout.layout().lines().count(), 2);
    }

    #[test]
    fn trimming_preserves_source_and_reflows_on_resize() {
        let text = "hello world again";
        let mut layout = ParleyTextLayout::<TestBrush>::borrowed(text, large_bounds());
        layout.set_font_size(16.0);
        let mut format = ParleyTextFormat::default();
        format.word_wrapping = WordWrapping::NoWrap;
        format.text_trimming = TextTrimming::EllipsisWord;
        layout.set_default_text_format(format);
        let mut sample = layout.create_layout("hello...", 5);
        sample.break_all_lines(None);
        layout.set_width(sample.width() + 0.1);
        assert!(layout.measure_text().unwrap().0 <= layout.bounds().w);
        assert_eq!(layout.visible_end.load(Ordering::Relaxed), 5);
        assert_eq!(layout.layout().get(0).unwrap().text_range().end, 8);
        assert_eq!(layout.text(), text);
        layout.set_width(1000.0);
        assert_eq!(layout.layout().get(0).unwrap().text_range().end, text.len());
    }

    #[test]
    fn refresh_build_creates_then_leaves_layout_untouched() {
        let mut layout = ParleyTextLayout::<TestBrush>::create_text_layout(
            "Hello parley".into(),
            large_bounds(),
        );
        layout.set_font_size(16.0);
        assert_eq!(
            state_of(&layout),
            DIRTY | BREAK_ALL_LINES_DIRTY,
            "初始标记 + set_font_size 都应置脏"
        );

        layout.refresh_build();
        assert_eq!(state_of(&layout), 0);
        let (w, h) = {
            let guard = layout.layout.lock();
            assert!(!guard.is_empty());
            (guard.width(), guard.height())
        };
        assert!(w > 0.0 && h > 0.0);

        layout.refresh_build();
        assert_eq!(state_of(&layout), 0);
        let guard = layout.layout.lock();
        assert_eq!((guard.width(), guard.height()), (w, h));
    }

    #[test]
    fn refresh_build_rebreaks_on_width_change() {
        let mut layout = ParleyTextLayout::<TestBrush>::create_text_layout(
            "Hello parley layout".into(),
            large_bounds(),
        );
        layout.set_font_size(16.0);
        layout.refresh_build();
        let single_line_height = layout.layout.lock().height();

        layout.set_width(20.0);
        assert_eq!(state_of(&layout), BREAK_ALL_LINES_DIRTY);

        layout.refresh_build();
        assert_eq!(state_of(&layout), 0);
        let guard = layout.layout.lock();
        assert!(guard.len() > 1);
        assert!(guard.height() > single_line_height);
    }

    #[test]
    fn refresh_build_rebuilds_on_text_change() {
        let mut layout =
            ParleyTextLayout::<TestBrush>::create_text_layout("Hello".into(), large_bounds());
        layout.set_font_size(16.0);
        layout.refresh_build();
        let width_before = layout.layout.lock().width();

        layout.set_text("Hello world, this is a much longer text".into());
        assert_eq!(state_of(&layout), DIRTY);
        layout.refresh_build();
        assert_eq!(state_of(&layout), 0);
        assert!(layout.layout.lock().width() > width_before);
    }

    #[test]
    fn chunks_apply_brush_ranges() {
        let mut layout =
            ParleyTextLayout::<TestBrush>::create_text_layout("ABCD".into(), large_bounds());
        layout.set_font_size(16.0);
        let red = TestBrush([255, 0, 0, 255]);
        layout.set_chunks(Some(vec![TextChunk {
            brush: red.clone(),
            text_format: ParleyTextFormat::default(),
            start: 0,
            length: 2,
        }]));
        layout.refresh_build();
        assert!(layout.layout.lock().styles().iter().any(|s| s.brush == red));
    }

    #[test]
    fn set_font_applies_to_layout_and_marks_rebuild() {
        let font = crate::graphics::parley::ParleyFont::create("sans-serif").with_size(16.0);
        let mut layout = ParleyTextLayout::<TestBrush>::create_text_layout(
            "Hello parley".into(),
            large_bounds(),
        );
        layout.set_font(&font);
        layout.refresh_build();
        let width_16 = layout.layout.lock().width();
        assert!(width_16 > 0.0);
        assert_eq!(state_of(&layout), 0);

        // 相同字体不触发重建
        layout.set_font(&font);
        assert_eq!(state_of(&layout), 0);

        let font = crate::graphics::parley::ParleyFont::create("sans-serif")
            .with_size(32.0)
            .with_weight(FontWeight::BOLD)
            .with_style(FontStyle::Italic)
            .with_width(FontWidth::EXPANDED);
        layout.set_font(&font);
        assert_eq!(state_of(&layout), DIRTY);
        layout.refresh_build();
        assert_eq!(state_of(&layout), 0);
        assert!(layout.layout.lock().width() > width_16);

        let has_32px_run = layout
            .layout
            .lock()
            .lines()
            .any(|line| line.runs().any(|run| (run.font_size() - 32.0).abs() < 0.01));
        assert!(has_32px_run);
    }
}
