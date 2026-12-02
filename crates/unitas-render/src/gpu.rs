use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard};

use crate::camera::Camera;
use crate::capture::CaptureInstance;
use crate::cull::{Aabb, Frustum, visible};
use crate::glyphs::{
    FontLibrary, GlyphAtlas, GlyphResources, HorizontalAlign, MipmapResources, Rect, SwashCache,
    TextFrame, TextLayoutBox, TextPipeline, TextStyle, TexturedQuad, VerticalAlign,
    layout_rich_text_in_box, layout_text_in_box, parse_rich_spans, shape_glyph_quads,
    with_item_font_family,
};
use crate::image::{Image, Rgba8, mip_level_count};
use crate::light_2d::{LIGHTS_2D_BYTES, create_lights_2d_buffer, pack_lights_2d};
use crate::math::{Mat4, Vec3};
use crate::mesh::{Mesh, MeshAttributes};
use crate::model::{
    BlendMode, DirectionalLight, Light2D, MAX_LIGHTS_2D, Material, MaterialInstance, MeshInstance,
    effective_alpha,
};
use crate::render_graph::{PostChain, RenderGraph, RenderPassKind};
use crate::shadow::{ShadowSettings, shadow_map_size};
use crate::skybox::{
    AmbientSettings, EnvironmentSettings, FogSettings, SkyboxSettings, create_skybox_pipeline,
    draw_skybox,
};
use crate::sprite::{Sprite, sprite_quad, texture_runs};
use crate::ui_pass::{UiTextureSource, ui_draw_runs};

use gpu_pipelines::{
    InstancedPipelines, build_instanced_shadow_pipeline, create_capture_pipelines,
    create_default_material_bind, create_global_layout, create_instance_layout,
    create_material_layout, create_material_sampler, create_pipelines,
    create_pipelines_with_samples, create_scene_pipeline_layout, create_scene_shader,
    create_shadow_layout, create_shadow_pipeline_layout, create_shadow_resources,
    create_shadow_sampler,
};
use mesh_instancing::{InstanceArena, MaterialId, OpaqueBatch, plan_opaque_batches};
pub use retained::{RetainedObjectUpdate, RetainedUploadStats};
use retained::{RetainedSlots, SLOT_FLOATS, SlotRange, object_constants};

#[path = "gpu_capture.rs"]
mod gpu_capture;
#[path = "gpu_lights.rs"]
mod gpu_lights;
#[path = "gpu_pipelines.rs"]
mod gpu_pipelines;
#[path = "gpu_shader.rs"]
mod gpu_shader;
#[path = "gpu_surface.rs"]
mod gpu_surface;
#[path = "mesh_instancing.rs"]
mod mesh_instancing;
#[path = "post.rs"]
pub mod post;
#[path = "retained.rs"]
mod retained;

pub use crate::model::{GpuLight, GpuLightKind, MAX_GPU_LIGHTS};
pub use gpu_capture::CaptureUiOverlay;
use gpu_lights::{PackGlobalsUniformParams, background_color, pack_globals_uniform};
pub use gpu_surface::{SurfaceFrame, present_mode_for_v_sync_count};
use gpu_surface::{resolve_ui_clip_rect, ui_rect_bounds};

const VERTEX_FLOATS: usize = 15;
const VERTEX_STRIDE: u64 = 60;
const UNIFORM_SLOT: u64 = 256;
const GLOBAL_SLOT: u64 = 1024;
const GLOBAL_FLOATS: usize = 236;
const INSTANCE_FLOATS: usize = 24;
const _: () = assert!(SLOT_FLOATS * 4 == UNIFORM_SLOT as usize);
const COPY_ROW_ALIGNMENT: u64 = 256;
const OFFSCREEN_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba8Unorm;
const ID_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::R32Uint;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
const INITIAL_SHADOW_TEXTURE_SIZE: u32 = 64;
const MAX_CACHED_RESOURCES: usize = 4096;

pub const GPU_CPU_MEAN_ERROR_TOLERANCE: f32 = 4.0;

#[derive(Debug)]
pub enum RenderError {
    AdapterUnavailable(String),
    DeviceRequestFailed(String),
    SurfaceUnavailable(String),
    SurfaceNotConfigured,
    InvalidSize(u32, u32),
    BufferCast(&'static str),
    Readback(String),
    Poll(String),
}

impl std::fmt::Display for RenderError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            RenderError::AdapterUnavailable(message) => {
                write!(formatter, "no GPU adapter available: {message}")
            }
            RenderError::DeviceRequestFailed(message) => {
                write!(formatter, "GPU device request failed: {message}")
            }
            RenderError::SurfaceUnavailable(message) => {
                write!(formatter, "surface frame unavailable: {message}")
            }
            RenderError::SurfaceNotConfigured => {
                write!(formatter, "surface was not configured for this renderer")
            }
            RenderError::InvalidSize(width, height) => {
                write!(formatter, "invalid render target size {width}x{height}")
            }
            RenderError::BufferCast(kind) => {
                write!(formatter, "failed to cast {kind} data for GPU upload")
            }
            RenderError::Readback(message) => write!(formatter, "readback failed: {message}"),
            RenderError::Poll(message) => write!(formatter, "device poll failed: {message}"),
        }
    }
}

impl std::error::Error for RenderError {}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuInstance<'a> {
    pub mesh: &'a Mesh,
    pub model: Mat4,
    pub color: [f32; 3],
    pub lit: bool,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuMaterialInstance<'a> {
    pub mesh: &'a Mesh,
    pub attributes: Option<&'a MeshAttributes>,
    pub model: Mat4,
    pub color: [f32; 3],
    pub material: &'a Material,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RetainedDraw<'a> {
    pub slot: u32,
    pub object_id: u32,
    pub instance: GpuMaterialInstance<'a>,
}

impl<'a> From<MaterialInstance<'a>> for GpuMaterialInstance<'a> {
    fn from(instance: MaterialInstance<'a>) -> Self {
        Self {
            mesh: instance.mesh,
            attributes: instance.attributes,
            model: instance.model,
            color: instance.color,
            material: instance.material,
        }
    }
}

impl<'a, 'b> From<&'a MaterialInstance<'b>> for GpuMaterialInstance<'b>
where
    'b: 'a,
{
    fn from(instance: &'a MaterialInstance<'b>) -> Self {
        Self {
            mesh: instance.mesh,
            attributes: instance.attributes,
            model: instance.model,
            color: instance.color,
            material: instance.material,
        }
    }
}

#[derive(Debug, Clone, Copy)]
pub struct RenderScene<'a> {
    pub camera: &'a Camera,
    pub view: Mat4,
    pub light: &'a DirectionalLight,
    pub background: [f32; 3],
}

pub type GpuRenderer = Renderer;

#[derive(Debug, Clone, PartialEq)]
pub struct TextOverlayItem {
    pub text: String,
    pub x: f32,
    pub y: f32,
    pub size_px: f32,
    pub color: [f32; 4],
    pub rect: [f32; 4],
    pub horizontal_align: HorizontalAlign,
    pub vertical_align: VerticalAlign,
    pub wrap: bool,
    pub max_width: Option<f32>,
    pub line_spacing: f32,
    pub clip_rect: Option<[f32; 4]>,
    /// Whether the text carries rich markup (`<b>`, `<i>`, `<color=#RRGGBB>`).
    pub rich_text: bool,
    /// The font family this item shapes with; `None` uses the active family.
    pub font_family: Option<String>,
}

impl Default for TextOverlayItem {
    fn default() -> Self {
        Self {
            text: String::new(),
            x: 0.0,
            y: 0.0,
            size_px: 0.0,
            color: [1.0, 1.0, 1.0, 1.0],
            rect: [0.0; 4],
            horizontal_align: HorizontalAlign::Left,
            vertical_align: VerticalAlign::Top,
            wrap: false,
            max_width: None,
            line_spacing: 1.0,
            clip_rect: None,
            rich_text: false,
            font_family: None,
        }
    }
}

/// Shapes one text item into atlas quads placed at the item origin.
///
/// The surface and capture composition paths both render text, so they share
/// this routine: a second shaping copy let the capture path paint rich-text
/// spans with the item color instead of the span color.
pub(super) fn text_item_quads(
    fonts: &mut FontLibrary,
    cache: &mut SwashCache,
    atlas: &mut GlyphAtlas,
    item: &TextOverlayItem,
    scale: f32,
) -> Vec<TexturedQuad> {
    if item.text.is_empty() || item.size_px <= 0.0 {
        return Vec::new();
    }
    let scaled = item.size_px * scale;
    let style = TextStyle::new(scaled, scaled, item.color);
    let layout_box = TextLayoutBox {
        rect: Rect {
            x: 0.0,
            y: 0.0,
            width: item.rect[2] * scale,
            height: item.rect[3] * scale,
        },
        horizontal_align: item.horizontal_align,
        vertical_align: item.vertical_align,
        wrap: item.wrap,
        max_width: item.max_width.map(|width| width * scale),
        line_spacing: item.line_spacing,
    };
    let layout = if item.rich_text {
        let spans = parse_rich_spans(&item.text);
        with_item_font_family(fonts, item.font_family.as_deref(), |fonts| {
            layout_rich_text_in_box(fonts, &spans, &layout_box, &style)
        })
    } else {
        with_item_font_family(fonts, item.font_family.as_deref(), |fonts| {
            layout_text_in_box(fonts, &item.text, &layout_box, &style)
        })
    };
    let mut quads = shape_glyph_quads(fonts, cache, atlas, &layout);
    let dx = item.x * scale;
    let dy = item.y * scale;
    for quad in &mut quads {
        quad.x += dx;
        quad.y += dy;
    }
    quads
}

#[derive(Debug, Clone, PartialEq)]
pub struct CanvasRect {
    pub rect: [f32; 4],
    pub color: [f32; 4],
    pub sprite: Option<Arc<Rgba8>>,
    pub uv_rect: [f32; 4],
    pub clip_rect: Option<[f32; 4]>,
}

impl Default for CanvasRect {
    fn default() -> Self {
        Self {
            rect: [0.0; 4],
            color: [1.0, 1.0, 1.0, 1.0],
            sprite: None,
            uv_rect: [0.0, 0.0, 1.0, 1.0],
            clip_rect: None,
        }
    }
}

/// A canvas primitive kept in its original draw order.
#[derive(Debug, Clone)]
pub enum CanvasUiItem {
    Rect(CanvasRect),
    Text(TextOverlayItem),
}

