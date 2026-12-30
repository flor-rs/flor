use super::*;

#[cfg(all(test, target_os = "windows"))]
mod tests {
    use super::*;
    use flor_base::graphics::{Font, TextChunk};

    #[test]
    fn spread_changes_shadow_coverage_and_inset_preserves_glyph_alpha() {
        let mut renderer = TinySkiaRenderer::create(
            windows::Win32::Foundation::HWND::default(),
            128,
            64,
            false,
            Default::default(),
        )
        .unwrap();
        let font = TinySkiaFont::create("sans-serif").with_size(28.0);
        let brush = TinySkiaBrush::Solid(tiny_skia::Color::BLACK);
        let mut draw = |shadow| {
            renderer.default_pixmap.fill(tiny_skia::Color::TRANSPARENT);
            let options = TextDrawOptions {
                transform: None,
                shadow,
            };
            renderer
                .draw_text_ex(
                    "A",
                    &font,
                    &Default::default(),
                    12.0,
                    12.0,
                    100.0,
                    48.0,
                    &brush,
                    Some(&options),
                )
                .unwrap();
            renderer.default_pixmap.pixels().to_vec()
        };
        let original = draw(None);
        let shadow = graphics::Shadow {
            offset_x: 48.0,
            offset_y: 0.0,
            blur_radius: 0.0,
            spread: 0.0,
            color: Color::WHITE,
            inset: false,
        };
        let coverage = |pixels: Vec<PremultipliedColorU8>| {
            pixels.iter().map(|p| usize::from(p.red())).sum::<usize>()
        };
        let normal = coverage(draw(Some(shadow)));
        assert!(
            coverage(draw(Some(graphics::Shadow {
                spread: 1.5,
                ..shadow
            }))) > normal
        );
        assert!(
            coverage(draw(Some(graphics::Shadow {
                spread: -1.0,
                ..shadow
            }))) < normal
        );

        for blur_radius in [0.0, 2.0] {
            let inset = draw(Some(graphics::Shadow {
                inset: true,
                offset_x: 1.5,
                spread: 1.0,
                blur_radius,
                ..shadow
            }));
            assert!(inset.iter().any(|p| p.red() > 0));
            assert!(inset
                .iter()
                .zip(&original)
                .all(|(a, b)| a.alpha() == b.alpha()));
        }
    }

    #[test]
    fn explicit_white_chunk_and_offscreen_shadow_are_visible() {
        let mut renderer = TinySkiaRenderer::create(
            windows::Win32::Foundation::HWND::default(),
            96,
            48,
            false,
            Default::default(),
        )
        .unwrap();
        let font = TinySkiaFont::create("sans-serif").with_size(18.0);
        let mut layout = ParleyTextLayout::borrowed("AB", Rect::new(0.0, 0.0, 96.0, 48.0));
        layout.set_font(&font);
        layout.set_chunks(Some(vec![TextChunk {
            start: 1,
            length: 1,
            brush: TinySkiaBrush::Solid(tiny_skia::Color::WHITE),
            text_format: Default::default(),
        }]));
        let brush = TinySkiaBrush::Solid(tiny_skia::Color::BLACK);
        renderer.draw_layout_text_ex(&layout, &brush, None).unwrap();
        let pixels = renderer.default_pixmap.pixels();
        assert!(pixels.iter().any(|p| p.alpha() > 0 && p.red() == 0));
        assert!(pixels.iter().any(|p| p.red() > 0));

        layout.set_left(-96.0);
        for radius in [0.0, 2.0] {
            renderer.default_pixmap.fill(tiny_skia::Color::TRANSPARENT);
            let options = TextDrawOptions {
                transform: None,
                shadow: Some(graphics::Shadow {
                    offset_x: 104.5,
                    offset_y: 0.0,
                    blur_radius: radius,
                    spread: 0.0,
                    color: Color::WHITE,
                    inset: false,
                }),
            };
            renderer
                .draw_layout_text_ex(&layout, &brush, Some(&options))
                .unwrap();
            assert!(renderer
                .default_pixmap
                .pixels()
                .iter()
                .any(|p| p.alpha() > 0));
        }
    }

    #[test]
    fn text_clip_tracks_surface_size_and_restores_main_target() {
        let mut renderer = TinySkiaRenderer::create(
            windows::Win32::Foundation::HWND::default(),
            32,
            32,
            false,
            Default::default(),
        )
        .unwrap();
        renderer.push_clip((0.0, 0.0, 100.0, 48.0)).unwrap();
        let surface = renderer.create_surface(128, 64).unwrap();
        renderer.set_render_target(&surface).unwrap();
        renderer.push_clip((40.0, 0.0, 80.0, 48.0)).unwrap();

        let font = TinySkiaFont::create("sans-serif").with_size(16.0);
        let brush = TinySkiaBrush::Solid(tiny_skia::Color::WHITE);
        for transform in [None, Some(Transform2D::scale(1.0, 1.25))] {
            renderer.surface_pixmap[surface.id].fill(tiny_skia::Color::TRANSPARENT);
            let options = TextDrawOptions {
                transform,
                shadow: None,
            };
            renderer
                .draw_text_ex(
                    "Hello",
                    &font,
                    &Default::default(),
                    48.0,
                    0.0,
                    80.0,
                    48.0,
                    &brush,
                    Some(&options),
                )
                .unwrap();
            let pixmap = &renderer.surface_pixmap[surface.id];
            assert!(pixmap.pixels().iter().any(|p| p.alpha() > 0));
            assert!(pixmap
                .pixels()
                .chunks(128)
                .all(|row| row[100..].iter().all(|p| p.alpha() == 0)));
        }
        renderer.pop_clip(None).unwrap();
        renderer.reset_render_target().unwrap();
        let clip = renderer.active_clip.as_ref().unwrap();
        assert_eq!((clip.width(), clip.height()), (32, 32));
    }
}

