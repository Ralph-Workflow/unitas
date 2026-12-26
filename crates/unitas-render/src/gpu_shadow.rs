use super::gpu_pipelines::create_shadow_resources;
use super::{DrawItem, INITIAL_SHADOW_TEXTURE_SIZE, PreparedDraw, Renderer, lock};
use crate::camera::Camera;
use crate::math::Mat4;
use crate::model::DirectionalLight;
use crate::shadow::{
    CascadeData, ShadowCastingMode, ShadowSettings, cascade_count, cascade_uv_rects,
    compute_cascades,
};

pub(super) struct ShadowState {
    pub settings: ShadowSettings,
    pub current_size: u32,
    pub texture_size: u32,
    pub view: wgpu::TextureView,
    pub bind_group: wgpu::BindGroup,
    pub cascades: CascadeData,
}

pub(super) fn create_shadow_state(
    device: &wgpu::Device,
    shadow_layout: &wgpu::BindGroupLayout,
    shadow_sampler: &wgpu::Sampler,
) -> ShadowState {
    let (view, bind_group) = create_shadow_resources(
        device,
        shadow_layout,
        shadow_sampler,
        INITIAL_SHADOW_TEXTURE_SIZE,
    );
    ShadowState {
        settings: ShadowSettings::disabled(),
        current_size: 0,
        texture_size: INITIAL_SHADOW_TEXTURE_SIZE,
        view,
        bind_group,
        cascades: CascadeData::default(),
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
        let state = lock(&self.uniforms);
        let shadow = lock(&self.shadow);
        let (plan, instances) = {
            let instances = lock(&self.instances);
            (instances.plan.clone(), instances.arena.buffer().clone())
        };
        let count = cascade_count(&shadow.settings);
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
        pass.set_bind_group(0, &state.global_bind_group, &[]);
        pass.set_bind_group(1, &state.instance_bind_group, &[0]);
        for cascade in 0..count {
            let rect = cascade_tile_rect(cascade, count, shadow.current_size);
            pass.set_viewport(rect[0], rect[1], rect[2], rect[3], 0.0, 1.0);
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
