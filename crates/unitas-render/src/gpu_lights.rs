//! Packing of the scene lighting uniforms shared by every 3D pass.

use crate::math::{Mat4, Vec3};
use crate::model::{DirectionalLight, GpuLight, GpuLightKind, MAX_GPU_LIGHTS};
use crate::shadow::{CascadeData, ShadowSettings, cascade_count, light_view_projection};

use super::GLOBAL_FLOATS;
use crate::skybox::EnvironmentSettings;

/// Writes the per-light records that follow the scalar globals.
pub(crate) fn pack_light_uniforms(globals: &mut [f32; GLOBAL_FLOATS], lights: &[GpuLight]) {
    for (index, item) in lights.iter().take(MAX_GPU_LIGHTS).enumerate() {
        let base = 52 + index * 16;
        globals[base] = item.position.x;
        globals[base + 1] = item.position.y;
        globals[base + 2] = item.position.z;
        globals[base + 3] = item.range.max(0.0);
        let dir = item.direction.normalize();
        globals[base + 4] = dir.x;
        globals[base + 5] = dir.y;
        globals[base + 6] = dir.z;
        globals[base + 7] = match item.kind {
            GpuLightKind::Directional => 0.0,
            GpuLightKind::Point => 1.0,
            GpuLightKind::Spot => 2.0,
        };
        globals[base + 8] = item.color[0];
        globals[base + 9] = item.color[1];
        globals[base + 10] = item.color[2];
        globals[base + 11] = item.intensity.max(0.0);
        let outer_half = (item.spot_angle_deg.clamp(1.0, 179.0) * 0.5).to_radians();
        let inner_half = (item
            .inner_spot_angle_deg
            .clamp(0.0, item.spot_angle_deg.clamp(1.0, 179.0))
            * 0.5)
            .to_radians();
        let cos_outer = outer_half.cos();
        let cos_inner = inner_half.cos().max(cos_outer + 1e-4);
        globals[base + 12] = cos_outer;
        globals[base + 13] = cos_inner;
    }
}

/// The float index of the first cascade matrix in the globals block.
const CASCADE_VP_BASE: usize = 236;
/// The float index of the first cascade atlas rectangle in the globals block.
const CASCADE_UV_BASE: usize = 300;
/// The float index of the cascade split depths in the globals block.
const CASCADE_SPLIT_BASE: usize = 316;
/// The float index of the camera forward vector in the globals block.
const CAMERA_FORWARD_BASE: usize = 320;

/// Inputs for packing the uniform block every scene shader reads.
pub(crate) struct PackGlobalsUniformParams<'a> {
    pub view_proj: Mat4,
    pub camera_pos: Vec3,
    pub light: &'a DirectionalLight,
    pub lights: &'a [GpuLight],
    pub ambient: [f32; 3],
    pub shadow_settings: ShadowSettings,
    pub shadow_size: u32,
    pub cascades: CascadeData,
    pub environment: &'a EnvironmentSettings,
}

/// Packs the uniform block every scene shader reads.
pub(crate) fn pack_globals_uniform(params: &PackGlobalsUniformParams<'_>) -> [f32; GLOBAL_FLOATS] {
    let PackGlobalsUniformParams {
        view_proj,
        camera_pos,
        light,
        lights,
        ambient,
        shadow_settings,
        shadow_size,
        cascades,
        environment,
    } = params;
    let mut globals = [0.0f32; GLOBAL_FLOATS];
    globals[0..16].copy_from_slice(view_proj.as_array());
    let direction = light.direction.normalize();
    let light_vp = light_view_projection(direction, *camera_pos, shadow_settings.distance);
    globals[16..32].copy_from_slice(light_vp.as_array());
    globals[32] = direction.x;
    globals[33] = direction.y;
    globals[34] = direction.z;
    globals[35] = light.intensity.clamp(0.0, 1.0);
    globals[36] = light.color[0];
    globals[37] = light.color[1];
    globals[38] = light.color[2];
    globals[39] = 1.0 - globals[35];
    globals[40] = camera_pos.x;
    globals[41] = camera_pos.y;
    globals[42] = camera_pos.z;
    let shadow_active = shadow_settings.enabled && *shadow_size > 0 && globals[35] > 0.0;
    globals[44] = if shadow_active { 1.0 } else { 0.0 };
    globals[45] = if shadow_settings.soft { 1.0 } else { 0.0 };
    globals[46] = if *shadow_size > 0 {
        1.0 / (*shadow_size as f32)
    } else {
        0.0
    };
    globals[47] = 0.0015;
    let count = lights.len().min(MAX_GPU_LIGHTS);
    globals[48] = ambient[0].max(0.0);
    globals[49] = ambient[1].max(0.0);
    globals[50] = ambient[2].max(0.0);
    globals[51] = count as f32;
    pack_light_uniforms(&mut globals, lights);
    pack_environment_uniforms(&mut globals, environment);
    let inverse = view_proj.inverse().unwrap_or_default();
    globals[220..236].copy_from_slice(inverse.as_array());
    pack_cascade_uniforms(
        &mut globals,
        cascades,
        cascade_count(shadow_settings),
        shadow_active,
    );
    globals
}

