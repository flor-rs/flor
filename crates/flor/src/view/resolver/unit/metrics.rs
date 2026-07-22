#[derive(Debug, Clone, Copy)]
pub struct UnitMetrics {
    /// Pixel size of 1rem for this window.
    ///
    /// Initialized from `WindowOption::rem_px`; the default window option is
    /// 16.0, so 1rem resolves to 16px unless the window overrides it.
    pub rem_px: f32,
    /// Horizontal DPI for this window. The default fallback is 96.0.
    pub dpi_x: f32,
    /// Vertical DPI for this window. The default fallback is 96.0.
    pub dpi_y: f32,
    /// Viewport width, taken from the window client area, in pixels.
    pub viewport_width: f32,
    /// Viewport height, taken from the window client area, in pixels.
    pub viewport_height: f32,
}

impl Default for UnitMetrics {
    fn default() -> Self {
        Self {
            rem_px: 16.,
            dpi_x: 96.,
            dpi_y: 96.,
            viewport_width: 1024.,
            viewport_height: 768.,
        }
    }
}

impl UnitMetrics {
    pub fn new(
        dpi_x: f32,
        dpi_y: f32,
        rem_px: f32,
        viewport_width: f32,
        viewport_height: f32,
    ) -> UnitMetrics {
        Self {
            rem_px,
            dpi_x,
            dpi_y,
            viewport_width,
            viewport_height,
        }
    }

    pub fn with_dpi(self, dpi_x: f32, dpi_y: f32) -> Self {
        Self {
            dpi_x,
            dpi_y,
            ..self
        }
    }

    pub fn with_viewport(self, viewport_width: f32, viewport_height: f32) -> Self {
        Self {
            viewport_width,
            viewport_height,
            ..self
        }
    }
}
