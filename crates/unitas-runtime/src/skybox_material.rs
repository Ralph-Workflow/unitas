//! Resolves the four Unity skybox material families into the cubemap the sky
//! pass samples.
//!
//! `Skybox/Cubemap` keeps its cubemap texture, `Skybox/6 Sided` assembles its
//! six face textures, `Skybox/Panoramic` bakes its equirectangular texture,
//! and `Skybox/Procedural` synthesizes the gradient sky. The family is read
//! from the properties the material saves, not from the shader it names.

use std::f32::consts::{FRAC_PI_2, PI};
use std::path::{Path, PathBuf};

use unitas_asset::material::{parse_skybox_material, SkyboxProperties};
use unitas_asset::texture::{CUBEMAP_FACE_COUNT, CookedTexture};
use unitas_render::SkyboxCubemap;

/// The size of a cube face a panoramic texture is baked into.
const PANORAMIC_FACE_SIZE: u32 = 128;

/// The size of a cube face the procedural sky is synthesized into.
const PROCEDURAL_FACE_SIZE: u32 = 64;

/// The sky a procedural skybox is drawn from: the scene's ambient colours
/// and its sun.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyParameters {
    pub zenith_color: [f32; 4],
    pub horizon_color: [f32; 4],
    pub sun_direction: [f32; 3],
    pub sun_color: [f32; 4],
    pub sun_intensity: f32,
}

/// Resolves the skybox material at `material_path` into the cubemap the sky
/// samples. `lookup` names the file a texture guid belongs to.
pub fn resolve_cubemap(
    material_path: &Path,
    lookup: &mut dyn FnMut(&str) -> Option<PathBuf>,
    sky: &SkyParameters,
) -> Result<SkyboxCubemap, String> {
    let material = parse_skybox_material(material_path).map_err(|error| error.to_string())?;
    if material.face_guids.iter().any(|face| face.is_some()) {
        return six_sided(&material, lookup);
    }
    if let Some(guid) = material.main_tex_guid.as_deref() {
        let cooked = load_texture(guid, lookup)?;
        if cooked.face_count == CUBEMAP_FACE_COUNT as u32 {
            return Ok(cubemap_from_cooked(&cooked));
        }
        if cooked.face_count == 1 {
            return Ok(bake_panoramic(&cooked, material.layout.unwrap_or(0.0)));
        }
        return Err(format!(
            "the texture {} holds {} faces, not the one or six a sky needs",
            guid, cooked.face_count
        ));
    }
    if is_procedural(&material) {
        return Ok(synthesize_procedural(sky));
    }
    Err("it names no texture and no procedural sky property".to_string())
}

/// A material that names the procedural sky properties is one: it carries no
/// artwork, only the sun and the tint the shader draws the sky from.
fn is_procedural(material: &SkyboxProperties) -> bool {
    material.sun_size.is_some()
        || material.atmosphere_thickness.is_some()
        || material.sky_tint.is_some()
        || material.ground_color.is_some()
}

/// Cooks the texture a guid names.
fn load_texture(
    guid: &str,
    lookup: &mut dyn FnMut(&str) -> Option<PathBuf>,
) -> Result<CookedTexture, String> {
    let Some(path) = lookup(guid) else {
        return Err(format!("the texture {guid} is not in the project"));
    };
    let Some(cooked) = unitas_asset::texture::load_or_cook_texture(&path) else {
        return Err(format!("the texture {} cannot be cooked", path.display()));
    };
    Ok(cooked)
}

