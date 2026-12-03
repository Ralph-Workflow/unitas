//! Per-camera post-processing volume blending.
//!
//! The scene's post-processing volumes reach the camera through this module:
//! a global volume applies everywhere, a local volume fades in with the
//! distance from the camera to the volume's shape, and the volumes that
//! overlap blend together in priority order. The camera's own
//! post-processing layer applies last, over the result of the volumes.
//!
//! The blend runs on the neutral field set the runtime owns, so the render
//! crate can map the blended fields onto its own settings.

use std::cmp::Ordering;
use std::collections::HashMap;
use std::collections::hash_map::Entry as MapEntry;

/// The post-processing parameters one volume profile overrides. A field the
/// profile does not set stays `None` and keeps whatever the blend started
/// from.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct VolumeProfileOverrides {
    /// The tonemapping mode: 0 none, 1 neutral, 2 ACES.
    pub tonemapping_mode: Option<u32>,
    pub bloom_intensity: Option<f32>,
    pub bloom_threshold: Option<f32>,
    pub post_exposure: Option<f32>,
    pub contrast: Option<f32>,
    pub color_filter: Option<[f32; 3]>,
    pub white_balance_temperature: Option<f32>,
    pub white_balance_tint: Option<f32>,
    pub lift: Option<[f32; 3]>,
    pub gamma: Option<[f32; 3]>,
    pub gain: Option<[f32; 3]>,
    pub vignette_intensity: Option<f32>,
    pub vignette_smoothness: Option<f32>,
}

/// One volume of the scene, with the shape and weight it was authored with.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeContribution {
    pub profile_guid: String,
    pub is_global: bool,
    pub weight: f32,
    pub priority: f32,
    pub blend_distance: f32,
    pub shape_center: [f32; 3],
    pub shape_half_extents: [f32; 3],
    pub overrides: VolumeProfileOverrides,
}

/// The post-processing layer of one camera.
#[derive(Clone, Debug, PartialEq)]
pub struct CameraPostLayer {
    pub profile_guid: String,
    pub weight: f32,
    pub overrides: VolumeProfileOverrides,
}

/// The blended post-processing fields of one camera.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendedPostFields {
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

/// One volume that took part in a camera's post blend.
#[derive(Clone, Debug, PartialEq)]
pub struct VolumeContributorReport {
    pub profile_guid: String,
    pub is_global: bool,
    pub priority: f32,
    /// The effective weight: the authored weight times the influence the
    /// volume has on the camera.
    pub weight: f32,
    pub influence: f32,
    /// Whether the volume contributed to any field.
    pub applied: bool,
}

/// The result of one camera's post blend.
#[derive(Clone, Debug, PartialEq)]
pub struct BlendedPost {
    pub fields: BlendedPostFields,
    /// The volumes that took part, in the order they were applied.
    pub contributors: Vec<VolumeContributorReport>,
}

/// Blends the scene's post-processing volumes for one camera.
///
/// The volumes apply in ascending priority, and a volume that overrides a
/// field blends that field towards its own value by its effective weight.
/// The camera's own layer applies last, over the result of the volumes.
pub fn blend_camera_post(
    base: &BlendedPostFields,
    contributions: &[VolumeContribution],
    camera_position: [f32; 3],
    layer: Option<&CameraPostLayer>,
) -> BlendedPost {
    let mut fields = base.clone();
    let mut contributors = Vec::new();
    for entry in ordered_contributions(contributions, camera_position) {
        if entry.effective_weight > 0.0 {
            apply_overrides(
                &mut fields,
                &entry.contribution.overrides,
                entry.effective_weight,
            );
        }
        contributors.push(VolumeContributorReport {
            profile_guid: entry.contribution.profile_guid.clone(),
            is_global: entry.contribution.is_global,
            priority: entry.contribution.priority,
            weight: entry.effective_weight,
            influence: entry.influence,
            applied: entry.effective_weight > 0.0 && sets_any_field(&entry.contribution.overrides),
        });
    }
    if let Some(layer) = layer {
        apply_overrides(&mut fields, &layer.overrides, layer.weight);
    }
    BlendedPost {
        fields,
        contributors,
    }
}

/// Caches the post blend of every camera, so a camera only blends again once
/// something it depends on changed.
#[derive(Clone, Debug, Default)]
pub struct PostBlendCache {
    entries: HashMap<u64, CachedBlend>,
    evaluation_count: u64,
}

