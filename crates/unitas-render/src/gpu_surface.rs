use crate::camera::{Camera, ClearAction, clear_action, viewport_scissor_rect};
use crate::glyphs::{
    FontLibrary, GlyphAtlas, Rect, SwashCache, TextFrame, TextPipeline, TexturedQuad,
};
use crate::image::Rgba8;
use crate::math::Mat4;
use crate::model::{DirectionalLight, MeshInstance};
use crate::render_graph::{RenderGraph, RenderPassKind};

use super::post::PostSettings;

use super::gpu_pipelines::create_pipelines;
use super::set_camera_viewport;
use super::{
    CanvasRect, CanvasUiItem, DrawItem, GpuInstance, GpuMaterialInstance, ImageTarget, Pipelines,
    PreparedDraw, PreparedSprite, RenderError, RenderScene, Renderer, SpritePassTargets,
    SurfaceState, TextOverlayItem, TextState, TextTarget, background_color, lock,
    material_draw_items, opaque_order, plain_draw_items, text_item_quads, transparent_order,
};

#[derive(Debug, Clone, Copy)]
pub struct SurfaceFrame<'a> {
    pub instances: &'a [GpuMaterialInstance<'a>],
    pub scene: RenderScene<'a>,
    pub size: (u32, u32),
    pub overlay: &'a [TextOverlayItem],
    pub canvas: &'a [CanvasUiItem],
    /// The post settings of this camera. A camera that does not enable post
    /// of its own falls back to the renderer global settings.
    pub post: PostSettings,
}

struct SurfaceTarget<'a> {
    color_view: &'a wgpu::TextureView,
    resolve_view: Option<&'a wgpu::TextureView>,
    depth_view: &'a wgpu::TextureView,
    pipelines: &'a Pipelines,
    format: wgpu::TextureFormat,
    size: (u32, u32),
    scale: f32,
    sample_count: u32,
}

impl SurfaceTarget<'_> {
    /// The single-sampled view the resolved scene and the overlays land in.
    fn output_view(&self) -> &wgpu::TextureView {
        self.resolve_view.unwrap_or(self.color_view)
    }
}

struct SurfaceOverlays<'a> {
    overlay: &'a [TextOverlayItem],
    canvas: &'a [CanvasUiItem],
}

/// The view the surface frame renders into and the size of that view.
struct SurfaceOutput<'a> {
    view: &'a wgpu::TextureView,
    size: (u32, u32),
}

struct SurfacePasses<'a> {
    graph: &'a RenderGraph,
    items: &'a [DrawItem<'a>],
    prepared: &'a [PreparedDraw],
    prepared_sprites: &'a [PreparedSprite],
    view: Mat4,
    background: [f32; 3],
    overlay: &'a [TextOverlayItem],
    clear: ClearAction,
    scissor: [u32; 4],
}

#[must_use]
pub fn present_mode_for_v_sync_count(
    v_sync_count: u32,
    supported: &[wgpu::PresentMode],
) -> wgpu::PresentMode {
    if v_sync_count == 0 {
        for candidate in [
            wgpu::PresentMode::AutoNoVsync,
            wgpu::PresentMode::Immediate,
            wgpu::PresentMode::Mailbox,
        ] {
            if supported.contains(&candidate) {
                return candidate;
            }
        }
    } else {
        for candidate in [wgpu::PresentMode::Fifo, wgpu::PresentMode::AutoVsync] {
            if supported.contains(&candidate) {
                return candidate;
            }
        }
    }
    supported
        .first()
        .copied()
        .unwrap_or(wgpu::PresentMode::Fifo)
}

impl Renderer {
    pub fn configure_surface(
        &self,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
    ) -> Result<wgpu::SurfaceConfiguration, RenderError> {
        self.configure_surface_with_v_sync(surface, width, height, self.v_sync_count())
    }