impl<'a, 'b> From<&'a MeshInstance<'b>> for GpuInstance<'b>
where
    'b: 'a,
{
    fn from(instance: &'a MeshInstance<'b>) -> Self {
        GpuInstance {
            mesh: instance.mesh,
            model: instance.model,
            color: instance.color,
            lit: true,
        }
    }
}

#[derive(Clone)]
struct Pipelines {
    lit: wgpu::RenderPipeline,
    unlit: wgpu::RenderPipeline,
    lit_blend: wgpu::RenderPipeline,
    unlit_blend: wgpu::RenderPipeline,
    sprite: wgpu::RenderPipeline,
    instanced: InstancedPipelines,
}

struct UniformState {
    buffer: wgpu::Buffer,
    capacity: usize,
    global_bind_group: wgpu::BindGroup,
    instance_bind_group: wgpu::BindGroup,
    lights_2d_buffer: wgpu::Buffer,
    retained: RetainedSlots,
}

struct SurfaceState {
    pipelines: Pipelines,
    format: wgpu::TextureFormat,
    config_size: (u32, u32),
    depth: wgpu::Texture,
    depth_size: (u32, u32),
}

struct TextTarget {
    pipeline: TextPipeline,
    resources: GlyphResources,
    uploaded: usize,
}

struct TextState {
    fonts: FontLibrary,
    cache: SwashCache,
    atlas: GlyphAtlas,
    targets: HashMap<wgpu::TextureFormat, TextTarget>,
    image_targets: HashMap<wgpu::TextureFormat, ImageTarget>,
    solid_targets: HashMap<wgpu::TextureFormat, ImageTarget>,
    ui_sprite_resources: HashMap<ImageKey, Arc<GlyphResources>>,
    ui_sprite_uploads: u32,
}

struct ImageTarget {
    pipeline: TextPipeline,
    resources: Option<GlyphResources>,
    size: (u32, u32),
}

struct ShadowState {
    settings: ShadowSettings,
    current_size: u32,
    texture_size: u32,
    view: wgpu::TextureView,
    bind_group: wgpu::BindGroup,
}

struct SceneLightingState {
    lights: Vec<GpuLight>,
    ambient: [f32; 3],
    environment: EnvironmentSettings,
}

/// The instance buffer and the opaque batches of the frame being drawn.
struct InstanceState {
    arena: InstanceArena,
    plan: Vec<OpaqueBatch>,
}

pub struct Renderer {
    instance: wgpu::Instance,
    adapter: wgpu::Adapter,
    device: wgpu::Device,
    queue: wgpu::Queue,
    global_layout: wgpu::BindGroupLayout,
    instance_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    shader: wgpu::ShaderModule,
    offscreen_pipelines: Pipelines,
    capture_pipelines: Pipelines,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_sampler: wgpu::Sampler,
    shadow: Mutex<ShadowState>,
    uniforms: Mutex<UniformState>,
    cache: Mutex<ResourceCache>,
    material_sampler: wgpu::Sampler,
    material_bind: wgpu::BindGroup,
    mipmaps: MipmapResources,
    surface: Mutex<Option<SurfaceState>>,
    view_pipelines: Mutex<HashMap<wgpu::TextureFormat, Pipelines>>,
    multisample_pipelines: Mutex<HashMap<(wgpu::TextureFormat, u32), Pipelines>>,
    skybox_pipelines: Mutex<HashMap<(wgpu::TextureFormat, u32), wgpu::RenderPipeline>>,
    view_depth: Mutex<Option<(u32, u32, wgpu::Texture)>>,
    text: Mutex<TextState>,
    capture_ui_state: Mutex<gpu_capture::CaptureUiState>,
    sprites: Mutex<Vec<Sprite>>,
    lights_2d: Mutex<Vec<Light2D>>,
    lighting: Mutex<SceneLightingState>,
    sprite_quad: (Mesh, MeshAttributes),
    v_sync_count: AtomicU32,
    sample_count: AtomicU32,
    object_uploads: AtomicU32,
    object_upload_slots: AtomicU32,
    opaque_batches: AtomicU32,
    opaque_instances: AtomicU32,
    ui_draw_calls: AtomicU32,
    instances: Mutex<InstanceState>,
    post: Mutex<post::PostState>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    }
}

fn align_up(value: u64, alignment: u64) -> u64 {
    value.div_ceil(alignment) * alignment
}

fn ui_batch_quad(rect: &CanvasRect, bounds: (u32, u32, u32, u32)) -> TexturedQuad {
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

fn ui_frame_rect(size: (u32, u32)) -> Rect {
    Rect {
        x: 0.0,
        y: 0.0,
        width: size.0 as f32,
        height: size.1 as f32,
    }
}

fn solid_texture(device: &wgpu::Device, queue: &wgpu::Queue, rgba: [u8; 4]) -> wgpu::Texture {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("solid"),
        size: wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8Unorm,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        &rgba,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(4),
            rows_per_image: Some(1),
        },
        wgpu::Extent3d {
            width: 1,
            height: 1,
            depth_or_array_layers: 1,
        },
    );
    texture
}

fn camera_world_position(view: Mat4) -> Vec3 {
    let m = view.as_array();
    Vec3::new(
        -(m[0] * m[12] + m[1] * m[13] + m[2] * m[14]),
        -(m[4] * m[12] + m[5] * m[13] + m[6] * m[14]),
        -(m[8] * m[12] + m[9] * m[13] + m[10] * m[14]),
    )
}

struct FramePasses<'a> {
    graph: &'a RenderGraph,
    items: &'a [DrawItem<'a>],
    prepared: &'a [PreparedDraw],
    prepared_sprites: &'a [PreparedSprite],
    view: Mat4,
    overlay: &'a [TextOverlayItem],
    canvas: &'a [CanvasUiItem],
    post_enabled: bool,
}

struct OffscreenTarget {
    color_texture: wgpu::Texture,
    color_view: wgpu::TextureView,
    depth_view: wgpu::TextureView,
    scene_view: wgpu::TextureView,
    resolve_view: Option<wgpu::TextureView>,
    scene_format: wgpu::TextureFormat,
    sample_count: u32,
    pipelines: Pipelines,
    background: [f32; 3],
    size: (u32, u32),
}

struct SceneResources {
    shader: wgpu::ShaderModule,
    global_layout: wgpu::BindGroupLayout,
    instance_layout: wgpu::BindGroupLayout,
    material_layout: wgpu::BindGroupLayout,
    shadow_layout: wgpu::BindGroupLayout,
    pipeline_layout: wgpu::PipelineLayout,
    offscreen_pipelines: Pipelines,
    capture_pipelines: Pipelines,
    shadow_pipeline: wgpu::RenderPipeline,
    shadow_sampler: wgpu::Sampler,
}

