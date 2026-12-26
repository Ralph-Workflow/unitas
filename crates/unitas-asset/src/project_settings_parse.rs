use std::path::Path;

use crate::dependencies::ImportDiagnostic;
use crate::project_settings::{
    parse_layer_collision_matrix, physics_setting_key_2d, physics_setting_key_3d,
    AudioManagerSettings, BuildSceneEntry, ColorSpaceSetting, DynamicsSettings,
    EditorBuildSettings, EditorSettings, GraphicsSettings, InputAxis, InputManagerSettings,
    MonoManagerSettings, NavMeshAreaEntry, NavMeshAreaSettings, PackageManagerSettings,
    Physics2DProjectSettings, PhysicsMaterialReference, PhysicsProjectSettings, PhysicsSettingGap,
    PhysicsSolverType, PresetManagerSettings, ProjectIdentity, ProjectSettingsError, QualityLevel,
    QualitySettings, SortingLayerEntry, TagManagerSettings, TimeSettings, VersionControlSettings,
    DEFAULT_SHADOW_CASCADE2_SPLIT, DEFAULT_SHADOW_CASCADE4_SPLIT, DEFAULT_SHADOW_CASCADES,
};
use crate::unity_yaml;
use crate::unity_yaml::{Node, Stream};

pub fn parse_time_manager(path: &Path) -> Result<Option<TimeSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_time_manager_stream(&stream).map(Some)
}

pub fn parse_time_manager_stream(stream: &Stream) -> Result<TimeSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("TimeManager"))
        .ok_or(ProjectSettingsError::MissingDocument("TimeManager"))?;

    let fixed_timestep = body
        .get("m_FixedTimestep")
        .and_then(Node::as_f64)
        .filter(|value| value.is_finite() && *value > 0.0)
        .ok_or(ProjectSettingsError::MissingDocument("TimeManager"))?;

    Ok(TimeSettings { fixed_timestep })
}

pub fn parse_dynamics_manager(
    path: &Path,
) -> Result<Option<DynamicsSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_dynamics_manager_stream(&stream).map(Some)
}

pub fn parse_dynamics_manager_stream(
    stream: &Stream,
) -> Result<DynamicsSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            document
                .root
                .get("PhysicsManager")
                .or_else(|| document.root.get("DynamicsManager"))
        })
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;

    let gravity_node = body
        .get("m_Gravity")
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;

    let x = parse_finite_f64(gravity_node, "x")
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;
    let y = parse_finite_f64(gravity_node, "y")
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;
    let z = parse_finite_f64(gravity_node, "z")
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;

    Ok(DynamicsSettings { gravity: [x, y, z] })
}

pub fn parse_physics_manager(
    path: &Path,
) -> Result<Option<PhysicsProjectSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_physics_manager_stream(&stream).map(Some)
}

pub fn parse_physics_manager_stream(
    stream: &Stream,
) -> Result<PhysicsProjectSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            document
                .root
                .get("PhysicsManager")
                .or_else(|| document.root.get("DynamicsManager"))
        })
        .ok_or(ProjectSettingsError::MissingDocument("PhysicsManager"))?;

    let mut settings = PhysicsProjectSettings::default();
    for (key, node) in body.as_mapping().unwrap_or_default() {
        let Some(entry) = physics_setting_key_3d(key) else {
            settings.unknown_keys.push(key.clone());
            continue;
        };
        if !entry.honoured {
            settings.gaps.push(PhysicsSettingGap {
                key: key.clone(),
                reason: entry.reason.unwrap_or_default().to_string(),
            });
            continue;
        }
        apply_physics_setting_3d(&mut settings, entry.names[0], node)?;
    }
    Ok(settings)
}

