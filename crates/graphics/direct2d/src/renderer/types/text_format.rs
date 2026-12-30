use crate::error::D2DError;
use flor_base::graphics::{
    ParagraphAlignment, TextAlignment, TextFormat, TextTrimming, WordWrapping,
};
use rustc_hash::FxHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use windows::Win32::Graphics::DirectWrite::IDWriteTextFormat;

use crate::renderer::types::font::{release, resolve_text_format, D2DFont, Identity};

/// 把 f32 规范化成可哈希/可比较的位模式，保证 Hash 与 PartialEq 一致。
pub fn norm_f32(v: f32) -> u32 {
    if v.is_nan() {
        f32::NAN.to_bits()
    } else if v == 0.0 {
        0.0f32.to_bits()
    } else {
        v.to_bits()
    }
}

fn hash_discriminant<T, H: Hasher>(value: &T, state: &mut H) {
    std::mem::discriminant(value).hash(state);
}

// =====================================================================
// D2DTextFormat：纯 TextFormat 描述对象，不持有任何 D2D 原生对象或字形属性
// =====================================================================

#[derive(Debug)]
pub struct D2DTextFormat {
    text_align: TextAlignment,
    para_align: ParagraphAlignment,
    wrapping: WordWrapping,
    line_height: f32,
    trimming: TextTrimming,

    /// 上次同步到全局缓存的 hash（"旧 hash"）。clone 链共享，与 `dirty` 同步；
    /// 不参与自身内容 Hash。
    hash: Arc<AtomicU64>,
    /// 非严格脏标记：clone 链共享，任一处属性修改都会置脏。
    dirty: Arc<AtomicBool>,
}

impl Clone for D2DTextFormat {
    fn clone(&self) -> Self {
        Self {
            text_align: self.text_align,
            para_align: self.para_align,
            wrapping: self.wrapping,
            line_height: self.line_height,
            trimming: self.trimming,
            hash: Arc::clone(&self.hash),
            dirty: Arc::clone(&self.dirty),
        }
    }
}

impl Drop for D2DTextFormat {
    fn drop(&mut self) {
        // clone 链最后一个实例销毁时，退出所有参与过的缓存项。
        if Arc::strong_count(&self.dirty) == 1 {
            release(self.identity());
        }
    }
}

impl Hash for D2DTextFormat {
    fn hash<H: Hasher>(&self, state: &mut H) {
        hash_discriminant(&self.text_align, state);
        hash_discriminant(&self.para_align, state);
        hash_discriminant(&self.wrapping, state);
        norm_f32(self.line_height).hash(state);
        hash_discriminant(&self.trimming, state);
    }
}

impl PartialEq for D2DTextFormat {
    fn eq(&self, other: &Self) -> bool {
        self.text_align == other.text_align
            && self.para_align == other.para_align
            && self.wrapping == other.wrapping
            && norm_f32(self.line_height) == norm_f32(other.line_height)
            && self.trimming == other.trimming
    }
}

impl Eq for D2DTextFormat {}

impl Default for D2DTextFormat {
    fn default() -> Self {
        Self {
            text_align: TextAlignment::Start,
            para_align: ParagraphAlignment::Top,
            wrapping: WordWrapping::NoWrap,
            line_height: 1.0,
            trimming: TextTrimming::None,
            hash: Arc::new(AtomicU64::new(0)),
            dirty: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl D2DTextFormat {
    /// 对象身份（见 `Identity` 注释）。
    pub fn identity(&self) -> Identity {
        Arc::as_ptr(&self.dirty) as Identity
    }

    /// 当前属性内容 hash（不依赖 `hash` / `dirty` 字段）。
    pub fn content_hash(&self) -> u64 {
        let mut hasher = FxHasher::default();
        self.hash(&mut hasher);
        hasher.finish()
    }

    /// 上次同步到缓存的 hash。
    pub fn cached_hash(&self) -> u64 {
        self.hash.load(Ordering::Acquire)
    }

    /// 非严格脏检测：脏标记置位时重算内容 hash，与旧 hash 比对，
    /// 只有不一致才是真脏，此时退出旧 hash 参与的全部缓存项并更新旧 hash。
    pub fn sync_dirty(&self) {
        if !self.dirty() {
            return;
        }
        let current = self.content_hash();
        if current != self.cached_hash() {
            release(self.identity());
            self.hash.store(current, Ordering::Release);
        }
        self.clear_dirty();
    }

    /// 取本格式与 `font` 合成后的底层 `IDWriteTextFormat`（全局缓存命中或新建）。
    pub fn resolve(&self, font: &D2DFont) -> Result<IDWriteTextFormat, D2DError> {
        resolve_text_format(font, self)
    }

    #[inline]
    pub fn make_dirty(&self) {
        self.dirty.store(true, Ordering::Release);
    }

    pub fn dirty(&self) -> bool {
        self.dirty.load(Ordering::Acquire)
    }

    pub fn clear_dirty(&self) {
        self.dirty.store(false, Ordering::Release);
    }
}

impl TextFormat for D2DTextFormat {
    fn set_text_alignment(&mut self, align: TextAlignment) -> &mut Self {
        if self.text_align != align {
            self.text_align = align;
            self.make_dirty();
        }
        self
    }
    fn text_alignment(&self) -> TextAlignment {
        self.text_align
    }

    fn set_paragraph_alignment(&mut self, align: ParagraphAlignment) -> &mut Self {
        if self.para_align != align {
            self.para_align = align;
            self.make_dirty();
        }
        self
    }
    fn paragraph_alignment(&self) -> ParagraphAlignment {
        self.para_align
    }

    fn set_word_wrapping(&mut self, wrapping: WordWrapping) -> &mut Self {
        if self.wrapping != wrapping {
            self.wrapping = wrapping;
            self.make_dirty();
        }
        self
    }
    fn word_wrapping(&self) -> WordWrapping {
        self.wrapping
    }

    fn set_line_height(&mut self, line_height_factor: f32) -> &mut Self {
        if norm_f32(self.line_height) != norm_f32(line_height_factor) {
            self.line_height = line_height_factor;
            self.make_dirty();
        }
        self
    }
    fn line_height(&self) -> f32 {
        self.line_height
    }

    fn set_text_trimming(&mut self, trimming: TextTrimming) -> &mut Self {
        if self.trimming != trimming {
            self.trimming = trimming;
            self.make_dirty();
        }
        self
    }
    fn text_trimming(&self) -> TextTrimming {
        self.trimming
    }
}
