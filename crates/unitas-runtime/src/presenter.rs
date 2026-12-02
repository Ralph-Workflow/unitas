use std::collections::HashMap;
use std::fmt;
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;
#[cfg(feature = "device")]
use std::time::Instant;

macro_rules! ffi_export {
    (pub extern "C" fn $name:ident($($arg:ident : $arg_ty:ty),* $(,)?) $(-> $ret:ty)? $body:block) => {
        #[unsafe(export_name = stringify!($name))]
        pub extern "C" fn $name($($arg : $arg_ty),*) $(-> $ret)? {
            #[used]
            static KEEP: extern "C" fn($($arg_ty),*) $(-> $ret)? = $name;
            $body
        }
    };
}

use unitas_asset::project_settings::QualityLevel;
use unitas_asset::urp_pipeline::{
    PipelineAssetKind, UrpPipelineAsset, UrpRendererData, UrpRenderingMode,
};
#[cfg(feature = "device")]
use unitas_audio::output::DeviceOutput;
use unitas_core::{ChangeKind, EntityId, Transform, rotate_vector};
use unitas_render::{
    BlendMode, Camera, DEFAULT_MATERIAL, DirectionalLight, GpuMaterialInstance, Image, Light2D,
    Mat4, Material, Mesh, MeshAttributes, PostSettings, RenderError, RenderScene, Renderer,
    ShadowSettings, SurfaceFrame, TextOverlayItem, Vec3, cull::Frustum, gpu::GpuLight, look_at,
};
#[cfg(feature = "device")]
use winit::window::Window;

use crate::Runtime;
use crate::canvas_gpu::canvas_ui_items;
#[cfg(feature = "device")]
use crate::input::InputState;
use crate::runtime::{RenderCameraParams, RenderLight, RenderMaterial};

#[cfg(feature = "device")]
const DEFAULT_AUDIO_SAMPLE_RATE: u32 = 44_100;

pub const DESKTOP_QUALITY_TARGET_GROUP: &str = "Standalone";
pub const WEB_QUALITY_TARGET_GROUP: &str = "WebGL";
pub const DEFAULT_DISPLAY_WIDTH: u32 = 1280;
pub const DEFAULT_DISPLAY_HEIGHT: u32 = 720;

/// Mixes one produced frame into the desktop producer's reused output buffer.
///
/// The desktop device presenter keeps one output buffer across frames and
/// mixes every produced frame into it, so a steady frame budget performs no
/// allocator event per produced frame.
#[cfg(any(test, feature = "device"))]
pub(crate) fn mix_desktop_frame_into_reused_buffer(
    buffer: &mut Vec<f32>,
    sample_count: usize,
    runtime: &mut Runtime,
) {
    buffer.resize(sample_count, 0.0);
    runtime.audio_mut().mix_into(buffer);
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DisplaySettingsState {
    width: u32,
    height: u32,
    full_screen: bool,
    v_sync_count: u32,
    target_frame_rate: i32,
    quality_level: usize,
    quit_requested: bool,
    pending_window_reconfigure: Option<(u32, u32, bool)>,
    pending_v_sync_count: Option<u32>,
    pending_quality_level: Option<usize>,
}

impl Default for DisplaySettingsState {
    fn default() -> Self {
        Self::new(
            DEFAULT_DISPLAY_WIDTH,
            DEFAULT_DISPLAY_HEIGHT,
            false,
            1,
            -1,
            0,
        )
    }
}

impl DisplaySettingsState {
    pub fn new(
        width: u32,
        height: u32,
        full_screen: bool,
        v_sync_count: u32,
        target_frame_rate: i32,
        quality_level: usize,
    ) -> Self {
        Self {
            width: width.max(1),
            height: height.max(1),
            full_screen,
            v_sync_count,
            target_frame_rate,
            quality_level,
            quit_requested: false,
            pending_window_reconfigure: None,
            pending_v_sync_count: None,
            pending_quality_level: None,
        }
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn full_screen(&self) -> bool {
        self.full_screen
    }

    pub fn v_sync_count(&self) -> u32 {
        self.v_sync_count
    }

    pub fn target_frame_rate(&self) -> i32 {
        self.target_frame_rate
    }

    pub fn quality_level(&self) -> usize {
        self.quality_level
    }

    pub fn quit_requested(&self) -> bool {
        self.quit_requested
    }

    pub fn set_resolution(&mut self, width: u32, height: u32, full_screen: bool) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        self.width = width;
        self.height = height;
        self.full_screen = full_screen;
        self.pending_window_reconfigure = Some((width, height, full_screen));
        true
    }

    pub fn record_observed_size(&mut self, width: u32, height: u32) {
        if width > 0 && height > 0 {
            self.width = width;
            self.height = height;
        }
    }

    pub fn set_full_screen(&mut self, full_screen: bool) {
        self.full_screen = full_screen;
        self.pending_window_reconfigure = Some((self.width, self.height, full_screen));
    }

    pub fn set_v_sync_count(&mut self, v_sync_count: u32) {
        self.v_sync_count = v_sync_count;
        self.pending_v_sync_count = Some(v_sync_count);
    }

    pub fn set_target_frame_rate(&mut self, target_frame_rate: i32) {
        self.target_frame_rate = target_frame_rate;
    }

    pub fn set_quality_level(&mut self, quality_level: usize) {
        self.quality_level = quality_level;
        self.pending_quality_level = Some(quality_level);
    }

    pub fn sync_from_runtime(
        &mut self,
        runtime: &Runtime,
        width: u32,
        height: u32,
        full_screen: bool,
    ) {
        if width > 0 && height > 0 {
            self.width = width;
            self.height = height;
        }
        self.full_screen = full_screen;
        self.v_sync_count = v_sync_count_for_runtime(runtime);
        if let Some(index) = quality_level_index_for_runtime(runtime) {
            self.quality_level = index;
        }
        self.pending_window_reconfigure = None;
        self.pending_v_sync_count = None;
        self.pending_quality_level = None;
        self.quit_requested = false;
    }

    pub fn request_quit(&mut self) {
        self.quit_requested = true;
    }

    pub fn clear_quit_request(&mut self) {
        self.quit_requested = false;
    }

    pub fn take_pending_window_reconfigure(&mut self) -> Option<(u32, u32, bool)> {
        self.pending_window_reconfigure.take()
    }

    pub fn take_pending_v_sync_count(&mut self) -> Option<u32> {
        self.pending_v_sync_count.take()
    }

    pub fn take_pending_quality_level(&mut self) -> Option<usize> {
        self.pending_quality_level.take()
    }

    pub fn frame_interval(&self) -> Option<Duration> {
        frame_pacing_interval(self.target_frame_rate, self.v_sync_count)
    }
}

pub fn frame_pacing_interval(target_frame_rate: i32, v_sync_count: u32) -> Option<Duration> {
    if v_sync_count == 0 && target_frame_rate > 0 {
        Some(Duration::from_secs_f64(1.0 / f64::from(target_frame_rate)))
    } else {
        None
    }
}

pub fn quality_level_index_for_runtime(runtime: &Runtime) -> Option<usize> {
    if runtime.quality_settings.levels.is_empty() {
        return None;
    }
    let index = runtime
        .quality_settings
        .per_platform_default_quality
        .iter()
        .find_map(|(platform, level_index)| {
            (platform == DESKTOP_QUALITY_TARGET_GROUP).then_some(*level_index)
        })
        .unwrap_or(runtime.quality_settings.current_quality);
    (index < runtime.quality_settings.levels.len()).then_some(index)
}

static GLOBAL_DISPLAY_SETTINGS: OnceLock<Mutex<DisplaySettingsState>> = OnceLock::new();

pub fn global_display_settings() -> &'static Mutex<DisplaySettingsState> {
    GLOBAL_DISPLAY_SETTINGS.get_or_init(|| Mutex::new(DisplaySettingsState::default()))
}

