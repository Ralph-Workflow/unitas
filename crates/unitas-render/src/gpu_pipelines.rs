use super::gpu_shader::{
    MESH_INSTANCE_LAYOUT, POST_SHADER_SOURCE, SHADER_SOURCE, SHADOW_SHADER_SOURCE, VERTEX_LAYOUT,
};
use super::post::POST_PARAMS_SIZE;
use super::solid_texture;
use super::{DEPTH_FORMAT, GLOBAL_FLOATS, INSTANCE_FLOATS, Pipelines};
use crate::light_2d::LIGHTS_2D_BYTES;
use crate::model::BlendMode;

/// The anisotropy cap of the samplers that filter mipmapped color textures.
const MAX_ANISOTROPY: u16 = 4;

fn color_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(wgpu::BlendState::REPLACE),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

fn alpha_blend_state() -> wgpu::BlendState {
    wgpu::BlendState {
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
    }
}

/// The blend state of an additive pass: the source colour adds to the
/// destination colour.
fn additive_blend_state() -> wgpu::BlendState {
    wgpu::BlendState {
        color: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
        alpha: wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        },
    }
}

fn blend_color_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(alpha_blend_state()),
        write_mask: wgpu::ColorWrites::ALL,
    }
}

fn additive_color_target(format: wgpu::TextureFormat) -> wgpu::ColorTargetState {
    wgpu::ColorTargetState {
        format,
        blend: Some(additive_blend_state()),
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

/// Capture color+ID MRT targets that stay valid on downlevel adapters.
///
/// WebGL2 lacks `INDEPENDENT_BLEND`, so every color target must share one blend
/// state. Integer ID formats (R32Uint) reject any blend enablement, so the only
/// legal shared state is `blend: None` on both attachments.
fn capture_mrt_targets(
    color_format: wgpu::TextureFormat,
    id_format: wgpu::TextureFormat,
    independent_blend: bool,
    color_blend: Option<wgpu::BlendState>,
) -> [Option<wgpu::ColorTargetState>; 2] {
    if independent_blend {
        let color = wgpu::ColorTargetState {
            format: color_format,
            blend: color_blend,
            write_mask: wgpu::ColorWrites::ALL,
        };
        [Some(color), Some(id_target(id_format))]
    } else {
        [Some(id_target(color_format)), Some(id_target(id_format))]
    }
}

struct PipelineEntryPoints<'a> {
    sprite: &'a str,
}

pub(super) fn create_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
) -> Pipelines {
    create_pipelines_with_samples(device, layout, shader, format, 1)
}

pub(super) fn create_pipelines_with_samples(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> Pipelines {
    let blend_targets = [Some(blend_color_target(format))];
    let instanced = create_instanced_pipelines(device, layout, shader, format, sample_count);
    build_pipelines(
        &PipelineContext {
            device,
            layout,
            shader,
        },
        PipelineEntryPoints {
            sprite: "fs_sprite",
        },
        &blend_targets,
        instanced,
        sample_count,
    )
}

pub(super) fn create_capture_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    id_format: wgpu::TextureFormat,
    independent_blend: bool,
) -> Pipelines {
    let blend_targets = capture_mrt_targets(
        color_format,
        id_format,
        independent_blend,
        Some(alpha_blend_state()),
    );
    let instanced = create_instanced_capture_pipelines(
        device,
        layout,
        shader,
        color_format,
        id_format,
        independent_blend,
    );
    build_pipelines(
        &PipelineContext {
            device,
            layout,
            shader,
        },
        PipelineEntryPoints {
            sprite: "fs_capture_sprite",
        },
        &blend_targets,
        instanced,
        1,
    )
}

