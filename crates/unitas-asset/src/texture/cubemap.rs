//! Cross-horizontal cubemap import.
//!
//! A cubemap source is a single image that holds the six cube faces in the
//! cross-horizontal layout: four faces in the middle row, one above and one
//! below the second column.
//!
//! ```text
//!        .        Up (+Y)      .        .
//! Left (-X)  Front (+Z)  Right (+X)  Back (-Z)
//!        .        Down (-Y)    .        .
//! ```
//!
//! The faces are stored in the cube order a GPU cube texture uses
//! (`+X, -X, +Y, -Y, +Z, -Z`), so the consumer uploads them face by face
//! without reordering.

use crate::texture::import::{
    decode_texture, DecodedTexture, TextureImportError, TextureImportSettings, TextureImporterType,
};

/// The number of faces a cubemap holds.
pub const CUBEMAP_FACE_COUNT: usize = 6;

/// The cube faces in the order a cube texture stores them.
pub const CUBEMAP_FACE_ORDER: [&str; CUBEMAP_FACE_COUNT] = ["+X", "-X", "+Y", "-Y", "+Z", "-Z"];

/// Where each cube face sits in the cross-horizontal source grid, as
/// (column, row), in `CUBEMAP_FACE_ORDER`.
const CROSS_FACE_GRID: [(u32, u32); CUBEMAP_FACE_COUNT] = [
    (2, 1), // +X right of the middle row
    (0, 1), // -X left of the middle row
    (1, 0), // +Y above the middle row
    (1, 2), // -Y below the middle row
    (1, 1), // +Z middle of the middle row
    (3, 1), // -Z right of the middle row
];

/// The six faces of an imported cubemap, in cube order.
#[derive(Debug, Clone, PartialEq)]
pub struct CubemapImport {
    pub source: DecodedTexture,
    pub faces: Vec<DecodedTexture>,
    pub settings: TextureImportSettings,
}

/// True when the asset is a cubemap: the importer says so, or the file is a
/// `.cubemap` asset.
pub fn is_cubemap_source(file_name: &str, settings: &TextureImportSettings) -> bool {
    settings.texture_type == TextureImporterType::Cubemap
        || file_name.to_ascii_lowercase().ends_with(".cubemap")
}

/// Imports a cross-horizontal cubemap source into its six faces.
pub fn import_cubemap(
    bytes: &[u8],
    file_name: &str,
    settings: &TextureImportSettings,
) -> Result<CubemapImport, TextureImportError> {
    let source = decode_texture(bytes, file_name)?;
    let faces = split_cross_faces(&source, file_name)?;
    Ok(CubemapImport {
        source,
        faces,
        settings: settings.clone(),
    })
}

/// Splits a cross-horizontal cubemap image into its six faces, in cube order.
pub fn split_cross_faces(
    texture: &DecodedTexture,
    asset_label: &str,
) -> Result<Vec<DecodedTexture>, TextureImportError> {
    let face_size = cross_face_size(texture, asset_label)?;
    let mut faces = Vec::with_capacity(CUBEMAP_FACE_COUNT);
    for (column, row) in CROSS_FACE_GRID {
        faces.push(extract_face(texture, column, row, face_size));
    }
    Ok(faces)
}

fn cross_face_size(texture: &DecodedTexture, asset_label: &str) -> Result<u32, TextureImportError> {
    let width = texture.width;
    let height = texture.height;
    if !width.is_multiple_of(4)
        || !height.is_multiple_of(3)
        || width / 4 != height / 3
        || width / 4 == 0
    {
        return Err(TextureImportError::InvalidCubemapLayout(format!(
            "{asset_label}: cross-horizontal cubemap is {width}x{height}; expected a 4x3 grid of square faces"
        )));
    }
    Ok(width / 4)
}