fn apply_physics_setting_3d(
    settings: &mut PhysicsProjectSettings,
    name: &str,
    node: &Node,
) -> Result<(), ProjectSettingsError> {
    match name {
        "m_Gravity" => {
            settings.gravity = [
                parse_finite_f64(node, "x")
                    .ok_or(ProjectSettingsError::InvalidValue("PhysicsManager"))?,
                parse_finite_f64(node, "y")
                    .ok_or(ProjectSettingsError::InvalidValue("PhysicsManager"))?,
                parse_finite_f64(node, "z")
                    .ok_or(ProjectSettingsError::InvalidValue("PhysicsManager"))?,
            ];
        }
        "m_DefaultSolverIterations" => {
            settings.default_solver_iterations = setting_u32(node, "PhysicsManager")?;
        }
        "m_DefaultSolverVelocityIterations" => {
            settings.default_solver_velocity_iterations = setting_u32(node, "PhysicsManager")?;
        }
        "m_BounceThreshold" => settings.bounce_threshold = setting_f64(node, "PhysicsManager")?,
        "m_DefaultContactOffset" => {
            settings.default_contact_offset = setting_f64(node, "PhysicsManager")?;
        }
        "m_DefaultSleepThreshold" => {
            settings.sleep_threshold = setting_f64(node, "PhysicsManager")?;
        }
        "m_SleepAngularThreshold" => {
            settings.sleep_angular_threshold = setting_f64(node, "PhysicsManager")?;
        }
        "m_SolverType" => settings.solver_type = physics_solver_type(Some(node)),
        "m_EnableEnhancedDeterminism" => {
            settings.enhanced_determinism = setting_bool(node, "PhysicsManager")?;
        }
        "m_LayerCollisionMatrix" => {
            settings.layer_collision_matrix =
                parse_layer_collision_matrix_node(node, "PhysicsManager")?;
        }
        "m_AutoSyncTransforms" => {
            settings.auto_sync_transforms = setting_bool(node, "PhysicsManager")?;
        }
        "m_QueriesHitTriggers" => {
            settings.queries_hit_triggers = setting_bool(node, "PhysicsManager")?;
        }
        "m_DefaultMaxAngluarSpeed" => {
            settings.default_max_angular_speed = setting_f64(node, "PhysicsManager")?;
        }
        "m_DefaultMaxDepenetrationVelocity" => {
            let value = setting_f64(node, "PhysicsManager")?;
            if value < 0.0 {
                settings.default_max_depenetration_velocity = 0.0;
                settings.default_max_depenetration_velocity_diagnostic = Some(format!(
                    "m_DefaultMaxDepenetrationVelocity was negative ({value}); clamped to 0.0"
                ));
            } else {
                settings.default_max_depenetration_velocity = value;
                settings.default_max_depenetration_velocity_diagnostic = None;
            }
        }
        "m_AutoSimulation" => settings.auto_simulation = setting_bool(node, "PhysicsManager")?,
        "m_DefaultMaterial" => {
            let (material, problem) = parse_material_reference(node);
            settings.default_material = material;
            settings.default_material_diagnostic = problem;
        }
        _ => {
            debug_assert!(
                matches!(name, "m_ObjectHideFlags" | "serializedVersion"),
                "honoured setting {name} has no typed field"
            );
        }
    }
    Ok(())
}

fn setting_u32(node: &Node, document: &'static str) -> Result<u32, ProjectSettingsError> {
    node.as_i64()
        .and_then(|value| u32::try_from(value).ok())
        .ok_or(ProjectSettingsError::MissingDocument(document))
}

fn setting_f64(node: &Node, document: &'static str) -> Result<f64, ProjectSettingsError> {
    node.as_f64()
        .filter(|value| value.is_finite())
        .ok_or(ProjectSettingsError::MissingDocument(document))
}

fn setting_bool(node: &Node, document: &'static str) -> Result<bool, ProjectSettingsError> {
    parse_bool_node(node, document)
}

/// A material reference parses to a material, a valid null (silent), or a
/// malformed reference carrying the reason it is not applied.
fn parse_material_reference(node: &Node) -> (Option<PhysicsMaterialReference>, Option<String>) {
    let Some(entries) = node.as_mapping() else {
        return (
            None,
            Some(String::from(
                "the default material must be an object reference mapping",
            )),
        );
    };
    let file_id = entries
        .iter()
        .find(|(key, _)| key == "fileID")
        .and_then(|(_, value)| value.as_i64())
        .unwrap_or_default();
    // Unity writes a null reference as fileID 0; it stays silent.
    if file_id == 0 {
        return (None, None);
    }
    let guid_key = entries.iter().find(|(key, _)| key == "guid");
    let guid = guid_key
        .and_then(|(_, value)| value.as_str())
        .map(str::trim)
        .unwrap_or_default();
    if guid.is_empty() {
        let problem = if guid_key.is_some() {
            "the default material reference guid is blank"
        } else {
            "the default material reference has no guid key"
        };
        return (None, Some(String::from(problem)));
    }
    Some(PhysicsMaterialReference {
        guid: guid.to_string(),
        file_id,
    })
    .map(|material| (Some(material), None))
    .unwrap_or((None, None))
}

fn physics_solver_type(node: Option<&Node>) -> PhysicsSolverType {
    match node.and_then(Node::as_i64) {
        Some(1) => PhysicsSolverType::Tgs,
        Some(2) => PhysicsSolverType::TgsSoft,
        _ => PhysicsSolverType::Default,
    }
}

pub fn parse_physics2d_settings(
    path: &Path,
) -> Result<Option<Physics2DProjectSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_physics2d_settings_stream(&stream).map(Some)
}

