mod brush;
mod image;
mod surface;
#[cfg(feature = "svg")]
mod svg;

use flor_base::graphics::parley::{ParleyFont, ParleyTextFormat, ParleyTextLayout};
#[cfg(feature = "svg")]
pub use svg::*;
pub use {brush::*, image::*, surface::*};

pub type TinySkiaFont = ParleyFont;
pub type TinySkiaTextFormat = ParleyTextFormat;
pub type TinySkiaTextLayout = ParleyTextLayout<'static, TinySkiaBrush>;