fn extract_face(texture: &DecodedTexture, column: u32, row: u32, face_size: u32) -> DecodedTexture {
    let bytes_per_pixel = texture.format.bytes_per_pixel();
    let face_pixels = face_size as usize;
    let mut pixels = vec![0u8; face_pixels * face_pixels * bytes_per_pixel];
    for y in 0..face_size {
        let source_y = row * face_size + y;
        for x in 0..face_size {
            let source_x = column * face_size + x;
            let source = ((source_y as usize) * (texture.width as usize) + (source_x as usize))
                * bytes_per_pixel;
            let target = ((y as usize) * face_pixels + (x as usize)) * bytes_per_pixel;
            if let Some(chunk) = texture.pixels.get(source..source + bytes_per_pixel) {
                pixels[target..target + bytes_per_pixel].copy_from_slice(chunk);
            }
        }
    }
    DecodedTexture {
        width: face_size,
        height: face_size,
        format: texture.format,
        pixels,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::texture::artifact::CookedTexture;
    use crate::texture::import::{import_texture, texture_to_rgba8, TextureFormat};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn cross_source(face_size: u32) -> DecodedTexture {
        let width = face_size * 4;
        let height = face_size * 3;
        let mut pixels = vec![0u8; (width * height * 3) as usize];
        for y in 0..height {
            for x in 0..width {
                let offset = ((y * width + x) * 3) as usize;
                pixels[offset] = x as u8;
                pixels[offset + 1] = y as u8;
                pixels[offset + 2] = 7;
            }
        }
        DecodedTexture {
            width,
            height,
            format: TextureFormat::Rgb8,
            pixels,
        }
    }

    fn tga_bytes(width: u16, height: u16) -> Vec<u8> {
        let mut bytes = vec![0u8; 18 + (width as usize) * (height as usize) * 3];
        bytes[2] = 2;
        bytes[12..14].copy_from_slice(&width.to_le_bytes());
        bytes[14..16].copy_from_slice(&height.to_le_bytes());
        bytes[16] = 24;
        bytes[17] = 0x20;
        bytes
    }

    #[test]
    fn cross_horizontal_source_splits_into_six_faces_in_cube_order() -> TestResult {
        let source = cross_source(1);
        let faces = split_cross_faces(&source, "sky.cubemap")?;
        assert_eq!(faces.len(), CUBEMAP_FACE_COUNT);
        let expected = [
            (2u32, 1u32), // +X
            (0, 1),       // -X
            (1, 0),       // +Y
            (1, 2),       // -Y
            (1, 1),       // +Z
            (3, 1),       // -Z
        ];
        for (face, (column, row)) in faces.iter().zip(expected) {
            assert_eq!(face.width, 1);
            assert_eq!(face.height, 1);
            assert_eq!(face.pixels[0], column as u8);
            assert_eq!(face.pixels[1], row as u8);
        }
        Ok(())
    }

    #[test]
    fn invalid_cross_layout_names_the_asset() -> TestResult {
        let source = DecodedTexture {
            width: 5,
            height: 5,
            format: TextureFormat::Rgb8,
            pixels: vec![0u8; 75],
        };
        let error = split_cross_faces(&source, "broken.cubemap")
            .err()
            .ok_or("a 5x5 image is not a cross layout")?;
        let message = match error {
            TextureImportError::InvalidCubemapLayout(message) => message,
            other => return Err(format!("unexpected error {other:?}").into()),
        };
        assert!(message.contains("broken.cubemap"), "{message}");
        Ok(())
    }

    #[test]
    fn cubemap_import_cooks_six_faces_and_round_trips() -> TestResult {
        let settings = TextureImportSettings {
            texture_type: TextureImporterType::Cubemap,
            ..TextureImportSettings::default()
        };
        let imported = import_cubemap(&tga_bytes(8, 6), "sky.cubemap", &settings)?;
        assert_eq!(imported.faces.len(), CUBEMAP_FACE_COUNT);
        let cooked = CookedTexture::from_cubemap_import(&imported);
        assert_eq!(cooked.face_count, CUBEMAP_FACE_COUNT as u32);
        assert_eq!(cooked.width, 2);
        assert_eq!(cooked.height, 2);
        assert_eq!(cooked.rgba.len(), 6 * 2 * 2 * 4);
        let decoded = CookedTexture::decode(&cooked.encode())?;
        assert_eq!(decoded, cooked);
        Ok(())
    }

    #[test]
    fn flat_texture_still_cooks_to_one_face() -> TestResult {
        let settings = TextureImportSettings::default();
        let imported = import_texture(&tga_bytes(4, 2), "flat.tga", &settings)?;
        let cooked = CookedTexture::from_import(&imported);
        assert_eq!(cooked.face_count, 1);
        assert_eq!(cooked.rgba.len(), 4 * 2 * 4);
        let decoded = CookedTexture::decode(&cooked.encode())?;
        assert_eq!(decoded, cooked);
        assert_eq!(decoded.rgba, texture_to_rgba8(&imported.texture));
        Ok(())
    }
}
