use std::collections::BTreeMap;
use std::fmt;

use crate::unity_yaml::{self, Document, Node, Stream, YamlError};

const MIXER_CONTROLLER: &str = "AudioMixerController";
const GROUP_CONTROLLER: &str = "AudioMixerGroupController";
const SNAPSHOT_CONTROLLER: &str = "AudioMixerSnapshotController";
const EFFECT_CONTROLLER: &str = "AudioMixerEffectController";

const DEFAULT_VOLUME: f32 = 1.0;
const DEFAULT_PITCH: f32 = 1.0;
const DEFAULT_TRANSITION_SECONDS: f32 = 0.0;

const OVERRIDE_CONTAINERS: [&str; 4] = [
    "m_GroupOverrides",
    "m_SnapshotOverrides",
    "m_Overrides",
    "m_Groups",
];

/// The mixer effect kinds an authored AudioMixer asset can name.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MixerEffectAsset {
    Distortion {
        level: f32,
    },
    Chorus {
        delay_ms: f32,
        depth: f32,
        rate_hz: f32,
        feedback: f32,
        dry_level: f32,
        wet_level: f32,
    },
    Reverb {
        room_size: f32,
        damping: f32,
        wet_level: f32,
        dry_level: f32,
    },
    LowPass {
        cutoff_hz: f32,
        resonance_q: f32,
    },
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerGroupAsset {
    pub name: String,
    pub parent: Option<String>,
    pub volume: f32,
    pub pitch: f32,
    pub lowpass_cutoff_hz: Option<f32>,
    /// The group effect chain, in the order the asset binds it.
    pub effects: Vec<MixerEffectAsset>,
    /// The authored effect kinds this importer cannot represent.
    pub unsupported_effects: Vec<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerSnapshotEntryAsset {
    pub group: String,
    pub volume: Option<f32>,
    pub pitch: Option<f32>,
    pub lowpass_cutoff_hz: Option<f32>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerSnapshotAsset {
    pub name: String,
    pub transition_seconds: f32,
    pub entries: Vec<MixerSnapshotEntryAsset>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MixerExposedParameterAsset {
    Volume,
    Pitch,
    LowpassCutoff,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerExposedParamAsset {
    pub name: String,
    pub group: String,
    pub parameter: MixerExposedParameterAsset,
}

#[derive(Clone, Debug, PartialEq)]
pub struct MixerAsset {
    pub groups: Vec<MixerGroupAsset>,
    pub snapshots: Vec<MixerSnapshotAsset>,
    pub exposed: Vec<MixerExposedParamAsset>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum MixerImportError {
    Yaml { error: YamlError },
    InvalidNumber { field: String, value: String },
}

impl fmt::Display for MixerImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            MixerImportError::Yaml { error } => write!(formatter, "invalid mixer YAML: {error}"),
            MixerImportError::InvalidNumber { field, value } => {
                write!(
                    formatter,
                    "invalid mixer number '{value}' for field '{field}'"
                )
            }
        }
    }
}

impl std::error::Error for MixerImportError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            MixerImportError::Yaml { error } => Some(error),
            MixerImportError::InvalidNumber { .. } => None,
        }
    }
}

impl From<YamlError> for MixerImportError {
    fn from(error: YamlError) -> Self {
        MixerImportError::Yaml { error }
    }
}

pub fn parse_mixer(text: &str) -> Result<MixerAsset, MixerImportError> {
    let stream = unity_yaml::parse(text)?;
    let group_names = group_names_by_id(&stream);
    let effects = effect_bindings_by_id(&stream)?;
    let exposed = exposed_parameters(&stream)?;
    Ok(MixerAsset {
        groups: mixer_groups(&stream, &group_names, &effects)?,
        snapshots: mixer_snapshots(&stream, &exposed)?,
        exposed,
    })
}

/// One authored effect controller, resolved by the file id a group binds it with.
struct EffectBinding {
    kind: String,
    enabled: bool,
    effect: Option<MixerEffectAsset>,
}

fn document_body<'a>(document: &'a Document, type_name: &str) -> Option<&'a Node> {
    if document.stripped {
        return None;
    }
    document.root.get(type_name)
}

fn group_names_by_id(stream: &Stream) -> BTreeMap<i64, String> {
    let mut names = BTreeMap::new();
    for document in &stream.documents {
        let Some(body) = document_body(document, GROUP_CONTROLLER) else {
            continue;
        };
        let Some(name) = scalar_text(body.get("m_Name")) else {
            continue;
        };
        names.insert(document.file_id, name);
    }
    names
}