#[derive(Clone)]
pub(super) struct PostPipelines {
    pub bright: wgpu::RenderPipeline,
    pub blur: wgpu::RenderPipeline,
    pub colour: wgpu::RenderPipeline,
    pub composite: wgpu::RenderPipeline,
    pub tonemap: wgpu::RenderPipeline,
    pub vignette: wgpu::RenderPipeline,
    pub copy: wgpu::RenderPipeline,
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
        colour: create_post_pipeline(device, &pipeline_layout, shader, "fs_colour", scene_format),
        composite: create_post_pipeline(
            device,
            &pipeline_layout,
            shader,
            "fs_composite",
            output_format,
        ),
        tonemap: create_post_pipeline(
            device,
            &pipeline_layout,
            shader,
            "fs_tonemap",
            output_format,
        ),
        vignette: create_post_pipeline(
            device,
            &pipeline_layout,
            shader,
            "fs_vignette",
            output_format,
        ),
        copy: create_post_pipeline(device, &pipeline_layout, shader, "fs_copy", output_format),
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

struct PipelineContext<'a> {
    device: &'a wgpu::Device,
    layout: &'a wgpu::PipelineLayout,
    shader: &'a wgpu::ShaderModule,
}

fn build_blend_pipelines(
    context: &PipelineContext<'_>,
    entry_points: &PipelineEntryPoints<'_>,
    blend_targets: &[Option<wgpu::ColorTargetState>],
    sample_count: u32,
) -> wgpu::RenderPipeline {
    build_pipeline(
        context,
        entry_points.sprite,
        blend_targets,
        "sprite",
        false,
        sample_count,
    )
}

fn build_pipelines(
    context: &PipelineContext<'_>,
    entry_points: PipelineEntryPoints<'_>,
    blend_targets: &[Option<wgpu::ColorTargetState>],
    instanced: InstancedPipelines,
    sample_count: u32,
) -> Pipelines {
    let sprite = build_blend_pipelines(context, &entry_points, blend_targets, sample_count);
    Pipelines { sprite, instanced }
}

fn build_pipeline(
    context: &PipelineContext<'_>,
    entry_point: &str,
    targets: &[Option<wgpu::ColorTargetState>],
    label: &'static str,
    depth_write: bool,
    sample_count: u32,
) -> wgpu::RenderPipeline {
    let depth_stencil = wgpu::DepthStencilState {
        format: DEPTH_FORMAT,
        depth_write_enabled: Some(depth_write),
        depth_compare: Some(wgpu::CompareFunction::Less),
        stencil: wgpu::StencilState::default(),
        bias: wgpu::DepthBiasState::default(),
    };
    context
        .device
        .create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(label),
            layout: Some(context.layout),
            vertex: wgpu::VertexState {
                module: context.shader,
                entry_point: Some("vs_main"),
                compilation_options: wgpu::PipelineCompilationOptions::default(),
                buffers: &[Some(VERTEX_LAYOUT)],
            },
            primitive: wgpu::PrimitiveState::default(),
            depth_stencil: Some(depth_stencil),
            multisample: wgpu::MultisampleState {
                count: sample_count,
                ..Default::default()
            },
            fragment: Some(wgpu::FragmentState {
                module: context.shader,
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

pub(super) fn create_shadow_shader(device: &wgpu::Device) -> wgpu::ShaderModule {
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shadow"),
        source: wgpu::ShaderSource::Wgsl(SHADOW_SHADER_SOURCE.into()),
    })
}

pub(super) fn create_cascade_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("shadow-cascades"),
        entries: &[wgpu::BindGroupLayoutEntry {
            binding: 0,
            visibility: wgpu::ShaderStages::VERTEX,
            ty: wgpu::BindingType::Buffer {
                ty: wgpu::BufferBindingType::Uniform,
                has_dynamic_offset: true,
                min_binding_size: wgpu::BufferSize::new(64),
            },
            count: None,
        }],
    })
}

