// use crate::error::TinySkiaError;
// use crate::types::{TinySkiaBrush, TinySkiaTextFormat};
// use flor_base::graphics::{HitTestResult, LayoutText, TextChunk};
// use flor_base::types::Rect;
// use parking_lot::RwLock;
// use parley::{Layout, LayoutContext};
// use std::sync::atomic::AtomicBool;
//
// type ParleyLayout = Layout<f32>;
//
//
// #[derive(Debug)]
// pub struct TinySkiaTextLayout1 {
//     text: String,
//     chunks: Option<Vec<TextChunk<TinySkiaBrush, TinySkiaTextFormat>>>,
//     bounds: Rect<f32>,
//     scale_factor: f32,
//     dirty: AtomicBool,
//     layout: RwLock<ParleyLayout>,
//     default_text_format: TinySkiaTextFormat,
//     dpi_scale: (f32, f32),
// }
//
// impl TinySkiaTextLayout1 {
//     pub fn create_text_layout(
//         text: String,
//         bounds: Rect<f32>,
//         scale_factor: f32,
//         default_text_format: TinySkiaTextFormat,
//     ) -> Self {
//         Self {
//             text,
//             chunks: None,
//             bounds,
//             scale_factor,
//             dirty: AtomicBool::new(true),
//             // 这里没有 FONT_SYSTEM 的引用，和默认字体大小
//             layout: RwLock::new(ParleyLayout::new()),
//             default_text_format,
//             dpi_scale: (0.0, 0.0),
//         }
//     }
//
//     pub fn mark_dirty(&self) {}
//
//     pub fn prepare_layout(&mut self, layout_context: &mut LayoutContext<f32>) -> ParleyLayout {
//         todo!()
//         // let mut font_content = FONT_CONTENT.lock();
//         // let mut parley_layout = layout_context.ranged_builder(&mut font_content, &self.text, self.scale_factor, true);
//         // parley_layout.build(&self.text)
//     }
// }
//
// impl LayoutText for TinySkiaTextLayout1 {
//     type Error = TinySkiaError;
//     type Brush = TinySkiaBrush;
//     type TextFormat = TinySkiaTextFormat;
//
//     fn set_font_size(&mut self, size: f32) {
//         // if self.default_text_format.font_size == size {
//         //     return;
//         // }
//         // self.default_text_format.font_size = size;
//         self.mark_dirty();
//     }
//
//     fn set_default_text_format(&mut self, default_text_format: Self::TextFormat) {
//         if self.default_text_format == default_text_format {
//             return;
//         }
//         self.default_text_format = default_text_format;
//         self.mark_dirty();
//     }
//
//     fn set_left(&mut self, left: f32) {
//         self.bounds.x = left;
//     }
//
//     fn set_top(&mut self, top: f32) {
//         self.bounds.y = top;
//     }
//
//     fn set_width(&mut self, width: f32) {
//         if self.bounds.w == width {
//             return;
//         }
//         self.bounds.w = width;
//         self.mark_dirty();
//     }
//
//     fn set_height(&mut self, height: f32) {
//         if self.bounds.h == height {
//             return;
//         }
//         self.bounds.h = height;
//         self.mark_dirty();
//     }
//
//     fn set_text(&mut self, text: String) {
//         if self.text == text {
//             return;
//         }
//         self.text = text;
//         self.mark_dirty();
//     }
//
//     fn set_chunks(&mut self, chunks: Option<Vec<TextChunk<Self::Brush, Self::TextFormat>>>) {
//         let unchanged = match (&self.chunks, &chunks) {
//             (None, None) => true,
//             (Some(current), Some(next)) => {
//                 current.len() == next.len()
//                     && current.iter().zip(next).all(|(current, next)| {
//                     current.start == next.start
//                         && current.length == next.length
//                         && current.brush == next.brush
//                         && current.text_format == next.text_format
//                 })
//             }
//             _ => false,
//         };
//         if unchanged {
//             return;
//         }
//         self.chunks = chunks;
//         self.mark_dirty();
//     }
//
//     fn bounds(&self) -> Rect<f32> {
//         self.bounds
//     }
//
//     fn measure_text(&self) -> Result<(f32, f32), Self::Error> {
//         // let layout = self.layout();
//         Ok((self.dpi_scale.0, self.dpi_scale.1))
//     }
//
//     fn hit_test_point(&self, x: f32, y: f32) -> Result<Option<HitTestResult>, Self::Error> {
//         // let layout = self.layout();
//         // if layout.is_empty() {
//         //     return Ok(None);
//         // }
//         // let offset_y = self.vertical_offset(&layout);
//         // let physical_x = x * self.dpi_scale.0;
//         // let physical_y = y * self.dpi_scale.1 - offset_y;
//         // let exact = Cluster::from_point_exact(&layout, physical_x, physical_y);
//         // let Some((cluster, side)) = exact
//         //     .clone()
//         //     .or_else(|| Cluster::from_point(&layout, physical_x, physical_y))
//         // else {
//         //     return Ok(None);
//         // };
//         // let range = cluster.text_range();
//         // let is_trailing = if cluster.is_rtl() {
//         //     side == ClusterSide::Left
//         // } else {
//         //     side == ClusterSide::Right
//         // };
//         // let cursor = Cursor::from_point(&layout, physical_x, physical_y);
//         // let global_index = cursor.index();
//         // let (line, line_offset) = layout
//         //     .lines()
//         //     .enumerate()
//         //     .find_map(|(line_index, line)| {
//         //         let line_range = line.text_range();
//         //         (global_index >= line_range.start && global_index <= line_range.end)
//         //             .then_some((line_index, global_index.saturating_sub(line_range.start)))
//         //     })
//         //     .unwrap_or((0, global_index));
//         //
//         // let start = Cursor::from_byte_index(&layout, range.start, Affinity::Downstream);
//         // let end = Cursor::from_byte_index(&layout, range.end, Affinity::Upstream);
//         // let bounds = Selection::new(start, end)
//         //     .geometry(&layout)
//         //     .first()
//         //     .map(|(bounds, _)| Rect {
//         //         x: bounds.x0 as f32 / self.dpi_scale.0,
//         //         y: (bounds.y0 as f32 + offset_y) / self.dpi_scale.1,
//         //         w: bounds.width() as f32 / self.dpi_scale.0,
//         //         h: bounds.height() as f32 / self.dpi_scale.1,
//         //     });
//
//         // Ok(Some(HitTestResult {
//         //     global_index,
//         //     line,
//         //     line_offset,
//         //     is_trailing,
//         //     bounds,
//         //     is_inside: exact.is_some(),
//         // }))
//         Ok(None)
//     }
//
//     fn hit_test_text_position(
//         &self,
//         text_index: usize,
//         trailing: bool,
//     ) -> Result<(f32, f32), Self::Error> {
//         // let layout = self.layout();
//         // if layout.is_empty() {
//         //     return Ok((0.0, 0.0));
//         // }
//         // let offset_y = self.vertical_offset(&layout);
//         // let index = if let Some(cluster) = Cluster::from_byte_index(&layout, text_index) {
//         //     if trailing {
//         //         cluster.text_range().end
//         //     } else {
//         //         cluster.text_range().start
//         //     }
//         // } else {
//         //     text_index
//         // };
//         // let affinity = if trailing {
//         //     Affinity::Upstream
//         // } else {
//         //     Affinity::Downstream
//         // };
//         // let geometry = Cursor::from_byte_index(&layout, index, affinity).geometry(&layout, 0.0);
//         // Ok((
//         //     geometry.x0 as f32 / self.dpi_scale.0,
//         //     (geometry.y0 as f32 + offset_y) / self.dpi_scale.1,
//         // ))
//         Ok((0.1, 0.1))
//     }
// }
//
// fn previous_char_boundary(text: &str, mut index: usize) -> usize {
//     while index > 0 && !text.is_char_boundary(index) {
//         index -= 1;
//     }
//     index
// }
