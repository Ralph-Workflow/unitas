use std::path::{Path, PathBuf};

use unitas_asset::scene::{CameraClearFlags, SpriteDrawMode};
use unitas_render::Light2DKind;
use unitas_render::gpu::GpuLightKind;

use super::{
    CAMERA_BLOB_FLOATS, CAMERA_BLOB_SIZE, EntityId, RenderCameraParams, Vec3, path_buffer_offset,
    read_f32_le, read_u32_le, with_runtime_state,
};
use crate::runtime::RenderLight;
use crate::runtime::runtime_render::shadow_casting_mode_from_code;

const SPRITE_STATE_FLOATS: usize = 12;
const SPRITE_STATE_BYTES: usize = SPRITE_STATE_FLOATS * 4;
const SORTING_GROUP_STATE_INTS: usize = 3;
const SORTING_GROUP_STATE_BYTES: usize = SORTING_GROUP_STATE_INTS * 4;
const LIGHT2D_STATE_FLOATS: usize = 14;
const LIGHT2D_STATE_BYTES: usize = LIGHT2D_STATE_FLOATS * 4;
/// The index formats a mesh declares: 16-bit and 32-bit indices.
const MESH_INDEX_FORMAT_UINT16: u32 = 0;
const MESH_INDEX_FORMAT_UINT32: u32 = 1;
/// The largest vertex count a 16-bit index format addresses.
const MESH_UINT16_MAX_VERTICES: u32 = 65_535;
/// The blob slots that carry a packed bit pattern rather than a float.
const CAMERA_BLOB_CULLING_MASK_SLOT: usize = 6;
const CAMERA_BLOB_BACKGROUND_SLOT: usize = 11;

