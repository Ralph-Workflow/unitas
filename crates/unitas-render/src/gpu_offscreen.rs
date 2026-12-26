use super::{
    CanvasUiItem, FramePasses, OFFSCREEN_FORMAT, OffscreenCameraPass, OffscreenTarget, PostChain,
    RenderError, RenderGraph, Renderer, Rgba8, Sprite, TextOverlayItem, clear_action,
    material_draw_items, post, viewport_scissor_rect,
};

struct UiOverlays<'a> {
    overlay: &'a [TextOverlayItem],
    canvas: &'a [CanvasUiItem],
}

impl Renderer {
    pub fn render_offscreen_cameras_frame_rgba(
        &self,
        passes: &[OffscreenCameraPass<'_>],
        size: (u32, u32),
        overlay: &[TextOverlayItem],
        canvas: &[CanvasUiItem],
    ) -> Result<Rgba8, RenderError> {
        let (width, height) = size;
        if width == 0 || height == 0 || passes.is_empty() {
            return Ok(Rgba8::new(width, height));
        }
        let shadows_enabled = self.prepare_shadow_map(
            width.max(height),
            &passes[0].scene.camera,
            passes[0].scene.view,
            passes[0].scene.light,
        );
        let sprites = self.sprites();
        let settings = self.effective_post_settings(passes[0].post);
        let target = self.create_offscreen_target(
            width,
            height,
            passes[0].scene.background,
            settings.enabled,
        )?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen-multi-camera"),
            });
        let ui = UiOverlays { overlay, canvas };
        if passes.len() == 1 {
            self.encode_single_camera_frame(
                &mut encoder,
                &target,
                &passes[0],
                &sprites,
                shadows_enabled,
                ui,
            )?;
        } else {
            self.encode_multi_camera_frame(&target, passes, &sprites, shadows_enabled, ui)?;
        }
        self.read_offscreen_frame(encoder, &target, width, height)
    }

    /// The single camera keeps the direct route: the scene renders into the
    /// target and the post chain runs on it.
    fn encode_single_camera_frame(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        camera_pass: &OffscreenCameraPass<'_>,
        sprites: &[Sprite],
        shadows_enabled: bool,
        ui: UiOverlays<'_>,
    ) -> Result<(), RenderError> {
        let settings = self.effective_post_settings(camera_pass.post);
        let has_ui = !ui.overlay.is_empty() || !ui.canvas.is_empty();
        let graph = RenderGraph::offscreen(has_ui, shadows_enabled)
            .with_sprites(!sprites.is_empty())
            .with_post(PostChain::for_settings(&settings));
        let items = material_draw_items(camera_pass.instances);
        let (prepared, prepared_sprites) = self.prepare_draw_items(
            &items,
            sprites,
            camera_pass.scene.camera,
            camera_pass.scene.view,
            camera_pass.scene.light,
        )?;
        let frame_passes = FramePasses {
            graph: &graph,
            items: &items,
            prepared: &prepared,
            prepared_sprites: &prepared_sprites,
            view: camera_pass.scene.view,
            overlay: ui.overlay,
            canvas: ui.canvas,
            post_enabled: settings.enabled,
            clear: clear_action(camera_pass.scene.camera.clear_flags),
            scissor: viewport_scissor_rect(camera_pass.scene.camera.viewport_rect, target.size),
        };
        self.encode_offscreen_passes(encoder, target, &frame_passes);
        if settings.enabled {
            self.encode_offscreen_post(encoder, &graph, target, ui.canvas, ui.overlay, settings)?;
        }
        Ok(())
    }

    /// Every camera renders into its own intermediate, its own post chain runs
    /// on it and a composite blit writes its viewport region into the shared
    /// target. The overlay and the canvas draw after the composite of the last
    /// camera only.
    ///
    /// Known limit: the post chain of a camera applies to its full
    /// intermediate, so the region outside the viewport of a sub-viewport
    /// camera counts as background. Full viewport cameras are exact; upgrade
    /// when viewport region post semantics are needed.
    fn encode_multi_camera_frame(
        &self,
        target: &OffscreenTarget,
        passes: &[OffscreenCameraPass<'_>],
        sprites: &[Sprite],
        shadows_enabled: bool,
        ui: UiOverlays<'_>,
    ) -> Result<(), RenderError> {
        let last_index = passes.len() - 1;
        for (index, camera_pass) in passes.iter().enumerate() {
            let is_last = index == last_index;
            // Every camera submits its own commands: the post parameters of the
            // chain live in one uniform buffer, so the commands of a camera
            // must reach the queue before the next camera writes its values.
            let mut encoder = self
                .device
                .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                    label: Some("offscreen-camera"),
                });
            if index == 0 {
                self.clear_offscreen_target(
                    &mut encoder,
                    target,
                    passes[0].scene.background,
                    passes[0].scene.camera.clear_flags,
                );
            }
            let pass_overlay = if is_last { ui.overlay } else { &[] };
            let pass_canvas = if is_last { ui.canvas } else { &[] };
            let has_ui = !pass_overlay.is_empty() || !pass_canvas.is_empty();
            let settings = self.effective_post_settings(camera_pass.post);
            let graph = RenderGraph::offscreen(has_ui, shadows_enabled)
                .with_sprites(!sprites.is_empty())
                .with_post(PostChain::for_settings(&settings));
            let items = material_draw_items(camera_pass.instances);
            let (prepared, prepared_sprites) = self.prepare_draw_items(
                &items,
                sprites,
                camera_pass.scene.camera,
                camera_pass.scene.view,
                camera_pass.scene.light,
            )?;
            let scissor =
                viewport_scissor_rect(camera_pass.scene.camera.viewport_rect, target.size);
            let camera_target = self.camera_target(
                index,
                target.size,
                camera_pass.scene.background,
                settings.enabled,
            )?;
            let frame_passes = FramePasses {
                graph: &graph,
                items: &items,
                prepared: &prepared,
                prepared_sprites: &prepared_sprites,
                view: camera_pass.scene.view,
                overlay: pass_overlay,
                canvas: pass_canvas,
                // The overlay and the canvas draw into the shared target after
                // the composite, never into the intermediate of the camera.
                post_enabled: true,
                clear: clear_action(camera_pass.scene.camera.clear_flags),
                scissor,
            };
            self.encode_offscreen_passes(&mut encoder, &camera_target, &frame_passes);
            if settings.enabled {
                // The chain of the camera writes its own region of the shared
                // target, so no camera sees the pixels of another one.
                self.encode_post_chain(
                    &mut encoder,
                    graph.post_passes(),
                    post::PostChainTarget {
                        // The resolved image of the camera, never the
                        // multisampled texture the scene rendered into.
                        source: &camera_target.color_view,
                        output: &target.color_view,
                        output_format: OFFSCREEN_FORMAT,
                        size: target.size,
                        scissor: Some(scissor),
                    },
                    settings,
                )?;
            } else {
                // The camera renders without its own post chain, so its
                // intermediate keeps the format of the shared target and the
                // composite copies the pixels unchanged.
                let source = camera_target
                    .resolve_view
                    .as_ref()
                    .unwrap_or(&camera_target.scene_view);
                self.encode_camera_composite(
                    &mut encoder,
                    source,
                    &target.color_view,
                    OFFSCREEN_FORMAT,
                    scissor,
                )?;
            }
            if is_last {
                self.draw_canvas_items(
                    &mut encoder,
                    &target.color_view,
                    OFFSCREEN_FORMAT,
                    target.size,
                    ui.canvas,
                );
                self.draw_text_overlay(
                    &mut encoder,
                    &target.color_view,
                    OFFSCREEN_FORMAT,
                    target.size,
                    1.0,
                    ui.overlay,
                );
            }
            self.queue.submit(Some(encoder.finish()));
        }
        Ok(())
    }
}
