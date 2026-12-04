//! Unity post-processing volume import.
//!
//! Unity authors post-processing as three things: a `VolumeProfile` asset
//! that lists override objects, a `Volume`/`PostProcessVolume` scene
//! component that binds a profile to a place in the world, and a
//! `PostProcessLayer` camera component that binds a profile to a camera.
//! All three parse from Unity's on-disk YAML into typed records here.
//!
//! An override whose field schema this importer does not know is never
//! dropped: it is kept as [`VolumeOverride::Unknown`] and reported as a
//! diagnostic that names both the profile and the override.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;

use serde::{Deserialize, Serialize};
use unitas_core::{EntityId, SceneGraph};

use crate::meta::GuidIndex;
use crate::unity_yaml::{self, Node, Stream};

const GAME_OBJECT_CLASS: u32 = 1;
const MONO_BEHAVIOUR_CLASS: u32 = 114;
const PREFAB_INSTANCE_CLASS: u32 = 1001;

/// The keys a profile or a component holds its profile reference under.
const PROFILE_REFERENCE_KEYS: [&str; 5] = [
    "m_Profile",
    "m_SharedProfile",
    "m_ProfileRef",
    "profile",
    "sharedProfile",
];
/// The keys a component holds its blend weight under.
const WEIGHT_KEYS: [&str; 2] = ["weight", "m_Weight"];
/// The keys a component holds its priority under.
const PRIORITY_KEYS: [&str; 2] = ["m_Priority", "priority"];
/// The keys a component holds its global flag under.
const IS_GLOBAL_KEYS: [&str; 2] = ["m_IsGlobal", "isGlobal"];
/// The keys a component holds its blend distance (or radius) under.
const BLEND_DISTANCE_KEYS: [&str; 4] = [
    "blendDistance",
    "m_BlendDistance",
    "blendRadius",
    "m_BlendRadius",
];
/// The keys a profile holds its inline overrides under.
const PROFILE_OVERRIDE_KEYS: [&str; 3] = ["m_ScriptableObjectData", "m_Components", "m_Overrides"];
/// The Unity bookkeeping keys an override body carries besides its own
/// fields.
const UNITY_FIELD_KEYS: [&str; 16] = [
    "m_ObjectHideFlags",
    "m_CorrespondingSourceObject",
    "m_PrefabInstance",
    "m_PrefabAsset",
    "m_GameObject",
    "m_Enabled",
    "m_EditorHideFlags",
    "m_Script",
    "m_Name",
    "m_EditorClassIdentifier",
    "m_Active",
    "active",
    "m_OverrideState",
    "overrideState",
    "first",
    "second",
];
/// The fields a color adjustments override carries.
const COLOR_ADJUSTMENT_KEYS: [&str; 11] = [
    "postExposure",
    "contrast",
    "colorFilter",
    "colorTemperature",
    "colorTint",
    "lift",
    "gamma",
    "gain",
    "shadows",
    "midtones",
    "highlights",
];

/// The kind of authored post-processing component.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum VolumeComponentKind {
    /// Unity's `Volume` component: the authored spelling carries `m_Weight`,
    /// `m_BlendDistance` and `m_ShareProfile`.
    Volume,
    /// The post-processing v2 `PostProcessVolume` component: the authored
    /// spelling carries `weight` and `blendDistance`.
    PostProcessVolume,
    /// The post-processing v2 `PostProcessLayer` camera component.
    PostProcessLayer,
}

