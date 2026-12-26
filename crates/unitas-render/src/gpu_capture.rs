use super::{
    COPY_ROW_ALIGNMENT, CanvasRect, CanvasUiItem, DrawItem, ID_FORMAT, OFFSCREEN_FORMAT,
    PreparedDraw, PreparedSprite, RenderError, RenderScene, Renderer, TextOverlayItem, TextState,
    align_up, background_color, capture_draw_items, lock, opaque_order, resolve_ui_clip_rect,
    text_item_quads, transparent_order, ui_rect_bounds,
};
use crate::camera::Camera;
use crate::capture::{CaptureFrame, CaptureInstance, CaptureObject, ScreenBounds};
use crate::glyphs::Rect;
use crate::image::Rgba8;
use crate::math::Mat4;
use crate::model::DirectionalLight;
use crate::render_graph::{RenderGraph, RenderPassKind};

#[derive(Debug, Clone)]
pub struct CaptureUiOverlay<'a> {
    pub items: &'a [CanvasUiItem],
    pub first_ui_id: u32,
}

impl<'a> CaptureUiOverlay<'a> {
    pub fn new(items: &'a [CanvasUiItem], first_ui_id: u32) -> Self {
        Self { items, first_ui_id }
    }

    pub fn empty() -> Self {
        Self {
            items: &[],
            first_ui_id: 0,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    fn ui_element_bounds(&self, width: u32, height: u32) -> Vec<Option<(u32, u32, u32, u32)>> {
        self.items
            .iter()
            .map(|item| match item {
                CanvasUiItem::Rect(rect) => {
                    ui_element_pixel_bounds(rect.rect, width, height, rect.clip_rect)
                }
                CanvasUiItem::Text(text) => {
                    ui_element_pixel_bounds(text.rect, width, height, text.clip_rect)
                }
            })
            .collect()
    }
}

fn ui_element_pixel_bounds(
    rect: [f32; 4],
    width: u32,
    height: u32,
    clip_rect: Option<[f32; 4]>,
) -> Option<(u32, u32, u32, u32)> {
    let x0 = rect[0].floor().max(0.0);
    let y0 = rect[1].floor().max(0.0);
    let x1 = (rect[0] + rect[2]).ceil().max(0.0).min(width as f32);
    let y1 = (rect[1] + rect[3]).ceil().max(0.0).min(height as f32);
    if x1 <= x0 || y1 <= y0 {
        return None;
    }
    let (mut x0, mut y0, mut x1, mut y1) = (x0 as u32, y0 as u32, x1 as u32, y1 as u32);
    if let Some(clip) = clip_rect {
        let cx0 = clip[0].floor().max(0.0);
        let cy0 = clip[1].floor().max(0.0);
        let cx1 = (clip[0] + clip[2]).ceil().max(0.0).min(width as f32);
        let cy1 = (clip[1] + clip[3]).ceil().max(0.0).min(height as f32);
        x0 = x0.max(cx0 as u32);
        y0 = y0.max(cy0 as u32);
        x1 = x1.min(cx1 as u32);
        y1 = y1.min(cy1 as u32);
        if x1 <= x0 || y1 <= y0 {
            return None;
        }
    }
    Some((x0, y0, x1, y1))
}

#[derive(Default)]
pub(super) struct CaptureUiState {
    layout: Option<wgpu::BindGroupLayout>,
    pipeline: Option<wgpu::RenderPipeline>,
    white: Option<UiIdResources>,
    atlas: Option<(usize, UiIdResources)>,
}

#[derive(Debug, Clone)]
struct UiIdResources {
    bind_group: wgpu::BindGroup,
    uniform: wgpu::Buffer,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct UiIdQuad {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
    uv: [f32; 4],
    color: [f32; 4],
    object_id: u32,
}

const UI_ID_SHADER_SOURCE: &str = r"
struct FrameUniform {
    resolution: vec2<f32>,
    _pad: vec2<f32>,
};
@group(0) @binding(0) var source_tex: texture_2d<f32>;
@group(0) @binding(1) var source_sampler: sampler;
@group(0) @binding(2) var<uniform> frame: FrameUniform;
struct UiIdVertexOut {
    @builtin(position) clip_position: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) object_id: u32,
};
@vertex
fn vs_main(
    @location(0) position: vec2<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
    @location(3) object_id: f32,
) -> UiIdVertexOut {
    var out: UiIdVertexOut;
    let ndc_x = position.x / frame.resolution.x * 2.0 - 1.0;
    let ndc_y = 1.0 - position.y / frame.resolution.y * 2.0;
    out.clip_position = vec4<f32>(ndc_x, ndc_y, 0.0, 1.0);
    out.uv = uv;
    out.color = color;
    out.object_id = u32(round(object_id));
    return out;
}
struct UiIdFragmentOut {
    @location(0) color: vec4<f32>,
    @location(1) @interpolate(flat) id: u32,
};
@fragment
fn fs_main(fs_in: UiIdVertexOut) -> UiIdFragmentOut {
    let texel = textureSample(source_tex, source_sampler, fs_in.uv);
    let alpha = texel.a * fs_in.color.a;
    var out: UiIdFragmentOut;
    out.color = vec4<f32>(fs_in.color.rgb * texel.rgb * alpha, alpha);
    out.id = fs_in.object_id;
    return out;
}
";

const UI_ID_VERTEX_FLOATS: usize = 9;

struct CaptureTargets<'a> {
    graph: RenderGraph,
    items: Vec<DrawItem<'a>>,
    prepared: Vec<PreparedDraw>,
    prepared_sprites: Vec<PreparedSprite>,
    color_texture: wgpu::Texture,
    id_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    id_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    color_readback: wgpu::Buffer,
    id_readback: wgpu::Buffer,
    bytes_per_row: u64,
    width: u32,
    height: u32,
    background: [f32; 3],
    view: Mat4,
    ui: CaptureUiOverlay<'a>,
}
impl Renderer {
    fn prepare_capture_targets<'a>(
        &self,
        instances: &[CaptureInstance<'a>],
        scene: RenderScene<'_>,
        width: u32,
        height: u32,
        ui: CaptureUiOverlay<'a>,
    ) -> Result<CaptureTargets<'a>, RenderError> {
        let shadows_enabled =
            self.prepare_shadow_map(width.max(height), scene.camera, scene.view, scene.light);
        let sprites = self.sprites();
        let graph = RenderGraph::capture(shadows_enabled)
            .with_sprites(!sprites.is_empty())
            .with_ui(!ui.is_empty());
        let color_texture =
            self.create_capture_texture("capture-color", width, height, OFFSCREEN_FORMAT);
        let id_texture = self.create_capture_texture("capture-ids", width, height, ID_FORMAT);
        let depth_texture = self.create_depth_texture(width, height);
        let color_view = color_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let id_view = id_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let depth_view = depth_texture.create_view(&wgpu::TextureViewDescriptor::default());
        let items = capture_draw_items(instances);
        let (prepared, prepared_sprites) =
            self.prepare_draw_items(&items, &sprites, scene.camera, scene.view, scene.light)?;
        let bytes_per_row = align_up(u64::from(width) * 4, COPY_ROW_ALIGNMENT);
        let color_readback = create_readback_buffer(
            &self.device,
            "capture-color-readback",
            bytes_per_row,
            height,
        );
        let id_readback =
            create_readback_buffer(&self.device, "capture-id-readback", bytes_per_row, height);
        Ok(CaptureTargets {
            graph,
            items,
            prepared,
            prepared_sprites,
            color_texture,
            id_texture,
            color_view,
            id_view,
            depth_view,
            color_readback,
            id_readback,
            bytes_per_row,
            width,
            height,
            background: scene.background,
            view: scene.view,
            ui,
        })
    }
    pub fn render_offscreen_with_ids(
        &self,
        instances: &[CaptureInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
        size: (u32, u32),
    ) -> Result<CaptureFrame, RenderError> {
        self.render_offscreen_with_ids_and_ui(
            instances,
            RenderScene {
                camera,
                view,
                light,
                background,
            },
            size,
            CaptureUiOverlay::empty(),
        )
    }

    pub fn render_offscreen_with_ids_and_ui(
        &self,
        instances: &[CaptureInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        ui: CaptureUiOverlay<'_>,
    ) -> Result<CaptureFrame, RenderError> {
        let (width, height) = size;
        if width == 0 || height == 0 {
            return Ok(CaptureFrame {
                image: Rgba8::new(width, height),
                id_map: Vec::new(),
                objects: Vec::new(),
            });
        }
        let targets = self.prepare_capture_targets(instances, scene, width, height, ui)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("capture"),
            });
        self.encode_capture_passes(&mut encoder, &targets);
        self.queue.submit(Some(encoder.finish()));
        let color_data = self.read_buffer(&targets.color_readback)?;
        let id_data = self.read_buffer(&targets.id_readback)?;
        Ok(capture_frame_from_readback(
            &targets,
            &color_data,
            &id_data,
            instances,
        ))
    }
    fn create_capture_texture(
        &self,
        label: &'static str,
        width: u32,
        height: u32,
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        })
    }
    fn encode_capture_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &CaptureTargets<'_>,
    ) {
        for graph_pass in targets.graph.passes() {
            match graph_pass.kind {
                RenderPassKind::Shadow => {
                    self.encode_shadow_pass(encoder, &targets.items, &targets.prepared);
                }
                RenderPassKind::Opaque => {
                    self.encode_capture_opaque(encoder, targets);
                }
                RenderPassKind::Transparent => {
                    self.encode_capture_transparent(encoder, targets);
                }
                RenderPassKind::Sprites => {
                    self.encode_sprite_pass(
                        encoder,
                        &[&targets.color_view, &targets.id_view],
                        &targets.depth_view,
                        &targets.prepared_sprites,
                        &self.capture_pipelines.sprite,
                        targets.items.len(),
                    );
                }
                RenderPassKind::UiOverlay => {
                    self.encode_capture_ui_overlay(encoder, targets);
                }
                RenderPassKind::CaptureIds => {
                    self.encode_capture_readback(encoder, targets);
                }
            }
        }
    }

    fn encode_capture_ui_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &CaptureTargets<'_>,
    ) {
        let ui = &targets.ui;
        let size = (targets.width, targets.height);
        for (index, item) in ui.items.iter().enumerate() {
            let id = ui.first_ui_id + index as u32;
            match item {
                CanvasUiItem::Rect(rect) => {
                    let Some(bounds) = ui_rect_bounds(rect.rect, size.0, size.1) else {
                        continue;
                    };
                    let clip = resolve_ui_clip_rect(size.0, size.1, rect.clip_rect);
                    let quad = ui_capture_quad(rect, bounds, id);
                    let resources = match rect.sprite.as_ref() {
                        Some(sprite) if sprite.width > 0 && sprite.height > 0 => {
                            self.ui_id_resources(sprite)
                        }
                        _ => self.ui_id_white_resources(),
                    };
                    self.draw_ui_id_quads(encoder, targets, clip, &resources, &[quad]);
                }
                CanvasUiItem::Text(text) => {
                    let clip = resolve_ui_clip_rect(size.0, size.1, text.clip_rect);
                    let quads = self.capture_text_quads(text, id);
                    if quads.is_empty() {
                        continue;
                    }
                    let resources = self.ui_id_atlas_resources();
                    self.draw_ui_id_quads(encoder, targets, clip, &resources, &quads);
                }
            }
        }
    }

    fn capture_text_quads(&self, item: &TextOverlayItem, object_id: u32) -> Vec<UiIdQuad> {
        if item.text.is_empty() || item.size_px <= 0.0 {
            return Vec::new();
        }
        let mut text = lock(&self.text);
        let TextState {
            fonts,
            cache,
            atlas,
            ..
        } = &mut *text;
        // A project font can activate after the renderer builds its text
        // state; adopt it before shaping this capture.
        fonts.sync_active_family();
        text_item_quads(fonts, cache, atlas, item, 1.0)
            .into_iter()
            .map(|quad| UiIdQuad {
                x: quad.x,
                y: quad.y,
                width: quad.width,
                height: quad.height,
                uv: quad.uv,
                color: quad.color,
                object_id,
            })
            .collect()
    }

    fn ui_id_pipeline(&self) -> wgpu::RenderPipeline {
        let mut state = lock(&self.capture_ui_state);
        if let Some(pipeline) = state.pipeline.clone() {
            return pipeline;
        }
        let layout = state
            .layout
            .get_or_insert_with(|| create_ui_id_bind_group_layout(&self.device))
            .clone();
        let pipeline = create_ui_id_pipeline(&self.device, &layout, OFFSCREEN_FORMAT, ID_FORMAT);
        state.pipeline = Some(pipeline.clone());
        pipeline
    }

    fn ui_id_resources(&self, image: &Rgba8) -> UiIdResources {
        let layout = {
            let mut state = lock(&self.capture_ui_state);
            state
                .layout
                .get_or_insert_with(|| create_ui_id_bind_group_layout(&self.device))
                .clone()
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("capture-ui-id-image"),
            size: wgpu::Extent3d {
                width: image.width.max(1),
                height: image.height.max(1),
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Unorm,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &image.pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(image.width * 4),
                rows_per_image: Some(image.height),
            },
            wgpu::Extent3d {
                width: image.width.max(1),
                height: image.height.max(1),
                depth_or_array_layers: 1,
            },
        );
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let uniform = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture-ui-id-uniform"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let sampler = self.device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("capture-ui-id-sampler"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..wgpu::SamplerDescriptor::default()
        });
        let bind_group = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("capture-ui-id-bind"),
            layout: &layout,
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
                    resource: uniform.as_entire_binding(),
                },
            ],
        });
        UiIdResources {
            bind_group,
            uniform,
        }
    }

    fn ui_id_white_resources(&self) -> UiIdResources {
        let cached = lock(&self.capture_ui_state).white.clone();
        if let Some(resources) = cached {
            return resources;
        }
        let white = Rgba8 {
            width: 1,
            height: 1,
            pixels: vec![255, 255, 255, 255],
        };
        let resources = self.ui_id_resources(&white);
        lock(&self.capture_ui_state).white = Some(resources.clone());
        resources
    }

    fn ui_id_atlas_resources(&self) -> UiIdResources {
        let (region_count, image) = {
            let text = lock(&self.text);
            (text.atlas.region_count(), text.atlas.image.clone())
        };
        let cached = lock(&self.capture_ui_state).atlas.clone();
        if let Some((count, resources)) = cached
            && count == region_count
        {
            return resources;
        }
        let resources = self.ui_id_resources(&image);
        lock(&self.capture_ui_state).atlas = Some((region_count, resources.clone()));
        resources
    }

    fn draw_ui_id_quads(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &CaptureTargets<'_>,
        clip: Rect,
        resources: &UiIdResources,
        quads: &[UiIdQuad],
    ) {
        let size = (targets.width, targets.height);
        if quads.is_empty() || size.0 == 0 || size.1 == 0 {
            return;
        }
        let frame_w = f64::from(size.0);
        let frame_h = f64::from(size.1);
        self.queue.write_buffer(
            &resources.uniform,
            0,
            bytemuck::cast_slice(&[size.0 as f32, size.1 as f32]),
        );
        let (vertices, indices) = ui_id_geometry(quads);
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture-ui-id-vertices"),
            size: (vertices.len().max(1) * 4) as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !vertices.is_empty() {
            self.queue
                .write_buffer(&vertex_buffer, 0, bytemuck::cast_slice(&vertices));
        }
        let index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("capture-ui-id-indices"),
            size: (indices.len().max(1) * 4) as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        if !indices.is_empty() {
            self.queue
                .write_buffer(&index_buffer, 0, bytemuck::cast_slice(&indices));
        }
        let Some((scissor_x, scissor_y, scissor_w, scissor_h)) =
            ui_id_scissor(&clip, frame_w, frame_h)
        else {
            return;
        };
        let pipeline = self.ui_id_pipeline();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("capture-ui-overlay"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                }),
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.id_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                }),
            ],
            depth_stencil_attachment: None,
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_pipeline(&pipeline);
        pass.set_bind_group(0, &resources.bind_group, &[]);
        pass.set_scissor_rect(scissor_x, scissor_y, scissor_w, scissor_h);
        if !indices.is_empty() {
            pass.set_vertex_buffer(0, vertex_buffer.slice(..));
            pass.set_index_buffer(index_buffer.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..indices.len() as u32, 0, 0..1);
        }
    }
    fn encode_capture_opaque(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &CaptureTargets<'_>,
    ) {
        let sky = self.skybox_settings().enabled;
        if sky {
            self.encode_capture_sky(encoder, targets);
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("capture-opaque"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: if sky {
                            wgpu::LoadOp::Load
                        } else {
                            wgpu::LoadOp::Clear(background_color(targets.background))
                        },
                        store: wgpu::StoreOp::Store,
                    },
                }),
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.id_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                }),
            ],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: if sky {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(1.0)
                    },
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        self.draw_pass_indices(
            &mut pass,
            &self.capture_pipelines,
            &targets.items,
            &targets.prepared,
            &opaque_order(&targets.items),
        );
    }
    fn encode_capture_sky(&self, encoder: &mut wgpu::CommandEncoder, targets: &CaptureTargets<'_>) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("capture-sky"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &targets.color_view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(background_color(targets.background)),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth_view,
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
        self.draw_skybox_background(&mut pass, OFFSCREEN_FORMAT);
    }
    fn encode_capture_transparent(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &CaptureTargets<'_>,
    ) {
        let indices = transparent_order(&targets.items, targets.view);
        if indices.is_empty() {
            return;
        }
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("capture-transparent"),
            color_attachments: &[
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.color_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                }),
                Some(wgpu::RenderPassColorAttachment {
                    view: &targets.id_view,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                }),
            ],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &targets.depth_view,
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
        self.draw_pass_indices(
            &mut pass,
            &self.capture_pipelines,
            &targets.items,
            &targets.prepared,
            &indices,
        );
    }
    fn encode_capture_readback(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        targets: &CaptureTargets<'_>,
    ) {
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &targets.color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &targets.color_readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(targets.bytes_per_row as u32),
                    rows_per_image: Some(targets.height),
                },
            },
            wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
        );
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &targets.id_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &targets.id_readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(targets.bytes_per_row as u32),
                    rows_per_image: Some(targets.height),
                },
            },
            wgpu::Extent3d {
                width: targets.width,
                height: targets.height,
                depth_or_array_layers: 1,
            },
        );
    }
}

