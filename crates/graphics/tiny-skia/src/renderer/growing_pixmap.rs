use super::TinySkiaError;
use tiny_skia::{PixmapMut, PixmapRef, Point, Rect, Transform};

/// 前台、备用 RGBA 缓冲合计预算；另外预留 32 MiB 给 Alpha。
const RGBA_MAX_BYTES: usize = 96 * 1024 * 1024;
pub(super) const TEXT_SHADOW_ALPHA_MAX_BYTES: usize = 32 * 1024 * 1024;
const INITIAL_HINT_MAX_BYTES: usize = 256 * 1024;
const MAIN_RETAIN_BYTES: usize = 4 * 1024 * 1024;
const SPARE_RETAIN_BYTES: usize = 1024 * 1024;
const SHRINK_DELAY: u32 = 120;

/// 屏幕空间整数像素矩形；右、下边界不包含在内。
#[derive(Clone, Copy, Debug)]
struct PixelRect {
    l: i32,
    t: i32,
    r: i32,
    b: i32,
}

impl PixelRect {
    fn new(l: i32, t: i32, r: i32, b: i32) -> Option<Self> {
        (l < r && t < b).then_some(Self { l, t, r, b })
    }

    fn from_bounds((l, t, r, b): (f64, f64, f64, f64)) -> Option<Self> {
        if ![l, t, r, b].iter().all(|v| v.is_finite())
            || l >= r
            || t >= b
            || l < f64::from(i32::MIN)
            || t < f64::from(i32::MIN)
            || r > f64::from(i32::MAX)
            || b > f64::from(i32::MAX)
        {
            return None;
        }
        Self::new(
            l.floor() as i32,
            t.floor() as i32,
            r.ceil() as i32,
            b.ceil() as i32,
        )
    }

    fn width(self) -> u32 {
        (i64::from(self.r) - i64::from(self.l)) as u32
    }
    fn height(self) -> u32 {
        (i64::from(self.b) - i64::from(self.t)) as u32
    }

    fn union(self, other: Self) -> Self {
        Self {
            l: self.l.min(other.l),
            t: self.t.min(other.t),
            r: self.r.max(other.r),
            b: self.b.max(other.b),
        }
    }

    fn contains(self, other: Self) -> bool {
        self.l <= other.l && self.t <= other.t && self.r >= other.r && self.b >= other.b
    }

    fn intersect(self, other: Self) -> Option<Self> {
        Self::new(
            self.l.max(other.l),
            self.t.max(other.t),
            self.r.min(other.r),
            self.b.min(other.b),
        )
    }

    fn bounds(self) -> (f64, f64, f64, f64) {
        (self.l.into(), self.t.into(), self.r.into(), self.b.into())
    }
}

/// 可四向扩展的正文 RGBA 图层。
///
/// 屏幕坐标与缓冲原点独立。只在真实几何进入所需源视口时分配；
/// 任何时候脏矩形以外的像素都保持透明，因此复用只需清除脏矩形。
pub(super) struct GrowingPixmap {
    pixels: Vec<u8>,
    // 备用缓冲始终为透明，允许改变行跨度而不产生历史像素。
    spare: Vec<u8>,
    canvas: Option<PixelRect>,
    dirty: Option<PixelRect>,
    source: Option<PixelRect>,
    hint: (u32, u32),
    frame_peak: usize,
    frame_spare_peak: usize,
    idle_frames: u32,
    spare_idle_frames: u32,
}

impl GrowingPixmap {
    pub(super) fn new() -> Self {
        Self {
            pixels: Vec::new(),
            spare: Vec::new(),
            canvas: None,
            dirty: None,
            source: None,
            hint: (1, 1),
            frame_peak: 0,
            frame_spare_peak: 0,
            idle_frames: 0,
            spare_idle_frames: 0,
        }
    }

    /// 开始一次文字特效绘制，只清除上次可能写入的区域，不分配。
    pub(super) fn begin(&mut self, source: (f64, f64, f64, f64)) -> Result<(), TinySkiaError> {
        let source = PixelRect::from_bounds(source).ok_or(TinySkiaError::CreateSurfaceError)?;
        self.clear_dirty();
        self.source = Some(source);
        self.hint = (1, 1);
        Ok(())
    }

