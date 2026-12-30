#![allow(irrefutable_let_patterns)]
#![allow(unreachable_patterns)]
#![allow(unreachable_code)]
#![allow(clippy::needless_return)]

use crate::error::Error;
#[cfg(feature = "opengl")]
use crate::graphics_gpu::renderer::{GlConfig, GlRenderer};
#[cfg(feature = "direct2d")]
use crate::graphics_gpu::{D2DConfig, D2DRenderer};
use crate::render::font::FlorFont;
use crate::render::image::FlorImage;
use crate::render::surface_id::FlorSurfaceId;
#[cfg(feature = "svg")]
use crate::render::svg::FlorSvg;
use crate::render::text_format::FlorTextFormat;
use crate::render::text_layout::FlorLayoutText;
use crate::render::{FlorBrush, FlorRendererError};
#[cfg(feature = "svg")]
use flor_base::graphics::SvgDrawOptions;
use flor_base::graphics::{
    Gradient, ImageDrawOptions, Path, PathDrawOptions, Render, RenderContext, SurfaceDrawOptions,
    TextDrawOptions,
};
use flor_base::types::{Color, Transform2D};
use platform::WindowId;

#[derive(Debug)]
pub enum FlorRenderer {
    #[cfg(feature = "gpu-render-backend")]
    GPU(
        #[cfg(feature = "direct2d")] D2DRenderer,
        #[cfg(feature = "opengl")] GlRenderer,
    ),
    #[cfg(feature = "cpu-render-backend")]
    CPU(#[cfg(feature = "tiny-skia")] graphics_cpu::TinySkiaRenderer),
}

impl FlorRenderer {
    pub fn create(
        window_id: WindowId,
        width: u32,
        height: u32,
        wait_v_sync: bool,
    ) -> Result<Self, Error> {
        #[cfg(feature = "direct2d")]
        match D2DRenderer::create(window_id, width, height, wait_v_sync, D2DConfig::default()) {
            Ok(render) => return Ok(Self::GPU(render)),
            Err(err) => {
                log::error!("{}", err);
            }
        }

        #[cfg(feature = "opengl")]
        match GlRenderer::create(window_id, width, height, wait_v_sync, GlConfig::default()) {
            Ok(render) => return Ok(Self::GPU(render)),
            Err(err) => {
                log::error!("{}", err);
            }
        }

        #[cfg(feature = "tiny-skia")]
        match graphics_cpu::TinySkiaRenderer::create(
            window_id,
            width,
            height,
            wait_v_sync,
            graphics_cpu::TinySkiaConfig::default(),
        ) {
            Ok(render) => return Ok(Self::CPU(render)),
            Err(err) => {
                log::error!("{}", err);
            }
        }

        Err(Error::InitError("初始化渲染器失败".to_string()))
    }
}

impl RenderContext for FlorRenderer {
    type Error = FlorRendererError;
    type Image = FlorImage;
    type SurfaceId = FlorSurfaceId;
    type Brush = FlorBrush;
    #[cfg(feature = "svg")]
    type Svg = FlorSvg;
    type Font = FlorFont;
    type TextFormat = FlorTextFormat;
    type LayoutText<'a> = FlorLayoutText;