fn mixer_groups(
    stream: &Stream,
    names: &BTreeMap<i64, String>,
    effects: &BTreeMap<i64, EffectBinding>,
) -> Result<Vec<MixerGroupAsset>, MixerImportError> {
    let mut groups = Vec::new();
    for document in &stream.documents {
        let Some(body) = document_body(document, GROUP_CONTROLLER) else {
            continue;
        };
        let Some(name) = scalar_text(body.get("m_Name")) else {
            continue;
        };
        let volume = optional_number(body, "m_Volume")?.unwrap_or(DEFAULT_VOLUME);
        let pitch = optional_number(body, "m_Pitch")?.unwrap_or(DEFAULT_PITCH);
        let lowpass = first_number(body, &["m_Lowpass", "m_LowpassCutoff"])?;
        let (chain, unsupported) = group_effects(body, effects)?;
        groups.push(MixerGroupAsset {
            name,
            parent: parent_group(body, names),
            volume,
            pitch,
            lowpass_cutoff_hz: lowpass,
            effects: chain,
            unsupported_effects: unsupported,
        });
    }
    Ok(groups)
}

fn effect_bindings_by_id(
    stream: &Stream,
) -> Result<BTreeMap<i64, EffectBinding>, MixerImportError> {
    let mut bindings = BTreeMap::new();
    for document in &stream.documents {
        let Some(body) = document_body(document, EFFECT_CONTROLLER) else {
            continue;
        };
        let kind = scalar_text(body.get("m_EffectType"))
            .or_else(|| scalar_text(body.get("m_EffectName")))
            .unwrap_or_default();
        let enabled = optional_number(body, "m_Enabled")?.unwrap_or(1.0) != 0.0;
        let effect = effect_asset(body, &kind)?;
        bindings.insert(
            document.file_id,
            EffectBinding {
                kind,
                enabled,
                effect,
            },
        );
    }
    Ok(bindings)
}

/// The chain a group binds, plus the authored kinds this importer cannot represent.
fn group_effects(
    body: &Node,
    effects: &BTreeMap<i64, EffectBinding>,
) -> Result<(Vec<MixerEffectAsset>, Vec<String>), MixerImportError> {
    let mut chain = Vec::new();
    let mut unsupported = Vec::new();
    let Some(Node::Sequence(items)) = body.get("m_Effects") else {
        return Ok((chain, unsupported));
    };
    for item in items {
        let Some(file_id) = effect_file_id(item) else {
            continue;
        };
        let Some(binding) = effects.get(&file_id) else {
            continue;
        };
        if !binding.enabled {
            continue;
        }
        match binding.effect {
            Some(effect) => chain.push(effect),
            None => unsupported.push(binding.kind.clone()),
        }
    }
    Ok((chain, unsupported))
}

fn effect_file_id(node: &Node) -> Option<i64> {
    match node {
        Node::Scalar(text) => text.trim().parse::<i64>().ok(),
        Node::Mapping(entries) => entries
            .iter()
            .find(|(key, _)| key == "fileID")
            .and_then(|(_, value)| value.as_i64()),
        Node::Sequence(_) => None,
    }
}

/// `None` marks an authored effect kind this importer cannot represent.
fn effect_asset(body: &Node, kind: &str) -> Result<Option<MixerEffectAsset>, MixerImportError> {
    match kind.trim().to_ascii_lowercase().as_str() {
        "distortion" => Ok(Some(MixerEffectAsset::Distortion {
            level: optional_number(body, "m_DistortionLevel")?.unwrap_or(0.0),
        })),
        "chorus" => Ok(Some(MixerEffectAsset::Chorus {
            delay_ms: optional_number(body, "m_ChorusDelay")?.unwrap_or(20.0),
            depth: optional_number(body, "m_ChorusDepth")?.unwrap_or(0.5),
            rate_hz: optional_number(body, "m_ChorusRate")?.unwrap_or(0.6),
            feedback: optional_number(body, "m_ChorusFeedback")?.unwrap_or(0.0),
            dry_level: optional_number(body, "m_ChorusDryLevel")?.unwrap_or(0.5),
            wet_level: optional_number(body, "m_ChorusWetLevel")?.unwrap_or(0.5),
        })),
        "reverb" => Ok(Some(MixerEffectAsset::Reverb {
            room_size: optional_number(body, "m_RoomSize")?.unwrap_or(0.7),
            damping: optional_number(body, "m_Damping")?.unwrap_or(0.4),
            wet_level: optional_number(body, "m_WetLevel")?.unwrap_or(0.6),
            dry_level: optional_number(body, "m_DryLevel")?.unwrap_or(0.7),
        })),
        "lowpass" | "low pass" => Ok(Some(MixerEffectAsset::LowPass {
            cutoff_hz: first_number(body, &["m_Lowpass", "m_LowpassCutoff"])?.unwrap_or(22000.0),
            resonance_q: optional_number(body, "m_ResonanceQ")?.unwrap_or(1.0),
        })),
        _ => Ok(None),
    }
}

