use parlance::{FontStyle, FontWeight, FontWidth};

#[cfg(feature = "memory-font")]
mod error;
#[cfg(feature = "memory-font")]
pub use error::*;

/// 各后端 `Font` 的默认字号，保证跨平台默认排版一致。
pub const DEFAULT_FONT_SIZE: f32 = 14.0;

/// 不可变字体描述，由 `FontBuilder` 构建。
pub trait Font: Default {
    #[cfg(feature = "memory-font")]
    type Error;
    /// 创建指定字体族的字体描述
    fn create(family: impl Into<String>) -> Self;

    /// 注册单个字面，返回可传给 `Font::create` 的族名。
    /// 独立字体的索引为 0，字体集合的索引从 0 开始。
    /// 同名不同样式可以合并，同名同字重、样式和宽度的重复注册会失败。
    #[cfg(feature = "memory-font")]
    fn register_font_bytes(
        font_data: &[u8],
        face_index: u32,
        alias: Option<&str>,
    ) -> Result<String, Self::Error>;

    /// 显式卸载指定族名下的所有内存字面。未注册时返回 false。
    /// 已创建的字体描述和布局在下次排版时重新匹配字体。
    #[cfg(feature = "memory-font")]
    fn unregister_font(family: &str) -> Result<bool, Self::Error>;

    fn fallbacks(&self) -> &[String];

    fn set_fallbacks(&mut self, fallbacks: Vec<String>);

    fn add_fallback(&mut self, family: impl Into<String>);

    fn with_fallback(mut self, family: impl Into<String>) -> Self {
        self.add_fallback(family);
        self
    }

    fn family(&self) -> &str;

    fn size(&self) -> f32;
    fn weight(&self) -> FontWeight;
    fn style(&self) -> FontStyle;
    fn width(&self) -> FontWidth;

    fn set_family(&mut self, family: impl Into<String>);
    fn set_size(&mut self, size: f32);
    fn set_weight(&mut self, weight: FontWeight);
    fn set_style(&mut self, style: FontStyle);
    fn set_width(&mut self, width: FontWidth);

    fn with_family(mut self, family: impl Into<String>) -> Self
    where
        Self: Sized,
    {
        self.set_family(family);
        self
    }

    fn with_size(mut self, size: f32) -> Self
    where
        Self: Sized,
    {
        self.set_size(size);
        self
    }

    fn with_weight(mut self, weight: FontWeight) -> Self
    where
        Self: Sized,
    {
        self.set_weight(weight);
        self
    }

    fn with_style(mut self, style: FontStyle) -> Self
    where
        Self: Sized,
    {
        self.set_style(style);
        self
    }

    fn with_width(mut self, width: FontWidth) -> Self
    where
        Self: Sized,
    {
        self.set_width(width);
        self
    }
}
