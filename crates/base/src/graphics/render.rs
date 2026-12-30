#[cfg(feature = "svg")]
use crate::graphics::types::Svg;
use crate::graphics::types::{Brush, Image, SurfaceId};
#[cfg(feature = "svg")]
use crate::graphics::SvgDrawOptions;
use crate::graphics::{
    Font, Gradient, ImageDrawOptions, LayoutText, Path, PathDrawOptions, SurfaceDrawOptions,
    TextDrawOptions, TextFormat,
};
use crate::types::{Color, Transform2D};

pub mod types;

pub trait Render: RenderContext {
    type HWND;
    type Render;
    type Config: Default;

    /// 创建渲染上下文
    fn create(
        hwnd: impl Into<Self::HWND>,
        width: u32,
        height: u32,
        wait_v_sync: bool,
        config: Self::Config,
    ) -> Result<Self::Render, Self::Error>;
}
/// 基础渲染 trait，定义统一绘制能力。
/// 适用于 CPU / GPU 后端，支持跨平台绘制。
pub trait RenderContext {
    type Error: std::error::Error;
    type Image: Image;
    type SurfaceId: SurfaceId;
    type Brush: Brush;

    #[cfg(feature = "svg")]
    type Svg: Svg;

    type Font: Font;
    type TextFormat: TextFormat + Default;
    type LayoutText<'a>: LayoutText;

    // ==================== 帧管理 ====================

    /// 开始渲染帧。
    fn begin(&mut self) -> Result<(), Self::Error>;

    /// 结束渲染帧。
    fn end(&mut self) -> Result<(), Self::Error>;

    /// 清屏。
    fn clear(&mut self, color: Color) -> Result<(), Self::Error>;

    /// 测试方法，可用于调试。
    fn test(&mut self) -> Result<(), Self::Error>;

    /// 更新渲染目标尺寸。
    fn update_window_size(&mut self, width: u32, height: u32) -> Result<(), Self::Error>;

    /// 设置渲染缩放比例。
    fn set_scale_factor(&mut self, dpi_x: f32, dpi_y: f32) -> Result<(), Self::Error>;

    // ==================== 渲染目标 ====================

    /// 创建离屏渲染表面。
    fn create_surface(&mut self, width: u32, height: u32) -> Result<Self::SurfaceId, Self::Error>;

    /// 切换至指定渲染目标。
    fn set_render_target(&mut self, surface_id: &Self::SurfaceId) -> Result<(), Self::Error>;

    /// 恢复默认窗口渲染目标。
    fn reset_render_target(&mut self) -> Result<(), Self::Error>;

    // ==================== 资源管理 ====================

    /// 从编码后的图片数据创建图片资源。
    fn create_image_from_bytes(&mut self, bytes: &[u8]) -> Result<Self::Image, Self::Error>;

    /// 从原始像素数据创建图片资源，支持多帧图片。
    fn create_image_from_raw_bytes(
        &mut self,
        raw_bytes: &[Vec<u8>],
        width: u32,
        height: u32,
        delays: Vec<u16>,
    ) -> Result<Self::Image, Self::Error>;

    /// 创建 SVG 资源。
    #[cfg(feature = "svg")]
    fn create_svg(&mut self, bytes: &[u8]) -> Result<Self::Svg, Self::Error>;

    /// 创建纯色画刷，透明度由颜色的 Alpha 通道决定。
    fn create_solid_color_brush(&mut self, color: Color) -> Result<Self::Brush, Self::Error>;

    /// 创建渐变画刷。
    fn create_gradient_brush(&mut self, gradient: &Gradient) -> Result<Self::Brush, Self::Error>;

    // ==================== 图片绘制 ====================