/// The camera settings a managed blob carries. The culling mask and the
/// background colour travel as packed bit patterns in their slots, so the
/// blob is read as bytes rather than as floats.
pub(crate) fn unpack_camera_blob(bytes: &[u8]) -> RenderCameraParams {
    let mut values = [0.0f32; CAMERA_BLOB_FLOATS];
    for (index, value) in values.iter_mut().enumerate() {
        *value = read_f32_le(bytes, index * 4);
    }
    let culling_mask = read_u32_le(bytes, CAMERA_BLOB_CULLING_MASK_SLOT * 4);
    let background = read_u32_le(bytes, CAMERA_BLOB_BACKGROUND_SLOT * 4);
    RenderCameraParams {
        orthographic: values[0] > 0.0,
        orthographic_size: values[0],
        field_of_view: values[1],
        near_clip_plane: values[2],
        far_clip_plane: values[3],
        depth: values[4],
        clear_flags: CameraClearFlags::from_code(values[5].clamp(0.0, 255.0) as u8),
        culling_mask,
        viewport_rect: [values[7], values[8], values[9], values[10]],
        background_color: [
            (background & 0xff) as f32 / 255.0,
            ((background >> 8) & 0xff) as f32 / 255.0,
            ((background >> 16) & 0xff) as f32 / 255.0,
        ],
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_buffer(handle: u64, capacity: u64) -> u64 {
    if capacity == 0 {
        return 0;
    }
    let Ok(size) = usize::try_from(capacity) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        if state.render_buffer.len() < size {
            state.render_buffer.resize(size, 0);
        }
        state.render_buffer.as_ptr() as usize as u64
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_buffer_word(handle: u64, offset: u64) -> u64 {
    let Ok(start) = usize::try_from(offset) else {
        return 0;
    };
    with_runtime_state(handle, |state| {
        if start >= state.render_buffer.len() {
            return 0;
        }
        let end = (start + 8).min(state.render_buffer.len());
        let mut chunk = [0u8; 8];
        chunk[..end - start].copy_from_slice(&state.render_buffer[start..end]);
        u64::from_le_bytes(chunk)
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_capture_scene(
    handle: u64,
    width: u32,
    height: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        match state.runtime.capture_scene_frame(width, height) {
            Ok(frame) => {
                let bytes = encode_capture_frame(&frame);
                let count = bytes.len();
                state.render_buffer = bytes;
                state.clear_error();
                match i32::try_from(count) {
                    Ok(value) => value,
                    Err(_) => {
                        state.set_error(
                            "-2 invalid argument: capture size exceeds the supported range",
                        );
                        -2
                    }
                }
            }
            Err(error) => {
                state.set_error(&error.to_string());
                error.class()
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

fn encode_capture_frame(frame: &unitas_render::CaptureFrame) -> Vec<u8> {
    let image_bytes = frame.image.as_bytes();
    let id_count = frame.id_map.len();
    let object_count = frame.objects.len();
    let mut bytes =
        Vec::with_capacity(16 + image_bytes.len() + (id_count * 4) + (object_count * 32));
    bytes.extend_from_slice(&frame.image.width.to_le_bytes());
    bytes.extend_from_slice(&frame.image.height.to_le_bytes());
    bytes.extend_from_slice(&(id_count as u32).to_le_bytes());
    bytes.extend_from_slice(&(object_count as u32).to_le_bytes());
    bytes.extend_from_slice(image_bytes);
    for id in &frame.id_map {
        bytes.extend_from_slice(&id.to_le_bytes());
    }
    for object in &frame.objects {
        bytes.extend_from_slice(&object.id.to_le_bytes());
        bytes.extend_from_slice(&object.bounds.x.to_le_bytes());
        bytes.extend_from_slice(&object.bounds.y.to_le_bytes());
        bytes.extend_from_slice(&object.bounds.width.to_le_bytes());
        bytes.extend_from_slice(&object.bounds.height.to_le_bytes());
        let name_bytes = object.name.as_bytes();
        bytes.extend_from_slice(&(name_bytes.len() as u32).to_le_bytes());
        bytes.extend_from_slice(name_bytes);
    }
    bytes
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_mesh_create(
    handle: u64,
    positions: *const f32,
    position_count: u32,
    normals: *const f32,
    normal_count: u32,
    indices: *const u32,
    index_count: u32,
) -> u64 {
    unitas_runtime_render_mesh_create_with_uvs(
        handle,
        positions,
        position_count,
        normals,
        normal_count,
        indices,
        index_count,
        positions,
        0,
        MESH_INDEX_FORMAT_UINT32,
    )
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_mesh_create_with_uvs(
    handle: u64,
    positions: *const f32,
    position_count: u32,
    normals: *const f32,
    normal_count: u32,
    indices: *const u32,
    index_count: u32,
    uvs: *const f32,
    uv_count: u32,
    index_format: u32,
) -> u64 {
    let vertex_count = position_count / 3;
    let uv_vertex_count = uv_count / 2;
    if !position_count.is_multiple_of(3)
        || !normal_count.is_multiple_of(3)
        || !index_count.is_multiple_of(3)
        || !uv_count.is_multiple_of(2)
        || position_count != normal_count
        || (uv_vertex_count != 0 && uv_vertex_count != vertex_count)
    {
        return with_runtime_state(handle, |state| {
            state.set_error(
                "-2 invalid argument: mesh vertex, normal, index and uv counts do not match",
            );
            0u64
        })
        .unwrap_or_default();
    }
    if index_format != MESH_INDEX_FORMAT_UINT16 && index_format != MESH_INDEX_FORMAT_UINT32 {
        return with_runtime_state(handle, |state| {
            state.set_error("-2 invalid argument: mesh index format is neither 16-bit nor 32-bit");
            0u64
        })
        .unwrap_or_default();
    }
    if index_format == MESH_INDEX_FORMAT_UINT16 && vertex_count > MESH_UINT16_MAX_VERTICES {
        return with_runtime_state(handle, |state| {
            state.set_error(
                "-2 invalid argument: mesh vertex count exceeds the 16-bit index format",
            );
            0u64
        })
        .unwrap_or_default();
    }
    with_runtime_state(handle, |state| {
        let position_bytes = position_count as usize * 4;
        let normal_bytes = normal_count as usize * 4;
        let index_bytes = index_count as usize * 4;
        let uv_bytes = uv_count as usize * 4;
        let Some(position_offset) = path_buffer_offset(state, positions as usize, position_bytes)
        else {
            state.set_error("-2 invalid argument: mesh position buffer is out of range");
            return 0u64;
        };
        let Some(normal_offset) = path_buffer_offset(state, normals as usize, normal_bytes) else {
            state.set_error("-2 invalid argument: mesh normal buffer is out of range");
            return 0u64;
        };
        let Some(index_offset) = path_buffer_offset(state, indices as usize, index_bytes) else {
            state.set_error("-2 invalid argument: mesh index buffer is out of range");
            return 0u64;
        };
        let Some(uv_offset) = path_buffer_offset(state, uvs as usize, uv_bytes) else {
            state.set_error("-2 invalid argument: mesh uv buffer is out of range");
            return 0u64;
        };
        let mut position_values = Vec::with_capacity(position_count as usize / 3);
        for index in 0..position_count as usize / 3 {
            let start = position_offset + index * 12;
            position_values.push(Vec3::new(
                read_f32_le(&state.path_buffer, start),
                read_f32_le(&state.path_buffer, start + 4),
                read_f32_le(&state.path_buffer, start + 8),
            ));
        }
        let mut normal_values = Vec::with_capacity(normal_count as usize / 3);
        for index in 0..normal_count as usize / 3 {
            let start = normal_offset + index * 12;
            normal_values.push(Vec3::new(
                read_f32_le(&state.path_buffer, start),
                read_f32_le(&state.path_buffer, start + 4),
                read_f32_le(&state.path_buffer, start + 8),
            ));
        }
        let mut index_values = Vec::with_capacity(index_count as usize);
        for index in 0..index_count as usize {
            index_values.push(read_u32_le(&state.path_buffer, index_offset + index * 4));
        }
        let mut uv_values = Vec::with_capacity(uv_count as usize / 2);
        for index in 0..uv_count as usize / 2 {
            let start = uv_offset + index * 8;
            uv_values.push([
                read_f32_le(&state.path_buffer, start),
                read_f32_le(&state.path_buffer, start + 4),
            ]);
        }
        state
            .runtime
            .create_render_mesh_with_uvs(position_values, normal_values, index_values, uv_values)
    })
    .unwrap_or_default()
}
}

/// The mesh records the render store holds for the renderers that draw them,
/// so the mesh tests read the vertices, the attributes and the bounds the
/// store computed.
#[derive(Clone, Debug, PartialEq)]
pub struct RenderMeshSnapshot {
    /// The vertex positions the store holds.
    pub positions: Vec<[f32; 3]>,
    /// The vertex normals the store holds.
    pub normals: Vec<[f32; 3]>,
    /// The index buffer the store holds.
    pub indices: Vec<u32>,
    /// The UV attribute the store computed.
    pub uvs: Vec<[f32; 2]>,
    /// The local-space bounds the store computed.
    pub bounds: Option<([f32; 3], [f32; 3])>,
}

/// The mesh records the render store holds for the renderers that draw them.
pub fn test_read_render_meshes(handle: u64) -> Vec<RenderMeshSnapshot> {
    with_runtime_state(handle, |state| {
        state
            .runtime
            .scene_renderables()
            .iter()
            .map(|renderable| RenderMeshSnapshot {
                positions: renderable
                    .mesh
                    .positions
                    .iter()
                    .map(|position| [position.x, position.y, position.z])
                    .collect(),
                normals: renderable
                    .mesh
                    .normals
                    .iter()
                    .map(|normal| [normal.x, normal.y, normal.z])
                    .collect(),
                indices: renderable.mesh.indices.clone(),
                uvs: renderable.attributes.uvs.clone(),
                bounds: renderable.bounds.map(|bounds| {
                    (
                        [bounds.min.x, bounds.min.y, bounds.min.z],
                        [bounds.max.x, bounds.max.y, bounds.max.z],
                    )
                }),
            })
            .collect()
    })
    .unwrap_or_default()
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_mesh_destroy(handle: u64, mesh: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.destroy_render_mesh(mesh) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: mesh handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_material_create(handle: u64) -> u64 {
    with_runtime_state(handle, |state| state.runtime.create_render_material()).unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_material_set_color(
    handle: u64,
    material: u64,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_material_color(material, [red, green, blue, alpha])
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: material handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_camera_create(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        if entity == 0 {
            state.set_error("-2 invalid argument: camera entity id is zero");
            return 0u64;
        }
        state
            .runtime
            .create_render_camera(Some(EntityId::new(entity)))
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_camera_update(
    handle: u64,
    camera: u64,
    blob: *const f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if blob.is_null() {
            state.set_error("-2 invalid argument: camera blob pointer is null");
            return -2;
        }
        let base = state.path_buffer.as_ptr() as usize;
        let address = blob as usize;
        if address < base {
            state.set_error("-2 invalid argument: camera blob buffer address mismatch");
            return -2;
        }
        let offset = address - base;
        if offset > state.path_buffer.len() {
            state.set_error("-2 invalid argument: camera blob buffer address mismatch");
            return -2;
        }
        if state.path_buffer.len() - offset < CAMERA_BLOB_SIZE {
            state.set_error("-2 invalid argument: camera blob is shorter than 48 bytes");
            return -2;
        }
        let params = unpack_camera_blob(&state.path_buffer[offset..offset + CAMERA_BLOB_SIZE]);
        if state.runtime.update_render_camera(camera, params) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: camera handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_renderer_create(
    handle: u64,
    entity: u64,
    mesh: u64,
    material: u64,
) -> u64 {
    with_runtime_state(handle, |state| {
        if entity == 0 {
            state.set_error("-2 invalid argument: renderer entity id is zero");
            return 0u64;
        }
        if mesh == 0 {
            state.set_error("-2 invalid argument: renderer mesh handle is zero");
            return 0u64;
        }
        if material == 0 {
            state.set_error("-2 invalid argument: renderer material handle is zero");
            return 0u64;
        }
        state.runtime.create_render_renderer(
            Some(EntityId::new(entity)),
            Some(mesh),
            Some(material),
        )
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_renderer_set_enabled(
    handle: u64,
    renderer: u64,
    enabled: u8,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_renderer_enabled(renderer, enabled != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: renderer handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_renderer_set_property_block_color(
    handle: u64,
    renderer: u64,
    red: f32,
    green: f32,
    blue: f32,
    alpha: f32,
    has_color: u8,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let color = if has_color != 0 {
            Some([red, green, blue, alpha])
        } else {
            None
        };
        if state
            .runtime
            .set_render_renderer_property_block_color(renderer, color)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: renderer handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_renderer_set_shadow_casting_mode(
    handle: u64,
    renderer: u64,
    mode: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(shadow_mode) = shadow_casting_mode_from_code(mode) else {
            state.set_error("-2 invalid argument: shadow casting mode is unknown");
            return -2;
        };
        if state
            .runtime
            .set_render_renderer_shadow_casting_mode(renderer, shadow_mode)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: renderer handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_renderer_get_shadow_casting_mode(
    handle: u64,
    renderer: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Some(shadow_mode) = state.runtime.render_renderer_shadow_casting_mode(renderer) else {
            state.set_error("-1 unknown handle: renderer handle is not valid");
            return -1;
        };
        state.clear_error();
        shadow_mode as i32
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_set_shadow_cascades(
    handle: u64,
    cascades: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if !matches!(cascades, 1 | 2 | 4) {
            state.set_error("-2 invalid argument: shadow cascade count must be 1, 2 or 4");
            return -2;
        }
        if state.runtime.set_quality_shadow_cascades(cascades) {
            state.clear_error();
            0
        } else {
            state.set_error("-3 not found: the runtime holds no quality level");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_get_shadow_cascades(handle: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        state.clear_error();
        i32::try_from(state.runtime.quality_shadow_cascades()).unwrap_or(i32::MAX)
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_set_shadow_distance(
    handle: u64,
    distance: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if !distance.is_finite() || distance < 0.0 {
            state.set_error("-2 invalid argument: shadow distance must be finite and not negative");
            return -2;
        }
        if state.runtime.set_quality_shadow_distance(f64::from(distance)) {
            state.clear_error();
            0
        } else {
            state.set_error("-3 not found: the runtime holds no quality level");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_get_shadow_distance(handle: u64) -> f32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.quality_shadow_distance() as f32
    })
    .unwrap_or(0.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_set_shadow_cascade2_split(
    handle: u64,
    split: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if !split.is_finite() || !(0.0..=1.0).contains(&split) {
            state.set_error("-2 invalid argument: shadow cascade 2 split must be within 0 and 1");
            return -2;
        }
        if state.runtime.set_quality_shadow_cascade2_split(f64::from(split)) {
            state.clear_error();
            0
        } else {
            state.set_error("-3 not found: the runtime holds no quality level");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_get_shadow_cascade2_split(handle: u64) -> f32 {
    with_runtime_state(handle, |state| {
        state.clear_error();
        state.runtime.quality_shadow_cascade2_split() as f32
    })
    .unwrap_or(0.0)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_set_shadow_cascade4_split(
    handle: u64,
    s0: f32,
    s1: f32,
    s2: f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let splits = [s0, s1, s2];
        if splits
            .iter()
            .any(|split| !split.is_finite() || !(0.0..=1.0).contains(split))
            || !(s0 <= s1 && s1 <= s2)
        {
            state.set_error(
                "-2 invalid argument: shadow cascade 4 splits must be within 0 and 1 and in ascending order",
            );
            return -2;
        }
        if state
            .runtime
            .set_quality_shadow_cascade4_split(splits.map(f64::from))
        {
            state.clear_error();
            0
        } else {
            state.set_error("-3 not found: the runtime holds no quality level");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_quality_get_shadow_cascade4_split(
    handle: u64,
    out_splits: *mut f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out_splits.is_null() {
            state.set_error("-2 invalid argument: output pointer is null");
            return -2;
        }
        let Some(offset) = path_buffer_offset(state, out_splits as usize, 12) else {
            state.set_error("-2 invalid argument: output buffer is out of range");
            return -2;
        };
        let splits = state.runtime.quality_shadow_cascade4_split();
        for (index, value) in splits.iter().enumerate() {
            let start = offset + index * 4;
            state.path_buffer[start..start + 4].copy_from_slice(&(*value as f32).to_le_bytes());
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light_create(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        if entity == 0 {
            state.set_error("-2 invalid argument: light entity id is zero");
            return 0u64;
        }
        state
            .runtime
            .create_render_light(Some(EntityId::new(entity)))
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light_update(
    handle: u64,
    light: u64,
    kind: u32,
    direction_x: f32,
    direction_y: f32,
    direction_z: f32,
    color_red: f32,
    color_green: f32,
    color_blue: f32,
    intensity: f32,
    range: f32,
    spot_angle_deg: f32,
    inner_spot_angle_deg: f32,
) -> i32 {
    let Some(light_kind) = light_kind_from_abi(kind) else {
        return with_runtime_state(handle, |state| {
            state.set_error("-2 invalid argument: light kind is not supported");
            -2
        })
        .unwrap_or(-2);
    };
    if !range.is_finite()
        || range < 0.0
        || !spot_angle_deg.is_finite()
        || !(0.0..=180.0).contains(&spot_angle_deg)
        || !inner_spot_angle_deg.is_finite()
        || !(0.0..=180.0).contains(&inner_spot_angle_deg)
    {
        return with_runtime_state(handle, |state| {
            state.set_error("-2 invalid argument: light range or spot angle is out of range");
            -2
        })
        .unwrap_or(-2);
    }
    match with_runtime_state(handle, |state| {
        let updated = RenderLight {
            entity: None,
            kind: light_kind,
            position: [0.0, 0.0, 0.0],
            direction: [direction_x, direction_y, direction_z],
            color: [color_red, color_green, color_blue],
            intensity,
            range,
            spot_angle_deg,
            inner_spot_angle_deg,
        };
        if state.runtime.update_render_light_full(light, updated) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

/// Maps the ABI light kind onto the render light kinds; the codes match
/// `UnityEngine.LightType` (directional, point, spot).
fn light_kind_from_abi(kind: u32) -> Option<GpuLightKind> {
    match kind {
        0 => Some(GpuLightKind::Directional),
        1 => Some(GpuLightKind::Point),
        2 => Some(GpuLightKind::Spot),
        _ => None,
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_frame(
    handle: u64,
    camera: u64,
    width: u32,
    height: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        match state.runtime.render_frame(camera, width, height) {
            Ok(bytes) => {
                let count = bytes.len();
                state.render_buffer = bytes;
                state.clear_error();
                match i32::try_from(count) {
                    Ok(value) => value,
                    Err(_) => {
                        state.set_error(
                            "-2 invalid argument: frame size exceeds the supported range",
                        );
                        -2
                    }
                }
            }
            Err(error) => {
                state.set_error(&error.to_string());
                error.class()
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_id_map(
    handle: u64,
    camera: u64,
    width: u32,
    height: u32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        match state.runtime.render_id_map(camera, width, height) {
            Ok(bytes) => {
                let count = bytes.len();
                state.render_buffer = bytes;
                state.clear_error();
                match i32::try_from(count) {
                    Ok(value) => value,
                    Err(_) => {
                        state.set_error(
                            "-2 invalid argument: id map size exceeds the supported range",
                        );
                        -2
                    }
                }
            }
            Err(error) => {
                state.set_error(&error.to_string());
                error.class()
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_camera_world_to_screen_point(
    handle: u64,
    camera: u64,
    x: f32,
    y: f32,
    z: f32,
    out: *mut f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out.is_null() {
            state.set_error("-2 invalid argument: output pointer is null");
            return -2;
        }
        let Some(offset) = path_buffer_offset(state, out as usize, 12) else {
            state.set_error("-2 invalid argument: output buffer is out of range");
            return -2;
        };
        match state
            .runtime
            .camera_world_to_screen_point(camera, [x, y, z])
        {
            Ok(values) => {
                for (index, value) in values.iter().enumerate() {
                    let start = offset + index * 4;
                    state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
                }
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                error.class()
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_camera_screen_point_to_ray(
    handle: u64,
    camera: u64,
    x: f32,
    y: f32,
    _z: f32,
    out: *mut f32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if out.is_null() {
            state.set_error("-2 invalid argument: output pointer is null");
            return -2;
        }
        let Some(offset) = path_buffer_offset(state, out as usize, 24) else {
            state.set_error("-2 invalid argument: output buffer is out of range");
            return -2;
        };
        match state
            .runtime
            .camera_screen_point_to_ray(camera, [x, y, 0.0])
        {
            Ok(values) => {
                for (index, value) in values.iter().enumerate() {
                    let start = offset + index * 4;
                    state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
                }
                state.clear_error();
                0
            }
            Err(error) => {
                state.set_error(&error.to_string());
                error.class()
            }
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}
ffi_export! {
pub extern "C" fn unitas_runtime_sprite_create(
    handle: u64,
    entity: u64,
    address: u64,
    length: u64,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let Ok(len) = usize::try_from(length) else {
        return -2;
    };
    match with_runtime_state(handle, |state| {
        let path = if len == 0 {
            None
        } else {
            match super::read_path_buffer(state, address as usize, len) {
                Ok(text) => Some(PathBuf::from(text)),
                Err(code) => return code,
            }
        };
        if state
            .runtime
            .create_runtime_sprite(EntityId::new(entity), path.as_deref())
        {
            state.clear_error();
            0
        } else {
            state.set_error("invalid argument: sprite entity id is zero");
            -2
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sprite_set_color(
    handle: u64,
    entity: u64,
    r: f32,
    g: f32,
    b: f32,
    a: f32,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_runtime_sprite_color(EntityId::new(entity), [r, g, b, a])
        {
            state.clear_error();
            0
        } else {
            state.set_error("not found: the entity draws no sprite");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sprite_set_sorting(
    handle: u64,
    entity: u64,
    sorting_layer: i32,
    sorting_order: i32,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_runtime_sprite_sorting(
            EntityId::new(entity),
            sorting_layer,
            sorting_order,
        ) {
            state.clear_error();
            0
        } else {
            state.set_error("not found: the entity draws no sprite");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sprite_set_flip(
    handle: u64,
    entity: u64,
    flip_x: u8,
    flip_y: u8,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_runtime_sprite_flip(
            EntityId::new(entity),
            flip_x != 0,
            flip_y != 0,
        ) {
            state.clear_error();
            0
        } else {
            state.set_error("not found: the entity draws no sprite");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sprite_set_enabled(handle: u64, entity: u64, enabled: u8) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_runtime_sprite_enabled(EntityId::new(entity), enabled != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("not found: the entity draws no sprite");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sprite_set_draw_mode(
    handle: u64,
    entity: u64,
    mode: u32,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    let mode = match mode {
        0 => SpriteDrawMode::Simple,
        1 => SpriteDrawMode::Sliced,
        2 => SpriteDrawMode::Tiled,
        _ => return -2,
    };
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_runtime_sprite_draw_mode(EntityId::new(entity), mode)
        {
            state.clear_error();
            0
        } else {
            state.set_error("invalid argument: sprite entity id is zero");
            -2
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sprite_get_state(
    handle: u64,
    entity: u64,
    blob: *mut f32,
) -> i32 {
    if entity == 0 || blob.is_null() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(offset) = path_buffer_offset(state, blob as usize, SPRITE_STATE_BYTES) else {
            state.set_error("invalid argument: output buffer is out of range");
            return -2;
        };
        let Some(values) = state.runtime.runtime_sprite_state(EntityId::new(entity)) else {
            state.set_error("not found: the entity draws no sprite");
            return -3;
        };
        for (index, value) in values.iter().enumerate() {
            let start = offset + index * 4;
            state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sorting_group_set(
    handle: u64,
    entity: u64,
    sorting_layer: i32,
    sorting_order: i32,
    enabled: u8,
) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_runtime_sorting_group(
            EntityId::new(entity),
            sorting_layer,
            sorting_order,
            enabled != 0,
        ) {
            state.clear_error();
            0
        } else {
            state.set_error("invalid argument: sorting group entity id is zero");
            -2
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sorting_group_clear(handle: u64, entity: u64) -> i32 {
    if entity == 0 {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .clear_runtime_sorting_group(EntityId::new(entity))
        {
            state.clear_error();
            0
        } else {
            state.set_error("not found: the entity holds no sorting group");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_sorting_group_get_state(
    handle: u64,
    entity: u64,
    blob: *mut f32,
) -> i32 {
    if entity == 0 || blob.is_null() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(offset) = path_buffer_offset(state, blob as usize, SORTING_GROUP_STATE_BYTES)
        else {
            state.set_error("invalid argument: output buffer is out of range");
            return -2;
        };
        let Some(values) = state
            .runtime
            .runtime_sorting_group_state(EntityId::new(entity))
        else {
            state.set_error("not found: the entity holds no sorting group");
            return -3;
        };
        for (index, value) in values.iter().enumerate() {
            let start = offset + index * 4;
            state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

fn light2d_kind_from_u32(value: u32) -> Option<Light2DKind> {
    match value {
        0 => Some(Light2DKind::Global),
        1 => Some(Light2DKind::Point),
        2 => Some(Light2DKind::Spot),
        _ => None,
    }
}

fn light2d_kind_to_u32(kind: Light2DKind) -> u32 {
    match kind {
        Light2DKind::Global => 0,
        Light2DKind::Point => 1,
        Light2DKind::Spot => 2,
    }
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_create(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        let entity_id = (entity != 0).then(|| EntityId::new(entity));
        state.clear_error();
        state.runtime.create_render_light_2d(entity_id)
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_destroy(handle: u64, light: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.destroy_render_light_2d(light) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_kind(
    handle: u64,
    light: u64,
    kind: u32,
) -> i32 {
    let Some(parsed) = light2d_kind_from_u32(kind) else {
        return match with_runtime_state(handle, |state| {
            state.set_error("-2 invalid argument: light2d kind is out of range");
            -2
        }) {
            Ok(code) => code,
            Err(code) => code,
        };
    };
    match with_runtime_state(handle, |state| {
        if state.runtime.set_render_light_2d_kind(light, parsed) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_get_kind(handle: u64, light: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if let Some(entry) = state.runtime.render_light_2d(light) {
            state.clear_error();
            light2d_kind_to_u32(entry.kind) as i32
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_color(
    handle: u64,
    light: u64,
    red: f32,
    green: f32,
    blue: f32,
) -> i32 {
    if !red.is_finite() || !green.is_finite() || !blue.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_light_2d_color(light, [red, green, blue])
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_intensity(
    handle: u64,
    light: u64,
    intensity: f32,
) -> i32 {
    if !intensity.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_render_light_2d_intensity(light, intensity) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_radii(
    handle: u64,
    light: u64,
    inner_radius: f32,
    outer_radius: f32,
) -> i32 {
    if !inner_radius.is_finite() || !outer_radius.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_light_2d_radii(light, inner_radius, outer_radius)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_angles(
    handle: u64,
    light: u64,
    inner_angle_deg: f32,
    outer_angle_deg: f32,
) -> i32 {
    if !inner_angle_deg.is_finite() || !outer_angle_deg.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_light_2d_angles(light, inner_angle_deg, outer_angle_deg)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_position(
    handle: u64,
    light: u64,
    x: f32,
    y: f32,
) -> i32 {
    if !x.is_finite() || !y.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_render_light_2d_position(light, [x, y]) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_direction(
    handle: u64,
    light: u64,
    x: f32,
    y: f32,
) -> i32 {
    if !x.is_finite() || !y.is_finite() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_render_light_2d_direction(light, [x, y]) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_set_enabled(
    handle: u64,
    light: u64,
    enabled: u8,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_light_2d_enabled(light, enabled != 0)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_light2d_get_state(
    handle: u64,
    light: u64,
    blob: *mut f32,
) -> i32 {
    if blob.is_null() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(offset) = path_buffer_offset(state, blob as usize, LIGHT2D_STATE_BYTES) else {
            state.set_error("-2 invalid argument: output buffer is out of range");
            return -2;
        };
        let Some(entry) = state.runtime.render_light_2d(light) else {
            state.set_error("-1 unknown handle: light2d handle is not valid");
            return -1;
        };
        let values: [f32; LIGHT2D_STATE_FLOATS] = [
            light2d_kind_to_u32(entry.kind) as f32,
            entry.color[0],
            entry.color[1],
            entry.color[2],
            entry.intensity,
            entry.position[0],
            entry.position[1],
            entry.direction[0],
            entry.direction[1],
            entry.inner_radius,
            entry.outer_radius,
            entry.inner_angle_deg,
            entry.outer_angle_deg,
            f32::from(u8::from(entry.enabled)),
        ];
        for (index, value) in values.iter().enumerate() {
            let start = offset + index * 4;
            state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

const TILEMAP_BOUNDS_INTS: usize = 6;
const TILEMAP_BOUNDS_BYTES: usize = TILEMAP_BOUNDS_INTS * 4;
const TILEMAP_TILE_BYTES: usize = 8;

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_create(handle: u64, entity: u64) -> u64 {
    with_runtime_state(handle, |state| {
        let entity_id = (entity != 0).then(|| EntityId::new(entity));
        state.clear_error();
        state.runtime.create_render_tilemap(entity_id)
    })
    .unwrap_or_default()
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_destroy(handle: u64, tilemap: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.destroy_render_tilemap(tilemap) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_set_mode(
    handle: u64,
    tilemap: u64,
    mode: u32,
) -> i32 {
    if mode > 1 {
        return match with_runtime_state(handle, |state| {
            state.set_error("-2 invalid argument: tilemap mode is out of range");
            -2
        }) {
            Ok(code) => code,
            Err(code) => code,
        };
    }
    match with_runtime_state(handle, |state| {
        if state.runtime.set_render_tilemap_mode(tilemap, mode) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_set_sorting_layer(
    handle: u64,
    tilemap: u64,
    sorting_layer: i32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_tilemap_sorting_layer(tilemap, sorting_layer)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_set_sorting_order(
    handle: u64,
    tilemap: u64,
    sorting_order: i32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if state
            .runtime
            .set_render_tilemap_sorting_order(tilemap, sorting_order)
        {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_get_tile(
    handle: u64,
    tilemap: u64,
    x: i32,
    y: i32,
    z: i32,
    blob: *mut u64,
) -> i32 {
    if blob.is_null() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(offset) = path_buffer_offset(state, blob as usize, TILEMAP_TILE_BYTES) else {
            state.set_error("-2 invalid argument: output buffer is out of range");
            return -2;
        };
        if !state.runtime.render_tilemap_handles().contains(&tilemap) {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            return -1;
        }
        let tile = state
            .runtime
            .render_tilemap_tile(tilemap, [x, y, z])
            .unwrap_or(0);
        state.path_buffer[offset..offset + TILEMAP_TILE_BYTES].copy_from_slice(&tile.to_le_bytes());
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_set_tile(
    handle: u64,
    tilemap: u64,
    x: i32,
    y: i32,
    z: i32,
    tile: u64,
    path_address: u64,
    path_length: u64,
) -> i32 {
    match with_runtime_state(handle, |state| {
        let Ok(length) = usize::try_from(path_length) else {
            state.set_error("-2 invalid argument: sprite path length is out of range");
            return -2;
        };
        let path = match super::read_path_buffer(state, path_address as usize, length) {
            Ok(path) => path,
            Err(code) => return code,
        };
        if !state.runtime.render_tilemap_handles().contains(&tilemap) {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            return -1;
        }
        if state
            .runtime
            .set_render_tilemap_tile(tilemap, [x, y, z], tile, Path::new(&path))
        {
            state.clear_error();
            0
        } else {
            state.set_error("-3 not found: the tile sprite could not be imported");
            -3
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_remove_tile(
    handle: u64,
    tilemap: u64,
    x: i32,
    y: i32,
    z: i32,
) -> i32 {
    match with_runtime_state(handle, |state| {
        if !state.runtime.render_tilemap_handles().contains(&tilemap) {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            return -1;
        }
        if state.runtime.remove_render_tilemap_tile(tilemap, [x, y, z]) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_clear_tiles(handle: u64, tilemap: u64) -> i32 {
    match with_runtime_state(handle, |state| {
        if state.runtime.clear_render_tilemap_tiles(tilemap) {
            state.clear_error();
            0
        } else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            -1
        }
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_render_tilemap_get_cell_bounds(
    handle: u64,
    tilemap: u64,
    blob: *mut i32,
) -> i32 {
    if blob.is_null() {
        return -2;
    }
    match with_runtime_state(handle, |state| {
        let Some(offset) = path_buffer_offset(state, blob as usize, TILEMAP_BOUNDS_BYTES) else {
            state.set_error("-2 invalid argument: output buffer is out of range");
            return -2;
        };
        let Some(bounds) = state.runtime.render_tilemap_bounds(tilemap) else {
            state.set_error("-1 unknown handle: tilemap handle is not valid");
            return -1;
        };
        let values = [
            bounds.0[0],
            bounds.0[1],
            bounds.0[2],
            bounds.1[0],
            bounds.1[1],
            bounds.1[2],
        ];
        for (index, value) in values.iter().enumerate() {
            let start = offset + index * 4;
            state.path_buffer[start..start + 4].copy_from_slice(&value.to_le_bytes());
        }
        state.clear_error();
        0
    }) {
        Ok(code) => code,
        Err(code) => code,
    }
}
}

#[cfg(test)]
mod light_update_tests {
    use super::*;
    use crate::{unitas_runtime_destroy, unitas_runtime_new};

    #[test]
    fn render_light_update_abi_carries_kind_range_and_angles()
    -> Result<(), Box<dyn std::error::Error>> {
        let handle = unitas_runtime_new();
        assert_ne!(handle, 0);
        let light = unitas_runtime_render_light_create(handle, 42);
        assert_ne!(light, 0);

        assert_eq!(
            unitas_runtime_render_light_update(
                handle, light, 2, 0.0, -1.0, 0.0, 1.0, 0.5, 0.25, 2.5, 45.0, 45.0, 20.0,
            ),
            0
        );

        let lights = crate::abi::with_runtime_state(handle, |state| state.runtime.lights())
            .map_err(|code| format!("runtime state is not reachable: {code}"))?;
        assert_eq!(lights.len(), 1);
        let spot = lights[0];
        assert_eq!(spot.kind, GpuLightKind::Spot);
        assert_eq!(
            [spot.direction.x, spot.direction.y, spot.direction.z],
            [0.0, -1.0, 0.0]
        );
        assert_eq!(spot.color, [1.0, 0.5, 0.25]);
        assert_eq!(spot.intensity, 2.5);
        assert_eq!(spot.range, 45.0);
        assert_eq!(spot.spot_angle_deg, 45.0);
        assert_eq!(spot.inner_spot_angle_deg, 20.0);
        assert_eq!(unitas_runtime_destroy(handle), 0);
        Ok(())
    }

    #[test]
    fn render_light_update_abi_rejects_bad_kind_range_and_handle() {
        let handle = unitas_runtime_new();
        let light = unitas_runtime_render_light_create(handle, 43);
        assert_ne!(light, 0);

        assert_eq!(
            unitas_runtime_render_light_update(
                handle, light, 3, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 10.0, 30.0, 20.0,
            ),
            -2
        );
        assert_eq!(
            unitas_runtime_render_light_update(
                handle, light, 1, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, -1.0, 30.0, 20.0,
            ),
            -2
        );
        assert_eq!(
            unitas_runtime_render_light_update(
                handle, light, 1, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 10.0, 200.0, 20.0,
            ),
            -2
        );
        assert_eq!(
            unitas_runtime_render_light_update(
                handle, 0, 1, 0.0, 1.0, 0.0, 1.0, 1.0, 1.0, 1.0, 10.0, 30.0, 20.0,
            ),
            -1
        );
        assert_eq!(unitas_runtime_destroy(handle), 0);
    }
}

#[cfg(test)]
mod shadow_casting_abi_tests {
    use super::*;
    use crate::runtime::runtime_render::shadow_casting_mode_from_code;
    use unitas_asset::project_settings::{QualityLevel, QualitySettings};
    use unitas_render::ShadowCastingMode;

    /// The quality level the shadow ABI round trips against.
    fn quality_level() -> QualityLevel {
        QualityLevel {
            name: String::from("Test"),
            pixel_light_count: 2,
            shadows: 1,
            shadow_resolution: 1,
            shadow_cascades: 1,
            shadow_cascade2_split: 1.0 / 3.0,
            shadow_cascade4_split: [1.0 / 15.0, 0.2, 7.0 / 15.0],
            shadow_distance: 50.0,
            texture_quality: 0,
            anisotropic_textures: 0,
            anti_aliasing: 0,
            v_sync_count: 1,
            lod_bias: 1.0,
            custom_render_pipeline_guid: None,
        }
    }

    /// The runtime of the handle holds one quality level, so the shadow
    /// setters have a level to write into.
    fn runtime_with_quality(handle: u64) {
        let _ = with_runtime_state(handle, |state| {
            state.runtime.quality_settings = QualitySettings {
                current_quality: 0,
                levels: vec![quality_level()],
                per_platform_default_quality: Vec::new(),
            };
        });
    }

    fn renderer_for(handle: u64) -> u64 {
        with_runtime_state(handle, |state| {
            state
                .runtime
                .create_render_renderer(Some(EntityId::new(7)), Some(1), Some(2))
        })
        .unwrap_or_default()
    }

    #[test]
    fn the_renderer_shadow_casting_mode_abi_round_trips() {
        let handle = crate::unitas_runtime_new();
        assert_ne!(handle, 0);
        let renderer = renderer_for(handle);
        assert_ne!(renderer, 0);

        for (code, expected) in [
            (0, ShadowCastingMode::Off),
            (1, ShadowCastingMode::On),
            (2, ShadowCastingMode::TwoSided),
            (3, ShadowCastingMode::ShadowsOnly),
        ] {
            assert_eq!(
                unitas_runtime_render_renderer_set_shadow_casting_mode(handle, renderer, code),
                0
            );
            assert_eq!(
                unitas_runtime_render_renderer_get_shadow_casting_mode(handle, renderer),
                expected as i32
            );
            assert_eq!(
                shadow_casting_mode_from_code(code),
                Some(expected),
                "the mode code names the casting mode"
            );
        }

        assert_eq!(
            unitas_runtime_render_renderer_set_shadow_casting_mode(handle, renderer, 4),
            -2
        );
        assert_eq!(
            unitas_runtime_render_renderer_set_shadow_casting_mode(handle, 9999, 1),
            -1
        );
        assert_eq!(
            unitas_runtime_render_renderer_get_shadow_casting_mode(handle, 9999),
            -1
        );
        assert_eq!(
            unitas_runtime_render_renderer_set_shadow_casting_mode(0, renderer, 1),
            -1
        );
        assert_eq!(
            unitas_runtime_render_renderer_get_shadow_casting_mode(0, renderer),
            -1
        );
        assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn the_quality_shadow_abi_round_trips_through_the_quality_level() {
        let handle = crate::unitas_runtime_new();
        assert_ne!(handle, 0);
        runtime_with_quality(handle);

        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascades(handle, 4),
            0
        );
        assert_eq!(unitas_runtime_render_quality_get_shadow_cascades(handle), 4);
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_distance(handle, 42.0),
            0
        );
        assert_eq!(
            unitas_runtime_render_quality_get_shadow_distance(handle),
            42.0
        );
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascade2_split(handle, 0.25),
            0
        );
        assert_eq!(
            unitas_runtime_render_quality_get_shadow_cascade2_split(handle),
            0.25
        );
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascade4_split(handle, 0.1, 0.2, 0.3),
            0
        );

        let address = crate::abi::unitas_runtime_path_buffer(handle, 12);
        assert_ne!(address, 0);
        assert_eq!(
            unitas_runtime_render_quality_get_shadow_cascade4_split(handle, address as *mut f32),
            0
        );
        let splits = with_runtime_state(handle, |state| {
            (0..3)
                .map(|index| read_f32_le(&state.path_buffer, index * 4))
                .collect::<Vec<f32>>()
        })
        .unwrap_or_default();
        assert_eq!(splits, vec![0.1, 0.2, 0.3]);
        assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn the_quality_shadow_abi_rejects_invalid_arguments() {
        let handle = crate::unitas_runtime_new();
        assert_ne!(handle, 0);
        runtime_with_quality(handle);

        for cascades in [0, 3, 5, 16] {
            assert_eq!(
                unitas_runtime_render_quality_set_shadow_cascades(handle, cascades),
                -2
            );
        }
        for distance in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY, -1.0] {
            assert_eq!(
                unitas_runtime_render_quality_set_shadow_distance(handle, distance),
                -2
            );
        }
        for split in [f32::NAN, f32::INFINITY, -0.1, 1.1] {
            assert_eq!(
                unitas_runtime_render_quality_set_shadow_cascade2_split(handle, split),
                -2
            );
        }
        for splits in [
            [f32::NAN, 0.2, 0.3],
            [0.1, f32::INFINITY, 0.3],
            [-0.1, 0.2, 0.3],
            [0.1, 0.2, 1.1],
            [0.5, 0.2, 0.3],
            [0.1, 0.3, 0.2],
        ] {
            assert_eq!(
                unitas_runtime_render_quality_set_shadow_cascade4_split(
                    handle, splits[0], splits[1], splits[2],
                ),
                -2
            );
        }

        assert_eq!(unitas_runtime_render_quality_set_shadow_cascades(0, 2), -1);
        assert_eq!(unitas_runtime_render_quality_get_shadow_cascades(0), -1);
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_distance(0, 10.0),
            -1
        );
        assert_eq!(unitas_runtime_render_quality_get_shadow_distance(0), 0.0);
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascade2_split(0, 0.5),
            -1
        );
        assert_eq!(
            unitas_runtime_render_quality_get_shadow_cascade2_split(0),
            0.0
        );
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascade4_split(0, 0.1, 0.2, 0.3),
            -1
        );
        assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn the_quality_shadow_abi_reports_a_runtime_without_a_quality_level() {
        let handle = crate::unitas_runtime_new();
        assert_ne!(handle, 0);

        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascades(handle, 2),
            -3
        );
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_distance(handle, 40.0),
            -3
        );
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascade2_split(handle, 0.25),
            -3
        );
        assert_eq!(
            unitas_runtime_render_quality_set_shadow_cascade4_split(handle, 0.1, 0.2, 0.3),
            -3
        );
        assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    }

    #[test]
    fn the_quality_shadow_split_getter_stays_inside_the_path_buffer() {
        let handle = crate::unitas_runtime_new();
        assert_ne!(handle, 0);
        runtime_with_quality(handle);
        let address = crate::abi::unitas_runtime_path_buffer(handle, 12);
        assert_ne!(address, 0);

        assert_eq!(
            unitas_runtime_render_quality_get_shadow_cascade4_split(handle, std::ptr::null_mut()),
            -2
        );
        assert_eq!(
            unitas_runtime_render_quality_get_shadow_cascade4_split(
                handle,
                (address + 4) as *mut f32
            ),
            -2
        );
        assert_eq!(
            unitas_runtime_render_quality_get_shadow_cascade4_split(handle, 0x1000 as *mut f32),
            -2
        );
        assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    }
}

#[cfg(test)]
mod camera_update_tests {
    use super::*;

    #[test]
    fn render_camera_blob_carries_the_camera_contract() {
        let params = RenderCameraParams {
            orthographic: true,
            orthographic_size: 2.0,
            field_of_view: 60.0,
            near_clip_plane: 0.1,
            far_clip_plane: 100.0,
            background_color: [1.0, 0.0, 0.0],
            depth: 3.0,
            viewport_rect: [0.1, 0.2, 0.5, 0.25],
            clear_flags: CameraClearFlags::SolidColor,
            culling_mask: 0x0f0f_0f0f,
        };
        let mut blob = [0u8; CAMERA_BLOB_SIZE];
        let floats = [
            params.orthographic_size,
            params.field_of_view,
            params.near_clip_plane,
            params.far_clip_plane,
            params.depth,
            params.clear_flags.code() as f32,
        ];
        for (index, value) in floats.iter().enumerate() {
            let offset = index * 4;
            blob[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        for (index, value) in params.viewport_rect.iter().enumerate() {
            let offset = (7 + index) * 4;
            blob[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
        }
        blob[24..28].copy_from_slice(&params.culling_mask.to_le_bytes());
        blob[44..48].copy_from_slice(&255u32.to_le_bytes());

        let unpacked = unpack_camera_blob(&blob);
        assert!(unpacked.orthographic, "the blob keeps the projection kind");
        assert_eq!(unpacked.depth, 3.0, "the blob carries the camera depth");
        assert_eq!(
            unpacked.viewport_rect,
            [0.1, 0.2, 0.5, 0.25],
            "the blob carries the viewport rectangle"
        );
        assert_eq!(
            unpacked.clear_flags,
            CameraClearFlags::SolidColor,
            "the blob carries the clear mode"
        );
        assert_eq!(
            unpacked.culling_mask, 0x0f0f_0f0f,
            "the blob carries the culling mask"
        );
        assert_eq!(
            unpacked.background_color,
            [1.0, 0.0, 0.0],
            "the blob carries the background colour"
        );
    }
}