    pub fn configure_surface_with_v_sync(
        &self,
        surface: &wgpu::Surface<'_>,
        width: u32,
        height: u32,
        v_sync_count: u32,
    ) -> Result<wgpu::SurfaceConfiguration, RenderError> {
        if width == 0 || height == 0 {
            return Err(RenderError::InvalidSize(width, height));
        }
        let mut configuration = match surface.get_default_config(&self.adapter, width, height) {
            Some(configuration) => configuration,
            None => {
                return Err(RenderError::SurfaceUnavailable(
                    "no supported surface configuration".to_string(),
                ));
            }
        };
        self.set_v_sync_count(v_sync_count);
        let capabilities = surface.get_capabilities(&self.adapter);
        configuration.present_mode =
            present_mode_for_v_sync_count(v_sync_count, &capabilities.present_modes);
        configuration.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        surface.configure(&self.device, &configuration);
        let mut state = lock(&self.surface);
        let Some(surface_state) =
            self.ensure_surface_state(&mut state, configuration.format, (width, height))
        else {
            return Err(RenderError::SurfaceUnavailable(
                "the surface state was not created".to_string(),
            ));
        };
        surface_state.config_size = (width, height);
        Ok(configuration)
    }

    pub fn render_to_surface(
        &self,
        surface: &wgpu::Surface<'_>,
        instances: &[MeshInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
    ) -> Result<(), RenderError> {
        let converted: Vec<GpuInstance<'_>> = instances.iter().map(GpuInstance::from).collect();
        self.render_to_surface_with(surface, &converted, camera, view, light, background)
    }

    pub fn render_to_surface_scene(
        &self,
        surface: &wgpu::Surface<'_>,
        instances: &[MeshInstance<'_>],
        scene: RenderScene<'_>,
    ) -> Result<(), RenderError> {
        self.render_to_surface(
            surface,
            instances,
            scene.camera,
            scene.view,
            scene.light,
            scene.background,
        )
    }

    pub fn render_to_surface_with(
        &self,
        surface: &wgpu::Surface<'_>,
        instances: &[GpuInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
    ) -> Result<(), RenderError> {
        let scene = RenderScene {
            camera,
            view,
            light,
            background,
        };
        self.render_to_surface_with_overlay(surface, instances, scene, &[])
    }

    pub fn render_to_surface_with_overlay(
        &self,
        surface: &wgpu::Surface<'_>,
        instances: &[GpuInstance<'_>],
        scene: RenderScene<'_>,
        overlay: &[TextOverlayItem],
    ) -> Result<(), RenderError> {
        self.render_to_surface_items(surface, plain_draw_items(instances), scene, overlay)
    }

    pub fn render_to_surface_materials(
        &self,
        surface: &wgpu::Surface<'_>,
        instances: &[GpuMaterialInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
    ) -> Result<(), RenderError> {
        let scene = RenderScene {
            camera,
            view,
            light,
            background,
        };
        self.render_to_surface_materials_with_overlay(surface, instances, scene, &[])
    }

    pub fn render_to_surface_materials_with_overlay(
        &self,
        surface: &wgpu::Surface<'_>,
        instances: &[GpuMaterialInstance<'_>],
        scene: RenderScene<'_>,
        overlay: &[TextOverlayItem],
    ) -> Result<(), RenderError> {
        self.render_to_surface_items(surface, material_draw_items(instances), scene, overlay)
    }

    fn render_to_surface_items(
        &self,
        surface: &wgpu::Surface<'_>,
        items: Vec<DrawItem<'_>>,
        scene: RenderScene<'_>,
        overlay: &[TextOverlayItem],
    ) -> Result<(), RenderError> {
        self.render_surface_items(surface, items, scene, overlay, &[])
    }

    pub fn render_surface_frame(
        &self,
        surface: &wgpu::Surface<'_>,
        frame: &SurfaceFrame<'_>,
    ) -> Result<(), RenderError> {
        let items = material_draw_items(frame.instances);
        self.render_surface_items(surface, items, frame.scene, frame.overlay, frame.canvas)
    }

    /// The surface state for a format, created when the installed state does
    /// not match it. The swapchain path and the view path share it, so the
    /// live surface honors the renderer's sample count.
    fn ensure_surface_state<'a>(
        &self,
        state: &'a mut Option<SurfaceState>,
        format: wgpu::TextureFormat,
        size: (u32, u32),
    ) -> Option<&'a mut SurfaceState> {
        let sample_count = self.effective_sample_count(format);
        let stale = match state.as_ref() {
            Some(existing) => existing.format != format || existing.sample_count != sample_count,
            None => true,
        };
        if stale {
            *state = None;
        }
        Some(state.get_or_insert_with(|| SurfaceState {
            pipelines: if sample_count > 1 {
                self.multisample_pipelines(format, sample_count)
            } else {
                create_pipelines(&self.device, &self.pipeline_layout, &self.shader, format)
            },
            format,
            config_size: size,
            depth: self.create_depth_texture_with_samples(size.0, size.1, sample_count),
            depth_size: size,
            sample_count,
            scene: None,
            scene_size: (0, 0),
        }))
    }

    /// Renders the surface path into a view with the surface pipelines. A
    /// sample count above one renders the scene into a multisampled
    /// attachment that resolves into the view.
    fn encode_surface_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        surface_state: &mut SurfaceState,
        output: &SurfaceOutput<'_>,
        items: &[DrawItem<'_>],
        scene: RenderScene<'_>,
        overlays: SurfaceOverlays<'_>,
    ) -> Result<(), RenderError> {
        let size = output.size;
        if surface_state.depth_size != size {
            surface_state.depth =
                self.create_depth_texture_with_samples(size.0, size.1, surface_state.sample_count);
            surface_state.depth_size = size;
        }
        let sample_count = surface_state.sample_count;
        let scene_view = if sample_count > 1 {
            if surface_state.scene_size != size || surface_state.scene.is_none() {
                surface_state.scene = Some(self.create_multisample_color_texture(
                    surface_state.format,
                    sample_count,
                    size.0,
                    size.1,
                ));
                surface_state.scene_size = size;
            }
            surface_state
                .scene
                .as_ref()
                .map(|texture| texture.create_view(&wgpu::TextureViewDescriptor::default()))
        } else {
            None
        };
        let depth_view = surface_state
            .depth
            .create_view(&wgpu::TextureViewDescriptor::default());
        let target = SurfaceTarget {
            color_view: scene_view.as_ref().unwrap_or(output.view),
            resolve_view: scene_view.as_ref().map(|_| output.view),
            depth_view: &depth_view,
            pipelines: &surface_state.pipelines,
            format: surface_state.format,
            size,
            scale: size.0 as f32 / surface_state.config_size.0 as f32,
            sample_count,
        };
        self.encode_frame(encoder, target, items, scene, overlays)
    }

    fn render_surface_items(
        &self,
        surface: &wgpu::Surface<'_>,
        items: Vec<DrawItem<'_>>,
        scene: RenderScene<'_>,
        overlay: &[TextOverlayItem],
        canvas: &[CanvasUiItem],
    ) -> Result<(), RenderError> {
        let mut state = lock(&self.surface);
        let surface_state = match state.as_mut() {
            Some(surface_state) => surface_state,
            None => return Err(RenderError::SurfaceNotConfigured),
        };
        let surface_texture = match surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(texture) => texture,
            wgpu::CurrentSurfaceTexture::Suboptimal(texture) => texture,
            other => return Err(RenderError::SurfaceUnavailable(format!("{other:?}"))),
        };
        let size = (
            surface_texture.texture.width(),
            surface_texture.texture.height(),
        );
        let color_view = surface_texture
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let overlays = SurfaceOverlays { overlay, canvas };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("surface"),
            });
        self.encode_surface_frame(
            &mut encoder,
            surface_state,
            &SurfaceOutput {
                view: &color_view,
                size,
            },
            &items,
            scene,
            overlays,
        )?;
        self.queue.submit(Some(encoder.finish()));
        self.queue.present(surface_texture);
        Ok(())
    }

    /// Renders the live surface path into a view with the surface pipelines,
    /// so a host without a swapchain exercises the same sample count the
    /// windowed player renders with.
    pub fn render_surface_to_view(
        &self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        frame: &SurfaceFrame<'_>,
    ) -> Result<(), RenderError> {
        if size.0 == 0 || size.1 == 0 {
            return Ok(());
        }
        let items = material_draw_items(frame.instances);
        let mut state = lock(&self.surface);
        let Some(surface_state) = self.ensure_surface_state(&mut state, format, size) else {
            return Err(RenderError::SurfaceUnavailable(
                "the surface state was not created".to_string(),
            ));
        };
        let overlays = SurfaceOverlays {
            overlay: frame.overlay,
            canvas: frame.canvas,
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("surface-view"),
            });
        self.encode_surface_frame(
            &mut encoder,
            surface_state,
            &SurfaceOutput { view, size },
            &items,
            frame.scene,
            overlays,
        )?;
        self.queue.submit(Some(encoder.finish()));
        Ok(())
    }