/// One typed override of a volume profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum VolumeOverride {
    /// `mode` (int): 0 none, 1 neutral, 2 ACES.
    Tonemapping {
        /// The authored tonemapping mode code.
        mode: u32,
    },
    /// `intensity` (float), `threshold` (float).
    Bloom {
        /// The bloom intensity.
        intensity: f32,
        /// The bloom threshold.
        threshold: f32,
    },
    /// `postExposure`, `contrast`, `colorFilter` (RGBA), `colorTemperature`,
    /// `colorTint` (floats) and `lift`, `gamma`, `gain` (RGB).
    ColorAdjustments {
        /// The post exposure.
        post_exposure: f32,
        /// The contrast.
        contrast: f32,
        /// The color filter, red first.
        color_filter: [f32; 4],
        /// The color temperature.
        color_temperature: f32,
        /// The color tint.
        color_tint: f32,
        /// The lift, red first.
        lift: [f32; 3],
        /// The gamma, red first.
        gamma: [f32; 3],
        /// The gain, red first.
        gain: [f32; 3],
    },
    /// `intensity` (float), `smoothness` (float).
    Vignette {
        /// The vignette intensity.
        intensity: f32,
        /// The vignette smoothness.
        smoothness: f32,
    },
    /// An override whose field schema this importer does not know. The
    /// override is kept, never dropped.
    Unknown {
        /// The authored name of the override.
        name: String,
        /// The field names the override body carried.
        fields: Vec<String>,
    },
}

/// A named problem found while importing a volume.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VolumeDiagnostic {
    /// The profile the problem belongs to.
    pub profile_guid: String,
    /// The override the problem is about.
    pub override_name: String,
    /// The message, naming the profile and the override.
    pub message: String,
}

/// A volume component a scene authors, bound to the entity that owns it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedVolume {
    /// The entity that owns the component.
    pub entity: u64,
    /// The kind of component.
    pub kind: VolumeComponentKind,
    /// The profile the component references.
    pub profile_guid: Option<String>,
    /// Whether the volume applies to the whole camera.
    pub is_global: bool,
    /// The blend weight of the volume.
    pub weight: f32,
    /// The priority of the volume.
    pub priority: f32,
    /// The blend distance (or radius) of a local volume.
    pub blend_distance: f32,
    /// The antialiasing mode of a camera layer.
    pub antialiasing: Option<u8>,
    /// The rendering layer mask of a camera layer.
    pub rendering_layer_mask: Option<u32>,
}

/// One entry of the profile table: the typed overrides of a profile.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedVolumeProfile {
    /// The guid of the profile asset.
    pub guid: String,
    /// The typed overrides the profile carries.
    pub overrides: Vec<VolumeOverride>,
    /// The diagnostics the profile raised.
    pub diagnostics: Vec<VolumeDiagnostic>,
}

/// Everything a scene's post-processing volumes contribute.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct VolumeImport {
    /// The volume components the scene authors.
    pub components: Vec<CookedVolume>,
    /// The typed profiles the components reference.
    pub profiles: Vec<CookedVolumeProfile>,
}

/// Parse a `VolumeProfile` asset into typed overrides.
///
/// The overrides live either inline in the profile asset or in separate
/// assets the profile lists by guid; both are read, and an override whose
/// schema is unknown is kept and reported.
pub fn parse_volume_profile_stream(
    guid: &str,
    stream: &Stream,
    index: Option<&GuidIndex>,
) -> CookedVolumeProfile {
    let mut profile = CookedVolumeProfile {
        guid: guid.to_string(),
        overrides: Vec::new(),
        diagnostics: Vec::new(),
    };
    let Some(body) = profile_body(stream) else {
        return profile;
    };
    for (name, body) in override_bodies(body, stream, index) {
        let value = classify_override(&name, &body);
        if let VolumeOverride::Unknown {
            name: unknown,
            fields,
        } = &value
        {
            profile.diagnostics.push(VolumeDiagnostic {
                profile_guid: guid.to_string(),
                override_name: unknown.clone(),
                message: format!(
                    "volume profile {guid}: unknown override schema '{unknown}' (fields: {})",
                    fields.join(", ")
                ),
            });
        }
        profile.overrides.push(value);
    }
    profile
}

/// Parse a `VolumeProfile` asset file into typed overrides.
pub fn parse_volume_profile_file(
    guid: &str,
    path: &Path,
    index: Option<&GuidIndex>,
) -> CookedVolumeProfile {
    match unity_yaml::parse_file(path) {
        Ok(stream) => parse_volume_profile_stream(guid, &stream, index),
        Err(error) => CookedVolumeProfile {
            guid: guid.to_string(),
            overrides: Vec::new(),
            diagnostics: vec![VolumeDiagnostic {
                profile_guid: guid.to_string(),
                override_name: String::new(),
                message: format!(
                    "volume profile {guid}: the profile asset does not parse: {error}"
                ),
            }],
        },
    }
}

