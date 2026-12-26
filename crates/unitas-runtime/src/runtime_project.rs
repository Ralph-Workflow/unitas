//! Free project-settings discovery and helper functions split out of
//! `runtime.rs` to keep that file under the size gate.
use std::path::{Path, PathBuf};

use unitas_asset::ProjectIdentity;
#[cfg(not(target_arch = "wasm32"))]
use unitas_asset::audio_import::{AudioImportSettings, import_audio};
use unitas_asset::cooked_project::{
    CookedGraphicsSettings, CookedInputAxis, CookedPipelineAsset, CookedPipelineAssetKind,
    CookedProjectSettings, discover_project_index,
};
use unitas_asset::cooked_scene::{CookedScene, cook_scene_from_stream};
use unitas_asset::meta::GuidIndex;
use unitas_asset::mixer_import::{MixerAsset, MixerExposedParameterAsset};
use unitas_asset::project_settings::{
    ColorSpaceSetting, GraphicsSettings, Physics2DProjectSettings, PhysicsProjectSettings,
    QualityLevel, QualitySettings,
};
use unitas_asset::scene::{
    BounceCombine, FrictionCombine, MaterialValues, ScriptBinding, assemble_scene_file_bundle,
    assemble_scene_file_with_index,
};
use unitas_asset::urp_pipeline::{
    ImportedRenderPipelineAsset, PipelineAssetKind, UrpPipelineAsset, UrpRendererData,
    UrpRenderingMode, import_render_pipeline_asset,
};
use unitas_audio::mixer::{
    MixEffectChain, MixExposedParamDesc, MixGraphDesc, MixGroupDesc, MixParameter, MixSnapshotDesc,
    MixSnapshotEntryDesc,
};
use unitas_core::{EntityId, normalize_rotation, rotate_vector};

use crate::error::RuntimeError;
use crate::input::AxisConfig;
use crate::runtime::ScriptInstance;

