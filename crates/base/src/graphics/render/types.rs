pub trait Brush {}

pub trait Image {
    fn frame_count(&self) -> usize;

    fn delays(&self) -> &[u16];

    fn total_delays(&self) -> u128;

    fn get_size(&self) -> (u32, u32);

    fn get_width(&self) -> u32;

    fn get_height(&self) -> u32;
}

pub trait SurfaceId {}
pub trait Svg {}