fn parent_group(body: &Node, names: &BTreeMap<i64, String>) -> Option<String> {
    let node = body
        .get("m_ParentGroup")
        .or_else(|| body.get("m_ParentGroupID"))?;
    match node {
        Node::Scalar(text) => {
            let trimmed = text.trim();
            if trimmed.is_empty() {
                return None;
            }
            match trimmed.parse::<i64>() {
                Ok(file_id) => names.get(&file_id).cloned(),
                Err(_) => Some(trimmed.to_string()),
            }
        }
        Node::Mapping(entries) => {
            let file_id = entries
                .iter()
                .find(|(key, _)| key == "fileID")
                .and_then(|(_, value)| value.as_i64())?;
            names.get(&file_id).cloned()
        }
        Node::Sequence(_) => None,
    }
}

fn mixer_snapshots(
    stream: &Stream,
    exposed: &[MixerExposedParamAsset],
) -> Result<Vec<MixerSnapshotAsset>, MixerImportError> {
    let mut snapshots = Vec::new();
    for document in &stream.documents {
        let Some(body) = document_body(document, SNAPSHOT_CONTROLLER) else {
            continue;
        };
        let Some(name) = scalar_text(body.get("m_Name")) else {
            continue;
        };
        let transition = first_number(body, &["m_TransitionSeconds", "m_Transition"])?
            .unwrap_or(DEFAULT_TRANSITION_SECONDS);
        let mut entries = override_entries(body)?;
        entries.extend(flat_entries(body, exposed)?);
        snapshots.push(MixerSnapshotAsset {
            name,
            transition_seconds: transition,
            entries,
        });
    }
    Ok(snapshots)
}

fn override_entries(body: &Node) -> Result<Vec<MixerSnapshotEntryAsset>, MixerImportError> {
    let Some(container) = OVERRIDE_CONTAINERS.iter().find_map(|key| body.get(key)) else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    match container {
        Node::Sequence(items) => {
            for item in items {
                if let Some(entry) = override_entry(item, None)? {
                    entries.push(entry);
                }
            }
        }
        Node::Mapping(pairs) => {
            for (group, value) in pairs {
                if let Some(entry) = override_entry(value, Some(group))? {
                    entries.push(entry);
                }
            }
        }
        Node::Scalar(_) => {}
    }
    Ok(entries)
}

fn override_entry(
    node: &Node,
    group: Option<&str>,
) -> Result<Option<MixerSnapshotEntryAsset>, MixerImportError> {
    let group = match group {
        Some(name) => name.to_string(),
        None => match group_name(node) {
            Some(name) => name,
            None => return Ok(None),
        },
    };
    let volume = optional_number(node, "m_Volume")?;
    let pitch = optional_number(node, "m_Pitch")?;
    let lowpass = first_number(node, &["m_Lowpass", "m_LowpassCutoff"])?;
    Ok(Some(MixerSnapshotEntryAsset {
        group,
        volume,
        pitch,
        lowpass_cutoff_hz: lowpass,
    }))
}

fn group_name(node: &Node) -> Option<String> {
    ["m_Group", "m_GroupName", "m_Name"]
        .iter()
        .find_map(|key| scalar_text(node.get(key)))
}

fn flat_entries(
    body: &Node,
    exposed: &[MixerExposedParamAsset],
) -> Result<Vec<MixerSnapshotEntryAsset>, MixerImportError> {
    let Some(container) = body.get("m_SnapshotFloatValues") else {
        return Ok(Vec::new());
    };
    let Node::Mapping(pairs) = container else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for (name, value) in pairs {
        let number = number_of(value, "m_SnapshotFloatValues")?;
        entries.push(flat_entry(name, number, exposed));
    }
    Ok(entries)
}

fn flat_entry(
    name: &str,
    number: f32,
    exposed: &[MixerExposedParamAsset],
) -> MixerSnapshotEntryAsset {
    let mut entry = MixerSnapshotEntryAsset {
        group: name.to_string(),
        volume: Some(number),
        pitch: None,
        lowpass_cutoff_hz: None,
    };
    let Some(parameter) = exposed.iter().find(|parameter| parameter.name == name) else {
        return entry;
    };
    entry.group = parameter.group.clone();
    entry.volume = None;
    match parameter.parameter {
        MixerExposedParameterAsset::Volume => entry.volume = Some(number),
        MixerExposedParameterAsset::Pitch => entry.pitch = Some(number),
        MixerExposedParameterAsset::LowpassCutoff => entry.lowpass_cutoff_hz = Some(number),
    }
    entry
}