impl PostBlendCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Blends the camera's post fields, reusing the cached result while the
    /// camera, the position, the revision, the base fields, the volumes and
    /// the layer stay the same. The revision is the caller's volume-set
    /// generation counter.
    pub fn evaluate(
        &mut self,
        camera_id: u64,
        camera_position: [f32; 3],
        revision: u64,
        base: &BlendedPostFields,
        contributions: &[VolumeContribution],
        layer: Option<&CameraPostLayer>,
    ) -> &BlendedPost {
        match self.entries.entry(camera_id) {
            MapEntry::Occupied(occupied) => {
                let slot = occupied.into_mut();
                if !slot.matches(camera_position, revision, base, contributions, layer) {
                    *slot = CachedBlend::new(camera_position, revision, base, contributions, layer);
                    self.evaluation_count += 1;
                }
                &slot.result
            }
            MapEntry::Vacant(vacant) => {
                let slot = vacant.insert(CachedBlend::new(
                    camera_position,
                    revision,
                    base,
                    contributions,
                    layer,
                ));
                self.evaluation_count += 1;
                &slot.result
            }
        }
    }

    /// How many times the blend actually ran.
    pub fn evaluation_count(&self) -> u64 {
        self.evaluation_count
    }
}

/// One camera's cached blend and the inputs it was computed from.
#[derive(Clone, Debug)]
struct CachedBlend {
    camera_position: [f32; 3],
    revision: u64,
    base: BlendedPostFields,
    contributions: Vec<VolumeContribution>,
    layer: Option<CameraPostLayer>,
    result: BlendedPost,
}

impl CachedBlend {
    fn new(
        camera_position: [f32; 3],
        revision: u64,
        base: &BlendedPostFields,
        contributions: &[VolumeContribution],
        layer: Option<&CameraPostLayer>,
    ) -> Self {
        Self {
            camera_position,
            revision,
            base: base.clone(),
            contributions: contributions.to_vec(),
            layer: layer.cloned(),
            result: blend_camera_post(base, contributions, camera_position, layer),
        }
    }

    fn matches(
        &self,
        camera_position: [f32; 3],
        revision: u64,
        base: &BlendedPostFields,
        contributions: &[VolumeContribution],
        layer: Option<&CameraPostLayer>,
    ) -> bool {
        self.camera_position == camera_position
            && self.revision == revision
            && &self.base == base
            && self.contributions.as_slice() == contributions
            && self.layer.as_ref() == layer
    }
}

/// One volume with the weight it has on the camera it blends for.
struct WeightedContribution<'a> {
    contribution: &'a VolumeContribution,
    influence: f32,
    effective_weight: f32,
}

/// The volumes in the order they apply: ascending priority, and within one
/// priority the least influential volume first, so the most influential one
/// blends last and wins.
fn ordered_contributions<'a>(
    contributions: &'a [VolumeContribution],
    camera_position: [f32; 3],
) -> Vec<WeightedContribution<'a>> {
    let mut ordered: Vec<WeightedContribution<'a>> = contributions
        .iter()
        .map(|contribution| {
            let influence = influence_of(contribution, camera_position);
            WeightedContribution {
                contribution,
                influence,
                effective_weight: contribution.weight * influence,
            }
        })
        .collect();
    ordered.sort_by(|left, right| {
        compare_f32(left.contribution.priority, right.contribution.priority)
            .then_with(|| compare_f32(left.effective_weight, right.effective_weight))
    });
    ordered
}

/// The influence a volume has on the camera: a global volume always has
/// full influence, a local volume fades out over its blend distance.
fn influence_of(contribution: &VolumeContribution, camera_position: [f32; 3]) -> f32 {
    if contribution.is_global {
        return 1.0;
    }
    let distance = distance_to_box(
        camera_position,
        contribution.shape_center,
        contribution.shape_half_extents,
    );
    if contribution.blend_distance > 0.0 {
        (1.0 - distance / contribution.blend_distance).clamp(0.0, 1.0)
    } else if distance <= 0.0 {
        1.0
    } else {
        0.0
    }
}

