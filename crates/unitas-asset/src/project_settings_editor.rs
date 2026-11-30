use std::fmt;
use std::path::{Path, PathBuf};

use crate::scene_save;
use crate::unity_yaml::{self, Node, Stream, YamlError};

use super::{
    default_single_doc_stream, package_manager_mapping_mut, parse_optional_bool,
    parse_optional_bool_alias, parse_optional_i64, parse_optional_string,
    parse_script_execution_order, root_mapping_mut, set_mapping_node, set_mapping_scalar,
};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EditorSettings {
    pub serialization_mode: i64,
    pub default_behavior_mode: i64,
    pub line_endings_for_new_scripts: i64,
    stream: Option<Stream>,
}

impl Default for EditorSettings {
    fn default() -> Self {
        EditorSettings {
            serialization_mode: 2,
            default_behavior_mode: 0,
            line_endings_for_new_scripts: 0,
            stream: None,
        }
    }
}

impl EditorSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_editor_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_editor_settings(path)
    }

    pub fn serialization_mode(&self) -> i64 {
        self.serialization_mode
    }

    pub fn set_serialization_mode(&mut self, mode: i64) -> Result<(), ProjectSettingsError> {
        if !(0..=2).contains(&mode) {
            return Err(ProjectSettingsError::InvalidValue("EditorSettings"));
        }
        self.serialization_mode = mode;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "EditorSettings")?;
            set_mapping_scalar(entries, "m_SerializationMode", &mode.to_string());
        }
        Ok(())
    }

    pub fn default_behavior_mode(&self) -> i64 {
        self.default_behavior_mode
    }

    pub fn line_endings_for_new_scripts(&self) -> i64 {
        self.line_endings_for_new_scripts
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            159,
            "EditorSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("9")),
                ),
                (
                    String::from("m_SerializationMode"),
                    Node::Scalar(self.serialization_mode.to_string()),
                ),
                (
                    String::from("m_DefaultBehaviorMode"),
                    Node::Scalar(self.default_behavior_mode.to_string()),
                ),
                (
                    String::from("m_LineEndingsForNewScripts"),
                    Node::Scalar(self.line_endings_for_new_scripts.to_string()),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MonoManagerSettings {
    pub execution_orders: Vec<(String, i64)>,
    stream: Option<Stream>,
}

impl MonoManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_mono_manager_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_mono_manager(path)
    }

    pub fn execution_orders(&self) -> Vec<(String, i64)> {
        self.execution_orders.clone()
    }

    pub fn set_execution_order(&mut self, script_guid: &str, order: i64) {
        if let Some(existing) = self
            .execution_orders
            .iter_mut()
            .find(|(key, _)| key == script_guid)
        {
            existing.1 = order;
        } else {
            self.execution_orders.push((script_guid.to_string(), order));
        }

        if let Some(stream) = &mut self.stream {
            if let Ok(entries) = root_mapping_mut(stream, "MonoManager") {
                if let Some((_, Node::Mapping(map_entries))) =
                    entries.iter_mut().find(|(k, _)| k == "m_ExecutionOrder")
                {
                    set_mapping_scalar(map_entries, script_guid, &order.to_string());
                    return;
                }
                let seq_key = if entries.iter().any(|(k, _)| k == "m_ExecutionOrder") {
                    "m_ExecutionOrder"
                } else if entries.iter().any(|(k, _)| k == "m_ScriptExecutionOrders") {
                    "m_ScriptExecutionOrders"
                } else {
                    set_mapping_node(
                        entries,
                        "m_ExecutionOrder",
                        Node::Mapping(
                            self.execution_orders
                                .iter()
                                .map(|(k, v)| (k.clone(), Node::Scalar(v.to_string())))
                                .collect(),
                        ),
                    );
                    return;
                };
                if let Some((_, Node::Sequence(items))) =
                    entries.iter_mut().find(|(k, _)| k == seq_key)
                {
                    for item in items.iter_mut() {
                        if let Some((key, _)) = parse_script_execution_order(item) {
                            if key == script_guid {
                                if let Node::Mapping(item_entries) = item {
                                    if item_entries.iter().any(|(k, _)| k == "order") {
                                        set_mapping_scalar(
                                            item_entries,
                                            "order",
                                            &order.to_string(),
                                        );
                                    } else {
                                        set_mapping_scalar(
                                            item_entries,
                                            "second",
                                            &order.to_string(),
                                        );
                                    }
                                }
                                return;
                            }
                        }
                    }
                    items.push(Node::Mapping(vec![
                        (String::from("guid"), Node::Scalar(script_guid.to_string())),
                        (String::from("order"), Node::Scalar(order.to_string())),
                    ]));
                }
            }
        }
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let map_entries = self
            .execution_orders
            .iter()
            .map(|(k, v)| (k.clone(), Node::Scalar(v.to_string())))
            .collect();
        default_single_doc_stream(
            116,
            "MonoManager",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("m_ExecutionOrder"), Node::Mapping(map_entries)),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PresetManagerSettings {
    pub default_preset_type_count: usize,
    stream: Option<Stream>,
}

impl PresetManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_preset_manager_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_preset_manager(path)
    }

    pub fn default_preset_type_count(&self) -> usize {
        self.default_preset_type_count
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            1386491679,
            "PresetManager",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("m_DefaultPresets"), Node::Sequence(Vec::new())),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PackageManagerSettings {
    pub enable_pre_release_packages: bool,
    pub scoped_registries_count: usize,
    stream: Option<Stream>,
}