/// Assembles the six faces of a `Skybox/6 Sided` material into a cubemap.
/// The faces keep the cube-face orientation the cubemap importer uses, so
/// the same artwork reads the same in both families.
fn six_sided(
    material: &SkyboxProperties,
    lookup: &mut dyn FnMut(&str) -> Option<PathBuf>,
) -> Result<SkyboxCubemap, String> {
    let named = material
        .face_guids
        .iter()
        .filter(|face| face.is_some())
        .count();
    let mut faces: [Vec<u8>; CUBEMAP_FACE_COUNT] = std::array::from_fn(|_| Vec::new());
    let mut size = 0u32;
    for (index, guid) in material.face_guids.iter().enumerate() {
        let Some(guid) = guid else {
            return Err(format!(
                "it names {named} of the six faces a six-sided sky needs"
            ));
        };
        let cooked = load_texture(guid, lookup)?;
        if cooked.face_count != 1 {
            return Err(format!(
                "the face texture {guid} holds {} faces, not the one a face needs",
                cooked.face_count
            ));
        }
        if cooked.width != cooked.height {
            return Err(format!(
                "the face texture {guid} is {}x{}, not a square face",
                cooked.width, cooked.height
            ));
        }
        if size == 0 {
            size = cooked.width;
        } else if cooked.width != size {
            return Err(format!(
                "the face texture {guid} is {} wide, not the {size} the other faces are",
                cooked.width
            ));
        }
        faces[index] = cooked.rgba;
    }
    Ok(SkyboxCubemap { size, faces })
}

/// Splits a cooked cubemap texture into its six faces.
fn cubemap_from_cooked(cooked: &CookedTexture) -> SkyboxCubemap {
    let face_bytes = (cooked.width as usize) * (cooked.height as usize) * 4;
    let mut faces: [Vec<u8>; CUBEMAP_FACE_COUNT] = std::array::from_fn(|_| Vec::new());
    for (index, face) in faces.iter_mut().enumerate() {
        let start = index * face_bytes;
        if let Some(chunk) = cooked.rgba.get(start..start + face_bytes) {
            *face = chunk.to_vec();
        }
    }
    SkyboxCubemap {
        size: cooked.width,
        faces,
    }
}

/// Bakes an equirectangular panorama into a cubemap. The image runs from the
/// zenith at its top through the horizon at its middle to the nadir at its
/// bottom, and its middle looks down the forward axis; a 180-degree layout
/// covers the half of the sky ahead of that axis.
fn bake_panoramic(cooked: &CookedTexture, layout: f32) -> SkyboxCubemap {
    let half = layout >= 0.5;
    let size = PANORAMIC_FACE_SIZE as usize;
    let mut faces: [Vec<u8>; CUBEMAP_FACE_COUNT] =
        std::array::from_fn(|_| vec![0u8; size * size * 4]);
    for (index, face) in faces.iter_mut().enumerate() {
        for y in 0..size {
            for x in 0..size {
                let u = (x as f32 + 0.5) / size as f32;
                let v = (y as f32 + 0.5) / size as f32;
                let direction = face_direction(index, u, v);
                let (longitude, latitude) = equirect_angles(direction);
                let pixel = sample_panorama(cooked, longitude, latitude, half);
                let offset = (y * size + x) * 4;
                face[offset..offset + 4].copy_from_slice(&pixel);
            }
        }
    }
    SkyboxCubemap {
        size: PANORAMIC_FACE_SIZE,
        faces,
    }
}

/// The longitude and latitude a direction looks at, in radians.
fn equirect_angles(direction: [f32; 3]) -> (f32, f32) {
    let longitude = direction[0].atan2(direction[2]);
    let latitude = direction[1].clamp(-1.0, 1.0).asin();
    (longitude, latitude)
}

