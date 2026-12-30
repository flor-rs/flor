use crate::graphics::{ParagraphAlignment, TextAlignment, TextFormat, TextTrimming, WordWrapping};

#[derive(Debug, Clone, PartialEq)]
pub struct ParleyTextFormat {
    pub text_alignment: TextAlignment,
    pub paragraph_alignment: ParagraphAlignment,
    pub word_wrapping: WordWrapping,
    pub line_height: f32,
    pub text_trimming: TextTrimming,
}

impl Default for ParleyTextFormat {
    fn default() -> Self {
        Self {
            text_alignment: Default::default(),
            paragraph_alignment: Default::default(),
            word_wrapping: Default::default(),
            line_height: 1.,
            text_trimming: Default::default(),
        }
    }
}

impl TextFormat for ParleyTextFormat {
    fn set_text_alignment(&mut self, align: TextAlignment) -> &mut Self {
        self.text_alignment = align;
        self
    }

    fn text_alignment(&self) -> TextAlignment {
        self.text_alignment
    }

    fn set_paragraph_alignment(&mut self, align: ParagraphAlignment) -> &mut Self {
        self.paragraph_alignment = align;
        self
    }

    fn paragraph_alignment(&self) -> ParagraphAlignment {
        self.paragraph_alignment
    }

    fn set_word_wrapping(&mut self, wrapping: WordWrapping) -> &mut Self {
        self.word_wrapping = wrapping;
        self
    }

    fn word_wrapping(&self) -> WordWrapping {
        self.word_wrapping
    }

    fn set_line_height(&mut self, line_height: f32) -> &mut Self {
        self.line_height = line_height;
        self
    }

    fn line_height(&self) -> f32 {
        self.line_height
    }

    fn set_text_trimming(&mut self, trimming: TextTrimming) -> &mut Self {
        self.text_trimming = trimming;
        self
    }

    fn text_trimming(&self) -> TextTrimming {
        self.text_trimming
    }
}