fn create_ui_id_bind_group_layout(device: &wgpu::Device) -> wgpu::BindGroupLayout {
    device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
        label: Some("capture-ui-id"),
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
                visibility: wgpu::ShaderStages::VERTEX,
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

fn create_ui_id_pipeline(
    device: &wgpu::Device,
    bind_group_layout: &wgpu::BindGroupLayout,
    color_format: wgpu::TextureFormat,
    id_format: wgpu::TextureFormat,
) -> wgpu::RenderPipeline {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("capture-ui-id"),
        source: wgpu::ShaderSource::Wgsl(UI_ID_SHADER_SOURCE.into()),
    });
    let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("capture-ui-id"),
        bind_group_layouts: &[Some(bind_group_layout)],
        immediate_size: 0,
    });
    let vertex_layout = wgpu::VertexBufferLayout {
        array_stride: (UI_ID_VERTEX_FLOATS * 4) as u64,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &[
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 0,
                shader_location: 0,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x2,
                offset: 8,
                shader_location: 1,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32x4,
                offset: 16,
                shader_location: 2,
            },
            wgpu::VertexAttribute {
                format: wgpu::VertexFormat::Float32,
                offset: 32,
                shader_location: 3,
            },
        ],
    };
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("capture-ui-id"),
        layout: Some(&pipeline_layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            buffers: &[Some(vertex_layout)],
        },
        primitive: wgpu::PrimitiveState::default(),
        depth_stencil: None,
        multisample: wgpu::MultisampleState::default(),
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            compilation_options: wgpu::PipelineCompilationOptions::default(),
            targets: &[
                Some(wgpu::ColorTargetState {
                    format: color_format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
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
                }),
                Some(wgpu::ColorTargetState {
                    format: id_format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::ALL,
                }),
            ],
        }),
        multiview_mask: None,
        cache: None,
    })
}