/// The project settings the payload baked, in the shape the runtime applies.
pub(crate) fn cooked_project_settings(settings: &CookedProjectSettings) -> DiscoveredProject {
    DiscoveredProject {
        fixed_timestep: settings.fixed_timestep,
        gravity: settings.gravity,
        axes: settings.axes.iter().map(cooked_input_axis).collect(),
        identity: ProjectIdentity {
            company_name: settings.identity.company_name.clone(),
            product_name: settings.identity.product_name.clone(),
            bundle_version: settings.identity.bundle_version.clone(),
            active_color_space: ColorSpaceSetting::from_code(i64::from(
                settings.identity.active_color_space,
            ))
            .unwrap_or_default(),
        },
        physics: settings
            .physics
            .as_ref()
            .map(|physics| PhysicsProjectSettings {
                gravity: physics.gravity,
                default_solver_iterations: physics.default_solver_iterations,
                default_solver_velocity_iterations: physics.default_solver_velocity_iterations,
                bounce_threshold: physics.bounce_threshold,
                default_contact_offset: physics.default_contact_offset,
                sleep_threshold: physics.sleep_threshold,
                sleep_angular_threshold: physics.sleep_angular_threshold,
                solver_type: match physics.solver_type {
                    1 => unitas_asset::project_settings::PhysicsSolverType::Tgs,
                    2 => unitas_asset::project_settings::PhysicsSolverType::TgsSoft,
                    _ => unitas_asset::project_settings::PhysicsSolverType::Default,
                },
                enhanced_determinism: physics.enhanced_determinism,
                layer_collision_matrix: physics.layer_collision_matrix,
                auto_sync_transforms: physics.auto_sync_transforms,
                queries_hit_triggers: physics.queries_hit_triggers,
                default_max_angular_speed: physics.default_max_angular_speed,
                default_max_depenetration_velocity: physics.default_max_depenetration_velocity,
                default_max_depenetration_velocity_diagnostic: physics
                    .default_max_depenetration_velocity_diagnostic
                    .clone(),
                auto_simulation: physics.auto_simulation,
                default_material: physics.default_material.clone(),
                default_material_diagnostic: None,
                gaps: physics.gaps.clone(),
                unknown_keys: physics.unknown_keys.clone(),
            }),
        physics_2d: settings
            .physics_2d
            .as_ref()
            .map(|physics| Physics2DProjectSettings {
                gravity: physics.gravity,
                velocity_iterations: physics.velocity_iterations,
                position_iterations: physics.position_iterations,
                queries_hit_triggers: physics.queries_hit_triggers,
                queries_start_in_colliders: physics.queries_start_in_colliders,
                callbacks_on_disable: physics.callbacks_on_disable,
                auto_sync_transforms: physics.auto_sync_transforms,
                layer_collision_matrix: physics.layer_collision_matrix,
                default_material: physics.default_material.clone(),
                default_material_diagnostic: None,
                gaps: physics.gaps.clone(),
                unknown_keys: physics.unknown_keys.clone(),
            }),
        physics_2d_default_material: settings.physics_2d.as_ref().and_then(|physics| {
            physics
                .default_material_values
                .as_ref()
                .map(|values| MaterialValues {
                    friction: values.friction,
                    restitution: values.restitution,
                    friction_combine: friction_combine_from_code(values.friction_combine),
                    bounce_combine: bounce_combine_from_code(values.bounce_combine),
                })
        }),
        physics_2d_default_material_diagnostic: settings
            .physics_2d
            .as_ref()
            .and_then(|physics| physics.default_material_diagnostic.clone()),
        physics_default_material: settings.physics.as_ref().and_then(|physics| {
            physics
                .default_material_values
                .as_ref()
                .map(|values| MaterialValues {
                    friction: values.friction,
                    restitution: values.restitution,
                    friction_combine: friction_combine_from_code(values.friction_combine),
                    bounce_combine: bounce_combine_from_code(values.bounce_combine),
                })
        }),
        physics_default_material_diagnostic: settings
            .physics
            .as_ref()
            .and_then(|physics| physics.default_material_diagnostic.clone()),
        quality: QualitySettings {
            current_quality: settings.quality.current_quality,
            levels: settings
                .quality
                .levels
                .iter()
                .map(|level| QualityLevel {
                    name: level.name.clone(),
                    pixel_light_count: level.pixel_light_count,
                    shadows: level.shadows,
                    shadow_resolution: level.shadow_resolution,
                    shadow_cascades: level.shadow_cascades,
                    shadow_cascade2_split: level.shadow_cascade2_split,
                    shadow_cascade4_split: level.shadow_cascade4_split,
                    shadow_distance: level.shadow_distance,
                    texture_quality: level.texture_quality,
                    anisotropic_textures: level.anisotropic_textures,
                    anti_aliasing: level.anti_aliasing,
                    v_sync_count: level.v_sync_count,
                    lod_bias: level.lod_bias,
                    custom_render_pipeline_guid: level.custom_render_pipeline_guid.clone(),
                })
                .collect(),
            per_platform_default_quality: settings.quality.per_platform_default_quality.clone(),
        },
        graphics: settings.graphics.as_ref().map(cooked_graphics_settings),
        pipeline_assets: settings
            .pipeline_assets
            .iter()
            .map(cooked_pipeline_asset)
            .collect(),
    }
}

/// The friction combine a cooked default-material code restores; the codes
/// match Unity's serialized `PhysicMaterial` combine enum.
fn friction_combine_from_code(code: u8) -> FrictionCombine {
    match code {
        1 => FrictionCombine::Minimum,
        2 => FrictionCombine::Multiply,
        3 => FrictionCombine::Maximum,
        _ => FrictionCombine::Average,
    }
}

fn bounce_combine_from_code(code: u8) -> BounceCombine {
    match code {
        1 => BounceCombine::Minimum,
        2 => BounceCombine::Maximum,
        3 => BounceCombine::Multiply,
        _ => BounceCombine::Average,
    }
}