pub fn parse_physics2d_settings_stream(
    stream: &Stream,
) -> Result<Physics2DProjectSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            document
                .root
                .get("Physics2DSettings")
                .or_else(|| document.root.get("Physics2DManager"))
        })
        .ok_or(ProjectSettingsError::MissingDocument("Physics2DSettings"))?;

    let mut settings = Physics2DProjectSettings::default();
    for (key, node) in body.as_mapping().unwrap_or_default() {
        let Some(entry) = physics_setting_key_2d(key) else {
            settings.unknown_keys.push(key.clone());
            continue;
        };
        if !entry.honoured {
            settings.gaps.push(PhysicsSettingGap {
                key: key.clone(),
                reason: entry.reason.unwrap_or_default().to_string(),
            });
            continue;
        }
        apply_physics2d_setting(&mut settings, entry.names[0], node)?;
    }
    Ok(settings)
}

fn apply_physics2d_setting(
    settings: &mut Physics2DProjectSettings,
    name: &str,
    node: &Node,
) -> Result<(), ProjectSettingsError> {
    match name {
        "m_Gravity" => {
            settings.gravity = [
                parse_finite_f64(node, "x")
                    .ok_or(ProjectSettingsError::InvalidValue("Physics2DSettings"))?,
                parse_finite_f64(node, "y")
                    .ok_or(ProjectSettingsError::InvalidValue("Physics2DSettings"))?,
            ];
        }
        "m_VelocityIterations" => {
            settings.velocity_iterations = setting_u32(node, "Physics2DSettings")?;
        }
        "m_PositionIterations" => {
            settings.position_iterations = setting_u32(node, "Physics2DSettings")?;
        }
        "m_QueriesHitTriggers" => {
            settings.queries_hit_triggers = setting_bool(node, "Physics2DSettings")?;
        }
        "m_QueriesStartInColliders" => {
            settings.queries_start_in_colliders = setting_bool(node, "Physics2DSettings")?;
        }
        "m_CallbacksOnDisable" => {
            settings.callbacks_on_disable = setting_bool(node, "Physics2DSettings")?;
        }
        "m_AutoSyncTransforms" => {
            settings.auto_sync_transforms = setting_bool(node, "Physics2DSettings")?;
        }
        "m_LayerCollisionMatrix" => {
            settings.layer_collision_matrix =
                parse_layer_collision_matrix_node(node, "Physics2DSettings")?;
        }
        "m_DefaultMaterial" => {
            let (material, problem) = parse_material_reference(node);
            settings.default_material = material;
            settings.default_material_diagnostic = problem;
        }
        _ => {
            debug_assert!(
                matches!(name, "m_ObjectHideFlags" | "serializedVersion"),
                "honoured setting {name} has no typed field"
            );
        }
    }
    Ok(())
}

/// One diagnostic per gap and per unknown key; a gap leaves the document only
/// partly usable, an unknown key is preserved unchanged and costs nothing.
pub fn physics_setting_diagnostics(
    document: &str,
    gaps: &[PhysicsSettingGap],
    unknown_keys: &[String],
) -> Vec<ImportDiagnostic> {
    let mut diagnostics = Vec::with_capacity(gaps.len() + unknown_keys.len());
    for gap in gaps {
        diagnostics.push(
            ImportDiagnostic::new(
                document,
                gap.key.clone(),
                format!("{}; the Unity value is ignored.", gap.reason),
            )
            .partially_usable(),
        );
    }
    for key in unknown_keys {
        diagnostics.push(ImportDiagnostic::new(
            document,
            key.clone(),
            format!(
                "'{key}' is not a key Unity writes in {document}; it is preserved unchanged and has no effect."
            ),
        ));
    }
    diagnostics
}

/// The diagnostics for a `ProjectSettings/DynamicsManager.asset` document.
pub fn physics3d_setting_diagnostics(settings: &PhysicsProjectSettings) -> Vec<ImportDiagnostic> {
    physics_setting_diagnostics(
        "ProjectSettings/DynamicsManager.asset",
        &settings.gaps,
        &settings.unknown_keys,
    )
}

/// The diagnostics for a `ProjectSettings/Physics2DSettings.asset` document.
pub fn physics2d_setting_diagnostics(settings: &Physics2DProjectSettings) -> Vec<ImportDiagnostic> {
    physics_setting_diagnostics(
        "ProjectSettings/Physics2DSettings.asset",
        &settings.gaps,
        &settings.unknown_keys,
    )
}

