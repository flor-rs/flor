use flor_base::graphics::parley::GlyphSynthesis;
use lru::LruCache;
use parley::FontData;
use rustc_hash::{FxBuildHasher, FxHashSet};
use std::hash::BuildHasher;
use swash::scale::image::Image as SwashImage;
use swash::scale::{ScaleContext, Source as SwashSource, StrikeWith};
use swash::zeno::Format as ZenoFormat;
use swash::FontRef as SwashFontRef;

/// 字形字号量化精度
pub(super) const GLYPH_PPEM_QUANTIZATION: f32 = 64.0;

/// 字形缓存像素内存预算
const GLYPH_CACHE_MAX_BYTES: usize = 32 * 1024 * 1024;

/// 相对活跃工作集的缓存容量余量
const GLYPH_CACHE_WORKSET_FACTOR: f32 = 1.5;

/// 工作集缩容平滑系数
const GLYPH_CACHE_DECAY: f32 = 0.9;

/// 字形缓存容量下限
const GLYPH_CACHE_MIN_CAPACITY: usize = 256;

/// 字形光栅化缓存键
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(super) struct GlyphKey {
    font: [u64; 2],
    glyph_id: u16,
    ppem: u32,
    coords_hash: u64,
    synthesis: GlyphSynthesis,
    // 轮廓变换只包含线性部分，滚动平移不改变缓存键。
    outline_transform: Option<[u32; 4]>,
    phase: [u8; 2],
}

impl GlyphKey {
    /// 创建一个 GlyphRun 共享的基础缓存键
    pub(super) fn new(
        font: &FontData,
        ppem: u32,
        coords: &[i16],
        synthesis: GlyphSynthesis,
        outline_transform: Option<[f32; 4]>,
    ) -> Self {
        Self {
            font: [font.data.id(), font.index as u64],
            glyph_id: 0,
            ppem,
            coords_hash: FxBuildHasher.hash_one(coords),
            synthesis,
            outline_transform: outline_transform.map(|matrix| matrix.map(f32::to_bits)),
            phase: [0; 2],
        }
    }

    /// 基于当前 Run 的缓存键生成指定字形的缓存键
    #[inline]
    pub(super) fn with_glyph_id(self, glyph_id: u16, phase: [u8; 2]) -> Self {
        Self {
            glyph_id,
            phase,
            ..self
        }
    }
}

/// 字形缓存及光栅化管理器。
///
/// 负责 Swash 光栅化、LRU 缓存、内存统计
/// 以及每帧请求工作集管理。
pub(super) struct GlyphCache {
    scale_context: ScaleContext,
    /// None 表示该字形无法生成图像，避免重复尝试光栅化。
    cache: LruCache<GlyphKey, Option<SwashImage>, FxBuildHasher>,
    allocated_bytes: usize,
    frame_keys: FxHashSet<GlyphKey>,
    workset: f32,
}

impl GlyphCache {
    pub(super) fn new() -> Self {
        Self {
            scale_context: ScaleContext::new(),
            cache: LruCache::unbounded_with_hasher(FxBuildHasher),
            allocated_bytes: 0,
            frame_keys: FxHashSet::default(),
            workset: 0.0,
        }
    }

    /// 获取字形，缓存未命中时执行光栅化。
    ///
    /// 成功和失败的光栅化结果均被缓存；成功时返回内部引用。
    /// 工作集统计与 LRU 访问保持一致，不需要绘制后再次标记。
    pub(super) fn get(
        &mut self,
        font: &FontData,
        key: GlyphKey,
        coords: &[i16],
    ) -> Option<&SwashImage> {
        self.frame_keys.insert(key);

        let scale_context = &mut self.scale_context;
        let allocated_bytes = &mut self.allocated_bytes;

        self.cache
            .get_or_insert(key, || {
                let font_ref = SwashFontRef::from_index(font.data.data(), font.index as usize)?;

                let ppem = key.ppem as f32 / GLYPH_PPEM_QUANTIZATION;

                let mut builder = scale_context
                    .builder_with_id(font_ref, key.font)
                    .size(ppem)
                    .hint(key.outline_transform.is_none());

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

                let transform = key.outline_transform.map(|matrix| {
                    let [xx, xy, yx, yy] = matrix.map(f32::from_bits);
                    swash::zeno::Transform::new(xx, xy, yx, yy, 0.0, 0.0)
                });
                key.synthesis
                    .apply_transformed(&mut render, ppem, transform);
                render.offset(swash::zeno::Vector::new(
                    f32::from(key.phase[0]) * 0.25,
                    -f32::from(key.phase[1]) * 0.25,
                ));

                let image = render.render(&mut scaler, key.glyph_id)?;

                // 仅成功生成的图像占用像素缓冲。
                *allocated_bytes = allocated_bytes.saturating_add(image.data.capacity());

                Some(image)
            })
            .as_ref()
    }

    /// 帧末更新活跃工作集并淘汰多余缓存。
    pub(super) fn finish_frame(&mut self) {
        let active = self.frame_keys.len() as f32;

        // 扩容立即生效，缩容采用平滑衰减。
        self.workset = if active > self.workset {
            active
        } else {
            self.workset * GLYPH_CACHE_DECAY + active * (1.0 - GLYPH_CACHE_DECAY)
        };

        let capacity = ((self.workset * GLYPH_CACHE_WORKSET_FACTOR).ceil() as usize)
            .max(GLYPH_CACHE_MIN_CAPACITY);

        // 数量预算也约束没有像素数据的负缓存条目。
        while self.cache.len() > capacity || self.allocated_bytes > GLYPH_CACHE_MAX_BYTES {
            let Some((_, image)) = self.cache.pop_lru() else {
                break;
            };

            if let Some(image) = image {
                self.allocated_bytes = self.allocated_bytes.saturating_sub(image.data.capacity());
            }
        }

        self.frame_keys.clear();
    }
}
