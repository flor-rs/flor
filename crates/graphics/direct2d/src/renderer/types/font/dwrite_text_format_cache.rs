use crate::error::D2DError;
use crate::render_factory::RenderFactory;
use crate::renderer::types::font::{D2DFont, Identity, DEFAULT_FONT_FAMILY};
use crate::renderer::types::text_format::D2DTextFormat;
use flor_base::graphics::{
    Font as _, FontStyle, ParagraphAlignment, TextAlignment, TextFormat, TextTrimming,
    WordWrapping, DEFAULT_FONT_SIZE,
};
use parking_lot::Mutex;
use rustc_hash::{FxHashMap, FxHashSet};
use std::sync::LazyLock;
use windows::core::{HSTRING, PCWSTR};
use windows::Win32::Graphics::DirectWrite::*;

/// `(font_hash, text_format_hash, collection_revision)`
type CacheKey = (u64, u64, u64);

/// 缓存项只需记录 font 侧与 format 侧的引用数；具体是谁引用由
/// `DWRITE_TEXT_FORMAT_CACHE` 中的 `font_refs` / `format_refs` 维护。
/// 任意一侧归零时，缓存项随之移除，`IDWriteTextFormat` 由 RAII 释放。
struct FormatEntry {
    raw: IDWriteTextFormat,
    font_count: usize,
    format_count: usize,
}

// Safety: 所有访问都经 DWRITE_TEXT_FORMAT_CACHE 的 Mutex 串行化；底层 COM 对象来自
// 进程级 DWRITE_FACTORY_TYPE_SHARED 工厂，创建后只读（属性在构造时一次性设定）。
unsafe impl Send for FormatEntry {}
unsafe impl Sync for FormatEntry {}

#[derive(Default)]
struct DWriteTextFormatCache {
    entries: FxHashMap<CacheKey, FormatEntry>,
    /// font 身份 -> 它参与创建/命中的所有缓存键
    font_refs: FxHashMap<Identity, FxHashSet<CacheKey>>,
    /// format 身份 -> 它参与创建/命中的所有缓存键
    format_refs: FxHashMap<Identity, FxHashSet<CacheKey>>,
}

static DWRITE_TEXT_FORMAT_CACHE: LazyLock<Mutex<DWriteTextFormatCache>> =
    LazyLock::new(|| Mutex::new(DWriteTextFormatCache::default()));