fn parse_layer_collision_matrix_node(
    node: &Node,
    document: &'static str,
) -> Result<[u32; 32], ProjectSettingsError> {
    if let Some(hex) = node.as_str() {
        return Ok(parse_layer_collision_matrix(hex));
    }
    if let Some(entries) = node.as_sequence() {
        let mut matrix = [0xFFFF_FFFFu32; 32];
        for (layer, entry) in entries.iter().take(32).enumerate() {
            if let Some(val) = entry.as_i64() {
                if let Ok(u) = u32::try_from(val) {
                    matrix[layer] = u;
                } else if let Ok(s) = i32::try_from(val) {
                    matrix[layer] = s as u32;
                } else {
                    return Err(ProjectSettingsError::InvalidValue(document));
                }
            } else if let Some(text) = entry.as_str() {
                let trimmed = text.trim();
                let parsed = if let Some(hex_part) = trimmed
                    .strip_prefix("0x")
                    .or_else(|| trimmed.strip_prefix("0X"))
                {
                    u32::from_str_radix(hex_part, 16).ok()
                } else {
                    trimmed.parse::<u32>().ok()
                };
                if let Some(mask) = parsed {
                    matrix[layer] = mask;
                } else {
                    return Err(ProjectSettingsError::InvalidValue(document));
                }
            } else {
                return Err(ProjectSettingsError::InvalidValue(document));
            }
        }
        return Ok(matrix);
    }
    Err(ProjectSettingsError::InvalidValue(document))
}

pub fn parse_input_manager(
    path: &Path,
) -> Result<Option<InputManagerSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_input_manager_stream(&stream).map(Some)
}

pub fn parse_input_manager_stream(
    stream: &Stream,
) -> Result<InputManagerSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("InputManager"))
        .ok_or(ProjectSettingsError::MissingDocument("InputManager"))?;

    let entries = body
        .get("m_Axes")
        .and_then(Node::as_sequence)
        .ok_or(ProjectSettingsError::MissingDocument("InputManager"))?;

    let mut axes = Vec::new();
    let mut skipped_axes = 0usize;

    for entry in entries {
        let name = entry
            .get("m_Name")
            .and_then(Node::as_str)
            .ok_or(ProjectSettingsError::MissingDocument("InputManager"))?
            .to_string();
        let axis_type = parse_optional_u32_alias(entry, "type", "m_Type", 0, "InputManager")?;
        if axis_type >= 2 {
            skipped_axes += 1;
            continue;
        }
        let axis = parse_optional_u32_alias(entry, "axis", "m_Axis", 0, "InputManager")?;
        let gravity = parse_optional_f64(entry, "gravity", 0.0, "InputManager")?;
        let dead = parse_optional_f64(entry, "dead", 0.0, "InputManager")?;
        let sensitivity = parse_optional_f64(entry, "sensitivity", 1.0, "InputManager")?;
        let snap = parse_optional_bool(entry, "snap", false, "InputManager")?;
        let invert = parse_optional_bool(entry, "invert", false, "InputManager")?;

        axes.push(InputAxis {
            name,
            negative_button: parse_optional_string(entry, "negativeButton"),
            positive_button: parse_optional_string(entry, "positiveButton"),
            alt_negative_button: parse_optional_string(entry, "altNegativeButton"),
            alt_positive_button: parse_optional_string(entry, "altPositiveButton"),
            gravity,
            dead,
            sensitivity,
            snap,
            invert,
            axis_type,
            axis,
        });
    }

    Ok(InputManagerSettings { axes, skipped_axes })
}

pub fn parse_player_settings(path: &Path) -> Result<Option<ProjectIdentity>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_player_settings_stream(&stream).map(Some)
}

pub fn parse_player_settings_stream(
    stream: &Stream,
) -> Result<ProjectIdentity, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("PlayerSettings"))
        .ok_or(ProjectSettingsError::MissingDocument("PlayerSettings"))?;

    let active_color_space = parse_color_space_stream(stream)?;

    Ok(ProjectIdentity {
        company_name: parse_optional_non_empty_string(body, "companyName"),
        product_name: parse_optional_non_empty_string(body, "productName"),
        bundle_version: parse_optional_non_empty_string(body, "bundleVersion"),
        active_color_space,
    })
}

pub fn parse_quality_settings(
    path: &Path,
) -> Result<Option<QualitySettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_quality_settings_stream(&stream).map(Some)
}