impl PackageManagerSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_package_manager_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_package_manager_settings(path)
    }

    pub fn enable_pre_release_packages(&self) -> bool {
        self.enable_pre_release_packages
    }

    pub fn set_enable_pre_release_packages(
        &mut self,
        enabled: bool,
    ) -> Result<(), ProjectSettingsError> {
        self.enable_pre_release_packages = enabled;
        if let Some(stream) = &mut self.stream {
            let entries = package_manager_mapping_mut(stream)?;
            let key = if entries.iter().any(|(k, _)| k == "enablePreReleasePackages") {
                "enablePreReleasePackages"
            } else {
                "m_EnablePreReleasePackages"
            };
            set_mapping_scalar(entries, key, if enabled { "1" } else { "0" });
        }
        Ok(())
    }

    pub fn scoped_registries_count(&self) -> usize {
        self.scoped_registries_count
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            114,
            "PackageManagerSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("m_EnablePreReleasePackages"),
                    Node::Scalar(
                        if self.enable_pre_release_packages {
                            "1"
                        } else {
                            "0"
                        }
                        .to_string(),
                    ),
                ),
                (
                    String::from("m_ScopedRegistries"),
                    Node::Sequence(Vec::new()),
                ),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VersionControlSettings {
    pub mode: String,
    stream: Option<Stream>,
}

impl Default for VersionControlSettings {
    fn default() -> Self {
        VersionControlSettings {
            mode: String::from("Visible Meta Files"),
            stream: None,
        }
    }
}

