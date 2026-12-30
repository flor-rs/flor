use flor_base::graphics::types::Brush;
use slotmap::new_key_type;
use tiny_skia::Color;

#[derive(Debug, Clone, PartialEq)]
pub enum TinySkiaBrush {
    Inherit,
    Solid(Color),
    Gradient {
        gradient: flor_base::graphics::Gradient,
    },
}

impl Brush for TinySkiaBrush {}

impl Default for TinySkiaBrush {
    fn default() -> Self {
        Self::Inherit
    }
}

new_key_type! {
    pub struct BrushSlotId;
}