/// Writes the cascade matrices, atlas rectangles, split depths, and camera
/// forward vector the scene shader selects a shadow cascade with.
fn pack_cascade_uniforms(
    globals: &mut [f32; GLOBAL_FLOATS],
    cascades: &CascadeData,
    count: u32,
    active: bool,
) {
    for (index, matrix) in cascades.view_projs.iter().enumerate() {
        let base = CASCADE_VP_BASE + index * 16;
        globals[base..base + 16].copy_from_slice(matrix.as_array());
    }
    for (index, rect) in cascades.uv_rects.iter().enumerate() {
        let base = CASCADE_UV_BASE + index * 4;
        globals[base..base + 4].copy_from_slice(rect);
    }
    globals[CASCADE_SPLIT_BASE..CASCADE_SPLIT_BASE + 4].copy_from_slice(&cascades.split_depths);
    globals[CAMERA_FORWARD_BASE] = cascades.camera_forward.x;
    globals[CAMERA_FORWARD_BASE + 1] = cascades.camera_forward.y;
    globals[CAMERA_FORWARD_BASE + 2] = cascades.camera_forward.z;
    globals[CAMERA_FORWARD_BASE + 3] = if active { count as f32 } else { 0.0 };
}

/// Writes the ambient, fog, and skybox records that follow the light array.
fn pack_environment_uniforms(
    globals: &mut [f32; GLOBAL_FLOATS],
    environment: &EnvironmentSettings,
) {
    let ambient = &environment.ambient;
    globals[180] = ambient.sky_color[0].max(0.0);
    globals[181] = ambient.sky_color[1].max(0.0);
    globals[182] = ambient.sky_color[2].max(0.0);
    globals[183] = if ambient.enabled { 1.0 } else { 0.0 };
    globals[184] = ambient.equator_color[0].max(0.0);
    globals[185] = ambient.equator_color[1].max(0.0);
    globals[186] = ambient.equator_color[2].max(0.0);
    globals[187] = 0.0;
    globals[188] = ambient.ground_color[0].max(0.0);
    globals[189] = ambient.ground_color[1].max(0.0);
    globals[190] = ambient.ground_color[2].max(0.0);
    globals[191] = 0.0;
    let fog = &environment.fog;
    globals[192] = if fog.enabled { 1.0 } else { 0.0 };
    globals[193] = fog.kind.code();
    globals[194] = fog.density.max(0.0);
    globals[195] = 0.0;
    globals[196] = fog.color[0].max(0.0);
    globals[197] = fog.color[1].max(0.0);
    globals[198] = fog.color[2].max(0.0);
    globals[199] = fog.color[3];
    globals[200] = fog.start;
    globals[201] = fog.end;
    globals[202] = 0.0;
    globals[203] = 0.0;
    let skybox = &environment.skybox;
    globals[204] = skybox.zenith_color[0].max(0.0);
    globals[205] = skybox.zenith_color[1].max(0.0);
    globals[206] = skybox.zenith_color[2].max(0.0);
    globals[207] = skybox.zenith_color[3];
    globals[208] = skybox.horizon_color[0].max(0.0);
    globals[209] = skybox.horizon_color[1].max(0.0);
    globals[210] = skybox.horizon_color[2].max(0.0);
    globals[211] = skybox.horizon_color[3];
    let sun = skybox.sun_vector();
    globals[212] = sun.x;
    globals[213] = sun.y;
    globals[214] = sun.z;
    globals[215] = skybox.sun_disc_intensity.max(0.0);
    globals[216] = skybox.sun_color[0].max(0.0);
    globals[217] = skybox.sun_color[1].max(0.0);
    globals[218] = skybox.sun_color[2].max(0.0);
    globals[219] = skybox.sun_color[3];
}

/// The clear color of a frame.
pub(crate) fn background_color(background: [f32; 3]) -> wgpu::Color {
    wgpu::Color {
        r: f64::from(background[0]),
        g: f64::from(background[1]),
        b: f64::from(background[2]),
        a: 1.0,
    }
}