fn cooked_graphics_settings(graphics: &CookedGraphicsSettings) -> GraphicsSettings {
    let mut settings = GraphicsSettings::default();
    settings.custom_render_pipeline_guid = graphics.custom_render_pipeline_guid.clone();
    settings.transparency_sort_mode = graphics.transparency_sort_mode;
    settings.always_included_shader_count = graphics.always_included_shader_count;
    settings.tier_settings_count = graphics.tier_settings_count;
    settings
}

fn cooked_input_axis(axis: &CookedInputAxis) -> AxisConfig {
    AxisConfig {
        name: axis.name.clone(),
        negative_button: axis.negative_button.clone(),
        positive_button: axis.positive_button.clone(),
        alt_negative_button: axis.alt_negative_button.clone(),
        alt_positive_button: axis.alt_positive_button.clone(),
        gravity: axis.gravity,
        dead: axis.dead,
        sensitivity: axis.sensitivity,
        snap: axis.snap,
        invert: axis.invert,
        axis_type: axis.axis_type,
        axis: axis.axis,
    }
}

fn cooked_pipeline_asset(asset: &CookedPipelineAsset) -> ImportedRenderPipelineAsset {
    let kind = match &asset.kind {
        CookedPipelineAssetKind::UrpPipeline {
            script_guid,
            default_renderer_index,
            renderer_data_guids,
            supports_hdr,
            msaa_sample_count,
            render_scale,
            require_depth_texture,
            require_opaque_texture,
            additional_lights_per_object_limit,
            shadow_distance,
        } => PipelineAssetKind::UrpPipelineAsset(UrpPipelineAsset {
            script_guid: script_guid.clone(),
            default_renderer_index: *default_renderer_index,
            renderer_data_guids: renderer_data_guids.clone(),
            supports_hdr: *supports_hdr,
            msaa_sample_count: *msaa_sample_count,
            render_scale: *render_scale,
            require_depth_texture: *require_depth_texture,
            require_opaque_texture: *require_opaque_texture,
            additional_lights_per_object_limit: *additional_lights_per_object_limit,
            shadow_distance: *shadow_distance,
        }),
        CookedPipelineAssetKind::UrpRenderer {
            script_guid,
            rendering_mode,
            renderer_feature_guids,
        } => PipelineAssetKind::UrpRendererData(UrpRendererData {
            script_guid: script_guid.clone(),
            rendering_mode: UrpRenderingMode::from_code(*rendering_mode),
            renderer_feature_guids: renderer_feature_guids.clone(),
        }),
        CookedPipelineAssetKind::Other => PipelineAssetKind::Other,
    };
    ImportedRenderPipelineAsset {
        guid: asset.guid.clone(),
        path: PathBuf::new(),
        kind,
    }
}

pub(crate) struct DiscoveredProject {
    pub(crate) fixed_timestep: f64,
    pub(crate) gravity: [f64; 3],
    pub(crate) axes: Vec<AxisConfig>,
    pub(crate) identity: ProjectIdentity,
    pub(crate) physics: Option<PhysicsProjectSettings>,
    pub(crate) physics_2d: Option<Physics2DProjectSettings>,
    pub(crate) physics_default_material: Option<MaterialValues>,
    pub(crate) physics_default_material_diagnostic: Option<String>,
    pub(crate) physics_2d_default_material: Option<MaterialValues>,
    pub(crate) physics_2d_default_material_diagnostic: Option<String>,
    pub(crate) quality: QualitySettings,
    pub(crate) graphics: Option<GraphicsSettings>,
    pub(crate) pipeline_assets: Vec<ImportedRenderPipelineAsset>,
}

