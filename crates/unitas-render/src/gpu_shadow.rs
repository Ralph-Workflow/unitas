use super::gpu_pipelines::create_shadow_resources;
use super::{DrawItem, INITIAL_SHADOW_TEXTURE_SIZE, PreparedDraw, Renderer, lock};
use crate::camera::Camera;
use crate::math::Mat4;
use crate::model::DirectionalLight;
use crate::shadow::{
    CascadeData, ShadowCastingMode, ShadowSettings, cascade_count, cascade_uv_rects,
    compute_cascades,
};

pub(super) const CASCADE_SLOT: u64 = 256;
pub(super) const MAX_CASCADES: usize = 4;
const CASCADE_MATRIX_BYTES: usize = 64;

pub(super) struct ShadowState {
    pub settings: ShadowSettings,
    pub current_size: u32,
    pub texture_size: u32,
    pub view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
    pub cascades: CascadeData,
    pub cascade_buffer: wgpu::Buffer,
    pub cascade_bind_group: wgpu::BindGroup,
}

fn create_cascade_uniforms(
    device: &wgpu::Device,
    cascade_layout: &wgpu::BindGroupLayout,
) -> (wgpu::Buffer, wgpu::BindGroup) {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shadow-cascades"),
        size: CASCADE_SLOT * MAX_CASCADES as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow-cascades"),
        layout: cascade_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new(CASCADE_MATRIX_BYTES as u64),
            }),
        }],
    });
    (buffer, bind_group)
}

pub(super) fn create_shadow_state(
    device: &wgpu::Device,
    shadow_layout: &wgpu::BindGroupLayout,
    shadow_sampler: &wgpu::Sampler,
    cascade_layout: &wgpu::BindGroupLayout,
) -> ShadowState {
    let (view, bind_group) = create_shadow_resources(
        device,
        shadow_layout,
        shadow_sampler,
        INITIAL_SHADOW_TEXTURE_SIZE,
    );
    let (cascade_buffer, cascade_bind_group) = create_cascade_uniforms(device, cascade_layout);
    ShadowState {
        settings: ShadowSettings::disabled(),
        current_size: 0,
        texture_size: INITIAL_SHADOW_TEXTURE_SIZE,
        view,
        bind_group,
        cascades: CascadeData::default(),
        cascade_buffer,
        cascade_bind_group,
    }
}

pub(super) fn write_cascade_uniforms(
    queue: &wgpu::Queue,
    buffer: &wgpu::Buffer,
    cascades: &CascadeData,
) {
    let mut bytes = [0u8; (CASCADE_SLOT * MAX_CASCADES as u64) as usize];
    for (index, matrix) in cascades.view_projs.iter().enumerate() {
        let start = index * CASCADE_SLOT as usize;
        bytes[start..start + CASCADE_MATRIX_BYTES]
            .copy_from_slice(bytemuck::cast_slice::<f32, u8>(matrix.as_array()));
    }
    queue.write_buffer(buffer, 0, &bytes);
}

fn cascade_tile_rect(cascade: u32, count: u32, size: u32) -> [f32; 4] {
    let rect = cascade_uv_rects(count)[cascade as usize];
    [
        rect[0] * size as f32,
        rect[1] * size as f32,
        rect[2] * size as f32,
        rect[3] * size as f32,
    ]
}

impl Renderer {
    pub(super) fn prepare_shadow_map(
        &self,
        pixel_size: u32,
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
    ) -> bool {
        let mut shadow = lock(&self.shadow);
        shadow.cascades = compute_cascades(camera, view, light.direction, &shadow.settings);
        if !shadow.settings.enabled {
            shadow.current_size = 0;
            return false;
        }
        let max_texels = if shadow.settings.resolution_index >= 3 {
            4096
        } else {
            2048
        };
        let map_size = crate::shadow::shadow_map_size(
            pixel_size,
            shadow.settings.resolution_index,
            max_texels,
        );
        if shadow.texture_size != map_size {
            let (view, bind_group) = create_shadow_resources(
                &self.device,
                &self.shadow_layout,
                &self.shadow_sampler,
                map_size,
            );
            shadow.view = view;
            shadow.bind_group = bind_group;
            shadow.texture_size = map_size;
        }
        shadow.current_size = map_size;
        true
    }

    pub(super) fn encode_shadow_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        _items: &[DrawItem<'_>],
        prepared: &[PreparedDraw],
    ) {
        let shadow = lock(&self.shadow);
        let (plan, instances) = {
            let instances = lock(&self.instances);
            (instances.plan.clone(), instances.arena.buffer().clone())
        };
        let count = cascade_count(&shadow.settings);
        write_cascade_uniforms(&self.queue, &shadow.cascade_buffer, &shadow.cascades);
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("shadow"),
            color_attachments: &[],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &shadow.view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        for cascade in 0..count {
            let rect = cascade_tile_rect(cascade, count, shadow.current_size);
            pass.set_viewport(rect[0], rect[1], rect[2], rect[3], 0.0, 1.0);
            pass.set_bind_group(
                0,
                &shadow.cascade_bind_group,
                &[(cascade as u64 * CASCADE_SLOT) as u32],
            );
            for batch in &plan {
                match batch.key.shadow_casting_mode {
                    ShadowCastingMode::Off => continue,
                    ShadowCastingMode::TwoSided => {
                        pass.set_pipeline(&self.shadow_pipeline_two_sided);
                    }
                    ShadowCastingMode::On | ShadowCastingMode::ShadowsOnly => {
                        pass.set_pipeline(&self.shadow_pipeline);
                    }
                }
                let Some(member) = batch.members.first() else {
                    continue;
                };
                let Some(mesh) = &prepared[*member].mesh else {
                    continue;
                };
                pass.set_vertex_buffer(0, mesh.vertices.slice(..));
                pass.set_vertex_buffer(1, instances.slice(..));
                pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
                pass.draw_indexed(
                    0..mesh.index_count,
                    0,
                    batch.first..batch.first + batch.count,
                );
            }
        }
    }
}