impl TinySkiaRenderer {
    /// 文本绘制入口：先绘制阴影，再绘制正文。
    pub(super) fn draw_layout_text_impl<'a>(
        &mut self,
        layout_text: &ParleyTextLayout<'a, TinySkiaBrush>,
        brush: &TinySkiaBrush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), TinySkiaError> {
        let transform = self.get_options_transform(options);

        // 仅主画布使用屏幕裁剪矩形。
        let clip_view = if !self.clip_suspended && self.current_render_target.is_none() {
            self.clip_rect_stack.last().copied()
        } else {
            None
        };

        // 分别借用字形缓存和渲染目标，避免重复借用整个 Renderer。
        let glyph_cache = &mut self.glyph_cache;
        let gradient_scratch = &mut self.glyph_gradient_pixels;
        let affine_scratch = &mut self.glyph_affine_pixels;
        let clip = self.active_clip.as_ref();
        let mut target = self
            .current_render_target
            .and_then(|id| self.surface_pixmap.get_mut(id))
            .unwrap_or(&mut self.default_pixmap)
            .as_mut();

        if let Some(shadow) = options.and_then(|opts| opts.shadow.as_ref()) {
            if shadow.color.a != 0
                && shadow.blur_radius.is_finite()
                && shadow.offset_x.is_finite()
                && shadow.offset_y.is_finite()
                && shadow.spread.is_finite()
                && [
                    transform.sx,
                    transform.sy,
                    transform.kx,
                    transform.ky,
                    transform.tx,
                    transform.ty,
                ]
                .iter()
                .all(|v| v.is_finite())
                && transform.invert().is_some()
            {
                // 半径为零时仍绘制硬阴影；正半径至少模糊一个像素。
                let radius = if shadow.blur_radius > 0.0 {
                    shadow.blur_radius.round().max(1.0) as u32
                } else {
                    0
                };

                // fast_gaussian_next 是有限支撑的模糊；为其三次积分核及
                // 小数平移的双线性采样保留足够的源像素，不依赖字体度量。
                let spread = if shadow.inset {
                    -shadow.spread
                } else {
                    shadow.spread
                };
                let extent = spread.abs().ceil() as usize;
                let pad = radius
                    .checked_mul(3)
                    .and_then(|r| r.checked_add(2))
                    .ok_or(TinySkiaError::CreateSurfaceError)? as usize;

                let pad = pad
                    .checked_add(extent)
                    .ok_or(TinySkiaError::CreateSurfaceError)?;

                // 使用实际目标像素范围及裁剪遮罩的外接矩形。
                let mut left = 0.0f64;
                let mut top = 0.0f64;
                let mut right = f64::from(target.width());
                let mut bottom = f64::from(target.height());
                if let Some(mask) = clip {
                    right = right.min(f64::from(mask.width()));
                    bottom = bottom.min(f64::from(mask.height()));
                    if let Some((l, t, r, b)) = clip_view {
                        if [l, t, r, b].iter().all(|v| v.is_finite()) {
                            left = left.max(f64::from(l).floor());
                            top = top.max(f64::from(t).floor());
                            right = right.min(f64::from(r).ceil());
                            bottom = bottom.min(f64::from(b).ceil());
                        }
                    }
                }
                if left >= right || top >= bottom {
                    return Ok(());
                }

                // 正文需要目标视口，阴影需要反向平移后的视口及卷积边距。
                // 取两者并集，即使正文完全在屏幕外也不会遗漏可见阴影。
                // 整数偏移的硬阴影没有卷积核，也不需要采样边距。
                let sampling_pad = if radius == 0
                    && extent == 0
                    && shadow.offset_x.fract() == 0.0
                    && shadow.offset_y.fract() == 0.0
                {
                    0.0
                } else {
                    pad as f64
                };
                let offset_x = f64::from(shadow.offset_x);
                let offset_y = f64::from(shadow.offset_y);
                let origin_x = left.min(left - offset_x - sampling_pad).floor();
                let origin_y = top.min(top - offset_y - sampling_pad).floor();
                let end_x = right.max(right - offset_x + sampling_pad).ceil();
                let end_y = bottom.max(bottom - offset_y + sampling_pad).ceil();

                // 源区域仅是可写范围，不作为分配尺寸。
                // 第一个实际可见字形出现时才分配，并按真实位图几何扩展。
                let layer = &mut self.text_effect_pixmap;
                layer.begin((origin_x, origin_y, end_x, end_y))?;
                Self::draw_layout_text_to_target::<true>(
                    glyph_cache,
                    gradient_scratch,
                    affine_scratch,
                    &mut target,
                    None,
                    None,
                    layout_text,
                    brush,
                    transform,
                    Some(&mut *layer),
                )?;

                let Some((source, origin_x, origin_y, (ix0, iy0, ix1, iy1))) = layer.image() else {
                    return Ok(());
                };
                let width = source.width();
                let height = source.height();
                let source_pixels = source.pixels();
                let stride = width as usize;
                let shadow_color = shadow.color.to_tiny_skia().to_color_u8().premultiply();

                // RGBA 仅容纳真实正文，模糊边缘独立分配在 Alpha 中。
                let blur_pad = if radius == 0 { extent } else { pad };
                let ink_w = ix1 - ix0;
                let ink_h = iy1 - iy0;
                let border = blur_pad
                    .checked_mul(2)
                    .ok_or(TinySkiaError::CreateSurfaceError)?;
                let sw = ink_w
                    .checked_add(border)
                    .ok_or(TinySkiaError::CreateSurfaceError)?;
                let sh = ink_h
                    .checked_add(border)
                    .ok_or(TinySkiaError::CreateSurfaceError)?;
                let shadow_x = f64::from(origin_x) + ix0 as f64 - blur_pad as f64 + offset_x;
                let shadow_y = f64::from(origin_y) + iy0 as f64 - blur_pad as f64 + offset_y;

                if radius == 0 && extent == 0 && !shadow.inset {
                    // 整数硬阴影可以沿用正文行跨度直接混合，一个像素只读一次 Alpha。
                    let dx = f64::from(origin_x) + offset_x;
                    let dy = f64::from(origin_y) + offset_y;
                    if dx.fract() == 0.0
                        && dy.fract() == 0.0
                        && dx >= f64::from(i32::MIN)
                        && dx <= f64::from(i32::MAX)
                        && dy >= f64::from(i32::MIN)
                        && dy <= f64::from(i32::MAX)
                    {
                        let dx = dx as i32;
                        let dy = dy as i32;
                        let x0 =
                            ix0.max((left as i64 - i64::from(dx)).clamp(0, width as i64) as usize);
                        let y0 =
                            iy0.max((top as i64 - i64::from(dy)).clamp(0, height as i64) as usize);
                        let x1 =
                            ix1.min((right as i64 - i64::from(dx)).clamp(0, width as i64) as usize);
                        let y1 = iy1
                            .min((bottom as i64 - i64::from(dy)).clamp(0, height as i64) as usize);
                        if x0 < x1 && y0 < y1 {
                            Self::blend_glyph_rows(
                                &mut target,
                                clip,
                                stride,
                                dx,
                                dy,
                                (x0, y0, x1, y1),
                                |idx| (shadow_color, source_pixels[idx].alpha() as f32),
                            );
                        }
                    } else {
                        // 小数硬阴影只插值正文 Alpha，不创建额外缓冲。
                        Self::blend_text_shadow(
                            &mut target,
                            clip,
                            (sw, sh),
                            (shadow_x, shadow_y),
                            shadow_color,
                            |idx| source_pixels[(iy0 + idx / sw) * stride + ix0 + idx % sw].alpha(),
                        );
                    }
                } else {
                    // Alpha 的独立透明边距不需要在 RGBA 图层上扩容。
                    let alpha_count = sw
                        .checked_mul(sh)
                        .filter(|n| {
                            *n <= TEXT_SHADOW_ALPHA_MAX_BYTES
                                && sw <= u32::MAX as usize
                                && sh <= u32::MAX as usize
                        })
                        .ok_or(TinySkiaError::CreateSurfaceError)?;
                    let alpha = &mut self.text_shadow_alpha;
                    alpha
                        .prepare(alpha_count)
                        .map_err(|_| TinySkiaError::CreateSurfaceError)?;
                    for y in 0..ink_h {
                        let src = (iy0 + y) * stride + ix0;
                        let dst = (y + blur_pad) * sw + blur_pad;
                        for (dst, src) in alpha[dst..dst + ink_w]
                            .iter_mut()
                            .zip(&source_pixels[src..src + ink_w])
                        {
                            *dst = src.alpha();
                        }
                    }
                    if extent > 0 {
                        Self::spread_alpha(alpha, sw, sh, spread);
                    }
                    if radius > 0 {
                        let mut image = libblur::BlurImageMut::borrow(
                            &mut alpha[..],
                            sw as u32,
                            sh as u32,
                            libblur::FastBlurChannels::Plane,
                        );
                        let threading = if alpha_count <= 256 * 1024 {
                            libblur::ThreadingPolicy::Single
                        } else {
                            libblur::ThreadingPolicy::Adaptive
                        };
                        libblur::fast_gaussian_next(
                            &mut image,
                            libblur::AnisotropicRadius::new(radius),
                            threading,
                            libblur::EdgeMode2D::new(libblur::EdgeMode::Clamp),
                        )?;
                    }
                    if !shadow.inset {
                        Self::blend_text_shadow(
                            &mut target,
                            clip,
                            (sw, sh),
                            (shadow_x, shadow_y),
                            shadow_color,
                            |idx| alpha[idx],
                        );
                    }
                }

                // 仅合成真正绘制到的正文区域，不复制 RGBA，也不重跑字形循环。
                // 正文原点是整数像素，直接使用原有预乘 Source Over 混合。
                let x0 =
                    ix0.max((left as i64 - i64::from(origin_x)).clamp(0, width as i64) as usize);
                let y0 =
                    iy0.max((top as i64 - i64::from(origin_y)).clamp(0, height as i64) as usize);
                let x1 =
                    ix1.min((right as i64 - i64::from(origin_x)).clamp(0, width as i64) as usize);
                let y1 =
                    iy1.min((bottom as i64 - i64::from(origin_y)).clamp(0, height as i64) as usize);
                if x0 < x1 && y0 < y1 {
                    let alpha = &self.text_shadow_alpha;
                    Self::blend_glyph_rows(
                        &mut target,
                        clip,
                        stride,
                        origin_x,
                        origin_y,
                        (x0, y0, x1, y1),
                        |idx| {
                            let pixel = source_pixels[idx];
                            if !shadow.inset || pixel.alpha() == 0 {
                                return (pixel, 255.0);
                            }
                            let x = (idx % stride - ix0 + blur_pad) as f64 - offset_x;
                            let y = (idx / stride - iy0 + blur_pad) as f64 - offset_y;
                            let coverage = 255.0 - Self::sample_alpha(sw, sh, x, y, |i| alpha[i]);
                            // Source Atop 只改变正文颜色，保留抗锯齿边缘的原始透明度。
                            let factor = coverage / 255.0;
                            let keep = 1.0 - factor * f32::from(shadow_color.alpha()) / 255.0;
                            let tint = factor * f32::from(pixel.alpha()) / 255.0;
                            let mix = |base: u8, shadow: u8| {
                                (f32::from(base) * keep + f32::from(shadow) * tint).round() as u8
                            };
                            let shaded = PremultipliedColorU8::from_rgba(
                                mix(pixel.red(), shadow_color.red()),
                                mix(pixel.green(), shadow_color.green()),
                                mix(pixel.blue(), shadow_color.blue()),
                                pixel.alpha(),
                            )
                            .unwrap_or(pixel);
                            (shaded, 255.0)
                        },
                    );
                }
                return Ok(());
            }
        }

        // 无阴影（或无效阴影参数）时保持直接绘制路径，
        // 直接写入渲染目标，不创建临时 Pixmap、不复制像素。
        Self::draw_layout_text_to_target::<false>(
            glyph_cache,
            gradient_scratch,
            affine_scratch,
            &mut target,
            clip,
            clip_view,
            layout_text,
            brush,
            transform,
            None,
        )
    }

    // 两次一维滑动极值实现方形扩张或收缩，按半径的小数部分插值。
    fn spread_alpha(alpha: &mut [u8], width: usize, height: usize, spread: f32) {
        use std::collections::VecDeque;
        let radius = spread.abs().floor() as usize;
        let fraction = spread.abs().fract();
        let mut line = Vec::with_capacity(width.max(height));
        let mut window = VecDeque::new();
        for (count, len, step, stride) in [(height, width, 1, width), (width, height, width, 1)] {
            for row in 0..count {
                let start = row * stride;
                line.clear();
                line.extend((0..len).map(|i| alpha[start + i * step]));
                window.clear();
                let mut next = 0;
                for i in 0..len {
                    let left = i.saturating_sub(radius);
                    let right = (i + radius).min(len - 1);
                    while window.front().is_some_and(|&index| index < left) {
                        window.pop_front();
                    }
                    while next <= right {
                        while window.back().is_some_and(|&index| {
                            if spread > 0.0 {
                                line[index] <= line[next]
                            } else {
                                line[index] >= line[next]
                            }
                        }) {
                            window.pop_back();
                        }
                        window.push_back(next);
                        next += 1;
                    }
                    let value = line[window[0]];
                    let outer = if spread > 0.0 {
                        value
                            .max(line[left.saturating_sub(1)])
                            .max(line[(right + 1).min(len - 1)])
                    } else {
                        value
                            .min(line[left.saturating_sub(1)])
                            .min(line[(right + 1).min(len - 1)])
                    };
                    alpha[start + i * step] = (f32::from(value) * (1.0 - fraction)
                        + f32::from(outer) * fraction)
                        .round() as u8;
                }
            }
        }
    }

    fn sample_alpha(
        width: usize,
        height: usize,
        x: f64,
        y: f64,
        sample: impl Fn(usize) -> u8,
    ) -> f32 {
        if x <= -1.0 || y <= -1.0 || x >= width as f64 || y >= height as f64 {
            return 0.0;
        }
        let ix = x.floor() as isize;
        let iy = y.floor() as isize;
        let fx = (x - ix as f64) as f32;
        let fy = (y - iy as f64) as f32;
        let at = |x: isize, y: isize| {
            if x >= 0 && y >= 0 && x < width as isize && y < height as isize {
                f32::from(sample(y as usize * width + x as usize))
            } else {
                0.0
            }
        };
        let top = at(ix, iy) * (1.0 - fx) + at(ix + 1, iy) * fx;
        let bottom = at(ix, iy + 1) * (1.0 - fx) + at(ix + 1, iy + 1) * fx;
        top * (1.0 - fy) + bottom * fy
    }

    /// 将单通道阴影覆盖率与预乘阴影颜色混合到目标。
    /// 整数偏移直接采样，小数偏移只对 Alpha 做双线性插值。
    fn blend_text_shadow(
        target: &mut PixmapMut<'_>,
        clip: Option<&tiny_skia::Mask>,
        size: (usize, usize),
        position: (f64, f64),
        color: PremultipliedColorU8,
        sample: impl Fn(usize) -> u8,
    ) {
        let (width, height) = size;
        let (x, y) = position;
        if width == 0 || height == 0 || color.alpha() == 0 || !x.is_finite() || !y.is_finite() {
            return;
        }

        let floor_x = x.floor();
        let floor_y = y.floor();
        if floor_x < f64::from(i32::MIN)
            || floor_x > f64::from(i32::MAX)
            || floor_y < f64::from(i32::MIN)
            || floor_y > f64::from(i32::MAX)
        {
            return;
        }
        let dx = floor_x as i32;
        let dy = floor_y as i32;
        let fx = (x - floor_x) as f32;
        let fy = (y - floor_y) as f32;

        // 小数平移后，最外侧还可能有部分像素覆盖。
        let output_width = width + usize::from(fx != 0.0);
        let output_height = height + usize::from(fy != 0.0);

        // 混合循环只处理目标与裁剪遮罩内的区域。
        let mut target_width = target.width();
        let mut target_height = target.height();
        if let Some(mask) = clip {
            target_width = target_width.min(mask.width());
            target_height = target_height.min(mask.height());
        }

        let x0 = (-i64::from(dx)).clamp(0, output_width as i64) as usize;
        let y0 = (-i64::from(dy)).clamp(0, output_height as i64) as usize;
        let x1 = (i64::from(target_width) - i64::from(dx)).clamp(0, output_width as i64) as usize;
        let y1 = (i64::from(target_height) - i64::from(dy)).clamp(0, output_height as i64) as usize;

        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let area = (x0, y0, x1, y1);
        if fx == 0.0 && fy == 0.0 {
            // 常用整数偏移路径：每个像素只读取一次 Alpha。
            Self::blend_glyph_rows(target, clip, width, dx, dy, area, |idx| {
                (color, sample(idx) as f32)
            });
            return;
        }

        Self::blend_glyph_rows(target, clip, output_width, dx, dy, area, |idx| {
            let x = (idx % output_width) as f64 - f64::from(fx);
            let y = (idx / output_width) as f64 - f64::from(fy);
            (color, Self::sample_alpha(width, height, x, y, &sample))
        });
    }

    /// 将文字直接绘制到指定目标，阴影层和正文复用同一套字形绘制流程。
    fn draw_layout_text_to_target<'a, const GROW: bool>(
        glyph_cache: &mut GlyphCache,
        gradient_scratch: &mut ScratchBuffer,
        affine_scratch: &mut ScratchBuffer,
        target: &mut PixmapMut<'_>,
        clip: Option<&tiny_skia::Mask>,
        clip_view: Option<(f32, f32, f32, f32)>,
        layout_text: &ParleyTextLayout<'a, TinySkiaBrush>,
        brush: &TinySkiaBrush,
        transform: tiny_skia::Transform,
        mut growing: Option<&mut GrowingPixmap>,
    ) -> Result<(), TinySkiaError> {
        let bounds = layout_text.bounds();
        let layout = layout_text.layout();

        // 暂时保留原有段落垂直对齐逻辑。
        let total_h = layout.height();

        let vertical_offset = match layout_text.default_text_format().paragraph_alignment {
            ParagraphAlignment::Center if bounds.h > total_h => (bounds.h - total_h) * 0.5,

            ParagraphAlignment::Bottom if bounds.h > total_h => bounds.h - total_h,

            _ => 0.0,
        };

        // 拒绝无效或不可逆的变换。
        if ![
            transform.sx,
            transform.sy,
            transform.kx,
            transform.ky,
            transform.tx,
            transform.ty,
        ]
        .iter()
        .all(|v| v.is_finite())
            || transform.invert().is_none()
        {
            return Ok(());
        }

        let scale_x = transform.sx.hypot(transform.ky);
        let scale_y = transform.kx.hypot(transform.sy);

        let raster_scale = scale_x.max(scale_y);

        if !raster_scale.is_finite() || raster_scale <= 0.0 {
            return Ok(());
        }

        // 只有平移和正向等比缩放才能使用直接混合快速路径。
        let fast_transform = transform.kx == 0.0
            && transform.ky == 0.0
            && transform.sx > 0.0
            && transform.sy > 0.0
            && transform.sx == transform.sy;

        let default_brush = TinySkiaBrush::default();

        // 普通路径使用目标视口；特效路径使用反推的源区域。
        // const 泛型使普通路径不执行动态图层分支。
        let (view_l, view_t, view_r, view_b) = if GROW {
            let layer = growing
                .as_deref_mut()
                .ok_or(TinySkiaError::CreateSurfaceError)?;
            // Parley 尺寸只作为首次分配预测，不是裁剪条件。
            layer.set_hint(
                layout.width() * raster_scale,
                layout.height() * raster_scale,
            );
            layer.source_bounds()
        } else {
            let mut l = 0.0f64;
            let mut t = 0.0f64;
            let mut r = f64::from(target.width());
            let mut b = f64::from(target.height());
            if let Some(mask) = clip {
                r = r.min(f64::from(mask.width()));
                b = b.min(f64::from(mask.height()));
            }
            if let Some((cl, ct, cr, cb)) = clip_view {
                if [cl, ct, cr, cb].iter().all(|v| v.is_finite()) {
                    l = l.max(f64::from(cl.floor()));
                    t = t.max(f64::from(ct.floor()));
                    r = r.min(f64::from(cr.ceil()));
                    b = b.min(f64::from(cb.ceil()));
                }
            }
            (l, t, r, b)
        };

        // 有效视口为空时，整个文字都不可见。
        if view_l >= view_r || view_t >= view_b {
            return Ok(());
        }

        for line in layout.lines() {
            for item in line.items() {
                let parley::PositionedLayoutItem::GlyphRun(item) = item else {
                    continue;
                };

                let run = item.run();
                let font_data = run.font();
                let font_size = run.font_size();
                let coords = run.normalized_coords();

                let ppem = font_size * raster_scale;

                // 防止零字号、异常浮点及过大的栅格化尺寸。
                if !ppem.is_finite() || ppem <= 0.0 {
                    continue;
                }

                let ppem = ppem.min(GLYPH_MAX_PPEM);

                let ppem_key = (ppem * GLYPH_PPEM_QUANTIZATION).round().max(1.0) as u32;

                // 真实使用的光栅化比例，包含字号量化结果。
                let actual_raster_scale = (ppem_key as f32 / GLYPH_PPEM_QUANTIZATION) / font_size;

                let within_limit = font_size * raster_scale <= GLYPH_MAX_PPEM;
                let use_fast_path = fast_transform && within_limit;
                // Swash 的轮廓坐标 Y 轴向上，屏幕坐标 Y 轴向下。
                // 先变换轮廓再生成覆盖率，避免旋转一张已经栅格化的位图。
                let outline_transform = (!fast_transform && within_limit).then(|| {
                    [
                        transform.sx / actual_raster_scale,
                        -transform.ky / actual_raster_scale,
                        -transform.kx / actual_raster_scale,
                        transform.sy / actual_raster_scale,
                    ]
                });

                // 同一个 GlyphRun 共享的缓存键部分只计算一次。
                let run_key = GlyphKey::new(
                    font_data,
                    ppem_key,
                    coords,
                    run.synthesis().into(),
                    outline_transform,
                );

                let glyph_brush = if item.style().brush == default_brush {
                    brush
                } else {
                    &item.style().brush
                };

                // 同一个 Run 使用同一画笔。渐变 Paint 在首个可见字形时创建；
                // 后续正向等比路径只平移 Shader，不重复构造色标。
                let mut run_gradient_paint: Option<(Paint<'static>, i32, i32)> = None;

                if let Some(underline) = &item.style().underline {
                    let metrics = run.metrics();

                    let decoration_brush = if underline.brush == default_brush {
                        brush
                    } else {
                        &underline.brush
                    };

                    Self::draw_text_decoration::<GROW>(
                        target,
                        clip,
                        bounds.x + item.offset(),
                        bounds.y + vertical_offset + item.baseline(),
                        item.advance(),
                        underline.offset.unwrap_or(metrics.underline_offset),
                        underline.size.unwrap_or(metrics.underline_size),
                        decoration_brush,
                        transform,
                        growing.as_deref_mut(),
                    )?;
                }

                for glyph in item.positioned_glyphs() {
                    let Ok(glyph_id) = u16::try_from(glyph.id) else {
                        continue;
                    };

                    let glyph_x = bounds.x + glyph.x;

                    let glyph_y = bounds.y + vertical_offset + glyph.y;

                    // 只复制已经计算好的 Run 缓存键，
                    // 不重新计算字号及可变字体哈希。
                    let mut pt = tiny_skia::Point::from_xy(glyph_x, glyph_y);
                    transform.map_point(&mut pt);
                    if !pt.x.is_finite() || !pt.y.is_finite() {
                        continue;
                    }
                    let phase = if outline_transform.is_some() {
                        // 以 1/4 像素分档，保留旋转后基线的小数位置。
                        pt.x = (pt.x * 4.0).round() * 0.25;
                        pt.y = (pt.y * 4.0).round() * 0.25;
                        [
                            (pt.x.fract().rem_euclid(1.0) * 4.0) as u8,
                            (pt.y.fract().rem_euclid(1.0) * 4.0) as u8,
                        ]
                    } else {
                        [0, 0]
                    };
                    let key = run_key.with_glyph_id(glyph_id, phase);

                    let Some(image) = glyph_cache.get(font_data, key, coords) else {
                        continue;
                    };

                    if image.placement.width == 0 || image.placement.height == 0 {
                        continue;
                    }

                    // 位图字形没有轮廓，仍需通过仿射采样处理。
                    let transformed_outline = outline_transform.is_some()
                        && !matches!(image.source, SwashSource::ColorBitmap(_));
                    if use_fast_path || transformed_outline {
                        let ix = if transformed_outline {
                            pt.x.floor()
                        } else {
                            pt.x.round()
                        } as i32;
                        let iy = if transformed_outline {
                            pt.y.floor()
                        } else {
                            pt.y.round()
                        } as i32;

                        let dx = ix.saturating_add(image.placement.left);

                        let dy = iy.saturating_sub(image.placement.top);

                        // 精确字形包围盒剔除。
                        let gx0 = f64::from(dx);
                        let gy0 = f64::from(dy);
                        let gx1 = gx0 + f64::from(image.placement.width);
                        let gy1 = gy0 + f64::from(image.placement.height);
                        if gx1 <= view_l || gx0 >= view_r || gy1 <= view_t || gy0 >= view_b {
                            continue;
                        }

                        if GROW {
                            let layer = growing
                                .as_deref_mut()
                                .ok_or(TinySkiaError::CreateSurfaceError)?;
                            if let Some((mut pixmap, ox, oy)) =
                                layer.ensure_rect((gx0, gy0, gx1, gy1))?
                            {
                                // 图层位置可能变化；字形及渐变始终以屏幕坐标定位。
                                Self::blend_glyph_image(
                                    &mut pixmap,
                                    None,
                                    image,
                                    dx.saturating_sub(ox),
                                    dy.saturating_sub(oy),
                                    glyph_brush,
                                    transform,
                                    gradient_scratch,
                                    &mut run_gradient_paint,
                                    (ox, oy),
                                );
                            }
                        } else {
                            // 普通文字仍直接混合到当前目标，不经过临时图层。
                            Self::blend_glyph_image(
                                target,
                                clip,
                                image,
                                dx,
                                dy,
                                glyph_brush,
                                transform,
                                gradient_scratch,
                                &mut run_gradient_paint,
                                (0, 0),
                            );
                        }
                    } else {
                        // 通用仿射变换路径。
                        Self::draw_glyph_affine::<GROW>(
                            target,
                            clip,
                            image,
                            glyph_brush,
                            glyph_x,
                            glyph_y,
                            actual_raster_scale,
                            transform,
                            (view_l, view_t, view_r, view_b),
                            gradient_scratch,
                            affine_scratch,
                            growing.as_deref_mut(),
                        )?;
                    }
                }
                if let Some(strikethrough) = &item.style().strikethrough {
                    let metrics = run.metrics();

                    let decoration_brush = if strikethrough.brush == default_brush {
                        brush
                    } else {
                        &strikethrough.brush
                    };

                    Self::draw_text_decoration::<GROW>(
                        target,
                        clip,
                        bounds.x + item.offset(),
                        bounds.y + vertical_offset + item.baseline(),
                        item.advance(),
                        strikethrough.offset.unwrap_or(metrics.strikethrough_offset),
                        strikethrough.size.unwrap_or(metrics.strikethrough_size),
                        decoration_brush,
                        transform,
                        growing.as_deref_mut(),
                    )?;
                }
            }
        }
        Ok(())
    }

    /// 通用字形仿射变换路径。
    ///
    /// 先在局部 Pixmap 中生成已经着色的字形，
    /// 再由 tiny-skia 对字形图像应用完整变换。
    ///
    /// 普通平移和正向等比缩放不走此路径，
    /// 避免影响常规文字绘制性能。
    fn draw_glyph_affine<const GROW: bool>(
        target: &mut PixmapMut<'_>,
        clip: Option<&tiny_skia::Mask>,
        image: &SwashImage,
        brush: &TinySkiaBrush,
        glyph_x: f32,
        glyph_y: f32,
        raster_scale: f32,
        transform: tiny_skia::Transform,
        view: (f64, f64, f64, f64),
        gradient_scratch: &mut ScratchBuffer,
        affine_scratch: &mut ScratchBuffer,
        growing: Option<&mut GrowingPixmap>,
    ) -> Result<(), TinySkiaError> {
        // 给双线性采样留一圈透明像素，避免字形边缘被矩形边界硬切。
        let w = image.placement.width + 2;
        let h = image.placement.height + 2;

        // 把光栅化后的像素尺寸还原到布局坐标系。
        let inv_scale = 1.0 / raster_scale;

        // 字形局部 Pixmap 在布局坐标系中的起始位置。
        let left = glyph_x + (image.placement.left as f32 - 1.0) * inv_scale;

        let top = glyph_y - (image.placement.top as f32 + 1.0) * inv_scale;

        // 从字形局部像素坐标转换到布局坐标。
        let local_to_layout =
            tiny_skia::Transform::from_translate(left, top).pre_scale(inv_scale, inv_scale);

        // 将布局坐标中的画笔转换到字形局部坐标系。
        let Some(layout_to_local) = local_to_layout.invert() else {
            return Ok(());
        };

        // 字形局部坐标 -> 布局坐标 -> 屏幕坐标。
        let local_to_screen = transform.pre_concat(local_to_layout);

        // 先检查变换后的精确字形矩形，屏幕外不分配缓冲、不着色。
        let mut left = f32::INFINITY;
        let mut top = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut bottom = f32::NEG_INFINITY;
        for (x, y) in [
            (0.0, 0.0),
            (w as f32, 0.0),
            (0.0, h as f32),
            (w as f32, h as f32),
        ] {
            let mut point = tiny_skia::Point::from_xy(x, y);
            local_to_screen.map_point(&mut point);
            if !point.x.is_finite() || !point.y.is_finite() {
                return Ok(());
            }
            left = left.min(point.x);
            top = top.min(point.y);
            right = right.max(point.x);
            bottom = bottom.max(point.y);
        }

        // 双线性采样的保守外伸余量，随局部像素变换比例变化。
        let pad_x = local_to_screen.sx.abs() + local_to_screen.kx.abs() + 1.0;
        let pad_y = local_to_screen.ky.abs() + local_to_screen.sy.abs() + 1.0;
        let bounds = (
            f64::from(left) - f64::from(pad_x),
            f64::from(top) - f64::from(pad_y),
            f64::from(right) + f64::from(pad_x),
            f64::from(bottom) + f64::from(pad_y),
        );
        if bounds.2 <= view.0 || bounds.0 >= view.2 || bounds.3 <= view.1 || bounds.1 >= view.3 {
            return Ok(());
        }

        let Some(bytes) = (w as usize)
            .checked_mul(h as usize)
            .and_then(|n| n.checked_mul(4))
        else {
            return Ok(());
        };
        if affine_scratch.prepare(bytes).is_err() {
            return Ok(());
        }
        let Some(mut pixmap) = PixmapMut::from_bytes(affine_scratch, w, h) else {
            return Ok(());
        };

        // 在字形局部缓冲中着色。仿射路径的画笔变换逐字形变化，
        // 这里仅复用像素缓冲，不复用 Run 的屏幕坐标 Shader。
        Self::blend_glyph_image(
            &mut pixmap,
            None,
            image,
            1,
            1,
            brush,
            layout_to_local,
            gradient_scratch,
            &mut None,
            (0, 0),
        );

        let mut paint = PixmapPaint::default();
        paint.quality = tiny_skia::FilterQuality::Bilinear;

        // 应用完整变换，包含旋转、斜切、镜像及非等比缩放。
        if GROW {
            let layer = growing.ok_or(TinySkiaError::CreateSurfaceError)?;
            let rect = tiny_skia::Rect::from_xywh(0.0, 0.0, w as f32, h as f32)
                .ok_or(TinySkiaError::CreateSurfaceError)?;
            // 用实际传给 tiny-skia 的局部变换确认脏区，避免浮点舍入遗漏像素。
            if let Some((mut dst, local_transform)) = layer.ensure_transformed_rect(
                bounds,
                rect,
                local_to_screen,
                (f64::from(pad_x), f64::from(pad_y)),
            )? {
                dst.draw_pixmap(0, 0, pixmap.as_ref(), &paint, local_transform, None);
            }
        } else {
            target.draw_pixmap(0, 0, pixmap.as_ref(), &paint, local_to_screen, clip);
        }
        Ok(())
    }

    /// 绘制字体装饰线。
    fn draw_text_decoration<const GROW: bool>(
        target: &mut PixmapMut<'_>,
        clip: Option<&tiny_skia::Mask>,
        x: f32,
        baseline: f32,
        advance: f32,
        offset: f32,
        thickness: f32,
        brush: &TinySkiaBrush,
        transform: tiny_skia::Transform,
        growing: Option<&mut GrowingPixmap>,
    ) -> Result<(), TinySkiaError> {
        if advance <= 0.0 || thickness <= 0.0 {
            return Ok(());
        }

        // 字体度量中的 offset 以基线为基准，向上为正。
        let y = baseline - offset;

        let Some(rect) = tiny_skia::Rect::from_xywh(x, y, advance, thickness) else {
            return Ok(());
        };

        let mut paint = Paint::default();
        paint.anti_alias = true;

        Self::set_brush(brush, &mut paint);

        if GROW {
            // 装饰线使用实际矩形的变换结果，不依赖字体外伸估计。
            let mut left = f32::INFINITY;
            let mut top = f32::INFINITY;
            let mut right = f32::NEG_INFINITY;
            let mut bottom = f32::NEG_INFINITY;
            for (x, y) in [
                (rect.left(), rect.top()),
                (rect.right(), rect.top()),
                (rect.left(), rect.bottom()),
                (rect.right(), rect.bottom()),
            ] {
                let mut point = tiny_skia::Point::from_xy(x, y);
                transform.map_point(&mut point);
                if !point.x.is_finite() || !point.y.is_finite() {
                    return Ok(());
                }
                left = left.min(point.x);
                top = top.min(point.y);
                right = right.max(point.x);
                bottom = bottom.max(point.y);
            }
            // AA 像素边缘包含在脏区内。
            let layer = growing.ok_or(TinySkiaError::CreateSurfaceError)?;
            if let Some((mut dst, local_transform)) = layer.ensure_transformed_rect(
                (
                    f64::from(left) - 2.0,
                    f64::from(top) - 2.0,
                    f64::from(right) + 2.0,
                    f64::from(bottom) + 2.0,
                ),
                rect,
                transform,
                (2.0, 2.0),
            )? {
                dst.fill_rect(rect, &paint, local_transform, None);
            }
        } else {
            target.fill_rect(rect, &paint, transform, clip);
        }
        Ok(())
    }

    /// 将 Swash 字形图像混合到当前渲染目标。
    fn blend_glyph_image(
        target: &mut PixmapMut<'_>,
        clip: Option<&tiny_skia::Mask>,
        image: &SwashImage,
        dx: i32,
        dy: i32,
        brush: &TinySkiaBrush,
        transform: tiny_skia::Transform,
        gradient_scratch: &mut ScratchBuffer,
        run_gradient_paint: &mut Option<(Paint<'static>, i32, i32)>,
        screen_origin: (i32, i32),
    ) {
        let w = image.placement.width as usize;
        let h = image.placement.height as usize;

        if w == 0 || h == 0 {
            return;
        }

        // 计算有效目标尺寸，避免裁剪遮罩越界
        let (target_w, target_h) = match clip {
            Some(mask) => (
                target.width().min(mask.width()),
                target.height().min(mask.height()),
            ),
            None => (target.width(), target.height()),
        };

        // 在循环外计算字形与目标的相交区域。
        // 使用 i64 避免极端坐标下的整数溢出。
        let x0 = (-i64::from(dx)).clamp(0, w as i64) as usize;
        let y0 = (-i64::from(dy)).clamp(0, h as i64) as usize;

        let x1 = (i64::from(target_w) - i64::from(dx)).clamp(0, w as i64) as usize;

        let y1 = (i64::from(target_h) - i64::from(dy)).clamp(0, h as i64) as usize;

        if x0 >= x1 || y0 >= y1 {
            return;
        }

        let area = (x0, y0, x1, y1);

        // 纯色画笔提前转换为预乘格式。
        let solid = match brush {
            TinySkiaBrush::Solid(c) => Some(c.to_color_u8().premultiply()),
            TinySkiaBrush::Inherit | TinySkiaBrush::Gradient { .. } => None,
        };

        // 完全透明的纯色画笔无需执行后续操作。
        if solid.is_some_and(|color| color.alpha() == 0) {
            return;
        }

        // 渐变只生成可见区域的颜色，复用已有 RGBA 临时缓冲。
        let gradient_width = x1 - x0;
        let gradient_height = y1 - y0;
        let mut gradient_pixmap = None;

        if solid.is_none() {
            let Some(bytes) = gradient_width
                .checked_mul(gradient_height)
                .and_then(|n| n.checked_mul(4))
            else {
                return;
            };
            if gradient_scratch.prepare(bytes).is_err() {
                return;
            }
            let Some(mut pixmap) = PixmapMut::from_bytes(
                gradient_scratch,
                gradient_width as u32,
                gradient_height as u32,
            ) else {
                return;
            };

            // 可见矩形的屏幕原点；由于已裁剪至目标内，坐标安全。
            // 使用屏幕原点而不是动态图层的局部原点，扩容后渐变仍连续。
            let origin_x = (i64::from(dx) + x0 as i64 + i64::from(screen_origin.0)) as i32;
            let origin_y = (i64::from(dy) + y0 as i64 + i64::from(screen_origin.1)) as i32;
            let Some(rect) =
                tiny_skia::Rect::from_xywh(0.0, 0.0, gradient_width as f32, gradient_height as f32)
            else {
                return;
            };

            let (paint, last_x, last_y) = run_gradient_paint.get_or_insert_with(|| {
                let mut paint = Paint::default();
                Self::set_brush_with_transform(
                    brush,
                    &mut paint,
                    transform.post_translate(-(origin_x as f32), -(origin_y as f32)),
                );
                (paint, origin_x, origin_y)
            });

            // 整数平移保持与原来的局部 Shader 坐标一致。
            // 同一 Run 不再反复生成 GradientStop 集合。
            if *last_x != origin_x || *last_y != origin_y {
                let delta_x = i64::from(*last_x) - i64::from(origin_x);
                let delta_y = i64::from(*last_y) - i64::from(origin_y);
                paint.shader.transform(tiny_skia::Transform::from_translate(
                    delta_x as f32,
                    delta_y as f32,
                ));
                *last_x = origin_x;
                *last_y = origin_y;
            }
            pixmap.fill_rect(rect, paint, tiny_skia::Transform::identity(), None);
            gradient_pixmap = Some(pixmap);
        }

        // 未被裁剪的字形直接按原索引读取，只有部分可见的渐变字形
        // 需要把完整字形索引换算成临时颜色缓冲索引。
        let gradient = gradient_pixmap.as_ref().map(|p| p.as_ref());
        let gradient_pixels = gradient.as_ref().map(|p| p.pixels());
        let whole_glyph = x0 == 0 && y0 == 0 && x1 == w && y1 == h;
        let foreground = |idx: usize| {
            if let Some(color) = solid {
                return color;
            }
            if let Some(pixels) = gradient_pixels {
                let gradient_idx = if whole_glyph {
                    idx
                } else {
                    (idx / w - y0) * gradient_width + (idx % w - x0)
                };
                return pixels[gradient_idx];
            }
            PremultipliedColorU8::TRANSPARENT
        };

        let data = &image.data;

        // 字形类型判断移到逐像素循环之外。
        match image.content {
            SwashContent::Mask => {
                if let Some(color) = solid {
                    // 最常用的快速路径：灰度字形 + 纯色画笔。
                    Self::blend_glyph_rows(target, clip, w, dx, dy, area, |idx| {
                        (color, data[idx] as f32)
                    });
                } else {
                    // 灰度字形 + 渐变画笔。
                    Self::blend_glyph_rows(target, clip, w, dx, dy, area, |idx| {
                        (foreground(idx), data[idx] as f32)
                    });
                }
            }

            SwashContent::SubpixelMask => {
                // 当前渲染模式仍然是灰度 AA。
                // 子像素掩码异常出现时，退化为平均覆盖率。
                Self::blend_glyph_rows(target, clip, w, dx, dy, area, |idx| {
                    let i = idx * 4;

                    let coverage = (data[i] as f32 + data[i + 1] as f32 + data[i + 2] as f32) / 3.0;

                    (foreground(idx), coverage)
                });
            }

            SwashContent::Color => {
                // 彩色轮廓与彩色位图可能使用不同的 Alpha 格式。
                let premultiplied = matches!(image.source, SwashSource::ColorOutline(_));

                Self::blend_glyph_rows(target, clip, w, dx, dy, area, |idx| {
                    let color = Self::color_glyph_pixel(data, idx, premultiplied);

                    // 保留 Emoji 自身颜色，仅应用文字画笔透明度。
                    let opacity = foreground(idx).alpha() as f32;

                    (color, opacity)
                });
            }
        }
    }

    /// 遍历字形的可见区域并混合像素。
    ///
    /// sample：根据字形像素索引返回预乘颜色和覆盖率。
    /// 使用泛型闭包，让不同字形类型拥有独立的像素混合路径。
    #[inline]
    fn blend_glyph_rows(
        target: &mut PixmapMut<'_>,
        clip: Option<&tiny_skia::Mask>,
        glyph_width: usize,
        dx: i32,
        dy: i32,
        area: (usize, usize, usize, usize),
        mut sample: impl FnMut(usize) -> (PremultipliedColorU8, f32),
    ) {
        let (x0, y0, x1, y1) = area;
        let target_width = target.width() as usize;
        let pixels = target.pixels_mut();

        for y in y0..y1 {
            let py = (i64::from(dy) + y as i64) as usize;

            // 提前计算每一行的起始索引
            let src_row = y * glyph_width;
            let dst_row = py * target_width;

            let clip_row = clip.map(|mask| {
                let width = mask.width() as usize;
                let start = py * width;
                &mask.data()[start..start + width]
            });

            for x in x0..x1 {
                let px = (i64::from(dx) + x as i64) as usize;

                // 裁剪覆盖率
                let clip_alpha = match clip_row {
                    Some(row) => row[px] as f32 / 255.0,
                    None => 1.0,
                };

                if clip_alpha == 0.0 {
                    continue;
                }

                let (src, coverage) = sample(src_row + x);

                if coverage == 0.0 || src.alpha() == 0 {
                    continue;
                }

                let dst = &mut pixels[dst_row + px];

                *dst = Self::blend_glyph_pixel(*dst, src, coverage * clip_alpha);
            }
        }
    }

    /// 将 Swash 彩色字形像素转换成 tiny-skia 预乘格式。
    #[inline]
    fn color_glyph_pixel(
        data: &[u8],
        idx: usize,
        already_premultiplied: bool,
    ) -> PremultipliedColorU8 {
        let i = idx * 4;

        let r = data[i];
        let g = data[i + 1];
        let b = data[i + 2];
        let a = data[i + 3];

        if already_premultiplied {
            PremultipliedColorU8::from_rgba(r.min(a), g.min(a), b.min(a), a)
                .unwrap_or(PremultipliedColorU8::TRANSPARENT)
        } else {
            tiny_skia::ColorU8::from_rgba(r, g, b, a).premultiply()
        }
    }

    /// 预乘 Alpha 的 Source Over 混合。
    ///
    /// src：已经预乘的前景颜色，包含画笔自身的 Alpha。
    /// coverage：0..=255，包含字形覆盖率与裁剪覆盖率，
    /// 不再重复包含 src 自身的 Alpha。
    #[inline]
    pub(crate) fn blend_glyph_pixel(
        dst: PremultipliedColorU8,
        src: PremultipliedColorU8,
        coverage: f32,
    ) -> PremultipliedColorU8 {
        // 完全透明的源像素无需混合
        if coverage <= 0.0 || src.alpha() == 0 {
            return dst;
        }

        // 完全不透明的源像素直接覆盖
        if coverage >= 255.0 && src.alpha() == 255 {
            return src;
        }

        let coverage = coverage.clamp(0.0, 255.0) / 255.0;

        // 实际源透明度和目标颜色的保留比例
        let src_alpha = src.alpha() as f32 / 255.0 * coverage;
        let inv_alpha = 1.0 - src_alpha;

        // RGB 和 Alpha 均可直接在预乘空间进行混合
        let blend = |s: u8, d: u8| -> u8 {
            (s as f32 * coverage + d as f32 * inv_alpha)
                .round()
                .clamp(0.0, 255.0) as u8
        };

        PremultipliedColorU8::from_rgba(
            blend(src.red(), dst.red()),
            blend(src.green(), dst.green()),
            blend(src.blue(), dst.blue()),
            blend(src.alpha(), dst.alpha()),
        )
        .unwrap_or(PremultipliedColorU8::TRANSPARENT)
    }
}
