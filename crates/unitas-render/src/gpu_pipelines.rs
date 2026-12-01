use std::collections::HashMap;
use std::sync::Mutex;

use super::gpu_shader::{MESH_INSTANCE_LAYOUT, POST_SHADER_SOURCE, SHADER_SOURCE, VERTEX_LAYOUT};
use super::post::POST_PARAMS_SIZE;
use super::solid_texture;
use super::{DEPTH_FORMAT, GLOBAL_FLOATS, INSTANCE_FLOATS, Pipelines, lock};
use crate::light_2d::LIGHTS_2D_BYTES;

/// The anisotropy cap of the samplers that filter mipmapped color textures.
const MAX_ANISOTROPY: u16 = 4;

/// Downsamples the mip level above the render target into it.
const MIPMAP_SHADER_SOURCE: &str = r"
struct MipmapVertex {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
};
@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@vertex
fn vs_mipmap(@builtin(vertex_index) index: u32) -> MipmapVertex {
    var corners = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    var out: MipmapVertex;
    let corner = corners[index];
    out.clip_position = vec4<f32>(corner, 0.0, 1.0);
    out.uv = vec2<f32>((corner.x + 1.0) * 0.5, (1.0 - corner.y) * 0.5);
    return out;
}
@fragment
fn fs_mipmap(vertex: MipmapVertex) -> @location(0) vec4<f32> {
    return textureSampleLevel(source_tex, source_sampler, vertex.uv, 0.0);
}
";

fn color_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::REPLACE),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

fn blend_color_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::SrcAlpha,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                operation: wgpu::BlendOperation::Add,
            },
        }),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

fn id_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: None,
        write_mask: wgpu::ColorWrites::ALL,
    }
}

struct PipelineEntryPoints<'a> {
    lit: &'a str,
    unlit: &'a str,
    sprite: &'a str,
}

pub(super) fn create_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> Pipelines {
    let targets = [Some(color_target(format))];
    let blend_targets = [Some(blend_color_target(format))];
    let instanced = create_instanced_pipelines(device, layout, shader, format);
    build_pipelines(
        device,
        layout,
        shader,
        PipelineEntryPoints {
            lit: "fs_lit",
            unlit: "fs_unlit",
            sprite: "fs_sprite",
        },
        &targets,
        &blend_targets,
        instanced,
    )
}

pub(super) fn create_capture_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    id_format: wgpu::TextureFormat,
) -> Pipelines {
    let targets = [Some(color_target(color_format)), Some(id_target(id_format))];
    let blend_targets = [
        Some(blend_color_target(color_format)),
        Some(id_target(id_format)),
    ];
    let instanced =
        create_instanced_capture_pipelines(device, layout, shader, color_format, id_format);
    build_pipelines(
        device,
        layout,
        shader,
        PipelineEntryPoints {
            lit: "fs_capture_lit",
            unlit: "fs_capture_unlit",
            sprite: "fs_capture_sprite",
        },
        &targets,
        &blend_targets,
        instanced,
    )
}

#[derive(Clone)]
pub(super) struct PostPipelines {
    pub bright: wgpu::RenderPipeline,
    pub blur: wgpu::RenderPipeline,
    pub tonemap: wgpu::RenderPipeline,
}

pub(super) fn create_post_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("post"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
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
                    min_binding_size: wgpu::BufferSize::new(POST_PARAMS_SIZE),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Float { filterable: true },
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
        ],
    })
}

pub(super) fn create_post_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::BindGroupLayout,
    shader: &wgpu::ShaderModule,
    output_format: wgpu::TextureFormat,
    scene_format: wgpu::TextureFormat,
) -> PostPipelines {
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("post"),
        bind_group_layouts: &[Some(layout)],
        immediate_size: 0,
    });
    PostPipelines {
        bright: create_post_pipeline(device, &pipeline_layout, shader, "fs_bright", scene_format),
        blur: create_post_pipeline(device, &pipeline_layout, shader, "fs_blur", scene_format),
        tonemap: create_post_pipeline(
            device,
            &pipeline_layout,
            shader,
            "fs_tonemap",
            output_format,
        ),
    }
}