impl Renderer {
    pub fn new() -> Result<Self, RenderError> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        pollster::block_on(Self::create(instance))
    }

    pub async fn create(instance: wgpu::Instance) -> Result<Self, RenderError> {
        let adapter = instance
            .request_adapter(&wgpu::RequestAdapterOptions::default())
            .await
            .map_err(|error| RenderError::AdapterUnavailable(error.to_string()))?;
        let required_limits = match adapter.get_info().backend {
            wgpu::Backend::Gl => {
                wgpu::Limits::downlevel_webgl2_defaults().using_resolution(adapter.limits())
            }
            _ => wgpu::Limits::default(),
        };
        let (device, queue) = adapter
            .request_device(&wgpu::DeviceDescriptor {
                required_limits,
                ..wgpu::DeviceDescriptor::default()
            })
            .await
            .map_err(|error| RenderError::DeviceRequestFailed(error.to_string()))?;
        Self::from_parts(instance, adapter, device, queue)
    }

    fn create_scene_resources(device: &wgpu::Device, adapter: &wgpu::Adapter) -> SceneResources {
        let independent_blend = adapter
            .get_downlevel_capabilities()
            .flags
            .contains(wgpu::DownlevelFlags::INDEPENDENT_BLEND);
        let shader = create_scene_shader(device);
        let global_layout = create_global_layout(device);
        let instance_layout = create_instance_layout(device);
        let material_layout = create_material_layout(device);
        let shadow_layout = create_shadow_layout(device);
        let pipeline_layout = create_scene_pipeline_layout(
            device,
            &global_layout,
            &instance_layout,
            &material_layout,
            &shadow_layout,
        );
        let shadow_pipeline_layout =
            create_shadow_pipeline_layout(device, &global_layout, &instance_layout);
        let offscreen_pipelines =
            create_pipelines(device, &pipeline_layout, &shader, OFFSCREEN_FORMAT);
        let capture_pipelines = create_capture_pipelines(
            device,
            &pipeline_layout,
            &shader,
            OFFSCREEN_FORMAT,
            ID_FORMAT,
            independent_blend,
        );
        let shadow_pipeline =
            build_instanced_shadow_pipeline(device, &shadow_pipeline_layout, &shader);
        let shadow_sampler = create_shadow_sampler(device);
        SceneResources {
            shader,
            global_layout,
            instance_layout,
            material_layout,
            shadow_layout,
            pipeline_layout,
            offscreen_pipelines,
            capture_pipelines,
            shadow_pipeline,
            shadow_sampler,
        }
    }

    fn create_shadow_state(
        device: &wgpu::Device,
        shadow_layout: &wgpu::BindGroupLayout,
        shadow_sampler: &wgpu::Sampler,
    ) -> ShadowState {
        let (shadow_view, shadow_bind_group) = create_shadow_resources(
            device,
            shadow_layout,
            shadow_sampler,
            INITIAL_SHADOW_TEXTURE_SIZE,
        );
        ShadowState {
            settings: ShadowSettings::disabled(),
            current_size: 0,
            texture_size: INITIAL_SHADOW_TEXTURE_SIZE,
            view: shadow_view,
            bind_group: shadow_bind_group,
        }
    }

    fn create_text_state() -> TextState {
        let mut fonts = FontLibrary::new();
        fonts.load_bundled_font();
        fonts.load_system_fonts();
        TextState {
            fonts,
            cache: SwashCache::new(),
            atlas: GlyphAtlas::new(1024, 1024),
            targets: HashMap::new(),
            image_targets: HashMap::new(),
            solid_targets: HashMap::new(),
            ui_sprite_resources: HashMap::new(),
            ui_sprite_uploads: 0,
        }
    }

    fn default_lighting_state() -> SceneLightingState {
        SceneLightingState {
            lights: Vec::new(),
            ambient: [0.0, 0.0, 0.0],
            environment: EnvironmentSettings::default(),
        }
    }

    fn from_parts(
        instance: wgpu::Instance,
        adapter: wgpu::Adapter,
        device: wgpu::Device,
        queue: wgpu::Queue,
    ) -> Result<Self, RenderError> {
        let scene = Self::create_scene_resources(&device, &adapter);
        let shadow =
            Self::create_shadow_state(&device, &scene.shadow_layout, &scene.shadow_sampler);
        let material_sampler = create_material_sampler(&device);
        let material_bind = create_default_material_bind(
            &device,
            &queue,
            &scene.material_layout,
            &material_sampler,
        );
        let mipmaps = MipmapResources::new(&device);
        let uniforms = create_uniforms(
            &device,
            &scene.global_layout,
            &scene.instance_layout,
            1,
            RetainedSlots::new(1),
        );
        let instances = InstanceState {
            arena: InstanceArena::new(&device),
            plan: Vec::new(),
        };
        let post = post::PostState::new(&device);
        let text = Self::create_text_state();
        Ok(Renderer {
            instance,
            adapter,
            device,
            queue,
            global_layout: scene.global_layout,
            instance_layout: scene.instance_layout,
            material_layout: scene.material_layout,
            shadow_layout: scene.shadow_layout,
            pipeline_layout: scene.pipeline_layout,
            shader: scene.shader,
            offscreen_pipelines: scene.offscreen_pipelines,
            capture_pipelines: scene.capture_pipelines,
            shadow_pipeline: scene.shadow_pipeline,
            shadow_sampler: scene.shadow_sampler,
            shadow: Mutex::new(shadow),
            uniforms: Mutex::new(uniforms),
            cache: Mutex::new(ResourceCache::default()),
            material_sampler,
            material_bind,
            mipmaps,
            surface: Mutex::new(None),
            view_pipelines: Mutex::new(HashMap::new()),
            multisample_pipelines: Mutex::new(HashMap::new()),
            skybox_pipelines: Mutex::new(HashMap::new()),
            view_depth: Mutex::new(None),
            text: Mutex::new(text),
            capture_ui_state: Mutex::new(gpu_capture::CaptureUiState::default()),
            sprites: Mutex::new(Vec::new()),
            lights_2d: Mutex::new(Vec::new()),
            lighting: Mutex::new(Self::default_lighting_state()),
            sprite_quad: sprite_quad(),
            v_sync_count: AtomicU32::new(1),
            sample_count: AtomicU32::new(1),
            object_uploads: AtomicU32::new(0),
            object_upload_slots: AtomicU32::new(0),
            opaque_batches: AtomicU32::new(0),
            opaque_instances: AtomicU32::new(0),
            ui_draw_calls: AtomicU32::new(0),
            instances: Mutex::new(instances),
            post: Mutex::new(post),
        })
    }

    pub fn set_shadow_settings(&self, settings: ShadowSettings) {
        let mut shadow = lock(&self.shadow);
        if !settings.enabled {
            shadow.current_size = 0;
        }
        shadow.settings = settings;
    }

    pub fn shadow_settings(&self) -> ShadowSettings {
        lock(&self.shadow).settings
    }

    pub fn set_v_sync_count(&self, v_sync_count: u32) {
        self.v_sync_count.store(v_sync_count, Ordering::Relaxed);
    }

    pub fn v_sync_count(&self) -> u32 {
        self.v_sync_count.load(Ordering::Relaxed)
    }

    /// The sample count the offscreen render target is created with. A count
    /// above one renders the scene into a multisampled attachment that
    /// resolves into the target the frame is read back from.
    pub fn set_sample_count(&self, sample_count: u32) {
        self.sample_count.store(sample_count.max(1), Ordering::Relaxed);
    }

    pub fn sample_count(&self) -> u32 {
        self.sample_count.load(Ordering::Relaxed)
    }

    pub fn shadow_map_size(&self) -> u32 {
        let shadow = lock(&self.shadow);
        if shadow.settings.enabled {
            shadow.current_size
        } else {
            0
        }
    }

    pub fn invalidate_resource_cache(&self) {
        {
            let mut cache = lock(&self.cache);
            cache.meshes.clear();
            cache.materials.clear();
            cache.sprite_textures.clear();
            cache.sprite_runs.clear();
            cache.ui_textures.clear();
        }
        let mut text = lock(&self.text);
        text.ui_sprite_resources.clear();
    }

    pub fn set_sprites(&self, sprites: Vec<Sprite>) {
        let mut state = lock(&self.sprites);
        *state = sprites;
    }

    pub fn sprites(&self) -> Vec<Sprite> {
        lock(&self.sprites).clone()
    }

    pub fn set_scene_lighting(&self, lights: &[GpuLight], ambient: [f32; 3]) {
        let mut state = lock(&self.lighting);
        state.lights.clear();
        state.lights.extend_from_slice(lights);
        state.ambient = ambient;
    }

    /// Sets the procedural sky drawn behind the scene.
    pub fn set_skybox_settings(&self, settings: SkyboxSettings) {
        let mut state = lock(&self.lighting);
        state.environment.skybox = settings;
    }

    /// Sets the fog applied to lit 3D surfaces.
    pub fn set_fog_settings(&self, settings: FogSettings) {
        let mut state = lock(&self.lighting);
        state.environment.fog = settings;
    }

    /// Sets the tri-light ambient that replaces the flat ambient colour.
    pub fn set_ambient_settings(&self, settings: AmbientSettings) {
        let mut state = lock(&self.lighting);
        state.environment.ambient = settings;
    }

    pub fn skybox_settings(&self) -> SkyboxSettings {
        lock(&self.lighting).environment.skybox
    }

    pub fn fog_settings(&self) -> FogSettings {
        lock(&self.lighting).environment.fog
    }

    pub fn ambient_settings(&self) -> AmbientSettings {
        lock(&self.lighting).environment.ambient
    }

    pub fn set_lights_2d(&self, lights: &[Light2D]) {
        let mut state = lock(&self.lights_2d);
        state.clear();
        state.extend(lights.iter().take(MAX_LIGHTS_2D).copied());
    }

    pub fn scene_lights(&self) -> Vec<GpuLight> {
        lock(&self.lighting).lights.clone()
    }

    pub fn scene_ambient(&self) -> [f32; 3] {
        lock(&self.lighting).ambient
    }

    pub fn mesh_upload_count(&self) -> u32 {
        lock(&self.cache).mesh_uploads
    }

    pub fn material_bind_group_count(&self) -> u32 {
        lock(&self.cache).material_uploads
    }

    pub fn sprite_run_upload_count(&self) -> u32 {
        lock(&self.cache).sprite_run_uploads
    }

    pub fn ui_sprite_upload_count(&self) -> u32 {
        lock(&self.text).ui_sprite_uploads
    }

    pub fn ui_texture_upload_count(&self) -> u32 {
        lock(&self.cache).ui_texture_uploads
    }

    pub fn object_upload_count(&self) -> u32 {
        self.object_uploads.load(Ordering::Relaxed)
    }

    pub fn object_upload_slot_count(&self) -> u32 {
        self.object_upload_slots.load(Ordering::Relaxed)
    }

    /// Instanced opaque batches submitted in the most recent rendered frame.
    pub fn opaque_batch_count(&self) -> u32 {
        self.opaque_batches.load(Ordering::Relaxed)
    }

    /// Instances drawn by those opaque batches in the most recent rendered frame.
    pub fn opaque_instance_count(&self) -> u32 {
        self.opaque_instances.load(Ordering::Relaxed)
    }

    pub fn ui_draw_call_count(&self) -> u32 {
        self.ui_draw_calls.load(Ordering::Relaxed)
    }

    fn prepare_shadow_map(&self, pixel_size: u32) -> bool {
        let mut shadow = lock(&self.shadow);
        if !shadow.settings.enabled {
            shadow.current_size = 0;
            return false;
        }
        let max_texels = if shadow.settings.resolution_index >= 3 {
            4096
        } else {
            2048
        };
        let map_size = shadow_map_size(pixel_size, shadow.settings.resolution_index, max_texels);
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

    pub fn instance(&self) -> &wgpu::Instance {
        &self.instance
    }

    pub fn adapter(&self) -> &wgpu::Adapter {
        &self.adapter
    }

    pub fn device(&self) -> &wgpu::Device {
        &self.device
    }

    pub fn queue(&self) -> &wgpu::Queue {
        &self.queue
    }

    pub fn has_overlay_fonts(&self) -> bool {
        lock(&self.text).fonts.has_fonts()
    }

    pub fn render_offscreen(
        &self,
        instances: &[MeshInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
        size: (u32, u32),
    ) -> Result<Image, RenderError> {
        let converted: Vec<GpuInstance<'_>> = instances.iter().map(GpuInstance::from).collect();
        self.render_offscreen_with(&converted, camera, view, light, background, size)
    }

    pub fn render_offscreen_scene(
        &self,
        instances: &[MeshInstance<'_>],
        scene: RenderScene<'_>,
        width: u32,
        height: u32,
    ) -> Result<Image, RenderError> {
        let converted: Vec<GpuInstance<'_>> = instances.iter().map(GpuInstance::from).collect();
        self.render_offscreen_with_overlay(&converted, scene, (width, height), &[])
    }

    pub fn render_offscreen_scene_lights(
        &self,
        instances: &[MeshInstance<'_>],
        scene: RenderScene<'_>,
        lights: &[GpuLight],
        ambient: [f32; 3],
        width: u32,
        height: u32,
    ) -> Result<Image, RenderError> {
        self.set_scene_lighting(lights, ambient);
        let converted: Vec<GpuInstance<'_>> = instances.iter().map(GpuInstance::from).collect();
        self.render_offscreen_items(
            plain_draw_items(&converted),
            scene,
            (width, height),
            &[],
            &[],
        )
        .map(Image::from_rgba8)
    }

    pub fn render_offscreen_with(
        &self,
        instances: &[GpuInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
        size: (u32, u32),
    ) -> Result<Image, RenderError> {
        let scene = RenderScene {
            camera,
            view,
            light,
            background,
        };
        self.render_offscreen_with_overlay(instances, scene, size, &[])
    }

    pub fn render_offscreen_with_overlay(
        &self,
        instances: &[GpuInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
    ) -> Result<Image, RenderError> {
        let rgba = self.render_offscreen_rgba_with_overlay(instances, scene, size, overlay)?;
        Ok(Image::from_rgba8(rgba))
    }

    pub fn render_offscreen_rgba_with_overlay(
        &self,
        instances: &[GpuInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
    ) -> Result<Rgba8, RenderError> {
        self.render_offscreen_items(plain_draw_items(instances), scene, size, overlay, &[])
    }

    pub fn render_offscreen_frame_rgba(
        &self,
        instances: &[GpuInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
        canvas: &[CanvasUiItem],
    ) -> Result<Rgba8, RenderError> {
        self.render_offscreen_items(plain_draw_items(instances), scene, size, overlay, canvas)
    }

    pub fn render_offscreen_materials_frame_rgba(
        &self,
        instances: &[GpuMaterialInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
        canvas: &[CanvasUiItem],
    ) -> Result<Rgba8, RenderError> {
        self.render_offscreen_items(material_draw_items(instances), scene, size, overlay, canvas)
    }

    pub fn render_offscreen_materials(
        &self,
        instances: &[GpuMaterialInstance<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
        size: (u32, u32),
    ) -> Result<Image, RenderError> {
        let scene = RenderScene {
            camera,
            view,
            light,
            background,
        };
        let rgba =
            self.render_offscreen_items(material_draw_items(instances), scene, size, &[], &[])?;
        Ok(Image::from_rgba8(rgba))
    }

    pub fn render_offscreen_materials_with_overlay(
        &self,
        instances: &[GpuMaterialInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
    ) -> Result<Image, RenderError> {
        let rgba =
            self.render_offscreen_materials_rgba_with_overlay(instances, scene, size, overlay)?;
        Ok(Image::from_rgba8(rgba))
    }

    pub fn render_offscreen_materials_rgba_with_overlay(
        &self,
        instances: &[GpuMaterialInstance<'_>],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
    ) -> Result<Rgba8, RenderError> {
        self.render_offscreen_items(material_draw_items(instances), scene, size, overlay, &[])
    }

    fn create_offscreen_target(
        &self,
        width: u32,
        height: u32,
        background: [f32; 3],
    ) -> Result<OffscreenTarget, RenderError> {
        let post_enabled = self.post_settings().enabled;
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
            let (scene_view, pipelines) = self.post_scene_target((width, height), &color_view)?;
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

    /// The largest sample count the device supports for a format that does not
    /// exceed the requested one.
    fn supported_sample_count(&self, format: wgpu::TextureFormat, requested: u32) -> u32 {
        let flags = self.adapter.get_texture_format_features(format).flags;
        [
            (8, wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X8),
            (4, wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X4),
            (2, wgpu::TextureFormatFeatureFlags::MULTISAMPLE_X2),
        ]
        .into_iter()
        .find(|(count, flag)| *count <= requested && flags.contains(*flag))
        .map_or(1, |(count, _)| count)
    }

    fn multisample_pipelines(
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

    fn encode_offscreen_opaque_pass(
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
        self.draw_skybox_background_with_samples(&mut pass, target.scene_format, target.sample_count);
        let indices = opaque_order(items);
        self.draw_pass_indices(&mut pass, &target.pipelines, items, prepared, &indices);
    }

    /// Draws the procedural sky over the cleared target, before the geometry.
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
                        &self.shader,
                        format,
                        DEPTH_FORMAT,
                        sample_count,
                    )
                })
                .clone()
        };
        let state = lock(&self.uniforms);
        draw_skybox(pass, &pipeline, &state.global_bind_group);
    }

    fn encode_offscreen_transparent_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        items: &[DrawItem<'_>],
        prepared: &[PreparedDraw],
        indices: &[usize],
    ) {
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("offscreen-transparent"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.scene_view,
                depth_slice: None,
                resolve_target: target.resolve_view.as_ref(),
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &target.depth_view,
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
        self.draw_pass_indices(&mut pass, &target.pipelines, items, prepared, indices);
    }

    fn encode_offscreen_passes(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        target: &OffscreenTarget,
        passes: &FramePasses<'_>,
    ) {
        for graph_pass in passes.graph.passes() {
            match graph_pass.kind {
                RenderPassKind::Shadow => {
                    self.encode_shadow_pass(encoder, passes.items, passes.prepared);
                }
                RenderPassKind::Opaque => {
                    self.encode_offscreen_opaque_pass(
                        encoder,
                        target,
                        passes.items,
                        passes.prepared,
                    );
                }
                RenderPassKind::Transparent => {
                    let indices = transparent_order(passes.items, passes.view);
                    if !indices.is_empty() {
                        self.encode_offscreen_transparent_pass(
                            encoder,
                            target,
                            passes.items,
                            passes.prepared,
                            &indices,
                        );
                    }
                }
                RenderPassKind::Sprites => {
                    self.encode_sprite_pass_with_resolve(
                        encoder,
                        &[&target.scene_view],
                        &target.depth_view,
                        target.resolve_view.as_ref(),
                        passes.prepared_sprites,
                        &target.pipelines.sprite,
                        passes.items.len(),
                    );
                }
                RenderPassKind::UiOverlay => {
                    if !passes.post_enabled {
                        self.draw_canvas_items(
                            encoder,
                            &target.color_view,
                            OFFSCREEN_FORMAT,
                            target.size,
                            passes.canvas,
                        );
                        self.draw_text_overlay(
                            encoder,
                            &target.color_view,
                            OFFSCREEN_FORMAT,
                            target.size,
                            1.0,
                            passes.overlay,
                        );
                    }
                }
                RenderPassKind::CaptureIds => {}
            }
        }
    }

    fn encode_offscreen_post(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        graph: &RenderGraph,
        target: &OffscreenTarget,
        canvas: &[CanvasUiItem],
        overlay: &[TextOverlayItem],
    ) -> Result<(), RenderError> {
        self.encode_post_chain(
            encoder,
            graph.post_passes(),
            &target.color_view,
            OFFSCREEN_FORMAT,
            target.size,
        )?;
        self.draw_canvas_items(
            encoder,
            &target.color_view,
            OFFSCREEN_FORMAT,
            target.size,
            canvas,
        );
        self.draw_text_overlay(
            encoder,
            &target.color_view,
            OFFSCREEN_FORMAT,
            target.size,
            1.0,
            overlay,
        );
        Ok(())
    }

    fn read_offscreen_frame(
        &self,
        mut encoder: wgpu::CommandEncoder,
        target: &OffscreenTarget,
        width: u32,
        height: u32,
    ) -> Result<Rgba8, RenderError> {
        let bytes_per_row = align_up(u64::from(width) * 4, COPY_ROW_ALIGNMENT);
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("readback"),
            size: bytes_per_row * u64::from(height),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &target.color_texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(bytes_per_row as u32),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(Some(encoder.finish()));
        let data = self.read_buffer(&readback)?;
        Ok(rgba_from_readback(&data, width, height, bytes_per_row))
    }

    fn draw_canvas_items(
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

    fn draw_ui_rect_run(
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

    fn cached_ui_image(&self, pipeline: &TextPipeline, image: &Rgba8) -> GlyphResources {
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

    fn retained_ui_sprite(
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

    fn draw_ui_text_run(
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

    fn count_ui_text_draw(&self, text: &TextOverlayItem) {
        if !text.text.is_empty() && text.size_px > 0.0 {
            self.ui_draw_calls.fetch_add(1, Ordering::Relaxed);
        }
    }

    fn solid_ui_target<'a>(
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

    fn render_offscreen_items(
        &self,
        items: Vec<DrawItem<'_>>,
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
        canvas: &[CanvasUiItem],
    ) -> Result<Rgba8, RenderError> {
        self.render_offscreen_items_with_sprites(
            items,
            &self.sprites(),
            scene,
            size,
            overlay,
            canvas,
        )
    }

    pub fn render_retained_offscreen_with(
        &self,
        draws: &[RetainedDraw<'_>],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
        background: [f32; 3],
        size: (u32, u32),
    ) -> Result<Image, RenderError> {
        let scene = RenderScene {
            camera,
            view,
            light,
            background,
        };
        let items = retained_draw_items(draws);
        self.render_offscreen_items_with_sprites(items, &[], scene, size, &[], &[])
            .map(Image::from_rgba8)
    }

    fn render_offscreen_items_with_sprites(
        &self,
        items: Vec<DrawItem<'_>>,
        sprites: &[Sprite],
        scene: RenderScene<'_>,
        size: (u32, u32),
        overlay: &[TextOverlayItem],
        canvas: &[CanvasUiItem],
    ) -> Result<Rgba8, RenderError> {
        let (width, height) = size;
        if width == 0 || height == 0 {
            return Ok(Rgba8::new(width, height));
        }
        let shadows_enabled = self.prepare_shadow_map(width.max(height));
        let post_enabled = self.post_settings().enabled;
        let has_ui = !overlay.is_empty() || !canvas.is_empty();
        let graph = RenderGraph::offscreen(has_ui, shadows_enabled)
            .with_sprites(!sprites.is_empty())
            .with_post(if post_enabled {
                PostChain::bloom_tonemap()
            } else {
                PostChain::default()
            });
        let target = self.create_offscreen_target(width, height, scene.background)?;
        let (prepared, prepared_sprites) =
            self.prepare_draw_items(&items, sprites, scene.camera, scene.view, scene.light)?;
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("offscreen"),
            });
        let passes = FramePasses {
            graph: &graph,
            items: &items,
            prepared: &prepared,
            prepared_sprites: &prepared_sprites,
            view: scene.view,
            overlay,
            canvas,
            post_enabled,
        };
        self.encode_offscreen_passes(&mut encoder, &target, &passes);
        if post_enabled {
            self.encode_offscreen_post(&mut encoder, &graph, &target, canvas, overlay)?;
        }
        self.read_offscreen_frame(encoder, &target, width, height)
    }

    pub fn draw_rgba_to_view(
        &self,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        image: &Rgba8,
    ) -> Result<(), RenderError> {
        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor {
                label: Some("image"),
            });
        self.draw_rgba_overlay(&mut encoder, view, format, size, image)?;
        self.queue.submit(Some(encoder.finish()));
        Ok(())
    }

    fn image_target<'a>(
        &self,
        text: &'a mut TextState,
        format: wgpu::TextureFormat,
        image: &Rgba8,
    ) -> &'a mut ImageTarget {
        let target = text
            .image_targets
            .entry(format)
            .or_insert_with(|| ImageTarget {
                pipeline: TextPipeline::new(&self.device, format),
                resources: None,
                size: (0, 0),
            });
        if target.size != (image.width, image.height) {
            target.resources = Some(
                target
                    .pipeline
                    .upload_image(&self.device, &self.queue, image),
            );
            target.size = (image.width, image.height);
        } else if let Some(resources) = &target.resources {
            target
                .pipeline
                .write_image(&self.device, &self.queue, resources, image);
        }
        target
    }

    fn draw_rgba_overlay(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        image: &Rgba8,
    ) -> Result<(), RenderError> {
        if size.0 == 0 || size.1 == 0 || image.width == 0 || image.height == 0 {
            return Ok(());
        }
        let mut text = lock(&self.text);
        let target = self.image_target(&mut text, format, image);
        let Some(resources) = &target.resources else {
            return Ok(());
        };
        let quads = [TexturedQuad {
            x: 0.0,
            y: 0.0,
            width: size.0 as f32,
            height: size.1 as f32,
            uv: [0.0, 0.0, 1.0, 1.0],
            color: [1.0, 1.0, 1.0, 1.0],
        }];
        let frame = Rect {
            x: 0.0,
            y: 0.0,
            width: size.0 as f32,
            height: size.1 as f32,
        };
        let mut target_frame = TextFrame {
            encoder,
            view,
            frame,
            clip: frame,
        };
        target.pipeline.draw(
            &self.device,
            &self.queue,
            resources,
            &mut target_frame,
            &quads,
        );
        Ok(())
    }

    fn create_depth_texture(&self, width: u32, height: u32) -> wgpu::Texture {
        self.create_depth_texture_with_samples(width, height, 1)
    }

    fn create_depth_texture_with_samples(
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

    fn upload_mesh(
        &self,
        mesh: &Mesh,
        attributes: Option<&MeshAttributes>,
    ) -> Result<MeshBuffers, RenderError> {
        let mut vertex_data: Vec<f32> = Vec::with_capacity(mesh.positions.len() * VERTEX_FLOATS);
        for (index, position) in mesh.positions.iter().enumerate() {
            vertex_data.extend_from_slice(&[position.x, position.y, position.z]);
            let normal = mesh.normals.get(index).copied().unwrap_or(Vec3::ZERO);
            vertex_data.extend_from_slice(&[normal.x, normal.y, normal.z]);
            let uv = attributes
                .and_then(|attrs| attrs.uvs.get(index).copied())
                .unwrap_or([0.0, 0.0]);
            vertex_data.extend_from_slice(&[uv[0], uv[1]]);
            let tangent = attributes
                .and_then(|attrs| attrs.tangents.get(index).copied())
                .unwrap_or(Vec3::ZERO);
            vertex_data.extend_from_slice(&[tangent.x, tangent.y, tangent.z]);
            vertex_data.extend_from_slice(&[1.0, 1.0, 1.0, 1.0]);
        }
        let vertex_bytes = bytemuck::try_cast_slice::<f32, u8>(&vertex_data)
            .map_err(|_| RenderError::BufferCast("vertex"))?;
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh-vertices"),
            size: vertex_bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&vertex_buffer, 0, vertex_bytes);
        let index_bytes = bytemuck::try_cast_slice::<u32, u8>(&mesh.indices)
            .map_err(|_| RenderError::BufferCast("index"))?;
        let index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("mesh-indices"),
            size: index_bytes.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&index_buffer, 0, index_bytes);
        Ok(MeshBuffers {
            id: next_mesh_id(),
            vertices: vertex_buffer,
            indices: index_buffer,
            index_count: mesh.indices.len() as u32,
            bounds: Aabb::from_positions(&mesh.positions),
        })
    }

    fn cached_mesh(
        &self,
        mesh: &Mesh,
        attributes: Option<&MeshAttributes>,
    ) -> Result<Option<MeshBuffers>, RenderError> {
        if mesh.positions.is_empty() || mesh.indices.is_empty() {
            return Ok(None);
        }
        let key = MeshKey {
            mesh: std::ptr::from_ref(mesh) as usize,
            attributes: attributes.map_or(0, |attrs| std::ptr::from_ref(attrs) as usize),
            vertex_count: mesh.positions.len(),
            index_count: mesh.indices.len(),
            probe: mesh_probe(mesh, attributes),
        };
        let mut cache = lock(&self.cache);
        if let Some(cached) = cache.meshes.get(&key) {
            return Ok(Some(cached.clone()));
        }
        if cache.meshes.len() >= MAX_CACHED_RESOURCES {
            cache.meshes.clear();
        }
        let buffers = self.upload_mesh(mesh, attributes)?;
        cache.meshes.insert(key, buffers.clone());
        cache.mesh_uploads += 1;
        Ok(Some(buffers))
    }

    fn cached_material_bind_group(&self, material: &Material) -> wgpu::BindGroup {
        let key = material_key(material);
        let mut cache = lock(&self.cache);
        if let Some(cached) = cache.materials.get(&key) {
            return cached.clone();
        }
        if cache.materials.len() >= MAX_CACHED_RESOURCES {
            cache.materials.clear();
        }
        let bind_group = self.create_material_bind_group(material);
        cache.materials.insert(key, bind_group.clone());
        cache.material_uploads += 1;
        bind_group
    }

    /// Uploads an image as a sampled texture and fills its mip chain on the GPU.
    fn sampled_texture(
        &self,
        image: &Image,
        fallback: [u8; 4],
        format: wgpu::TextureFormat,
    ) -> wgpu::Texture {
        let width = image.width;
        let height = image.height;
        if width == 0 || height == 0 {
            return solid_texture(&self.device, &self.queue, fallback);
        }
        let levels = mip_level_count(width, height);
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("material-image"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: levels,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING
                | wgpu::TextureUsages::COPY_DST
                | wgpu::TextureUsages::COPY_SRC
                | wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        let mut rgba = Vec::with_capacity((width as usize) * (height as usize) * 4);
        for &[r, g, b] in &image.pixels {
            rgba.extend_from_slice(&[r, g, b, 255]);
        }
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            &rgba,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(width * 4),
                rows_per_image: Some(height),
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.mipmaps
            .generate(&self.device, &self.queue, &texture, format, levels);
        texture
    }

    fn create_material_bind_group(&self, material: &Material) -> wgpu::BindGroup {
        let albedo = match &material.albedo {
            Some(image) => self
                .sampled_texture(image, [255, 255, 255, 255], wgpu::TextureFormat::Rgba8Unorm)
                .create_view(&wgpu::TextureViewDescriptor::default()),
            None => solid_texture(&self.device, &self.queue, [255, 255, 255, 255])
                .create_view(&wgpu::TextureViewDescriptor::default()),
        };
        let normal = match &material.normal {
            Some(image) => self
                .sampled_texture(image, [128, 128, 255, 255], wgpu::TextureFormat::Rgba8Unorm)
                .create_view(&wgpu::TextureViewDescriptor::default()),
            None => solid_texture(&self.device, &self.queue, [128, 128, 255, 255])
                .create_view(&wgpu::TextureViewDescriptor::default()),
        };
        let emissive = match &material.emissive {
            Some(image) => self
                .sampled_texture(image, [0, 0, 0, 255], wgpu::TextureFormat::Rgba8Unorm)
                .create_view(&wgpu::TextureViewDescriptor::default()),
            None => solid_texture(&self.device, &self.queue, [0, 0, 0, 255])
                .create_view(&wgpu::TextureViewDescriptor::default()),
        };
        let metallic = material.metallic.clamp(0.0, 1.0);
        let smoothness = material.smoothness.clamp(0.0, 1.0);
        let alpha = effective_alpha(material);
        self.create_texture_bind_group(albedo, normal, emissive, [metallic, smoothness, alpha, 0.0])
    }

    fn cached_sprite_bind_group(&self, image: &Image) -> wgpu::BindGroup {
        let key = image_key(image);
        let mut cache = lock(&self.cache);
        if let Some(cached) = cache.sprite_textures.get(&key) {
            return cached.clone();
        }
        if cache.sprite_textures.len() >= MAX_CACHED_RESOURCES {
            cache.sprite_textures.clear();
        }
        let bind_group = self.create_sprite_bind_group(image);
        cache.sprite_textures.insert(key, bind_group.clone());
        bind_group
    }

    fn create_sprite_bind_group(&self, image: &Image) -> wgpu::BindGroup {
        let albedo = self
            .sampled_texture(image, [255, 255, 255, 255], wgpu::TextureFormat::Rgba8Unorm)
            .create_view(&wgpu::TextureViewDescriptor::default());
        let normal = solid_texture(&self.device, &self.queue, [128, 128, 255, 255])
            .create_view(&wgpu::TextureViewDescriptor::default());
        let emissive = solid_texture(&self.device, &self.queue, [0, 0, 0, 255])
            .create_view(&wgpu::TextureViewDescriptor::default());
        self.create_texture_bind_group(albedo, normal, emissive, [0.0, 0.0, 1.0, 0.0])
    }

    fn create_texture_bind_group(
        &self,
        albedo: wgpu::TextureView,
        normal: wgpu::TextureView,
        emissive: wgpu::TextureView,
        params: [f32; 4],
    ) -> wgpu::BindGroup {
        let params_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("material-params"),
            size: 16,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue
            .write_buffer(&params_buffer, 0, bytemuck::cast_slice::<f32, u8>(&params));
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("material"),
            layout: &self.material_layout,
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
                    resource: wgpu::BindingResource::Sampler(&self.material_sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: params_buffer.as_entire_binding(),
                },
            ],
        })
    }

    fn prepare_meshes(&self, items: &[DrawItem<'_>]) -> Result<Vec<PreparedDraw>, RenderError> {
        let mut prepared = Vec::with_capacity(items.len());
        for item in items {
            let mesh = self.cached_mesh(item.instance.mesh, item.attributes)?;
            let material_bind = item
                .material
                .map(|material| self.cached_material_bind_group(material));
            let material_id = match item.material {
                Some(material) => MaterialId::Key(material_key(material)),
                None => MaterialId::Default,
            };
            prepared.push(PreparedDraw {
                mesh,
                material_bind,
                material_id,
                visible: true,
                slot: item.slot,
            });
        }
        Ok(prepared)
    }

    fn prepare_sprite_runs(&self, sprites: &[Sprite]) -> Result<Vec<PreparedSprite>, RenderError> {
        let mut runs = Vec::with_capacity(sprites.len());
        let mut keys = HashSet::with_capacity(sprites.len());
        for range in texture_runs(sprites) {
            let run = &sprites[range.clone()];
            let key = sprite_run_key(run);
            let mesh = self.retained_sprite_run(key, run)?;
            let bind = self.cached_sprite_bind_group(&run[0].texture);
            runs.push(PreparedSprite { mesh, bind });
            keys.insert(key);
        }
        // Retaining only this frame's run keys bounds the map to the queued
        // sprites, so destroyed sprites free their buffers every prepare.
        lock(&self.cache)
            .sprite_runs
            .retain(|key, _| keys.contains(key));
        Ok(runs)
    }

    fn retained_sprite_run(
        &self,
        key: SpriteRunKey,
        run: &[Sprite],
    ) -> Result<MeshBuffers, RenderError> {
        let mut cache = lock(&self.cache);
        if let Some(cached) = cache.sprite_runs.get(&key) {
            return Ok(cached.clone());
        }
        if cache.sprite_runs.len() >= MAX_CACHED_RESOURCES {
            cache.sprite_runs.clear();
        }
        let buffers = self.upload_sprite_run(run)?;
        cache.sprite_runs.insert(key, buffers.clone());
        cache.sprite_run_uploads += 1;
        Ok(buffers)
    }

    fn upload_sprite_run(&self, run: &[Sprite]) -> Result<MeshBuffers, RenderError> {
        let (quad, quad_attributes) = &self.sprite_quad;
        let mut vertex_data: Vec<f32> = Vec::with_capacity(run.len() * 4 * VERTEX_FLOATS);
        let mut indices: Vec<u32> = Vec::with_capacity(run.len() * 6);
        for (quad_index, sprite) in run.iter().enumerate() {
            let base = (quad_index * 4) as u32;
            indices.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
            for corner in 0..4 {
                let world = sprite.model.transform_point(quad.positions[corner]);
                vertex_data.extend_from_slice(&[world.x, world.y, world.z]);
                vertex_data.extend_from_slice(&[0.0, 0.0, 0.0]);
                let uv = quad_attributes
                    .uvs
                    .get(corner)
                    .copied()
                    .unwrap_or([0.0, 0.0]);
                vertex_data.extend_from_slice(&uv);
                vertex_data.extend_from_slice(&[0.0, 0.0, 0.0]);
                vertex_data.extend_from_slice(&sprite.color);
            }
        }
        let vertex_bytes = bytemuck::try_cast_slice::<f32, u8>(&vertex_data)
            .map_err(|_| RenderError::BufferCast("vertex"))?;
        let vertex_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite-run-vertices"),
            size: vertex_bytes.len() as u64,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&vertex_buffer, 0, vertex_bytes);
        let index_bytes = bytemuck::try_cast_slice::<u32, u8>(&indices)
            .map_err(|_| RenderError::BufferCast("index"))?;
        let index_buffer = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("sprite-run-indices"),
            size: index_bytes.len() as u64,
            usage: wgpu::BufferUsages::INDEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        self.queue.write_buffer(&index_buffer, 0, index_bytes);
        Ok(MeshBuffers {
            id: next_mesh_id(),
            vertices: vertex_buffer,
            indices: index_buffer,
            index_count: indices.len() as u32,
            bounds: None,
        })
    }

    fn pack_globals(
        &self,
        view_proj: Mat4,
        view: Mat4,
        light: &DirectionalLight,
    ) -> [f32; GLOBAL_FLOATS] {
        let (shadow_settings, shadow_size) = {
            let shadow = lock(&self.shadow);
            (shadow.settings, shadow.current_size)
        };
        let (lights, ambient, environment) = {
            let lighting = lock(&self.lighting);
            (
                lighting.lights.clone(),
                lighting.ambient,
                lighting.environment,
            )
        };
        pack_globals_uniform(&PackGlobalsUniformParams {
            view_proj,
            camera_pos: camera_world_position(view),
            light,
            lights: &lights,
            ambient,
            shadow_settings,
            shadow_size,
            environment: &environment,
        })
    }

    fn write_globals(
        &self,
        state: &UniformState,
        view_proj: Mat4,
        view: Mat4,
        light: &DirectionalLight,
    ) {
        let globals = self.pack_globals(view_proj, view, light);
        self.queue
            .write_buffer(&state.buffer, 0, bytemuck::cast_slice::<f32, u8>(&globals));
        let lights_2d = lock(&self.lights_2d).clone();
        let packed_lights_2d = pack_lights_2d(&lights_2d);
        self.queue.write_buffer(
            &state.lights_2d_buffer,
            0,
            bytemuck::cast_slice::<f32, u8>(&packed_lights_2d),
        );
    }

    fn ensure_uniform_capacity(&self, state: &mut UniformState, needed: usize) {
        if state.capacity >= needed {
            return;
        }
        let capacity = needed.max(state.capacity * 2).max(1);
        let mut retained = std::mem::take(&mut state.retained);
        // The uniform buffer is replaced, so every live slot is written back once.
        retained.grow(capacity);
        *state = create_uniforms(
            &self.device,
            &self.global_layout,
            &self.instance_layout,
            capacity,
            retained,
        );
    }

    fn flush_retained(&self, state: &mut UniformState) -> RetainedUploadStats {
        let mut stats = RetainedUploadStats::default();
        for write in planned_object_writes(&state.retained) {
            let start = write.range.first as usize * SLOT_FLOATS;
            let end = start + write.range.count as usize * SLOT_FLOATS;
            self.queue.write_buffer(
                &state.buffer,
                write.byte_offset,
                bytemuck::cast_slice::<f32, u8>(&state.retained.staging()[start..end]),
            );
            state.retained.clear_pending(write.range);
            self.object_uploads.fetch_add(1, Ordering::Relaxed);
            self.object_upload_slots
                .fetch_add(write.range.count, Ordering::Relaxed);
            stats.ranges += 1;
            stats.slots += write.range.count as usize;
        }
        stats
    }

    pub fn update_retained_objects(
        &self,
        updates: &[RetainedObjectUpdate],
        removed: &[u32],
    ) -> Result<RetainedUploadStats, RenderError> {
        let mut state = lock(&self.uniforms);
        let needed = updates
            .iter()
            .map(|update| update.slot as usize + 1)
            .max()
            .unwrap_or(0);
        self.ensure_uniform_capacity(&mut state, needed);
        for slot in removed {
            state.retained.remove_slot(*slot as usize);
        }
        for update in updates {
            let constants =
                object_constants(update.model, update.color, update.alpha, update.object_id);
            state
                .retained
                .set_constants(update.slot as usize, &constants);
        }
        Ok(self.flush_retained(&mut state))
    }

    fn prepare_draw_items(
        &self,
        items: &[DrawItem<'_>],
        sprites: &[Sprite],
        camera: &Camera,
        view: Mat4,
        light: &DirectionalLight,
    ) -> Result<(Vec<PreparedDraw>, Vec<PreparedSprite>), RenderError> {
        let view_proj = camera.projection_matrix() * view;
        let mut prepared = self.prepare_meshes(items)?;
        let prepared_sprites = self.prepare_sprite_runs(sprites)?;
        let frustum = Frustum::from_view_projection(&view_proj);
        for (item, draw) in items.iter().zip(prepared.iter_mut()) {
            draw.visible = visible(
                draw.mesh.as_ref().and_then(|mesh| mesh.bounds.as_ref()),
                &item.instance.model,
                &frustum,
            );
        }
        let (plan, records) = plan_opaque_batches(items, &prepared);
        let batch_count = plan.len() as u32;
        let instance_count: u32 = plan.iter().map(|batch| batch.count).sum();
        {
            let mut instances = lock(&self.instances);
            instances.arena.update(&self.device, &self.queue, &records);
            instances.plan = plan;
        }
        self.opaque_batches.store(batch_count, Ordering::Relaxed);
        self.opaque_instances
            .store(instance_count, Ordering::Relaxed);
        let sprite_slot = items.len();
        let mut state = lock(&self.uniforms);
        let needed = items
            .iter()
            .map(|item| item.slot + 1)
            .max()
            .unwrap_or(0)
            .max(if sprites.is_empty() {
                0
            } else {
                sprite_slot + 1
            });
        self.ensure_uniform_capacity(&mut state, needed);
        self.write_globals(&state, view_proj, view, light);
        for item in items {
            let constants = object_constants(
                item.instance.model,
                item.instance.color,
                item.alpha,
                item.object_id,
            );
            state.retained.set_constants(item.slot, &constants);
        }
        if !sprites.is_empty() {
            state.retained.set_constants(
                sprite_slot,
                &object_constants(Mat4::identity(), [1.0, 1.0, 1.0], 1.0, 0),
            );
        }
        self.flush_retained(&mut state);
        Ok((prepared, prepared_sprites))
    }

    fn encode_shadow_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        _items: &[DrawItem<'_>],
        prepared: &[PreparedDraw],
    ) {
        // The uniform state is taken before the shadow state so every pass
        // locks the two in the same order.
        let state = lock(&self.uniforms);
        let shadow = lock(&self.shadow);
        let (plan, instances) = {
            let instances = lock(&self.instances);
            (instances.plan.clone(), instances.arena.buffer().clone())
        };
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
        pass.set_pipeline(&self.shadow_pipeline);
        pass.set_bind_group(0, &state.global_bind_group, &[]);
        pass.set_bind_group(1, &state.instance_bind_group, &[0]);
        for batch in &plan {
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

    /// Draws the opaque batches with the instanced pipelines.
    ///
    /// One batch is one instanced draw over the instances of every member, and
    /// the culled members are skipped without breaking the batch apart.
    fn draw_opaque_batches(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &Pipelines,
        prepared: &[PreparedDraw],
        state: &UniformState,
    ) {
        let (plan, instances) = {
            let instances = lock(&self.instances);
            (instances.plan.clone(), instances.arena.buffer().clone())
        };
        for batch in &plan {
            let Some(member) = batch.members.first() else {
                continue;
            };
            let Some(mesh) = &prepared[*member].mesh else {
                continue;
            };
            let pipeline = match (&pipelines.instanced, batch.key.lit) {
                (InstancedPipelines::Scene { lit, .. }, true) => lit,
                (InstancedPipelines::Scene { unlit, .. }, false) => unlit,
                (InstancedPipelines::Capture { lit, .. }, true) => lit,
                (InstancedPipelines::Capture { unlit, .. }, false) => unlit,
            };
            pass.set_pipeline(pipeline);
            let material_bind = prepared[*member]
                .material_bind
                .as_ref()
                .unwrap_or(&self.material_bind);
            pass.set_bind_group(2, material_bind, &[]);
            // The instanced pipelines keep the shared four-group layout, so the
            // per-object group stays bound even though the instance record
            // carries the transform and colour now.
            pass.set_bind_group(
                1,
                &state.instance_bind_group,
                &[object_slot_byte_offset(prepared[*member].slot) as u32],
            );
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_vertex_buffer(1, instances.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            let mut run: Option<u32> = None;
            for (position, member) in batch.members.iter().enumerate() {
                match (prepared[*member].visible, run) {
                    (true, None) => run = Some(position as u32),
                    (false, Some(first)) => {
                        pass.draw_indexed(
                            0..mesh.index_count,
                            0,
                            (batch.first + first)..(batch.first + position as u32),
                        );
                        run = None;
                    }
                    _ => {}
                }
            }
            if let Some(first) = run {
                pass.draw_indexed(
                    0..mesh.index_count,
                    0,
                    (batch.first + first)..(batch.first + batch.count),
                );
            }
        }
    }

    fn draw_pass_indices(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &Pipelines,
        items: &[DrawItem<'_>],
        prepared: &[PreparedDraw],
        indices: &[usize],
    ) {
        let state = lock(&self.uniforms);
        let shadow = lock(&self.shadow);
        pass.set_bind_group(0, &state.global_bind_group, &[]);
        pass.set_bind_group(3, &shadow.bind_group, &[]);
        if indices.iter().all(|index| items[*index].alpha >= 1.0) {
            self.draw_opaque_batches(pass, pipelines, prepared, &state);
            return;
        }
        for &index in indices {
            let item = &items[index];
            let mesh = match &prepared[index].mesh {
                Some(mesh) => mesh,
                None => continue,
            };
            if !prepared[index].visible {
                continue;
            }
            pass.set_bind_group(
                1,
                &state.instance_bind_group,
                &[object_slot_byte_offset(prepared[index].slot) as u32],
            );
            let material_bind = prepared[index]
                .material_bind
                .as_ref()
                .unwrap_or(&self.material_bind);
            pass.set_bind_group(2, material_bind, &[]);
            let pipeline = match (item.instance.lit, item.alpha < 1.0) {
                (true, true) => &pipelines.lit_blend,
                (true, false) => &pipelines.lit,
                (false, true) => &pipelines.unlit_blend,
                (false, false) => &pipelines.unlit,
            };
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, mesh.vertices.slice(..));
            pass.set_index_buffer(mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..mesh.index_count, 0, 0..1);
        }
    }

    fn encode_sprite_pass(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_views: &[&wgpu::TextureView],
        depth_view: &wgpu::TextureView,
        prepared: &[PreparedSprite],
        pipeline: &wgpu::RenderPipeline,
        instance_base: usize,
    ) {
        self.encode_sprite_pass_with_resolve(
            encoder,
            color_views,
            depth_view,
            None,
            prepared,
            pipeline,
            instance_base,
        );
    }

    fn encode_sprite_pass_with_resolve(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color_views: &[&wgpu::TextureView],
        depth_view: &wgpu::TextureView,
        resolve_target: Option<&wgpu::TextureView>,
        prepared: &[PreparedSprite],
        pipeline: &wgpu::RenderPipeline,
        instance_base: usize,
    ) {
        if prepared.is_empty() {
            return;
        }
        let state = lock(&self.uniforms);
        let shadow = lock(&self.shadow);
        let attachments: Vec<Option<wgpu::RenderPassColorAttachment>> = color_views
            .iter()
            .map(|view| {
                Some(wgpu::RenderPassColorAttachment {
                    view,
                    depth_slice: None,
                    resolve_target,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Load,
                        store: wgpu::StoreOp::Store,
                    },
                })
            })
            .collect();
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("sprites"),
            color_attachments: &attachments,
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: depth_view,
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
        pass.set_pipeline(pipeline);
        pass.set_bind_group(0, &state.global_bind_group, &[]);
        pass.set_bind_group(3, &shadow.bind_group, &[]);
        let slot = object_slot_byte_offset(instance_base) as u32;
        pass.set_bind_group(1, &state.instance_bind_group, &[slot]);
        for sprite in prepared {
            pass.set_bind_group(2, &sprite.bind, &[]);
            pass.set_vertex_buffer(0, sprite.mesh.vertices.slice(..));
            pass.set_index_buffer(sprite.mesh.indices.slice(..), wgpu::IndexFormat::Uint32);
            pass.draw_indexed(0..sprite.mesh.index_count, 0, 0..1);
        }
    }

    fn read_buffer(&self, buffer: &wgpu::Buffer) -> Result<Vec<u8>, RenderError> {
        let slice = buffer.slice(..);
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            let _ = sender.send(result);
        });
        self.device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| RenderError::Poll(error.to_string()))?;
        let mapped = receiver
            .recv()
            .map_err(|_| RenderError::Readback("map callback was dropped".to_string()))?;
        mapped.map_err(|_| RenderError::Readback("buffer map was rejected".to_string()))?;
        let view = slice
            .get_mapped_range()
            .map_err(|error| RenderError::Readback(error.to_string()))?;
        let data = view.to_vec();
        drop(view);
        buffer.unmap();
        Ok(data)
    }
}

#[derive(Clone)]
struct MeshBuffers {
    id: u64,
    vertices: wgpu::Buffer,
    indices: wgpu::Buffer,
    index_count: u32,
    bounds: Option<Aabb>,
}

/// Identity of one uploaded mesh, used to batch equal meshes together.
fn next_mesh_id() -> u64 {
    static MESH_ID: AtomicU64 = AtomicU64::new(1);
    MESH_ID.fetch_add(1, Ordering::Relaxed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MeshKey {
    mesh: usize,
    attributes: usize,
    vertex_count: usize,
    index_count: usize,
    probe: u64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct ImageKey {
    width: u32,
    height: u32,
    pixels: usize,
    len: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct MaterialKey {
    albedo: Option<ImageKey>,
    normal: Option<ImageKey>,
    emissive: Option<ImageKey>,
    metallic: u32,
    smoothness: u32,
    alpha: u32,
    blend: u8,
}

struct PreparedDraw {
    mesh: Option<MeshBuffers>,
    material_bind: Option<wgpu::BindGroup>,
    material_id: MaterialId,
    visible: bool,
    slot: usize,
}

struct PreparedSprite {
    mesh: MeshBuffers,
    bind: wgpu::BindGroup,
}

/// Identifies one retained sprite-run: the texture the run batches under,
/// its length, and the ordered model+color content of every sprite in it.
/// Sorting fields are excluded because they never reach run geometry.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct SpriteRunKey {
    texture: usize,
    length: usize,
    probe: u64,
}

fn sprite_run_key(run: &[Sprite]) -> SpriteRunKey {
    let mut probe = 0xcbf2_9ce4_8422_2325u64;
    for sprite in run {
        probe = hash_probe(probe, &sprite.model.data);
        probe = hash_probe(probe, &sprite.color);
    }
    SpriteRunKey {
        texture: Arc::as_ptr(&run[0].texture) as usize,
        length: run.len(),
        probe,
    }
}

#[derive(Default)]
struct ResourceCache {
    meshes: HashMap<MeshKey, MeshBuffers>,
    materials: HashMap<MaterialKey, wgpu::BindGroup>,
    sprite_textures: HashMap<ImageKey, wgpu::BindGroup>,
    sprite_runs: HashMap<SpriteRunKey, MeshBuffers>,
    ui_textures: HashMap<Rgba8Key, GlyphResources>,
    mesh_uploads: u32,
    material_uploads: u32,
    sprite_run_uploads: u32,
    ui_texture_uploads: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
struct Rgba8Key {
    width: u32,
    height: u32,
    probe: u64,
    len: usize,
}

fn rgba8_key(image: &Rgba8) -> Rgba8Key {
    let mut probe = 0xcbf2_9ce4_8422_2325u64;
    for chunk in image.pixels.chunks_exact(4) {
        let texel = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
        probe ^= u64::from(texel);
        probe = probe.wrapping_mul(0x0000_0100_0000_01b3);
    }
    Rgba8Key {
        width: image.width,
        height: image.height,
        probe,
        len: image.pixels.len(),
    }
}

fn image_key(image: &Image) -> ImageKey {
    ImageKey {
        width: image.width,
        height: image.height,
        pixels: image.pixels.as_ptr() as usize,
        len: image.pixels.len(),
    }
}

fn rgba8_image_key(image: &Rgba8) -> ImageKey {
    ImageKey {
        width: image.width,
        height: image.height,
        pixels: image.pixels.as_ptr() as usize,
        len: image.pixels.len(),
    }
}

fn material_key(material: &Material) -> MaterialKey {
    MaterialKey {
        albedo: material.albedo.as_ref().map(image_key),
        normal: material.normal.as_ref().map(image_key),
        emissive: material.emissive.as_ref().map(image_key),
        metallic: material.metallic.clamp(0.0, 1.0).to_bits(),
        smoothness: material.smoothness.clamp(0.0, 1.0).to_bits(),
        alpha: effective_alpha(material).to_bits(),
        blend: match &material.blend {
            BlendMode::Opaque => 0,
            BlendMode::Blend => 1,
        },
    }
}

fn hash_probe(hash: u64, values: &[f32]) -> u64 {
    let mut hash = hash;
    for value in values {
        hash ^= u64::from(value.to_bits());
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    hash
}

fn mesh_probe(mesh: &Mesh, attributes: Option<&MeshAttributes>) -> u64 {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    if let Some(position) = mesh.positions.first() {
        hash = hash_probe(hash, &[position.x, position.y, position.z]);
    }
    if let Some(position) = mesh.positions.last() {
        hash = hash_probe(hash, &[position.x, position.y, position.z]);
    }
    hash ^= u64::from(mesh.indices.first().copied().unwrap_or(0));
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    hash ^= u64::from(mesh.indices.last().copied().unwrap_or(0));
    hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    if let Some(attributes) = attributes {
        if let Some(uv) = attributes.uvs.first() {
            hash = hash_probe(hash, uv);
        }
        if let Some(uv) = attributes.uvs.last() {
            hash = hash_probe(hash, uv);
        }
    }
    hash
}

struct DrawItem<'a> {
    instance: GpuInstance<'a>,
    attributes: Option<&'a MeshAttributes>,
    material: Option<&'a Material>,
    alpha: f32,
    object_id: u32,
    slot: usize,
}

fn plain_draw_items<'a>(instances: &[GpuInstance<'a>]) -> Vec<DrawItem<'a>> {
    instances
        .iter()
        .enumerate()
        .map(|(slot, instance)| DrawItem {
            instance: *instance,
            attributes: None,
            material: None,
            alpha: 1.0,
            object_id: 0,
            slot,
        })
        .collect()
}

fn material_draw_items<'a>(instances: &[GpuMaterialInstance<'a>]) -> Vec<DrawItem<'a>> {
    instances
        .iter()
        .enumerate()
        .map(|(slot, instance)| DrawItem {
            instance: GpuInstance {
                mesh: instance.mesh,
                model: instance.model,
                color: instance.color,
                lit: true,
            },
            attributes: instance.attributes,
            material: Some(instance.material),
            alpha: effective_alpha(instance.material),
            object_id: 0,
            slot,
        })
        .collect()
}

fn capture_draw_items<'a>(instances: &[CaptureInstance<'a>]) -> Vec<DrawItem<'a>> {
    instances
        .iter()
        .enumerate()
        .map(|(slot, instance)| DrawItem {
            instance: GpuInstance {
                mesh: instance.mesh,
                model: instance.model,
                color: instance.color,
                lit: instance.lit,
            },
            attributes: None,
            material: None,
            alpha: 1.0,
            object_id: (slot + 1) as u32,
            slot,
        })
        .collect()
}

fn retained_draw_items<'a>(draws: &[RetainedDraw<'a>]) -> Vec<DrawItem<'a>> {
    draws
        .iter()
        .map(|draw| DrawItem {
            instance: GpuInstance {
                mesh: draw.instance.mesh,
                model: draw.instance.model,
                color: draw.instance.color,
                lit: true,
            },
            attributes: draw.instance.attributes,
            material: Some(draw.instance.material),
            alpha: effective_alpha(draw.instance.material),
            object_id: draw.object_id,
            slot: draw.slot as usize,
        })
        .collect()
}

