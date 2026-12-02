use super::{
    Arc, CanvasUiItem, GlyphResources, ImageTarget, MAX_CACHED_RESOURCES, Ordering, Renderer,
    Rgba8, TextFrame, TextOverlayItem, TextPipeline, TextState, UiTextureSource, lock,
    resolve_ui_clip_rect, rgba8_image_key, rgba8_key, ui_batch_quad, ui_draw_runs, ui_frame_rect,
    ui_rect_bounds,
};

impl Renderer {
    pub(super) fn draw_canvas_items(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        canvas: &[CanvasUiItem],
    ) {
        if size.0 == 0 || size.1 == 0 {
            return;
        }
        for run in ui_draw_runs(canvas) {
            let items = &canvas[run.start..run.end];
            match run.source {
                UiTextureSource::Atlas => self.draw_ui_text_run(encoder, view, format, size, items),
                UiTextureSource::Solid => {
                    self.draw_ui_rect_run(encoder, view, format, size, items, None);
                }
                UiTextureSource::Sprite(image) => {
                    self.draw_ui_rect_run(encoder, view, format, size, items, Some(image));
                }
            }
        }
    }

    pub(super) fn draw_ui_rect_run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        items: &[CanvasUiItem],
        sprite: Option<&Rgba8>,
    ) {
        let Some(CanvasUiItem::Rect(first)) = items.first() else {
            return;
        };
        let clip = resolve_ui_clip_rect(size.0, size.1, first.clip_rect);
        if clip.width <= 0.0 || clip.height <= 0.0 {
            return;
        }
        if items.len() == 1 {
            if ui_rect_bounds(first.rect, size.0, size.1).is_none() {
                return;
            }
            self.draw_ui_rects(encoder, view, format, size, std::slice::from_ref(first));
            self.ui_draw_calls.fetch_add(1, Ordering::Relaxed);
            return;
        }
        let mut quads = Vec::with_capacity(items.len());
        for item in items {
            let CanvasUiItem::Rect(rect) = item else {
                continue;
            };
            let Some(bounds) = ui_rect_bounds(rect.rect, size.0, size.1) else {
                continue;
            };
            quads.push(ui_batch_quad(rect, bounds));
        }
        if quads.is_empty() {
            return;
        }
        let mut text = lock(&self.text);
        let target = self.solid_ui_target(&mut text, format);
        let mut frame = TextFrame {
            encoder,
            view,
            frame: ui_frame_rect(size),
            clip,
        };
        match sprite {
            Some(image) => {
                let resources = self.cached_ui_image(&target.pipeline, image);
                target
                    .pipeline
                    .draw(&self.device, &self.queue, &resources, &mut frame, &quads);
            }
            None => {
                let Some(resources) = &target.resources else {
                    return;
                };
                target
                    .pipeline
                    .draw(&self.device, &self.queue, resources, &mut frame, &quads);
            }
        }
        self.ui_draw_calls.fetch_add(1, Ordering::Relaxed);
    }

    pub(super) fn cached_ui_image(&self, pipeline: &TextPipeline, image: &Rgba8) -> GlyphResources {
        let key = rgba8_key(image);
        let mut cache = lock(&self.cache);
        if let Some(cached) = cache.ui_textures.get(&key) {
            return cached.clone();
        }
        if cache.ui_textures.len() >= MAX_CACHED_RESOURCES {
            cache.ui_textures.clear();
        }
        let resources = pipeline.upload_image(&self.device, &self.queue, image);
        cache.ui_textures.insert(key, resources.clone());
        cache.ui_texture_uploads += 1;
        resources
    }

    pub(super) fn retained_ui_sprite(
        &self,
        text: &mut TextState,
        format: wgpu::TextureFormat,
        image: &Rgba8,
    ) -> Arc<GlyphResources> {
        let key = rgba8_image_key(image);
        if let Some(cached) = text.ui_sprite_resources.get(&key) {
            return Arc::clone(cached);
        }
        let uploaded = {
            let target = self.solid_ui_target(text, format);
            target
                .pipeline
                .upload_image(&self.device, &self.queue, image)
        };
        let resources = Arc::new(uploaded);
        if text.ui_sprite_resources.len() >= MAX_CACHED_RESOURCES {
            text.ui_sprite_resources.clear();
        }
        text.ui_sprite_resources.insert(key, Arc::clone(&resources));
        text.ui_sprite_uploads += 1;
        resources
    }

    pub(super) fn draw_ui_text_run(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        items: &[CanvasUiItem],
    ) {
        if let [CanvasUiItem::Text(text)] = items {
            self.draw_text_overlay(encoder, view, format, size, 1.0, std::slice::from_ref(text));
            self.count_ui_text_draw(text);
            return;
        }
        let mut texts: Vec<TextOverlayItem> = Vec::with_capacity(items.len());
        for item in items {
            let CanvasUiItem::Text(text) = item else {
                continue;
            };
            texts.push(text.clone());
        }
        if texts.is_empty() {
            return;
        }
        let drawn = texts
            .iter()
            .any(|text| !text.text.is_empty() && text.size_px > 0.0);
        self.draw_text_overlay(encoder, view, format, size, 1.0, &texts);
        if drawn {
            self.ui_draw_calls.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn count_ui_text_draw(&self, text: &TextOverlayItem) {
        if !text.text.is_empty() && text.size_px > 0.0 {
            self.ui_draw_calls.fetch_add(1, Ordering::Relaxed);
        }
    }

    pub(super) fn solid_ui_target<'a>(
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
}