pub fn parse_quality_settings_stream(
    stream: &Stream,
) -> Result<QualitySettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("QualitySettings"))
        .ok_or(ProjectSettingsError::MissingDocument("QualitySettings"))?;

    let entries = body
        .get("m_QualitySettings")
        .and_then(Node::as_sequence)
        .ok_or(ProjectSettingsError::MissingDocument("QualitySettings"))?;

    let mut levels = Vec::with_capacity(entries.len());
    for entry in entries {
        let name = entry
            .get("name")
            .and_then(Node::as_str)
            .ok_or(ProjectSettingsError::MissingDocument("QualitySettings"))?
            .to_string();
        levels.push(QualityLevel {
            name,
            pixel_light_count: parse_optional_u32(entry, "pixelLightCount", 1, "QualitySettings")?,
            shadows: parse_optional_u32(entry, "shadows", 1, "QualitySettings")?,
            shadow_resolution: parse_optional_u32(entry, "shadowResolution", 2, "QualitySettings")?,
            shadow_cascades: parse_optional_u32(
                entry,
                "shadowCascades",
                DEFAULT_SHADOW_CASCADES,
                "QualitySettings",
            )?,
            shadow_cascade2_split: parse_optional_f64(
                entry,
                "shadowCascade2Split",
                DEFAULT_SHADOW_CASCADE2_SPLIT,
                "QualitySettings",
            )?,
            shadow_cascade4_split: parse_shadow_cascade4_split(entry)?,
            shadow_distance: parse_optional_f64(entry, "shadowDistance", 50.0, "QualitySettings")?,
            texture_quality: parse_optional_u32(entry, "textureQuality", 0, "QualitySettings")?,
            anisotropic_textures: parse_optional_u32(
                entry,
                "anisotropicTextures",
                1,
                "QualitySettings",
            )?,
            anti_aliasing: parse_optional_u32(entry, "antiAliasing", 0, "QualitySettings")?,
            v_sync_count: parse_optional_u32(entry, "vSyncCount", 0, "QualitySettings")?,
            lod_bias: parse_optional_f64(entry, "lodBias", 1.0, "QualitySettings")?,
            custom_render_pipeline_guid: entry
                .get("customRenderPipeline")
                .and_then(|node| node.get("guid"))
                .and_then(Node::as_str)
                .map(str::trim)
                .filter(|guid| !guid.is_empty())
                .map(str::to_string),
        });
    }

    let current_quality = quality_level_index(body.get("m_CurrentQuality"), levels.len())?;

    let mut per_platform_default_quality = Vec::new();
    if let Some(Node::Mapping(platforms)) = body.get("m_PerPlatformDefaultQuality") {
        for (platform, value) in platforms {
            per_platform_default_quality.push((
                platform.clone(),
                quality_level_index(Some(value), levels.len())?,
            ));
        }
    }

    Ok(QualitySettings {
        current_quality,
        levels,
        per_platform_default_quality,
    })
}

pub fn parse_tag_manager(path: &Path) -> Result<Option<TagManagerSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_tag_manager_stream(&stream).map(Some)
}

pub fn parse_tag_manager_stream(
    stream: &Stream,
) -> Result<TagManagerSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("TagManager"))
        .ok_or(ProjectSettingsError::MissingDocument("TagManager"))?;

    let mut sorting_layers = Vec::new();
    if let Some(child) = body.get("m_SortingLayers") {
        let entries = child
            .as_sequence()
            .ok_or(ProjectSettingsError::MissingDocument("TagManager"))?;
        for entry in entries {
            sorting_layers.push(SortingLayerEntry {
                name: parse_optional_string(entry, "name"),
                unique_id: parse_optional_i64(entry, "uniqueID", 0, "TagManager")?,
                locked: parse_optional_bool(entry, "locked", false, "TagManager")?,
            });
        }
    }

    Ok(TagManagerSettings {
        tags: parse_string_sequence(body, "tags", "TagManager")?,
        layers: parse_string_sequence(body, "layers", "TagManager")?,
        sorting_layers,
        stream: Some(stream.clone()),
    })
}

pub fn parse_graphics_settings(
    path: &Path,
) -> Result<Option<GraphicsSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_graphics_settings_stream(&stream).map(Some)
}

pub fn parse_graphics_settings_stream(
    stream: &Stream,
) -> Result<GraphicsSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("GraphicsSettings"))
        .ok_or(ProjectSettingsError::MissingDocument("GraphicsSettings"))?;

    let custom_render_pipeline_guid = body
        .get("m_CustomRenderPipeline")
        .and_then(|node| node.get("guid"))
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .map(str::to_string);

    let always_included_shader_count = body
        .get("m_AlwaysIncludedShaders")
        .and_then(Node::as_sequence)
        .map_or(0, |entries| entries.len());

    let tier_settings_count = body
        .get("m_TierSettings")
        .and_then(Node::as_sequence)
        .map_or(0, |entries| entries.len());

    Ok(GraphicsSettings {
        custom_render_pipeline_guid,
        transparency_sort_mode: parse_optional_i64(
            body,
            "m_TransparencySortMode",
            0,
            "GraphicsSettings",
        )?,
        always_included_shader_count,
        tier_settings_count,
        stream: Some(stream.clone()),
    })
}

pub fn parse_color_space(path: &Path) -> Result<Option<ColorSpaceSetting>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_color_space_stream(&stream).map(Some)
}

pub fn parse_color_space_stream(
    stream: &Stream,
) -> Result<ColorSpaceSetting, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("PlayerSettings"))
        .ok_or(ProjectSettingsError::MissingDocument("PlayerSettings"))?;

    let code = parse_optional_i64(body, "m_ActiveColorSpace", 0, "PlayerSettings")?;
    ColorSpaceSetting::from_code(code)
        .ok_or(ProjectSettingsError::MissingDocument("PlayerSettings"))
}

