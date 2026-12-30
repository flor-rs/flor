#[cfg(feature = "tiny-skia")]
use crate::graphics_cpu::types::TinySkiaTextFormat;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::types::GlTextFormat;
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::types::D2DTextFormat;
use flor_base::graphics::{
    ParagraphAlignment, TextAlignment, TextFormat, TextTrimming, WordWrapping,
};

#[derive(Debug, Clone)]
pub enum FlorTextFormat {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DTextFormat,
        #[cfg(feature = "opengl")] GlTextFormat,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] TinySkiaTextFormat),
}

impl Default for FlorTextFormat {
    fn default() -> Self {
        // 同时启用 GPU/CPU 后端时优先 GPU，与 `FlorRenderer::create` 的选择顺序一致。
        #[cfg(feature = "gpu-render-backend")]
        let text_format = Self::GPU(
            #[cfg(feature = "direct2d")]
            D2DTextFormat::default(),
            #[cfg(feature = "opengl")]
            GlTextFormat::default(),
        );
        #[cfg(all(feature = "cpu-render-backend", not(feature = "gpu-render-backend")))]
        let text_format = Self::CPU(
            #[cfg(feature = "tiny-skia")]
            TinySkiaTextFormat::default(),
        );
        text_format
    }
}

impl TextFormat for FlorTextFormat {
    fn set_text_alignment(&mut self, align: TextAlignment) -> &mut Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => {
                h.set_text_alignment(align);
            }
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => {
                h.set_text_alignment(align);
            }
        }
        self
    }

    fn text_alignment(&self) -> TextAlignment {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.text_alignment(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.text_alignment(),
        }
    }

    fn set_paragraph_alignment(&mut self, align: ParagraphAlignment) -> &mut Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => {
                h.set_paragraph_alignment(align);
            }
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => {
                h.set_paragraph_alignment(align);
            }
        }
        self
    }

    fn paragraph_alignment(&self) -> ParagraphAlignment {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.paragraph_alignment(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.paragraph_alignment(),
        }
    }

    fn set_word_wrapping(&mut self, wrapping: WordWrapping) -> &mut Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => {
                h.set_word_wrapping(wrapping);
            }
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => {
                h.set_word_wrapping(wrapping);
            }
        }
        self
    }

    fn word_wrapping(&self) -> WordWrapping {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.word_wrapping(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.word_wrapping(),
        }
    }

    fn set_line_height(&mut self, line_height_factor: f32) -> &mut Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => {
                h.set_line_height(line_height_factor);
            }
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => {
                h.set_line_height(line_height_factor);
            }
        }
        self
    }

    fn line_height(&self) -> f32 {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.line_height(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.line_height(),
        }
    }

    fn set_text_trimming(&mut self, trimming: TextTrimming) -> &mut Self {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => {
                h.set_text_trimming(trimming);
            }
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => {
                h.set_text_trimming(trimming);
            }
        }
        self
    }

    fn text_trimming(&self) -> TextTrimming {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            Self::GPU(h) => h.text_trimming(),
            #[cfg(feature = "cpu-render-backend")]
            Self::CPU(h) => h.text_trimming(),
        }
    }
}