fn create_post_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_point: &str,
    format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("post"),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_post"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry_point),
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

pub(super) fn create_post_shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("post"),
        source: wgpu::ShaderSource::Wgsl(POST_SHADER_SOURCE.into()),
    })
}

pub(super) fn create_post_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("post"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        ..Default::default()
    })
}

fn build_scene_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_points: &PipelineEntryPoints<'_>,
    targets: &[Option<wgpu::ColorTargetState>],
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let lit = build_pipeline(
        device,
        layout,
        shader,
        entry_points.lit,
        targets,
        "lit",
        true,
    );
    let unlit = build_pipeline(
        device,
        layout,
        shader,
        entry_points.unlit,
        targets,
        "unlit",
        true,
    );
    (lit, unlit)
}

fn build_blend_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_points: &PipelineEntryPoints<'_>,
    blend_targets: &[Option<wgpu::ColorTargetState>],
) -> (
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
    wgpu::RenderPipeline,
) {
    let lit_blend = build_pipeline(
        device,
        layout,
        shader,
        entry_points.lit,
        blend_targets,
        "lit-blend",
        false,
    );
    let unlit_blend = build_pipeline(
        device,
        layout,
        shader,
        entry_points.unlit,
        blend_targets,
        "unlit-blend",
        false,
    );
    let sprite = build_pipeline(
        device,
        layout,
        shader,
        entry_points.sprite,
        blend_targets,
        "sprite",
        false,
    );
    (lit_blend, unlit_blend, sprite)
}

fn build_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_points: PipelineEntryPoints<'_>,
    targets: &[Option<wgpu::ColorTargetState>],
    blend_targets: &[Option<wgpu::ColorTargetState>],
    instanced: InstancedPipelines,
) -> Pipelines {
    let (lit, unlit) = build_scene_pipelines(device, layout, shader, &entry_points, targets);
    let (lit_blend, unlit_blend, sprite) =
        build_blend_pipelines(device, layout, shader, &entry_points, blend_targets);
    Pipelines {
        lit,
        unlit,
        lit_blend,
        unlit_blend,
        sprite,
        instanced,
    }
}

fn build_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_point: &str,
    targets: &[Option<wgpu::ColorTargetState>],
    label: &'static str,
    depth_write: bool,
) -> wgpu::RenderPipeline {
    let depth_stencil = wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(depth_write),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(VERTEX_LAYOUT)],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(depth_stencil),
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

pub(super) fn create_shadow_resources(
    device: &wgpu::Device,
    shadow_layout: &wgpu::BindGroupLayout,
    shadow_sampler: &wgpu::Sampler,
    size: u32,
) -> (wgpu::TextureView, wgpu::BindGroup) {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("shadow-depth"),
        size: wgpu::Extent3d {
            width: size,
            height: size,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        view_formats: &[],
    });
    let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow"),
        layout: shadow_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&view),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Sampler(shadow_sampler),
            },
        ],
    });
    (view, bind_group)
}

pub(super) fn create_scene_shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("scene"),
        source: wgpu::ShaderSource::Wgsl(SHADER_SOURCE.into()),
    })
}

pub(super) fn create_global_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("globals"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new((GLOBAL_FLOATS * 4) as u64),
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(LIGHTS_2D_BYTES),
                },
                count: None,
            },
        ],
    })
}

pub(super) fn create_instance_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("instance"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX | wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new((INSTANCE_FLOATS * 4) as u64),
            },
            count: None,
        }],
    })
}

fn fragment_texture_entry(binding: u32) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::FRAGMENT,
        ty: wgpu::BindingType::Texture {
            sample_type: wgpu::TextureSampleType::Float { filterable: true },
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        },
        count: None,
    }
}

