//! The render-pipeline reports the runtime hands back for a loaded scene.
//!
//! The types live in their own module so the runtime module keeps its size
//! inside the repository's file-size gate; the runtime re-exports them, so
//! every existing path stays valid.

use crate::presenter::EffectiveRenderPipeline;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PipelineSource {
    QualityOverride,
    GraphicsDefault,
    BuiltInDefault,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualityPipelineReport {
    pub level_index: usize,
    pub name: String,
    pub source: PipelineSource,
    pub pipeline: EffectiveRenderPipeline,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum UnsupportedRenderFeature {
    CameraStacking,
    DeferredRendering,
    ForwardPlusRendering,
    Msaa,
    RendererFeatures,
}

impl UnsupportedRenderFeature {
    pub fn name(self) -> &'static str {
        match self {
            UnsupportedRenderFeature::CameraStacking => "camera-stacking",
            UnsupportedRenderFeature::DeferredRendering => "deferred-rendering",
            UnsupportedRenderFeature::ForwardPlusRendering => "forward-plus-rendering",
            UnsupportedRenderFeature::Msaa => "msaa",
            UnsupportedRenderFeature::RendererFeatures => "renderer-features",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct UnsupportedFeatureReport {
    pub camera: String,
    pub level_index: usize,
    pub level_name: String,
    pub feature: UnsupportedRenderFeature,
    pub detail: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct RenderPipelineReport {
    pub levels: Vec<QualityPipelineReport>,
    pub unsupported: Vec<UnsupportedFeatureReport>,
}

/// The kind of an authored post-processing volume component, as the report
/// spells it.
pub const POST_VOLUME_KIND_VOLUME: &str = "volume";
pub const POST_VOLUME_KIND_POST_PROCESS_VOLUME: &str = "post-process-volume";
pub const POST_VOLUME_KIND_POST_PROCESS_LAYER: &str = "post-process-layer";

/// One post-processing volume that took part in a camera's blend.
#[derive(Debug, Clone, PartialEq)]
pub struct PostVolumeContributor {
    /// The guid of the volume profile the component references.
    pub profile_guid: String,
    /// The kind of the authored component: `volume`, `post-process-volume`
    /// or `post-process-layer`.
    pub kind: String,
    /// Whether the volume applies to the whole camera.
    pub is_global: bool,
    /// The priority the volume applies in.
    pub priority: f32,
    /// The effective weight: the authored weight times the influence the
    /// volume has on the camera.
    pub weight: f32,
    /// Whether the volume contributed to any field.
    pub applied: bool,
}

/// The blended post-processing parameters of one camera.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PostVolumeBlendedFields {
    pub tonemapping_mode: u32,
    pub bloom_intensity: f32,
    pub bloom_threshold: f32,
    pub post_exposure: f32,
    pub contrast: f32,
    pub color_filter: [f32; 3],
    pub white_balance_temperature: f32,
    pub white_balance_tint: f32,
    pub lift: [f32; 3],
    pub gamma: [f32; 3],
    pub gain: [f32; 3],
    pub vignette_intensity: f32,
    pub vignette_smoothness: f32,
}

/// What one camera's post-processing blend was made of.
#[derive(Debug, Clone, PartialEq)]
pub struct PostVolumeCameraReport {
    /// The name of the camera the blend belongs to.
    pub camera: String,
    /// The handle of the camera.
    pub camera_handle: u64,
    /// The volumes that took part, in the order they applied.
    pub contributors: Vec<PostVolumeContributor>,
    /// The camera's own post-processing layer, the stack top over the
    /// volumes.
    pub layer: Option<PostVolumeContributor>,
    /// The blended parameters the camera renders with.
    pub fields: PostVolumeBlendedFields,
}

/// A problem with a post-processing volume. The message names the profile
/// and the override.
#[derive(Debug, Clone, PartialEq)]
pub struct PostVolumeDiagnostic {
    /// The profile the problem belongs to.
    pub profile_guid: String,
    /// The override the problem is about.
    pub override_name: String,
    /// The message, naming the profile and the override.
    pub message: String,
}

/// The post-processing volume report of the loaded scene.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct PostVolumeReport {
    /// One entry per camera that blended.
    pub cameras: Vec<PostVolumeCameraReport>,
    /// The problems the volumes raised. An override whose schema the
    /// importer does not know names its profile and the override.
    pub diagnostics: Vec<PostVolumeDiagnostic>,
}
