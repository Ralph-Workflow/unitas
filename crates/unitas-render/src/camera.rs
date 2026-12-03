use crate::math::{Mat4, Vec3};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum CameraClearFlags {
    #[default]
    Skybox = 0,
    SolidColor = 1,
    DepthOnly = 2,
    DontClear = 3,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClearAction {
    pub clear_color: bool,
    pub clear_depth: bool,
}

impl ClearAction {
    pub const ALL: Self = Self {
        clear_color: true,
        clear_depth: true,
    };
}

pub fn clear_action(flags: CameraClearFlags) -> ClearAction {
    match flags {
        CameraClearFlags::Skybox | CameraClearFlags::SolidColor => ClearAction::ALL,
        CameraClearFlags::DepthOnly => ClearAction {
            clear_color: false,
            clear_depth: true,
        },
        CameraClearFlags::DontClear => ClearAction {
            clear_color: false,
            clear_depth: false,
        },
    }
}

pub fn viewport_scissor_rect(viewport_rect: [f32; 4], target_size: (u32, u32)) -> [u32; 4] {
    let (target_width, target_height) = target_size;
    if target_width == 0 || target_height == 0 {
        return [0, 0, 0, 0];
    }
    let [x, y, width, height] = viewport_rect;
    let left = (x * target_width as f32).round();
    let bottom = (y * target_height as f32).round();
    let right = ((x + width) * target_width as f32).round();
    let top = ((y + height) * target_height as f32).round();
    let origin_x = left.clamp(0.0, target_width as f32) as u32;
    let origin_y = bottom.clamp(0.0, target_height as f32) as u32;
    let extent_x = (right - left)
        .max(0.0)
        .min((target_width - origin_x) as f32) as u32;
    let extent_y = (top - bottom)
        .max(0.0)
        .min((target_height - origin_y) as f32) as u32;
    [origin_x, origin_y, extent_x, extent_y]
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    pub fov_y_degrees: f32,
    pub aspect: f32,
    pub near: f32,
    pub far: f32,
    pub orthographic_size: Option<f32>,
    pub depth: f32,
    pub viewport_rect: [f32; 4],
    pub clear_flags: CameraClearFlags,
    pub culling_mask: u32,
}

impl Camera {
    pub const fn perspective(fov_y_degrees: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self {
            fov_y_degrees,
            aspect,
            near,
            far,
            orthographic_size: None,
            depth: 0.0,
            viewport_rect: [0.0, 0.0, 1.0, 1.0],
            clear_flags: CameraClearFlags::Skybox,
            culling_mask: u32::MAX,
        }
    }

    pub const fn orthographic(size: f32, aspect: f32, near: f32, far: f32) -> Self {
        Self {
            fov_y_degrees: 60.0,
            aspect,
            near,
            far,
            orthographic_size: Some(size),
            depth: 0.0,
            viewport_rect: [0.0, 0.0, 1.0, 1.0],
            clear_flags: CameraClearFlags::Skybox,
            culling_mask: u32::MAX,
        }
    }

    pub fn projection_matrix(&self) -> Mat4 {
        let mut m = [0.0f32; 16];
        let nf = self.near - self.far;
        if let Some(size) = self.orthographic_size {
            m[0] = 1.0 / (size * self.aspect);
            m[5] = 1.0 / size;
            m[10] = 1.0 / nf;
            m[14] = self.near / nf;
            m[15] = 1.0;
        } else {
            let half_fov_tan = (self.fov_y_degrees.to_radians() * 0.5).tan();
            m[0] = 1.0 / (self.aspect * half_fov_tan);
            m[5] = 1.0 / half_fov_tan;
            m[10] = self.far / nf;
            m[11] = -1.0;
            m[14] = (self.far * self.near) / nf;
        }
        Mat4::from_cols_array(m)
    }
}

pub fn look_at(eye: Vec3, target: Vec3, up: Vec3) -> Mat4 {
    let forward = (target - eye).normalize();
    let right = up.cross(forward).normalize();
    let true_up = forward.cross(right);
    let back = -forward;

    let mut m = [0.0f32; 16];
    m[0] = right.x;
    m[4] = right.y;
    m[8] = right.z;
    m[12] = -right.dot(eye);

    m[1] = true_up.x;
    m[5] = true_up.y;
    m[9] = true_up.z;
    m[13] = -true_up.dot(eye);

    m[2] = back.x;
    m[6] = back.y;
    m[10] = back.z;
    m[14] = -back.dot(eye);

    m[15] = 1.0;
    Mat4::from_cols_array(m)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn camera_defaults_match_unity() {
        let perspective = Camera::perspective(60.0, 16.0 / 9.0, 0.1, 1000.0);
        assert_eq!(perspective.depth, 0.0);
        assert_eq!(perspective.viewport_rect, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(perspective.clear_flags, CameraClearFlags::Skybox);
        assert_eq!(perspective.culling_mask, u32::MAX);

        let orthographic = Camera::orthographic(10.0, 1.0, 0.1, 100.0);
        assert_eq!(orthographic.depth, 0.0);
        assert_eq!(orthographic.viewport_rect, [0.0, 0.0, 1.0, 1.0]);
        assert_eq!(orthographic.clear_flags, CameraClearFlags::Skybox);
        assert_eq!(orthographic.culling_mask, u32::MAX);
    }

    #[test]
    fn clear_flags_carry_the_unity_values() {
        assert_eq!(CameraClearFlags::Skybox as u32, 0);
        assert_eq!(CameraClearFlags::SolidColor as u32, 1);
        assert_eq!(CameraClearFlags::DepthOnly as u32, 2);
        assert_eq!(CameraClearFlags::DontClear as u32, 3);
        assert_eq!(CameraClearFlags::default(), CameraClearFlags::Skybox);
    }

    #[test]
    fn clear_flags_decide_the_clear_action() {
        assert_eq!(
            clear_action(CameraClearFlags::Skybox),
            ClearAction {
                clear_color: true,
                clear_depth: true
            }
        );
        assert_eq!(
            clear_action(CameraClearFlags::SolidColor),
            ClearAction {
                clear_color: true,
                clear_depth: true
            }
        );
        assert_eq!(
            clear_action(CameraClearFlags::DepthOnly),
            ClearAction {
                clear_color: false,
                clear_depth: true
            }
        );
        assert_eq!(
            clear_action(CameraClearFlags::DontClear),
            ClearAction {
                clear_color: false,
                clear_depth: false
            }
        );
    }

    #[test]
    fn viewport_scissor_rect_maps_a_normalized_rect_to_pixels() {
        assert_eq!(
            viewport_scissor_rect([0.0, 0.0, 1.0, 1.0], (800, 600)),
            [0, 0, 800, 600]
        );
        assert_eq!(
            viewport_scissor_rect([0.5, 0.0, 0.5, 1.0], (800, 600)),
            [400, 0, 400, 600]
        );
        assert_eq!(
            viewport_scissor_rect([0.0, 0.0, 0.5, 0.5], (800, 600)),
            [0, 0, 400, 300]
        );
        assert_eq!(
            viewport_scissor_rect([0.25, 0.25, 0.5, 0.5], (100, 100)),
            [25, 25, 50, 50]
        );
    }

    #[test]
    fn viewport_scissor_rect_clamps_to_the_target() {
        assert_eq!(
            viewport_scissor_rect([0.0, 0.0, 2.0, 2.0], (100, 50)),
            [0, 0, 100, 50]
        );
        assert_eq!(
            viewport_scissor_rect([-1.0, -1.0, 0.5, 0.5], (100, 50)),
            [0, 0, 50, 25]
        );
        assert_eq!(
            viewport_scissor_rect([0.5, 0.5, 0.75, 0.75], (100, 50)),
            [50, 25, 50, 25]
        );
        assert_eq!(
            viewport_scissor_rect([0.0, 0.0, 1.0, 1.0], (0, 0)),
            [0, 0, 0, 0]
        );
    }
}