pub fn parse_audio_manager(
    path: &Path,
) -> Result<Option<AudioManagerSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_audio_manager_stream(&stream).map(Some)
}

pub fn parse_audio_manager_stream(
    stream: &Stream,
) -> Result<AudioManagerSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("AudioManager"))
        .ok_or(ProjectSettingsError::MissingDocument("AudioManager"))?;

    Ok(AudioManagerSettings {
        volume: parse_optional_f64(body, "m_Volume", 1.0, "AudioManager")?,
        rolloff_scale: parse_optional_f64(body, "Rolloff Scale", 1.0, "AudioManager")?,
        doppler_factor: parse_optional_f64(body, "Doppler Factor", 1.0, "AudioManager")?,
        default_speaker_mode: parse_optional_i64(body, "Default Speaker Mode", 2, "AudioManager")?,
        dsp_buffer_size: parse_optional_i64(body, "m_DSPBufferSize", 1024, "AudioManager")?,
        virtual_voice_count: parse_optional_i64(body, "m_VirtualVoiceCount", 512, "AudioManager")?,
        real_voice_count: parse_optional_i64(body, "m_RealVoiceCount", 32, "AudioManager")?,
        disable_audio: parse_optional_bool(body, "m_DisableAudio", false, "AudioManager")?,
        stream: Some(stream.clone()),
    })
}

pub fn parse_nav_mesh_areas(
    path: &Path,
) -> Result<Option<NavMeshAreaSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_nav_mesh_areas_stream(&stream).map(Some)
}

pub fn parse_nav_mesh_areas_stream(
    stream: &Stream,
) -> Result<NavMeshAreaSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("NavMeshAreas"))
        .ok_or(ProjectSettingsError::MissingDocument("NavMeshAreas"))?;

    let mut areas = Vec::new();
    if let Some(child) = body.get("areas").or_else(|| body.get("m_Settings")) {
        let entries = child
            .as_sequence()
            .ok_or(ProjectSettingsError::MissingDocument("NavMeshAreas"))?;
        for entry in entries {
            areas.push(NavMeshAreaEntry {
                name: parse_optional_string(entry, "name"),
                cost: parse_optional_f64(entry, "cost", 1.0, "NavMeshAreas")?,
            });
        }
    }

    Ok(NavMeshAreaSettings {
        areas,
        stream: Some(stream.clone()),
    })
}

pub fn parse_editor_settings(path: &Path) -> Result<Option<EditorSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_editor_settings_stream(&stream).map(Some)
}

pub fn parse_editor_settings_stream(
    stream: &Stream,
) -> Result<EditorSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("EditorSettings"))
        .ok_or(ProjectSettingsError::MissingDocument("EditorSettings"))?;

    Ok(EditorSettings {
        serialization_mode: parse_optional_i64(body, "m_SerializationMode", 2, "EditorSettings")?,
        default_behavior_mode: parse_optional_i64(
            body,
            "m_DefaultBehaviorMode",
            0,
            "EditorSettings",
        )?,
        line_endings_for_new_scripts: parse_optional_i64(
            body,
            "m_LineEndingsForNewScripts",
            0,
            "EditorSettings",
        )?,
        stream: Some(stream.clone()),
    })
}

pub fn parse_mono_manager(
    path: &Path,
) -> Result<Option<MonoManagerSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_mono_manager_stream(&stream).map(Some)
}

pub fn parse_mono_manager_stream(
    stream: &Stream,
) -> Result<MonoManagerSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("MonoManager"))
        .ok_or(ProjectSettingsError::MissingDocument("MonoManager"))?;

    let mut execution_orders = Vec::new();
    if let Some(child) = body
        .get("m_ExecutionOrder")
        .or_else(|| body.get("m_ScriptExecutionOrders"))
    {
        if let Some(entries) = child.as_mapping() {
            for (key, val) in entries {
                let order = val
                    .as_i64()
                    .ok_or(ProjectSettingsError::MissingDocument("MonoManager"))?;
                execution_orders.push((key.clone(), order));
            }
        } else if let Some(entries) = child.as_sequence() {
            for entry in entries {
                if let Some(order) = parse_script_execution_order(entry) {
                    execution_orders.push(order);
                }
            }
        } else if child.as_str().is_none_or(|s| !s.is_empty()) {
            return Err(ProjectSettingsError::MissingDocument("MonoManager"));
        }
    }

    Ok(MonoManagerSettings {
        execution_orders,
        stream: Some(stream.clone()),
    })
}

pub fn parse_preset_manager(
    path: &Path,
) -> Result<Option<PresetManagerSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_preset_manager_stream(&stream).map(Some)
}