/// The volume components a scene authors, bound to the entities that own
/// them.
pub fn collect_scene_volumes(
    stream: &Stream,
    graph: &SceneGraph,
    layers: &BTreeMap<EntityId, u32>,
) -> Vec<CookedVolume> {
    let entities = game_object_entities(stream);
    let mut volumes = Vec::new();
    for document in &stream.documents {
        if document.class_id != MONO_BEHAVIOUR_CLASS || document.stripped {
            continue;
        }
        let Some(body) = document.root.get("MonoBehaviour") else {
            continue;
        };
        let Some(kind) = component_kind(body) else {
            continue;
        };
        let Some(game_object_file_id) = body
            .get("m_GameObject")
            .and_then(|node| node.get("fileID"))
            .and_then(Node::as_i64)
        else {
            continue;
        };
        let Some(entity) = resolve_entity(stream, graph, layers, &entities, game_object_file_id)
        else {
            continue;
        };
        volumes.push(CookedVolume {
            entity,
            kind,
            profile_guid: profile_reference(body),
            is_global: bool_field(body, &IS_GLOBAL_KEYS, false),
            weight: float_field(body, &WEIGHT_KEYS, 1.0),
            priority: float_field(body, &PRIORITY_KEYS, 0.0),
            blend_distance: float_field(body, &BLEND_DISTANCE_KEYS, 0.0),
            antialiasing: match kind {
                VolumeComponentKind::PostProcessLayer => body
                    .get("m_Antialiasing")
                    .and_then(Node::as_i64)
                    .and_then(|value| u8::try_from(value).ok()),
                _ => None,
            },
            rendering_layer_mask: match kind {
                VolumeComponentKind::PostProcessLayer => body
                    .get("m_RenderingLayerMask")
                    .and_then(Node::as_i64)
                    .and_then(|value| u32::try_from(value).ok()),
                _ => None,
            },
        });
    }
    volumes
}

/// The volume components a scene authors together with the typed profiles
/// they reference.
pub fn import_scene_volumes(
    stream: &Stream,
    index: Option<&GuidIndex>,
    graph: &SceneGraph,
    layers: &BTreeMap<EntityId, u32>,
) -> VolumeImport {
    let components = collect_scene_volumes(stream, graph, layers);
    let mut profiles = Vec::new();
    let guids: BTreeSet<String> = components
        .iter()
        .filter_map(|component| component.profile_guid.clone())
        .collect();
    for guid in guids {
        match index.and_then(|index| index.get(&guid)) {
            Some(path) => {
                let profile = parse_volume_profile_file(&guid, path, index);
                profiles.push(profile);
            }
            None => {
                profiles.push(CookedVolumeProfile {
                    guid: guid.clone(),
                    overrides: Vec::new(),
                    diagnostics: vec![VolumeDiagnostic {
                        profile_guid: guid.clone(),
                        override_name: String::new(),
                        message: format!(
                            "volume profile {guid}: the profile asset is not in the guid index"
                        ),
                    }],
                });
            }
        }
    }
    VolumeImport {
        components,
        profiles,
    }
}

/// The kind of volume component a scene document carries, if it carries one.
fn component_kind(body: &Node) -> Option<VolumeComponentKind> {
    if body.get("m_Antialiasing").is_some() || body.get("m_RenderingLayerMask").is_some() {
        return Some(VolumeComponentKind::PostProcessLayer);
    }
    if !PROFILE_REFERENCE_KEYS
        .iter()
        .any(|key| body.get(key).is_some())
    {
        return None;
    }
    let volume = body.get("m_IsGlobal").is_some()
        || body.get("m_ShareProfile").is_some()
        || body.get("m_Weight").is_some()
        || body.get("m_BlendDistance").is_some()
        || body.get("weight").is_some()
        || body.get("blendDistance").is_some()
        || body.get("m_Priority").is_some()
        || body.get("priority").is_some();
    if !volume {
        return None;
    }
    let unity_volume = body.get("m_Weight").is_some()
        || body.get("m_BlendDistance").is_some()
        || body.get("m_ShareProfile").is_some();
    if unity_volume {
        Some(VolumeComponentKind::Volume)
    } else {
        Some(VolumeComponentKind::PostProcessVolume)
    }
}