/// The distance from a point to the surface of an axis-aligned box, which
/// is zero inside the box.
fn distance_to_box(point: [f32; 3], center: [f32; 3], half_extents: [f32; 3]) -> f32 {
    let mut squared = 0.0f32;
    for axis in 0..3 {
        let excess = (point[axis] - center[axis]).abs() - half_extents[axis].abs();
        if excess > 0.0 {
            squared += excess * excess;
        }
    }
    squared.sqrt()
}

fn compare_f32(left: f32, right: f32) -> Ordering {
    left.partial_cmp(&right).unwrap_or(Ordering::Equal)
}

/// Blends the fields the profile sets towards the profile's values.
fn apply_overrides(
    fields: &mut BlendedPostFields,
    overrides: &VolumeProfileOverrides,
    weight: f32,
) {
    apply_scalar_overrides(fields, overrides, weight);
    apply_color_overrides(fields, overrides, weight);
}

fn apply_scalar_overrides(
    fields: &mut BlendedPostFields,
    overrides: &VolumeProfileOverrides,
    weight: f32,
) {
    if let Some(value) = overrides.tonemapping_mode {
        fields.tonemapping_mode = lerp_mode(fields.tonemapping_mode, value, weight);
    }
    if let Some(value) = overrides.bloom_intensity {
        fields.bloom_intensity = lerp_f32(fields.bloom_intensity, value, weight);
    }
    if let Some(value) = overrides.bloom_threshold {
        fields.bloom_threshold = lerp_f32(fields.bloom_threshold, value, weight);
    }
    if let Some(value) = overrides.post_exposure {
        fields.post_exposure = lerp_f32(fields.post_exposure, value, weight);
    }
    if let Some(value) = overrides.contrast {
        fields.contrast = lerp_f32(fields.contrast, value, weight);
    }
    if let Some(value) = overrides.white_balance_temperature {
        fields.white_balance_temperature =
            lerp_f32(fields.white_balance_temperature, value, weight);
    }
    if let Some(value) = overrides.white_balance_tint {
        fields.white_balance_tint = lerp_f32(fields.white_balance_tint, value, weight);
    }
    if let Some(value) = overrides.vignette_intensity {
        fields.vignette_intensity = lerp_f32(fields.vignette_intensity, value, weight);
    }
    if let Some(value) = overrides.vignette_smoothness {
        fields.vignette_smoothness = lerp_f32(fields.vignette_smoothness, value, weight);
    }
}

fn apply_color_overrides(
    fields: &mut BlendedPostFields,
    overrides: &VolumeProfileOverrides,
    weight: f32,
) {
    if let Some(value) = overrides.color_filter {
        fields.color_filter = lerp_color(fields.color_filter, value, weight);
    }
    if let Some(value) = overrides.lift {
        fields.lift = lerp_color(fields.lift, value, weight);
    }
    if let Some(value) = overrides.gamma {
        fields.gamma = lerp_color(fields.gamma, value, weight);
    }
    if let Some(value) = overrides.gain {
        fields.gain = lerp_color(fields.gain, value, weight);
    }
}

/// Whether the profile overrides any field at all.
fn sets_any_field(overrides: &VolumeProfileOverrides) -> bool {
    overrides.tonemapping_mode.is_some()
        || overrides.bloom_intensity.is_some()
        || overrides.bloom_threshold.is_some()
        || overrides.post_exposure.is_some()
        || overrides.contrast.is_some()
        || overrides.color_filter.is_some()
        || overrides.white_balance_temperature.is_some()
        || overrides.white_balance_tint.is_some()
        || overrides.lift.is_some()
        || overrides.gamma.is_some()
        || overrides.gain.is_some()
        || overrides.vignette_intensity.is_some()
        || overrides.vignette_smoothness.is_some()
}

fn lerp_f32(current: f32, target: f32, weight: f32) -> f32 {
    current + (target - current) * weight
}

fn lerp_color(current: [f32; 3], target: [f32; 3], weight: f32) -> [f32; 3] {
    [
        lerp_f32(current[0], target[0], weight),
        lerp_f32(current[1], target[1], weight),
        lerp_f32(current[2], target[2], weight),
    ]
}

/// The tonemapping mode is a discrete choice, so the blended value rounds to
/// the nearest mode.
fn lerp_mode(current: u32, target: u32, weight: f32) -> u32 {
    let blended = lerp_f32(current as f32, target as f32, weight);
    blended.round() as u32
}