pub(super) fn create_shadow_pipeline_layout(
    device: &wgpu::Device,
    cascade: &wgpu::BindGroupLayout,
) -> wgpu::PipelineLayout {
    device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("shadow"),
        bind_group_layouts: &[Some(cascade)],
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

/// The instanced pipelines one render target set draws meshes with.
#[derive(Clone)]
pub(super) struct InstancedPipelineSet {
    pub lit: wgpu::RenderPipeline,
    pub unlit: wgpu::RenderPipeline,
    pub lit_blend: wgpu::RenderPipeline,
    pub unlit_blend: wgpu::RenderPipeline,
    pub lit_additive: wgpu::RenderPipeline,
    pub unlit_additive: wgpu::RenderPipeline,
}

impl InstancedPipelineSet {
    /// The pipeline one batch draws with: its lit state and its blend mode
    /// pick the pipeline.
    pub(super) fn pipeline(&self, lit: bool, blend: BlendMode) -> &wgpu::RenderPipeline {
        match (lit, blend) {
            (true, BlendMode::Opaque) => &self.lit,
            (false, BlendMode::Opaque) => &self.unlit,
            (true, BlendMode::Blend) => &self.lit_blend,
            (false, BlendMode::Blend) => &self.unlit_blend,
            (true, BlendMode::Additive) => &self.lit_additive,
            (false, BlendMode::Additive) => &self.unlit_additive,
        }
    }
}

/// The instanced pipelines one render target set draws meshes with.
#[derive(Clone)]
pub(super) enum InstancedPipelines {
    Scene(InstancedPipelineSet),
    Capture(InstancedPipelineSet),
}

impl InstancedPipelines {
    /// The pipeline set of the target set.
    pub(super) fn set(&self) -> &InstancedPipelineSet {
        match self {
            InstancedPipelines::Scene(set) => set,
            InstancedPipelines::Capture(set) => set,
        }
    }
}

const INSTANCED_BUFFERS: [Option<wgpu::VertexBufferLayout<'static>>; 2] =
    [Some(VERTEX_LAYOUT), Some(MESH_INSTANCE_LAYOUT)];

struct InstancedEntryPoints<'a> {
    vertex: &'a str,
    lit: &'a str,
    unlit: &'a str,
    additive_lit: &'a str,
    additive_unlit: &'a str,
}

struct InstancedPipelineShape<'a> {
    vertex_entry: &'a str,
    fragment_entry: Option<&'a str>,
    targets: &'a [Option<wgpu::ColorTargetState>],
    label: &'static str,
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    depth_bias: wgpu::DepthBiasState,
    sample_count: u32,
    cull_mode: Option<wgpu::Face>,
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
        primitive: wgpu::PrimitiveState {
            cull_mode: shape.cull_mode,
            ..Default::default()
        },
        depth_stencil: Some(depth_stencil),
        multisample: wgpu::MultisampleState {
            count: shape.sample_count,
            ..Default::default()
        },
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
    sample_count: u32,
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
            sample_count: shape.sample_count,
            cull_mode: None,
        },
    )
}

struct InstancedColorSetInputs<'a> {
    device: &'a wgpu::Device,
    layout: &'a wgpu::PipelineLayout,
    shader: &'a wgpu::ShaderModule,
    entry_points: &'a InstancedEntryPoints<'a>,
    targets: &'a [Option<wgpu::ColorTargetState>],
    blend_targets: &'a [Option<wgpu::ColorTargetState>],
    additive_targets: &'a [Option<wgpu::ColorTargetState>],
    sample_count: u32,
}

fn build_instanced_color_set(inputs: InstancedColorSetInputs<'_>) -> InstancedPipelineSet {
    let InstancedColorSetInputs {
        device,
        layout,
        shader,
        entry_points,
        targets,
        blend_targets,
        additive_targets,
        sample_count,
    } = inputs;
    let lit = build_instanced_color_pipeline(
        (device, layout, shader),
        InstancedColorShape {
            entry_points,
            fragment_entry: entry_points.lit,
            targets,
            label: "instanced-lit",
            depth_write: true,
            sample_count,
        },
    );
    let unlit = build_instanced_color_pipeline(
        (device, layout, shader),
        InstancedColorShape {
            entry_points,
            fragment_entry: entry_points.unlit,
            targets,
            label: "instanced-unlit",
            depth_write: true,
            sample_count,
        },
    );
    let lit_blend = build_instanced_color_pipeline(
        (device, layout, shader),
        InstancedColorShape {
            entry_points,
            fragment_entry: entry_points.lit,
            targets: blend_targets,
            label: "instanced-lit-blend",
            depth_write: false,
            sample_count,
        },
    );
    let unlit_blend = build_instanced_color_pipeline(
        (device, layout, shader),
        InstancedColorShape {
            entry_points,
            fragment_entry: entry_points.unlit,
            targets: blend_targets,
            label: "instanced-unlit-blend",
            depth_write: false,
            sample_count,
        },
    );
    let lit_additive = build_instanced_color_pipeline(
        (device, layout, shader),
        InstancedColorShape {
            entry_points,
            fragment_entry: entry_points.additive_lit,
            targets: additive_targets,
            label: "instanced-lit-additive",
            depth_write: false,
            sample_count,
        },
    );
    let unlit_additive = build_instanced_color_pipeline(
        (device, layout, shader),
        InstancedColorShape {
            entry_points,
            fragment_entry: entry_points.additive_unlit,
            targets: additive_targets,
            label: "instanced-unlit-additive",
            depth_write: false,
            sample_count,
        },
    );
    InstancedPipelineSet {
        lit,
        unlit,
        lit_blend,
        unlit_blend,
        lit_additive,
        unlit_additive,
    }
}