pub fn with_display_settings<R>(action: impl FnOnce(&mut DisplaySettingsState) -> R) -> R {
    let mutex = global_display_settings();
    let mut guard = match mutex.lock() {
        Ok(guard) => guard,
        Err(poisoned) => poisoned.into_inner(),
    };
    action(&mut guard)
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_reset() -> i32 {
    with_display_settings(|state| {
        *state = DisplaySettingsState::default();
        0
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_set_resolution(
    width: u32,
    height: u32,
    full_screen: u32,
) -> i32 {
    with_display_settings(|state| {
        if state.set_resolution(width, height, full_screen != 0) {
            0
        } else {
            -2
        }
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_width() -> u32 {
    with_display_settings(|state| state.width())
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_height() -> u32 {
    with_display_settings(|state| state.height())
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_set_full_screen(full_screen: u32) -> i32 {
    with_display_settings(|state| {
        state.set_full_screen(full_screen != 0);
        0
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_full_screen() -> u32 {
    with_display_settings(|state| u32::from(state.full_screen()))
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_set_v_sync_count(v_sync_count: u32) -> i32 {
    with_display_settings(|state| {
        state.set_v_sync_count(v_sync_count);
        0
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_v_sync_count() -> u32 {
    with_display_settings(|state| state.v_sync_count())
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_set_target_frame_rate(target_frame_rate: i32) -> i32 {
    with_display_settings(|state| {
        state.set_target_frame_rate(target_frame_rate);
        0
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_target_frame_rate() -> i32 {
    with_display_settings(|state| state.target_frame_rate())
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_set_quality_level(index: u32) -> i32 {
    with_display_settings(|state| {
        state.set_quality_level(index as usize);
        0
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_quality_level() -> u32 {
    with_display_settings(|state| state.quality_level() as u32)
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_request_quit() -> i32 {
    with_display_settings(|state| {
        state.request_quit();
        0
    })
}
}

ffi_export! {
pub extern "C" fn unitas_runtime_display_quit_requested() -> u32 {
    with_display_settings(|state| u32::from(state.quit_requested()))
}
}

pub fn shadow_settings_for_quality(level: &QualityLevel) -> ShadowSettings {
    ShadowSettings {
        enabled: level.shadows != 0,
        soft: level.shadows == 2,
        resolution_index: level.shadow_resolution,
        distance: level.shadow_distance as f32,
    }
}

pub fn shadow_settings_for_runtime(runtime: &Runtime) -> ShadowSettings {
    runtime
        .quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP)
        .map_or_else(ShadowSettings::disabled, shadow_settings_for_quality)
}
pub fn post_settings_for_quality(level: &QualityLevel) -> PostSettings {
    PostSettings {
        enabled: level.anti_aliasing >= 2,
        ..PostSettings::default()
    }
}
pub fn post_settings_for_runtime(runtime: &Runtime) -> PostSettings {
    runtime
        .quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP)
        .map_or_else(PostSettings::default, post_settings_for_quality)
}

#[derive(Debug, Clone, PartialEq)]
pub enum EffectiveRenderPipeline {
    BuiltIn,
    Urp { asset: UrpPipelineAsset },
    OtherPipelineAsset { guid: String },
    Unresolved { guid: String },
}

pub fn effective_render_pipeline(
    runtime: &Runtime,
    quality_level: usize,
) -> EffectiveRenderPipeline {
    let guid = runtime
        .quality_settings()
        .levels
        .get(quality_level)
        .and_then(|level| level.custom_render_pipeline_guid.clone())
        .or_else(|| {
            runtime
                .graphics_settings()
                .and_then(|settings| settings.custom_render_pipeline_guid())
        });
    match guid {
        None => EffectiveRenderPipeline::BuiltIn,
        Some(guid) => match runtime
            .render_pipeline_assets()
            .iter()
            .find(|asset| asset.guid == guid)
        {
            Some(imported) => match &imported.kind {
                PipelineAssetKind::UrpPipelineAsset(asset) => EffectiveRenderPipeline::Urp {
                    asset: asset.clone(),
                },
                _ => EffectiveRenderPipeline::OtherPipelineAsset { guid },
            },
            None => EffectiveRenderPipeline::Unresolved { guid },
        },
    }
}

/// The renderer data the pipeline asset's default renderer index names.
pub fn urp_renderer_data<'a>(
    runtime: &'a Runtime,
    asset: &UrpPipelineAsset,
) -> Option<&'a UrpRendererData> {
    usize::try_from(asset.default_renderer_index)
        .ok()
        .and_then(|index| asset.renderer_data_guids.get(index))
        .and_then(|guid| guid.as_ref())
        .and_then(|guid| {
            runtime
                .render_pipeline_assets()
                .iter()
                .find(|imported| &imported.guid == guid)
        })
        .and_then(|imported| match &imported.kind {
            PipelineAssetKind::UrpRendererData(data) => Some(data),
            _ => None,
        })
}

/// The sample count the effective pipeline asks the renderer for. A Deferred
/// pipeline does not use MSAA, so it renders single-sampled.
pub fn msaa_sample_count_for_runtime(runtime: &Runtime) -> u32 {
    let Some(level) = quality_level_index_for_runtime(runtime) else {
        return 1;
    };
    let EffectiveRenderPipeline::Urp { asset } = effective_render_pipeline(runtime, level) else {
        return 1;
    };
    if asset.msaa_sample_count <= 1 {
        return 1;
    }
    let deferred = urp_renderer_data(runtime, &asset)
        .is_some_and(|data| data.rendering_mode == UrpRenderingMode::Deferred);
    if deferred {
        return 1;
    }
    asset.msaa_sample_count
}

pub fn v_sync_count_for_runtime(runtime: &Runtime) -> u32 {
    runtime
        .quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP)
        .map_or(1, |level| level.v_sync_count)
}

pub fn set_runtime_quality_level(runtime: &mut Runtime, index: usize) -> Option<&QualityLevel> {
    if index >= runtime.quality_settings.levels.len() {
        return None;
    }
    runtime.quality_settings.current_quality = index;
    let mut updated = false;
    for (platform, level_index) in &mut runtime.quality_settings.per_platform_default_quality {
        if platform == DESKTOP_QUALITY_TARGET_GROUP {
            *level_index = index;
            updated = true;
        }
    }
    if !updated {
        runtime
            .quality_settings
            .per_platform_default_quality
            .push((DESKTOP_QUALITY_TARGET_GROUP.to_string(), index));
    }
    if let Some(renderer) = &runtime.gpu_renderer
        && let Some(level) = runtime.quality_settings.levels.get(index)
    {
        renderer.set_shadow_settings(shadow_settings_for_quality(level));
        renderer.set_post_settings(post_settings_for_quality(level));
        renderer.set_v_sync_count(level.v_sync_count);
    }
    runtime.quality_settings.levels.get(index)
}

/// Applies the quality level the display state requests to the runtime, so a
/// headless capture draws the level the caller asked for.
pub fn apply_pending_display_quality(runtime: &mut Runtime) -> bool {
    let Some(index) = with_display_settings(|display| display.take_pending_quality_level()) else {
        return false;
    };
    set_runtime_quality_level(runtime, index).is_some()
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct FrameInfo {
    pub frame_index: u64,
    pub width: u32,
    pub height: u32,
    pub delta_seconds: f64,
}

#[derive(Debug)]
pub enum WindowError {
    EventLoop(String),
    InvalidConfig(String),
    WindowCreation(String),
    Render(String),
    Audio(String),
    Runtime(String),
}

impl WindowError {
    pub fn class(&self) -> i32 {
        match self {
            WindowError::EventLoop(_) => -1,
            WindowError::InvalidConfig(_) => -2,
            WindowError::WindowCreation(_) => -3,
            WindowError::Render(_) => -4,
            WindowError::Runtime(_) => -5,
            WindowError::Audio(_) => -6,
        }
    }
}

impl fmt::Display for WindowError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            WindowError::EventLoop(message) => {
                write!(formatter, "-1 event loop error: {message}")
            }
            WindowError::InvalidConfig(message) => {
                write!(formatter, "-2 invalid argument: {message}")
            }
            WindowError::WindowCreation(message) => {
                write!(formatter, "-3 window creation error: {message}")
            }
            WindowError::Render(message) => {
                write!(formatter, "-4 render error: {message}")
            }
            WindowError::Runtime(message) => write!(formatter, "-5 runtime error: {message}"),
            WindowError::Audio(message) => write!(formatter, "-6 audio error: {message}"),
        }
    }
}

impl std::error::Error for WindowError {}

impl From<RenderError> for WindowError {
    fn from(error: RenderError) -> Self {
        WindowError::Render(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct GpuMeshBinding {
    pub entity: Option<EntityId>,
    pub mesh: Mesh,
    pub attributes: Option<MeshAttributes>,
    pub model: Mat4,
    pub color: [f32; 3],
    pub material: Option<Material>,
    /// The handle of the runtime material this binding draws, so a change
    /// of that material refreshes this slot alone.
    pub material_handle: Option<u64>,
    pub lit: bool,
    pub enabled: bool,
}

impl GpuMeshBinding {
    pub fn for_entity(entity: EntityId, mesh: Mesh, color: [f32; 3], lit: bool) -> Self {
        Self {
            entity: Some(entity),
            mesh,
            attributes: None,
            model: Mat4::identity(),
            color,
            material: None,
            material_handle: None,
            lit,
            enabled: true,
        }
    }

    pub fn standalone(mesh: Mesh, model: Mat4, color: [f32; 3], lit: bool) -> Self {
        Self {
            entity: None,
            mesh,
            attributes: None,
            model,
            color,
            material: None,
            material_handle: None,
            lit,
            enabled: true,
        }
    }

    /// The binding of a scene renderer: the mesh it draws, the texture
    /// coordinates it draws it with and the material it draws it in.
    pub fn for_scene(
        entity: EntityId,
        mesh: Mesh,
        attributes: MeshAttributes,
        color: [f32; 3],
        material: Material,
        material_handle: Option<u64>,
    ) -> Self {
        Self {
            entity: Some(entity),
            mesh,
            attributes: Some(attributes),
            model: Mat4::identity(),
            color,
            material: Some(material),
            material_handle,
            lit: true,
            enabled: true,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuCameraBinding {
    pub entity: Option<EntityId>,
    pub camera: Camera,
    pub view: Mat4,
    pub background: [f32; 3],
}

impl Default for GpuCameraBinding {
    fn default() -> Self {
        Self {
            entity: None,
            camera: Camera::perspective(60.0, 16.0 / 9.0, 0.1, 1000.0),
            view: look_at(
                Vec3::new(0.0, 8.0, -10.0),
                Vec3::new(0.0, 0.0, 0.0),
                Vec3::new(0.0, 1.0, 0.0),
            ),
            background: [0.08, 0.1, 0.14],
        }
    }
}

pub type FrameUpdateCallback<'a> =
    Box<dyn FnMut(&mut Runtime, &FrameInfo) -> Result<(), WindowError> + 'a>;

#[cfg(feature = "device")]
pub type AudioMixHook<'a> = Box<dyn FnMut(u32, usize, &mut [f32]) -> Result<(), WindowError> + 'a>;

/// Renders the frame of the windowed player into the window surface.
pub type SurfaceRender =
    Box<dyn for<'a> FnMut(&Renderer, &SurfaceFrame<'a>) -> Result<(), RenderError>>;

/// The presentation work the runtime did, so a caller can measure whether the
/// cost of a frame follows the change or the size of the world.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PresentationStats {
    /// The times the sprite instance list was rebuilt from the scene.
    pub sprite_rebuilds: u64,
    /// The world transforms the presentation read for a mesh, a light or the
    /// camera.
    pub transform_queries: u64,
}

/// A world transform read from the scene graph and kept until the scene graph
/// reports that the entity moved.
#[derive(Debug, Default)]
struct TrackedTransform {
    entity: Option<EntityId>,
    version: Option<u64>,
    transform: Option<Transform>,
}

impl TrackedTransform {
    /// A transform the presenter reads itself.
    fn unread(entity: Option<EntityId>) -> Self {
        Self {
            entity,
            version: None,
            transform: None,
        }
    }

    /// A transform the runtime already read while it built the scene data.
    fn read_by_runtime(entity: Option<EntityId>, runtime: &Runtime) -> Self {
        match entity {
            Some(entity) => Self {
                entity: Some(entity),
                version: Some(runtime.world_transform_version(entity)),
                transform: None,
            },
            None => Self::unread(None),
        }
    }

    /// The world transform, read again only when it changed.
    fn read(&mut self, runtime: &Runtime) -> Option<Transform> {
        let entity = self.entity?;
        let version = runtime.world_transform_version(entity);
        if self.version != Some(version) {
            self.version = Some(version);
            self.transform = runtime.presentation_transform(entity);
        }
        self.transform.clone()
    }

    /// Drops the cached version so the next read refreshes the transform; the
    /// journal named this entity as changed.
    fn invalidate(&mut self) {
        self.version = None;
    }
}

/// The presenter's persistent view of the scene: the runtime reports what
/// changed, and only the changed part is read again.
#[derive(Debug, Default)]
struct SceneState {
    models: Vec<Option<Mat4>>,
    model_tracks: Vec<TrackedTransform>,
    sprites: Vec<unitas_render::Sprite>,
    sprite_tracks: Vec<TrackedTransform>,
    sprite_generation: Option<u64>,
    sprites_dirty: bool,
    light_tracks: Vec<TrackedTransform>,
    light_2d_tracks: Vec<TrackedTransform>,
    light_generation: Option<u64>,
    camera: TrackedTransform,
    /// The material handles the retained slots draw, and the slots each of
    /// them fills.
    material_slots: HashMap<u64, Vec<usize>>,
    /// The revision of every material the presenter applied, so a settled
    /// frame refreshes nothing.
    material_revisions: HashMap<u64, u64>,
    /// The material and colour the runtime last supplied for each material,
    /// so a caller's binding override is not mistaken for the runtime's
    /// values.
    material_bases: HashMap<u64, (Option<Material>, [f32; 3])>,
    material_generation: Option<u64>,
    /// The generation of the camera the staged meshes were built for, so a
    /// changed camera restages the meshes it sees.
    camera_generation: Option<u64>,
}

pub fn collect_gpu_material_instances_from<'b>(
    meshes: &'b [GpuMeshBinding],
    models: &[Option<Mat4>],
    runtime: &'b Runtime,
) -> Vec<GpuMaterialInstance<'b>> {
    let mut instances = Vec::with_capacity(meshes.len());
    for (index, entry) in meshes.iter().enumerate() {
        if !entry.enabled {
            continue;
        }
        let model = match entry.entity {
            Some(_) => match models.get(index).copied().flatten() {
                Some(model) => model,
                None => continue,
            },
            None => entry.model,
        };
        instances.push(GpuMaterialInstance {
            mesh: &entry.mesh,
            attributes: entry.attributes.as_ref(),
            model,
            color: entry.color,
            material: entry.material.as_ref().unwrap_or(&DEFAULT_MATERIAL),
        });
    }
    let effect_mesh = runtime.effect_mesh();
    for item in runtime.particle_draw_list() {
        instances.push(GpuMaterialInstance {
            mesh: effect_mesh,
            attributes: None,
            model: effect_model_mat4(item.position, item.size),
            color: [item.color[0], item.color[1], item.color[2]],
            material: &DEFAULT_MATERIAL,
        });
    }
    for item in runtime.trail_draw_list() {
        instances.push(GpuMaterialInstance {
            mesh: effect_mesh,
            attributes: None,
            model: effect_model_mat4(item.position, item.width),
            color: [item.color[0], item.color[1], item.color[2]],
            material: &DEFAULT_MATERIAL,
        });
    }
    instances
}

/// The material the draw call binds: the maps the scene material decoded and
/// the surface floats the shader reads.
pub fn gpu_material_for(material: &RenderMaterial) -> Material {
    Material {
        albedo: material.albedo.clone(),
        normal: material.normal.clone(),
        emissive: emissive_for(material),
        metallic: material.metallic,
        smoothness: material.smoothness,
        alpha: material.color[3],
        blend: if material.color[3] < 1.0 {
            BlendMode::Blend
        } else {
            BlendMode::Opaque
        },
    }
}

/// The emission the shader adds: the emission map tinted with the emission
/// colour of the material, or that colour alone when it has no map.
fn emissive_for(material: &RenderMaterial) -> Option<Image> {
    let color = material.emission_color?;
    match &material.emissive {
        Some(image) => {
            let mut tinted = image.clone();
            for pixel in &mut tinted.pixels {
                for channel in 0..3 {
                    let value = f32::from(pixel[channel]) / 255.0 * color[channel];
                    pixel[channel] = (value.clamp(0.0, 1.0) * 255.0).round() as u8;
                }
            }
            Some(tinted)
        }
        None => {
            if color[0] <= 0.0 && color[1] <= 0.0 && color[2] <= 0.0 {
                return None;
            }
            let mut image = Image::new(1, 1);
            image.pixels[0] = [
                (color[0].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[1].clamp(0.0, 1.0) * 255.0).round() as u8,
                (color[2].clamp(0.0, 1.0) * 255.0).round() as u8,
            ];
            Some(image)
        }
    }
}

pub fn effect_model_mat4(position: [f32; 3], size: f32) -> Mat4 {
    let transform = Transform {
        translation: position,
        rotation: unitas_core::IDENTITY_ROTATION,
        scale: [size, size, size],
        parent: None,
        children: Vec::new(),
    };
    transform_to_mat4(&transform)
}

pub fn scene_gpu_meshes(runtime: &Runtime) -> Vec<GpuMeshBinding> {
    let frustum = runtime.staging_frustum();
    scene_gpu_meshes_for_frustum(runtime, frustum.as_ref())
}

pub(crate) fn scene_gpu_meshes_for_frustum(
    runtime: &Runtime,
    frustum: Option<&unitas_render::cull::Frustum>,
) -> Vec<GpuMeshBinding> {
    runtime
        .scene_renderables()
        .iter()
        .filter(|renderable| runtime.renderable_visible(renderable, frustum))
        .map(|renderable| {
            GpuMeshBinding::for_scene(
                renderable.entity,
                renderable.mesh.clone(),
                renderable.attributes.clone(),
                renderable.color,
                gpu_material_for(renderable.material),
                renderable.material_handle,
            )
        })
        .collect()
}

/// The entities below `entity` in the scene's hierarchy, read-only: the
/// journal names only the reparented child, but the whole subtree's world
/// transforms move with it.
fn descendants_of(runtime: &Runtime, entity: EntityId) -> Vec<EntityId> {
    let mut found = Vec::new();
    let mut stack = vec![entity];
    while let Some(current) = stack.pop() {
        for scene in &runtime.scenes {
            if scene.graph.contains(current) {
                let children = scene.graph.children(current).to_vec();
                found.extend(children.iter().copied());
                stack.extend(children);
                break;
            }
        }
    }
    found
}

pub fn is_transient_surface_error(error: &RenderError) -> bool {
    match error {
        RenderError::SurfaceUnavailable(message) => {
            matches!(
                message.as_str(),
                "Timeout"
                    | "Outdated"
                    | "Occluded"
                    | "CurrentSurfaceTexture::Timeout"
                    | "CurrentSurfaceTexture::Outdated"
                    | "CurrentSurfaceTexture::Occluded"
            )
        }
        _ => false,
    }
}

pub struct GpuFramePresenter<'a> {
    renderer: Arc<Renderer>,
    meshes: Vec<GpuMeshBinding>,
    camera_binding: GpuCameraBinding,
    light: DirectionalLight,
    lights: Vec<GpuLight>,
    lights_overridden: bool,
    lights_2d: Vec<Light2D>,
    lights_2d_overridden: bool,
    ambient: [f32; 3],
    #[cfg(feature = "device")]
    audio_output: Option<DeviceOutput>,
    update_callback: Option<FrameUpdateCallback<'a>>,
    #[cfg(feature = "device")]
    audio_mix_hook: Option<AudioMixHook<'a>>,
    capture_every_frame: bool,
    last_captured_frame: Option<Image>,
    last_mixed_samples: Vec<f32>,
    total_audio_frames_pushed: u64,
    #[cfg(feature = "device")]
    audio_wall_origin: Option<Instant>,
    frames_presented: u64,
    surface_render: Option<SurfaceRender>,
    scene_generation: Option<u64>,
    staged_camera: Option<u64>,
    staged_viewport: Option<(u32, u32)>,
    material_refreshes: u64,
    state: SceneState,
    overlay: Vec<TextOverlayItem>,
    overlay_source: Option<Arc<Mutex<Vec<TextOverlayItem>>>>,
    overlay_drawn: bool,
    audio_paused: bool,
    last_error: Option<WindowError>,
}

impl<'a> GpuFramePresenter<'a> {
    pub fn new(renderer: Arc<Renderer>) -> Self {
        Self {
            renderer,
            meshes: Vec::new(),
            camera_binding: GpuCameraBinding::default(),
            light: DirectionalLight {
                direction: Vec3::new(0.4, 0.8, 0.5),
                color: [1.0, 1.0, 1.0],
                intensity: 0.85,
            },
            lights: Vec::new(),
            lights_overridden: false,
            lights_2d: Vec::new(),
            lights_2d_overridden: false,
            ambient: [0.0, 0.0, 0.0],
            #[cfg(feature = "device")]
            audio_output: None,
            update_callback: None,
            #[cfg(feature = "device")]
            audio_mix_hook: None,
            capture_every_frame: false,
            last_captured_frame: None,
            last_mixed_samples: Vec::new(),
            total_audio_frames_pushed: 0,
            #[cfg(feature = "device")]
            audio_wall_origin: None,
            frames_presented: 0,
            surface_render: None,
            scene_generation: None,
            staged_camera: None,
            staged_viewport: None,
            material_refreshes: 0,
            state: SceneState::default(),
            overlay: Vec::new(),
            overlay_source: None,
            overlay_drawn: false,
            audio_paused: false,
            last_error: None,
        }
    }

    pub fn from_new_renderer() -> Result<Self, WindowError> {
        let renderer = Renderer::new()?;
        Ok(Self::new(Arc::new(renderer)))
    }

    pub fn renderer(&self) -> &Arc<Renderer> {
        &self.renderer
    }

    pub fn set_meshes(&mut self, meshes: Vec<GpuMeshBinding>) {
        self.meshes = meshes;
        self.state.models = vec![None; self.meshes.len()];
        self.state.model_tracks = self
            .meshes
            .iter()
            .map(|binding| TrackedTransform::unread(binding.entity))
            .collect();
        self.state.material_slots.clear();
        self.state.material_revisions.clear();
        self.state.material_bases.clear();
        for (index, binding) in self.meshes.iter().enumerate() {
            if let Some(handle) = binding.material_handle {
                self.state
                    .material_slots
                    .entry(handle)
                    .or_default()
                    .push(index);
            }
        }
    }

    /// The number of retained slots the presenter refreshed for a material
    /// change, so a caller can measure that only the affected slots moved.
    pub fn material_refreshes(&self) -> u64 {
        self.material_refreshes
    }

    pub fn set_surface_render_hook(&mut self, hook: SurfaceRender) {
        self.surface_render = Some(hook);
    }

    /// Stages the meshes the camera sees at a frame size, so the frame draws
    /// what the camera can see and nothing else.
    pub(crate) fn stage_meshes_for_camera(
        &mut self,
        runtime: &Runtime,
        camera: Option<u64>,
        width: u32,
        height: u32,
    ) {
        let frustum =
            camera.and_then(|camera| runtime.camera_frustum_for(camera, Some((width, height))));
        self.set_meshes(scene_gpu_meshes_for_frustum(runtime, frustum.as_ref()));
        self.scene_generation = Some(runtime.renderer_set_generation());
        self.state.camera_generation = Some(runtime.camera_generation());
        self.seed_material_revisions(runtime);
        self.staged_camera = camera;
        self.staged_viewport = Some((width, height));
    }
    /// Records the frame size the presenter draws, so the staged meshes are
    /// culled against the dimensions of the frame.
    pub(crate) fn set_staged_viewport(&mut self, width: u32, height: u32) {
        if self.staged_viewport != Some((width, height)) {
            self.staged_viewport = Some((width, height));
            self.scene_generation = None;
        }
    }
    /// The frustum the staged meshes were culled against: the camera the
    /// presenter draws with and the size of the frame, so a refresh culls
    /// against the same camera and dimensions.
    fn staged_frustum(&self, runtime: &Runtime) -> Option<Frustum> {
        let Some((width, height)) = self.staged_viewport else {
            return runtime.staging_frustum();
        };
        let camera = self
            .staged_camera
            .or_else(|| runtime.scene_camera_handle())?;
        runtime.camera_frustum_for(camera, Some((width, height)))
    }

    pub fn bind_scene(&mut self, runtime: &Runtime) {
        self.set_meshes(scene_gpu_meshes(runtime));
        self.scene_generation = Some(runtime.renderer_set_generation());
        self.seed_material_revisions(runtime);
        self.staged_camera = runtime.scene_camera_handle();
        if let Some(camera) = runtime.scene_camera() {
            let default = GpuCameraBinding::default();
            self.set_camera_binding(GpuCameraBinding {
                entity: camera.entity,
                camera: crate::runtime::projection_for(&camera.params, default.camera.aspect),
                view: default.view,
                background: camera.params.background_color,
            });
        }
        self.set_light(runtime.directional_light());
        self.set_ambient(runtime.ambient());
        self.apply_environment(runtime);
        self.set_shadow_settings(shadow_settings_for_runtime(runtime));
        self.set_post_settings(post_settings_for_runtime(runtime));
        let vsync = v_sync_count_for_runtime(runtime);
        self.set_v_sync_count(vsync);
        let quality_index = quality_level_index_for_runtime(runtime).unwrap_or(0);
        with_display_settings(|display| {
            display.v_sync_count = vsync;
            display.quality_level = quality_index;
            display.pending_v_sync_count = None;
            display.pending_quality_level = None;
        });
        self.refresh_scene(runtime);
    }

    /// Records the revision of every material the retained slots draw, so a
    /// settled frame refreshes nothing.
    fn seed_material_revisions(&mut self, runtime: &Runtime) {
        self.state.material_generation = Some(runtime.material_generation());
        let handles: Vec<u64> = self.state.material_slots.keys().copied().collect();
        for handle in handles {
            self.state
                .material_revisions
                .insert(handle, runtime.material_revision(handle));
            if let Some(material) = runtime.render_material(handle) {
                let color = [material.color[0], material.color[1], material.color[2]];
                let gpu = self
                    .meshes
                    .iter()
                    .find(|binding| binding.material_handle == Some(handle))
                    .and_then(|binding| binding.material.clone());
                self.state.material_bases.insert(handle, (gpu, color));
            }
        }
    }

    /// Refreshes the retained slots of the materials that changed, so a live
    /// material change reaches the frame without a scene rebuild. The slots
    /// of the materials that did not change keep their bindings.
    fn refresh_materials(&mut self, runtime: &Runtime) {
        let effective_colors: HashMap<EntityId, [f32; 3]> = runtime
            .scene_renderables()
            .iter()
            .map(|renderable| (renderable.entity, renderable.color))
            .collect();
        let handles: Vec<u64> = self.state.material_slots.keys().copied().collect();
        for handle in handles {
            let revision = runtime.material_revision(handle);
            if self.state.material_revisions.get(&handle) == Some(&revision) {
                continue;
            }
            let Some(material) = runtime.render_material(handle) else {
                continue;
            };
            let gpu = gpu_material_for(material);
            let material_color = [material.color[0], material.color[1], material.color[2]];
            let slots = self
                .state
                .material_slots
                .get(&handle)
                .cloned()
                .unwrap_or_default();
            self.state.material_revisions.insert(handle, revision);
            let base = self.state.material_bases.get(&handle);
            for slot in slots {
                let Some(binding) = self.meshes.get_mut(slot) else {
                    continue;
                };
                let effective = binding
                    .entity
                    .and_then(|entity| effective_colors.get(&entity).copied())
                    .unwrap_or(material_color);
                // A caller's binding override lives beside the shared
                // material, so the refresh leaves the overridden slot alone.
                // A property-block colour matches the effective colour and is
                // not treated as a caller override.
                if base.is_some_and(|(base_material, base_color)| {
                    binding.material != *base_material
                        || (binding.color != *base_color && binding.color != effective)
                }) {
                    continue;
                }
                if binding.material.as_ref() == Some(&gpu) && binding.color == effective {
                    continue;
                }
                binding.material = Some(gpu.clone());
                binding.color = effective;
                self.material_refreshes = self.material_refreshes.saturating_add(1);
            }
            self.state
                .material_bases
                .insert(handle, (Some(gpu.clone()), material_color));
        }
    }

    /// Reads the parts of the scene the runtime reports as changed and keeps
    /// the rest, so the cost of a frame follows the change and not the size
    /// of the world. Transform staleness comes from the scene graph's change
    /// journal (staged by the tick), so a settled frame reads no transform
    /// version at all; generations still drive the set rebuilds.
    fn refresh_scene(&mut self, runtime: &Runtime) {
        let changes = runtime.take_presentation_changes();
        let mut moved: Vec<EntityId> = Vec::new();
        let mut structural = false;
        for change in &changes {
            match change.kind {
                ChangeKind::TransformChanged => moved.push(change.entity),
                ChangeKind::Created | ChangeKind::Destroyed | ChangeKind::Reparented => {
                    structural = true;
                }
            }
        }
        // A reparent moves the whole subtree below the moved child, and the
        // journal names only the child, so the descendants must invalidate too.
        if structural {
            for change in &changes {
                if change.kind == ChangeKind::Reparented {
                    moved.extend(descendants_of(runtime, change.entity));
                }
            }
        }

        let generation = runtime.renderer_set_generation();
        let camera_generation = runtime.camera_generation();
        // The camera and the meshes it sees moved, so the staged meshes no
        // longer match what the camera sees.
        let camera_moved = self
            .staged_camera
            .or_else(|| runtime.scene_camera_handle())
            .and_then(|camera| runtime.camera_entity(camera))
            .is_some_and(|entity| moved.contains(&entity));
        let mesh_moved = moved
            .iter()
            .any(|entity| runtime.has_render_renderer(*entity));
        if self.scene_generation != Some(generation)
            || self.state.camera_generation != Some(camera_generation)
            || camera_moved
            || mesh_moved
        {
            let frustum = self.staged_frustum(runtime);
            self.set_meshes(scene_gpu_meshes_for_frustum(runtime, frustum.as_ref()));
            self.scene_generation = Some(generation);
            self.state.camera_generation = Some(camera_generation);
            self.seed_material_revisions(runtime);
        }
        for index in 0..self.meshes.len() {
            let entity = self.meshes[index].entity;
            let track = &mut self.state.model_tracks[index];
            if track.entity != entity {
                *track = TrackedTransform::unread(entity);
            }
            let named = moved.iter().any(|changed| Some(*changed) == track.entity);
            if named || (structural && track.entity.is_some()) {
                track.invalidate();
            }
            let model = if entity.is_some() && track.version.is_none() {
                track
                    .read(runtime)
                    .map(|transform| transform_to_mat4(&transform))
            } else {
                // Settled frame: the cached model matrix stands, no version
                // query touches the scene graph.
                self.state.models.get(index).copied().flatten()
            };
            self.state.models[index] = model;
        }

        let sprite_generation = runtime.sprite_generation();
        let sprites_changed = self.state.sprite_generation != Some(sprite_generation)
            || structural
            || self
                .state
                .sprite_tracks
                .iter()
                .any(|track| moved.iter().any(|changed| Some(*changed) == track.entity));
        if sprites_changed {
            self.state.sprites = runtime.sprite_instances();
            self.state.sprite_tracks = runtime
                .sprite_entities()
                .into_iter()
                .map(|entity| TrackedTransform::read_by_runtime(Some(entity), runtime))
                .collect();
            self.state.sprite_generation = Some(sprite_generation);
            self.state.sprites_dirty = true;
        }

        let light_generation = runtime.light_generation();
        let lights_changed = self.state.light_generation != Some(light_generation)
            || structural
            || self
                .state
                .light_tracks
                .iter()
                .any(|track| moved.iter().any(|changed| Some(*changed) == track.entity))
            || self
                .state
                .light_2d_tracks
                .iter()
                .any(|track| moved.iter().any(|changed| Some(*changed) == track.entity));
        if lights_changed {
            self.state.light_generation = Some(light_generation);
            if !self.lights_overridden {
                let lights = runtime.lights_with_entities();
                self.state.light_tracks = lights
                    .iter()
                    .map(|(entity, _)| TrackedTransform::read_by_runtime(*entity, runtime))
                    .collect();
                self.lights = lights.into_iter().map(|(_, light)| light).collect();
            }
            if !self.lights_2d_overridden {
                let lights = runtime.lights_2d_with_entities();
                self.state.light_2d_tracks = lights
                    .iter()
                    .map(|(entity, _)| TrackedTransform::read_by_runtime(*entity, runtime))
                    .collect();
                self.lights_2d = lights.into_iter().map(|(_, light)| light).collect();
            }
        }
    }

    pub fn meshes(&self) -> &[GpuMeshBinding] {
        &self.meshes
    }

    pub fn meshes_mut(&mut self) -> &mut [GpuMeshBinding] {
        &mut self.meshes
    }

    pub fn set_camera_binding(&mut self, binding: GpuCameraBinding) {
        self.camera_binding = binding;
    }

    pub fn camera_binding(&self) -> &GpuCameraBinding {
        &self.camera_binding
    }

    pub fn camera_binding_mut(&mut self) -> &mut GpuCameraBinding {
        &mut self.camera_binding
    }

    pub fn set_light(&mut self, light: DirectionalLight) {
        self.light = light;
    }

    pub fn light(&self) -> &DirectionalLight {
        &self.light
    }

    pub fn set_lights(&mut self, lights: Vec<GpuLight>) {
        self.lights = lights;
        self.lights_overridden = true;
    }

    pub fn lights(&self) -> &[GpuLight] {
        &self.lights
    }

    pub fn set_lights_2d(&mut self, lights: Vec<Light2D>) {
        self.lights_2d = lights;
        self.lights_2d_overridden = true;
    }

    pub fn lights_2d(&self) -> &[Light2D] {
        &self.lights_2d
    }

    pub fn set_ambient(&mut self, ambient: [f32; 3]) {
        self.ambient = ambient;
    }

    /// Pushes the scene's authored environment onto the renderer: the
    /// tri-light ambient, the fog, and the procedural sky.
    fn apply_environment(&self, runtime: &Runtime) {
        let environment = runtime.environment_settings();
        self.renderer.set_ambient_settings(environment.ambient);
        self.renderer.set_fog_settings(environment.fog);
        self.renderer.set_skybox_settings(environment.skybox);
    }

    pub fn ambient(&self) -> [f32; 3] {
        self.ambient
    }

    pub fn set_shadow_settings(&mut self, settings: ShadowSettings) {
        self.renderer.set_shadow_settings(settings);
    }

    pub fn set_post_settings(&mut self, settings: PostSettings) {
        self.renderer.set_post_settings(settings);
    }

    pub fn post_settings(&self) -> PostSettings {
        self.renderer.post_settings()
    }

    pub fn shadow_settings(&self) -> ShadowSettings {
        self.renderer.shadow_settings()
    }

    pub fn set_v_sync_count(&mut self, v_sync_count: u32) {
        self.renderer.set_v_sync_count(v_sync_count);
        with_display_settings(|display| {
            display.v_sync_count = v_sync_count;
            display.pending_v_sync_count = None;
        });
    }

    pub fn v_sync_count(&self) -> u32 {
        self.renderer.v_sync_count()
    }

    pub fn apply_quality_level(&mut self, runtime: &mut Runtime, index: usize) -> bool {
        let Some(level) = set_runtime_quality_level(runtime, index) else {
            return false;
        };
        let shadow = shadow_settings_for_quality(level);
        let vsync = level.v_sync_count;
        self.set_shadow_settings(shadow);
        self.set_post_settings(post_settings_for_quality(level));
        self.set_v_sync_count(vsync);
        with_display_settings(|display| {
            display.quality_level = index;
            display.v_sync_count = vsync;
            display.pending_quality_level = None;
            display.pending_v_sync_count = None;
        });
        true
    }

    pub fn sync_quality_from_runtime(&mut self, runtime: &Runtime) {
        self.set_shadow_settings(shadow_settings_for_runtime(runtime));
        self.set_post_settings(post_settings_for_runtime(runtime));
        let vsync = v_sync_count_for_runtime(runtime);
        self.set_v_sync_count(vsync);
    }

    pub fn apply_pending_display_settings(&mut self, runtime: &mut Runtime) {
        let (pending_quality, pending_vsync) = with_display_settings(|display| {
            (
                display.take_pending_quality_level(),
                display.take_pending_v_sync_count(),
            )
        });
        if let Some(index) = pending_quality {
            self.apply_quality_level(runtime, index);
        }
        if let Some(vsync) = pending_vsync {
            self.set_v_sync_count(vsync);
        }
    }

    #[cfg(feature = "device")]
    pub fn set_audio_output(&mut self, output: Option<DeviceOutput>) {
        self.audio_output = output;
    }

    #[cfg(feature = "device")]
    pub fn start_default_audio_output(&mut self) -> Result<(), WindowError> {
        let output =
            DeviceOutput::start().map_err(|error| WindowError::Audio(error.to_string()))?;
        self.audio_output = Some(output);
        Ok(())
    }

    /// Stops the device playback when the window session ends.
    ///
    /// A device that keeps running after the producer stopped drains the
    /// handoff ring and counts starvation the producer never caused.
    #[cfg(feature = "device")]
    pub fn stop_audio_output(&mut self) {
        if let Some(output) = self.audio_output.as_mut() {
            output.stop();
        }
    }

    #[cfg(feature = "device")]
    pub fn audio_output(&self) -> Option<&DeviceOutput> {
        self.audio_output.as_ref()
    }

    pub fn audio_paused(&self) -> bool {
        self.audio_paused
    }

    pub fn set_update_callback<F>(&mut self, callback: F)
    where
        F: FnMut(&mut Runtime, &FrameInfo) -> Result<(), WindowError> + 'a,
    {
        self.update_callback = Some(Box::new(callback));
    }

    #[cfg(feature = "device")]
    pub fn set_audio_mix_hook<F>(&mut self, hook: F)
    where
        F: FnMut(u32, usize, &mut [f32]) -> Result<(), WindowError> + 'a,
    {
        self.audio_mix_hook = Some(Box::new(hook));
    }

    #[cfg(feature = "device")]
    pub fn clear_audio_mix_hook(&mut self) {
        self.audio_mix_hook = None;
    }

    pub fn set_capture_every_frame(&mut self, capture: bool) {
        self.capture_every_frame = capture;
    }

    pub fn set_overlay(&mut self, items: Vec<TextOverlayItem>) {
        self.overlay = items;
    }

    pub fn overlay(&self) -> &[TextOverlayItem] {
        &self.overlay
    }

    pub fn set_overlay_source(&mut self, source: Arc<Mutex<Vec<TextOverlayItem>>>) {
        self.overlay_source = Some(source);
    }

    pub fn overlay_drawn(&self) -> bool {
        self.overlay_drawn
    }

    pub fn last_captured_frame(&self) -> Option<&Image> {
        self.last_captured_frame.as_ref()
    }

    pub fn last_mixed_samples(&self) -> &[f32] {
        &self.last_mixed_samples
    }

    pub fn total_audio_frames_pushed(&self) -> u64 {
        self.total_audio_frames_pushed
    }

    /// Cumulative output-callback frames the device synthesized as silence
    /// because the ring ran short at pull time. `None` when no device output
    /// is attached; a cheap atomic read on the ring, no locking.
    #[cfg(feature = "device")]
    pub fn total_audio_underflow_frames(&self) -> u64 {
        self.audio_output
            .as_ref()
            .map_or(0, DeviceOutput::underflow_frames)
    }

    pub fn frames_presented(&self) -> u64 {
        self.frames_presented
    }

    pub fn take_last_error(&mut self) -> Option<WindowError> {
        self.last_error.take()
    }

    pub fn resolved_camera_and_view(
        &mut self,
        runtime: &Runtime,
        width: u32,
        height: u32,
    ) -> (Camera, Mat4, [f32; 3]) {
        // A material changed without a scene rebuild: the runtime publishes
        // the revision of the material, and only the slots that draw it are
        // refreshed. The refresh happens where the frame is resolved, so
        // every presentation path encodes the current material.
        let material_generation = runtime.material_generation();
        if self.state.material_generation != Some(material_generation) {
            self.state.material_generation = Some(material_generation);
            self.refresh_materials(runtime);
        }
        let aspect = if height > 0 {
            width.max(1) as f32 / height as f32
        } else {
            1.0
        };
        let mut camera = self.camera_binding.camera;
        camera.aspect = aspect;
        let entity = self.camera_binding.entity;
        if self.state.camera.entity != entity {
            self.state.camera = TrackedTransform::unread(entity);
        }
        let view = match self.state.camera.read(runtime) {
            Some(transform) => view_matrix_from_transform(&transform),
            None => self.camera_binding.view,
        };
        (camera, view, self.camera_binding.background)
    }

    pub fn collect_gpu_material_instances<'b>(
        &'b self,
        runtime: &'b Runtime,
    ) -> Vec<GpuMaterialInstance<'b>> {
        collect_gpu_material_instances_from(&self.meshes, &self.state.models, runtime)
    }

    pub fn render_offscreen(
        &mut self,
        runtime: &Runtime,
        width: u32,
        height: u32,
    ) -> Result<Image, WindowError> {
        self.set_staged_viewport(width, height);
        self.refresh_scene(runtime);
        self.renderer
            .set_sample_count(msaa_sample_count_for_runtime(runtime));
        self.refresh_scene(runtime);
        let (camera, view, background) = self.resolved_camera_and_view(runtime, width, height);
        let instances = self.collect_gpu_material_instances(runtime);
        let ambient = if self.ambient == [0.0, 0.0, 0.0] {
            runtime.ambient()
        } else {
            self.ambient
        };
        self.renderer.set_scene_lighting(&self.lights, ambient);
        self.renderer.set_lights_2d(&self.lights_2d);
        self.apply_environment(runtime);
        let scene = RenderScene {
            camera: &camera,
            view,
            light: &self.light,
            background,
        };
        let canvas = canvas_ui_items(runtime, width, height);
        let rgba = self.renderer.render_offscreen_materials_frame_rgba(
            &instances,
            scene,
            (width, height),
            &self.overlay,
            &canvas,
        )?;
        Ok(Image::from_rgba8(rgba))
    }

    #[cfg(feature = "device")]
    pub(crate) fn mix_and_push_audio(&mut self, runtime: &mut Runtime, delta_seconds: f64) {
        let sample_rate = self
            .audio_output
            .as_ref()
            .map(|output| output.sample_rate())
            .unwrap_or(DEFAULT_AUDIO_SAMPLE_RATE);
        let rate = f64::from(sample_rate);
        if self.audio_paused {
            let kept = self.total_audio_frames_pushed as f64 / rate;
            self.audio_wall_origin = Instant::now()
                .checked_sub(Duration::from_secs_f64(kept))
                .or_else(|| Some(Instant::now()));
            return;
        }
        let origin = *self.audio_wall_origin.get_or_insert_with(Instant::now);
        let pending = self
            .audio_output
            .as_ref()
            .map_or(0, DeviceOutput::pending_frames);
        let capacity = self
            .audio_output
            .as_ref()
            .map_or(unitas_audio::output::DEFAULT_CAPACITY_FRAMES, |output| {
                output.handoff().capacity_frames()
            });
        let frames = unitas_audio::output::device_producer_frames(
            sample_rate,
            delta_seconds,
            origin.elapsed().as_secs_f64(),
            self.total_audio_frames_pushed,
            pending,
            capacity,
        );
        let sample_count = frames * unitas_audio::OUTPUT_CHANNELS;
        if let Some(hook) = self.audio_mix_hook.take() {
            self.last_mixed_samples.resize(sample_count, 0.0);
            let mut hook = hook;
            let result = hook(sample_rate, frames, &mut self.last_mixed_samples);
            self.audio_mix_hook = Some(hook);
            if let Err(error) = result {
                self.last_error = Some(error);
                return;
            }
        } else {
            runtime.audio_mut().set_device_sample_rate(sample_rate);
            runtime.audio_mut().set_audio_deferred(false);
            mix_desktop_frame_into_reused_buffer(
                &mut self.last_mixed_samples,
                sample_count,
                runtime,
            );
        }
        let Some(output) = self.audio_output.as_ref() else {
            return;
        };
        let free_now = capacity
            .saturating_sub(output.pending_frames())
            .saturating_sub(1);
        let push_frames = frames.min(free_now);
        if push_frames == 0 {
            return;
        }
        let push_samples = push_frames * unitas_audio::OUTPUT_CHANNELS;
        let report = output.push_mixed(&self.last_mixed_samples[..push_samples]);
        self.total_audio_frames_pushed += report.accepted_frames;
    }

    #[cfg(feature = "device")]
    pub(crate) fn attach_window_surface(&mut self, window: &Arc<Window>) {
        match self.renderer.instance().create_surface(Arc::clone(window)) {
            Ok(surface) => {
                let mut configured: Option<((u32, u32), u32)> = None;
                self.surface_render = Some(Box::new(
                    move |renderer, frame: &SurfaceFrame<'_>| -> Result<(), RenderError> {
                        let v_sync_count = renderer.v_sync_count();
                        if configured != Some((frame.size, v_sync_count)) {
                            renderer.configure_surface_with_v_sync(
                                &surface,
                                frame.size.0,
                                frame.size.1,
                                v_sync_count,
                            )?;
                            configured = Some((frame.size, v_sync_count));
                        }
                        renderer.render_surface_frame_post(&surface, frame)
                    },
                ));
            }
            Err(error) => {
                self.last_error = Some(WindowError::Render(error.to_string()));
            }
        }
    }

    #[cfg(feature = "device")]
    pub(crate) fn apply_window_focus(&mut self, input: &mut InputState, focused: bool) {
        crate::window::apply_focus_change(
            input,
            &mut self.audio_paused,
            self.audio_output.as_mut(),
            focused,
        );
    }

    #[cfg(feature = "device")]
    pub(crate) fn update_window_frame(
        &mut self,
        runtime: &mut Runtime,
        frame: &FrameInfo,
    ) -> Result<(), WindowError> {
        if let Some(callback) = &mut self.update_callback {
            callback(runtime, frame)?;
        }
        self.apply_pending_display_settings(runtime);
        self.mix_and_push_audio(runtime, frame.delta_seconds);
        // The next frame's UpdateAudio must not mix again while this
        // producer keeps owning every frame's transport mix.
        runtime.defer_audio_to_producer();
        Ok(())
    }

    pub fn present_window_frame(&mut self, runtime: &Runtime, frame: &FrameInfo) {
        let width = frame.width.max(1);
        let height = frame.height.max(1);
        // The window draws at the size of the surface, so the staged meshes
        // are culled against the camera and the aspect of that surface.
        self.set_staged_viewport(width, height);
        if self.surface_render.is_none() {
            self.last_error = Some(WindowError::Render(String::from(
                "window surface is not attached",
            )));
            return;
        }
        let overlay_items = self.current_overlay();
        self.refresh_scene(runtime);
        // The live window path honors the same MSAA request the offscreen and
        // capture paths honor.
        self.renderer
            .set_sample_count(msaa_sample_count_for_runtime(runtime));
        if self.state.sprites_dirty {
            self.renderer.set_sprites(self.state.sprites.clone());
            self.state.sprites_dirty = false;
        }
        let (camera, view, background) = self.resolved_camera_and_view(runtime, width, height);
        let instances =
            collect_gpu_material_instances_from(&self.meshes, &self.state.models, runtime);
        let light = self.light;
        let ambient = if self.ambient == [0.0, 0.0, 0.0] {
            runtime.ambient()
        } else {
            self.ambient
        };
        let canvas = canvas_ui_items(runtime, width, height);
        self.renderer.set_scene_lighting(&self.lights, ambient);
        self.renderer.set_lights_2d(&self.lights_2d);
        self.apply_environment(runtime);
        let scene = RenderScene {
            camera: &camera,
            view,
            light: &light,
            background,
        };
        let surface_frame = SurfaceFrame {
            instances: &instances,
            scene,
            size: (width, height),
            overlay: &overlay_items,
            canvas: &canvas,
        };
        let Some(render) = self.surface_render.as_mut() else {
            self.last_error = Some(WindowError::Render(String::from(
                "window surface is not attached",
            )));
            return;
        };
        if let Err(error) = render(&self.renderer, &surface_frame)
            && !is_transient_surface_error(&error)
        {
            self.overlay_drawn = false;
            self.last_error = Some(WindowError::Render(error.to_string()));
            return;
        }
        self.overlay_drawn = !overlay_items.is_empty() && self.renderer.has_overlay_fonts();
        if self.capture_every_frame
            && !self.capture_presented_frame(runtime, width, height, ambient)
        {
            return;
        }
        self.frames_presented = frame.frame_index;
    }

    fn capture_presented_frame(
        &mut self,
        runtime: &Runtime,
        width: u32,
        height: u32,
        ambient: [f32; 3],
    ) -> bool {
        self.renderer
            .set_sample_count(msaa_sample_count_for_runtime(runtime));
        let (camera, view, background) = self.resolved_camera_and_view(runtime, width, height);
        let instances =
            collect_gpu_material_instances_from(&self.meshes, &self.state.models, runtime);
        self.renderer.set_scene_lighting(&self.lights, ambient);
        self.renderer.set_lights_2d(&self.lights_2d);
        let canvas = canvas_ui_items(runtime, width, height);
        match self.renderer.render_offscreen_materials_frame_rgba(
            &instances,
            RenderScene {
                camera: &camera,
                view,
                light: &self.light,
                background,
            },
            (width, height),
            &[],
            &canvas,
        ) {
            Ok(rgba) => {
                self.last_captured_frame = Some(Image::from_rgba8(rgba));
                true
            }
            Err(error) => {
                self.last_error = Some(WindowError::Render(error.to_string()));
                false
            }
        }
    }

    fn current_overlay(&self) -> Vec<TextOverlayItem> {
        match &self.overlay_source {
            Some(source) => source.lock().map(|items| items.clone()).unwrap_or_default(),
            None => self.overlay.clone(),
        }
    }
}

pub type GpuWindowPresenter<'a> = GpuFramePresenter<'a>;

pub fn transform_to_mat4(transform: &Transform) -> Mat4 {
    let rotation = transform.rotation;
    let (x, y, z, w) = (rotation[0], rotation[1], rotation[2], rotation[3]);
    let (sx, sy, sz) = (transform.scale[0], transform.scale[1], transform.scale[2]);
    let mut values = [0.0f32; 16];
    values[0] = (1.0 - 2.0 * (y * y + z * z)) * sx;
    values[1] = (2.0 * (x * y + w * z)) * sx;
    values[2] = (2.0 * (x * z - w * y)) * sx;
    values[4] = (2.0 * (x * y - w * z)) * sy;
    values[5] = (1.0 - 2.0 * (x * x + z * z)) * sy;
    values[6] = (2.0 * (y * z + w * x)) * sy;
    values[8] = (2.0 * (x * z + w * y)) * sz;
    values[9] = (2.0 * (y * z - w * x)) * sz;
    values[10] = (1.0 - 2.0 * (x * x + y * y)) * sz;
    values[12] = transform.translation[0];
    values[13] = transform.translation[1];
    values[14] = transform.translation[2];
    values[15] = 1.0;
    Mat4::from_cols_array(values)
}

pub fn view_matrix_from_transform(transform: &Transform) -> Mat4 {
    let eye = Vec3::new(
        transform.translation[0],
        transform.translation[1],
        transform.translation[2],
    );
    let rotated = rotate_vector(transform.rotation, [0.0, 0.0, 1.0]);
    let mut forward = Vec3::new(rotated[0], rotated[1], rotated[2]);
    if forward.length_squared() < 1e-8 {
        forward = Vec3::new(0.0, 0.0, 1.0);
    }
    let forward = forward.normalize();
    let mut up = Vec3::new(0.0, 1.0, 0.0);
    if up.cross(forward).length_squared() < 1e-8 {
        up = Vec3::new(0.0, 0.0, 1.0);
    }
    look_at(eye, eye + forward, up)
}

impl Runtime {
    pub fn register_render_mesh(
        &mut self,
        positions: Vec<Vec3>,
        normals: Vec<Vec3>,
        indices: Vec<u32>,
    ) -> u64 {
        self.create_render_mesh(positions, normals, indices)
    }

    pub fn remove_render_mesh(&mut self, handle: u64) -> bool {
        self.destroy_render_mesh(handle)
    }

    pub fn register_render_material(&mut self, color: [f32; 4]) -> u64 {
        let handle = self.create_render_material();
        self.set_render_material_color(handle, color);
        handle
    }

    pub fn update_render_material_color(&mut self, handle: u64, color: [f32; 4]) -> bool {
        self.set_render_material_color(handle, color)
    }

    pub fn register_render_camera(&mut self, entity: Option<EntityId>) -> u64 {
        self.create_render_camera(entity)
    }

    pub fn set_render_camera_params(&mut self, handle: u64, params: RenderCameraParams) -> bool {
        self.update_render_camera(handle, params)
    }

    pub fn register_render_renderer(
        &mut self,
        entity: Option<EntityId>,
        mesh: Option<u64>,
        material: Option<u64>,
    ) -> u64 {
        self.create_render_renderer(entity, mesh, material)
    }

    pub fn update_render_renderer_enabled(&mut self, handle: u64, enabled: bool) -> bool {
        self.set_render_renderer_enabled(handle, enabled)
    }

    pub fn update_render_renderer_property_block_color(
        &mut self,
        handle: u64,
        color: Option<[f32; 4]>,
    ) -> bool {
        self.set_render_renderer_property_block_color(handle, color)
    }

    pub fn register_render_light(&mut self, entity: Option<EntityId>) -> u64 {
        self.create_render_light(entity)
    }

    pub fn set_render_light_params(
        &mut self,
        handle: u64,
        direction: [f32; 3],
        color: [f32; 3],
        intensity: f32,
    ) -> bool {
        self.update_render_light(handle, direction, color, intensity)
    }

    pub fn set_render_light_full(&mut self, handle: u64, light: RenderLight) -> bool {
        self.update_render_light_full(handle, light)
    }

    pub fn render_cpu_frame_bmp(
        &mut self,
        camera: u64,
        width: u32,
        height: u32,
    ) -> Result<Vec<u8>, WindowError> {
        self.render_frame(camera, width, height)
            .map_err(|error| WindowError::Render(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{Arc, Mutex};
    use unitas_asset::project_settings::{QualityLevel, QualitySettings};
    use unitas_asset::urp_pipeline::UrpRenderingMode;
    use unitas_render::{CanvasUiItem, Renderer, ShadowSettings};

    use super::{
        DESKTOP_QUALITY_TARGET_GROUP, EffectiveRenderPipeline, FrameInfo, GpuFramePresenter,
        WEB_QUALITY_TARGET_GROUP, apply_pending_display_quality, effective_render_pipeline,
        msaa_sample_count_for_runtime, shadow_settings_for_quality, shadow_settings_for_runtime,
        with_display_settings,
    };
    use crate::Runtime;
    use crate::canvas_gpu::canvas_ui_items;

    fn sample_quality_level(
        name: &str,
        shadows: u32,
        shadow_resolution: u32,
        shadow_distance: f64,
    ) -> QualityLevel {
        QualityLevel {
            name: name.to_string(),
            pixel_light_count: 2,
            shadows,
            shadow_resolution,
            shadow_distance,
            texture_quality: 0,
            anisotropic_textures: 0,
            anti_aliasing: 0,
            v_sync_count: 1,
            lod_bias: 1.0,
            custom_render_pipeline_guid: None,
        }
    }

    #[test]
    fn effective_render_pipeline_prefers_the_quality_override_and_reports_unresolved_guids() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let graphics_guid = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let override_guid = String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        let mut overridden = sample_quality_level("High", 2, 2, 50.0);
        overridden.custom_render_pipeline_guid = Some(override_guid.clone());
        runtime.quality_settings = QualitySettings {
            current_quality: 1,
            levels: vec![sample_quality_level("Low", 0, 0, 40.0), overridden],
            per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 1)],
        };
        let mut graphics = unitas_asset::project_settings::GraphicsSettings::default();
        assert!(
            graphics
                .set_custom_render_pipeline_guid(Some(&graphics_guid))
                .is_ok()
        );
        runtime.graphics_settings = Some(graphics);
        runtime.pipeline_assets = vec![imported_urp_asset(&override_guid, 1, Vec::new())];

        let resolved = effective_render_pipeline(&runtime, 1);
        assert!(
            matches!(resolved, EffectiveRenderPipeline::Urp { .. }),
            "the quality-level override must win over the GraphicsSettings default"
        );
        let unresolved = effective_render_pipeline(&runtime, 0);
        assert_eq!(
            unresolved,
            EffectiveRenderPipeline::Unresolved {
                guid: graphics_guid.clone()
            },
            "a referenced asset that did not import must stay unresolved, not fall back"
        );

        runtime.pipeline_assets = vec![imported_urp_asset(&graphics_guid, 1, Vec::new())];
        let default_resolved = effective_render_pipeline(&runtime, 0);
        assert!(
            matches!(default_resolved, EffectiveRenderPipeline::Urp { .. }),
            "without a quality override the GraphicsSettings default pipeline applies"
        );

        runtime.graphics_settings = None;
        let built_in = effective_render_pipeline(&runtime, 0);
        assert_eq!(built_in, EffectiveRenderPipeline::BuiltIn);
    }

    fn imported_urp_asset(
        guid: &str,
        msaa_sample_count: u32,
        renderer_data_guids: Vec<String>,
    ) -> unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
        unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
            guid: guid.to_string(),
            path: std::path::PathBuf::from("Assets/Pipeline.asset"),
            kind: unitas_asset::urp_pipeline::PipelineAssetKind::UrpPipelineAsset(
                unitas_asset::urp_pipeline::UrpPipelineAsset {
                    script_guid: Some(String::from(
                        unitas_core::compat::URP_PIPELINE_ASSET_SCRIPT_GUID,
                    )),
                    default_renderer_index: 0,
                    renderer_data_guids: renderer_data_guids.into_iter().map(Some).collect(),
                    supports_hdr: true,
                    msaa_sample_count,
                    render_scale: 1.0,
                    require_depth_texture: false,
                    require_opaque_texture: false,
                    additional_lights_per_object_limit: 4,
                    shadow_distance: 50.0,
                },
            ),
        }
    }

    fn imported_urp_renderer_data(
        guid: &str,
        rendering_mode: UrpRenderingMode,
    ) -> unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
        unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
            guid: guid.to_string(),
            path: std::path::PathBuf::from("Assets/RendererData.asset"),
            kind: unitas_asset::urp_pipeline::PipelineAssetKind::UrpRendererData(
                unitas_asset::urp_pipeline::UrpRendererData {
                    script_guid: Some(String::from(
                        unitas_core::compat::URP_RENDERER_DATA_SCRIPT_GUID,
                    )),
                    rendering_mode,
                    renderer_feature_guids: Vec::new(),
                },
            ),
        }
    }

    #[test]
    fn the_msaa_sample_count_follows_the_effective_pipeline() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let graphics_guid = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
        let renderer_guid = String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
        runtime.quality_settings = QualitySettings {
            current_quality: 0,
            levels: vec![sample_quality_level("High", 2, 2, 50.0)],
            per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 0)],
        };
        let mut graphics = unitas_asset::project_settings::GraphicsSettings::default();
        assert!(
            graphics
                .set_custom_render_pipeline_guid(Some(&graphics_guid))
                .is_ok()
        );
        runtime.graphics_settings = Some(graphics);
        runtime.pipeline_assets = vec![
            imported_urp_asset(&graphics_guid, 4, vec![renderer_guid.clone()]),
            imported_urp_renderer_data(&renderer_guid, UrpRenderingMode::Forward),
        ];
        assert_eq!(
            msaa_sample_count_for_runtime(&runtime),
            4,
            "a Forward pipeline that requests MSAA x4 renders multisampled"
        );

        runtime.pipeline_assets[1] =
            imported_urp_renderer_data(&renderer_guid, UrpRenderingMode::Deferred);
        assert_eq!(
            msaa_sample_count_for_runtime(&runtime),
            1,
            "a Deferred pipeline does not use MSAA"
        );
    }

    #[derive(Clone)]
    struct PresentedCanvas {
        texts: Vec<String>,
        rects: usize,
    }

    fn attach_presented_canvas_sink(
        presenter: &mut GpuFramePresenter<'_>,
    ) -> Arc<Mutex<Option<PresentedCanvas>>> {
        let captured: Arc<Mutex<Option<PresentedCanvas>>> = Arc::new(Mutex::new(None));
        let sink = Arc::clone(&captured);
        presenter.surface_render = Some(Box::new(move |_renderer, frame| {
            let mut guard = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
            let mut texts = Vec::new();
            let mut rects = 0;
            for item in frame.canvas {
                match item {
                    CanvasUiItem::Text(text) => texts.push(text.text.clone()),
                    CanvasUiItem::Rect(_) => rects += 1,
                }
            }
            *guard = Some(PresentedCanvas { texts, rects });
            Ok(())
        }));
        captured
    }

    /// The Marble Rush scene, anchored to the crate dir so the test binary
    /// runs from any cwd (testing-policy rules 17/18: no ambient cwd).
    fn sample_marble_rush_scene() -> std::path::PathBuf {
        std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../samples/marble-rush/Assets/Scenes/MarbleRush.unity")
    }

    /// Cooks the Marble Rush fixture the way the bundle lane does: the
    /// sample's project GUID index resolves its audio, materials, and
    /// quality settings into the payload.
    fn cook_marble_rush_fixture() -> Option<Vec<u8>> {
        unitas_asset::cooked_scene::cook_scene_payload(&sample_marble_rush_scene()).ok()
    }

    #[test]
    fn an_unchanged_scene_rebuilds_no_sprites_and_reads_no_transform() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let Some(cooked) = cook_marble_rush_fixture() else {
            return;
        };
        let Ok(_) = runtime.load_cooked_scene_bytes(&cooked) else {
            return;
        };
        let Ok(renderer) = Renderer::new() else {
            return;
        };
        let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
        presenter.bind_scene(&runtime);
        let info = FrameInfo {
            frame_index: 1,
            width: 800,
            height: 600,
            delta_seconds: 1.0 / 60.0,
        };
        presenter.present_window_frame(&runtime, &info);
        let first = runtime.presentation_stats();
        let _ = runtime.tick(1.0 / 60.0);
        presenter.present_window_frame(
            &runtime,
            &FrameInfo {
                frame_index: 2,
                ..info
            },
        );
        let second = runtime.presentation_stats();
        assert_eq!(
            first.sprite_rebuilds, second.sprite_rebuilds,
            "an unchanged scene must not rebuild the sprite instances"
        );
        assert_eq!(
            first.transform_queries, second.transform_queries,
            "an unchanged scene must not read the world transform again"
        );
    }

    #[test]
    fn a_moved_entity_updates_its_proxy_and_a_settled_frame_reads_nothing() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let Some(cooked) = cook_marble_rush_fixture() else {
            return;
        };
        let Ok(_) = runtime.load_cooked_scene_bytes(&cooked) else {
            return;
        };
        let Ok(renderer) = Renderer::new() else {
            return;
        };
        let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
        presenter.bind_scene(&runtime);
        let info = FrameInfo {
            frame_index: 1,
            width: 800,
            height: 600,
            delta_seconds: 1.0 / 60.0,
        };
        presenter.present_window_frame(&runtime, &info);
        let _ = runtime.tick(1.0 / 60.0);

        // Move one entity the presenter tracks; the journal must name it.
        let Some(entity) = presenter.meshes().iter().find_map(|binding| binding.entity) else {
            return;
        };
        if let Some(transform) = runtime
            .scene_graph_mut()
            .and_then(|graph| graph.transform_mut(entity))
        {
            transform.translation = [25.0, 3.0, -7.0];
        }
        let _ = runtime.tick(1.0 / 60.0);
        let before_move = runtime.presentation_stats();
        presenter.present_window_frame(
            &runtime,
            &FrameInfo {
                frame_index: 2,
                ..info
            },
        );
        let after_move = runtime.presentation_stats();
        assert_eq!(
            after_move.sprite_rebuilds, before_move.sprite_rebuilds,
            "a transform change must not rebuild the sprite set"
        );
        let moved = after_move.transform_queries - before_move.transform_queries;
        assert!(
            moved <= 2,
            "the moved entity's frame read {moved} transforms; expected the one proxy"
        );

        // A settled frame after the move reads no transform at all.
        let _ = runtime.tick(1.0 / 60.0);
        let settled_before = runtime.presentation_stats();
        presenter.present_window_frame(
            &runtime,
            &FrameInfo {
                frame_index: 3,
                ..info
            },
        );
        let settled_after = runtime.presentation_stats();
        assert_eq!(
            settled_after.transform_queries, settled_before.transform_queries,
            "a settled frame must read no transform"
        );
        assert_eq!(
            settled_after.sprite_rebuilds, settled_before.sprite_rebuilds,
            "a settled frame must not rebuild the sprites"
        );
    }

    #[test]
    fn windowed_present_carries_the_canvas_the_capture_path_composes() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let Some(cooked) = cook_marble_rush_fixture() else {
            return;
        };
        let Ok(_) = runtime.load_cooked_scene_bytes(&cooked) else {
            return;
        };
        let (width, height) = (800u32, 600u32);
        let items = runtime.ui_draw_items_for([width as f32, height as f32]);
        assert!(
            !items.is_empty(),
            "the scene has no canvas content to present"
        );
        let expected_texts: Vec<String> = items
            .iter()
            .filter_map(|item| item.text.as_ref().map(|text| text.text.clone()))
            .collect();
        let expected_rects = items.iter().filter(|item| item.text.is_none()).count();
        let Ok(renderer) = Renderer::new() else {
            return;
        };
        let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
        presenter.bind_scene(&runtime);
        let captured = attach_presented_canvas_sink(&mut presenter);
        let info = FrameInfo {
            frame_index: 1,
            width,
            height,
            delta_seconds: 1.0 / 60.0,
        };
        presenter.present_window_frame(&runtime, &info);
        let Some(presented) = captured.lock().ok().and_then(|guard| guard.clone()) else {
            return;
        };
        assert_eq!(
            presented.texts, expected_texts,
            "the presented frame lost the texts of the canvas"
        );
        assert_eq!(
            presented.rects, expected_rects,
            "the presented frame lost the elements of the canvas"
        );
    }

    #[test]
    fn the_pending_display_quality_reaches_the_runtime() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        runtime.quality_settings = QualitySettings {
            current_quality: 2,
            levels: vec![
                sample_quality_level("Low", 0, 0, 40.0),
                sample_quality_level("Medium", 1, 1, 70.0),
                sample_quality_level("High", 2, 2, 50.0),
            ],
            per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 2)],
        };
        let mut applied = false;
        for _ in 0..4 {
            with_display_settings(|display| display.set_quality_level(0));
            if apply_pending_display_quality(&mut runtime) {
                applied = true;
                break;
            }
        }
        assert!(
            applied,
            "the pending display quality never reached the runtime"
        );
        assert_eq!(runtime.quality_settings.current_quality, 0);
        assert_eq!(
            shadow_settings_for_runtime(&runtime),
            ShadowSettings {
                enabled: false,
                soft: false,
                resolution_index: 0,
                distance: 40.0,
            }
        );
    }

    #[test]
    fn quality_shadow_settings_mapping_covers_shadows_resolutions_and_distances() {
        for &(shadows, expected_enabled, expected_soft) in &[
            (0_u32, false, false),
            (1_u32, true, false),
            (2_u32, true, true),
        ] {
            for resolution_index in 0..=3 {
                for &distance in &[40.0_f64, 50.0_f64, 70.0_f64] {
                    let level = sample_quality_level("Test", shadows, resolution_index, distance);
                    let mapped = shadow_settings_for_quality(&level);
                    assert_eq!(mapped.enabled, expected_enabled);
                    assert_eq!(mapped.soft, expected_soft);
                    assert_eq!(mapped.resolution_index, resolution_index);
                    assert!((mapped.distance - distance as f32).abs() < 1e-5);
                }
            }
        }
    }

    #[test]
    fn quality_level_for_target_prefers_per_platform_and_falls_back_to_current_quality() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        assert_eq!(runtime.quality_settings(), &QualitySettings::default());
        assert!(
            runtime
                .quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP)
                .is_none()
        );
        assert_eq!(
            shadow_settings_for_runtime(&runtime),
            ShadowSettings::disabled()
        );

        runtime.quality_settings = QualitySettings {
            current_quality: 0,
            levels: vec![
                sample_quality_level("Low", 0, 0, 40.0),
                sample_quality_level("Medium", 1, 1, 70.0),
                sample_quality_level("High", 2, 2, 50.0),
            ],
            per_platform_default_quality: vec![
                (WEB_QUALITY_TARGET_GROUP.to_string(), 1),
                (DESKTOP_QUALITY_TARGET_GROUP.to_string(), 2),
            ],
        };

        let standalone = runtime.quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP);
        assert_eq!(standalone.map(|level| level.name.as_str()), Some("High"));

        let web = runtime.quality_level_for_target(WEB_QUALITY_TARGET_GROUP);
        assert_eq!(web.map(|level| level.name.as_str()), Some("Medium"));

        let fallback = runtime.quality_level_for_target("UnknownPlatform");
        assert_eq!(fallback.map(|level| level.name.as_str()), Some("Low"));
    }

    #[test]
    fn quality_settings_loaded_from_marble_rush_scene() -> Result<(), Box<dyn std::error::Error>> {
        let Ok(mut runtime) = Runtime::new() else {
            return Ok(());
        };
        let cooked = cook_marble_rush_fixture().ok_or("marble rush fixture cooks")?;
        let load_result = runtime.load_cooked_scene_bytes(&cooked);
        assert!(load_result.is_ok());
        assert_eq!(runtime.quality_settings().levels.len(), 3);
        assert_eq!(runtime.quality_settings().current_quality, 2);

        let standalone = runtime.quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP);
        assert!(standalone.is_some());
        if let Some(level) = standalone {
            assert_eq!(level.name, "High");
            assert_eq!(level.shadows, 2);
            assert_eq!(level.shadow_resolution, 2);
            assert!((level.shadow_distance - 50.0).abs() < 1e-6);
            assert_eq!(
                shadow_settings_for_quality(level),
                ShadowSettings {
                    enabled: true,
                    soft: true,
                    resolution_index: 2,
                    distance: 50.0,
                }
            );
        }

        let web = runtime.quality_level_for_target(WEB_QUALITY_TARGET_GROUP);
        assert!(web.is_some());
        if let Some(level) = web {
            assert_eq!(level.name, "Medium");
            assert_eq!(level.shadows, 1);
            assert_eq!(level.shadow_resolution, 1);
            assert!((level.shadow_distance - 70.0).abs() < 1e-6);
            assert_eq!(
                shadow_settings_for_quality(level),
                ShadowSettings {
                    enabled: true,
                    soft: false,
                    resolution_index: 1,
                    distance: 70.0,
                }
            );
        }
        Ok(())
    }

    #[test]
    fn switching_quality_level_dynamically_reapplies_shadow_settings_and_v_sync_count() {
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let mut low = sample_quality_level("Low", 0, 0, 40.0);
        low.v_sync_count = 0;
        let mut medium = sample_quality_level("Medium", 1, 1, 70.0);
        medium.v_sync_count = 1;
        let mut high = sample_quality_level("High", 2, 2, 50.0);
        high.v_sync_count = 2;
        runtime.quality_settings = QualitySettings {
            current_quality: 2,
            levels: vec![low, medium, high],
            per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 2)],
        };
        let Ok(renderer) = Renderer::new() else {
            return;
        };
        let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
        presenter.bind_scene(&runtime);
        let expect_shadow = |enabled, soft, resolution_index, distance| ShadowSettings {
            enabled,
            soft,
            resolution_index,
            distance,
        };
        assert_eq!(
            presenter.shadow_settings(),
            expect_shadow(true, true, 2, 50.0)
        );
        assert_eq!(presenter.v_sync_count(), 2);

        assert!(presenter.apply_quality_level(&mut runtime, 0));
        assert_eq!(runtime.quality_settings().current_quality, 0);
        assert_eq!(
            presenter.shadow_settings(),
            expect_shadow(false, false, 0, 40.0)
        );
        assert_eq!(presenter.v_sync_count(), 0);

        assert!(presenter.apply_quality_level(&mut runtime, 1));
        assert_eq!(runtime.quality_settings().current_quality, 1);
        assert_eq!(
            presenter.shadow_settings(),
            expect_shadow(true, false, 1, 70.0)
        );
        assert_eq!(presenter.v_sync_count(), 1);

        presenter.set_v_sync_count(0);
        assert_eq!(presenter.v_sync_count(), 0);
        assert_eq!(super::v_sync_count_for_runtime(&runtime), 1);

        assert!(!presenter.apply_quality_level(&mut runtime, 99));
        assert_eq!(runtime.quality_settings().current_quality, 1);
    }

    #[test]
    fn display_settings_state_tracks_resolution_fullscreen_pacing_and_quit() {
        let mut display = super::DisplaySettingsState::new(1280, 720, false, 1, -1, 0);
        assert_eq!(display.width(), 1280);
        assert_eq!(display.height(), 720);
        assert!(!display.full_screen());
        assert_eq!(display.v_sync_count(), 1);
        assert_eq!(display.target_frame_rate(), -1);
        assert_eq!(display.frame_interval(), None);
        assert!(!display.quit_requested());

        assert!(display.set_resolution(1920, 1080, true));
        assert_eq!(display.width(), 1920);
        assert_eq!(display.height(), 1080);
        assert!(display.full_screen());
        assert_eq!(
            display.take_pending_window_reconfigure(),
            Some((1920, 1080, true))
        );
        assert_eq!(display.take_pending_window_reconfigure(), None);

        assert!(!display.set_resolution(0, 1080, false));
        assert!(!display.set_resolution(1920, 0, false));
        assert_eq!(display.width(), 1920);
        assert_eq!(display.height(), 1080);

        display.set_full_screen(false);
        assert!(!display.full_screen());
        assert_eq!(
            display.take_pending_window_reconfigure(),
            Some((1920, 1080, false))
        );

        display.set_target_frame_rate(60);
        assert_eq!(display.target_frame_rate(), 60);
        assert_eq!(display.frame_interval(), None);

        display.set_v_sync_count(0);
        assert_eq!(display.v_sync_count(), 0);
        let interval = display.frame_interval().unwrap_or_default();
        assert!((interval.as_secs_f64() - (1.0 / 60.0)).abs() < 1e-6);

        display.set_target_frame_rate(0);
        assert_eq!(display.frame_interval(), None);
        display.set_target_frame_rate(-1);
        assert_eq!(display.frame_interval(), None);

        display.request_quit();
        assert!(display.quit_requested());
        display.clear_quit_request();
        assert!(!display.quit_requested());
    }

    #[test]
    fn runtime_display_ffi_controls_resolution_vsync_frame_rate_quality_and_quit() {
        super::unitas_runtime_display_reset();
        assert_eq!(super::unitas_runtime_display_width(), 1280);
        assert_eq!(super::unitas_runtime_display_height(), 720);
        assert_eq!(super::unitas_runtime_display_full_screen(), 0);
        assert_eq!(super::unitas_runtime_display_v_sync_count(), 1);
        assert_eq!(super::unitas_runtime_display_target_frame_rate(), -1);
        assert_eq!(super::unitas_runtime_display_quit_requested(), 0);

        assert_eq!(
            super::unitas_runtime_display_set_resolution(1600, 900, 1),
            0
        );
        assert_eq!(super::unitas_runtime_display_width(), 1600);
        assert_eq!(super::unitas_runtime_display_height(), 900);
        assert_eq!(super::unitas_runtime_display_full_screen(), 1);
        assert_eq!(super::unitas_runtime_display_set_resolution(0, 900, 0), -2);

        assert_eq!(super::unitas_runtime_display_set_full_screen(0), 0);
        assert_eq!(super::unitas_runtime_display_full_screen(), 0);

        assert_eq!(super::unitas_runtime_display_set_v_sync_count(0), 0);
        assert_eq!(super::unitas_runtime_display_v_sync_count(), 0);
        assert_eq!(super::unitas_runtime_display_set_v_sync_count(2), 0);
        assert_eq!(super::unitas_runtime_display_v_sync_count(), 2);

        assert_eq!(super::unitas_runtime_display_set_target_frame_rate(120), 0);
        assert_eq!(super::unitas_runtime_display_target_frame_rate(), 120);

        assert_eq!(super::unitas_runtime_display_set_quality_level(1), 0);
        assert_eq!(super::unitas_runtime_display_quality_level(), 1);

        assert_eq!(super::unitas_runtime_display_request_quit(), 0);
        assert_eq!(super::unitas_runtime_display_quit_requested(), 1);
        super::unitas_runtime_display_reset();
        assert_eq!(super::unitas_runtime_display_quit_requested(), 0);
    }

    pub(crate) fn write_hud_canvas_scene(
        dir: &Path,
        sprite_guid: &str,
    ) -> Option<std::path::PathBuf> {
        use std::fs;
        let _ = fs::remove_dir_all(dir);
        let assets_dir = dir.join("Assets");
        let scenes_dir = assets_dir.join("Scenes");
        let settings_dir = dir.join("ProjectSettings");
        fs::create_dir_all(&scenes_dir).ok()?;
        fs::create_dir_all(&settings_dir).ok()?;
        // Cooked UI images bake from the project texture; write a 2x2 TGA the
        // cook path can resolve by GUID so the canvas keeps the sprite.
        let mut tga = vec![0u8; 18 + 2 * 2 * 3];
        tga[2] = 2;
        tga[12..14].copy_from_slice(&2u16.to_le_bytes());
        tga[14..16].copy_from_slice(&2u16.to_le_bytes());
        tga[16] = 24;
        tga[17] = 0x20;
        for chunk in tga[18..].chunks_exact_mut(3) {
            chunk[0] = 64;
            chunk[1] = 128;
            chunk[2] = 255;
        }
        let texture_path = assets_dir.join("Badge.tga");
        fs::write(&texture_path, tga).ok()?;
        fs::write(
            assets_dir.join("Badge.tga.meta"),
            format!(
                "fileFormatVersion: 2\nguid: {sprite_guid}\nTextureImporter:\n  sRGBTexture: 1\n"
            ),
        )
        .ok()?;
        let mut sprite_rgba = unitas_render::Rgba8::new(2, 2);
        sprite_rgba.pixels.copy_from_slice(&[
            255, 128, 64, 255, 255, 128, 64, 255, 255, 128, 64, 255, 255, 128, 64, 255,
        ]);
        unitas_render::ui_pass::register_ui_sprite_image(sprite_guid, sprite_rgba);
        let scene_yaml = format!(
            "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &1\nGameObject:\n  m_Name: HudCanvas\n--- !u!224 &2\nRectTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n  m_AnchorMin: {{x: 0, y: 0}}\n  m_AnchorMax: {{x: 1, y: 1}}\n  m_AnchoredPosition: {{x: 0, y: 0}}\n  m_SizeDelta: {{x: 0, y: 0}}\n  m_Pivot: {{x: 0.5, y: 0.5}}\n--- !u!223 &3\nCanvas:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_RenderMode: 0\n  m_SortingOrder: 0\n--- !u!1 &5\nGameObject:\n  m_Name: BadgeImage\n--- !u!224 &6\nRectTransform:\n  m_GameObject: {{fileID: 5}}\n  m_Father: {{fileID: 2}}\n  m_AnchorMin: {{x: 0, y: 1}}\n  m_AnchorMax: {{x: 0, y: 1}}\n  m_AnchoredPosition: {{x: 20, y: -20}}\n  m_SizeDelta: {{x: 40, y: 40}}\n  m_Pivot: {{x: 0, y: 1}}\n--- !u!114 &7\nMonoBehaviour:\n  m_GameObject: {{fileID: 5}}\n  m_Enabled: 1\n  m_Script: {{fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}}\n  m_Color: {{r: 1, g: 0.5, b: 0.25, a: 0.75}}\n  m_Sprite: {{fileID: 21300000, guid: {sprite_guid}, type: 3}}\n--- !u!1 &8\nGameObject:\n  m_Name: HeaderLabel\n--- !u!224 &9\nRectTransform:\n  m_GameObject: {{fileID: 8}}\n  m_Father: {{fileID: 2}}\n  m_AnchorMin: {{x: 0, y: 1}}\n  m_AnchorMax: {{x: 0, y: 1}}\n  m_AnchoredPosition: {{x: 80, y: -20}}\n  m_SizeDelta: {{x: 120, y: 24}}\n  m_Pivot: {{x: 0, y: 1}}\n--- !u!114 &10\nMonoBehaviour:\n  m_GameObject: {{fileID: 8}}\n  m_Enabled: 1\n  m_Script: {{fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}}\n  m_Text: \"Line 1\\nLine 2\"\n  m_FontSize: 18\n  m_Color: {{r: 1, g: 1, b: 1, a: 1}}\n"
        );
        let scene_path = scenes_dir.join("Hud.unity");
        fs::write(&scene_path, scene_yaml).ok()?;
        Some(scene_path)
    }

    #[test]
    fn canvas_ui_items_map_sprites_alignment_wrap_and_clip_rect_one_to_one() {
        use std::fs;
        use unitas_render::glyphs::{HorizontalAlign, VerticalAlign};

        let dir = std::env::temp_dir().join(format!(
            "unitas_presenter_canvas_ui_items_{}",
            std::process::id()
        ));
        let sprite_guid = "22222222222222222222222222222222";
        let Some(scene_path) = write_hud_canvas_scene(&dir, sprite_guid) else {
            return;
        };
        let Ok(mut runtime) = Runtime::new() else {
            return;
        };
        let payload = match unitas_asset::cooked_scene::cook_scene_payload(&scene_path) {
            Ok(payload) => payload,
            Err(_) => return,
        };
        if runtime.load_cooked_scene_bytes(&payload).is_err() {
            return;
        }
        let label_id = runtime
            .find_entity_by_name("HeaderLabel")
            .map_or(0, |entity| entity.as_u64());
        assert!(runtime.set_ui_text_layout(
            label_id,
            crate::canvas::TextLayoutConfig {
                alignment: crate::canvas::TextAnchor::MiddleCenter,
                horizontal_overflow: crate::canvas::HorizontalWrapMode::Wrap,
                vertical_overflow: crate::canvas::VerticalWrapMode::Truncate,
                line_spacing: 1.5,
            },
        ));
        let draw_items = runtime.ui_draw_items_for([800.0, 600.0]);
        let items = canvas_ui_items(&runtime, 800, 600);
        let _ = fs::remove_dir_all(&dir);

        assert_eq!(
            items.len(),
            draw_items.len(),
            "the canvas items must keep the runtime draw items one to one"
        );
        let mut rects = Vec::new();
        let mut texts = Vec::new();
        for (item, draw) in items.iter().zip(draw_items.iter()) {
            match item {
                CanvasUiItem::Rect(rect) => {
                    assert!(
                        draw.text.is_none(),
                        "the canvas items lost the runtime draw order"
                    );
                    rects.push(rect);
                }
                CanvasUiItem::Text(text) => {
                    assert!(
                        draw.text.is_some(),
                        "the canvas items lost the runtime draw order"
                    );
                    texts.push(text);
                }
            }
        }

        assert_eq!(rects.len(), 1);
        assert_eq!(rects[0].rect, [20.0, 20.0, 40.0, 40.0]);
        assert_eq!(rects[0].color, [1.0, 0.5, 0.25, 0.75]);
        assert!(
            rects[0].sprite.is_some(),
            "canvas_ui_items dropped the UI sprite texture"
        );
        if let Some(sprite) = &rects[0].sprite {
            assert_eq!(sprite.width, 2);
            assert_eq!(sprite.height, 2);
        }

        assert_eq!(texts.len(), 1);
        assert_eq!(texts[0].text, "Line 1\nLine 2");
        assert_eq!(texts[0].rect, [80.0, 20.0, 120.0, 24.0]);
        assert_eq!(texts[0].horizontal_align, HorizontalAlign::Center);
        assert_eq!(texts[0].vertical_align, VerticalAlign::Middle);
        assert!(texts[0].wrap);
        assert_eq!(texts[0].max_width, Some(120.0));
        assert_eq!(texts[0].line_spacing, 1.5);
        assert_eq!(texts[0].clip_rect, Some([80.0, 20.0, 120.0, 24.0]));
    }

    #[cfg(feature = "device")]
    #[test]
    fn audio_underflow_query_reports_zero_without_a_device_output() {
        let Ok(renderer) = Renderer::new() else {
            return;
        };
        let presenter = GpuFramePresenter::new(Arc::new(renderer));
        assert_eq!(presenter.total_audio_underflow_frames(), 0);
        assert_eq!(presenter.total_audio_frames_pushed(), 0);
    }

    #[cfg(feature = "device")]
    #[test]
    fn audio_mix_hook_replaces_the_bound_runtime_mix() -> Result<(), Box<dyn std::error::Error>> {
        let Ok(renderer) = Renderer::new() else {
            return Ok(());
        };
        let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
        let mut runtime = Runtime::new()?;
        runtime.audio_mut().set_device_sample_rate(8);
        let clip = runtime
            .audio_mut()
            .register_clip(unitas_audio::AudioClip::new(1, 8, vec![1.0; 16]));
        let entity = unitas_core::EntityId::new(9);
        runtime.audio_mut().ensure_source(entity);
        runtime.audio_mut().set_source_clip(entity, Some(clip));
        runtime.audio_mut().play(entity, false);

        presenter.set_audio_mix_hook(|_rate, frames, output| {
            assert_eq!(output.len(), frames * unitas_audio::OUTPUT_CHANNELS);
            output.fill(0.125);
            Ok(())
        });
        presenter.update_window_frame(
            &mut runtime,
            &FrameInfo {
                frame_index: 0,
                width: 64,
                height: 64,
                delta_seconds: 0.5,
            },
        )?;
        assert!(
            presenter
                .last_mixed_samples()
                .iter()
                .all(|sample| (*sample - 0.125).abs() < f32::EPSILON),
            "the hook must fill the device mix buffer instead of the bound runtime"
        );
        assert_eq!(
            runtime.audio().mixer_sample(),
            0,
            "the orphan runtime must not advance when a mix hook owns the producer"
        );
        Ok(())
    }
}
#[cfg(test)]
mod alloc_probe {
    use std::alloc::{GlobalAlloc, Layout, System};
    use std::cell::Cell;

