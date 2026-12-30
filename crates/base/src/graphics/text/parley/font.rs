#[cfg(feature = "memory-font")]
use crate::graphics::RegisterFontError;
use crate::graphics::{Font, DEFAULT_FONT_SIZE};
use parking_lot::RwLock;
use parlance::{FontStyle, FontWeight, FontWidth};
#[cfg(feature = "memory-font")]
use parley::fontique::{Blob, Collection, CollectionOptions, FontInfoOverride};
use parley::{FontContext, LayoutContext};
use std::cell::RefCell;

use std::fmt::Debug;
#[cfg(feature = "memory-font")]
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use swash::scale::ScaleContext;

pub static PARLEY_FONT_CONTEXT: LazyLock<RwLock<FontContext>> = LazyLock::new(|| {
    let mut font_context = FontContext::new();
    font_context.source_cache.make_shared();
    RwLock::new(font_context)
});

#[cfg(feature = "memory-font")]
pub(super) static FONT_REVISION: AtomicU64 = AtomicU64::new(0);

thread_local! {
    pub static LAYOUT_CONTEXT: RefCell<LayoutContext> = RefCell::new(LayoutContext::new());
    pub static SCALE_CONTEXT: RefCell<ScaleContext> = RefCell::new(ScaleContext::new());
}

#[derive(Debug, Clone, PartialEq)]
pub struct ParleyFont {
    pub family: String,
    pub fallbacks: Vec<String>,
    pub size: f32,
    pub weight: FontWeight,
    pub style: FontStyle,
    pub width: FontWidth,
}

impl Default for ParleyFont {
    #[inline]
    fn default() -> Self {
        Self {
            family: String::new(),
            fallbacks: Vec::new(),
            size: DEFAULT_FONT_SIZE,
            weight: FontWeight::default(),
            style: FontStyle::default(),
            width: FontWidth::default(),
        }
    }
}
impl Font for ParleyFont {
    #[cfg(feature = "memory-font")]
    type Error = RegisterFontError;

    fn create(family: impl Into<String>) -> Self {
        Self::default().with_family(family)
    }

    #[cfg(feature = "memory-font")]
    fn register_font_bytes(
        font_data: &[u8],
        face_index: u32,
        alias: Option<&str>,
    ) -> Result<String, Self::Error> {
        RegisterFontError::validate(font_data, alias)?;
        let face = swash::FontRef::from_index(font_data, face_index as usize)
            .ok_or(RegisterFontError::InvalidFace(face_index))?;
        let mut data = font_data.to_vec();
        if data.starts_with(b"ttcf") {
            // TTC 的表偏移相对整个文件。只保留目标目录入口，原始表偏移仍然有效。
            let header = data
                .get_mut(8..16)
                .ok_or(RegisterFontError::InvalidFace(face_index))?;
            header[..4].copy_from_slice(&1u32.to_be_bytes());
            header[4..].copy_from_slice(&face.offset.to_be_bytes());
        }
        let blob = Blob::from(data);
        let properties = alias.map(|family_name| FontInfoOverride {
            family_name: Some(family_name),
            ..Default::default()
        });

        // 先在独立集合中解析名称和样式，避免注册失败时污染全局集合。
        let mut candidate = Collection::new(CollectionOptions {
            system_fonts: false,
            shared: false,
        });
        let families = candidate.register_fonts(blob.clone(), properties);
        let [(id, faces)] = families.as_slice() else {
            return Err(RegisterFontError::RegistrationFailed);
        };
        let [face] = faces.as_slice() else {
            return Err(RegisterFontError::RegistrationFailed);
        };
        let name = candidate
            .family_name(*id)
            .ok_or(RegisterFontError::FamilyNotFound)?
            .to_owned();
        let mut context = PARLEY_FONT_CONTEXT.write();
        let collection = &mut context.collection;
        if collection.family_by_name(&name).is_some_and(|family| {
            family.fonts().iter().any(|existing| {
                matches!(
                    existing.source().kind,
                    parley::fontique::SourceKind::Memory(_)
                ) && existing.weight() == face.weight()
                    && existing.style() == face.style()
                    && existing.width() == face.width()
            })
        }) {
            return Err(RegisterFontError::DuplicateFace(name));
        }
        collection.register_fonts(blob, properties);
        FONT_REVISION.fetch_add(1, Ordering::Relaxed);
        Ok(name)
    }

    #[cfg(feature = "memory-font")]
    fn unregister_font(name: &str) -> Result<bool, Self::Error> {
        let mut context = PARLEY_FONT_CONTEXT.write();
        let collection = &mut context.collection;
        let Some(family) = collection.family_by_name(name) else {
            return Ok(false);
        };
        let mut removed = false;
        for face in family.fonts() {
            if matches!(face.source().kind, parley::fontique::SourceKind::Memory(_)) {
                removed |= collection.unregister_font(
                    family.id(),
                    face.width(),
                    face.style(),
                    face.weight(),
                );
            }
        }
        if removed {
            FONT_REVISION.fetch_add(1, Ordering::Relaxed);
        }
        Ok(removed)
    }

    fn fallbacks(&self) -> &[String] {
        &self.fallbacks
    }

    fn set_fallbacks(&mut self, fallbacks: Vec<String>) {
        self.fallbacks = fallbacks;
    }

    fn add_fallback(&mut self, family: impl Into<String>) {
        self.fallbacks.push(family.into());
    }

    fn family(&self) -> &str {
        self.family.as_ref()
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
    }

    fn set_size(&mut self, size: f32) {
        self.size = size;
    }

    fn set_weight(&mut self, weight: FontWeight) {
        self.weight = weight;
    }

    fn set_style(&mut self, style: FontStyle) {
        self.style = style;
    }

    fn set_width(&mut self, width: FontWidth) {
        self.width = width;
    }
}
