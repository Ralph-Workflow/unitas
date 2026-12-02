//! Scene environment settings: procedural skybox, fog, and tri-light ambient.
//!
//! Every setting here is inert until it is enabled, so a scene that carries no
//! environment data renders exactly like a scene that never had one.

use crate::math::Vec3;

/// The fog falloff curves Unity's `RenderSettings` exposes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FogKind {
    Linear,
    Exp,
    Exp2,
}

impl FogKind {
    pub fn code(self) -> f32 {
        match self {
            FogKind::Linear => 0.0,
            FogKind::Exp => 1.0,
            FogKind::Exp2 => 2.0,
        }
    }
}

/// The fog of the scene, applied to lit 3D surfaces only.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FogSettings {
    pub enabled: bool,
    pub kind: FogKind,
    pub color: [f32; 4],
    pub density: f32,
    pub start: f32,
    pub end: f32,
}

impl Default for FogSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            kind: FogKind::Linear,
            color: [0.5, 0.5, 0.5, 1.0],
            density: 0.01,
            start: 0.0,
            end: 300.0,
        }
    }
}

/// The procedural sky: a zenith/horizon gradient with a sun disc.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SkyboxSettings {
    pub enabled: bool,
    pub zenith_color: [f32; 4],
    pub horizon_color: [f32; 4],
    pub sun_direction: [f32; 3],
    pub sun_color: [f32; 4],
    pub sun_disc_intensity: f32,
}

impl Default for SkyboxSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            zenith_color: [0.25, 0.45, 0.85, 1.0],
            horizon_color: [0.7, 0.8, 0.9, 1.0],
            sun_direction: [0.0, 1.0, 0.0],
            sun_color: [1.0, 0.95, 0.8, 1.0],
            sun_disc_intensity: 1.0,
        }
    }
}

impl SkyboxSettings {
    /// The sun direction as a unit vector; a zero direction falls back to up.
    pub fn sun_vector(&self) -> Vec3 {
        let direction = Vec3::new(
            self.sun_direction[0],
            self.sun_direction[1],
            self.sun_direction[2],
        );
        let length = direction.length();
        if length > 1e-6 {
            direction.scale(1.0 / length)
        } else {
            Vec3::new(0.0, 1.0, 0.0)
        }
    }
}

/// The three ambient colors Unity's tri-light mode mixes per surface normal.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AmbientSettings {
    pub enabled: bool,
    pub sky_color: [f32; 4],
    pub equator_color: [f32; 4],
    pub ground_color: [f32; 4],
}

impl Default for AmbientSettings {
    fn default() -> Self {
        Self {
            enabled: false,
            sky_color: [0.0; 4],
            equator_color: [0.0; 4],
            ground_color: [0.0; 4],
        }
    }
}

/// The environment of a scene: ambient, fog, and skybox.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct EnvironmentSettings {
    pub ambient: AmbientSettings,
    pub fog: FogSettings,
    pub skybox: SkyboxSettings,
}

/// The background draw: a full-screen triangle shaded from the view ray.
pub(crate) fn create_skybox_pipeline(
    device: &wgpu::Device,
    global_layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("skybox"),
        bind_group_layouts: &[Some(global_layout)],
        immediate_size: 0,
    });
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("skybox"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_skybox"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Always),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: sample_count,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some("fs_skybox"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

/// Draws the sky over the whole target, before any geometry covers it.
pub(crate) fn draw_skybox(
    pass: &mut wgpu::RenderPass<'_>,
    pipeline: &wgpu::RenderPipeline,
    global_bind_group: &wgpu::BindGroup,
) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, global_bind_group, &[]);
    pass.draw(0..3, 0..1);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fog_kind_codes_match_the_shader_order() {
        assert_eq!(FogKind::Linear.code(), 0.0);
        assert_eq!(FogKind::Exp.code(), 1.0);
        assert_eq!(FogKind::Exp2.code(), 2.0);
    }

    #[test]
    fn disabled_settings_are_inert() {
        let skybox = SkyboxSettings::default();
        assert!(!skybox.enabled);
        let fog = FogSettings::default();
        assert!(!fog.enabled);
        let ambient = AmbientSettings::default();
        assert!(!ambient.enabled);
        assert_eq!(ambient.sky_color, [0.0; 4]);
    }

    #[test]
    fn a_zero_sun_direction_falls_back_to_up() {
        let mut skybox = SkyboxSettings::default();
        assert_eq!(skybox.sun_vector(), Vec3::new(0.0, 1.0, 0.0));
        skybox.sun_direction = [0.0, 0.0, 2.0];
        assert_eq!(skybox.sun_vector(), Vec3::new(0.0, 0.0, 1.0));
    }
}