fn ui_capture_quad(rect: &CanvasRect, bounds: (u32, u32, u32, u32), object_id: u32) -> UiIdQuad {
    let uv = if rect.sprite.is_some() {
        rect.uv_rect
    } else {
        [0.0, 0.0, 1.0, 1.0]
    };
    UiIdQuad {
        x: bounds.0 as f32,
        y: bounds.1 as f32,
        width: (bounds.2 - bounds.0) as f32,
        height: (bounds.3 - bounds.1) as f32,
        uv,
        color: rect.color,
        object_id,
    }
}

fn ui_id_geometry(quads: &[UiIdQuad]) -> (Vec<f32>, Vec<u32>) {
    let mut vertices = Vec::with_capacity(quads.len() * 4 * UI_ID_VERTEX_FLOATS);
    let mut indices = Vec::with_capacity(quads.len() * 6);
    for (quad_index, quad) in quads.iter().enumerate() {
        let base = (quad_index * 4) as u32;
        let corners = [
            (quad.x, quad.y, quad.uv[0], quad.uv[1]),
            (quad.x + quad.width, quad.y, quad.uv[2], quad.uv[1]),
            (
                quad.x + quad.width,
                quad.y + quad.height,
                quad.uv[2],
                quad.uv[3],
            ),
            (quad.x, quad.y + quad.height, quad.uv[0], quad.uv[3]),
        ];
        for (x, y, u, v) in corners {
            vertices.extend_from_slice(&[x, y, u, v]);
            vertices.extend_from_slice(&quad.color);
            vertices.push(quad.object_id as f32);
        }
        indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
    }
    (vertices, indices)
}