/// Byte offset of a retained object slot in the scene uniform buffer.
///
/// Every slot owns one 256-byte uniform slot, so the slot to dynamic offset
/// mapping never depends on the uniform buffer capacity.
fn object_slot_byte_offset(slot: usize) -> u64 {
    GLOBAL_SLOT + UNIFORM_SLOT * slot as u64
}

/// One aligned object-range write the queue receives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ObjectWrite {
    range: SlotRange,
    byte_offset: u64,
}

/// The object-range writes the pending slots produce.
fn planned_object_writes(slots: &RetainedSlots) -> Vec<ObjectWrite> {
    slots
        .pending_ranges()
        .into_iter()
        .map(|range| ObjectWrite {
            byte_offset: object_slot_byte_offset(range.first as usize),
            range,
        })
        .collect()
}

fn opaque_order(items: &[DrawItem<'_>]) -> Vec<usize> {
    items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| (item.alpha >= 1.0).then_some(index))
        .collect()
}

fn transparent_order(items: &[DrawItem<'_>], view: Mat4) -> Vec<usize> {
    let mut translucent: Vec<usize> = items
        .iter()
        .enumerate()
        .filter_map(|(index, item)| (item.alpha < 1.0).then_some(index))
        .collect();
    translucent.sort_by(|&a, &b| {
        let depth_a = view
            .mul_mat4(&items[a].instance.model)
            .transform_point(Vec3::ZERO)
            .z;
        let depth_b = view
            .mul_mat4(&items[b].instance.model)
            .transform_point(Vec3::ZERO)
            .z;
        depth_a
            .partial_cmp(&depth_b)
            .unwrap_or(std::cmp::Ordering::Equal)
    });
    translucent
}

fn create_uniforms(
    device: &wgpu::Device,
    global_layout: &wgpu::BindGroupLayout,
    instance_layout: &wgpu::BindGroupLayout,
    capacity: usize,
    retained: RetainedSlots,
) -> UniformState {
    let buffer = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("scene-uniforms"),
        size: GLOBAL_SLOT + UNIFORM_SLOT * (capacity as u64).max(1),
        usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let lights_2d_buffer = create_lights_2d_buffer(device);
    let global_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("globals"),
        layout: global_layout,
        entries: &[
            wgpu::BindGroupEntry {
                binding: 0,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new((GLOBAL_FLOATS * 4) as u64),
                }),
            },
            wgpu::BindGroupEntry {
                binding: 1,
                resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                    buffer: &lights_2d_buffer,
                    offset: 0,
                    size: wgpu::BufferSize::new(LIGHTS_2D_BYTES),
                }),
            },
        ],
    });
    let instance_bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
        label: Some("instance"),
        layout: instance_layout,
        entries: &[wgpu::BindGroupEntry {
            binding: 0,
            resource: wgpu::BindingResource::Buffer(wgpu::BufferBinding {
                buffer: &buffer,
                offset: 0,
                size: wgpu::BufferSize::new((INSTANCE_FLOATS * 4) as u64),
            }),
        }],
    });
    UniformState {
        buffer,
        capacity,
        global_bind_group,
        instance_bind_group,
        lights_2d_buffer,
        retained,
    }
}