pub(crate) fn build_script_instances(
    bindings: &[ScriptBinding],
) -> Result<Vec<ScriptInstance>, RuntimeError> {
    let mut scripts = Vec::new();
    for binding in bindings {
        if binding.guid.len() != 32 {
            return Err(RuntimeError::InvalidGuid(binding.guid.clone()));
        }
        let guid_hi = match u64::from_str_radix(&binding.guid[0..16], 16) {
            Ok(val) => val,
            Err(_) => return Err(RuntimeError::InvalidGuid(binding.guid.clone())),
        };
        let guid_lo = match u64::from_str_radix(&binding.guid[16..32], 16) {
            Ok(val) => val,
            Err(_) => return Err(RuntimeError::InvalidGuid(binding.guid.clone())),
        };
        scripts.push(ScriptInstance {
            entity: binding.entity,
            guid: binding.guid.clone(),
            guid_hi,
            guid_lo,
            script_handle: 0,
            awake_called: false,
            on_enable_called: false,
            start_called: false,
        });
    }
    Ok(scripts)
}

pub(crate) fn shift_scene_scripts(
    scripts: Vec<ScriptInstance>,
    entity_base: u64,
) -> Vec<ScriptInstance> {
    scripts
        .into_iter()
        .map(|script| ScriptInstance {
            entity: EntityId::new(entity_base + script.entity.as_u64()),
            ..script
        })
        .collect::<Vec<_>>()
}

pub(crate) fn particle_seed(entity: EntityId) -> u64 {
    entity.as_u64().wrapping_mul(0x9E37_79B9_7F4A_7C15)
}

pub(crate) fn teardown_handles(scripts: &[ScriptInstance]) -> (Vec<u64>, Vec<u64>) {
    let disable = scripts
        .iter()
        .rev()
        .filter(|s| s.on_enable_called)
        .map(|s| s.script_handle)
        .collect();
    let destroy = scripts
        .iter()
        .rev()
        .filter(|s| s.script_handle != 0)
        .map(|s| s.script_handle)
        .collect();
    (disable, destroy)
}

pub(crate) fn world_to_local_translation(
    parent_world: &unitas_core::Transform,
    world_translation: [f32; 3],
) -> [f32; 3] {
    let delta = [
        world_translation[0] - parent_world.translation[0],
        world_translation[1] - parent_world.translation[1],
        world_translation[2] - parent_world.translation[2],
    ];
    let unit = normalize_rotation(parent_world.rotation);
    let inv_rotation = [-unit[0], -unit[1], -unit[2], unit[3]];
    let unrotated = rotate_vector(inv_rotation, delta);
    [
        if parent_world.scale[0] != 0.0 {
            unrotated[0] / parent_world.scale[0]
        } else {
            unrotated[0]
        },
        if parent_world.scale[1] != 0.0 {
            unrotated[1] / parent_world.scale[1]
        } else {
            unrotated[1]
        },
        if parent_world.scale[2] != 0.0 {
            unrotated[2] / parent_world.scale[2]
        } else {
            unrotated[2]
        },
    ]
}

/// Cook a live project scene for the runtime: clips that fail import become
/// `Failed` audio records instead of aborting the whole cook, so unsupported
/// or truncated sources still load with diagnostics.
pub(crate) fn cook_scene_file_for_runtime(path: &Path) -> Result<CookedScene, RuntimeError> {
    let discovered = discover_project_index(path).or_else(|| {
        path.parent()
            .and_then(|parent| GuidIndex::build(parent).ok())
    });
    let mut assembled = match discovered.as_ref() {
        Some(index) => assemble_scene_file_with_index(path, index),
        None => assemble_scene_file_bundle(path),
    }
    .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
    mark_unimportable_audio_clips(&mut assembled.audio_bindings);
    let stream = unitas_asset::unity_yaml::parse_file(path)
        .map_err(|error| RuntimeError::CookedScene(error.to_string()))?;
    let scene_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or("scene");
    cook_scene_from_stream(scene_name, &stream, &assembled, path, discovered.as_ref())
        .map_err(|error| RuntimeError::CookedScene(error.to_string()))
}