fn ui_id_scissor(clip: &Rect, frame_w: f64, frame_h: f64) -> Option<(u32, u32, u32, u32)> {
    let scissor_x = clip.x.max(0.0).min(frame_w as f32) as u32;
    let scissor_y = clip.y.max(0.0).min(frame_h as f32) as u32;
    let scissor_w = (clip.x + clip.width)
        .max(0.0)
        .min(frame_w as f32)
        .max(scissor_x as f32) as u32
        - scissor_x;
    let scissor_h = (clip.y + clip.height)
        .max(0.0)
        .min(frame_h as f32)
        .max(scissor_y as f32) as u32
        - scissor_y;
    if scissor_w == 0 || scissor_h == 0 {
        return None;
    }
    Some((scissor_x, scissor_y, scissor_w, scissor_h))
}

fn capture_ui_objects(
    ui: &CaptureUiOverlay<'_>,
    bounds: &[Option<(u32, u32, u32, u32)>],
) -> Vec<CaptureObject> {
    let mut objects = Vec::new();
    let mut rect_index = 0usize;
    let mut text_index = 0usize;
    for (index, element_bounds) in bounds.iter().enumerate() {
        let name = match ui.items[index] {
            CanvasUiItem::Rect(_) => {
                let name = format!("ui-rect-{rect_index}");
                rect_index += 1;
                name
            }
            CanvasUiItem::Text(_) => {
                let name = format!("ui-text-{text_index}");
                text_index += 1;
                name
            }
        };
        let Some(element_bounds) = element_bounds else {
            continue;
        };
        objects.push(CaptureObject {
            id: ui.first_ui_id + index as u32,
            name,
            bounds: ScreenBounds {
                x: element_bounds.0,
                y: element_bounds.1,
                width: element_bounds.2 - element_bounds.0,
                height: element_bounds.3 - element_bounds.1,
            },
        });
    }
    objects
}
fn create_readback_buffer(
    device: &wgpu::Device,
    label: &'static str,
    bytes_per_row: u64,
    height: u32,
) -> wgpu::Buffer {
    device.create_buffer(&wgpu::BufferDescriptor {
        label: Some(label),
        size: bytes_per_row * u64::from(height),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    })
}
fn capture_frame_from_readback(
    targets: &CaptureTargets<'_>,
    color_data: &[u8],
    id_data: &[u8],
    instances: &[CaptureInstance<'_>],
) -> CaptureFrame {
    let width = targets.width;
    let height = targets.height;
    let bytes_per_row = targets.bytes_per_row as usize;
    let row_bytes = (width as usize) * 4;
    let mut image = Rgba8::new(width, height);
    let mut id_map = Vec::with_capacity((width as usize) * (height as usize));
    for y in 0..height as usize {
        let row_start = y * bytes_per_row;
        let color_end = row_start + row_bytes;
        if color_end <= color_data.len() {
            image.pixels[y * row_bytes..(y + 1) * row_bytes]
                .copy_from_slice(&color_data[row_start..color_end]);
        }
        for x in 0..width as usize {
            let offset = row_start + x * 4;
            let value = if offset + 3 < id_data.len() {
                u32::from_le_bytes([
                    id_data[offset],
                    id_data[offset + 1],
                    id_data[offset + 2],
                    id_data[offset + 3],
                ])
            } else {
                0
            };
            id_map.push(value);
        }
    }
    let mut objects = capture_objects(&id_map, width, instances);
    let element_bounds = targets.ui.ui_element_bounds(width, height);
    objects.extend(capture_ui_objects(&targets.ui, &element_bounds));
    CaptureFrame {
        image,
        id_map,
        objects,
    }
}
fn capture_objects(
    id_map: &[u32],
    width: u32,
    instances: &[CaptureInstance<'_>],
) -> Vec<CaptureObject> {
    let mut extents: Vec<Option<(u32, u32, u32, u32)>> = vec![None; instances.len() + 1];
    for (index, id) in id_map.iter().enumerate() {
        if *id == 0 || *id as usize > extents.len() - 1 {
            continue;
        }
        let x = (index % width as usize) as u32;
        let y = (index / width as usize) as u32;
        extents[*id as usize] = Some(match extents[*id as usize] {
            Some((min_x, min_y, max_x, max_y)) => {
                (min_x.min(x), min_y.min(y), max_x.max(x), max_y.max(y))
            }
            None => (x, y, x, y),
        });
    }
    let mut objects = Vec::new();
    for (id, extent) in extents.iter().enumerate() {
        let extent = match extent {
            Some(extent) => extent,
            None => continue,
        };
        let name = match id.checked_sub(1).and_then(|index| instances.get(index)) {
            Some(instance) => instance.name,
            None => "",
        };
        objects.push(CaptureObject {
            id: id as u32,
            name: name.to_string(),
            bounds: ScreenBounds {
                x: extent.0,
                y: extent.1,
                width: extent.2 - extent.0 + 1,
                height: extent.3 - extent.1 + 1,
            },
        });
    }
    objects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ui_overlay_ids_are_contiguous_from_first_ui_id() {
        let rects = [CanvasRect {
            rect: [0.0, 0.0, 10.0, 10.0],
            ..CanvasRect::default()
        }];
        let items = [CanvasUiItem::Rect(rects[0].clone())];
        let ui = CaptureUiOverlay::new(&items, 7);
        let bounds = ui.ui_element_bounds(64, 64);
        let objects = capture_ui_objects(&ui, &bounds);
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].id, 7);
        assert_eq!(objects[0].name, "ui-rect-0");
        assert_eq!(objects[0].bounds.width, 10);
        assert_eq!(objects[0].bounds.height, 10);
        assert!(!ui.is_empty());
    }

    #[test]
    fn ui_overlay_bounds_intersect_with_clip_rect() {
        let rects = [CanvasRect {
            rect: [0.0, 0.0, 40.0, 40.0],
            clip_rect: Some([10.0, 5.0, 20.0, 50.0]),
            ..CanvasRect::default()
        }];
        let items = [CanvasUiItem::Rect(rects[0].clone())];
        let ui = CaptureUiOverlay::new(&items, 1);
        let bounds = ui.ui_element_bounds(64, 64);
        assert_eq!(bounds[0], Some((10, 5, 30, 40)));
    }

    #[test]
    fn ui_overlay_skips_offscreen_elements_keeping_stable_ids() {
        let rects = [
            CanvasRect {
                rect: [100.0, 100.0, 10.0, 10.0],
                ..CanvasRect::default()
            },
            CanvasRect {
                rect: [2.0, 2.0, 8.0, 8.0],
                ..CanvasRect::default()
            },
        ];
        let items = [
            CanvasUiItem::Rect(rects[0].clone()),
            CanvasUiItem::Rect(rects[1].clone()),
        ];
        let ui = CaptureUiOverlay::new(&items, 3);
        let bounds = ui.ui_element_bounds(64, 64);
        assert_eq!(bounds[0], None);
        let objects = capture_ui_objects(&ui, &bounds);
        assert_eq!(objects.len(), 1);
        assert_eq!(objects[0].id, 4);
        assert_eq!(objects[0].name, "ui-rect-1");
    }

    #[test]
    fn ui_overlay_text_bounds_follow_the_item_rect_and_ids_follow_order() {
        let texts = [TextOverlayItem {
            rect: [4.0, 6.0, 30.0, 12.0],
            ..TextOverlayItem::default()
        }];
        let items = [CanvasUiItem::Text(texts[0].clone())];
        let ui = CaptureUiOverlay::new(&items, 9);
        let bounds = ui.ui_element_bounds(64, 64);
        assert_eq!(bounds[0], Some((4, 6, 34, 18)));
        let objects = capture_ui_objects(&ui, &bounds);
        assert_eq!(objects[0].name, "ui-text-0");
        assert_eq!(objects[0].bounds.x, 4);
        assert_eq!(objects[0].id, 9);
    }

    #[test]
    fn ui_overlay_keeps_interleaved_draw_order_and_ids() {
        let items = [
            CanvasUiItem::Text(TextOverlayItem {
                rect: [4.0, 6.0, 30.0, 12.0],
                ..TextOverlayItem::default()
            }),
            CanvasUiItem::Rect(CanvasRect {
                rect: [0.0, 0.0, 10.0, 10.0],
                ..CanvasRect::default()
            }),
        ];
        let ui = CaptureUiOverlay::new(&items, 2);
        let bounds = ui.ui_element_bounds(64, 64);
        let objects = capture_ui_objects(&ui, &bounds);
        assert_eq!(objects.len(), 2);
        assert_eq!(objects[0].name, "ui-text-0");
        assert_eq!(objects[0].id, 2);
        assert_eq!(objects[1].name, "ui-rect-0");
        assert_eq!(objects[1].id, 3);
    }

    #[test]
    fn ui_id_geometry_packs_nine_floats_per_vertex_with_object_ids() {
        let quad = UiIdQuad {
            x: 1.0,
            y: 2.0,
            width: 10.0,
            height: 20.0,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0, 0.0, 0.0, 1.0],
            object_id: 5,
        };
        let (vertices, indices) = ui_id_geometry(&[quad]);
        assert_eq!(vertices.len(), 4 * UI_ID_VERTEX_FLOATS);
        assert_eq!(vertices[8], 5.0);
        assert_eq!(vertices[UI_ID_VERTEX_FLOATS + 8], 5.0);
        assert_eq!(indices, [0, 1, 2, 0, 2, 3]);
    }
}