    use unitas_audio::{AudioClip, AudioMixerGroup};
    use unitas_core::EntityId;

    use crate::Runtime;
    use crate::web_presenter::mix_web_frame_into_reused_buffer;

    use super::mix_desktop_frame_into_reused_buffer;

    thread_local! {
        static ARMED: Cell<bool> = const { Cell::new(false) };
        static ALLOCATIONS: Cell<u64> = const { Cell::new(0) };
        static REALLOCATIONS: Cell<u64> = const { Cell::new(0) };
    }

    struct CountingAlloc;

    impl CountingAlloc {
        fn armed() -> bool {
            ARMED.try_with(|armed| armed.get()).unwrap_or(false)
        }

        fn count_allocations() {
            let _ = ALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        }

        fn count_reallocations() {
            let _ = REALLOCATIONS.try_with(|count| count.set(count.get() + 1));
        }
    }

    // SAFETY: CountingAlloc only observes allocation traffic when armed and
    // otherwise delegates every GlobalAlloc method to the System allocator,
    // so the contract of GlobalAlloc stays identical to System's.
    unsafe impl GlobalAlloc for CountingAlloc {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            if Self::armed() {
                Self::count_allocations();
            }
            // SAFETY: the caller passes a valid layout with a non-zero size.
            unsafe { System.alloc(layout) }
        }

        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            // SAFETY: the caller passes the pointer and layout this allocator
            // handed out.
            unsafe { System.dealloc(ptr, layout) }
        }

        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            if Self::armed() {
                Self::count_allocations();
            }
            // SAFETY: the caller passes a valid layout with a non-zero size.
            unsafe { System.alloc_zeroed(layout) }
        }

        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
            if Self::armed() {
                Self::count_reallocations();
            }
            // SAFETY: the caller passes the pointer and layout this allocator
            // handed out.
            unsafe { System.realloc(ptr, layout, new_size) }
        }
    }

    #[global_allocator]
    static ALLOCATOR: CountingAlloc = CountingAlloc;

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct AllocEvents {
        allocations: u64,
        reallocations: u64,
    }

    impl AllocEvents {
        fn growth_events(&self) -> u64 {
            self.allocations + self.reallocations
        }
    }

    fn measure<T>(body: impl FnOnce() -> T) -> (T, AllocEvents) {
        ALLOCATIONS.with(|count| count.set(0));
        REALLOCATIONS.with(|count| count.set(0));
        ARMED.with(|armed| armed.set(true));
        let value = body();
        ARMED.with(|armed| armed.set(false));
        let events = AllocEvents {
            allocations: ALLOCATIONS.with(|count| count.get()),
            reallocations: REALLOCATIONS.with(|count| count.get()),
        };
        (value, events)
    }

    fn runtime_with_sfx_lowpass_tone() -> Result<Runtime, Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        runtime.audio_mut().set_device_sample_rate(8);
        let clip_id = runtime.audio_mut().register_clip(AudioClip::new(
            1,
            8,
            vec![0.25, 0.5, 0.75, 1.0, 0.25, 0.5, 0.75, 1.0],
        ));
        let entity = EntityId::new(7);
        runtime.audio_mut().ensure_source(entity);
        runtime.audio_mut().set_source_clip(entity, Some(clip_id));
        runtime
            .audio_mut()
            .set_source_group(entity, AudioMixerGroup::Sfx);
        runtime.audio_mut().play(entity, false);
        runtime.audio_mut().set_audio_deferred(false);
        Ok(runtime)
    }

    #[test]
    fn the_probe_observes_a_known_allocation() {
        let (samples, events) = measure(|| vec![0.0f32; 64]);
        assert_eq!(samples.len(), 64);
        assert!(
            events.growth_events() >= 1,
            "the counting allocator must observe a known allocation, saw {events:?}"
        );
    }

    #[test]
    fn the_desktop_producer_reuses_one_output_buffer() -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = runtime_with_sfx_lowpass_tone()?;
        let sample_count = 4 * unitas_audio::OUTPUT_CHANNELS;
        let mut buffer: Vec<f32> = Vec::new();
        for _ in 0..4 {
            mix_desktop_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
        }
        assert_eq!(buffer.len(), sample_count);
        let mut per = Vec::new();
        for _ in 0..8 {
            let ((), events) = measure(|| {
                mix_desktop_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
            });
            per.push(events);
        }
        assert_eq!(
            per.iter().map(|e| e.growth_events()).sum::<u64>(),
            0,
            "a produced desktop frame must not allocate, per-call {per:?}"
        );
        Ok(())
    }

    #[test]
    fn the_web_producer_reuses_one_output_buffer() -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = runtime_with_sfx_lowpass_tone()?;
        let sample_count = 735 * unitas_audio::OUTPUT_CHANNELS;
        let mut buffer: Vec<f32> = Vec::new();
        mix_web_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
        assert!(
            buffer.iter().any(|sample| *sample != 0.0),
            "the produced frame must carry audio"
        );
        let ((), events) = measure(|| {
            for _ in 0..8 {
                mix_web_frame_into_reused_buffer(&mut buffer, sample_count, &mut runtime);
            }
        });
        assert_eq!(buffer.len(), sample_count);
        assert_eq!(
            events.allocations, 0,
            "a produced browser frame must not allocate a fresh output buffer, saw {events:?}"
        );
        assert_eq!(
            events.reallocations, 0,
            "a produced browser frame must not reallocate the output buffer, saw {events:?}"
        );
        Ok(())
    }
}