fn exposed_parameters(stream: &Stream) -> Result<Vec<MixerExposedParamAsset>, MixerImportError> {
    let mut exposed = Vec::new();
    for document in &stream.documents {
        let Some(body) = document_body(document, MIXER_CONTROLLER) else {
            continue;
        };
        let Some(container) = body.get("m_ExposedParameters") else {
            continue;
        };
        match container {
            Node::Sequence(items) => {
                for item in items {
                    if let Some(parameter) = exposed_parameter(item, None)? {
                        exposed.push(parameter);
                    }
                }
            }
            Node::Mapping(pairs) => {
                for (name, value) in pairs {
                    if let Some(parameter) = exposed_parameter(value, Some(name))? {
                        exposed.push(parameter);
                    }
                }
            }
            Node::Scalar(_) => {}
        }
    }
    Ok(exposed)
}

fn exposed_parameter(
    node: &Node,
    name: Option<&str>,
) -> Result<Option<MixerExposedParamAsset>, MixerImportError> {
    let name = match name {
        Some(name) => name.to_string(),
        None => match scalar_text(node.get("m_Name")).or_else(|| scalar_text(node.get("name"))) {
            Some(name) => name,
            None => return Ok(None),
        },
    };
    let group = match ["m_Group", "m_GroupName", "group"]
        .iter()
        .find_map(|key| scalar_text(node.get(key)))
    {
        Some(group) => group,
        None => return Ok(None),
    };
    let parameter = exposed_parameter_kind(node)?;
    Ok(Some(MixerExposedParamAsset {
        name,
        group,
        parameter,
    }))
}

fn exposed_parameter_kind(node: &Node) -> Result<MixerExposedParameterAsset, MixerImportError> {
    if let Some(value) = node.get("value").or_else(|| node.get("m_Value")) {
        number_of(value, "value")?;
    }
    if let Some(name) =
        scalar_text(node.get("m_Parameter")).or_else(|| scalar_text(node.get("parameter")))
    {
        return Ok(parameter_kind(&name));
    }
    if let Some(value) = node.get("m_Volume").or_else(|| node.get("volume")) {
        number_of(value, "m_Volume")?;
        return Ok(MixerExposedParameterAsset::Volume);
    }
    if let Some(value) = node.get("m_Pitch").or_else(|| node.get("pitch")) {
        number_of(value, "m_Pitch")?;
        return Ok(MixerExposedParameterAsset::Pitch);
    }
    let lowpass = node
        .get("m_Lowpass")
        .or_else(|| node.get("m_LowpassCutoff"))
        .or_else(|| node.get("lowpass"));
    if let Some(value) = lowpass {
        number_of(value, "m_Lowpass")?;
        return Ok(MixerExposedParameterAsset::LowpassCutoff);
    }
    Ok(MixerExposedParameterAsset::Volume)
}

fn parameter_kind(name: &str) -> MixerExposedParameterAsset {
    match name.trim().to_ascii_lowercase().as_str() {
        "pitch" => MixerExposedParameterAsset::Pitch,
        "lowpass" | "lowpasscutoff" => MixerExposedParameterAsset::LowpassCutoff,
        _ => MixerExposedParameterAsset::Volume,
    }
}

fn optional_number(node: &Node, field: &str) -> Result<Option<f32>, MixerImportError> {
    match node.get(field) {
        Some(value) => Ok(Some(number_of(value, field)?)),
        None => Ok(None),
    }
}

fn first_number(node: &Node, fields: &[&str]) -> Result<Option<f32>, MixerImportError> {
    for field in fields {
        if let Some(value) = optional_number(node, field)? {
            return Ok(Some(value));
        }
    }
    Ok(None)
}

fn number_of(node: &Node, field: &str) -> Result<f32, MixerImportError> {
    float_scalar(node).ok_or_else(|| MixerImportError::InvalidNumber {
        field: field.to_string(),
        value: describe(node),
    })
}

fn float_scalar(node: &Node) -> Option<f32> {
    match node {
        Node::Scalar(text) => text.trim().parse::<f32>().ok(),
        Node::Mapping(entries) => entries
            .iter()
            .find(|(key, _)| key == "float")
            .and_then(|(_, value)| float_scalar(value)),
        Node::Sequence(_) => None,
    }
}

fn scalar_text(node: Option<&Node>) -> Option<String> {
    let text = node?.as_scalar()?.trim();
    if text.is_empty() {
        None
    } else {
        Some(text.to_string())
    }
}

fn describe(node: &Node) -> String {
    match node {
        Node::Scalar(text) => text.clone(),
        Node::Mapping(_) => "mapping".to_string(),
        Node::Sequence(_) => "sequence".to_string(),
    }
}

#[cfg(test)]
#[path = "mixer_import_tests.rs"]
mod tests;