pub(super) fn create_material_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("material"),
        entries: &[
            fragment_texture_entry(0),
            fragment_texture_entry(1),
            fragment_texture_entry(2),
            wgpu::BindGroupLayoutEntry {
                binding: 3,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 4,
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

pub(super) fn create_shadow_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("shadow"),
        entries: &[
            wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Texture {
                    sample_type: wgpu::TextureSampleType::Depth,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
                count: None,
            },
            wgpu::BindGroupLayoutEntry {
                binding: 1,
                visibility: wgpu::ShaderStages::FRAGMENT,
                ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Comparison),
                count: None,
            },
        ],
    })
}

pub(super) fn create_scene_pipeline_layout(
    device: &wgpu::Device,
    global: &wgpu::BindGroupLayout,
    instance: &wgpu::BindGroupLayout,
    material: &wgpu::BindGroupLayout,
    shadow: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("scene"),
        bind_group_layouts: &[Some(global), Some(instance), Some(material), Some(shadow)],
        immediate_size: 0,
    })
}

pub(super) fn create_shadow_pipeline_layout(
    device: &wgpu::Device,
    global: &wgpu::BindGroupLayout,
    instance: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow"),
        bind_group_layouts: &[Some(global), Some(instance)],
        immediate_size: 0,
    })
}

pub(super) fn create_shadow_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&wgpu::SamplerDescriptor {
        label: Some("shadow"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        compare: Some(wgpu::CompareFunction::LessEqual),
        ..Default::default()
    })
}

/// The sampler every material texture is filtered with: trilinear with capped anisotropy.
pub(super) fn material_sampler_descriptor() -> wgpu::SamplerDescriptor<'static> {
    wgpu::SamplerDescriptor {
        label: Some("material"),
        address_mode_u: wgpu::AddressMode::ClampToEdge,
        address_mode_v: wgpu::AddressMode::ClampToEdge,
        address_mode_w: wgpu::AddressMode::ClampToEdge,
        mag_filter: wgpu::FilterMode::Linear,
        min_filter: wgpu::FilterMode::Linear,
        mipmap_filter: wgpu::MipmapFilterMode::Linear,
        anisotropy_clamp: MAX_ANISOTROPY,
        ..Default::default()
    }
}

pub(super) fn create_material_sampler(device: &wgpu::Device) -> wgpu::Sampler {
    device.create_sampler(&material_sampler_descriptor())
}

/// The blit chain that fills the mip levels of a sampled texture.
pub(super) struct MipmapResources {
    pipeline_layout: wgpu::PipelineLayout,
    bind_layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    pipelines: Mutex<HashMap<wgpu::TextureFormat, wgpu::RenderPipeline>>,
}

impl MipmapResources {
    pub(super) fn new(device: &wgpu::Device) -> Self {
        let bind_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("mipmap"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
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
            ],
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("mipmap"),
            bind_group_layouts: &[Some(&bind_layout)],
            immediate_size: 0,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("mipmap"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline_layout,
            bind_layout,
            sampler,
            pipelines: Mutex::new(HashMap::new()),
        }
    }