/// The guid of the profile a component references.
fn profile_reference(body: &Node) -> Option<String> {
    PROFILE_REFERENCE_KEYS
        .iter()
        .filter_map(|key| body.get(key))
        .find_map(reference_guid)
}

/// The guid of an asset reference.
fn reference_guid(node: &Node) -> Option<String> {
    node.get("guid")
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|guid| !guid.is_empty())
        .map(str::to_string)
}

/// The body of the profile document of an asset.
fn profile_body(stream: &Stream) -> Option<&Node> {
    stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| document.root.get("MonoBehaviour"))
}

/// The override bodies a profile carries, inline or referenced.
///
/// A profile lists its overrides in one of three ways: the override body
/// sits inline under `m_ScriptableObjectData` (with or without the
/// `second` wrapper), the profile lists other assets by guid under
/// `m_Assets`, or the profile lists sibling documents of the same asset
/// file, the way Unity serializes a `VolumeProfile` with sub-assets. The
/// last one names its documents by the file id of the document's anchor, so
/// a `- component: {fileID: 11400001}` entry resolves to the document
/// anchored at `&11400001`.
fn override_bodies(body: &Node, stream: &Stream, index: Option<&GuidIndex>) -> Vec<(String, Node)> {
    let mut overrides = Vec::new();
    for key in PROFILE_OVERRIDE_KEYS {
        let Some(entries) = body.get(key).and_then(Node::as_sequence) else {
            continue;
        };
        for entry in entries {
            let inline = entry.get("second").unwrap_or(entry);
            let override_body = match local_reference(inline) {
                Some(file_id) => sibling_body(stream, file_id).unwrap_or(inline),
                None => inline,
            };
            overrides.push((override_name(override_body), override_body.clone()));
        }
    }
    if let Some(entries) = body.get("m_Assets").and_then(Node::as_sequence) {
        for entry in entries {
            let Some(guid) = reference_guid(entry) else {
                continue;
            };
            let Some(path) = index.and_then(|index| index.get(&guid)) else {
                continue;
            };
            let Ok(stream) = unity_yaml::parse_file(path) else {
                continue;
            };
            let Some(override_body) = profile_body(&stream) else {
                continue;
            };
            overrides.push((override_name(override_body), override_body.clone()));
        }
    }
    overrides
}

/// The file id an entry names, when the entry points at a document of the
/// same file.
///
/// Unity serializes the anchor of a document and the file id a reference
/// carries as the same number, so a `- component: {fileID: 11400001}` entry
/// names the document anchored at `&11400001`. A reference that carries a
/// guid points at another file and is not a local one.
fn local_reference(entry: &Node) -> Option<i64> {
    let entries = entry.as_mapping()?;
    if entries.len() != 1 {
        return None;
    }
    let (key, value) = &entries[0];
    if UNITY_FIELD_KEYS.contains(&key.as_str()) {
        return None;
    }
    if value
        .get("guid")
        .and_then(Node::as_str)
        .is_some_and(|guid| !guid.trim().is_empty())
    {
        return None;
    }
    value.get("fileID").and_then(Node::as_i64)
}

/// The body of the document of the same file a reference names.
fn sibling_body(stream: &Stream, file_id: i64) -> Option<&Node> {
    stream
        .documents
        .iter()
        .find(|document| document.file_id == file_id && !document.stripped)
        .and_then(|document| document.root.get("MonoBehaviour"))
}

/// The authored name of an override body.
fn override_name(body: &Node) -> String {
    body.get("m_Name")
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or("override")
        .to_string()
}

