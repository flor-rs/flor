/// 同一字体文件中的同一字形可能需要不同的合成样式，缓存键和光栅化共用这些参数。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphSynthesis {
    embolden: bool,
    skew_degrees: i8,
}

impl From<parley::fontique::Synthesis> for GlyphSynthesis {
    fn from(synthesis: parley::fontique::Synthesis) -> Self {
        Self {
            embolden: synthesis.embolden(),
            // Fontique 的合成角度以整度存储。
            skew_degrees: synthesis.skew().unwrap_or(0.0) as i8,
        }
    }
}

impl GlyphSynthesis {
    pub fn apply(self, render: &mut swash::scale::Render<'_>, ppem: f32) {
        self.apply_transformed(render, ppem, None);
    }

    /// 字体合成在字形局部坐标系中执行，随后再变换到目标坐标系。
    pub fn apply_transformed(
        self,
        render: &mut swash::scale::Render<'_>,
        ppem: f32,
        mut transform: Option<swash::zeno::Transform>,
    ) {
        if self.embolden {
            render.embolden(ppem * 0.02);
        }
        if self.skew_degrees != 0 {
            let skew = f32::from(self.skew_degrees).to_radians().tan();
            let slant = swash::zeno::Transform::new(1.0, 0.0, skew, 1.0, 0.0, 0.0);
            transform = Some(transform.map_or(slant, |matrix| slant.then(&matrix)));
        }
        render.transform(transform);
    }
}