impl DWriteTextFormatCache {
    fn attach_font(&mut self, identity: Identity, key: CacheKey) {
        // HashSet::insert 的返回值保证同一身份重复 attach 不会重复计数。
        if self.font_refs.entry(identity).or_default().insert(key) {
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.font_count += 1;
            }
        }
    }

    fn attach_format(&mut self, identity: Identity, key: CacheKey) {
        if self.format_refs.entry(identity).or_default().insert(key) {
            if let Some(entry) = self.entries.get_mut(&key) {
                entry.format_count += 1;
            }
        }
    }

    /// 退出某个身份参与的所有缓存项；任一侧引用归零即销毁缓存项。
    fn detach(&mut self, identity: Identity, font_side: bool) {
        let refs = if font_side {
            self.font_refs.remove(&identity)
        } else {
            self.format_refs.remove(&identity)
        };
        let Some(keys) = refs else {
            return;
        };
        for key in keys {
            let remove_entry = if let Some(entry) = self.entries.get_mut(&key) {
                if font_side {
                    entry.font_count -= 1;
                } else {
                    entry.format_count -= 1;
                }
                entry.font_count == 0 || entry.format_count == 0
            } else {
                false
            };
            if remove_entry {
                // 移除条目即 Drop IDWriteTextFormat（RAII 清理）。
                self.entries.remove(&key);
            }
        }
    }

    fn lookup(
        &mut self,
        key: CacheKey,
        font_id: Identity,
        format_id: Identity,
    ) -> Option<IDWriteTextFormat> {
        let raw = self.entries.get(&key)?.raw.clone();
        self.attach_font(font_id, key);
        self.attach_format(format_id, key);
        Some(raw)
    }

    fn insert(
        &mut self,
        key: CacheKey,
        raw: IDWriteTextFormat,
        font_id: Identity,
        format_id: Identity,
    ) {
        let entry = FormatEntry {
            raw,
            font_count: 1,
            format_count: 1,
        };
        self.entries.insert(key, entry);
        self.font_refs.entry(font_id).or_default().insert(key);
        self.format_refs.entry(format_id).or_default().insert(key);
    }

    /// 把 `Font` 的字形属性映射为 DirectWrite 的 weight/style/stretch。
    #[inline]
    fn map_font_props(
        font: &D2DFont,
    ) -> (DWRITE_FONT_WEIGHT, DWRITE_FONT_STYLE, DWRITE_FONT_STRETCH) {
        let weight = font.weight().value();
        let weight = if weight.is_finite() {
            DWRITE_FONT_WEIGHT(weight.round().clamp(1.0, 999.0) as i32)
        } else {
            DWRITE_FONT_WEIGHT_NORMAL
        };

        let style = match font.style() {
            FontStyle::Normal => DWRITE_FONT_STYLE_NORMAL,
            FontStyle::Italic => DWRITE_FONT_STYLE_ITALIC,
            FontStyle::Oblique(_) => DWRITE_FONT_STYLE_OBLIQUE,
        };

        let ratio = font.width().ratio();
        let stretch = if !ratio.is_finite() {
            DWRITE_FONT_STRETCH_NORMAL
        } else {
            match ratio {
                x if x < 0.5625 => DWRITE_FONT_STRETCH_ULTRA_CONDENSED,
                x if x < 0.6875 => DWRITE_FONT_STRETCH_EXTRA_CONDENSED,
                x if x < 0.8125 => DWRITE_FONT_STRETCH_CONDENSED,
                x if x < 0.9375 => DWRITE_FONT_STRETCH_SEMI_CONDENSED,
                x if x < 1.0625 => DWRITE_FONT_STRETCH_NORMAL,
                x if x < 1.1875 => DWRITE_FONT_STRETCH_SEMI_EXPANDED,
                x if x < 1.3750 => DWRITE_FONT_STRETCH_EXPANDED,
                x if x < 1.7500 => DWRITE_FONT_STRETCH_EXTRA_EXPANDED,
                _ => DWRITE_FONT_STRETCH_ULTRA_EXPANDED,
            }
        };
        (weight, style, stretch)
    }

    /// 按 D2D 的合成规则构造 `IDWriteTextFormat`：
    /// `Font` 提供 family/size/weight/style/width，`TextFormat` 提供对齐/换行/行高/截断。
    fn build_text_format(
        font: &D2DFont,
        text_format: &D2DTextFormat,
        font_collection: Option<&IDWriteFontCollection>,
    ) -> Result<IDWriteTextFormat, D2DError> {
        let family = if font.family().is_empty() {
            DEFAULT_FONT_FAMILY
        } else {
            font.family()
        };
        let size = if font.size() > 0.0 {
            font.size()
        } else {
            DEFAULT_FONT_SIZE
        };
        let (weight, style, stretch) = Self::map_font_props(font);

        let family_h = HSTRING::from(family);
        let locale = HSTRING::from("en-us");

        let new_text_format = unsafe {
            RenderFactory::write_factory()?.CreateTextFormat(
                PCWSTR(family_h.as_ptr()),
                font_collection,
                weight,
                style,
                stretch,
                size,
                PCWSTR(locale.as_ptr()),
            )?
        };

        unsafe {
            let dw_text_align = match text_format.text_alignment() {
                TextAlignment::Start => DWRITE_TEXT_ALIGNMENT_LEADING,
                TextAlignment::End => DWRITE_TEXT_ALIGNMENT_TRAILING,
                TextAlignment::Center => DWRITE_TEXT_ALIGNMENT_CENTER,
                TextAlignment::Justified => DWRITE_TEXT_ALIGNMENT_JUSTIFIED,
            };
            new_text_format.SetTextAlignment(dw_text_align)?;

            let dw_para_align = match text_format.paragraph_alignment() {
                ParagraphAlignment::Top => DWRITE_PARAGRAPH_ALIGNMENT_NEAR,
                ParagraphAlignment::Center => DWRITE_PARAGRAPH_ALIGNMENT_CENTER,
                ParagraphAlignment::Bottom => DWRITE_PARAGRAPH_ALIGNMENT_FAR,
            };
            new_text_format.SetParagraphAlignment(dw_para_align)?;

            let dw_wrap = if text_format.text_alignment() == TextAlignment::Justified
                && text_format.word_wrapping() == WordWrapping::NoWrap
            {
                DWRITE_WORD_WRAPPING_WRAP
            } else {
                match text_format.word_wrapping() {
                    WordWrapping::NoWrap => DWRITE_WORD_WRAPPING_NO_WRAP,
                    WordWrapping::Wrap => DWRITE_WORD_WRAPPING_WRAP,
                    WordWrapping::Character => DWRITE_WORD_WRAPPING_CHARACTER,
                }
            };
            new_text_format.SetWordWrapping(dw_wrap)?;

            if (text_format.line_height() - 1.0).abs() > f32::EPSILON {
                let line_spacing = size * text_format.line_height();
                let extra_space = line_spacing - size;
                let baseline = extra_space / 2.0 + size * 0.85;
                new_text_format.SetLineSpacing(
                    DWRITE_LINE_SPACING_METHOD_UNIFORM,
                    line_spacing,
                    baseline,
                )?;
            } else {
                new_text_format.SetLineSpacing(DWRITE_LINE_SPACING_METHOD_DEFAULT, 0.0, 0.0)?;
            }

            let granularity = match text_format.text_trimming() {
                TextTrimming::None => DWRITE_TRIMMING_GRANULARITY_NONE,
                TextTrimming::Character | TextTrimming::EllipsisChar => {
                    DWRITE_TRIMMING_GRANULARITY_CHARACTER
                }
                TextTrimming::Word | TextTrimming::EllipsisWord => DWRITE_TRIMMING_GRANULARITY_WORD,
            };
            new_text_format.SetTrimming(
                &DWRITE_TRIMMING {
                    granularity,
                    delimiter: 0,
                    delimiterCount: 0,
                },
                None,
            )?;
        }
        Ok(new_text_format)
    }
}

