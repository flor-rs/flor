mod dwrite_text_format_cache;
#[cfg(feature = "memory-font")]
mod font_collection_registry;
#[cfg(feature = "memory-font")]
pub(super) use font_collection_registry::font_revision;
#[cfg(feature = "memory-font")]
mod memory_font;

#[cfg(feature = "memory-font")]
use crate::error::D2DError;
use crate::renderer::types::text_format::norm_f32;
use flor_base::graphics::{Font, FontStyle, FontWeight, FontWidth, DEFAULT_FONT_SIZE};
use rustc_hash::FxHasher;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

pub use dwrite_text_format_cache::{release, resolve_text_format};
#[cfg(feature = "memory-font")]
pub use memory_font::MemoryFontFileLoader;

/// 对象身份：`dirty` 所在 `Arc<AtomicBool>` 的地址。
/// clone 链共享同一 `Arc`，因此属于同一身份；独立构造的两个对象即使
/// 内容 hash 完全相同，身份也不同。
pub type Identity = usize;

/// 未指定字体族时使用的系统默认字体。
pub const DEFAULT_FONT_FAMILY: &str = "Segoe UI";

/// parlance 的字体类型未实现 Hash，这里按其数值语义参与哈希。
pub fn hash_font_style<H: Hasher>(style: FontStyle, state: &mut H) {
    std::mem::discriminant(&style).hash(state);
    if let FontStyle::Oblique(angle) = style {
        angle.map(norm_f32).hash(state);
    }
}

/// 纯描述字体对象，不持有任何 D2D 原生对象。
/// `IDWriteTextFormat` 由进程级全局缓存按 `(font.hash, text_format.hash)` 统一管理。
#[derive(Debug)]
pub struct D2DFont {
    pub family: String,
    pub size: f32,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub width: FontWidth,
    pub fallbacks: Vec<String>,

    /// 上次同步到全局缓存的 hash（"旧 hash"）。clone 链共享，与 `dirty` 同步；
    /// 不参与自身内容 Hash。
    hash: Arc<AtomicU64>,
    /// 非严格脏标记：clone 链共享，任一处属性修改都会置脏。
    dirty: Arc<AtomicBool>,
}

impl Clone for D2DFont {
    fn clone(&self) -> Self {
        Self {
            family: self.family.clone(),
            size: self.size,
            weight: self.weight,
            style: self.style,
            width: self.width,
            fallbacks: self.fallbacks.clone(),
            hash: Arc::clone(&self.hash),
            dirty: Arc::clone(&self.dirty),
        }
    }
}

impl Drop for D2DFont {
    fn drop(&mut self) {
        // clone 链最后一个实例销毁时，退出所有参与过的缓存项。
        if Arc::strong_count(&self.dirty) == 1 {
            release(self.identity());
        }
    }
}

impl Hash for D2DFont {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.family.hash(state);
        norm_f32(self.size).hash(state);
        norm_f32(self.weight.value()).hash(state);
        hash_font_style(self.style, state);
        norm_f32(self.width.ratio()).hash(state);
        self.fallbacks.hash(state);
    }
}

impl PartialEq for D2DFont {
    fn eq(&self, other: &Self) -> bool {
        self.family == other.family
            && norm_f32(self.size) == norm_f32(other.size)
            && norm_f32(self.weight.value()) == norm_f32(other.weight.value())
            && self.style == other.style
            && norm_f32(self.width.ratio()) == norm_f32(other.width.ratio())
            && self.fallbacks == other.fallbacks
    }
}

impl Eq for D2DFont {}

impl Default for D2DFont {
    #[inline]
    fn default() -> Self {
        Self {
            family: String::new(),
            size: DEFAULT_FONT_SIZE,
            weight: FontWeight::default(),
            style: FontStyle::default(),
            width: FontWidth::default(),
            fallbacks: Vec::new(),
            hash: Arc::new(AtomicU64::new(0)),
            dirty: Arc::new(AtomicBool::new(true)),
        }
    }
}

impl D2DFont {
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
        self.dirty.store(false, Ordering::Release);
    }

    pub fn dirty(&self) -> bool {
        self.dirty.load(Ordering::Acquire)
    }

    #[inline]
    pub fn mark_dirty(&self) {
        self.dirty.store(true, Ordering::Release);
    }
}

impl Font for D2DFont {
    #[cfg(feature = "memory-font")]
    type Error = D2DError;

    fn create(family: impl Into<String>) -> Self {
        Self::default().with_family(family)
    }

    #[cfg(feature = "memory-font")]
    fn register_font_bytes(
        font_data: &[u8],
        face_index: u32,
        alias: Option<&str>,
    ) -> Result<String, Self::Error> {
        font_collection_registry::register(font_data, face_index, alias)
    }

    #[cfg(feature = "memory-font")]
    fn unregister_font(family: &str) -> Result<bool, Self::Error> {
        font_collection_registry::unregister(family)
    }

    fn fallbacks(&self) -> &[String] {
        &self.fallbacks
    }

    fn set_fallbacks(&mut self, fallbacks: Vec<String>) {
        self.fallbacks = fallbacks;
        self.mark_dirty();
    }

    fn add_fallback(&mut self, family: impl Into<String>) {
        let family = family.into();
        if !family.is_empty() && !self.fallbacks.contains(&family) {
            self.fallbacks.push(family);
            self.mark_dirty();
        }
    }

    fn family(&self) -> &str {
        &self.family
    }

    fn size(&self) -> f32 {
        self.size
    }

    fn weight(&self) -> FontWeight {
        self.weight
    }

    fn style(&self) -> FontStyle {
        self.style
    }

    fn width(&self) -> FontWidth {
        self.width
    }

    fn set_family(&mut self, family: impl Into<String>) {
        self.family = family.into();
        self.mark_dirty();
    }

    fn set_size(&mut self, size: f32) {
        self.size = size;
        self.mark_dirty();
    }

    fn set_weight(&mut self, weight: FontWeight) {
        self.weight = weight;
        self.mark_dirty();
    }

    fn set_style(&mut self, style: FontStyle) {
        self.style = style;
        self.mark_dirty();
    }

    fn set_width(&mut self, width: FontWidth) {
        self.width = width;
        self.mark_dirty();
    }
}