#[cfg(test)]
mod sky_tests {
    use super::*;
    use crate::camera::look_at;
    use crate::gpu::SurfaceFrame;
    use crate::math::Vec3;
    use crate::mesh::cube;
    use crate::skybox::SkyboxSettings;

    const SIZE: (u32, u32) = (128, 128);
    const BACKGROUND: [f32; 3] = [0.05, 0.05, 0.08];
    /// The bytes the surface and capture paths wrote before the sky was drawn
    /// in them, measured from the pre-change code: the flat clear colour.
    const DISABLED_SKY_BYTES: u64 = 0x7dd1_d8a8_41a1_a325;

    fn camera() -> Camera {
        Camera::perspective(60.0, 1.0, 0.1, 100.0)
    }

    fn light() -> DirectionalLight {
        DirectionalLight {
            direction: Vec3::new(0.4, 0.7, 0.6),
            color: [1.0, 1.0, 1.0],
            intensity: 0.8,
        }
    }

    fn view() -> Mat4 {
        look_at(
            Vec3::new(0.0, 0.0, -5.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        )
    }

    fn sky_settings() -> SkyboxSettings {
        SkyboxSettings {
            enabled: true,
            zenith_color: [0.0, 0.0, 0.8, 1.0],
            horizon_color: [0.3, 0.35, 0.4, 1.0],
            sun_direction: [0.0, 0.0, 1.0],
            sun_color: [1.0, 0.95, 0.8, 1.0],
            sun_disc_intensity: 1.0,
            cubemap: None,
        }
    }

    fn renderer_or_skip() -> Option<Renderer> {
        match Renderer::new() {
            Ok(renderer) => Some(renderer),
            Err(error) => {
                eprintln!("skipping GPU test, no GPU device available: {error}");
                None
            }
        }
    }

    fn scene<'a>(camera: &'a Camera, light: &'a DirectionalLight) -> RenderScene<'a> {
        RenderScene {
            camera,
            view: view(),
            light,
            background: BACKGROUND,
        }
    }

    fn offscreen_pixels(
        renderer: &Renderer,
        scene: RenderScene<'_>,
    ) -> Result<Vec<u8>, RenderError> {
        Ok(renderer
            .render_offscreen_rgba_with_overlay(&[], scene, SIZE, &[])?
            .pixels)
    }

    fn surface_pixels(renderer: &Renderer, scene: RenderScene<'_>) -> Result<Vec<u8>, RenderError> {
        let texture = renderer.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("sky-surface"),
            size: wgpu::Extent3d {
                width: SIZE.0,
                height: SIZE.1,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: OFFSCREEN_FORMAT,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let view = texture.create_view(&wgpu::TextureViewDescriptor::default());
        let frame = SurfaceFrame {
            instances: &[],
            scene,
            size: SIZE,
            overlay: &[],
            canvas: &[],
            post: crate::gpu::post::PostSettings::default(),
        };
        renderer.render_frame_to_view(&view, OFFSCREEN_FORMAT, &frame)?;
        read_pixels(renderer, &texture)
    }

    fn read_pixels(renderer: &Renderer, texture: &wgpu::Texture) -> Result<Vec<u8>, RenderError> {
        let bytes_per_row = align_up(u64::from(SIZE.0) * 4, COPY_ROW_ALIGNMENT);
        let readback = renderer.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sky-readback"),
            size: bytes_per_row * u64::from(SIZE.1),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut encoder = renderer
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("sky-readback"),
            });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row as u32),
                    rows_per_image: Some(SIZE.1),
                },
            },
            wgpu::Extent3d {
                width: SIZE.0,
                height: SIZE.1,
                depth_or_array_layers: 1,
            },
        );
        renderer.queue.submit(Some(encoder.finish()));
        renderer.read_buffer(&readback)
    }

    fn pixel(pixels: &[u8], x: u32, y: u32) -> [u8; 4] {
        let offset = ((y as usize) * (SIZE.0 as usize) + (x as usize)) * 4;
        [
            pixels[offset],
            pixels[offset + 1],
            pixels[offset + 2],
            pixels[offset + 3],
        ]
    }

    #[test]
    fn the_surface_and_capture_paths_draw_the_sky_the_offscreen_path_draws()
    -> Result<(), Box<dyn std::error::Error>> {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        renderer.set_skybox_settings(sky_settings());
        let camera = camera();
        let light = light();
        let scene = scene(&camera, &light);
        let offscreen = offscreen_pixels(&renderer, scene)?;
        let surface = surface_pixels(&renderer, scene)?;
        let capture =
            renderer.render_offscreen_with_ids(&[], &camera, view(), &light, BACKGROUND, SIZE)?;
        assert_eq!(
            fnv1a(&surface),
            fnv1a(&offscreen),
            "the surface path must draw the sky the offscreen path draws"
        );
        assert_eq!(
            fnv1a(&capture.image.pixels),
            fnv1a(&offscreen),
            "the capture path must draw the sky the offscreen path draws"
        );
        assert_eq!(surface, offscreen);
        assert_eq!(capture.image.pixels, offscreen);
        assert_ne!(
            fnv1a(&surface),
            DISABLED_SKY_BYTES,
            "the sky must reach the surface path"
        );
        assert_ne!(
            fnv1a(&capture.image.pixels),
            DISABLED_SKY_BYTES,
            "the sky must reach the capture path"
        );
        renderer.set_skybox_settings(SkyboxSettings::default());
        Ok(())
    }

    #[test]
    fn the_surface_and_capture_paths_keep_the_disabled_sky_output()
    -> Result<(), Box<dyn std::error::Error>> {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        renderer.set_skybox_settings(SkyboxSettings::default());
        let camera = camera();
        let light = light();
        let scene = scene(&camera, &light);
        let offscreen = offscreen_pixels(&renderer, scene)?;
        let surface = surface_pixels(&renderer, scene)?;
        let capture =
            renderer.render_offscreen_with_ids(&[], &camera, view(), &light, BACKGROUND, SIZE)?;
        assert_eq!(
            fnv1a(&surface),
            DISABLED_SKY_BYTES,
            "the surface path changed while the skybox stayed disabled"
        );
        assert_eq!(
            fnv1a(&capture.image.pixels),
            DISABLED_SKY_BYTES,
            "the capture path changed while the skybox stayed disabled"
        );
        assert_eq!(
            fnv1a(&surface),
            fnv1a(&offscreen),
            "the surface path must match the offscreen path without a sky"
        );
        assert_eq!(
            fnv1a(&capture.image.pixels),
            fnv1a(&offscreen),
            "the capture path must match the offscreen path without a sky"
        );
        assert_eq!(surface, offscreen);
        assert_eq!(capture.image.pixels, offscreen);
        Ok(())
    }

    #[test]
    fn the_capture_path_keeps_the_background_object_id_at_zero_under_the_sky()
    -> Result<(), Box<dyn std::error::Error>> {
        let Some(renderer) = renderer_or_skip() else {
            return Ok(());
        };
        renderer.set_skybox_settings(sky_settings());
        let camera = camera();
        let light = light();
        let mesh = cube(1.0);
        let instances = [CaptureInstance {
            name: "cube",
            mesh: &mesh,
            model: Mat4::identity(),
            color: [1.0, 1.0, 1.0],
            lit: true,
            shadow_casting_mode: crate::shadow::ShadowCastingMode::On,
        }];
        let frame = renderer.render_offscreen_with_ids(
            &instances,
            &camera,
            view(),
            &light,
            BACKGROUND,
            SIZE,
        )?;
        let sky = pixel(&frame.image.pixels, 64, 0);
        assert!(
            sky[2] as i32 - sky[0] as i32 >= 60,
            "the capture path must draw the sky, got {sky:?}"
        );
        for (x, y) in [(0, 0), (127, 0), (0, 127), (127, 127), (64, 0)] {
            assert_eq!(
                frame.id_map[(y * SIZE.0 + x) as usize],
                0,
                "the sky at {x},{y} must keep the zero object id"
            );
        }
        assert!(
            frame.id_map.contains(&1),
            "the cube must keep its own object id"
        );
        renderer.set_skybox_settings(SkyboxSettings::default());
        Ok(())
    }

    fn fnv1a(bytes: &[u8]) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in bytes {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }
}
