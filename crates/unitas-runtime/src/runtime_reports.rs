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
