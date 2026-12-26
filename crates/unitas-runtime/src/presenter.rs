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
use unitas_render::gpu::OffscreenCameraPass;
use unitas_render::{
    Camera, DirectionalLight, GpuMaterialInstance, Image, Light2D, Mat4, Material, PostSettings,
    RenderError, RenderScene, Renderer, ShadowSettings, SurfaceFrame, TextOverlayItem, Vec3,
    cull::Frustum, gpu::GpuLight, look_at,
};
#[cfg(feature = "device")]
use winit::window::Window;

use crate::Runtime;
use crate::canvas::WorldCameraTransform;
use crate::canvas_gpu::canvas_ui_items;
#[cfg(feature = "device")]
use crate::input::InputState;
use crate::post_volumes::{
    BlendedPost, BlendedPostFields, CameraPostLayer, PostBlendCache, VolumeContribution,
    VolumeContributorReport,
};
use crate::runtime::runtime_render::ScenePostVolume;
use crate::runtime::{RenderCameraParams, RenderLight};

pub use crate::runtime_reports::{
    POST_VOLUME_KIND_POST_PROCESS_LAYER, POST_VOLUME_KIND_POST_PROCESS_VOLUME,
    POST_VOLUME_KIND_VOLUME, PostVolumeBlendedFields, PostVolumeCameraReport,
    PostVolumeContributor, PostVolumeDiagnostic, PostVolumeReport,
};

pub(crate) mod gpu_scene;