pub fn parse_preset_manager_stream(
    stream: &Stream,
) -> Result<PresetManagerSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("PresetManager"))
        .ok_or(ProjectSettingsError::MissingDocument("PresetManager"))?;

    let default_preset_type_count = match body.get("m_DefaultPresets") {
        Some(Node::Sequence(entries)) => entries.len(),
        Some(Node::Mapping(entries)) => entries.len(),
        _ => 0,
    };

    Ok(PresetManagerSettings {
        default_preset_type_count,
        stream: Some(stream.clone()),
    })
}

pub fn parse_package_manager_settings(
    path: &Path,
) -> Result<Option<PackageManagerSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_package_manager_settings_stream(&stream).map(Some)
}

pub fn parse_package_manager_settings_stream(
    stream: &Stream,
) -> Result<PackageManagerSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            if let Some(body) = document.root.get("PackageManagerSettings") {
                return Some(body);
            }
            let root = &document.root;
            if root.get("m_EnablePreReleasePackages").is_some()
                || root.get("enablePreReleasePackages").is_some()
                || root.get("m_ScopedRegistries").is_some()
                || root.get("scopedRegistries").is_some()
            {
                Some(root)
            } else {
                None
            }
        })
        .ok_or(ProjectSettingsError::MissingDocument(
            "PackageManagerSettings",
        ))?;

    Ok(PackageManagerSettings {
        enable_pre_release_packages: parse_optional_bool_alias(
            body,
            "m_EnablePreReleasePackages",
            "enablePreReleasePackages",
            false,
            "PackageManagerSettings",
        )?,
        scoped_registries_count: body
            .get("m_ScopedRegistries")
            .or_else(|| body.get("scopedRegistries"))
            .and_then(Node::as_sequence)
            .map_or(0, |entries| entries.len()),
        stream: Some(stream.clone()),
    })
}

pub fn parse_version_control_settings(
    path: &Path,
) -> Result<Option<VersionControlSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_version_control_settings_stream(&stream).map(Some)
}

pub fn parse_version_control_settings_stream(
    stream: &Stream,
) -> Result<VersionControlSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("VersionControlSettings"))
        .ok_or(ProjectSettingsError::MissingDocument(
            "VersionControlSettings",
        ))?;

    let mode = body
        .get("m_Mode")
        .or_else(|| body.get("mode"))
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|text| !text.is_empty())
        .map_or_else(|| VersionControlSettings::default().mode, str::to_string);

    Ok(VersionControlSettings {
        mode,
        stream: Some(stream.clone()),
    })
}

pub fn parse_editor_build_settings(
    path: &Path,
) -> Result<Option<EditorBuildSettings>, ProjectSettingsError> {
    if !path.exists() {
        return Ok(None);
    }
    let stream = unity_yaml::parse_file(path)?;
    parse_editor_build_settings_stream(&stream).map(Some)
}

pub fn parse_editor_build_settings_stream(
    stream: &Stream,
) -> Result<EditorBuildSettings, ProjectSettingsError> {
    let body = stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("EditorBuildSettings"))
        .ok_or(ProjectSettingsError::MissingDocument("EditorBuildSettings"))?;

    let mut scenes = Vec::new();
    if let Some(child) = body.get("m_Scenes") {
        let entries = child
            .as_sequence()
            .ok_or(ProjectSettingsError::MissingDocument("EditorBuildSettings"))?;
        for entry in entries {
            scenes.push(BuildSceneEntry {
                enabled: parse_optional_bool(entry, "enabled", false, "EditorBuildSettings")?,
                path: parse_optional_string(entry, "path"),
                guid: parse_optional_string(entry, "guid"),
            });
        }
    }

    Ok(EditorBuildSettings {
        scenes,
        stream: Some(stream.clone()),
    })
}

fn quality_level_index(
    node: Option<&Node>,
    level_count: usize,
) -> Result<usize, ProjectSettingsError> {
    node.and_then(Node::as_i64)
        .and_then(|value| usize::try_from(value).ok())
        .filter(|index| *index < level_count)
        .ok_or(ProjectSettingsError::MissingDocument("QualitySettings"))
}