    fn pipeline(&self, device: &wgpu::Device, format: wgpu::TextureFormat) -> wgpu::RenderPipeline {
        let mut pipelines = lock(&self.pipelines);
        if let Some(pipeline) = pipelines.get(&format) {
            return pipeline.clone();
        }
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("mipmap"),
            source: wgpu::ShaderSource::Wgsl(MIPMAP_SHADER_SOURCE.into()),
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("mipmap"),
            layout: Some(&self.pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_mipmap"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: None,
            multisample: wgpu::MultisampleState::default(),
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_mipmap"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        pipelines.insert(format, pipeline.clone());
        pipeline
    }

    /// Fills the mip levels below the uploaded one by downsampling level by level.
    pub(super) fn generate(
        &self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        texture: &wgpu::Texture,
        format: wgpu::TextureFormat,
        levels: u32,
    ) {
        if levels <= 1 {
            return;
        }
        let pipeline = self.pipeline(device, format);
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("mipmaps"),
        });
        for level in 1..levels {
            let source = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("mipmap-source"),
                base_mip_level: level - 1,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let target = texture.create_view(&wgpu::TextureViewDescriptor {
                label: Some("mipmap-target"),
                base_mip_level: level,
                mip_level_count: Some(1),
                ..Default::default()
            });
            let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("mipmap"),
                layout: &self.bind_layout,
                entries: &[
                    wgpu::BindGroupEntry {
                        binding: 0,
                        resource: wgpu::BindingResource::TextureView(&source),
                    },
                    wgpu::BindGroupEntry {
                        binding: 1,
                        resource: wgpu::BindingResource::Sampler(&self.sampler),
                    },
                ],
            });
            {
                let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("mipmap"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &target,
                        depth_slice: None,
                        resolve_target: None,
                        ops: wgpu::Operations {
                            load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                            store: wgpu::StoreOp::Store,
                        },
                    })],
                    depth_stencil_attachment: None,
                    timestamp_writes: None,
                    occlusion_query_set: None,
                    multiview_mask: None,
                });
                pass.set_pipeline(&pipeline);
                pass.set_bind_group(0, &bind_group, &[]);
                pass.draw(0..3, 0..1);
            }
        }
        queue.submit(Some(encoder.finish()));
    }
}

pub(super) fn create_default_material_bind(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    material_layout: &wgpu::BindGroupLayout,
    sampler: &wgpu::Sampler,
) -> wgpu::BindGroup {
    let albedo = solid_texture(device, queue, [255, 255, 255, 255])
        .create_view(&wgpu::TextureViewDescriptor::default());
    let normal = solid_texture(device, queue, [128, 128, 255, 255])
        .create_view(&wgpu::TextureViewDescriptor::default());
    let emissive = solid_texture(device, queue, [0, 0, 0, 255])
        .create_view(&wgpu::TextureViewDescriptor::default());
    let params = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("material-default"),
        size: 16,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    queue.write_buffer(
        &params,
        0,
        bytemuck::cast_slice::<f32, u8>(&[0.0f32, 0.0, 1.0, 0.0]),
    );
    device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("material-default"),
        layout: material_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::TextureView(&albedo),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::TextureView(&normal),
            },
            wgpu::BindGroupEntry {
                binding: 2,
                resource: wgpu::BindingResource::TextureView(&emissive),
            },
            wgpu::BindGroupEntry {
                binding: 3,
                resource: wgpu::BindingResource::Sampler(sampler),
            },
            wgpu::BindGroupEntry {
                binding: 4,
                resource: params.as_entire_binding(),
            },
        ],
    })
}

/// The instanced pipelines one render target set draws opaque meshes with.
#[derive(Clone)]
pub(super) enum InstancedPipelines {
    Scene {
        lit: wgpu::RenderPipeline,
        unlit: wgpu::RenderPipeline,
    },
    Capture {
        lit: wgpu::RenderPipeline,
        unlit: wgpu::RenderPipeline,
    },
}

const INSTANCED_BUFFERS: [Option<wgpu::VertexBufferLayout<'static>>; 2] =
    [Some(VERTEX_LAYOUT), Some(MESH_INSTANCE_LAYOUT)];

struct InstancedEntryPoints<'a> {
    vertex: &'a str,
    lit: &'a str,
    unlit: &'a str,
}

struct InstancedPipelineShape<'a> {
    vertex_entry: &'a str,
    fragment_entry: Option<&'a str>,
    targets: &'a [Option<wgpu::ColorTargetState>],
    label: &'static str,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    depth_bias: wgpu::DepthBiasState,
}

