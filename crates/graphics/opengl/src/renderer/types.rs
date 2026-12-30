use flor_base::graphics::parley::{ParleyFont, ParleyTextFormat, ParleyTextLayout};

mod brush;
mod image;
mod surface;
#[cfg(feature = "svg")]
mod svg;
mod textures;

#[cfg(feature = "svg")]
pub use svg::*;
pub use {brush::*, image::*, surface::*, textures::*};

pub type GlFont = ParleyFont;
pub type GlTextLayout = ParleyTextLayout<'static, GlBrush>;
pub type GlTextFormat = ParleyTextFormat;
