use super::gpu_pipelines::create_shadow_resources;
use super::{DrawItem, INITIAL_SHADOW_TEXTURE_SIZE, PreparedDraw, Renderer, lock};
use crate::camera::Camera;
use crate::math::Mat4;
use crate::model::DirectionalLight;
use crate::shadow::{
    CascadeData, ShadowCastingMode, ShadowSettings, cascade_count, cascade_uv_rects,
    compute_cascades,
};

/// Byte stride of one cascade matrix slot in the cascade uniform buffer.
///
/// A dynamic uniform offset has to be a multiple of the device limit of 256
/// bytes, so every cascade owns its own aligned slot.
const CASCADE_SLOT: u64 = 256;

/// Floats one cascade matrix occupies.
const CASCADE_FLOATS: usize = 16;

/// Number of cascade slots the uniform buffer holds.
const CASCADE_SLOTS: usize = 4;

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
    let cascade_buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("shadow-cascades"),
        size: CASCADE_SLOT * CASCADE_SLOTS as u64,
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let cascade_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("shadow-cascade"),
        layout: cascade_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &cascade_buffer,
                offset: 0,
                size: wgpu::BufferSize::new((CASCADE_FLOATS * 4) as u64),
            }),
        }],
    });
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
        shadow.cascades =
            compute_cascades(camera, view, light.direction, &shadow.settings, map_size);
        if !shadow.settings.enabled {
            shadow.current_size = 0;
            return false;
        }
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

    /// Writes the cascade matrices the shadow pass selects with a dynamic offset.
    fn upload_cascades(&self, shadow: &ShadowState) {
        let slot_floats = (CASCADE_SLOT / 4) as usize;
        let mut data = vec![0.0_f32; slot_floats * CASCADE_SLOTS];
        for (index, matrix) in shadow.cascades.view_projs.iter().enumerate() {
            let base = index * slot_floats;
            data[base..base + CASCADE_FLOATS].copy_from_slice(matrix.as_array());
        }
        self.queue.write_buffer(
            &shadow.cascade_buffer,
            0,
            bytemuck::cast_slice::<f32, u8>(&data),
        );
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
        self.upload_cascades(&shadow);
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
                &[cascade * CASCADE_SLOT as u32],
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