fn rgba_from_readback(data: &[u8], width: u32, height: u32, bytes_per_row: u64) -> Rgba8 {
    let mut image = Rgba8::new(width, height);
    let width = width as usize;
    let height = height as usize;
    let bytes_per_row = bytes_per_row as usize;
    let row_bytes = width * 4;
    let pixels = &mut image.pixels;
    for y in 0..height {
        let row_start = y * bytes_per_row;
        if row_start >= data.len() {
            break;
        }
        let available = ((data.len() - row_start).min(row_bytes)) / 4 * 4;
        let source = &data[row_start..row_start + available];
        let target = &mut pixels[y * row_bytes..y * row_bytes + available];
        for (pixel, texel) in target.chunks_exact_mut(4).zip(source.chunks_exact(4)) {
            pixel[0] = texel[0];
            pixel[1] = texel[1];
            pixel[2] = texel[2];
            pixel[3] = 255;
        }
    }
    image
}

#[cfg(test)]
#[path = "gpu_tests.rs"]
mod tests;

#[cfg(test)]
mod msaa_tests {
    use super::*;
    use crate::camera::look_at;
    use crate::mesh::cube;

    fn mean_channel_error(left: &[u8], right: &[u8]) -> f32 {
        if left.is_empty() || left.len() != right.len() {
            return f32::MAX;
        }
        let total: u64 = left
            .iter()
            .zip(right.iter())
            .map(|(a, b)| u64::from(a.abs_diff(*b)))
            .sum();
        total as f32 / left.len() as f32
    }