/// 对象真脏或销毁（最后一个 clone）时，退出其参与的全部缓存项。
pub fn release(identity: Identity) {
    let mut cache = DWRITE_TEXT_FORMAT_CACHE.lock();
    cache.detach(identity, true);
    cache.detach(identity, false);
}

#[cfg(feature = "memory-font")]
pub(super) fn discard_collection(revision: u64) {
    let mut cache = DWRITE_TEXT_FORMAT_CACHE.lock();
    cache.entries.retain(|key, _| key.2 != revision);
    for keys in cache.font_refs.values_mut() {
        keys.retain(|key| key.2 != revision);
    }
    for keys in cache.format_refs.values_mut() {
        keys.retain(|key| key.2 != revision);
    }
}

/// 用一对 `(font, text_format)` 解析出 `IDWriteTextFormat`：
/// 按字体、格式和字体集合版本查找或创建缓存项。
pub fn resolve_text_format(
    font: &D2DFont,
    text_format: &D2DTextFormat,
) -> Result<IDWriteTextFormat, D2DError> {
    font.sync_dirty();
    text_format.sync_dirty();

    #[cfg(feature = "memory-font")]
    let (collection, revision) =
        super::font_collection_registry::memory_font_collection(font.family());
    #[cfg(not(feature = "memory-font"))]
    let (collection, revision) = (None, 0);
    let key = (font.cached_hash(), text_format.cached_hash(), revision);
    let font_id = font.identity();
    let format_id = text_format.identity();

    if let Some(raw) = DWRITE_TEXT_FORMAT_CACHE
        .lock()
        .lookup(key, font_id, format_id)
    {
        return Ok(raw);
    }

    let raw = DWriteTextFormatCache::build_text_format(font, text_format, collection.as_ref())?;
    DWRITE_TEXT_FORMAT_CACHE
        .lock()
        .insert(key, raw.clone(), font_id, format_id);
    Ok(raw)
}
