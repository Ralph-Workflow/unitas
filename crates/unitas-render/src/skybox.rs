//! Scene environment settings: procedural skybox, fog, and tri-light ambient.
//!
//! Every setting here is inert until it is enabled, so a scene that carries no
//! environment data renders exactly like a scene that never had one.

use std::sync::Arc;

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

/// The sky drawn behind the scene: a zenith/horizon gradient with a sun
/// disc, or the cubemap the scene's skybox material names.
#[derive(Debug, Clone, PartialEq)]
pub struct SkyboxSettings {
    pub enabled: bool,
    pub zenith_color: [f32; 4],
    pub horizon_color: [f32; 4],
    pub sun_direction: [f32; 3],
    pub sun_color: [f32; 4],
    pub sun_disc_intensity: f32,
    /// The cubemap the scene's skybox material resolved to; the sky samples
    /// it instead of the gradient when it is set.
    pub cubemap: Option<Arc<SkyboxCubemap>>,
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
            cubemap: None,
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

/// Six square RGBA8 faces in `+X, -X, +Y, -Y, +Z, -Z` cube order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SkyboxCubemap {
    pub size: u32,
    pub faces: [Vec<u8>; 6],
}

impl SkyboxCubemap {
    /// Validates and wraps six square RGBA8 faces in `+X, -X, +Y, -Y, +Z, -Z` order.
    pub fn new(size: u32, faces: [Vec<u8>; 6]) -> Result<Self, String> {
        if size == 0 {
            return Err("skybox cubemap size must be greater than zero".to_string());
        }
        let expected_bytes = (size as usize)
            .checked_mul(size as usize)
            .and_then(|pixels| pixels.checked_mul(4))
            .ok_or_else(|| "skybox cubemap dimensions overflow".to_string())?;
        for (index, face) in faces.iter().enumerate() {
            if face.len() != expected_bytes {
                return Err(format!(
                    "skybox cubemap face {index} has {} bytes, expected {expected_bytes}",
                    face.len()
                ));
            }
        }
        Ok(Self { size, faces })
    }
}

/// The environment of a scene: ambient, fog, and skybox.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct EnvironmentSettings {
    pub ambient: AmbientSettings,
    pub fog: FogSettings,
    pub skybox: SkyboxSettings,
}

/// Layout for `@group(1)` of the skybox pass: cube texture, sampler, and params.
pub(crate) fn create_skybox_cubemap_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("skybox-cubemap"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::Cube,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 2,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(16),
                },
                count: None,
            },
        ],
    })
}

/// Creates a 1x1x6 fallback cube bind group with `use_cubemap = 0.0`.
pub(crate) fn create_default_skybox_cubemap_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
) -> wgpu::BindGroup {
    let fallback = SkyboxCubemap {
        size: 1,
        faces: std::array::from_fn(|_| vec![0, 0, 0, 255]),
    };
    create_skybox_cubemap_bind_group(device, queue, layout, &fallback, false)
}

/// Uploads six cubemap faces into a `wgpu::TextureViewDimension::Cube` bind group.
pub(crate) fn create_skybox_cubemap_bind_group(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    layout: &wgpu::BindGroupLayout,
    cubemap: &SkyboxCubemap,
    enabled: bool,
) -> wgpu::BindGroup {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("skybox-cubemap"),
        size: wgpu::Extent3d {
            width: cubemap.size,
            height: cubemap.size,
            depth_or_array_layers: 6,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    for (face_index, face_bytes) in cubemap.faces.iter().enumerate() {
        queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d {
                    x: 0,
                    y: 0,
                    z: face_index as u32,
                },
                aspect: wgpu::TextureAspect::All,
            },
            face_bytes,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(cubemap.size * 4),
                rows_per_image: Some(cubemap.size),
            },
            wgpu::Extent3d {
                width: cubemap.size,
                height: cubemap.size,
                depth_or_array_layers: 1,
            },
        );
    }
    let view = texture.create_view(&wgpu::TextureViewDescriptor {
        label: Some("skybox-cubemap-view"),
        dimension: Some(wgpu::TextureViewDimension::Cube),
        ..Default::default()
    });
    let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("skybox-cubemap-sampler"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    });
    let params = [if enabled { 1.0_f32 } else { 0.0_f32 }, 0.0, 0.0, 0.0];
    let params_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("skybox-cubemap-params"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(&params_buffer, 0, &f32x4_bytes(&params));
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("skybox-cubemap"),
        layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(&sampler),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: params_buffer.as_entire_binding(),
            },
        ],
    })
}

fn f32x4_bytes(values: &[f32; 4]) -> [u8; 16] {
    let mut bytes = [0u8; 16];
    for (chunk, value) in bytes.chunks_exact_mut(4).zip(values.iter()) {
        chunk.copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// The background draw: a full-screen triangle shaded from the view ray.
pub(crate) fn create_skybox_pipeline(
    device: &wgpu::Device,
    global_layout: &wgpu::BindGroupLayout,
    skybox_cubemap_layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("skybox"),
        bind_group_layouts: &[Some(global_layout), Some(skybox_cubemap_layout)],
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
    skybox_cubemap_bind_group: &wgpu::BindGroup,
) {
    pass.set_pipeline(pipeline);
    pass.set_bind_group(0, global_bind_group, &[]);
    pass.set_bind_group(1, skybox_cubemap_bind_group, &[]);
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

    #[test]
    fn skybox_cubemap_validates_dimensions_and_face_bytes() {
        let valid_faces = std::array::from_fn(|i| vec![i as u8; 16]);
        let cube_res = SkyboxCubemap::new(2, valid_faces);
        assert!(cube_res.is_ok());
        let Ok(cube) = cube_res else {
            return;
        };
        assert_eq!(cube.size, 2);

        let zero_res = SkyboxCubemap::new(0, std::array::from_fn(|_| Vec::new()));
        assert!(zero_res.is_err());
        let Err(zero_err) = zero_res else {
            return;
        };
        assert!(zero_err.contains("greater than zero"));

        let mut bad_faces = std::array::from_fn(|_| vec![0u8; 16]);
        bad_faces[3] = vec![0u8; 12];
        let bad_res = SkyboxCubemap::new(2, bad_faces);
        assert!(bad_res.is_err());
        let Err(len_err) = bad_res else {
            return;
        };
        assert!(len_err.contains("face 3"));
    }
}