    /// Parley 的尺寸仅用于预测初始容量，不参与像素剔除。
    pub(super) fn set_hint(&mut self, width: f32, height: f32) {
        let mut w = width.ceil().max(1.0) as u32;
        let mut h = height.ceil().max(1.0) as u32;
        let area = f64::from(w) * f64::from(h) * 4.0;
        if area > INITIAL_HINT_MAX_BYTES as f64 {
            let factor = (INITIAL_HINT_MAX_BYTES as f64 / area).sqrt();
            w = (f64::from(w) * factor).floor().max(1.0) as u32;
            h = (f64::from(h) * factor).floor().max(1.0) as u32;
        }
        // 极端细长的预测矩形也不能突破初始预测预算。
        let max_pixels = (INITIAL_HINT_MAX_BYTES / 4) as u32;
        w = w.min(max_pixels);
        h = h.min((max_pixels / w).max(1));
        self.hint = (w, h);
    }

    pub(super) fn source_bounds(&self) -> (f64, f64, f64, f64) {
        self.source
            .map(PixelRect::bounds)
            .unwrap_or((0.0, 0.0, 0.0, 0.0))
    }

    fn bytes(w: u32, h: u32) -> Option<usize> {
        (w as usize).checked_mul(h as usize)?.checked_mul(4)
    }

    fn clear_dirty(&mut self) {
        if let (Some(canvas), Some(dirty)) = (self.canvas, self.dirty.take()) {
            let stride = canvas.width() as usize * 4;
            let x = (i64::from(dirty.l) - i64::from(canvas.l)) as usize * 4;
            let y = (i64::from(dirty.t) - i64::from(canvas.t)) as usize;
            let row_bytes = dirty.width() as usize * 4;
            for row in y..y + dirty.height() as usize {
                let start = row * stride + x;
                self.pixels[start..start + row_bytes].fill(0);
            }
        }
    }

    /// 首次分配贴近首个真实字形，预测余量留给常见的向右、向下绘制。
    /// 扩容时优先保留原点，并把新增空间留给实际越界的方向。
    fn place_axis(
        need_l: i32,
        need_r: i32,
        limit_l: i32,
        limit_r: i32,
        size: u32,
        previous: Option<(i32, i32)>,
    ) -> i32 {
        let size = i64::from(size);
        let need_l = i64::from(need_l);
        let need_r = i64::from(need_r);
        let low = i64::from(limit_l).max(need_r - size);
        let high = need_l.min(i64::from(limit_r) - size);
        let desired = match previous {
            Some((l, _)) if need_l >= i64::from(l) => i64::from(l),
            Some((_, r)) if need_r <= i64::from(r) => i64::from(r) - size,
            Some(_) => need_l - (size - (need_r - need_l)) / 2,
            None => need_l,
        };
        desired.clamp(low, high) as i32
    }

    /// 先与源视口相交，再转换整数，避免巨大坐标直接饱和。
    fn clipped_rect(&self, (l, t, r, b): (f64, f64, f64, f64)) -> Option<PixelRect> {
        let source = self.source?;
        if ![l, t, r, b].iter().all(|v| v.is_finite()) || l >= r || t >= b {
            return None;
        }
        PixelRect::from_bounds((
            l.max(source.l.into()),
            t.max(source.t.into()),
            r.min(source.r.into()),
            b.min(source.b.into()),
        ))
        .and_then(|rect| rect.intersect(source))
    }

    /// 确保真实绘制矩形可写，返回局部 Pixmap 以及整数屏幕原点。
    /// 整数像素混合路径必须只写入传入的矩形。
    pub(super) fn ensure_rect(
        &mut self,
        bounds: (f64, f64, f64, f64),
    ) -> Result<Option<(PixmapMut<'_>, i32, i32)>, TinySkiaError> {
        if !self.reserve_rect(bounds)? {
            return Ok(None);
        }
        Ok(Some(self.pixmap_mut()?))
    }