    fn begin(&mut self) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.begin()?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.begin()?,
        };
        Ok(())
    }

    fn end(&mut self) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.end()?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.end()?,
        };
        Ok(())
    }

    fn clear(&mut self, color: Color) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.clear(color)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.clear(color)?,
        };
        Ok(())
    }

    fn test(&mut self) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.test()?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.test()?,
        };
        Ok(())
    }

    fn update_window_size(&mut self, width: u32, height: u32) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.update_window_size(width, height)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.update_window_size(width, height)?,
        };
        Ok(())
    }

    fn set_scale_factor(&mut self, dpi_x: f32, dpi_y: f32) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.set_scale_factor(dpi_x, dpi_y)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.set_scale_factor(dpi_x, dpi_y)?,
        };
        Ok(())
    }

    fn create_surface(&mut self, width: u32, height: u32) -> Result<Self::SurfaceId, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(FlorSurfaceId::GPU(g.create_surface(width, height)?)),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(FlorSurfaceId::CPU(c.create_surface(width, height)?)),
        }
    }

    fn set_render_target(&mut self, surface_id: &Self::SurfaceId) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorSurfaceId::GPU(surface_id) = surface_id {
                    g.set_render_target(surface_id)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorSurfaceId::CPU(surface_id) = surface_id {
                    c.set_render_target(surface_id)?;
                    return Ok(());
                }
            }
        };
        Err(FlorRendererError::RenderNotFound)
    }

    fn reset_render_target(&mut self) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.reset_render_target()?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.reset_render_target()?,
        };
        Ok(())
    }

    fn create_image_from_bytes(&mut self, bytes: &[u8]) -> Result<Self::Image, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(FlorImage::GPU(g.create_image_from_bytes(bytes)?)),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(FlorImage::CPU(c.create_image_from_bytes(bytes)?)),
        }
    }

    fn create_image_from_raw_bytes(
        &mut self,
        raw_bytes: &[Vec<u8>],
        width: u32,
        height: u32,
        delays: Vec<u16>,
    ) -> Result<Self::Image, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(FlorImage::GPU(
                g.create_image_from_raw_bytes(raw_bytes, width, height, delays)?,
            )),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(FlorImage::CPU(
                c.create_image_from_raw_bytes(raw_bytes, width, height, delays)?,
            )),
        }
    }

    #[cfg(feature = "svg")]
    fn create_svg(&mut self, bytes: &[u8]) -> Result<Self::Svg, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(FlorSvg::GPU(g.create_svg(bytes)?)),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(FlorSvg::CPU(c.create_svg(bytes)?)),
        }
    }

    fn create_solid_color_brush(&mut self, color: Color) -> Result<Self::Brush, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(FlorBrush::GPU(g.create_solid_color_brush(color)?)),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(FlorBrush::CPU(c.create_solid_color_brush(color)?)),
        }
    }

    fn create_gradient_brush(&mut self, gradient: &Gradient) -> Result<Self::Brush, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(FlorBrush::GPU(g.create_gradient_brush(gradient)?)),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(FlorBrush::CPU(c.create_gradient_brush(gradient)?)),
        }
    }
    fn draw_image_ex(
        &mut self,
        handle: &Self::Image,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&ImageDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorImage::GPU(inner) = handle {
                    g.draw_image_ex(inner, x, y, width, height, options)?;
                    return Ok(()); // 成功则直接返回
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorImage::CPU(inner) = handle {
                    c.draw_image_ex(inner, x, y, width, height, options)?;
                    return Ok(()); // 成功则直接返回
                }
            }
        };
        // 走到这里说明：虽然匹配到了 Backend，但是 Handle 类型对不上
        Err(FlorRendererError::RenderNotFound)
    }

    #[cfg(feature = "svg")]
    fn draw_svg_ex(
        &mut self,
        handle: &Self::Svg,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SvgDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorSvg::GPU(inner) = handle {
                    g.draw_svg_ex(inner, x, y, width, height, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorSvg::CPU(inner) = handle {
                    c.draw_svg_ex(inner, x, y, width, height, options)?;
                    return Ok(());
                }
            }
        };
        Err(FlorRendererError::RenderNotFound)
    }

    fn draw_surface_ex(
        &mut self,
        handle: &Self::SurfaceId,
        x: f32,
        y: f32,
        width: Option<f32>,
        height: Option<f32>,
        options: Option<&SurfaceDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorSurfaceId::GPU(inner) = handle {
                    g.draw_surface_ex(inner, x, y, width, height, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorSurfaceId::CPU(inner) = handle {
                    c.draw_surface_ex(inner, x, y, width, height, options)?;
                    return Ok(());
                }
            }
        };
        Err(FlorRendererError::RenderNotFound)
    }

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
    ) -> Result<(), Self::Error> {
        match (self, font, text_format, brush) {
            #[cfg(feature = "gpu-render-backend")]
            (
                FlorRenderer::GPU(g),
                FlorFont::GPU(inner_font),
                FlorTextFormat::GPU(inner_fmt),
                FlorBrush::GPU(inner_brush),
            ) => {
                g.draw_text_ex(
                    text,
                    inner_font,
                    inner_fmt,
                    left,
                    top,
                    width,
                    height,
                    inner_brush,
                    options,
                )?;
                Ok(())
            }
            #[cfg(feature = "cpu-render-backend")]
            (
                FlorRenderer::CPU(c),
                FlorFont::CPU(inner_font),
                FlorTextFormat::CPU(inner_fmt),
                FlorBrush::CPU(inner_brush),
            ) => {
                c.draw_text_ex(
                    text,
                    inner_font,
                    inner_fmt,
                    left,
                    top,
                    width,
                    height,
                    inner_brush,
                    options,
                )?;
                Ok(())
            }
            _ => Err(FlorRendererError::ResourceMismatch),
        }
    }

    fn draw_layout_text_ex<'a>(
        &mut self,
        layout_text: &Self::LayoutText<'a>,
        brush: &Self::Brush,
        options: Option<&TextDrawOptions>,
    ) -> Result<(), Self::Error> {
        match (self, layout_text) {
            #[cfg(feature = "gpu-render-backend")]
            (FlorRenderer::GPU(g), FlorLayoutText::GPU(inner_layout)) => {
                if let FlorBrush::GPU(inner_brush) = brush {
                    g.draw_layout_text_ex(inner_layout, inner_brush, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            (FlorRenderer::CPU(c), FlorLayoutText::CPU(inner_layout)) => {
                if let FlorBrush::CPU(inner_brush) = brush {
                    c.draw_layout_text_ex(inner_layout, inner_brush, options)?;
                    return Ok(());
                }
            }
            _ => {}
        }
        Err(FlorRendererError::RenderNotFound)
    }

    fn draw_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        stroke_width: f32,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorBrush::GPU(inner) = brush {
                    g.draw_path_ex(path, inner, stroke_width, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorBrush::CPU(inner) = brush {
                    c.draw_path_ex(path, inner, stroke_width, options)?;
                    return Ok(());
                }
            }
        };
        Err(FlorRendererError::RenderNotFound)
    }

    fn fill_path_ex(
        &mut self,
        path: &Path,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorBrush::GPU(inner) = brush {
                    g.fill_path_ex(path, inner, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorBrush::CPU(inner) = brush {
                    c.fill_path_ex(path, inner, options)?;
                    return Ok(());
                }
            }
        };
        Err(FlorRendererError::RenderNotFound)
    }

    fn draw_quad_ex(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        border_width: f32,
        brush: &Self::Brush,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorBrush::GPU(inner) = brush {
                    #[cfg(feature = "direct2d")]
                    g.draw_quad_ex(left, top, width, height, border_width, inner, options)?;
                    #[cfg(feature = "opengl")]
                    g.draw_quad_ex(left, top, width, height, border_width, inner, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorBrush::CPU(inner) = brush {
                    c.draw_quad_ex(left, top, width, height, border_width, inner, options)?;
                    return Ok(());
                }
            }
        };
        Err(FlorRendererError::RenderNotFound)
    }

    fn fill_quad_ex(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        brush: &Self::Brush,
        corner_radius: Option<f32>,
        options: Option<&PathDrawOptions>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => {
                if let FlorBrush::GPU(inner) = brush {
                    g.fill_quad_ex(left, top, width, height, inner, corner_radius, options)?;
                    return Ok(());
                }
            }
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => {
                if let FlorBrush::CPU(inner) = brush {
                    c.fill_quad_ex(left, top, width, height, inner, corner_radius, options)?;
                    return Ok(());
                }
            }
        }
        Err(FlorRendererError::RenderNotFound)
    }

    fn blur_quad(
        &mut self,
        left: f32,
        top: f32,
        width: f32,
        height: f32,
        corner_radius: f32,
        blur_radius: f32,
        transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.blur_quad(
                left,
                top,
                width,
                height,
                corner_radius,
                blur_radius,
                transform,
            )?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.blur_quad(
                left,
                top,
                width,
                height,
                corner_radius,
                blur_radius,
                transform,
            )?,
        };
        Ok(())
    }

    fn blur_path(
        &mut self,
        path: &Path,
        blur_radius: f32,
        transform: Option<&Transform2D>,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.blur_path(path, blur_radius, transform)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.blur_path(path, blur_radius, transform)?,
        };
        Ok(())
    }

    fn push_clip(&mut self, rect: (f32, f32, f32, f32)) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.push_clip(rect)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.push_clip(rect)?,
        };
        Ok(())
    }

    fn push_rounded_clip(
        &mut self,
        rect: (f32, f32, f32, f32),
        radius: f32,
    ) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.push_rounded_clip(rect, radius)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.push_rounded_clip(rect, radius)?,
        };
        Ok(())
    }

    fn push_path_clip(&mut self, path: &Path) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.push_path_clip(path)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.push_path_clip(path)?,
        };
        Ok(())
    }

    fn pop_clip(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.pop_clip(target_depth)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.pop_clip(target_depth)?,
        };
        Ok(())
    }

    fn get_clip_depth(&mut self) -> Result<u32, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(g.get_clip_depth()?),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(c.get_clip_depth()?),
        }
    }

    fn suspend_clip(&mut self) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.suspend_clip()?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.suspend_clip()?,
        };
        Ok(())
    }

    fn resume_clip(&mut self) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.resume_clip()?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.resume_clip()?,
        };
        Ok(())
    }

    fn push_transform(&mut self, transform: &Transform2D) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.push_transform(transform)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.push_transform(transform)?,
        };
        Ok(())
    }

    fn pop_transform(&mut self, target_depth: Option<u32>) -> Result<(), Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.pop_transform(target_depth)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.pop_transform(target_depth)?,
        };
        Ok(())
    }

    fn get_transform_depth(&mut self) -> Result<u32, Self::Error> {
        match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => Ok(g.get_transform_depth()?),
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => Ok(c.get_transform_depth()?),
        }
    }

    fn capture_snapshot(
        &mut self,
        rect: Option<(f32, f32, u32, u32)>,
    ) -> Result<Vec<u8>, Self::Error> {
        let result = match self {
            #[cfg(feature = "gpu-render-backend")]
            FlorRenderer::GPU(g) => g.capture_snapshot(rect)?,
            #[cfg(feature = "cpu-render-backend")]
            FlorRenderer::CPU(c) => c.capture_snapshot(rect)?,
        };
        Ok(result)
    }
}