/// Reads the panorama pixel a longitude and latitude look at.
fn sample_panorama(
    cooked: &CookedTexture,
    longitude: f32,
    latitude: f32,
    half: bool,
) -> [u8; 4] {
    let width = cooked.width as usize;
    let height = cooked.height as usize;
    let u = if half {
        (longitude + FRAC_PI_2) / PI
    } else {
        longitude / (2.0 * PI) + 0.5
    };
    let v = 0.5 - latitude / PI;
    let x = if half {
        (u.clamp(0.0, 1.0) * width as f32) as usize
    } else {
        ((u * width as f32) as i64).rem_euclid(width as i64) as usize
    };
    let y = (v.clamp(0.0, 1.0) * height as f32) as usize;
    let x = x.min(width - 1);
    let y = y.min(height - 1);
    let start = (y * width + x) * 4;
    let mut pixel = [0u8; 4];
    if let Some(chunk) = cooked.rgba.get(start..start + 4) {
        pixel.copy_from_slice(chunk);
    }
    pixel
}

/// The direction a cube face looks along, in the cube order `+X, -X, +Y,
/// -Y, +Z, -Z`.
fn face_direction(face: usize, u: f32, v: f32) -> [f32; 3] {
    let across = 2.0 * u - 1.0;
    let down = 2.0 * v - 1.0;
    match face {
        0 => [1.0, -down, -across],
        1 => [-1.0, -down, across],
        2 => [across, 1.0, down],
        3 => [across, -1.0, -down],
        4 => [across, -down, 1.0],
        _ => [-across, -down, -1.0],
    }
}

/// Synthesizes the gradient sky the procedural skybox draws: the horizon
/// colour up to the zenith colour, the darker ground below the horizon, and
/// the sun disc on the scene's sun.
fn synthesize_procedural(sky: &SkyParameters) -> SkyboxCubemap {
    let size = PROCEDURAL_FACE_SIZE as usize;
    let mut faces: [Vec<u8>; CUBEMAP_FACE_COUNT] =
        std::array::from_fn(|_| vec![0u8; size * size * 4]);
    for (index, face) in faces.iter_mut().enumerate() {
        for y in 0..size {
            for x in 0..size {
                let u = (x as f32 + 0.5) / size as f32;
                let v = (y as f32 + 0.5) / size as f32;
                let color = sky_color(face_direction(index, u, v), sky);
                let offset = (y * size + x) * 4;
                face[offset] = to_byte(color[0]);
                face[offset + 1] = to_byte(color[1]);
                face[offset + 2] = to_byte(color[2]);
                face[offset + 3] = 255;
            }
        }
    }
    SkyboxCubemap {
        size: PROCEDURAL_FACE_SIZE,
        faces,
    }
}

/// The sky colour a direction looks at, the same gradient the sky pass draws
/// when no cubemap is bound.
fn sky_color(direction: [f32; 3], sky: &SkyParameters) -> [f32; 4] {
    let height = direction[1].clamp(-1.0, 1.0);
    let mut color = mix_color(sky.horizon_color, sky.zenith_color, height.clamp(0.0, 1.0));
    let ground = [
        sky.horizon_color[0] * 0.5,
        sky.horizon_color[1] * 0.5,
        sky.horizon_color[2] * 0.5,
        sky.horizon_color[3] * 0.5,
    ];
    color = mix_color(color, ground, (-height).clamp(0.0, 1.0));
    let toward_sun = (direction[0] * sky.sun_direction[0]
        + direction[1] * sky.sun_direction[1]
        + direction[2] * sky.sun_direction[2])
        .max(0.0);
    let disc = toward_sun.powf(900.0) * sky.sun_intensity;
    for (channel, sun) in color.iter_mut().zip(sky.sun_color.iter()) {
        *channel += sun * disc;
    }
    color
}

/// Mixes two colours by `amount`.
fn mix_color(from: [f32; 4], to: [f32; 4], amount: f32) -> [f32; 4] {
    [
        from[0] + (to[0] - from[0]) * amount,
        from[1] + (to[1] - from[1]) * amount,
        from[2] + (to[2] - from[2]) * amount,
        from[3] + (to[3] - from[3]) * amount,
    ]
}

/// The byte a colour channel takes.
fn to_byte(channel: f32) -> u8 {
    (channel.clamp(0.0, 1.0) * 255.0).round() as u8
}
