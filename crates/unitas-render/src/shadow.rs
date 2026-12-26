use crate::camera::{Camera, look_at};
use crate::math::{Mat4, Vec3};

const DEFAULT_CASCADE2_SPLIT: f32 = 1.0 / 3.0;

const DEFAULT_CASCADE4_SPLITS: [f32; 3] = [1.0 / 15.0, 0.2, 7.0 / 15.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ShadowCastingMode {
    Off = 0,
    #[default]
    On = 1,
    TwoSided = 2,
    ShadowsOnly = 3,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ShadowSettings {
    pub enabled: bool,
    pub soft: bool,
    pub resolution_index: u32,
    pub distance: f32,
    pub cascade_count: u32,
    pub cascade2_split: f32,
    pub cascade4_splits: [f32; 3],
}

impl ShadowSettings {
    #[must_use]
    pub const fn disabled() -> Self {
        Self {
            enabled: false,
            soft: false,
            resolution_index: 0,
            distance: 0.0,
            cascade_count: 1,
            cascade2_split: DEFAULT_CASCADE2_SPLIT,
            cascade4_splits: DEFAULT_CASCADE4_SPLITS,
        }
    }
}

impl Default for ShadowSettings {
    fn default() -> Self {
        Self::disabled()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct CascadeData {
    pub view_projs: [Mat4; 4],
    pub split_depths: [f32; 4],
    pub uv_rects: [[f32; 4]; 4],
    pub camera_forward: Vec3,
}

#[must_use]
pub fn next_power_of_two(value: u32) -> u32 {
    if value <= 1 {
        1
    } else if value > (1_u32 << 31) {
        1_u32 << 31
    } else {
        value.next_power_of_two()
    }
}

#[must_use]
pub fn shadow_map_size(pixel_size: u32, resolution_index: u32, max_texels: u32) -> u32 {
    let multiplier = match resolution_index {
        0 => 0.125_f64,
        1 => 0.25_f64,
        2 => 0.5_f64,
        _ => 1.0_f64,
    };
    let scaled = (f64::from(pixel_size) * multiplier * 3.8).max(0.0);
    let raw = if scaled >= f64::from(u32::MAX) {
        u32::MAX
    } else {
        scaled as u32
    };
    let cap = max_texels.max(64);
    next_power_of_two(raw).clamp(64, cap)
}

#[must_use]
pub fn light_view_projection(light_dir: Vec3, camera_position: Vec3, distance: f32) -> Mat4 {
    let half_extent = if distance > 0.0 {
        distance.max(1.0)
    } else {
        1.0
    };
    let dir = {
        let normalized = light_dir.normalize();
        if normalized.length_squared() > 1e-8 {
            normalized
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        }
    };
    let up = if dir.y.abs() < 0.99 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let eye = camera_position + dir.scale(half_extent);
    let view = look_at(eye, camera_position, up);
    let proj = Camera::orthographic(half_extent, 1.0, 0.0, 2.0 * half_extent).projection_matrix();
    proj * view
}

#[must_use]
pub fn camera_world_position(view: Mat4) -> Vec3 {
    let m = view.as_array();
    Vec3::new(
        -(m[0] * m[12] + m[1] * m[13] + m[2] * m[14]),
        -(m[4] * m[12] + m[5] * m[13] + m[6] * m[14]),
        -(m[8] * m[12] + m[9] * m[13] + m[10] * m[14]),
    )
}

#[must_use]
pub fn camera_forward(view: Mat4) -> Vec3 {
    let m = view.as_array();
    Vec3::new(-m[2], -m[6], -m[10]).normalize()
}

#[must_use]
pub fn cascade_count(settings: &ShadowSettings) -> u32 {
    match settings.cascade_count {
        2 => 2,
        4 => 4,
        _ => 1,
    }
}

#[must_use]
pub fn cascade_uv_rects(count: u32) -> [[f32; 4]; 4] {
    match count {
        2 => [
            [0.0, 0.0, 0.5, 1.0],
            [0.5, 0.0, 0.5, 1.0],
            [0.0; 4],
            [0.0; 4],
        ],
        4 => [
            [0.0, 0.0, 0.5, 0.5],
            [0.5, 0.0, 0.5, 0.5],
            [0.0, 0.5, 0.5, 0.5],
            [0.5, 0.5, 0.5, 0.5],
        ],
        _ => [[0.0, 0.0, 1.0, 1.0], [0.0; 4], [0.0; 4], [0.0; 4]],
    }
}

fn finite_split(value: f32, fallback: f32) -> f32 {
    if value.is_finite() { value } else { fallback }
}

#[must_use]
pub fn cascade_split_depths(camera: &Camera, settings: &ShadowSettings) -> [f32; 4] {
    let near = camera.near.max(0.0);
    let far = settings.distance.max(near + 1e-3);
    let range = far - near;
    let mut splits = [far; 4];
    match cascade_count(settings) {
        2 => {
            let split =
                finite_split(settings.cascade2_split, DEFAULT_CASCADE2_SPLIT).clamp(0.0, 1.0);
            splits[0] = near + range * split;
            splits[1] = far;
        }
        4 => {
            let mut previous = 0.0;
            for (index, split) in settings.cascade4_splits.iter().enumerate() {
                let clamped = finite_split(*split, DEFAULT_CASCADE4_SPLITS[index]).clamp(0.0, 1.0);
                let monotonic = clamped.max(previous);
                previous = monotonic;
                splits[index] = near + range * monotonic;
            }
            splits[3] = far;
        }
        _ => {}
    }
    splits
}

fn cascade_tile_divisors(count: u32) -> [f32; 2] {
    match count {
        2 => [2.0, 1.0],
        4 => [2.0, 2.0],
        _ => [1.0, 1.0],
    }
}

#[must_use]
pub fn cascade_tile_texels(shadow_map_size: u32, count: u32) -> [f32; 2] {
    let divisors = cascade_tile_divisors(count);
    let size = shadow_map_size.max(64) as f32;
    [size / divisors[0], size / divisors[1]]
}

fn normalized_light_dir(light_dir: Vec3) -> Vec3 {
    let normalized = light_dir.normalize();
    if normalized.length_squared() > 1e-8 {
        normalized
    } else {
        Vec3::new(0.0, 1.0, 0.0)
    }
}

fn slice_corners(camera: &Camera, near: f32, far: f32) -> [Vec3; 8] {
    let (half_height, half_width, perspective) = match camera.orthographic_size {
        Some(size) => (size.max(1e-3), size.max(1e-3) * camera.aspect, false),
        None => {
            let tangent = (camera.fov_y_degrees.to_radians() * 0.5).tan();
            (tangent, tangent * camera.aspect, true)
        }
    };
    let signs = [(-1.0f32, -1.0f32), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
    let mut corners = [Vec3::ZERO; 8];
    for (plane, depth) in [near, far].iter().enumerate() {
        let depth = depth.max(0.0);
        let (width, height) = if perspective {
            (half_width * depth, half_height * depth)
        } else {
            (half_width, half_height)
        };
        for (corner, (x_sign, y_sign)) in signs.iter().enumerate() {
            corners[plane * 4 + corner] = Vec3::new(x_sign * width, y_sign * height, -depth);
        }
    }
    corners
}

fn world_corners(inverse: &Mat4, corners: &[Vec3; 8]) -> [Vec3; 8] {
    let mut world = [Vec3::ZERO; 8];
    for (index, corner) in corners.iter().enumerate() {
        let point = inverse.transform_point(*corner);
        world[index] = Vec3::new(point.x, point.y, point.z);
    }
    world
}

fn ortho_matrix(left: f32, right: f32, bottom: f32, top: f32, near: f32, far: f32) -> Mat4 {
    let mut m = [0.0f32; 16];
    m[0] = 2.0 / (right - left);
    m[5] = 2.0 / (top - bottom);
    m[10] = 1.0 / (near - far);
    m[12] = -(right + left) / (right - left);
    m[13] = -(top + bottom) / (top - bottom);
    m[14] = near / (near - far);
    m[15] = 1.0;
    Mat4::from_cols_array(m)
}

fn fit_cascade(corners: &[Vec3; 8], light_dir: Vec3, tile_texels: [f32; 2]) -> Mat4 {
    let mut center = Vec3::ZERO;
    for corner in corners {
        center = center + *corner;
    }
    center = center.scale(1.0 / 8.0);
    let mut radius: f32 = 0.0;
    for corner in corners {
        radius = radius.max((*corner - center).length());
    }
    let radius = radius.max(1e-3);
    let up = if light_dir.y.abs() < 0.99 {
        Vec3::new(0.0, 1.0, 0.0)
    } else {
        Vec3::new(0.0, 0.0, 1.0)
    };
    let view = look_at(center + light_dir.scale(radius * 2.0), center, up);
    let mut min = [f32::INFINITY; 3];
    let mut max = [f32::NEG_INFINITY; 3];
    for corner in corners {
        let point = view.transform_point(*corner);
        let values = [point.x, point.y, point.z];
        for axis in 0..3 {
            min[axis] = min[axis].min(values[axis]);
            max[axis] = max[axis].max(values[axis]);
        }
    }
    let extent_x = (max[0] - min[0]).max(1e-3);
    let extent_y = (max[1] - min[1]).max(1e-3);
    let texel_x = extent_x / tile_texels[0];
    let texel_y = extent_y / tile_texels[1];
    let left = (min[0] / texel_x).floor() * texel_x;
    let right = (max[0] / texel_x).ceil() * texel_x;
    let bottom = (min[1] / texel_y).floor() * texel_y;
    let top = (max[1] / texel_y).ceil() * texel_y;
    let near = 0.0;
    let far = (-min[2]).max(near + 1e-3);
    ortho_matrix(left, right, bottom, top, near, far) * view
}

#[must_use]
pub fn compute_cascades(
    camera: &Camera,
    view: Mat4,
    light_dir: Vec3,
    settings: &ShadowSettings,
    shadow_map_size: u32,
) -> CascadeData {
    let count = cascade_count(settings);
    let dir = normalized_light_dir(light_dir);
    let mut data = CascadeData {
        view_projs: [Mat4::identity(); 4],
        split_depths: cascade_split_depths(camera, settings),
        uv_rects: cascade_uv_rects(count),
        camera_forward: camera_forward(view),
    };
    if count <= 1 {
        data.view_projs[0] =
            light_view_projection(dir, camera_world_position(view), settings.distance);
        return data;
    }
    let tile_texels = cascade_tile_texels(shadow_map_size, count);
    let inverse = view.inverse().unwrap_or_default();
    let mut near = camera.near.max(0.0);
    for index in 0..count as usize {
        let far = data.split_depths[index];
        let corners = slice_corners(camera, near, far);
        let world = world_corners(&inverse, &corners);
        data.view_projs[index] = fit_cascade(&world, dir, tile_texels);
        near = far;
    }
    data
}

#[cfg(test)]
mod tests {
    use super::{
        ShadowCastingMode, ShadowSettings, camera_forward, camera_world_position, cascade_count,
        cascade_split_depths, cascade_tile_texels, cascade_uv_rects, compute_cascades,
        light_view_projection, next_power_of_two, shadow_map_size, slice_corners, world_corners,
    };
    use crate::camera::{Camera, look_at};
    use crate::math::{Mat4, Vec3};

    fn settings(cascades: u32, distance: f32) -> ShadowSettings {
        ShadowSettings {
            enabled: true,
            soft: false,
            resolution_index: 1,
            distance,
            cascade_count: cascades,
            cascade2_split: 1.0 / 3.0,
            cascade4_splits: [1.0 / 15.0, 0.2, 7.0 / 15.0],
        }
    }

    fn camera() -> Camera {
        Camera::perspective(60.0, 16.0 / 9.0, 1.0, 100.0)
    }

    fn view() -> Mat4 {
        look_at(
            Vec3::new(0.0, 0.0, -5.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        )
    }

    #[test]
    fn shadow_settings_disabled_is_off() {
        let disabled = ShadowSettings::disabled();
        assert!(!disabled.enabled);
        assert!(!disabled.soft);
        assert_eq!(disabled.resolution_index, 0);
        assert!((disabled.distance - 0.0).abs() < 1e-6);
        assert_eq!(disabled.cascade_count, 1);
        assert!((disabled.cascade2_split - 1.0 / 3.0).abs() < 1e-6);
        assert!((disabled.cascade4_splits[0] - 1.0 / 15.0).abs() < 1e-6);
        assert!((disabled.cascade4_splits[1] - 0.2).abs() < 1e-6);
        assert!((disabled.cascade4_splits[2] - 7.0 / 15.0).abs() < 1e-6);
        assert_eq!(ShadowSettings::default(), disabled);
    }

    #[test]
    fn shadow_casting_mode_codes_match_unity() {
        assert_eq!(ShadowCastingMode::Off as u32, 0);
        assert_eq!(ShadowCastingMode::On as u32, 1);
        assert_eq!(ShadowCastingMode::TwoSided as u32, 2);
        assert_eq!(ShadowCastingMode::ShadowsOnly as u32, 3);
        assert_eq!(ShadowCastingMode::default(), ShadowCastingMode::On);
    }

    #[test]
    fn next_power_of_two_handles_boundaries() {
        assert_eq!(next_power_of_two(0), 1);
        assert_eq!(next_power_of_two(1), 1);
        assert_eq!(next_power_of_two(2), 2);
        assert_eq!(next_power_of_two(3), 4);
        assert_eq!(next_power_of_two(63), 64);
        assert_eq!(next_power_of_two(64), 64);
        assert_eq!(next_power_of_two(65), 128);
        assert_eq!(next_power_of_two(1024), 1024);
        assert_eq!(next_power_of_two((1_u32 << 31) + 1), 1_u32 << 31);
    }

    #[test]
    fn shadow_map_size_matches_unity_multiplier_table() {
        assert_eq!(shadow_map_size(256, 0, 4096), 128);
        assert_eq!(shadow_map_size(256, 1, 4096), 256);
        assert_eq!(shadow_map_size(256, 2, 4096), 512);
        assert_eq!(shadow_map_size(256, 3, 4096), 1024);
        assert_eq!(shadow_map_size(256, 4, 4096), 1024);
        assert_eq!(shadow_map_size(512, 2, 512), 512);
        assert_eq!(shadow_map_size(4, 0, 4096), 64);
    }

    #[test]
    fn light_view_projection_maps_volume_into_wgpu_ndc() {
        let light_dir = Vec3::new(0.4, 0.8, 0.2).normalize();
        let camera_pos = Vec3::new(2.0, 1.0, -3.0);
        let distance = 20.0;
        let vp = light_view_projection(light_dir, camera_pos, distance);

        let center_ndc = vp.project_point(camera_pos);
        assert!(center_ndc.x.abs() < 1e-5);
        assert!(center_ndc.y.abs() < 1e-5);
        assert!((center_ndc.z - 0.5).abs() < 1e-5);

        let inside_near = vp.project_point(camera_pos + light_dir.scale(10.0));
        assert!(inside_near.z >= 0.0 && inside_near.z <= 1.0);
        assert!(inside_near.z < center_ndc.z);

        let inside_far = vp.project_point(camera_pos - light_dir.scale(10.0));
        assert!(inside_far.z >= 0.0 && inside_far.z <= 1.0);
        assert!(inside_far.z > center_ndc.z);

        let outside_near = vp.project_point(camera_pos + light_dir.scale(25.0));
        assert!(outside_near.z < 0.0);

        let outside_far = vp.project_point(camera_pos - light_dir.scale(25.0));
        assert!(outside_far.z > 1.0);
    }

    #[test]
    fn cascade_split_depths_split_the_shadow_range() {
        let cam = camera();
        let two = cascade_split_depths(&cam, &settings(2, 50.0));
        assert!((two[0] - (1.0 + 49.0 / 3.0)).abs() < 1e-4);
        assert!((two[1] - 50.0).abs() < 1e-4);

        let four = cascade_split_depths(&cam, &settings(4, 50.0));
        assert!((four[0] - (1.0 + 49.0 / 15.0)).abs() < 1e-4);
        assert!((four[1] - (1.0 + 49.0 * 0.2)).abs() < 1e-4);
        assert!((four[2] - (1.0 + 49.0 * 7.0 / 15.0)).abs() < 1e-4);
        assert!((four[3] - 50.0).abs() < 1e-4);

        let one = cascade_split_depths(&cam, &settings(1, 50.0));
        assert!((one[0] - 50.0).abs() < 1e-4);
    }

    #[test]
    fn cascade_split_depths_stay_monotonic_finite_and_inside_the_shadow_range() {
        let cam = camera();
        let mut four = settings(4, 50.0);
        four.cascade4_splits = [0.5, 0.2, f32::NAN];
        let splits = cascade_split_depths(&cam, &four);
        assert!(
            splits.iter().all(|split| split.is_finite()),
            "split depths must stay finite: {splits:?}"
        );
        assert!(
            splits[0] <= splits[1] && splits[1] <= splits[2] && splits[2] <= splits[3],
            "split depths must stay monotonic: {splits:?}"
        );
        assert!(
            splits[0] >= cam.near && splits[3] <= 50.0,
            "split depths must stay inside the shadow range: {splits:?}"
        );

        let mut two = settings(2, 50.0);
        two.cascade2_split = f32::NAN;
        let splits = cascade_split_depths(&cam, &two);
        assert!(splits.iter().all(|split| split.is_finite()));
        assert!(
            (splits[0] - (1.0 + 49.0 / 3.0)).abs() < 1e-4,
            "a broken split falls back to the default: {splits:?}"
        );

        let mut clamped = settings(2, 50.0);
        clamped.cascade2_split = 4.0;
        let splits = cascade_split_depths(&cam, &clamped);
        assert!(
            (splits[0] - 50.0).abs() < 1e-4,
            "a split above one clamps to the shadow distance: {splits:?}"
        );
    }

    #[test]
    fn cascade_tiles_use_the_atlas_tile_resolution() {
        assert_eq!(cascade_tile_texels(2048, 1), [2048.0, 2048.0]);
        assert_eq!(cascade_tile_texels(2048, 2), [1024.0, 2048.0]);
        assert_eq!(cascade_tile_texels(2048, 4), [1024.0, 1024.0]);
        assert_eq!(cascade_tile_texels(512, 2), [256.0, 512.0]);
        assert_eq!(cascade_tile_texels(512, 4), [256.0, 256.0]);
    }

    #[test]
    fn cascade_fit_snaps_to_the_texel_grid_of_the_shadow_map() {
        let cam = camera();
        let cam_view = view();
        let light_dir = Vec3::new(0.3, 0.9, 0.2);
        let small = compute_cascades(&cam, cam_view, light_dir, &settings(4, 60.0), 512);
        let large = compute_cascades(&cam, cam_view, light_dir, &settings(4, 60.0), 2048);
        assert_ne!(
            small.view_projs[0].as_array(),
            large.view_projs[0].as_array(),
            "the cascade fit follows the texel grid of the shadow map"
        );
    }

    #[test]
    fn fit_cascade_keeps_upstream_casters_inside_the_depth_range() {
        let cam = camera();
        let cam_view = view();
        let light_dir = Vec3::new(0.0, 1.0, 0.0);
        let cascades = compute_cascades(&cam, cam_view, light_dir, &settings(2, 50.0), 1024);
        let inverse = cam_view.inverse().unwrap_or_default();
        let corners = slice_corners(&cam, cam.near, cascades.split_depths[0]);
        let world = world_corners(&inverse, &corners);
        let mut highest = world[0];
        for corner in &world {
            if corner.y > highest.y {
                highest = *corner;
            }
        }
        let upstream = highest + Vec3::new(0.0, 5.0, 0.0);
        let ndc = cascades.view_projs[0].project_point(upstream);
        assert!(
            (0.0..=1.0).contains(&ndc.z),
            "an upstream caster is clipped by the near plane: {ndc:?}"
        );
        assert!(
            ndc.x.abs() <= 1.001 && ndc.y.abs() <= 1.001,
            "an upstream caster falls outside the cascade box: {ndc:?}"
        );
    }

    #[test]
    fn cascade_uv_rects_follow_the_atlas_layout() {
        assert_eq!(cascade_uv_rects(1)[0], [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(cascade_uv_rects(2)[0], [0.0, 0.0, 0.5, 1.0]);
        assert_eq!(cascade_uv_rects(2)[1], [0.5, 0.0, 0.5, 1.0]);
        assert_eq!(cascade_uv_rects(4)[0], [0.0, 0.0, 0.5, 0.5]);
        assert_eq!(cascade_uv_rects(4)[1], [0.5, 0.0, 0.5, 0.5]);
        assert_eq!(cascade_uv_rects(4)[2], [0.0, 0.5, 0.5, 0.5]);
        assert_eq!(cascade_uv_rects(4)[3], [0.5, 0.5, 0.5, 0.5]);
    }

    #[test]
    fn cascade_count_accepts_one_two_and_four() {
        assert_eq!(cascade_count(&settings(1, 10.0)), 1);
        assert_eq!(cascade_count(&settings(2, 10.0)), 2);
        assert_eq!(cascade_count(&settings(4, 10.0)), 4);
        assert_eq!(cascade_count(&settings(3, 10.0)), 1);
    }

    #[test]
    fn single_cascade_reproduces_the_light_view_projection() {
        let cam = camera();
        let cam_view = view();
        let light_dir = Vec3::new(0.4, 0.8, 0.2);
        let cascades = compute_cascades(&cam, cam_view, light_dir, &settings(1, 20.0), 1024);
        let expected =
            light_view_projection(light_dir.normalize(), camera_world_position(cam_view), 20.0);
        assert_eq!(cascades.view_projs[0].as_array(), expected.as_array());
        assert_eq!(cascades.uv_rects[0], [0.0, 0.0, 1.0, 1.0]);
    }

    #[test]
    fn cascade_camera_forward_points_along_the_view_direction() {
        let cam_view = view();
        let forward = camera_forward(cam_view);
        assert!((forward.z - 1.0).abs() < 1e-5);
        let cascades = compute_cascades(
            &camera(),
            cam_view,
            Vec3::new(0.0, 1.0, 0.0),
            &settings(2, 30.0),
            1024,
        );
        assert!((cascades.camera_forward.z - 1.0).abs() < 1e-5);
    }

    #[test]
    fn multi_cascade_projections_cover_their_slice() {
        let cam = camera();
        let cam_view = view();
        let cascades = compute_cascades(
            &cam,
            cam_view,
            Vec3::new(0.3, 0.9, 0.2),
            &settings(4, 60.0),
            1024,
        );
        let position = camera_world_position(cam_view);
        let forward = camera_forward(cam_view);
        for index in 0..4 {
            let near = if index == 0 {
                cam.near
            } else {
                cascades.split_depths[index - 1]
            };
            let far = cascades.split_depths[index];
            let middle = position + forward.scale((near + far) * 0.5);
            let ndc = cascades.view_projs[index].project_point(middle);
            assert!(
                ndc.x.abs() <= 1.001 && ndc.y.abs() <= 1.001,
                "cascade {index} misses its slice in x and y: {ndc:?}"
            );
            assert!(
                (0.0..=1.0).contains(&ndc.z),
                "cascade {index} misses its slice in depth: {ndc:?}"
            );
        }
        assert_ne!(
            cascades.view_projs[0].as_array(),
            cascades.view_projs[3].as_array()
        );
    }
}
