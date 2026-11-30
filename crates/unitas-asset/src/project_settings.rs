mod families;
mod load;
mod manager;
mod physics;

pub use families::*;
pub use load::*;
pub use manager::*;
pub use physics::*;

use std::fmt;
use std::path::PathBuf;

use crate::unity_yaml::{Document, Header, Node, Stream, YamlError};

pub const DEFAULT_FIXED_TIMESTEP: f64 = 0.02;

pub const DEFAULT_GRAVITY: [f64; 3] = [0.0, -9.81, 0.0];

pub const DEFAULT_GRAVITY_2D: [f64; 2] = [0.0, -9.81];

pub const DEFAULT_PHYSICS2D_VELOCITY_ITERATIONS: u32 = 8;

pub const DEFAULT_PHYSICS2D_POSITION_ITERATIONS: u32 = 3;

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

pub(crate) fn default_single_doc_stream(
    class_id: u32,
    root_key: &str,
    entries: Vec<(String, Node)>,
) -> Stream {
    Stream {
        header: Some(Header {
            yaml_version: String::from("1.1"),
            tag_handle: Some(String::from("!u!")),
            tag_prefix: Some(String::from("tag:unity3d.com,2011:")),
        }),
        documents: vec![Document {
            class_id,
            file_id: 1,
            stripped: false,
            root: Node::Mapping(vec![(root_key.to_string(), Node::Mapping(entries))]),
        }],
    }
}

pub(crate) fn root_mapping_mut<'a>(
    stream: &'a mut Stream,
    root_key: &'static str,
) -> Result<&'a mut Vec<(String, Node)>, ProjectSettingsError> {
    let doc = stream
        .documents
        .iter_mut()
        .filter(|document| !document.stripped)
        .find(|document| document.root.get(root_key).is_some())
        .ok_or(ProjectSettingsError::MissingDocument(root_key))?;
    if let Node::Mapping(root_entries) = &mut doc.root {
        if let Some((_, Node::Mapping(entries))) =
            root_entries.iter_mut().find(|(k, _)| k == root_key)
        {
            return Ok(entries);
        }
    }
    Err(ProjectSettingsError::MissingDocument(root_key))
}

pub(crate) fn package_manager_mapping_mut(
    stream: &mut Stream,
) -> Result<&mut Vec<(String, Node)>, ProjectSettingsError> {
    let doc = stream
        .documents
        .iter_mut()
        .filter(|document| !document.stripped)
        .find(|document| {
            document.root.get("PackageManagerSettings").is_some()
                || document.root.get("m_EnablePreReleasePackages").is_some()
                || document.root.get("enablePreReleasePackages").is_some()
                || document.root.get("m_ScopedRegistries").is_some()
                || document.root.get("scopedRegistries").is_some()
        })
        .ok_or(ProjectSettingsError::MissingDocument(
            "PackageManagerSettings",
        ))?;
    if let Node::Mapping(root_entries) = &mut doc.root {
        let pos = root_entries
            .iter()
            .position(|(k, v)| k == "PackageManagerSettings" && matches!(v, Node::Mapping(_)));
        return match pos {
            Some(index) => match &mut root_entries[index].1 {
                Node::Mapping(entries) => Ok(entries),
                _ => Err(ProjectSettingsError::MissingDocument(
                    "PackageManagerSettings",
                )),
            },
            None => Ok(root_entries),
        };
    }
    Err(ProjectSettingsError::MissingDocument(
        "PackageManagerSettings",
    ))
}

pub(crate) fn set_mapping_scalar(entries: &mut Vec<(String, Node)>, key: &str, value: &str) {
    set_mapping_node(entries, key, Node::Scalar(value.to_string()));
}

pub(crate) fn set_mapping_node(entries: &mut Vec<(String, Node)>, key: &str, value: Node) {
    if let Some((_, existing)) = entries.iter_mut().find(|(entry_key, _)| entry_key == key) {
        *existing = value;
    } else {
        entries.push((key.to_string(), value));
    }
}

pub(crate) fn format_float_scalar(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{}", value as i64)
    } else {
        format!("{value}")
    }
}

pub(crate) fn parse_optional_non_empty_string(node: &Node, key: &str) -> Option<String> {
    node.get(key)
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
}

pub(crate) fn parse_optional_string(node: &Node, key: &str) -> String {
    match node.get(key).and_then(Node::as_str) {
        Some(value) => value.to_string(),
        None => String::new(),
    }
}

pub(crate) fn parse_optional_f64(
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

pub(crate) fn parse_optional_i64(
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

pub(crate) fn parse_optional_u32(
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

pub(crate) fn parse_optional_u32_alias(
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

pub(crate) fn parse_optional_bool(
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

pub(crate) fn parse_optional_bool_alias(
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

pub(crate) fn parse_bool_node(
    node: &Node,
    document: &'static str,
) -> Result<bool, ProjectSettingsError> {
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

pub(crate) fn parse_string_sequence(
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

pub(crate) fn parse_finite_f64(node: &Node, key: &str) -> Option<f64> {
    node.get(key)
        .and_then(Node::as_f64)
        .filter(|value| value.is_finite())
}