    /// Renders the surface path into a view, honoring the renderer's sample
    /// count: a count above one renders the scene into a multisampled
    /// attachment that resolves into the view.
    pub fn render_frame_to_view(
        &self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        frame: &SurfaceFrame<'_>,
    ) -> Result<(), RenderError> {
        let sample_count = self.effective_sample_count(format);
        self.render_frame_to_view_with_samples(view, format, sample_count, frame)
    }

    fn render_frame_to_view_with_samples(
        &self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        sample_count: u32,
        frame: &SurfaceFrame<'_>,
    ) -> Result<(), RenderError> {
        if frame.size.0 == 0 || frame.size.1 == 0 {
            return Ok(());
        }
        let items = material_draw_items(frame.instances);
        let pipelines = if sample_count > 1 {
            self.multisample_pipelines(format, sample_count)
        } else {
            self.view_pipelines(format)
        };
        let depth_view = if sample_count > 1 {
            self.msaa_depth_view(frame.size, format, sample_count)
        } else {
            self.view_depth(frame.size)
        };
        let scene_view = if sample_count > 1 {
            Some(self.msaa_scene_color_view(frame.size, format, sample_count))
        } else {
            None
        };
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("frame"),
            });
        self.encode_frame(
            &mut encoder,
            SurfaceTarget {
                color_view: scene_view.as_ref().unwrap_or(view),
                resolve_view: scene_view.as_ref().map(|_| view),
                depth_view: &depth_view,
                pipelines: &pipelines,
                format,
                size: frame.size,
                scale: 1.0,
                sample_count,
            },
            &items,
            frame.scene,
            SurfaceOverlays {
                overlay: frame.overlay,
                canvas: frame.canvas,
            },
        )?;
        self.queue.submit(Some(encoder.finish()));
        Ok(())
    }

    fn view_pipelines(&self, format: wgpu::TextureFormat) -> Pipelines {
        let mut cache = lock(&self.view_pipelines);
        cache
            .entry(format)
            .or_insert_with(|| {
                create_pipelines(&self.device, &self.pipeline_layout, &self.shader, format)
            })
            .clone()
    }
    fn view_depth(&self, size: (u32, u32)) -> wgpu::TextureView {
        let mut cache = lock(&self.view_depth);
        match cache.as_ref() {
            Some((width, height, texture)) if (*width, *height) == size => {
                texture.create_view(&wgpu::TextureViewDescriptor::default())
            }
            _ => {
                let texture = self.create_depth_texture(size.0, size.1);
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                *cache = Some((size.0, size.1, texture));
                view
            }
        }
    }

    fn msaa_depth_view(
        &self,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> wgpu::TextureView {
        let key = (size.0, size.1, format, sample_count);
        let mut cache = lock(&self.msaa_depth);
        match cache.as_ref() {
            Some((cached_key, texture)) if *cached_key == key => {
                texture.create_view(&wgpu::TextureViewDescriptor::default())
            }
            _ => {
                let texture = self.create_depth_texture_with_samples(size.0, size.1, sample_count);
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                *cache = Some((key, texture));
                view
            }
        }
    }

    fn msaa_scene_color_view(
        &self,
        size: (u32, u32),
        format: wgpu::TextureFormat,
        sample_count: u32,
    ) -> wgpu::TextureView {
        let key = (size.0, size.1, format, sample_count);
        let mut cache = lock(&self.msaa_scene_color);
        match cache.as_ref() {
            Some((cached_key, texture)) if *cached_key == key => {
                texture.create_view(&wgpu::TextureViewDescriptor::default())
            }
            _ => {
                let texture =
                    self.create_multisample_color_texture(format, sample_count, size.0, size.1);
                let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
                *cache = Some((key, texture));
                view
            }
        }
    }

    #[cfg(test)]
    pub(crate) fn msaa_cache_ids(&self) -> (Option<String>, Option<String>) {
        let color = lock(&self.msaa_scene_color)
            .as_ref()
            .map(|(_, texture)| format!("{texture:?}"));
        let depth = lock(&self.msaa_depth)
            .as_ref()
            .map(|(_, texture)| format!("{texture:?}"));
        (color, depth)
    }
    fn encode_surface_opaque_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &SurfaceTarget<'_>,
        passes: &SurfacePasses<'_>,
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("surface-opaque"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.color_view,
                depth_slice: None,
                resolve_target: target.resolve_view,
                ops: wgpu::Operations {
                    load: if passes.clear.clear_color {
                        wgpu::LoadOp::Clear(background_color(passes.background))
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: if passes.clear.clear_depth {
                        wgpu::LoadOp::Clear(1.0)
                    } else {
                        wgpu::LoadOp::Load
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        set_camera_viewport(&mut pass, passes.scissor);
        self.draw_skybox_background_with_samples(&mut pass, target.format, target.sample_count);
        let indices = opaque_order(passes.items);
        self.draw_pass_indices(
            &mut pass,
            target.pipelines,
            passes.items,
            passes.prepared,
            &indices,
        );
    }

    fn encode_surface_transparent_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &SurfaceTarget<'_>,
        passes: &SurfacePasses<'_>,
        indices: &[usize],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("surface-transparent"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target.color_view,
                depth_slice: None,
                resolve_target: target.resolve_view,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: target.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        set_camera_viewport(&mut pass, passes.scissor);
        self.draw_pass_indices(
            &mut pass,
            target.pipelines,
            passes.items,
            passes.prepared,
            indices,
        );
    }

    fn encode_surface_sprite_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &SurfaceTarget<'_>,
        prepared_sprites: &[PreparedSprite],
        item_count: usize,
    ) {
        self.encode_sprite_pass_with_resolve(
            encoder,
            &SpritePassTargets {
                color_views: &[target.color_view],
                depth_view: target.depth_view,
                resolve_target: target.resolve_view,
            },
            prepared_sprites,
            &target.pipelines.sprite,
            item_count,
        );
    }

    fn encode_surface_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &SurfaceTarget<'_>,
        passes: &SurfacePasses<'_>,
    ) {
        for graph_pass in passes.graph.passes() {
            match graph_pass.kind {
                RenderPassKind::Shadow => {
                    self.encode_shadow_pass(encoder, passes.items, passes.prepared);
                }
                RenderPassKind::Opaque => {
                    self.encode_surface_opaque_pass(encoder, target, passes);
                }
                RenderPassKind::Transparent => {
                    let indices = transparent_order(passes.items, passes.view);
                    if !indices.is_empty() {
                        self.encode_surface_transparent_pass(encoder, target, passes, &indices);
                    }
                }
                RenderPassKind::Sprites => {
                    self.encode_surface_sprite_pass(
                        encoder,
                        target,
                        passes.prepared_sprites,
                        passes.items.len(),
                    );
                }
                RenderPassKind::UiOverlay => {
                    self.draw_text_overlay(
                        encoder,
                        target.output_view(),
                        target.format,
                        target.size,
                        target.scale,
                        passes.overlay,
                    );
                }
                RenderPassKind::CaptureIds => {}
            }
        }
    }

    fn encode_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: SurfaceTarget<'_>,
        items: &[DrawItem<'_>],
        scene: RenderScene<'_>,
        overlays: SurfaceOverlays<'_>,
    ) -> Result<(), RenderError> {
        let mut camera = *scene.camera;
        let scissor = viewport_scissor_rect(camera.viewport_rect, target.size);
        camera.aspect = if scissor[2] > 0 && scissor[3] > 0 {
            scissor[2] as f32 / scissor[3] as f32
        } else {
            target.size.0 as f32 / target.size.1 as f32
        };
        let shadows_enabled = self.prepare_shadow_map(
            target.size.0.max(target.size.1),
            &camera,
            scene.view,
            scene.light,
        );
        let sprites = self.sprites();
        let (prepared, prepared_sprites) =
            self.prepare_draw_items(items, &sprites, &camera, scene.view, scene.light)?;
        let graph = RenderGraph::surface(!overlays.overlay.is_empty(), shadows_enabled)
            .with_sprites(!sprites.is_empty());
        let passes = SurfacePasses {
            graph: &graph,
            items,
            prepared: &prepared,
            prepared_sprites: &prepared_sprites,
            view: scene.view,
            background: scene.background,
            overlay: overlays.overlay,
            clear: clear_action(camera.clear_flags),
            scissor,
        };
        self.encode_surface_passes(encoder, &target, &passes);
        self.draw_canvas_items(
            encoder,
            target.output_view(),
            target.format,
            target.size,
            overlays.canvas,
        );
        Ok(())
    }

    fn frame_rect(size: (u32, u32)) -> Rect {
        Rect {
            x: 0.0,
            y: 0.0,
            width: size.0 as f32,
            height: size.1 as f32,
        }
    }

    fn build_text_batches(
        fonts: &mut FontLibrary,
        cache: &mut SwashCache,
        atlas: &mut GlyphAtlas,
        size: (u32, u32),
        scale: f32,
        overlay: &[TextOverlayItem],
    ) -> Vec<(Rect, Vec<TexturedQuad>)> {
        let mut batches: Vec<(Rect, Vec<TexturedQuad>)> = Vec::new();
        for item in overlay {
            let item_quads = text_item_quads(fonts, cache, atlas, item, scale);
            if item_quads.is_empty() {
                continue;
            }
            let clip = resolve_ui_clip_rect(
                size.0,
                size.1,
                item.clip_rect
                    .map(|c| [c[0] * scale, c[1] * scale, c[2] * scale, c[3] * scale]),
            );
            if let Some((last_clip, last_quads)) = batches.last_mut()
                && *last_clip == clip
            {
                last_quads.extend(item_quads);
                continue;
            }
            batches.push((clip, item_quads));
        }
        batches
    }

    pub(super) fn draw_text_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        scale: f32,
        overlay: &[TextOverlayItem],
    ) {
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        let mut text = lock(&self.text);
        let TextState {
            fonts,
            cache,
            atlas,
            targets,
            ..
        } = &mut *text;
        // A project font can activate after the renderer builds its text
        // state; adopt it before shaping this overlay.
        fonts.sync_active_family();
        let frame = Self::frame_rect(size);
        let batches = Self::build_text_batches(fonts, cache, atlas, size, scale, overlay);
        let target = targets.entry(format).or_insert_with(|| {
            let pipeline = TextPipeline::new(&self.device, format);
            let resources = pipeline.upload_atlas(&self.device, &self.queue, atlas);
            TextTarget {
                pipeline,
                resources,
                uploaded: atlas.region_count(),
            }
        });
        if target.uploaded != atlas.region_count() {
            target.resources = target
                .pipeline
                .upload_atlas(&self.device, &self.queue, atlas);
            target.uploaded = atlas.region_count();
        }
        for (clip, quads) in &batches {
            let mut target_frame = TextFrame {
                encoder,
                view,
                frame,
                clip: *clip,
            };
            target.pipeline.draw(
                &self.device,
                &self.queue,
                &target.resources,
                &mut target_frame,
                quads,
            );
        }
    }

    fn ui_rect_quad(rect: &CanvasRect, bounds: (u32, u32, u32, u32)) -> TexturedQuad {
        let uv = if rect.sprite.is_some() {
            rect.uv_rect
        } else {
            [0.0, 0.0, 1.0, 1.0]
        };
        TexturedQuad {
            x: bounds.0 as f32,
            y: bounds.1 as f32,
            width: (bounds.2 - bounds.0) as f32,
            height: (bounds.3 - bounds.1) as f32,
            uv,
            color: rect.color,
        }
    }

    fn solid_image_target<'a>(
        &self,
        text: &'a mut TextState,
        format: wgpu::TextureFormat,
    ) -> &'a ImageTarget {
        text.solid_targets.entry(format).or_insert_with(|| {
            let pipeline = TextPipeline::new(&self.device, format);
            let white = Rgba8 {
                width: 1,
                height: 1,
                pixels: vec![255, 255, 255, 255],
            };
            let resources = pipeline.upload_image(&self.device, &self.queue, &white);
            ImageTarget {
                pipeline,
                resources: Some(resources),
                size: (1, 1),
            }
        })
    }

    pub(super) fn draw_ui_rects(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        rects: &[CanvasRect],
    ) {
        if rects.is_empty() || size.0 == 0 || size.1 == 0 {
            return;
        }
        let mut text = lock(&self.text);
        for rect in rects {
            let Some(bounds) = ui_rect_bounds(rect.rect, size.0, size.1) else {
                continue;
            };
            let quad = Self::ui_rect_quad(rect, bounds);
            let clip = resolve_ui_clip_rect(size.0, size.1, rect.clip_rect);
            let mut target_frame = TextFrame {
                encoder,
                view,
                frame: Self::frame_rect(size),
                clip,
            };
            if let Some(sprite) = rect
                .sprite
                .as_ref()
                .filter(|img| img.width > 0 && img.height > 0)
            {
                let sprite_resources = self.retained_ui_sprite(&mut text, format, sprite.as_ref());
                let target = self.solid_image_target(&mut text, format);
                target.pipeline.draw(
                    &self.device,
                    &self.queue,
                    sprite_resources.as_ref(),
                    &mut target_frame,
                    std::slice::from_ref(&quad),
                );
                continue;
            }
            let target = self.solid_image_target(&mut text, format);
            let Some(resources) = &target.resources else {
                continue;
            };
            target.pipeline.draw(
                &self.device,
                &self.queue,
                resources,
                &mut target_frame,
                std::slice::from_ref(&quad),
            );
        }
    }
}