    /// 仿射字形和装饰线使用最终局部变换校验真正的绘制范围。
    /// 原点变化后 f32 的舍入结果可能不同，所以扩容后必须重新校验。
    pub(super) fn ensure_transformed_rect(
        &mut self,
        bounds: (f64, f64, f64, f64),
        rect: Rect,
        transform: Transform,
        padding: (f64, f64),
    ) -> Result<Option<(PixmapMut<'_>, Transform)>, TinySkiaError> {
        if !self.reserve_rect(bounds)? {
            return Ok(None);
        }

        // 一般第一次校验就能通过；只有实际范围越出已登记脏区才需补登记。
        // 极端浮点变换不能稳定时显式报错，而不是写入未登记的像素。
        for _ in 0..4 {
            let canvas = self.canvas.ok_or(TinySkiaError::CreateSurfaceError)?;
            let local = transform.post_translate(-(canvas.l as f32), -(canvas.t as f32));
            let mut l = f64::INFINITY;
            let mut t = f64::INFINITY;
            let mut r = f64::NEG_INFINITY;
            let mut b = f64::NEG_INFINITY;
            for (x, y) in [
                (rect.left(), rect.top()),
                (rect.right(), rect.top()),
                (rect.left(), rect.bottom()),
                (rect.right(), rect.bottom()),
            ] {
                let mut point = Point::from_xy(x, y);
                local.map_point(&mut point);
                if !point.x.is_finite() || !point.y.is_finite() {
                    return Err(TinySkiaError::CreateSurfaceError);
                }
                let x = f64::from(point.x) + f64::from(canvas.l);
                let y = f64::from(point.y) + f64::from(canvas.t);
                l = l.min(x);
                t = t.min(y);
                r = r.max(x);
                b = b.max(y);
            }
            let actual = (l - padding.0, t - padding.1, r + padding.0, b + padding.1);
            let Some(actual_rect) = self.clipped_rect(actual) else {
                return Ok(None);
            };
            if self.dirty.is_some_and(|dirty| dirty.contains(actual_rect)) {
                let (pixmap, _, _) = self.pixmap_mut()?;
                return Ok(Some((pixmap, local)));
            }
            // 画布已容纳时只更新脏区；否则按真实范围扩容。
            self.reserve_rect(actual)?;
        }
        Err(TinySkiaError::CreateSurfaceError)
    }