impl VersionControlSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_version_control_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_version_control_settings(path)
    }

    pub fn mode(&self) -> Result<&str, ProjectSettingsError> {
        if self.mode.is_empty() {
            return Err(ProjectSettingsError::MissingDocument(
                "VersionControlSettings",
            ));
        }
        Ok(self.mode.as_str())
    }

    pub fn set_mode(&mut self, mode: &str) -> Result<(), ProjectSettingsError> {
        let trimmed = mode.trim();
        if trimmed.is_empty() {
            return Err(ProjectSettingsError::InvalidValue("VersionControlSettings"));
        }
        self.mode = trimmed.to_string();
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "VersionControlSettings")?;
            let key = if entries.iter().any(|(k, _)| k == "mode") {
                "mode"
            } else {
                "m_Mode"
            };
            set_mapping_scalar(entries, key, trimmed);
        }
        Ok(())
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        default_single_doc_stream(
            890905787,
            "VersionControlSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (String::from("m_Mode"), Node::Scalar(self.mode.clone())),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct BuildSceneEntry {
    pub enabled: bool,
    pub path: String,
    pub guid: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EditorBuildSettings {
    pub scenes: Vec<BuildSceneEntry>,
    stream: Option<Stream>,
}

impl EditorBuildSettings {
    pub fn from_stream(stream: &Stream) -> Result<Self, ProjectSettingsError> {
        parse_editor_build_settings_stream(stream)
    }

    pub fn load(path: &Path) -> Result<Option<Self>, ProjectSettingsError> {
        parse_editor_build_settings(path)
    }

    pub fn scenes(&self) -> Vec<BuildSceneEntry> {
        self.scenes.clone()
    }

    pub fn set_scene_enabled(
        &mut self,
        path: &str,
        enabled: bool,
    ) -> Result<(), ProjectSettingsError> {
        let scene = self
            .scenes
            .iter_mut()
            .find(|entry| entry.path == path)
            .ok_or(ProjectSettingsError::InvalidValue("EditorBuildSettings"))?;
        scene.enabled = enabled;
        if let Some(stream) = &mut self.stream {
            let entries = root_mapping_mut(stream, "EditorBuildSettings")?;
            if let Some((_, Node::Sequence(items))) =
                entries.iter_mut().find(|(k, _)| k == "m_Scenes")
            {
                for item in items.iter_mut() {
                    let matches_path = item
                        .get("path")
                        .and_then(Node::as_str)
                        .is_some_and(|candidate| candidate == path);
                    if matches_path {
                        if let Node::Mapping(item_entries) = item {
                            set_mapping_scalar(
                                item_entries,
                                "enabled",
                                if enabled { "1" } else { "0" },
                            );
                        }
                    }
                }
            }
        }
        Ok(())
    }

    pub fn to_stream(&self) -> Stream {
        if let Some(stream) = &self.stream {
            return stream.clone();
        }
        let scene_nodes = self
            .scenes
            .iter()
            .map(|scene| {
                Node::Mapping(vec![
                    (
                        String::from("enabled"),
                        Node::Scalar(if scene.enabled { "1" } else { "0" }.to_string()),
                    ),
                    (String::from("path"), Node::Scalar(scene.path.clone())),
                    (String::from("guid"), Node::Scalar(scene.guid.clone())),
                ])
            })
            .collect();
        default_single_doc_stream(
            1045,
            "EditorBuildSettings",
            vec![
                (
                    String::from("m_ObjectHideFlags"),
                    Node::Scalar(String::from("0")),
                ),
                (
                    String::from("serializedVersion"),
                    Node::Scalar(String::from("2")),
                ),
                (String::from("m_Scenes"), Node::Sequence(scene_nodes)),
            ],
        )
    }

    pub fn emit(&self) -> String {
        scene_save::emit_stream(&self.to_stream())
    }

    pub fn save(&self, path: &Path) -> Result<(), ProjectSettingsError> {
        let stream = self.to_stream();
        scene_save::save_stream(path, &stream).map_err(|error| ProjectSettingsError::Yaml {
            error: YamlError::Io {
                path: path.to_path_buf(),
                message: error.to_string(),
            },
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProjectSettingsError {
    MissingDocument(&'static str),
    InvalidValue(&'static str),
    Yaml {
        error: YamlError,
    },
    MalformedFile {
        path: PathBuf,
        error: Box<ProjectSettingsError>,
    },
}

impl fmt::Display for ProjectSettingsError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ProjectSettingsError::MissingDocument(document) => {
                write!(formatter, "stream contains no {document} document")
            }
            ProjectSettingsError::InvalidValue(document) => {
                write!(formatter, "invalid setting value in {document}")
            }
            ProjectSettingsError::Yaml { error } => write!(formatter, "{error}"),
            ProjectSettingsError::MalformedFile { path, error } => {
                write!(formatter, "{}: {}", path.display(), error)
            }
        }
    }
}

impl std::error::Error for ProjectSettingsError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            ProjectSettingsError::Yaml { error } => Some(error),
            ProjectSettingsError::MissingDocument(_) | ProjectSettingsError::InvalidValue(_) => {
                None
            }
            ProjectSettingsError::MalformedFile { error, .. } => Some(error.as_ref()),
        }
    }
}

impl From<YamlError> for ProjectSettingsError {
    fn from(error: YamlError) -> Self {
        ProjectSettingsError::Yaml { error }
    }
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