pub(super) fn ui_rect_bounds(
    rect: [f32; 4],
    width: u32,
    height: u32,
) -> Option<(u32, u32, u32, u32)> {
    let x0 = rect[0].floor().max(0.0);
    let y0 = rect[1].floor().max(0.0);
    let x1 = (rect[0] + rect[2]).ceil().max(0.0).min(width as f32);
    let y1 = (rect[1] + rect[3]).ceil().max(0.0).min(height as f32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    Some((x0 as u32, y0 as u32, x1 as u32, y1 as u32))
}

pub(super) fn resolve_ui_clip_rect(width: u32, height: u32, clip_rect: Option<[f32; 4]>) -> Rect {
    let screen = Rect {
        x: 0.0,
        y: 0.0,
        width: width as f32,
        height: height as f32,
    };
    let Some(clip) = clip_rect else {
        return screen;
    };
    let x0 = clip[0].floor().max(0.0);
    let y0 = clip[1].floor().max(0.0);
    let x1 = (clip[0] + clip[2]).ceil().min(screen.width).max(x0);
    let y1 = (clip[1] + clip[3]).ceil().min(screen.height).max(y0);
    Rect {
        x: x0,
        y: y0,
        width: x1 - x0,
        height: y1 - y0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::glyphs::{HorizontalAlign, VerticalAlign};

    const MARKUP: &str = "ab <b>cd</b> <color=#00FF00>ef</color>";
    const ITEM_COLOR: [f32; 4] = [1.0, 0.95, 0.2, 1.0];
    const TEXT_RECT: [f32; 4] = [4.0, 8.0, 88.0, 40.0];
    const SIZE: (u32, u32) = (96, 96);
    const GREEN: [f32; 4] = [0.0, 1.0, 0.0, 1.0];

    fn rich_item(rich_text: bool) -> TextOverlayItem {
        TextOverlayItem {
            text: MARKUP.to_string(),
            x: TEXT_RECT[0],
            y: TEXT_RECT[1],
            size_px: 18.0,
            color: ITEM_COLOR,
            rect: TEXT_RECT,
            horizontal_align: HorizontalAlign::Left,
            vertical_align: VerticalAlign::Top,
            wrap: false,
            max_width: None,
            line_spacing: 1.0,
            clip_rect: None,
            rich_text,
            font_family: None,
        }
    }

    fn font_library() -> FontLibrary {
        let mut fonts = FontLibrary::new();
        assert!(fonts.load_bundled_font());
        fonts
    }

    fn capture_path_quads(
        fonts: &mut FontLibrary,
        cache: &mut SwashCache,
        atlas: &mut GlyphAtlas,
        item: &TextOverlayItem,
    ) -> Vec<TexturedQuad> {
        fonts.sync_active_family();
        text_item_quads(fonts, cache, atlas, item, 1.0)
    }

    fn surface_path_quads(
        fonts: &mut FontLibrary,
        cache: &mut SwashCache,
        atlas: &mut GlyphAtlas,
        item: &TextOverlayItem,
    ) -> Vec<TexturedQuad> {
        Renderer::build_text_batches(fonts, cache, atlas, SIZE, 1.0, std::slice::from_ref(item))
            .into_iter()
            .flat_map(|(_, quads)| quads)
            .collect()
    }

    fn extents(quads: &[TexturedQuad]) -> (f32, f32, f32, f32) {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for quad in quads {
            min_x = min_x.min(quad.x);
            min_y = min_y.min(quad.y);
            max_x = max_x.max(quad.x + quad.width);
            max_y = max_y.max(quad.y + quad.height);
        }
        (min_x, min_y, max_x, max_y)
    }

    #[test]
    fn surface_rich_text_batches_use_the_rich_layout_path() {
        let mut fonts = font_library();
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(256, 256);
        let item = rich_item(true);
        let rich = surface_path_quads(&mut fonts, &mut cache, &mut atlas, &item);
        let plain = surface_path_quads(&mut fonts, &mut cache, &mut atlas, &rich_item(false));
        assert!(!rich.is_empty() && !plain.is_empty());
        assert!(
            rich.iter().any(|quad| quad.color == GREEN),
            "surface rich_text batches must keep the green span color; colors={:?}",
            rich.iter().map(|quad| quad.color).collect::<Vec<_>>()
        );
        assert!(
            !plain.iter().any(|quad| quad.color == GREEN),
            "plain markup must not invent green span color"
        );
        let right_edge = |quads: &[TexturedQuad]| {
            quads
                .iter()
                .map(|quad| quad.x + quad.width)
                .fold(0.0, f32::max)
        };
        assert!(
            right_edge(&rich) < right_edge(&plain),
            "surface rich_text batches must omit markup glyph extents; rich={} plain={}",
            right_edge(&rich),
            right_edge(&plain)
        );
    }

    #[test]
    fn capture_and_surface_rich_text_paths_agree_on_glyph_extents() {
        let mut fonts = font_library();
        let mut cache = SwashCache::new();
        let mut atlas = GlyphAtlas::new(256, 256);
        let item = rich_item(true);
        let capture = capture_path_quads(&mut fonts, &mut cache, &mut atlas, &item);
        let surface = surface_path_quads(&mut fonts, &mut cache, &mut atlas, &item);
        assert!(
            !capture.is_empty(),
            "the bold+color fixture must shape glyphs in both paths"
        );
        assert_eq!(
            capture.len(),
            surface.len(),
            "the capture and surface paths must shape the same glyph count"
        );
        for (index, (capture_quad, surface_quad)) in capture.iter().zip(&surface).enumerate() {
            assert!(
                (capture_quad.x - surface_quad.x).abs() < 1e-3
                    && (capture_quad.y - surface_quad.y).abs() < 1e-3
                    && (capture_quad.width - surface_quad.width).abs() < 1e-3
                    && (capture_quad.height - surface_quad.height).abs() < 1e-3,
                "glyph {index} extents disagree; capture={capture_quad:?} surface={surface_quad:?}"
            );
        }
        let capture_extents = extents(&capture);
        let surface_extents = extents(&surface);
        let edges = [
            (capture_extents.0, surface_extents.0),
            (capture_extents.1, surface_extents.1),
            (capture_extents.2, surface_extents.2),
            (capture_extents.3, surface_extents.3),
        ];
        for (index, (capture_edge, surface_edge)) in edges.into_iter().enumerate() {
            assert!(
                (capture_edge - surface_edge).abs() < 1e-3,
                "ink edge {index} disagrees; capture={capture_extents:?} surface={surface_extents:?}"
            );
        }
        assert!(
            surface.iter().any(|quad| quad.color == GREEN),
            "the surface path must keep the colored span of the bold+color fixture"
        );
        assert!(
            capture.iter().any(|quad| quad.color == GREEN),
            "the capture path must keep the colored span of the bold+color fixture; colors={:?}",
            capture.iter().map(|quad| quad.color).collect::<Vec<_>>()
        );
    }
}
