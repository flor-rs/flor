#[derive(Debug, thiserror::Error)]
pub enum RegisterFontError {
    #[error("字体数据为空")]
    EmptyData,

    #[error("字体数据无效或字体索引 {0} 不存在")]
    InvalidFace(u32),

    #[error("字体别名不能为空")]
    EmptyAlias,

    #[error("字体别名 {0} 不是有效的单个字体族名")]
    InvalidAlias(String),

    #[error("字体族 {0} 中已注册相同字重、样式和宽度的字面")]
    DuplicateFace(String),

    #[error("字体注册失败")]
    RegistrationFailed,

    #[error("无法获取字体族名称")]
    FamilyNotFound,
}

impl RegisterFontError {
    pub fn validate(data: &[u8], alias: Option<&str>) -> Result<(), Self> {
        if data.is_empty() {
            return Err(Self::EmptyData);
        }
        if let Some(name) = alias {
            if name.trim().is_empty() {
                return Err(Self::EmptyAlias);
            }
            let mut names = parlance::FontFamilyName::parse_css_list(name);
            if !matches!(names.next(), Some(Ok(parlance::FontFamilyName::Named(value))) if value == name)
                || names.next().is_some()
                || name.contains('\0')
            {
                return Err(Self::InvalidAlias(name.to_owned()));
            }
        }
        Ok(())
    }
}