fn parse_optional_non_empty_string(node: &Node, key: &str) -> Option<String> {
    node.get(key)
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

fn parse_optional_string(node: &Node, key: &str) -> String {
    match node.get(key).and_then(Node::as_str) {
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

fn parse_optional_f64(
    node: &Node,
    key: &str,
    default: f64,
    document: &'static str,
) -> Result<f64, ProjectSettingsError> {
    match node.get(key) {
        Some(child) => child
            .as_f64()
            .filter(|value| value.is_finite())
            .ok_or(ProjectSettingsError::MissingDocument(document)),
        None => Ok(default),
    }
}

fn parse_shadow_cascade4_split(node: &Node) -> Result<[f64; 3], ProjectSettingsError> {
    let Some(split) = node.get("shadowCascade4Split") else {
        return Ok(DEFAULT_SHADOW_CASCADE4_SPLIT);
    };
    if split.as_mapping().is_none() {
        return Err(ProjectSettingsError::MissingDocument("QualitySettings"));
    }
    Ok([
        parse_optional_f64(
            split,
            "x",
            DEFAULT_SHADOW_CASCADE4_SPLIT[0],
            "QualitySettings",
        )?,
        parse_optional_f64(
            split,
            "y",
            DEFAULT_SHADOW_CASCADE4_SPLIT[1],
            "QualitySettings",
        )?,
        parse_optional_f64(
            split,
            "z",
            DEFAULT_SHADOW_CASCADE4_SPLIT[2],
            "QualitySettings",
        )?,
    ])
}

fn parse_optional_i64(
    node: &Node,
    key: &str,
    default: i64,
    document: &'static str,
) -> Result<i64, ProjectSettingsError> {
    match node.get(key) {
        Some(child) => child
            .as_i64()
            .ok_or(ProjectSettingsError::MissingDocument(document)),
        None => Ok(default),
    }
}

fn parse_optional_u32(
    node: &Node,
    key: &str,
    default: u32,
    document: &'static str,
) -> Result<u32, ProjectSettingsError> {
    match node.get(key) {
        Some(child) => child
            .as_i64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or(ProjectSettingsError::MissingDocument(document)),
        None => Ok(default),
    }
}

fn parse_optional_u32_alias(
    node: &Node,
    primary_key: &str,
    fallback_key: &str,
    default: u32,
    document: &'static str,
) -> Result<u32, ProjectSettingsError> {
    match node.get(primary_key).or_else(|| node.get(fallback_key)) {
        Some(child) => child
            .as_i64()
            .and_then(|value| u32::try_from(value).ok())
            .ok_or(ProjectSettingsError::MissingDocument(document)),
        None => Ok(default),
    }
}

fn parse_optional_bool(
    node: &Node,
    key: &str,
    default: bool,
    document: &'static str,
) -> Result<bool, ProjectSettingsError> {
    match node.get(key) {
        Some(child) => parse_bool_node(child, document),
        None => Ok(default),
    }
}

fn parse_optional_bool_alias(
    node: &Node,
    primary_key: &str,
    fallback_key: &str,
    default: bool,
    document: &'static str,
) -> Result<bool, ProjectSettingsError> {
    match node.get(primary_key).or_else(|| node.get(fallback_key)) {
        Some(child) => parse_bool_node(child, document),
        None => Ok(default),
    }
}

fn parse_bool_node(node: &Node, document: &'static str) -> Result<bool, ProjectSettingsError> {
    if let Some(value) = node.as_i64() {
        Ok(value != 0)
    } else if let Some(text) = node.as_str() {
        match text.trim() {
            "true" | "True" | "TRUE" => Ok(true),
            "false" | "False" | "FALSE" => Ok(false),
            _ => Err(ProjectSettingsError::MissingDocument(document)),
        }
    } else {
        Err(ProjectSettingsError::MissingDocument(document))
    }
}

fn parse_string_sequence(
    node: &Node,
    key: &str,
    document: &'static str,
) -> Result<Vec<String>, ProjectSettingsError> {
    match node.get(key) {
        None => Ok(Vec::new()),
        Some(child) => {
            if child.as_str() == Some("") {
                return Ok(Vec::new());
            }
            let entries = child
                .as_sequence()
                .ok_or(ProjectSettingsError::MissingDocument(document))?;
            Ok(entries
                .iter()
                .filter_map(|entry| entry.as_str().map(str::to_string))
                .collect())
        }
    }
}

pub(crate) fn parse_script_execution_order(entry: &Node) -> Option<(String, i64)> {
    let order = entry
        .get("second")
        .or_else(|| entry.get("order"))
        .and_then(Node::as_i64)?;
    if let Some(guid) = entry.get("guid").and_then(Node::as_str) {
        return Some((guid.to_string(), order));
    }
    let script = entry
        .get("first")
        .or_else(|| entry.get("script"))
        .or_else(|| entry.get("m_Name"))
        .or_else(|| entry.get("name"))?;
    let name = match script {
        Node::Scalar(text) => text.clone(),
        _ => script
            .get("guid")
            .or_else(|| script.get("m_Name"))
            .or_else(|| script.get("name"))
            .and_then(Node::as_str)
            .unwrap_or_default()
            .to_string(),
    };
    Some((name, order))
}

fn parse_finite_f64(node: &Node, key: &str) -> Option<f64> {
    node.get(key)
        .and_then(Node::as_f64)
        .filter(|value| value.is_finite())
}
