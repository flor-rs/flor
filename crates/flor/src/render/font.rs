#[cfg(feature = "tiny-skia")]
use crate::graphics_cpu::types::TinySkiaFont;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::types::GlFont;
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DFont;
use base::graphics::{Font, FontStyle, FontWeight, FontWidth};

/// 门面层字体，按后端分发，与 `FlorBrush` / `FlorTextFormat` / `FlorLayoutText` 保持
/// 同一套转发结构。GPU 后端互斥，因此 `GPU` 变体按 feature 只保留一个字段；
/// direct2d 后续换成自己的字体描述时，只需改 `D2DFont` 的别名指向。
#[derive(Debug, Clone)]
pub enum FlorFont {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DFont,
        #[cfg(feature = "opengl")] GlFont,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaFont),
}

impl Default for FlorFont {
    fn default() -> Self {
        #[cfg(feature = "gpu-render-backend")]
        let font = Self::GPU(
            #[cfg(feature = "direct2d")]
            D2DFont::default(),
            #[cfg(feature = "opengl")]
            GlFont::default(),
        );

        #[cfg(all(feature = "cpu-render-backend", not(feature = "gpu-render-backend")))]
        let font = Self::CPU(
            #[cfg(feature = "tiny-skia")]
            TinySkiaFont::default(),
        );

        font
    }
}

impl Font for FlorFont {
    #[cfg(feature = "memory-font")]
    type Error = crate::render::FlorRendererError;

    fn create(family: impl Into<String>) -> Self {
        #[cfg(feature = "gpu-render-backend")]
        let font = Self::GPU(
            #[cfg(feature = "direct2d")]
            D2DFont::create(family),
            #[cfg(feature = "opengl")]
            GlFont::create(family),
        );

        #[cfg(all(feature = "cpu-render-backend", not(feature = "gpu-render-backend")))]
        let font = Self::CPU(
            #[cfg(feature = "tiny-skia")]
            TinySkiaFont::create(family),
        );

        font
    }

    #[cfg(feature = "memory-font")]
    fn register_font_bytes(
        font_data: &[u8],
        face_index: u32,
        alias: Option<&str>,
    ) -> Result<String, Self::Error> {
        #[cfg(feature = "direct2d")]
        let family = D2DFont::register_font_bytes(font_data, face_index, alias)?;
        #[cfg(feature = "opengl")]
        let family = GlFont::register_font_bytes(font_data, face_index, alias)?;
        #[cfg(all(feature = "tiny-skia", not(feature = "gpu-render-backend")))]
        let family = TinySkiaFont::register_font_bytes(font_data, face_index, alias)?;
        Ok(family)
    }

    #[cfg(feature = "memory-font")]
    fn unregister_font(family: &str) -> Result<bool, Self::Error> {
        #[cfg(feature = "direct2d")]
        let removed = D2DFont::unregister_font(family)?;
        #[cfg(feature = "opengl")]
        let removed = GlFont::unregister_font(family)?;
        #[cfg(all(feature = "tiny-skia", not(feature = "gpu-render-backend")))]
        let removed = TinySkiaFont::unregister_font(family)?;
        Ok(removed)
    }

    fn fallbacks(&self) -> &[String] {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.fallbacks(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.fallbacks(),
        }
    }

    fn set_fallbacks(&mut self, fallbacks: Vec<String>) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_fallbacks(fallbacks),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_fallbacks(fallbacks),
        }
    }

    fn add_fallback(&mut self, family: impl Into<String>) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.add_fallback(family),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.add_fallback(family),
        }
    }

    fn family(&self) -> &str {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.family(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.family(),
        }
    }

    fn size(&self) -> f32 {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.size(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.size(),
        }
    }

    fn weight(&self) -> FontWeight {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.weight(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.weight(),
        }
    }

    fn style(&self) -> FontStyle {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.style(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.style(),
        }
    }

    fn width(&self) -> FontWidth {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.width(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.width(),
        }
    }

    // 原地修改字体属性

    fn set_family(&mut self, family: impl Into<String>) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_family(family),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_family(family),
        }
    }

    fn set_size(&mut self, size: f32) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_size(size),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_size(size),
        }
    }

    fn set_weight(&mut self, weight: FontWeight) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_weight(weight),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_weight(weight),
        }
    }

    fn set_style(&mut self, style: FontStyle) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_style(style),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_style(style),
        }
    }

    fn set_width(&mut self, width: FontWidth) {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.set_width(width),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.set_width(width),
        }
    }

    // 链式修改字体属性

    fn with_family(self, family: impl Into<String>) -> Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Self::GPU(h.with_family(family)),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Self::CPU(h.with_family(family)),
        }
    }

    fn with_size(self, size: f32) -> Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Self::GPU(h.with_size(size)),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Self::CPU(h.with_size(size)),
        }
    }

    fn with_weight(self, weight: FontWeight) -> Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Self::GPU(h.with_weight(weight)),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Self::CPU(h.with_weight(weight)),
        }
    }

    fn with_style(self, style: FontStyle) -> Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Self::GPU(h.with_style(style)),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Self::CPU(h.with_style(style)),
        }
    }

    fn with_width(self, width: FontWidth) -> Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => Self::GPU(h.with_width(width)),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => Self::CPU(h.with_width(width)),
        }
    }
}

#[cfg(all(test, feature = "memory-font", target_os = "windows"))]
mod tests {
    use super::*;
    use crate::render::{FlorLayoutText, FlorTextFormat};
    use crate::types::Rect;
    use base::graphics::LayoutText;