fn build_instanced_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    shape: InstancedPipelineShape<'_>,
) -> wgpu::RenderPipeline {
    let depth_stencil = wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(shape.depth_write),
        depth_compare: Some(shape.depth_compare),
        stencil: wgpu::StencilState::default(),
        bias: shape.depth_bias,
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(shape.label),
        layout: Some(layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(shape.vertex_entry),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &INSTANCED_BUFFERS,
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: Some(depth_stencil),
        multisample: wgpu::MultisampleState::default(),
        fragment: shape.fragment_entry.map(|entry_point| wgpu::FragmentState {
            module: shader,
            entry_point: Some(entry_point),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: shape.targets,
        }),
        multiview_mask: None,
        cache: None,
    })
}

struct InstancedColorShape<'a> {
    entry_points: &'a InstancedEntryPoints<'a>,
    fragment_entry: &'a str,
    targets: &'a [Option<wgpu::ColorTargetState>],
    label: &'static str,
    depth_write: bool,
}

fn build_instanced_color_pipeline(
    context: (&wgpu::Device, &wgpu::PipelineLayout, &wgpu::ShaderModule),
    shape: InstancedColorShape<'_>,
) -> wgpu::RenderPipeline {
    build_instanced_pipeline(
        context.0,
        context.1,
        context.2,
        InstancedPipelineShape {
            vertex_entry: shape.entry_points.vertex,
            fragment_entry: Some(shape.fragment_entry),
            targets: shape.targets,
            label: shape.label,
            depth_write: shape.depth_write,
            depth_compare: wgpu::CompareFunction::Less,
            depth_bias: wgpu::DepthBiasState::default(),
        },
    )
}

fn build_instanced_color_set(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    entry_points: &InstancedEntryPoints<'_>,
    targets: &[Option<wgpu::ColorTargetState>],
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    (
        build_instanced_color_pipeline(
            (device, layout, shader),
            InstancedColorShape {
                entry_points,
                fragment_entry: entry_points.lit,
                targets,
                label: "instanced-lit",
                depth_write: true,
            },
        ),
        build_instanced_color_pipeline(
            (device, layout, shader),
            InstancedColorShape {
                entry_points,
                fragment_entry: entry_points.unlit,
                targets,
                label: "instanced-unlit",
                depth_write: true,
            },
        ),
    )
}

pub(super) fn create_instanced_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> InstancedPipelines {
    let targets = [Some(color_target(format))];
    let entry_points = InstancedEntryPoints {
        vertex: "vs_main_instanced",
        lit: "fs_lit_instanced",
        unlit: "fs_unlit_instanced",
    };
    let (lit, unlit) = build_instanced_color_set(device, layout, shader, &entry_points, &targets);
    InstancedPipelines::Scene { lit, unlit }
}

pub(super) fn create_instanced_capture_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    id_format: wgpu::TextureFormat,
) -> InstancedPipelines {
    let targets = [Some(color_target(color_format)), Some(id_target(id_format))];
    let entry_points = InstancedEntryPoints {
        vertex: "vs_main_instanced",
        lit: "fs_capture_lit_instanced",
        unlit: "fs_capture_unlit_instanced",
    };
    let (lit, unlit) = build_instanced_color_set(device, layout, shader, &entry_points, &targets);
    InstancedPipelines::Capture { lit, unlit }
}

pub(super) fn build_instanced_shadow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
) -> wgpu::RenderPipeline {
    build_instanced_pipeline(
        device,
        layout,
        shader,
        InstancedPipelineShape {
            vertex_entry: "vs_shadow_instanced",
            fragment_entry: None,
            targets: &[],
            label: "instanced-shadow",
            depth_write: true,
            depth_compare: wgpu::CompareFunction::LessEqual,
            depth_bias: wgpu::DepthBiasState {
                constant: 2,
                slope_scale: 2.0,
                clamp: 0.0,
            },
        },
    )
}