    #[test]
    fn a_multisampled_offscreen_target_resolves_the_scene_it_draws() -> Result<(), RenderError> {
        let Ok(renderer) = Renderer::new() else {
            eprintln!("skipping GPU test, no GPU device available");
            return Ok(());
        };
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let view = look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let light = DirectionalLight {
            direction: Vec3::new(0.4, 0.7, 0.6),
            color: [1.0, 1.0, 1.0],
            intensity: 0.8,
        };
        let mesh = cube(1.5);
        let instances = [GpuInstance {
            mesh: &mesh,
            model: Mat4::identity(),
            color: [1.0, 1.0, 1.0],
            lit: true,
        }];
        renderer.set_skybox_settings(SkyboxSettings {
            enabled: true,
            ..SkyboxSettings::default()
        });
        let scene = RenderScene {
            camera: &camera,
            view,
            light: &light,
            background: [0.05, 0.05, 0.08],
        };
        renderer.set_sample_count(1);
        let single = renderer.render_offscreen_rgba_with_overlay(&instances, scene, (64, 64), &[])?;
        renderer.set_sample_count(4);
        let scope = renderer.device().push_error_scope(wgpu::ErrorFilter::Validation);
        let multisampled = renderer.render_offscreen_rgba_with_overlay(&instances, scene, (64, 64), &[])?;
        let validation = pollster::block_on(scope.pop());
        assert!(
            validation.is_none(),
            "the multisampled frame must not raise a validation error: {validation:?}"
        );
        let mean_error = mean_channel_error(&single.pixels, &multisampled.pixels);
        assert!(
            mean_error <= GPU_CPU_MEAN_ERROR_TOLERANCE,
            "the multisampled resolve mean error {mean_error} exceeds tolerance {GPU_CPU_MEAN_ERROR_TOLERANCE}"
        );
        assert_ne!(
            single.pixels, multisampled.pixels,
            "the multisampled resolve must antialias the silhouette the single-sample render leaves hard"
        );
        Ok(())
    }
}