    fn reserve_rect(&mut self, bounds: (f64, f64, f64, f64)) -> Result<bool, TinySkiaError> {
        let Some(source) = self.source else {
            return Ok(false);
        };
        let Some(rect) = self.clipped_rect(bounds) else {
            return Ok(false);
        };
        let need = self.dirty.map_or(rect, |dirty| dirty.union(rect));
        let used = Self::bytes(need.width(), need.height())
            .filter(|n| *n <= RGBA_MAX_BYTES)
            .ok_or(TinySkiaError::CreateSurfaceError)?;
        self.frame_peak = self.frame_peak.max(used);

        let fits = self.canvas.is_some_and(|canvas| {
            source.contains(canvas) && canvas.contains(need) && self.dirty.is_some()
        });
        if !fits {
            let prev = self.canvas;
            let old_w = prev.map_or(0, PixelRect::width);
            let old_h = prev.map_or(0, PixelRect::height);
            let (mut w, mut h) = if self.dirty.is_none() {
                // 旧形状能直接容纳本次内容时优先复用；
                // 否则按新预测重设形状，不混合不相关的宽、高历史峰值。
                let want_w = self.hint.0.max(need.width()).min(source.width());
                let want_h = self.hint.1.max(need.height()).min(source.height());
                if old_w >= want_w && old_h >= want_h {
                    (old_w, old_h)
                } else {
                    (want_w, want_h)
                }
            } else {
                let old = prev.ok_or(TinySkiaError::CreateSurfaceError)?;
                // 判断实际边界越界，而不只是比较宽、高。
                // 否则宽度足够但右边界不足时，每次都可能搬运整块已绘制内容。
                let grow_w = need.l < old.l || need.r > old.r;
                let grow_h = need.t < old.t || need.b > old.b;
                (
                    if grow_w {
                        old_w.saturating_mul(2).max(need.width())
                    } else {
                        old_w
                    },
                    if grow_h {
                        old_h.saturating_mul(2).max(need.height())
                    } else {
                        old_h
                    },
                )
            };
            w = w.min(source.width());
            h = h.min(source.height());

            // 预算不足时退回精确需要的尺寸，禁止为几何增长余量报错。
            let front_cost = if self.dirty.is_some() {
                self.pixels.capacity()
            } else {
                0
            };
            if Self::bytes(w, h).is_none_or(|n| n > RGBA_MAX_BYTES.saturating_sub(front_cost)) {
                w = need.width();
                h = need.height();
            }
            let bytes = Self::bytes(w, h)
                .filter(|n| *n <= RGBA_MAX_BYTES.saturating_sub(front_cost))
                .ok_or(TinySkiaError::CreateSurfaceError)?;
            let active = prev.filter(|_| self.dirty.is_some());
            let ox = Self::place_axis(
                need.l,
                need.r,
                source.l,
                source.r,
                w,
                active.map(|r| (r.l, r.r)),
            );
            let oy = Self::place_axis(
                need.t,
                need.b,
                source.t,
                source.b,
                h,
                active.map(|r| (r.t, r.b)),
            );
            let new_canvas = PixelRect {
                l: ox,
                t: oy,
                r: (i64::from(ox) + i64::from(w)) as i32,
                b: (i64::from(oy) + i64::from(h)) as i32,
            };

            if let (Some(old), Some(dirty)) = (prev, self.dirty) {
                // 扩容事务：先确保新缓冲成功，再复制旧像素；失败保留旧图层。
                // 备用缓冲的所有已初始化字节都是透明的。
                if self.spare.capacity() > RGBA_MAX_BYTES.saturating_sub(front_cost) {
                    self.spare = Vec::new();
                }
                if self.spare.len() < bytes {
                    self.spare
                        .try_reserve_exact(bytes - self.spare.len())
                        .map_err(|_| TinySkiaError::CreateSurfaceError)?;
                }
                if self.spare.capacity() > RGBA_MAX_BYTES.saturating_sub(front_cost) {
                    self.spare = Vec::new();
                    return Err(TinySkiaError::CreateSurfaceError);
                }
                self.spare.resize(bytes, 0);
                self.frame_spare_peak = self.frame_spare_peak.max(bytes);
                let src_stride = old.width() as usize * 4;
                let dst_stride = w as usize * 4;
                let src_x = (i64::from(dirty.l) - i64::from(old.l)) as usize * 4;
                let src_y = (i64::from(dirty.t) - i64::from(old.t)) as usize;
                let dst_x = (i64::from(dirty.l) - i64::from(ox)) as usize * 4;
                let dst_y = (i64::from(dirty.t) - i64::from(oy)) as usize;
                let row_bytes = dirty.width() as usize * 4;
                for y in 0..dirty.height() as usize {
                    let src = (src_y + y) * src_stride + src_x;
                    let dst = (dst_y + y) * dst_stride + dst_x;
                    self.spare[dst..dst + row_bytes]
                        .copy_from_slice(&self.pixels[src..src + row_bytes]);
                }
                // 旧缓冲成为备用之前只清除旧脏区，保证备用永远透明。
                self.clear_dirty();
                std::mem::swap(&mut self.pixels, &mut self.spare);
            } else {
                // 本次首次使用，已有像素已透明；重定位时无需搬运。
                if self
                    .pixels
                    .capacity()
                    .max(bytes)
                    .saturating_add(self.spare.capacity())
                    > RGBA_MAX_BYTES
                {
                    self.spare = Vec::new();
                }
                if self.pixels.len() < bytes {
                    self.pixels
                        .try_reserve_exact(bytes - self.pixels.len())
                        .map_err(|_| TinySkiaError::CreateSurfaceError)?;
                }
                if self.pixels.capacity().saturating_add(self.spare.capacity()) > RGBA_MAX_BYTES {
                    self.spare = Vec::new();
                    if self.pixels.capacity() > RGBA_MAX_BYTES {
                        self.pixels = Vec::new();
                        self.canvas = None;
                        return Err(TinySkiaError::CreateSurfaceError);
                    }
                }
                self.pixels.resize(bytes, 0);
            }
            self.canvas = Some(new_canvas);
        }

        let canvas = self.canvas.ok_or(TinySkiaError::CreateSurfaceError)?;
        debug_assert!(canvas.contains(need) && source.contains(canvas));
        self.dirty = Some(need);
        Ok(true)
    }

    fn pixmap_mut(&mut self) -> Result<(PixmapMut<'_>, i32, i32), TinySkiaError> {
        let canvas = self.canvas.ok_or(TinySkiaError::CreateSurfaceError)?;
        let pixmap = PixmapMut::from_bytes(&mut self.pixels, canvas.width(), canvas.height())
            .ok_or(TinySkiaError::CreateSurfaceError)?;
        Ok((pixmap, canvas.l, canvas.t))
    }

    /// 返回最终图层、屏幕原点及局部脏矩形，合成不访问未使用区域。
    pub(super) fn image(&self) -> Option<(PixmapRef<'_>, i32, i32, (usize, usize, usize, usize))> {
        let canvas = self.canvas?;
        let dirty = self.dirty?;
        let pixmap = PixmapRef::from_bytes(&self.pixels, canvas.width(), canvas.height())?;
        let area = (
            (i64::from(dirty.l) - i64::from(canvas.l)) as usize,
            (i64::from(dirty.t) - i64::from(canvas.t)) as usize,
            (i64::from(dirty.r) - i64::from(canvas.l)) as usize,
            (i64::from(dirty.b) - i64::from(canvas.t)) as usize,
        );
        Some((pixmap, canvas.l, canvas.t, area))
    }

