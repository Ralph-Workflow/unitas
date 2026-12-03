use std::sync::atomic::Ordering;

use super::gpu_lights::background_color;
use super::gpu_pipelines::create_pipelines_with_samples;
use super::{
    DEPTH_FORMAT, DrawItem, OFFSCREEN_FORMAT, OffscreenTarget, Pipelines, PreparedDraw,
    RenderError, Renderer, lock, opaque_order, post,
};
use crate::skybox::{create_skybox_pipeline, draw_skybox};

impl Renderer {
    pub fn set_sample_count(&self, sample_count: u32) {
        self.sample_count
            .store(sample_count.max(1), Ordering::Relaxed);
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count.load(Ordering::Relaxed)
    }

    pub(super) fn create_offscreen_target(
        &self,
        width: u32,
        height: u32,
        background: [f32; 3],
        post_enabled: bool,
    ) -> Result<OffscreenTarget, RenderError> {
        let scene_format = if post_enabled {
            post::POST_SCENE_FORMAT
        } else {
            OFFSCREEN_FORMAT
        };
        let sample_count = self
            .supported_sample_count(scene_format, self.sample_count())
            .min(self.supported_sample_count(DEPTH_FORMAT, self.sample_count()));
        let color_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("offscreen-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let depth_texture = self.create_depth_texture_with_samples(width, height, sample_count);
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let (scene_view, resolve_view, pipelines) = if sample_count > 1 {
            let scene_texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("offscreen-scene-multisampled"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: scene_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let scene_view = scene_texture.create_view(&wgpu::TextureViewDescriptor::default());
            let resolve_view = if post_enabled {
                self.post_scene_view((width, height))?
            } else {
                color_view.clone()
            };
            let pipelines = self.multisample_pipelines(scene_format, sample_count);
            (scene_view, Some(resolve_view), pipelines)
        } else {
            let (scene_view, pipelines) =
                self.post_scene_target((width, height), &color_view, post_enabled)?;
            (scene_view, None, pipelines)
        };
        Ok(OffscreenTarget {
            color_texture,
            color_view,
            depth_view,
            scene_view,
            resolve_view,
            scene_format,
            sample_count,
            pipelines,
            background,
            size: (width, height),
        })
    }

    /// The private intermediate of one camera of a multi camera frame. The
    /// post chain of that camera runs on it, so no camera sees the pixels of
    /// another one.
    pub(super) fn camera_target(
        &self,
        index: usize,
        size: (u32, u32),
        background: [f32; 3],
        post_enabled: bool,
    ) -> Result<OffscreenTarget, RenderError> {
        let (width, height) = size;
        let scene_format = if post_enabled {
            post::POST_SCENE_FORMAT
        } else {
            OFFSCREEN_FORMAT
        };
        let sample_count = self
            .supported_sample_count(scene_format, self.sample_count())
            .min(self.supported_sample_count(DEPTH_FORMAT, self.sample_count()));
        let mut pool = lock(&self.camera_targets);
        if let Some(target) = pool.get(index)
            && target.size == size
            && target.sample_count == sample_count
            && target.scene_format == scene_format
        {
            let mut target = target.clone();
            target.background = background;
            return Ok(target);
        }
        let color_texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("camera-post-color"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: scene_format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_texture = self.create_depth_texture_with_samples(width, height, sample_count);
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let (scene_view, resolve_view, pipelines) = if sample_count > 1 {
            let scene_texture = self.device.create_texture(&wgpu::TextureDescriptor {
                label: Some("camera-post-scene-multisampled"),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count,
                dimension: wgpu::TextureDimension::D2,
                format: scene_format,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
                view_formats: &[],
            });
            let scene_view = scene_texture.create_view(&wgpu::TextureViewDescriptor::default());
            (
                scene_view,
                Some(color_view.clone()),
                self.multisample_pipelines(scene_format, sample_count),
            )
        } else {
            let pipelines = if post_enabled {
                self.post_scene_pipelines()
            } else {
                self.offscreen_pipelines.clone()
            };
            (color_view.clone(), None, pipelines)
        };
        let target = OffscreenTarget {
            color_texture,
            color_view,
            depth_view,
            scene_view,
            resolve_view,
            scene_format,
            sample_count,
            pipelines,
            background,
            size,
        };
        if index < pool.len() {
            pool[index] = target.clone();
        } else {
            pool.push(target.clone());
        }
        Ok(target)
    }

    fn supported_sample_count(&self, format: wgpu::TextureFormat, requested: u32) -> u32 {
        // The adapter advertises adapter-specific format features the device may
        // not grant, and the device rejects a texture whose sample count it does
        // not support, so ask the device for the counts it guarantees.
        let flags = format
            .guaranteed_format_features(self.device.features())
            .flags;
        [
            (8, wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X8),
            (4, wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4),
            (2, wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X2),
        ]
        .into_iter()
        .find(|(count, flag)| *count <= requested && flags.contains(*flag))
        .map_or(1, |(count, _)| count)
    }

    pub(super) fn multisample_pipelines(
        &self,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> Pipelines {
        let mut cache = lock(&self.multisample_pipelines);
        cache
            .entry((format, sample_count))
            .or_insert_with(|| {
                create_pipelines_with_samples(
                    &self.device,
                    &self.pipeline_layout,
                    &self.shader,
                    format,
                    sample_count,
                )
            })
            .clone()
    }

    pub(super) fn encode_offscreen_opaque_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        items: &[DrawItem<'_>],
        prepared: &[PreparedDraw],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("offscreen-opaque"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.scene_view,
                depth_slice: None,
                resolve_target: target.resolve_view.as_ref(),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(background_color(target.background)),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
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
        self.draw_skybox_background_with_samples(
            &mut pass,
            target.scene_format,
            target.sample_count,
        );
        let indices = opaque_order(items);
        self.draw_pass_indices(&mut pass, &target.pipelines, items, prepared, &indices);
    }

    pub(crate) fn draw_skybox_background(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        format: wgpu::TextureFormat,
    ) {
        self.draw_skybox_background_with_samples(pass, format, 1);
    }

    pub(crate) fn draw_skybox_background_with_samples(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) {
        if !lock(&self.lighting).environment.skybox.enabled {
            return;
        }
        let pipeline = {
            let mut pipelines = lock(&self.skybox_pipelines);
            pipelines
                .entry((format, sample_count))
                .or_insert_with(|| {
                    create_skybox_pipeline(
                        &self.device,
                        &self.global_layout,
                        &self.skybox_cubemap_layout,
                        &self.shader,
                        format,
                        DEPTH_FORMAT,
                        sample_count,
                    )
                })
                .clone()
        };
        let state = lock(&self.uniforms);
        let cubemap_bind = lock(&self.skybox_cubemap_bind_group);
        let skybox_cubemap_bind_group = cubemap_bind
            .as_ref()
            .unwrap_or(&self.default_skybox_cubemap_bind_group);
        draw_skybox(
            pass,
            &pipeline,
            &state.global_bind_group,
            skybox_cubemap_bind_group,
        );
    }

    pub(super) fn create_depth_texture(&self, width: u32, height: u32) -> wgpu::Texture {
        self.create_depth_texture_with_samples(width, height, 1)
    }

    pub(super) fn create_depth_texture_with_samples(
        &self,
        width: u32,
        height: u32,
        sample_count: u32,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("depth"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count,
            dimension: wgpu::TextureDimension::D2,
            format: DEPTH_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        })
    }
}