#[cfg(not(target_arch = "wasm32"))]
fn mark_unimportable_audio_clips(
    bindings: &mut [(
        unitas_core::EntityId,
        unitas_asset::scene::AudioSourceComponent,
    )],
) {
    let settings = AudioImportSettings::default();
    for (_, component) in bindings.iter_mut() {
        if component.clip_diagnostic.is_some() {
            continue;
        }
        let Some(clip_path) = component.clip_path.as_ref() else {
            continue;
        };
        let Ok(bytes) = std::fs::read(clip_path) else {
            component.clip_diagnostic = Some(format!(
                "clip {}: audio file could not be read",
                clip_path.display()
            ));
            continue;
        };
        let file_name = clip_path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("audio");
        if let Err(error) = import_audio(&bytes, file_name, &settings) {
            component.clip_diagnostic = Some(format!("clip {}: {error}", clip_path.display()));
        }
    }
}

#[cfg(target_arch = "wasm32")]
fn mark_unimportable_audio_clips(
    _bindings: &mut [(
        unitas_core::EntityId,
        unitas_asset::scene::AudioSourceComponent,
    )],
) {
}

/// Import quality-override (and any still-missing) URP assets the cooked
/// project settings named but did not bake into `pipeline_assets`.
pub(crate) fn merge_missing_pipeline_assets(
    pipeline_assets: &mut Vec<ImportedRenderPipelineAsset>,
    quality: &QualitySettings,
    graphics: Option<&GraphicsSettings>,
    scene_path: &Path,
) {
    let Some(index) = discover_project_index(scene_path) else {
        return;
    };
    let mut queue: Vec<String> = quality
        .levels
        .iter()
        .filter_map(|level| level.custom_render_pipeline_guid.clone())
        .collect();
    if let Some(guid) = graphics.and_then(|settings| settings.custom_render_pipeline_guid()) {
        queue.push(guid);
    }
    while let Some(guid) = queue.pop() {
        let trimmed = guid.trim().to_string();
        if trimmed.is_empty() || pipeline_assets.iter().any(|asset| asset.guid == trimmed) {
            continue;
        }
        let Some(asset_path) = index
            .get(&trimmed)
            .or_else(|| index.get(&trimmed.to_ascii_lowercase()))
        else {
            continue;
        };
        let Ok(imported) = import_render_pipeline_asset(&trimmed, asset_path) else {
            continue;
        };
        if let PipelineAssetKind::UrpPipelineAsset(pipeline) = &imported.kind {
            queue.extend(pipeline.renderer_data_guids.iter().flatten().cloned());
        }
        pipeline_assets.push(imported);
    }
}

pub(crate) fn mixer_desc_from_asset(asset: &MixerAsset) -> MixGraphDesc {
    MixGraphDesc {
        groups: asset
            .groups
            .iter()
            .map(|group| MixGroupDesc {
                name: group.name.clone(),
                parent: group.parent.clone(),
                volume: group.volume,
                pitch: group.pitch,
                lowpass_cutoff_hz: group.lowpass_cutoff_hz,
                effects: MixEffectChain::from_asset(&group.effects),
            })
            .collect(),
        snapshots: asset
            .snapshots
            .iter()
            .map(|snapshot| MixSnapshotDesc {
                name: snapshot.name.clone(),
                transition_seconds: snapshot.transition_seconds,
                entries: snapshot
                    .entries
                    .iter()
                    .map(|entry| MixSnapshotEntryDesc {
                        group: entry.group.clone(),
                        volume: entry.volume,
                        pitch: entry.pitch,
                        lowpass_cutoff_hz: entry.lowpass_cutoff_hz,
                    })
                    .collect(),
            })
            .collect(),
        exposed: asset
            .exposed
            .iter()
            .map(|parameter| MixExposedParamDesc {
                name: parameter.name.clone(),
                group: parameter.group.clone(),
                parameter: match parameter.parameter {
                    MixerExposedParameterAsset::Volume => MixParameter::Volume,
                    MixerExposedParameterAsset::Pitch => MixParameter::Pitch,
                    MixerExposedParameterAsset::LowpassCutoff => MixParameter::LowpassCutoff,
                },
            })
            .collect(),
    }
}