#[cfg(test)]
mod cull_tests {
    use super::*;
    use crate::camera::look_at;
    use crate::mesh::cube;

    #[test]
    fn prepare_draw_items_culls_offscreen_instances() -> Result<(), RenderError> {
        let Ok(renderer) = Renderer::new() else {
            eprintln!("skipping GPU test, no GPU device available");
            return Ok(());
        };
        let camera = Camera::perspective(60.0, 1.0, 0.1, 100.0);
        let view = look_at(
            Vec3::new(0.0, 0.0, 5.0),
            Vec3::new(0.0, 0.0, 0.0),
            Vec3::new(0.0, 1.0, 0.0),
        );
        let light = DirectionalLight {
            direction: Vec3::new(0.0, 0.0, -1.0),
            color: [1.0, 1.0, 1.0],
            intensity: 1.0,
        };
        let mesh = cube(0.5);
        let instances = [
            GpuInstance {
                mesh: &mesh,
                model: Mat4::identity(),
                color: [1.0, 1.0, 1.0],
                lit: false,
            },
            GpuInstance {
                mesh: &mesh,
                model: Mat4::from_cols_array([
                    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0e6,
                    1.0,
                ]),
                color: [1.0, 1.0, 1.0],
                lit: false,
            },
        ];
        let items = plain_draw_items(&instances);
        let (prepared, _) = renderer.prepare_draw_items(&items, &[], &camera, view, &light)?;
        assert!(prepared[0].visible);
        assert!(!prepared[1].visible);
        Ok(())
    }
}