/// Classify an override body by the fields it carries.
fn classify_override(name: &str, body: &Node) -> VolumeOverride {
    let fields = override_field_names(body);
    let has = |key: &str| fields.iter().any(|field| field == key);
    if has("mode") {
        return VolumeOverride::Tonemapping {
            mode: body
                .get("mode")
                .and_then(Node::as_i64)
                .and_then(|value| u32::try_from(value).ok())
                .unwrap_or(0),
        };
    }
    if COLOR_ADJUSTMENT_KEYS.iter().any(|key| has(key)) {
        return VolumeOverride::ColorAdjustments {
            post_exposure: float_field(body, &["postExposure"], 0.0),
            contrast: float_field(body, &["contrast"], 0.0),
            color_filter: color_field(body, &["colorFilter"], [1.0, 1.0, 1.0, 1.0]),
            color_temperature: float_field(body, &["colorTemperature"], 0.0),
            color_tint: float_field(body, &["colorTint"], 0.0),
            lift: vector_field(body, &["lift", "shadows"], [0.0; 3]),
            gamma: vector_field(body, &["gamma", "midtones"], [0.0; 3]),
            gain: vector_field(body, &["gain", "highlights"], [0.0; 3]),
        };
    }
    if has("threshold") {
        return VolumeOverride::Bloom {
            intensity: float_field(body, &["intensity"], 0.0),
            threshold: float_field(body, &["threshold"], 1.0),
        };
    }
    if has("smoothness") {
        return VolumeOverride::Vignette {
            intensity: float_field(body, &["intensity"], 0.0),
            smoothness: float_field(body, &["smoothness"], 0.0),
        };
    }
    VolumeOverride::Unknown {
        name: name.to_string(),
        fields,
    }
}

/// The field names an override body carries besides Unity's bookkeeping.
fn override_field_names(body: &Node) -> Vec<String> {
    let Some(entries) = body.as_mapping() else {
        return Vec::new();
    };
    let mut names: Vec<String> = entries
        .iter()
        .map(|(key, _)| key.clone())
        .filter(|key| !UNITY_FIELD_KEYS.contains(&key.as_str()))
        .collect();
    names.sort();
    names
}

/// The first float a body carries under one of the keys.
fn float_field(body: &Node, keys: &[&str], default: f32) -> f32 {
    for key in keys {
        let Some(value) = body.get(key).and_then(Node::as_f64) else {
            continue;
        };
        if value.is_finite() && value.abs() <= f64::from(f32::MAX) {
            return value as f32;
        }
    }
    default
}

/// The first flag a body carries under one of the keys.
fn bool_field(body: &Node, keys: &[&str], default: bool) -> bool {
    for key in keys {
        if let Some(value) = body.get(key).and_then(Node::as_i64) {
            return value != 0;
        }
    }
    default
}

/// The first color a body carries under one of the keys.
fn color_field(body: &Node, keys: &[&str], default: [f32; 4]) -> [f32; 4] {
    for key in keys {
        let Some(node) = body.get(key) else {
            continue;
        };
        if let Some(color) = color_value(node, default) {
            return color;
        }
    }
    default
}

/// The color a node carries, as red, green, blue and alpha.
fn color_value(node: &Node, default: [f32; 4]) -> Option<[f32; 4]> {
    let red = node.get("r").and_then(Node::as_f64)?;
    let green = node.get("g").and_then(Node::as_f64)?;
    let blue = node.get("b").and_then(Node::as_f64)?;
    let alpha = node
        .get("a")
        .and_then(Node::as_f64)
        .unwrap_or(f64::from(default[3]));
    Some([red as f32, green as f32, blue as f32, alpha as f32])
}

/// The first vector a body carries under one of the keys.
fn vector_field(body: &Node, keys: &[&str], default: [f32; 3]) -> [f32; 3] {
    for key in keys {
        let Some(node) = body.get(key) else {
            continue;
        };
        if let Some(vector) = vector_value(node) {
            return vector;
        }
    }
    default
}

/// The vector a node carries, as red, green and blue.
fn vector_value(node: &Node) -> Option<[f32; 3]> {
    let red = node
        .get("x")
        .or_else(|| node.get("r"))
        .and_then(Node::as_f64)?;
    let green = node
        .get("y")
        .or_else(|| node.get("g"))
        .and_then(Node::as_f64)?;
    let blue = node
        .get("z")
        .or_else(|| node.get("b"))
        .and_then(Node::as_f64)?;
    Some([red as f32, green as f32, blue as f32])
}