    #[test]
    fn register_individual_faces_and_merge_styles() {
        let fonts = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
        let regular = std::fs::read(fonts.join("arial.ttf")).unwrap();
        let bold = std::fs::read(fonts.join("arialbd.ttf")).unwrap();
        let name = "Flor Test Family";
        assert!(!FlorFont::unregister_font(name).unwrap());
        assert!(FlorFont::register_font_bytes(&[], 0, None).is_err());
        assert!(FlorFont::register_font_bytes(&regular, 1, Some(name)).is_err());
        assert!(FlorFont::register_font_bytes(&regular, 0, Some(" ")).is_err());
        assert_eq!(
            FlorFont::register_font_bytes(&regular, 0, Some(name)).unwrap(),
            name
        );
        assert!(FlorFont::register_font_bytes(&regular, 0, Some(name)).is_err());
        let layout = |weight| {
            FlorLayoutText::create(
                "Sample".into(),
                Rect::new(0.0, 0.0, 180.0, 40.0),
                FlorFont::create(name).with_weight(weight),
                FlorTextFormat::default(),
            )
            .unwrap()
        };
        let first = layout(FontWeight::NORMAL);
        assert!(first.measure_text().unwrap().0 > 0.0);
        assert_eq!(
            FlorFont::register_font_bytes(&bold, 0, Some(name)).unwrap(),
            name
        );
        let second = layout(FontWeight::BOLD);
        assert!(second.measure_text().unwrap().0 > 0.0);
        #[cfg(feature = "direct2d")]
        {
            let layout = match &second {
                FlorLayoutText::GPU(layout) => layout,
                #[cfg(feature = "tiny-skia")]
                FlorLayoutText::CPU(_) => unreachable!(),
            };
            let format = layout.default_dwrite_format().unwrap();
            unsafe {
                let collection = format.GetFontCollection().unwrap();
                let family = collection.GetFontFamily(0).unwrap();
                let count = (0..family.GetFontCount())
                    .filter(|&i| family.GetFont(i).unwrap().GetSimulations().0 == 0)
                    .count();
                assert_eq!(count, 2);
            }
        }
        #[cfg(any(
            feature = "opengl",
            all(feature = "tiny-skia", not(feature = "gpu-render-backend"))
        ))]
        {
            let mut context = base::graphics::parley::PARLEY_FONT_CONTEXT.write();
            let family = context.collection.family_by_name(name).unwrap();
            assert_eq!(family.fonts().len(), 2);
            assert!(family
                .fonts()
                .iter()
                .any(|face| face.weight() == FontWeight::BOLD));
        }
        assert!(FlorFont::unregister_font(name).unwrap());
        assert!(!FlorFont::unregister_font(name).unwrap());
        assert!(first.measure_text().unwrap().0 > 0.0);
        assert_eq!(
            FlorFont::register_font_bytes(&bold, 0, Some(name)).unwrap(),
            name
        );
        assert!(second.measure_text().unwrap().0 > 0.0);
        assert!(FlorFont::unregister_font(name).unwrap());
    }

    #[test]
    fn register_only_selected_collection_face() {
        let fonts = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
        let Ok(data) = std::fs::read(fonts.join("msyh.ttc")) else {
            return;
        };
        let name = FlorFont::register_font_bytes(&data, 1, Some("Flor Selected Face")).unwrap();
        assert_eq!(name, "Flor Selected Face");
        assert!(FlorFont::register_font_bytes(&data, u32::MAX, None).is_err());
        #[cfg(feature = "direct2d")]
        {
            let format = crate::graphics_gpu::types::resolve_text_format(
                &D2DFont::create(&name),
                &Default::default(),
            )
            .unwrap();
            unsafe {
                let family = format
                    .GetFontCollection()
                    .unwrap()
                    .GetFontFamily(0)
                    .unwrap();
                let count = (0..family.GetFontCount())
                    .filter(|&i| family.GetFont(i).unwrap().GetSimulations().0 == 0)
                    .count();
                assert_eq!(count, 1);
                assert_eq!(
                    family
                        .GetFont(0)
                        .unwrap()
                        .CreateFontFace()
                        .unwrap()
                        .GetIndex(),
                    1
                );
            }
        }
        #[cfg(any(
            feature = "opengl",
            all(feature = "tiny-skia", not(feature = "gpu-render-backend"))
        ))]
        {
            let mut context = base::graphics::parley::PARLEY_FONT_CONTEXT.write();
            let family = context.collection.family_by_name(&name).unwrap();
            assert_eq!(family.fonts().len(), 1);
            let face = &family.fonts()[0];
            let blob = face.load(None).unwrap();
            let expected = u32::from_be_bytes(data[16..20].try_into().unwrap());
            assert_eq!(
                u32::from_be_bytes(blob.data()[12..16].try_into().unwrap()),
                expected
            );
        }
        assert!(FlorFont::unregister_font(&name).unwrap());
    }

    #[test]
    fn register_without_alias_uses_native_name() {
        let fonts = std::path::PathBuf::from(std::env::var_os("WINDIR").unwrap()).join("Fonts");
        let data = std::fs::read(fonts.join("arial.ttf")).unwrap();
        let name = FlorFont::register_font_bytes(&data, 0, None).unwrap();
        assert_eq!(name, "Arial");
        assert!(FlorFont::unregister_font(&name).unwrap());
        assert!(!FlorFont::unregister_font(&name).unwrap());
    }
}
