use crate::graphics::{ParagraphAlignment, TextAlignment, TextTrimming, WordWrapping};

pub trait TextFormat: Default {
    /// 设置水平对齐方式
    fn set_text_alignment(&mut self, align: TextAlignment) -> &mut Self;
    /// 获取水平对齐方式
    fn text_alignment(&self) -> TextAlignment;

    /// 设置垂直对齐方式
    fn set_paragraph_alignment(&mut self, align: ParagraphAlignment) -> &mut Self;
    /// 获取垂直对齐方式
    fn paragraph_alignment(&self) -> ParagraphAlignment;

    /// 设置换行模式
    fn set_word_wrapping(&mut self, wrapping: WordWrapping) -> &mut Self;
    /// 获取换行模式
    fn word_wrapping(&self) -> WordWrapping;

    /// 设置行高倍数 (1.0 为默认)
    fn set_line_height(&mut self, line_height: f32) -> &mut Self;
    /// 获取行高倍数
    fn line_height(&self) -> f32;

    /// 设置文本溢出时的截断方式
    fn set_text_trimming(&mut self, trimming: TextTrimming) -> &mut Self;
    /// 获取文本溢出时的截断方式
    fn text_trimming(&self) -> TextTrimming;

    /// 设置水平对齐方式
    fn with_text_alignment(mut self, text_alignment: TextAlignment) -> Self {
        self.set_text_alignment(text_alignment);
        self
    }

    /// 设置垂直对齐方式
    fn with_paragraph_alignment(mut self, paragraph_alignment: ParagraphAlignment) -> Self {
        self.set_paragraph_alignment(paragraph_alignment);
        self
    }

    /// 设置换行模式
    fn with_word_wrapping(mut self, wrapping: WordWrapping) -> Self {
        self.set_word_wrapping(wrapping);
        self
    }

    /// 设置行高倍数 (1.0 为默认)
    fn with_line_height(mut self, line_height: f32) -> Self {
        self.set_line_height(line_height);
        self
    }

    /// 设置文本溢出时的截断方式
    fn with_text_trimming(mut self, trimming: TextTrimming) -> Self {
        self.set_text_trimming(trimming);
        self
    }
}