pub(super) fn create_instanced_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    sample_count: u32,
) -> InstancedPipelines {
    let targets = [Some(color_target(format))];
    let blend_targets = [Some(blend_color_target(format))];
    let additive_targets = [Some(additive_color_target(format))];
    let entry_points = InstancedEntryPoints {
        vertex: "vs_main_instanced",
        lit: "fs_lit_instanced",
        unlit: "fs_unlit_instanced",
        additive_lit: "fs_lit_instanced_additive",
        additive_unlit: "fs_unlit_instanced_additive",
    };
    let set = build_instanced_color_set(InstancedColorSetInputs {
        device,
        layout,
        shader,
        entry_points: &entry_points,
        targets: &targets,
        blend_targets: &blend_targets,
        additive_targets: &additive_targets,
        sample_count,
    });
    InstancedPipelines::Scene(set)
}

pub(super) fn create_instanced_capture_pipelines(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    color_format: wgpu::TextureFormat,
    id_format: wgpu::TextureFormat,
    independent_blend: bool,
) -> InstancedPipelines {
    let targets = capture_mrt_targets(
        color_format,
        id_format,
        independent_blend,
        Some(wgpu::BlendState::REPLACE),
    );
    let blend_targets = capture_mrt_targets(
        color_format,
        id_format,
        independent_blend,
        Some(alpha_blend_state()),
    );
    let additive_targets = capture_mrt_targets(
        color_format,
        id_format,
        independent_blend,
        Some(additive_blend_state()),
    );
    let entry_points = InstancedEntryPoints {
        vertex: "vs_main_instanced",
        lit: "fs_capture_lit_instanced",
        unlit: "fs_capture_unlit_instanced",
        additive_lit: "fs_capture_lit_instanced",
        additive_unlit: "fs_capture_unlit_instanced",
    };
    let set = build_instanced_color_set(InstancedColorSetInputs {
        device,
        layout,
        shader,
        entry_points: &entry_points,
        targets: &targets,
        blend_targets: &blend_targets,
        additive_targets: &additive_targets,
        sample_count: 1,
    });
    InstancedPipelines::Capture(set)
}

pub(super) fn build_instanced_shadow_pipeline(
    device: &wgpu::Device,
    layout: &wgpu::PipelineLayout,
    shader: &wgpu::ShaderModule,
    cull_mode: Option<wgpu::Face>,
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
            sample_count: 1,
            cull_mode,
        },
    )
}

#[cfg(test)]
mod capture_mrt_tests {
    use super::capture_mrt_targets;

    #[test]
    fn downlevel_capture_mrt_targets_disable_blend_on_both_attachments() {
        let targets = capture_mrt_targets(
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::R32Uint,
            false,
            Some(super::alpha_blend_state()),
        );
        assert!(matches!(
            targets[0].as_ref().map(|target| target.blend.is_none()),
            Some(true)
        ));
        assert!(matches!(
            targets[1].as_ref().map(|target| target.blend.is_none()),
            Some(true)
        ));
        assert!(matches!(
            targets[1].as_ref().map(|target| target.format),
            Some(wgpu::TextureFormat::R32Uint)
        ));
    }

    #[test]
    fn independent_capture_mrt_keeps_color_blend_and_unblended_id() {
        let targets = capture_mrt_targets(
            wgpu::TextureFormat::Rgba8UnormSrgb,
            wgpu::TextureFormat::R32Uint,
            true,
            Some(wgpu::BlendState::REPLACE),
        );
        assert!(matches!(
            targets[0].as_ref().map(|target| target.blend.is_some()),
            Some(true)
        ));
        assert!(matches!(
            targets[1].as_ref().map(|target| target.blend.is_none()),
            Some(true)
        ));
    }
}
