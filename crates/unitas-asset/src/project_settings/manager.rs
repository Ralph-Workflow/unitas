use std::path::Path;

use crate::unity_yaml::{self, Node, Stream};

use super::{
    parse_color_space_stream, parse_finite_f64, parse_optional_bool, parse_optional_f64,
    parse_optional_non_empty_string, parse_optional_string, parse_optional_u32,
    parse_optional_u32_alias, root_mapping_mut, set_mapping_scalar, ColorSpaceSetting,
    EffectiveTargetSetting, ProjectSettingsError, SettingBoundary, SettingValueSource,
};

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TimeSettings {
    pub fixed_timestep: f64,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DynamicsSettings {
    pub gravity: [f64; 3],
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputAxis {
    pub name: String,
    pub negative_button: String,
    pub positive_button: String,
    pub alt_negative_button: String,
    pub alt_positive_button: String,
    pub gravity: f64,
    pub dead: f64,
    pub sensitivity: f64,
    pub snap: bool,
    pub invert: bool,
    pub axis_type: u32,
    pub axis: u32,
}

#[derive(Debug, Clone, PartialEq)]
pub struct InputManagerSettings {
    pub axes: Vec<InputAxis>,
    pub skipped_axes: usize,
}

#[derive(Debug, Clone, PartialEq)]
pub struct QualityLevel {
    pub name: String,
    pub pixel_light_count: u32,
    pub shadows: u32,
    pub shadow_resolution: u32,
    pub shadow_distance: f64,
    pub texture_quality: u32,
    pub anisotropic_textures: u32,
    pub anti_aliasing: u32,
    pub v_sync_count: u32,
    pub lod_bias: f64,
    pub custom_render_pipeline_guid: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct QualitySettings {
    pub current_quality: usize,
    pub levels: Vec<QualityLevel>,
    pub per_platform_default_quality: Vec<(String, usize)>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectIdentity {
    pub company_name: Option<String>,
    pub product_name: Option<String>,
    pub bundle_version: Option<String>,
    pub active_color_space: ColorSpaceSetting,
}

pub type PlayerSettings = ProjectIdentity;

impl ProjectIdentity {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_player_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_player_settings(path)
    }

    pub fn active_color_space(&self) -> ColorSpaceSetting {
        self.active_color_space
    }

    pub fn set_active_color_space(&mut self, color_space: ColorSpaceSetting) {
        self.active_color_space = color_space;
    }

    pub fn apply_to_stream(&self, stream: &mut Stream) -> Result<(), ProjectSettingsError> {
        let entries = root_mapping_mut(stream, "PlayerSettings")?;
        if let Some(company) = &self.company_name {
            set_mapping_scalar(entries, "companyName", company);
        }
        if let Some(product) = &self.product_name {
            set_mapping_scalar(entries, "productName", product);
        }
        if let Some(version) = &self.bundle_version {
            set_mapping_scalar(entries, "bundleVersion", version);
        }
        set_mapping_scalar(
            entries,
            "m_ActiveColorSpace",
            &self.active_color_space.code().to_string(),
        );
        Ok(())
    }
}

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

fn quality_level_index(
    node: Option<&Node>,
    level_count: usize,
) -> Result<usize, ProjectSettingsError> {
    node.and_then(Node::as_i64)
        .and_then(|value| usize::try_from(value).ok())
        .filter(|index| *index < level_count)
        .ok_or(ProjectSettingsError::MissingDocument("QualitySettings"))
}

impl QualitySettings {
    pub fn effective_quality(
        &self,
        target_group_id: &str,
        target_name: &str,
    ) -> EffectiveTargetSetting {
        let (index, source) = match self
            .per_platform_default_quality
            .iter()
            .find(|(platform, _)| platform == target_group_id)
        {
            Some((_, index)) => (*index, SettingValueSource::TargetOverride),
            None => (self.current_quality, SettingValueSource::Default),
        };
        EffectiveTargetSetting {
            target_group_id: target_group_id.to_string(),
            target_name: target_name.to_string(),
            effective_value: self
                .levels
                .get(index)
                .map(|level| level.name.clone())
                .unwrap_or_default(),
            source,
            boundary: SettingBoundary::NextPlaySession,
        }
    }
}