    /// 主缓冲和备用缓冲分别延迟缩容。缩容后清除二维尺寸，
    /// 下次首次使用会按新尺寸初始化，绝不沿用旧行跨度。
    pub(super) fn finish_frame(&mut self) {
        let peak = std::mem::take(&mut self.frame_peak);
        let cap = self.pixels.capacity();
        if cap <= MAIN_RETAIN_BYTES || peak > cap / 2 {
            self.idle_frames = 0;
        } else {
            self.idle_frames += 1;
            if self.idle_frames >= SHRINK_DELAY {
                self.pixels.clear();
                self.pixels.shrink_to((cap / 2).max(MAIN_RETAIN_BYTES));
                self.canvas = None;
                self.dirty = None;
                self.idle_frames = 0;
            }
        }

        let peak = std::mem::take(&mut self.frame_spare_peak);
        let cap = self.spare.capacity();
        if cap <= SPARE_RETAIN_BYTES || peak > cap / 2 {
            self.spare_idle_frames = 0;
        } else {
            self.spare_idle_frames += 1;
            if self.spare_idle_frames >= SHRINK_DELAY {
                self.spare.clear();
                self.spare.shrink_to((cap / 2).max(SPARE_RETAIN_BYTES));
                self.spare_idle_frames = 0;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 在真实屏幕坐标写一个像素，模拟不同方向的字形扩容。
    fn mark(layer: &mut GrowingPixmap, x: i32, y: i32, rgba: [u8; 4]) {
        let (mut pixmap, ox, oy) = layer
            .ensure_rect((
                f64::from(x),
                f64::from(y),
                f64::from(x) + 1.0,
                f64::from(y) + 1.0,
            ))
            .unwrap()
            .unwrap();
        let index = ((y - oy) as usize * pixmap.width() as usize + (x - ox) as usize) * 4;
        pixmap.data_mut()[index..index + 4].copy_from_slice(&rgba);
    }

    fn pixel(layer: &GrowingPixmap, x: i32, y: i32) -> [u8; 4] {
        let (pixmap, ox, oy, _) = layer.image().unwrap();
        let index = ((y - oy) as usize * pixmap.width() as usize + (x - ox) as usize) * 4;
        pixmap.data()[index..index + 4].try_into().unwrap()
    }

    #[test]
    fn expands_in_all_directions_and_preserves_pixels() {
        let mut layer = GrowingPixmap::new();
        layer.begin((-100.0, -100.0, 100.0, 100.0)).unwrap();
        assert_eq!(layer.pixels.capacity(), 0);
        let positions = [(0, 0), (-12, 0), (15, 0), (0, -20), (0, 22)];
        for (i, (x, y)) in positions.into_iter().enumerate() {
            mark(&mut layer, x, y, [i as u8 + 1, 0, 0, 255]);
        }
        for (i, (x, y)) in positions.into_iter().enumerate() {
            assert_eq!(pixel(&layer, x, y), [i as u8 + 1, 0, 0, 255]);
        }

        // 下一轮改变原点并复用，不允许历史像素泄漏。
        layer.begin((0.0, 0.0, 50.0, 50.0)).unwrap();
        assert!(layer.image().is_none());
        mark(&mut layer, 4, 4, [1, 1, 1, 255]);
        let (pixmap, _, _, _) = layer.image().unwrap();
        assert_eq!(pixmap.pixels().iter().filter(|p| p.alpha() != 0).count(), 1);
    }

    #[test]
    fn predicted_width_does_not_require_relocation() {
        let mut layer = GrowingPixmap::new();
        layer.begin((-100.0, -100.0, 1000.0, 100.0)).unwrap();
        layer.set_hint(200.0, 20.0);

        for x in 0..200 {
            mark(&mut layer, x, 0, [1, 0, 0, 255]);
        }
        assert_eq!(layer.canvas.unwrap().l, 0);
        assert_eq!(layer.canvas.unwrap().width(), 200);
        assert_eq!(layer.spare.capacity(), 0);
        assert_eq!(pixel(&layer, 0, 0), [1, 0, 0, 255]);
        assert_eq!(pixel(&layer, 199, 0), [1, 0, 0, 255]);
    }

    #[test]
    fn crossing_origin_grows_even_when_width_is_sufficient() {
        let mut layer = GrowingPixmap::new();
        layer.begin((-1000.0, -100.0, 1000.0, 100.0)).unwrap();
        layer.set_hint(200.0, 20.0);
        mark(&mut layer, 0, 0, [1, 0, 0, 255]);
        let old = layer.canvas.unwrap();

        for x in (1..=100).map(|x| -x) {
            mark(&mut layer, x, 0, [2, 0, 0, 255]);
        }
        let new = layer.canvas.unwrap();
        assert_eq!(new.width(), old.width() * 2);
        assert_eq!(new.height(), old.height());
        assert_eq!(new.t, old.t);
        assert_eq!(pixel(&layer, 0, 0), [1, 0, 0, 255]);
        assert_eq!(pixel(&layer, -100, 0), [2, 0, 0, 255]);
    }

    #[test]
    fn transformed_geometry_enlarges_dirty_rect_before_drawing() {
        let mut layer = GrowingPixmap::new();
        layer.begin((-100.0, -100.0, 100.0, 100.0)).unwrap();
        layer.set_hint(40.0, 40.0);
        let rect = Rect::from_xywh(10.0, 20.0, 8.0, 10.0).unwrap();
        let mut paint = tiny_skia::Paint::default();
        paint.set_color_rgba8(255, 255, 255, 255);
        // 故意提供偏小的屏幕预测范围，验证实际变换可以补齐脏区。
        {
            let (mut target, local) = layer
                .ensure_transformed_rect(
                    (10.0, 20.0, 11.0, 22.0),
                    rect,
                    Transform::identity(),
                    (2.0, 2.0),
                )
                .unwrap()
                .unwrap();
            target.fill_rect(rect, &paint, local, None);
        }
        let (pixmap, _, _, (l, t, r, b)) = layer.image().unwrap();
        let mut count = 0;
        for (i, p) in pixmap.pixels().iter().enumerate() {
            if p.alpha() != 0 {
                let x = i % pixmap.width() as usize;
                let y = i / pixmap.width() as usize;
                assert!(l <= x && x < r && t <= y && y < b);
                count += 1;
            }
        }
        assert_eq!(count, 80);
        layer.begin((-100.0, -100.0, 100.0, 100.0)).unwrap();
        mark(&mut layer, 10, 20, [1, 1, 1, 255]);
        let (pixmap, _, _, _) = layer.image().unwrap();
        assert_eq!(pixmap.pixels().iter().filter(|p| p.alpha() != 0).count(), 1);
    }

    #[test]
    fn invisible_geometry_does_not_allocate() {
        let mut layer = GrowingPixmap::new();
        layer.begin((0.0, 0.0, 1920.0, 1080.0)).unwrap();
        layer.set_hint(200.0, 30.0);
        assert!(layer
            .ensure_rect((-100.0, -100.0, -50.0, -50.0))
            .unwrap()
            .is_none());
        assert!(layer.pixels.is_empty());
        assert!(layer.spare.is_empty());
    }

    #[test]
    fn small_text_uses_small_backing_capacity() {
        let mut layer = GrowingPixmap::new();
        layer.begin((0.0, 0.0, 3840.0, 2160.0)).unwrap();
        layer.set_hint(200.0, 30.0);
        assert!(layer
            .ensure_rect((10.0, 20.0, 30.0, 40.0))
            .unwrap()
            .is_some());
        assert!(layer.pixels.len() <= 256 * 1024);
    }

    #[test]
    fn shrink_invalidates_old_stride_and_can_reuse() {
        let mut layer = GrowingPixmap::new();
        layer.begin((0.0, 0.0, 2000.0, 2000.0)).unwrap();
        assert!(layer
            .ensure_rect((0.0, 0.0, 1600.0, 1600.0))
            .unwrap()
            .is_some());
        let old = layer.pixels.capacity();
        layer.finish_frame();
        for _ in 0..SHRINK_DELAY {
            layer.finish_frame();
        }
        assert!(layer.pixels.capacity() <= old);
        assert!(layer.canvas.is_none());
        layer.begin((0.0, 0.0, 100.0, 100.0)).unwrap();
        mark(&mut layer, 5, 5, [0, 1, 0, 255]);
        assert_eq!(pixel(&layer, 5, 5), [0, 1, 0, 255]);
    }
}