    /// 绘制图片，未指定宽高时使用后端的默认尺寸规则。
    #[inline]
    fn draw_image(
        &mut self,
        handle: &Self::Image,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Result<(), Self::Error> {
        self.draw_image_ex(handle, x, y, width, height, None)
    }

    /// 绘制图片，支持自定义绘制选项。
    fn draw_image_ex(
        &mut self,
        handle: &Self::Image,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&ImageDrawOptions>,
    ) -> Result<(), Self::Error>;

    /// 绘制 SVG。
    #[cfg(feature = "svg")]
    #[inline]
    fn draw_svg(
        &mut self,
        handle: &Self::Svg,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Result<(), Self::Error> {
        self.draw_svg_ex(handle, x, y, width, height, None)
    }

    /// 绘制 SVG，支持自定义绘制选项。
    #[cfg(feature = "svg")]
    fn draw_svg_ex(
        &mut self,
        handle: &Self::Svg,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SvgDrawOptions>,
    ) -> Result<(), Self::Error>;

    /// 绘制离屏渲染表面。
    #[inline]
    fn draw_surface(
        &mut self,
        handle: &Self::SurfaceId,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
    ) -> Result<(), Self::Error> {
        self.draw_surface_ex(handle, x, y, width, height, None)
    }

    /// 绘制离屏渲染表面，支持自定义绘制选项。
    fn draw_surface_ex(
        &mut self,
        handle: &Self::SurfaceId,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SurfaceDrawOptions>,
    ) -> Result<(), Self::Error>;

    // ==================== 文本绘制 ====================

    /// 使用默认文本格式绘制普通文本。
    #[inline]
    fn draw_text(
        &mut self,
        text: &str,
        font: &Self::Font,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
    ) -> Result<(), Self::Error> {
        self.draw_text_ex(
            text,
            font,
            &Self::TextFormat::default(),
            left,
            top,
            width,
            height,
            brush,
            None,
        )
    }

    /// 绘制文本，支持自定义文本格式和绘制选项。
    fn draw_text_ex(
        &mut self,
        text: &str,
        font: &Self::Font,
        text_format: &Self::TextFormat,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), Self::Error>;

    /// 绘制已完成布局的文本。
    #[inline]
    fn draw_layout_text(
        &mut self,
        layout_text: &Self::LayoutText<'_>,
        brush: &Self::Brush,
    ) -> Result<(), Self::Error> {
        self.draw_layout_text_ex(layout_text, brush, None)
    }

    /// 绘制已完成布局的文本，支持自定义绘制选项。
    fn draw_layout_text_ex(
        &mut self,
        layout_text: &Self::LayoutText<'_>,
        brush: &Self::Brush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), Self::Error>;

    // ==================== 矢量路径 ====================

    /// 绘制矢量路径轮廓。
    #[inline]
    fn draw_path(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        stroke_width: f32,
    ) -> Result<(), Self::Error> {
        self.draw_path_ex(path, brush, stroke_width, None)
    }

    /// 绘制矢量路径轮廓，支持自定义绘制选项。
    fn draw_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        stroke_width: f32,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error>;

    /// 填充矢量路径。
    #[inline]
    fn fill_path(&mut self, path: &Path, brush: &Self::Brush) -> Result<(), Self::Error> {
        self.fill_path_ex(path, brush, None)
    }

    /// 填充矢量路径，支持自定义绘制选项。
    fn fill_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error>;

    // ==================== 矩形绘制 ====================

    /// 绘制矩形边框。
    #[inline]
    fn draw_quad(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        border_width: f32,
        brush: &Self::Brush,
    ) -> Result<(), Self::Error> {
        self.draw_quad_ex(left, top, width, height, border_width, brush, None)
    }

    /// 绘制矩形边框，支持自定义绘制选项。
    fn draw_quad_ex(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        border_width: f32,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error>;

    /// 填充矩形，支持圆角。
    #[inline]
    fn fill_quad(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
        corner_radius: Option<f32>,
    ) -> Result<(), Self::Error> {
        self.fill_quad_ex(left, top, width, height, brush, corner_radius, None)
    }

    /// 填充矩形，支持圆角及自定义绘制选项。
    fn fill_quad_ex(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
        corner_radius: Option<f32>,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error>;

    // ==================== 特殊效果 ====================

    /// 对指定矩形区域应用模糊效果。
    fn blur_quad(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        corner_radius: f32,
        blur_radius: f32,
        transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error>;

    /// 对指定矢量路径区域应用模糊效果。
    fn blur_path(
        &mut self,
        path: &Path,
        blur_radius: f32,
        transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error>;

    // ==================== 剪裁管理 ====================

    /// 压入基础矩形剪裁区域。
    ///
    /// 优先使用后端的快速矩形剪裁路径。
    fn push_clip(&mut self, rect: (f32, f32, f32, f32)) -> Result<(), Self::Error>;

    /// 压入圆角矩形剪裁区域。
    fn push_rounded_clip(
        &mut self,
        rect: (f32, f32, f32, f32),
        radius: f32,
    ) -> Result<(), Self::Error>;

    /// 压入任意矢量路径剪裁区域。
    ///
    /// 通常比基础矩形剪裁开销更高，应按需使用。
    fn push_path_clip(&mut self, path: &Path) -> Result<(), Self::Error>;

    /// 弹出剪裁状态。
    ///
    /// - None：弹出一层剪裁。
    /// - Some(depth)：恢复至指定剪裁栈深度。
    fn pop_clip(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error>;

    /// 获取当前剪裁栈深度。
    fn get_clip_depth(&mut self) -> Result<u32, Self::Error>;

    /// 暂停剪裁。
    ///
    /// 临时禁用所有已压入的剪裁区域，但保留剪裁栈数据。
    /// 适用于需要绘制不受父级剪裁限制的 Popup/Overlay 元素。
    ///
    /// 调用 resume_clip() 恢复剪裁状态。
    fn suspend_clip(&mut self) -> Result<(), Self::Error>;

    /// 恢复之前被 suspend_clip() 暂停的剪裁状态。
    fn resume_clip(&mut self) -> Result<(), Self::Error>;

    // ==================== 变换管理 ====================

    /// 压入二维变换。
    fn push_transform(&mut self, transform: &Transform2D) -> Result<(), Self::Error>;

    /// 弹出变换状态。
    ///
    /// - None：弹出一层变换。
    /// - Some(depth)：恢复至指定变换栈深度。
    fn pop_transform(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error>;

    /// 获取当前变换栈深度。
    fn get_transform_depth(&mut self) -> Result<u32, Self::Error>;

    // ==================== 辅助与输出 ====================

    /// 截取当前渲染目标的内容。
    ///
    /// # 参数
    ///
    /// - rect：截图区域 (x, y, width, height)。
    /// - x、y：逻辑坐标起始点。
    /// - width、height：逻辑尺寸。
    /// - None：截取整个当前渲染目标。
    ///
    /// # 返回值
    ///
    /// 返回原始像素数据，通常为 RGBA8 格式。
    /// 具体步长和排列取决于后端实现，
    /// 跨平台层应尽量归一化为 RGBA。
    fn capture_snapshot(
        &mut self,
        rect: Option<(f32, f32, u32, u32)>,
    ) -> Result<Vec<u8>, Self::Error>;
}