/// The entity every plain game object document owns.
///
/// The scene assembler numbers the entities in the order the game object
/// documents appear in the stream, so the same order reproduces the mapping
/// here; the game objects a prefab instance owns are skipped, exactly as the
/// assembler skips them.
fn game_object_entities(stream: &Stream) -> HashMap<i64, u64> {
    let owned = prefab_owned_game_objects(stream);
    let mut entities = HashMap::new();
    let mut next = 0u64;
    for document in &stream.documents {
        if document.class_id != GAME_OBJECT_CLASS || document.stripped {
            continue;
        }
        if owned.contains(&document.file_id) {
            continue;
        }
        entities.insert(document.file_id, next);
        next += 1;
    }
    entities
}

/// The game objects a prefab instance owns.
fn prefab_owned_game_objects(stream: &Stream) -> HashSet<i64> {
    let instances: HashSet<i64> = stream
        .documents
        .iter()
        .filter(|document| document.class_id == PREFAB_INSTANCE_CLASS && !document.stripped)
        .map(|document| document.file_id)
        .collect();
    let mut owned = HashSet::new();
    for document in &stream.documents {
        if document.class_id != GAME_OBJECT_CLASS || document.stripped {
            continue;
        }
        let instance = document
            .root
            .get("GameObject")
            .and_then(|body| body.get("m_PrefabInstance"))
            .and_then(|node| node.get("fileID"))
            .and_then(Node::as_i64)
            .unwrap_or(0);
        if instances.contains(&instance) {
            owned.insert(document.file_id);
        }
    }
    for document in &stream.documents {
        if document.class_id != PREFAB_INSTANCE_CLASS || document.stripped {
            continue;
        }
        let Some(added) = document
            .root
            .get("PrefabInstance")
            .and_then(|body| body.get("m_Modification"))
            .and_then(|modification| modification.get("m_AddedGameObjects"))
            .and_then(Node::as_sequence)
        else {
            continue;
        };
        for item in added {
            if let Some(file_id) = item
                .get("addedObject")
                .and_then(|node| node.get("fileID"))
                .and_then(Node::as_i64)
            {
                owned.insert(file_id);
            }
        }
    }
    owned
}

/// The entity a game object document owns.
///
/// The numbered mapping is checked against the name the graph knows, and a
/// mapping the graph disagrees with falls back to the one entity that
/// carries the game object's name and layer.
fn resolve_entity(
    stream: &Stream,
    graph: &SceneGraph,
    layers: &BTreeMap<EntityId, u32>,
    entities: &HashMap<i64, u64>,
    game_object_file_id: i64,
) -> Option<u64> {
    let name = game_object_name(stream, game_object_file_id);
    let layer = game_object_layer(stream, game_object_file_id);
    if let Some(entity) = entities.get(&game_object_file_id) {
        let known = graph
            .entity(EntityId::new(*entity))
            .map(|entity| entity.name.clone());
        if known.is_some() && known == name {
            return Some(*entity);
        }
    }
    let mut matches = graph
        .breadth_first_order()
        .into_iter()
        .filter(|entity| {
            graph
                .entity(*entity)
                .map(|entity| Some(entity.name.clone()) == name)
                .unwrap_or(false)
                && layer
                    .map(|layer| layers.get(entity) == Some(&layer))
                    .unwrap_or(true)
        })
        .collect::<Vec<_>>();
    if matches.len() == 1 {
        return Some(matches.remove(0).as_u64());
    }
    None
}

/// The name a game object document carries.
fn game_object_name(stream: &Stream, file_id: i64) -> Option<String> {
    stream
        .documents
        .iter()
        .find(|document| document.class_id == GAME_OBJECT_CLASS && document.file_id == file_id)
        .and_then(|document| document.root.get("GameObject"))
        .and_then(|body| body.get("m_Name"))
        .and_then(Node::as_str)
        .map(str::to_string)
}

/// The layer a game object document carries.
fn game_object_layer(stream: &Stream, file_id: i64) -> Option<u32> {
    stream
        .documents
        .iter()
        .find(|document| document.class_id == GAME_OBJECT_CLASS && document.file_id == file_id)
        .and_then(|document| document.root.get("GameObject"))
        .and_then(|body| body.get("m_Layer"))
        .and_then(Node::as_i64)
        .and_then(|layer| u32::try_from(layer).ok())
}
