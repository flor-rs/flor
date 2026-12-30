use super::memory_font::{family_name, load_memory_font};
use crate::error::D2DError;
use flor_base::graphics::RegisterFontError;
use parking_lot::Mutex;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::LazyLock;
use windows::core::{Interface, HSTRING, PCWSTR};
use windows::Win32::Graphics::DirectWrite::*;

struct RegisteredFamily {
    set: IDWriteFontSet,
    collection: IDWriteFontCollection,
    revision: u64,
    loaders: Vec<IDWriteFontFileLoader>,
}

#[derive(Default)]
struct MemoryFontRegistry {
    families: HashMap<String, RegisteredFamily>,
}

static REVISION: AtomicU64 = AtomicU64::new(0);

pub(crate) fn font_revision() -> u64 {
    REVISION.load(Ordering::Relaxed)
}

// 所有访问均由全局 Mutex 串行化，发布后的集合只读。
unsafe impl Send for MemoryFontRegistry {}
unsafe impl Sync for MemoryFontRegistry {}

static MEMORY_FONTS: LazyLock<Mutex<MemoryFontRegistry>> =
    LazyLock::new(|| Mutex::new(MemoryFontRegistry::default()));

pub(super) fn register(
    data: &[u8],
    face_index: u32,
    alias: Option<&str>,
) -> Result<String, D2DError> {
    RegisterFontError::validate(data, alias)?;
    let (face, loader) = load_memory_font(data, face_index)?;
    let result = insert(&face, &loader, alias);
    if result.is_err() {
        unsafe {
            let factory: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            factory.UnregisterFontFileLoader(&loader)?;
        }
    }
    result
}

fn insert(
    face: &IDWriteFontFace3,
    loader: &IDWriteFontFileLoader,
    alias: Option<&str>,
) -> Result<String, D2DError> {
    let name = match alias {
        Some(name) => name.to_owned(),
        None => family_name(face)?,
    };
    let key = name.to_lowercase();
    let mut registry = MEMORY_FONTS.lock();
    let previous = registry.families.get(&key);
    unsafe {
        let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let builder = factory.CreateFontSetBuilder()?;
        if let Some(previous) = previous {
            let family = previous.collection.GetFontFamily(0)?;
            for index in 0..family.GetFontCount() {
                let font = family.GetFont(index)?;
                if font.GetSimulations() == DWRITE_FONT_SIMULATIONS_NONE
                    && font.GetWeight() == face.GetWeight()
                    && font.GetStyle() == face.GetStyle()
                    && font.GetStretch() == face.GetStretch()
                {
                    return Err(RegisterFontError::DuplicateFace(name).into());
                }
            }
            builder.AddFontSet(&previous.set)?;
        }
        // 自定义族名必须写入 DirectWrite 的匹配属性，不能只作为注册表键。
        let properties = [
            (DWRITE_FONT_PROPERTY_ID_FAMILY_NAME, HSTRING::from(&name)),
            (
                DWRITE_FONT_PROPERTY_ID_FACE_NAME,
                HSTRING::from(format!(
                    "{}-{}-{}",
                    face.GetWeight().0,
                    face.GetStyle().0,
                    face.GetStretch().0
                )),
            ),
            (
                DWRITE_FONT_PROPERTY_ID_WEIGHT,
                HSTRING::from(face.GetWeight().0.to_string()),
            ),
            (
                DWRITE_FONT_PROPERTY_ID_STYLE,
                HSTRING::from(face.GetStyle().0.to_string()),
            ),
            (
                DWRITE_FONT_PROPERTY_ID_STRETCH,
                HSTRING::from(face.GetStretch().0.to_string()),
            ),
        ];
        let properties = properties
            .each_ref()
            .map(|(id, value)| DWRITE_FONT_PROPERTY {
                propertyId: *id,
                propertyValue: PCWSTR(value.as_ptr()),
                localeName: PCWSTR::null(),
            });
        builder.AddFontFaceReference(&face.GetFontFaceReference()?, &properties)?;
        let set = builder.CreateFontSet()?;
        let collection = factory.CreateFontCollectionFromFontSet(&set)?.cast()?;
        let mut loaders = previous.map_or_else(Vec::new, |family| family.loaders.clone());
        loaders.push(loader.clone());
        let revision = REVISION.fetch_add(1, Ordering::Relaxed) + 1;
        let replaced = registry.families.insert(
            key,
            RegisteredFamily {
                set,
                collection,
                revision,
                loaders,
            },
        );
        if let Some(previous) = replaced {
            super::dwrite_text_format_cache::discard_collection(previous.revision);
        }
    }
    Ok(name)
}

pub(super) fn memory_font_collection(name: &str) -> (Option<IDWriteFontCollection>, u64) {
    MEMORY_FONTS
        .lock()
        .families
        .get(&name.to_lowercase())
        .map_or((None, 0), |family| {
            (Some(family.collection.clone()), family.revision)
        })
}

pub(super) fn unregister(name: &str) -> Result<bool, D2DError> {
    let mut registry = MEMORY_FONTS.lock();
    let key = name.to_lowercase();
    let Some(family) = registry.families.get(&key) else {
        return Ok(false);
    };
    let factory: IDWriteFactory = unsafe { DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)? };
    for loader in &family.loaders {
        unsafe { factory.UnregisterFontFileLoader(loader)? };
    }
    let revision = family.revision;
    registry.families.remove(&key);
    REVISION.fetch_add(1, Ordering::Relaxed);
    super::dwrite_text_format_cache::discard_collection(revision);
    Ok(true)
}