pub(crate) use gpu_scene::scene_gpu_meshes_for_frustum;
pub use gpu_scene::{
    GpuMeshBinding, collect_gpu_material_instances_for_culling_mask,
    collect_gpu_material_instances_from, effect_model_mat4, gpu_material_for, scene_gpu_meshes,
    video_camera_plane_bindings_for_camera,
};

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

    /// Reports the queued window reconfigure without consuming it.
    ///
    /// The take is one-shot, so a caller that only needs to know whether a
    /// reconfigure is still queued reads it here and leaves it for the
    /// window that applies it.
    pub fn pending_window_reconfigure(&self) -> Option<(u32, u32, bool)> {
        self.pending_window_reconfigure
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
        cascade_count: level.shadow_cascades,
        cascade2_split: level.shadow_cascade2_split as f32,
        cascade4_splits: [
            level.shadow_cascade4_split[0] as f32,
            level.shadow_cascade4_split[1] as f32,
            level.shadow_cascade4_split[2] as f32,
        ],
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

/// The base fields a camera's post blend starts from: the settings the
/// camera renders with when no volume applies.
pub fn blended_fields_from_post(settings: &PostSettings) -> BlendedPostFields {
    BlendedPostFields {
        tonemapping_mode: settings.tonemapping_mode,
        bloom_intensity: settings.bloom_intensity,
        bloom_threshold: settings.bloom_threshold,
        post_exposure: settings.post_exposure,
        contrast: settings.contrast,
        color_filter: settings.color_filter,
        white_balance_temperature: settings.white_balance_temperature,
        white_balance_tint: settings.white_balance_tint,
        lift: settings.lift,
        gamma: settings.gamma,
        gain: settings.gain,
        vignette_intensity: settings.vignette_intensity,
        vignette_smoothness: settings.vignette_smoothness,
    }
}

/// The settings a camera renders with after its volumes blended over the
/// base settings. The settings the blend does not own, the enable flag and
/// the exposure, stay as they were.
pub fn post_settings_from_blended(
    base: &PostSettings,
    blended: &BlendedPostFields,
) -> PostSettings {
    PostSettings {
        enabled: base.enabled,
        exposure: base.exposure,
        bloom_threshold: blended.bloom_threshold,
        bloom_intensity: blended.bloom_intensity,
        tonemapping_mode: blended.tonemapping_mode,
        color_filter: blended.color_filter,
        contrast: blended.contrast,
        post_exposure: blended.post_exposure,
        white_balance_temperature: blended.white_balance_temperature,
        white_balance_tint: blended.white_balance_tint,
        lift: blended.lift,
        gamma: blended.gamma,
        gain: blended.gain,
        vignette_intensity: blended.vignette_intensity,
        vignette_smoothness: blended.vignette_smoothness,
    }
}

/// The position a camera blends its post volumes from: the position of the
/// entity the camera belongs to.
fn camera_position(runtime: &Runtime, entity: Option<EntityId>) -> [f32; 3] {
    entity
        .and_then(|entity| runtime.entity_transform(entity))
        .map(|transform| transform.translation)
        .unwrap_or([0.0, 0.0, 0.0])
}

/// The name of a camera, as the report spells it.
fn camera_name(runtime: &Runtime, entity: Option<EntityId>, handle: u64) -> String {
    entity
        .and_then(|entity| runtime.scene_graph().and_then(|graph| graph.entity(entity)))
        .map(|entity| entity.name.clone())
        .unwrap_or_else(|| format!("camera {handle}"))
}

/// What one camera's post blend was made of: the volumes that took part,
/// the camera's own layer and the blended parameters.
fn post_volume_camera_report(
    camera: String,
    handle: u64,
    blended: &BlendedPost,
    volumes: &[ScenePostVolume],
    layer: Option<&CameraPostLayer>,
) -> PostVolumeCameraReport {
    let contributors = blended
        .contributors
        .iter()
        .map(|contributor| PostVolumeContributor {
            profile_guid: contributor.profile_guid.clone(),
            kind: contributor_kind(volumes, contributor),
            is_global: contributor.is_global,
            priority: contributor.priority,
            weight: contributor.weight,
            applied: contributor.applied,
        })
        .collect();
    PostVolumeCameraReport {
        camera,
        camera_handle: handle,
        contributors,
        layer: layer.map(|layer| PostVolumeContributor {
            profile_guid: layer.profile_guid.clone(),
            kind: POST_VOLUME_KIND_POST_PROCESS_LAYER.to_string(),
            is_global: false,
            priority: 0.0,
            weight: layer.weight,
            applied: layer.weight > 0.0,
        }),
        fields: post_volume_blended_fields(&blended.fields),
    }
}

/// The kind of the volume component a contributor came from.
fn contributor_kind(volumes: &[ScenePostVolume], contributor: &VolumeContributorReport) -> String {
    volumes
        .iter()
        .find(|volume| {
            volume.contribution.profile_guid == contributor.profile_guid
                && volume.contribution.priority == contributor.priority
                && volume.contribution.is_global == contributor.is_global
        })
        .or_else(|| {
            volumes
                .iter()
                .find(|volume| volume.contribution.profile_guid == contributor.profile_guid)
        })
        .map(|volume| volume.kind.clone())
        .unwrap_or_default()
}

/// The blended parameters of a camera, as the report spells them.
fn post_volume_blended_fields(fields: &BlendedPostFields) -> PostVolumeBlendedFields {
    PostVolumeBlendedFields {
        tonemapping_mode: fields.tonemapping_mode,
        bloom_intensity: fields.bloom_intensity,
        bloom_threshold: fields.bloom_threshold,
        post_exposure: fields.post_exposure,
        contrast: fields.contrast,
        color_filter: fields.color_filter,
        white_balance_temperature: fields.white_balance_temperature,
        white_balance_tint: fields.white_balance_tint,
        lift: fields.lift,
        gamma: fields.gamma,
        gain: fields.gain,
        vignette_intensity: fields.vignette_intensity,
        vignette_smoothness: fields.vignette_smoothness,
    }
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
    runtime.bump_quality_shadow_generation();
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

pub struct StagedCameraPass<'a> {
    pub handle: u64,
    pub entity: Option<EntityId>,
    pub camera: Camera,
    pub view: Mat4,
    pub background: [f32; 3],
    pub instances: Vec<GpuMaterialInstance<'a>>,
    /// The post settings this camera renders with: the blend of the
    /// scene's post-processing volumes over the presenter's settings.
    pub post: PostSettings,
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

/// The configuration a caller made to a staged binding, so a re-stage keeps
/// it: a binding the caller hid stays hidden, and the material and colour
/// the caller overrode stay theirs.
#[derive(Clone, Default)]
struct BindingOverride {
    hidden: bool,
    material: Option<Material>,
    color: Option<[f32; 3]>,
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
    last_quality_shadow_generation: Option<u64>,
    staged_camera: Option<u64>,
    staged_viewport: Option<(u32, u32)>,
    material_refreshes: u64,
    state: SceneState,
    overlay: Vec<TextOverlayItem>,
    overlay_source: Option<Arc<Mutex<Vec<TextOverlayItem>>>>,
    overlay_drawn: bool,
    audio_paused: bool,
    last_error: Option<WindowError>,
    /// The blended post settings of every camera, by camera handle.
    blended_posts: HashMap<u64, PostSettings>,
    /// The cache that keeps a camera's post blend until the volumes, the
    /// camera or the camera's position change.
    post_blend_cache: PostBlendCache,
    /// What the last post blend was made of.
    post_volume_report: PostVolumeReport,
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
            last_quality_shadow_generation: None,
            staged_camera: None,
            staged_viewport: None,
            material_refreshes: 0,
            state: SceneState::default(),
            overlay: Vec::new(),
            overlay_source: None,
            overlay_drawn: false,
            audio_paused: false,
            last_error: None,
            blended_posts: HashMap::new(),
            post_blend_cache: PostBlendCache::new(),
            post_volume_report: PostVolumeReport::default(),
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
        let mut staged = scene_gpu_meshes_for_frustum(runtime, frustum.as_ref());
        staged.extend(self.video_overlay_bindings(runtime, camera));
        self.restage_meshes(runtime, staged);
        self.scene_generation = Some(runtime.renderer_set_generation());
        self.state.camera_generation = Some(runtime.camera_generation());
        self.staged_camera = camera;
        self.staged_viewport = Some((width, height));
    }
    /// The camera-plane video overlays the frame draws with: the decoded
    /// frame of every live video player, drawn in front of the camera the
    /// frame draws with.
    fn video_overlay_bindings(
        &self,
        runtime: &Runtime,
        camera: Option<u64>,
    ) -> Vec<GpuMeshBinding> {
        let camera_entity = camera.and_then(|camera| runtime.camera_entity(camera));
        gpu_scene::video_camera_plane_bindings_for_camera(runtime, camera_entity)
    }
    /// Replaces the staged bindings with the ones the scene holds, keeping
    /// the configuration the caller made to them: a binding the caller hid
    /// stays hidden and the material it overrode stays theirs.
    fn restage_meshes(&mut self, runtime: &Runtime, staged: Vec<GpuMeshBinding>) {
        let overrides = self.caller_overrides(runtime);
        self.set_meshes(staged);
        self.seed_material_revisions(runtime);
        for binding in &mut self.meshes {
            let Some(entity) = binding.entity else {
                continue;
            };
            let Some(overrode) = overrides.get(&entity) else {
                continue;
            };
            if overrode.hidden {
                binding.enabled = false;
            }
            if let Some(material) = &overrode.material {
                binding.material = Some(material.clone());
            }
            if let Some(color) = overrode.color {
                binding.color = color;
            }
        }
    }
    /// The configuration the caller made to the staged bindings, read from
    /// the bindings against the materials the runtime last supplied: a
    /// binding that differs from them is the caller's, not the scene's.
    fn caller_overrides(&self, runtime: &Runtime) -> HashMap<EntityId, BindingOverride> {
        let mut overrides: HashMap<EntityId, BindingOverride> = HashMap::new();
        let mut effective: Option<HashMap<EntityId, [f32; 3]>> = None;
        for binding in &self.meshes {
            let Some(entity) = binding.entity else {
                continue;
            };
            let mut overrode = BindingOverride {
                hidden: !binding.enabled,
                ..BindingOverride::default()
            };
            if let Some(handle) = binding.material_handle
                && let Some((base_material, base_color)) = self.state.material_bases.get(&handle)
            {
                if binding.material != *base_material {
                    overrode.material = binding.material.clone();
                }
                if binding.color != *base_color {
                    let colors = effective.get_or_insert_with(|| {
                        runtime
                            .scene_renderables()
                            .iter()
                            .map(|renderable| (renderable.entity, renderable.color))
                            .collect()
                    });
                    let current = colors.get(&entity).copied().unwrap_or(*base_color);
                    if binding.color != current {
                        overrode.color = Some(binding.color);
                    }
                }
            }
            if overrode.hidden || overrode.material.is_some() || overrode.color.is_some() {
                overrides.insert(entity, overrode);
            }
        }
        overrides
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
        let mut meshes = scene_gpu_meshes(runtime);
        meshes.extend(self.video_overlay_bindings(runtime, runtime.scene_camera_handle()));
        self.set_meshes(meshes);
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
            let mut staged = scene_gpu_meshes_for_frustum(runtime, frustum.as_ref());
            staged.extend(self.video_overlay_bindings(runtime, self.staged_camera));
            self.restage_meshes(runtime, staged);
            self.scene_generation = Some(generation);
            self.state.camera_generation = Some(camera_generation);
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

    pub(crate) fn sync_quality_shadow_settings(&mut self, runtime: &Runtime) {
        let generation = runtime.quality_shadow_generation();
        if self.last_quality_shadow_generation == Some(generation) {
            return;
        }
        self.set_shadow_settings(shadow_settings_for_runtime(runtime));
        self.last_quality_shadow_generation = Some(generation);
    }

    pub fn set_post_settings(&mut self, settings: PostSettings) {
        self.renderer.set_post_settings(settings);
    }

    pub fn post_settings(&self) -> PostSettings {
        self.renderer.post_settings()
    }

    /// Blends the scene's post-processing volumes for every camera and
    /// keeps the result until the volumes, the camera or the camera's
    /// position change.
    fn refresh_post_volumes(&mut self, runtime: &Runtime) {
        let base = self.renderer.post_settings();
        let fields = blended_fields_from_post(&base);
        let volumes = runtime.post_volume_contributions();
        let contributions: Vec<VolumeContribution> = volumes
            .iter()
            .map(|volume| volume.contribution.clone())
            .collect();
        let revision = runtime.post_volume_revision();
        let mut blended_posts = HashMap::new();
        let mut report = PostVolumeReport {
            diagnostics: runtime.post_volume_diagnostics().to_vec(),
            ..PostVolumeReport::default()
        };
        let cameras = runtime.ordered_scene_cameras();
        if cameras.is_empty() {
            // The frame draws through the presenter's own camera when the
            // scene has none.
            let entity = self.camera_binding.entity;
            let position = camera_position(runtime, entity);
            let layer = runtime.camera_post_layer(entity);
            let blended = self.post_blend_cache.evaluate(
                0,
                position,
                revision,
                &fields,
                &contributions,
                layer.as_ref(),
            );
            blended_posts.insert(0, post_settings_from_blended(&base, &blended.fields));
            report.cameras.push(post_volume_camera_report(
                String::from("presenter camera"),
                0,
                blended,
                &volumes,
                layer.as_ref(),
            ));
        }
        for (handle, camera) in cameras {
            let position = camera_position(runtime, camera.entity);
            let layer = runtime.camera_post_layer(camera.entity);
            let blended = self.post_blend_cache.evaluate(
                handle,
                position,
                revision,
                &fields,
                &contributions,
                layer.as_ref(),
            );
            blended_posts.insert(handle, post_settings_from_blended(&base, &blended.fields));
            report.cameras.push(post_volume_camera_report(
                camera_name(runtime, camera.entity, handle),
                handle,
                blended,
                &volumes,
                layer.as_ref(),
            ));
        }
        self.blended_posts = blended_posts;
        self.post_volume_report = report;
    }

    /// The blended post settings of a camera: its own blend when the scene
    /// has volumes, the presenter's settings otherwise.
    fn post_settings_for_camera(&self, handle: u64) -> PostSettings {
        self.blended_posts
            .get(&handle)
            .copied()
            .unwrap_or_else(|| self.renderer.post_settings())
    }

    /// What the last post blend was made of: the contributing volumes, the
    /// camera's own layer, the blended parameters and the diagnostics the
    /// volumes raised.
    pub fn post_volume_report(&self) -> &PostVolumeReport {
        &self.post_volume_report
    }

    /// How many times a camera's post blend actually ran.
    pub fn post_blend_evaluations(&self) -> u64 {
        self.post_blend_cache.evaluation_count()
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

    /// Stages ordered per-camera passes (sorted by camera depth ascending)
    /// with each camera's projection, view, background, and culling-mask
    /// filtered instances.
    pub fn stage_camera_passes<'b>(
        &'b mut self,
        runtime: &'b Runtime,
        width: u32,
        height: u32,
    ) -> Vec<StagedCameraPass<'b>> {
        let material_generation = runtime.material_generation();
        if self.state.material_generation != Some(material_generation) {
            self.state.material_generation = Some(material_generation);
            self.refresh_materials(runtime);
        }
        self.refresh_post_volumes(runtime);
        let fallback = if runtime.ordered_scene_cameras().is_empty() {
            Some(self.resolved_camera_and_view(runtime, width, height))
        } else {
            None
        };
        self.stage_camera_passes_ref(runtime, width, height, fallback)
    }

    fn stage_camera_passes_ref<'b>(
        &'b self,
        runtime: &'b Runtime,
        width: u32,
        height: u32,
        fallback: Option<(Camera, Mat4, [f32; 3])>,
    ) -> Vec<StagedCameraPass<'b>> {
        let aspect = if height > 0 {
            width.max(1) as f32 / height as f32
        } else {
            1.0
        };
        let ordered = runtime.ordered_scene_cameras();
        if let Some((camera, view, background)) = fallback {
            let instances = collect_gpu_material_instances_for_culling_mask(
                &self.meshes,
                &self.state.models,
                runtime,
                camera.culling_mask,
            );
            return vec![StagedCameraPass {
                handle: 0,
                entity: self.camera_binding.entity,
                camera,
                view,
                background,
                instances,
                post: self.post_settings_for_camera(0),
            }];
        }
        ordered
            .into_iter()
            .map(|(handle, scene_cam)| {
                let camera = crate::runtime::projection_for(&scene_cam.params, aspect);
                let view = scene_cam
                    .entity
                    .and_then(|entity| runtime.entity_transform(entity))
                    .map(|transform| view_matrix_from_transform(&transform))
                    .unwrap_or(self.camera_binding.view);
                let instances = collect_gpu_material_instances_for_culling_mask(
                    &self.meshes,
                    &self.state.models,
                    runtime,
                    camera.culling_mask,
                );
                StagedCameraPass {
                    handle,
                    entity: scene_cam.entity,
                    camera,
                    view,
                    background: scene_cam.params.background_color,
                    instances,
                    post: self.post_settings_for_camera(handle),
                }
            })
            .collect()
    }

    pub fn render_offscreen(
        &mut self,
        runtime: &Runtime,
        width: u32,
        height: u32,
    ) -> Result<Image, WindowError> {
        self.set_staged_viewport(width, height);
        self.sync_quality_shadow_settings(runtime);
        self.refresh_scene(runtime);
        self.renderer
            .set_sample_count(msaa_sample_count_for_runtime(runtime));
        let ambient = if self.ambient == [0.0, 0.0, 0.0] {
            runtime.ambient()
        } else {
            self.ambient
        };
        self.renderer.set_scene_lighting(&self.lights, ambient);
        self.renderer.set_lights_2d(&self.lights_2d);
        self.apply_environment(runtime);
        let canvas = canvas_ui_items(runtime, width, height);
        let light = self.light;
        let overlay = self.overlay.clone();
        let material_generation = runtime.material_generation();
        if self.state.material_generation != Some(material_generation) {
            self.state.material_generation = Some(material_generation);
            self.refresh_materials(runtime);
        }
        let fallback = if runtime.ordered_scene_cameras().is_empty() {
            Some(self.resolved_camera_and_view(runtime, width, height))
        } else {
            None
        };
        self.refresh_post_volumes(runtime);
        let staged_passes = self.stage_camera_passes_ref(runtime, width, height, fallback);
        let offscreen_passes: Vec<OffscreenCameraPass<'_>> = staged_passes
            .iter()
            .map(|pass| OffscreenCameraPass {
                instances: &pass.instances,
                scene: RenderScene {
                    camera: &pass.camera,
                    view: pass.view,
                    light: &light,
                    background: pass.background,
                },
                post: pass.post,
            })
            .collect();
        let rgba = self.renderer.render_offscreen_cameras_frame_rgba(
            &offscreen_passes,
            (width, height),
            &overlay,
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
        self.sync_quality_shadow_settings(runtime);
        self.apply_pending_display_settings(runtime);
        feed_canvas_presentation(runtime, frame);
        self.mix_and_push_audio(runtime, frame.delta_seconds);
        // The next frame's UpdateAudio must not mix again while this
        // producer keeps owning every frame's transport mix.
        runtime.defer_audio_to_producer();
        Ok(())
    }

    pub fn present_window_frame(&mut self, runtime: &Runtime, frame: &FrameInfo) {
        let width = frame.width.max(1);
        let height = frame.height.max(1);
        self.sync_quality_shadow_settings(runtime);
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
        self.refresh_post_volumes(runtime);
        // The live window path honors the same MSAA request the offscreen and
        // capture paths honor.
        self.renderer
            .set_sample_count(msaa_sample_count_for_runtime(runtime));
        if self.state.sprites_dirty {
            self.renderer.set_sprites(self.state.sprites.clone());
            self.state.sprites_dirty = false;
        }
        let (camera, view, background) = self.resolved_camera_and_view(runtime, width, height);
        // The camera-plane video overlays draw for the camera of the frame,
        // so the video of a player that targets this camera reaches the
        // window.
        let video_bindings =
            video_camera_plane_bindings_for_camera(runtime, self.camera_binding.entity);
        let mut instances =
            collect_gpu_material_instances_from(&self.meshes, &self.state.models, runtime);
        instances.extend(gpu_scene::instances_for_bindings(
            &video_bindings,
            &[],
            runtime,
            u32::MAX,
        ));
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
            post: self.post_settings_for_camera(self.staged_camera.unwrap_or(0)),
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
        let video_bindings =
            video_camera_plane_bindings_for_camera(runtime, self.camera_binding.entity);
        let mut instances =
            collect_gpu_material_instances_from(&self.meshes, &self.state.models, runtime);
        instances.extend(gpu_scene::instances_for_bindings(
            &video_bindings,
            &[],
            runtime,
            u32::MAX,
        ));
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

/// Feeds the canvas the transform of the camera of the frame and the
/// composition of the IME, so a world-space canvas draws through the camera
/// and a composition draws in the focused field.
pub fn feed_canvas_presentation(runtime: &mut Runtime, frame: &FrameInfo) {
    let world_camera = world_camera_transform(runtime, frame);
    let preedit = runtime.ime_preedit();
    let preedit_caret = runtime.ime_preedit_caret();
    let screen_size = [frame.width as f32, frame.height as f32];
    for scene in &mut runtime.scenes {
        let canvas = scene.ui.canvas_mut();
        canvas.set_world_camera(world_camera);
        let focused = canvas
            .focused_button(screen_size)
            .filter(|entity| canvas.input_field(*entity).is_some());
        if let Some(entity) = focused {
            canvas.set_input_field_preedit(entity, &preedit, preedit_caret);
        }
    }
}

/// The view-projection of the camera of the frame, so a world-space canvas
/// draws through the camera the frame draws with.
fn world_camera_transform(runtime: &Runtime, frame: &FrameInfo) -> Option<WorldCameraTransform> {
    let aspect = if frame.height > 0 {
        frame.width.max(1) as f32 / frame.height as f32
    } else {
        1.0
    };
    let (_, scene_camera) = runtime.ordered_scene_cameras().into_iter().next()?;
    let projection =
        crate::runtime::projection_for(&scene_camera.params, aspect).projection_matrix();
    let view = scene_camera
        .entity
        .and_then(|entity| runtime.entity_transform(entity))
        .map(|transform| view_matrix_from_transform(&transform))
        .unwrap_or_else(Mat4::identity);
    let view_projection = projection.mul_mat4(&view);
    Some(WorldCameraTransform::from_view_projection(
        *view_projection.as_array(),
    ))
}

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
#[path = "presenter_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "presenter_alloc_probe.rs"]
mod alloc_probe;
