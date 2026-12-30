mod memory_font_file_loader;
mod memory_font_file_stream;

pub use memory_font_file_loader::*;

use crate::error::D2DError;
use flor_base::graphics::RegisterFontError;
use windows::Win32::Graphics::DirectWrite::*;

/// 仅创建指定字面的引用，保留字体文件及其加载器的 COM 生命周期。
pub(super) fn load_memory_font(
    font_data: &[u8],
    face_index: u32,
) -> Result<(IDWriteFontFace3, IDWriteFontFileLoader), D2DError> {
    unsafe {
        let factory: IDWriteFactory3 = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
        let loader: IDWriteFontFileLoader = MemoryFontFileLoader {
            data: font_data.to_vec(),
        }
        .into();
        factory.RegisterFontFileLoader(&loader)?;
        let result = (|| -> Result<_, D2DError> {
            let key = 0u32;
            let file =
                factory.CreateCustomFontFileReference(&key as *const _ as *const _, 4, &loader)?;
            let reference =
                factory.CreateFontFaceReference(&file, face_index, DWRITE_FONT_SIMULATIONS_NONE)?;
            Ok(reference.CreateFontFace()?)
        })();
        match result {
            Ok(face) => Ok((face, loader)),
            Err(error) => {
                factory.UnregisterFontFileLoader(&loader)?;
                Err(error)
            }
        }
    }
}

pub(super) fn family_name(face: &IDWriteFontFace3) -> Result<String, D2DError> {
    unsafe {
        let names = face.GetFamilyNames()?;
        if names.GetCount() == 0 {
            return Err(RegisterFontError::FamilyNotFound.into());
        }
        let len = names.GetStringLength(0)? as usize;
        let mut buffer = vec![0u16; len + 1];
        names.GetString(0, &mut buffer)?;
        String::from_utf16(&buffer[..len]).map_err(|_| RegisterFontError::FamilyNotFound.into())
    }
}
