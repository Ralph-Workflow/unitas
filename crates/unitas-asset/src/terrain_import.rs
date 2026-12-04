use std::fmt;
use std::fs;
use std::path::Path;

use crate::meta::GuidIndex;
use crate::unity_yaml::{self, Document, Node, Stream, YamlError};

pub const TERRAIN_DATA_CLASS_ID: u32 = 156;
pub const DEFAULT_TERRAIN_RESOLUTION: usize = 33;
pub const DEFAULT_TERRAIN_SIZE: [f64; 3] = [1000.0, 600.0, 1000.0];
pub const DEFAULT_TREE_BEND_FACTOR: f64 = 0.0;
pub const DEFAULT_TREE_WIDTH_SCALE: f64 = 1.0;
pub const DEFAULT_TREE_HEIGHT_SCALE: f64 = 1.0;
pub const DEFAULT_TREE_ROTATION: f64 = 0.0;
pub const DEFAULT_TREE_COLOR: [f64; 4] = [1.0, 1.0, 1.0, 1.0];
pub const DEFAULT_DETAIL_DENSITY: f64 = 1.0;
pub const DEFAULT_DETAIL_MIN_WIDTH: f64 = 1.0;
pub const DEFAULT_DETAIL_MAX_WIDTH: f64 = 2.0;
pub const DEFAULT_DETAIL_MIN_HEIGHT: f64 = 1.0;
pub const DEFAULT_DETAIL_MAX_HEIGHT: f64 = 2.0;
pub const DEFAULT_DETAIL_NOISE_SPREAD: f64 = 0.1;
pub const DEFAULT_DETAIL_HEALTHY_COLOR: [f64; 4] = [67.0 / 255.0, 249.0 / 255.0, 42.0 / 255.0, 1.0];
pub const DEFAULT_DETAIL_DRY_COLOR: [f64; 4] = [205.0 / 255.0, 188.0 / 255.0, 26.0 / 255.0, 1.0];
pub const DEFAULT_DETAIL_RENDER_MODE: i32 = 2;
const UNITY_HEIGHTMAP_MAX_I16: f64 = 32766.0;

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportedTerrainLayer {
    pub name: String,
    pub layer_guid: Option<String>,
    pub diffuse_texture_guid: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Default)]
pub struct ImportedTreePrototype {
    pub prefab_guid: Option<String>,
    pub bend_factor: f64,
    pub has_collider: Option<bool>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedTreeInstance {
    pub prototype_index: usize,
    pub position: [f64; 3],
    pub width_scale: f64,
    pub height_scale: f64,
    pub rotation: f64,
    pub color: [f64; 4],
}

impl Default for ImportedTreeInstance {
    fn default() -> Self {
        Self {
            prototype_index: 0,
            position: [0.0, 0.0, 0.0],
            width_scale: DEFAULT_TREE_WIDTH_SCALE,
            height_scale: DEFAULT_TREE_HEIGHT_SCALE,
            rotation: DEFAULT_TREE_ROTATION,
            color: DEFAULT_TREE_COLOR,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedDetailPrototype {
    pub prototype_guid: Option<String>,
    pub prototype_texture_guid: Option<String>,
    pub density: f64,
    pub min_width: f64,
    pub max_width: f64,
    pub min_height: f64,
    pub max_height: f64,
    pub noise_spread: f64,
    pub healthy_color: [f64; 4],
    pub dry_color: [f64; 4],
    pub render_mode: i32,
    pub use_prototype_mesh: bool,
}

impl Default for ImportedDetailPrototype {
    fn default() -> Self {
        Self {
            prototype_guid: None,
            prototype_texture_guid: None,
            density: DEFAULT_DETAIL_DENSITY,
            min_width: DEFAULT_DETAIL_MIN_WIDTH,
            max_width: DEFAULT_DETAIL_MAX_WIDTH,
            min_height: DEFAULT_DETAIL_MIN_HEIGHT,
            max_height: DEFAULT_DETAIL_MAX_HEIGHT,
            noise_spread: DEFAULT_DETAIL_NOISE_SPREAD,
            healthy_color: DEFAULT_DETAIL_HEALTHY_COLOR,
            dry_color: DEFAULT_DETAIL_DRY_COLOR,
            render_mode: DEFAULT_DETAIL_RENDER_MODE,
            use_prototype_mesh: false,
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedDetailPatch {
    pub center: [f64; 3],
    pub extent: [f64; 3],
    pub layer_indices: Vec<u8>,
    pub number_of_objects: Vec<u8>,
}

impl Default for ImportedDetailPatch {
    fn default() -> Self {
        Self {
            center: [0.0, 0.0, 0.0],
            extent: [0.0, 0.0, 0.0],
            layer_indices: Vec::new(),
            number_of_objects: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct ImportedTerrainData {
    pub name: String,
    pub heightmap_resolution: usize,
    pub size: [f64; 3],
    pub heights: Vec<f64>,
    pub terrain_layers: Vec<ImportedTerrainLayer>,
    pub tree_prototypes: Vec<ImportedTreePrototype>,
    pub tree_instances: Vec<ImportedTreeInstance>,
    pub enable_tree_colliders: bool,
    pub detail_prototypes: Vec<ImportedDetailPrototype>,
    pub detail_patches: Vec<ImportedDetailPatch>,
    pub diagnostics: Vec<String>,
}

impl Default for ImportedTerrainData {
    fn default() -> Self {
        let cells = DEFAULT_TERRAIN_RESOLUTION * DEFAULT_TERRAIN_RESOLUTION;
        Self {
            name: String::from("TerrainData"),
            heightmap_resolution: DEFAULT_TERRAIN_RESOLUTION,
            size: DEFAULT_TERRAIN_SIZE,
            heights: vec![0.0; cells],
            terrain_layers: Vec::new(),
            tree_prototypes: Vec::new(),
            tree_instances: Vec::new(),
            enable_tree_colliders: false,
            detail_prototypes: Vec::new(),
            detail_patches: Vec::new(),
            diagnostics: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TerrainImportError {
    InvalidUtf8,
    Yaml(YamlError),
    Read { asset: String, message: String },
    MissingTerrainDataDocument { asset: String },
    InvalidHeightmap { asset: String, reason: String },
}

impl fmt::Display for TerrainImportError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidUtf8 => write!(formatter, "TerrainData asset is not valid UTF-8"),
            Self::Yaml(error) => write!(formatter, "invalid TerrainData YAML: {error}"),
            Self::Read { asset, message } => {
                write!(formatter, "cannot read TerrainData '{asset}': {message}")
            }
            Self::MissingTerrainDataDocument { asset } => {
                write!(
                    formatter,
                    "TerrainData '{asset}' does not contain a class 156 TerrainData document"
                )
            }
            Self::InvalidHeightmap { asset, reason } => {
                write!(
                    formatter,
                    "TerrainData '{asset}' heightmap is invalid: {reason}"
                )
            }
        }
    }
}

impl std::error::Error for TerrainImportError {}

impl From<YamlError> for TerrainImportError {
    fn from(error: YamlError) -> Self {
        Self::Yaml(error)
    }
}

pub fn import_terrain_data_file(path: &Path) -> Result<ImportedTerrainData, TerrainImportError> {
    let label = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_else(|| path.to_str().unwrap_or("TerrainData"))
        .to_string();
    let bytes = fs::read(path).map_err(|error| TerrainImportError::Read {
        asset: label.clone(),
        message: error.to_string(),
    })?;
    import_terrain_data_bytes(&bytes, &label)
}

pub fn import_terrain_data_bytes(
    bytes: &[u8],
    asset_label: &str,
) -> Result<ImportedTerrainData, TerrainImportError> {
    let without_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(without_bom).map_err(|_| TerrainImportError::InvalidUtf8)?;
    import_terrain_data_str(text, asset_label)
}

pub fn import_terrain_data_str(
    text: &str,
    asset_label: &str,
) -> Result<ImportedTerrainData, TerrainImportError> {
    let stream = unity_yaml::parse(text)?;
    import_terrain_data_stream(&stream, asset_label)
}

pub fn import_terrain_data_stream(
    stream: &Stream,
    asset_label: &str,
) -> Result<ImportedTerrainData, TerrainImportError> {
    let doc = find_terrain_data_doc(stream).ok_or_else(|| {
        TerrainImportError::MissingTerrainDataDocument {
            asset: asset_label.to_string(),
        }
    })?;
    let body = doc.root.get("TerrainData").unwrap_or(&doc.root);
    if body.as_mapping().is_none() {
        return Err(TerrainImportError::MissingTerrainDataDocument {
            asset: asset_label.to_string(),
        });
    }
    let name = parse_name(body, asset_label);
    let heightmap = body.get("m_Heightmap").unwrap_or(body);
    let raw_samples = parse_heights_node(heightmap, asset_label)?;
    let resolution = resolve_resolution(heightmap, raw_samples.len(), asset_label)?;
    let size = resolve_world_size(body, heightmap, resolution);
    let heights = resize_samples(raw_samples, resolution * resolution);
    let mut parsed = parse_sub_databases(body);
    let mut diagnostics = Vec::new();
    let enable_tree_colliders = parse_enable_tree_colliders(body, &name, &mut diagnostics);
    diagnostics.append(&mut parsed.diagnostics);
    record_tree_collider_diagnostics(
        &name,
        enable_tree_colliders,
        &parsed.tree_prototypes,
        &parsed.tree_instances,
        &mut diagnostics,
    );
    Ok(ImportedTerrainData {
        name,
        heightmap_resolution: resolution,
        size,
        heights,
        terrain_layers: parsed.terrain_layers,
        tree_prototypes: parsed.tree_prototypes,
        tree_instances: parsed.tree_instances,
        enable_tree_colliders,
        detail_prototypes: parsed.detail_prototypes,
        detail_patches: parsed.detail_patches,
        diagnostics,
    })
}

pub fn resolve_terrain_layers_from_index(data: &mut ImportedTerrainData, index: &GuidIndex) {
    for layer in &mut data.terrain_layers {
        let Some(guid) = layer.layer_guid.as_deref() else {
            continue;
        };
        let Some(path) = index
            .get(guid)
            .or_else(|| index.get(&guid.to_ascii_lowercase()))
        else {
            continue;
        };
        let Ok(bytes) = fs::read(path) else {
            continue;
        };
        let without_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
        let Ok(text) = std::str::from_utf8(without_bom) else {
            continue;
        };
        let Ok(stream) = unity_yaml::parse(text) else {
            continue;
        };
        let Some(body) = find_terrain_layer_body(&stream) else {
            continue;
        };
        if let Some(name) = body
            .get("m_Name")
            .and_then(Node::as_str)
            .map(str::trim)
            .filter(|value| !value.is_empty())
        {
            layer.name = name.to_string();
        }
        if layer.diffuse_texture_guid.is_none() {
            layer.diffuse_texture_guid = extract_guid(body.get("m_DiffuseTexture"));
        }
    }
}

fn find_terrain_data_doc(stream: &Stream) -> Option<&Document> {
    stream.documents.iter().find(|doc| {
        !doc.stripped
            && (doc.class_id == TERRAIN_DATA_CLASS_ID || doc.root.get("TerrainData").is_some())
    })
}

fn find_terrain_layer_body(stream: &Stream) -> Option<&Node> {
    for document in &stream.documents {
        if document.stripped {
            continue;
        }
        if let Some(body) = document.root.get("TerrainLayer") {
            return Some(body);
        }
        if document.root.get("m_DiffuseTexture").is_some() {
            return Some(&document.root);
        }
    }
    None
}

fn parse_name(body: &Node, asset_label: &str) -> String {
    let fallback = Path::new(asset_label)
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(asset_label)
        .to_string();
    body.get("m_Name")
        .and_then(Node::as_str)
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback)
}

fn resolve_resolution(
    heightmap: &Node,
    sample_count: usize,
    asset_label: &str,
) -> Result<usize, TerrainImportError> {
    let explicit = heightmap
        .get("m_Resolution")
        .or_else(|| heightmap.get("m_Width"))
        .or_else(|| heightmap.get("m_Height"))
        .and_then(Node::as_i64);
    if let Some(value) = explicit {
        if value <= 0 {
            return Err(TerrainImportError::InvalidHeightmap {
                asset: asset_label.to_string(),
                reason: format!("heightmap resolution {value} must be positive"),
            });
        }
        return usize::try_from(value).map_err(|_| TerrainImportError::InvalidHeightmap {
            asset: asset_label.to_string(),
            reason: format!("heightmap resolution {value} out of range"),
        });
    }
    if sample_count > 0 {
        let root = (sample_count as f64).sqrt().round() as usize;
        if root > 0 && root * root == sample_count {
            return Ok(root);
        }
    }
    Ok(DEFAULT_TERRAIN_RESOLUTION)
}

fn resolve_world_size(body: &Node, heightmap: &Node, resolution: usize) -> [f64; 3] {
    if let Some(size) = heightmap
        .get("m_Size")
        .or_else(|| body.get("m_Size"))
        .and_then(parse_positive_vec3)
    {
        return size;
    }
    if let Some(scale) = heightmap
        .get("m_Scale")
        .or_else(|| body.get("m_Scale"))
        .and_then(parse_positive_vec3)
    {
        let span = resolution.saturating_sub(1).max(1) as f64;
        return [scale[0] * span, scale[1], scale[2] * span];
    }
    DEFAULT_TERRAIN_SIZE
}

fn parse_positive_vec3(node: &Node) -> Option<[f64; 3]> {
    let x = node.get("x").and_then(Node::as_f64)?;
    let y = node.get("y").and_then(Node::as_f64)?;
    let z = node.get("z").and_then(Node::as_f64)?;
    if x.is_finite() && x > 0.0 && y.is_finite() && y > 0.0 && z.is_finite() && z > 0.0 {
        Some([x, y, z])
    } else {
        None
    }
}

fn parse_heights_node(heightmap: &Node, asset_label: &str) -> Result<Vec<f64>, TerrainImportError> {
    let Some(node) = heightmap
        .get("m_Heights")
        .or_else(|| heightmap.get("_typelessdata"))
    else {
        return Ok(Vec::new());
    };
    if let Some(items) = node.as_sequence() {
        return parse_height_sequence(items, asset_label);
    }
    if let Some(typeless) = node.get("_typelessdata").and_then(Node::as_str) {
        return parse_height_hex(typeless.trim(), asset_label);
    }
    if let Some(scalar) = node.as_str() {
        let trimmed = scalar.trim();
        if trimmed.is_empty() {
            return Ok(Vec::new());
        }
        return parse_height_hex(trimmed, asset_label);
    }
    Ok(Vec::new())
}

fn parse_height_sequence(
    items: &[Node],
    asset_label: &str,
) -> Result<Vec<f64>, TerrainImportError> {
    let mut raw = Vec::with_capacity(items.len());
    let mut any_exceeds_one = false;
    for (idx, item) in items.iter().enumerate() {
        let value = item.as_f64().filter(|v| v.is_finite()).ok_or_else(|| {
            TerrainImportError::InvalidHeightmap {
                asset: asset_label.to_string(),
                reason: format!("m_Heights[{idx}] is not a finite number"),
            }
        })?;
        if value > 1.0 {
            any_exceeds_one = true;
        }
        raw.push(value);
    }
    if any_exceeds_one {
        for value in &mut raw {
            *value = (*value / UNITY_HEIGHTMAP_MAX_I16).clamp(0.0, 1.0);
        }
    } else {
        for value in &mut raw {
            *value = value.clamp(0.0, 1.0);
        }
    }
    Ok(raw)
}

fn parse_height_hex(hex: &str, asset_label: &str) -> Result<Vec<f64>, TerrainImportError> {
    let clean: Vec<u8> = hex
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if clean.is_empty() {
        return Ok(Vec::new());
    }
    if !clean.len().is_multiple_of(4) {
        return Err(TerrainImportError::InvalidHeightmap {
            asset: asset_label.to_string(),
            reason: format!(
                "hex heightmap length {} is not a multiple of 4 hex digits (16-bit samples)",
                clean.len()
            ),
        });
    }
    let mut samples = Vec::with_capacity(clean.len() / 4);
    for chunk in clean.chunks_exact(4) {
        let b0 = decode_hex_byte(chunk[0], chunk[1], asset_label)?;
        let b1 = decode_hex_byte(chunk[2], chunk[3], asset_label)?;
        let sample = u16::from_le_bytes([b0, b1]);
        let normalized = (f64::from(sample) / UNITY_HEIGHTMAP_MAX_I16).clamp(0.0, 1.0);
        samples.push(normalized);
    }
    Ok(samples)
}

fn decode_hex_byte(hi: u8, lo: u8, asset_label: &str) -> Result<u8, TerrainImportError> {
    let Some(h) = hex_nibble(hi) else {
        return Err(TerrainImportError::InvalidHeightmap {
            asset: asset_label.to_string(),
            reason: format!("invalid hex digit '{}'", char::from(hi)),
        });
    };
    let Some(l) = hex_nibble(lo) else {
        return Err(TerrainImportError::InvalidHeightmap {
            asset: asset_label.to_string(),
            reason: format!("invalid hex digit '{}'", char::from(lo)),
        });
    };
    Ok((h << 4) | l)
}

const fn hex_nibble(byte: u8) -> Option<u8> {
    match byte {
        b'0'..=b'9' => Some(byte - b'0'),
        b'a'..=b'f' => Some(byte - b'a' + 10),
        b'A'..=b'F' => Some(byte - b'A' + 10),
        _ => None,
    }
}

fn resize_samples(mut samples: Vec<f64>, target_len: usize) -> Vec<f64> {
    samples.resize(target_len, 0.0);
    samples
}

struct ParsedSubDatabases {
    terrain_layers: Vec<ImportedTerrainLayer>,
    tree_prototypes: Vec<ImportedTreePrototype>,
    tree_instances: Vec<ImportedTreeInstance>,
    detail_prototypes: Vec<ImportedDetailPrototype>,
    detail_patches: Vec<ImportedDetailPatch>,
    diagnostics: Vec<String>,
}

fn parse_sub_databases(body: &Node) -> ParsedSubDatabases {
    let mut diagnostics = Vec::new();
    let splat_db = body.get("m_SplatDatabase").unwrap_or(body);
    let detail_db = body.get("m_DetailDatabase").unwrap_or(body);
    let terrain_layers = parse_terrain_layers(splat_db, body);
    let tree_prototypes = parse_tree_prototypes(detail_db, body);
    let tree_instances = parse_tree_instances(detail_db, body);
    let detail_prototypes = parse_detail_prototypes(detail_db, body, &mut diagnostics);
    let detail_patches = parse_detail_patches(detail_db);
    if has_non_empty_sequence(splat_db.get("m_AlphaTextures")) {
        diagnostics.push(String::from(
            "TerrainData field m_AlphaTextures is not imported",
        ));
    }
    ParsedSubDatabases {
        terrain_layers,
        tree_prototypes,
        tree_instances,
        detail_prototypes,
        detail_patches,
        diagnostics,
    }
}

/// The `m_EnableTreeColliders` flag, which Unity leaves off. A value the source does
/// not spell as a flag is reported and leaves the flag off rather than guessing.
fn parse_enable_tree_colliders(body: &Node, name: &str, diagnostics: &mut Vec<String>) -> bool {
    let Some(node) = body.get("m_EnableTreeColliders") else {
        return false;
    };
    match node.as_bool() {
        Some(enabled) => enabled,
        None => {
            diagnostics.push(format!(
                "TerrainData '{name}' member m_EnableTreeColliders has an unreadable value, so tree colliders stay disabled"
            ));
            false
        }
    }
}

/// The Familiar-tier approximations the tree colliders rest on, reported for the
/// terrain data that carries them.
fn record_tree_collider_diagnostics(
    name: &str,
    enable_tree_colliders: bool,
    prototypes: &[ImportedTreePrototype],
    instances: &[ImportedTreeInstance],
    diagnostics: &mut Vec<String>,
) {
    if !enable_tree_colliders || instances.is_empty() {
        return;
    }
    diagnostics.push(format!(
        "TerrainData '{name}' tree colliders are capsules sized from the tree instance scale in place of Unity's per-prototype tree collider mesh"
    ));
    for (index, prototype) in prototypes.iter().enumerate() {
        if prototype.has_collider.is_some() {
            continue;
        }
        diagnostics.push(format!(
            "TerrainData '{name}' tree prototype {index} carries no per-prototype tree collider information, so its tree instances contribute a capsule tree collider"
        ));
    }
}
fn parse_terrain_layers(splat_db: &Node, body: &Node) -> Vec<ImportedTerrainLayer> {
    let mut layers = Vec::new();
    if let Some(items) = splat_db
        .get("m_TerrainLayers")
        .or_else(|| body.get("m_TerrainLayers"))
        .and_then(Node::as_sequence)
    {
        for item in items {
            layers.push(parse_terrain_layer_entry(item));
        }
    }
    if layers.is_empty() {
        if let Some(items) = splat_db.get("m_Splats").and_then(Node::as_sequence) {
            for item in items {
                layers.push(ImportedTerrainLayer {
                    name: String::new(),
                    layer_guid: None,
                    diffuse_texture_guid: extract_guid(item.get("texture")),
                });
            }
        }
    }
    layers
}

fn parse_terrain_layer_entry(node: &Node) -> ImportedTerrainLayer {
    if node.get("m_DiffuseTexture").is_some() || node.get("m_Name").is_some() {
        return ImportedTerrainLayer {
            name: node
                .get("m_Name")
                .and_then(Node::as_str)
                .map(str::trim)
                .filter(|value| !value.is_empty())
                .unwrap_or("")
                .to_string(),
            layer_guid: extract_guid(Some(node)),
            diffuse_texture_guid: extract_guid(node.get("m_DiffuseTexture")),
        };
    }
    ImportedTerrainLayer {
        name: String::new(),
        layer_guid: extract_guid(Some(node)),
        diffuse_texture_guid: None,
    }
}

fn parse_tree_prototypes(detail_db: &Node, body: &Node) -> Vec<ImportedTreePrototype> {
    let Some(items) = detail_db
        .get("m_TreePrototypes")
        .or_else(|| body.get("m_TreePrototypes"))
        .and_then(Node::as_sequence)
    else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| ImportedTreePrototype {
            prefab_guid: extract_guid(item.get("prefab")),
            bend_factor: scalar_or(item.get("bendFactor"), DEFAULT_TREE_BEND_FACTOR),
            has_collider: parse_prototype_collider(item),
        })
        .collect()
}

/// The per-prototype collider presence the source states, when it states any. Unity
/// keeps the tree collider on the tree prefab, so a tree prototype entry that carries
/// no collider information says nothing about whether the prototype has a collider.
fn parse_prototype_collider(item: &Node) -> Option<bool> {
    for key in ["m_ColliderEnabled", "colliderEnabled", "m_EnableCollider"] {
        if let Some(enabled) = item.get(key).and_then(Node::as_bool) {
            return Some(enabled);
        }
    }
    let colliders = item.get("m_Colliders").or_else(|| item.get("colliders"))?;
    let entries = colliders.as_sequence()?;
    if entries.is_empty() {
        return Some(false);
    }
    Some(entries.iter().any(collider_entry_enabled))
}

fn collider_entry_enabled(entry: &Node) -> bool {
    if let Some(enabled) = entry.get("m_Enabled").and_then(Node::as_bool) {
        return enabled;
    }
    for key in ["m_TrunkCollision", "m_BranchCollision"] {
        let Some(collision) = entry.get(key) else {
            continue;
        };
        if let Some(enabled) = collision.get("m_Enabled").and_then(Node::as_bool) {
            return enabled;
        }
    }
    true
}

fn parse_tree_instances(detail_db: &Node, body: &Node) -> Vec<ImportedTreeInstance> {
    let Some(items) = detail_db
        .get("m_TreeInstances")
        .or_else(|| body.get("m_TreeInstances"))
        .and_then(Node::as_sequence)
    else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| ImportedTreeInstance {
            prototype_index: item
                .get("index")
                .and_then(Node::as_i64)
                .and_then(|value| usize::try_from(value).ok())
                .unwrap_or(0),
            position: vec3_or(item.get("position"), [0.0, 0.0, 0.0]),
            width_scale: scalar_or(item.get("widthScale"), DEFAULT_TREE_WIDTH_SCALE),
            height_scale: scalar_or(item.get("heightScale"), DEFAULT_TREE_HEIGHT_SCALE),
            rotation: scalar_or(item.get("rotation"), DEFAULT_TREE_ROTATION),
            color: color4_or(item.get("color"), DEFAULT_TREE_COLOR),
        })
        .collect()
}

fn parse_detail_prototypes(
    detail_db: &Node,
    body: &Node,
    diagnostics: &mut Vec<String>,
) -> Vec<ImportedDetailPrototype> {
    let Some(items) = detail_db
        .get("m_DetailPrototypes")
        .or_else(|| body.get("m_DetailPrototypes"))
        .and_then(Node::as_sequence)
    else {
        return Vec::new();
    };
    let mut prototypes = Vec::with_capacity(items.len());
    for item in items {
        let use_prototype_mesh = flag_or(item.get("usePrototypeMesh"), false);
        let prototype = ImportedDetailPrototype {
            prototype_guid: extract_guid(item.get("prototype")),
            prototype_texture_guid: extract_guid(item.get("prototypeTexture")),
            density: scalar_or(item.get("density"), DEFAULT_DETAIL_DENSITY),
            min_width: scalar_or(item.get("minWidth"), DEFAULT_DETAIL_MIN_WIDTH),
            max_width: scalar_or(item.get("maxWidth"), DEFAULT_DETAIL_MAX_WIDTH),
            min_height: scalar_or(item.get("minHeight"), DEFAULT_DETAIL_MIN_HEIGHT),
            max_height: scalar_or(item.get("maxHeight"), DEFAULT_DETAIL_MAX_HEIGHT),
            noise_spread: scalar_or(item.get("noiseSpread"), DEFAULT_DETAIL_NOISE_SPREAD),
            healthy_color: color4_or(item.get("healthyColor"), DEFAULT_DETAIL_HEALTHY_COLOR),
            dry_color: color4_or(item.get("dryColor"), DEFAULT_DETAIL_DRY_COLOR),
            render_mode: item
                .get("renderMode")
                .and_then(Node::as_i64)
                .and_then(|value| i32::try_from(value).ok())
                .unwrap_or(DEFAULT_DETAIL_RENDER_MODE),
            use_prototype_mesh,
        };
        if use_prototype_mesh || prototype.prototype_guid.is_some() {
            let diagnostic = String::from("TerrainData field usePrototypeMesh is not imported");
            if !diagnostics.contains(&diagnostic) {
                diagnostics.push(diagnostic);
            }
        }
        prototypes.push(prototype);
    }
    prototypes
}

fn parse_detail_patches(detail_db: &Node) -> Vec<ImportedDetailPatch> {
    let Some(items) = detail_db.get("m_Patches").and_then(Node::as_sequence) else {
        return Vec::new();
    };
    items
        .iter()
        .map(|item| {
            let bounds = item.get("bounds").unwrap_or(item);
            ImportedDetailPatch {
                center: vec3_or(
                    bounds.get("m_Center").or_else(|| bounds.get("center")),
                    [0.0, 0.0, 0.0],
                ),
                extent: vec3_or(
                    bounds.get("m_Extent").or_else(|| bounds.get("extent")),
                    [0.0, 0.0, 0.0],
                ),
                layer_indices: parse_byte_array(item.get("layerIndices")),
                number_of_objects: parse_byte_array(item.get("numberOfObjects")),
            }
        })
        .collect()
}

fn parse_byte_array(node: Option<&Node>) -> Vec<u8> {
    let Some(node) = node else {
        return Vec::new();
    };
    if let Some(items) = node.as_sequence() {
        return items
            .iter()
            .filter_map(|item| {
                item.as_i64()
                    .and_then(|value| u8::try_from(value).ok())
                    .or_else(|| {
                        item.as_f64()
                            .filter(|value| value.is_finite())
                            .and_then(|value| u8::try_from(value as i64).ok())
                    })
            })
            .collect();
    }
    if let Some(typeless) = node
        .get("_typelessdata")
        .and_then(Node::as_str)
        .or_else(|| node.as_str())
    {
        return decode_hex_bytes(typeless);
    }
    Vec::new()
}

fn decode_hex_bytes(hex: &str) -> Vec<u8> {
    let clean: Vec<u8> = hex
        .bytes()
        .filter(|byte| !byte.is_ascii_whitespace())
        .collect();
    if clean.is_empty() || !clean.len().is_multiple_of(2) {
        return Vec::new();
    }
    let mut bytes = Vec::with_capacity(clean.len() / 2);
    for chunk in clean.chunks_exact(2) {
        let Some(hi) = hex_nibble(chunk[0]) else {
            return Vec::new();
        };
        let Some(lo) = hex_nibble(chunk[1]) else {
            return Vec::new();
        };
        bytes.push((hi << 4) | lo);
    }
    bytes
}

fn extract_guid(node: Option<&Node>) -> Option<String> {
    let node = node?;
    if node.get("fileID").and_then(Node::as_i64) == Some(0) {
        return None;
    }
    let guid = node.get("guid").and_then(Node::as_str).map(str::trim)?;
    if guid.is_empty() {
        return None;
    }
    Some(guid.to_string())
}

fn scalar_or(node: Option<&Node>, default: f64) -> f64 {
    node.and_then(Node::as_f64)
        .filter(|value| value.is_finite())
        .unwrap_or(default)
}

fn vec3_or(node: Option<&Node>, default: [f64; 3]) -> [f64; 3] {
    let Some(node) = node else {
        return default;
    };
    let x = node.get("x").and_then(Node::as_f64).unwrap_or(default[0]);
    let y = node.get("y").and_then(Node::as_f64).unwrap_or(default[1]);
    let z = node.get("z").and_then(Node::as_f64).unwrap_or(default[2]);
    if x.is_finite() && y.is_finite() && z.is_finite() {
        [x, y, z]
    } else {
        default
    }
}

fn color4_or(node: Option<&Node>, default: [f64; 4]) -> [f64; 4] {
    let Some(node) = node else {
        return default;
    };
    if let Some(rgba) = node.get("rgba").and_then(Node::as_i64) {
        let value = rgba as u32;
        let r = f64::from(value & 0xff) / 255.0;
        let g = f64::from((value >> 8) & 0xff) / 255.0;
        let b = f64::from((value >> 16) & 0xff) / 255.0;
        let a = f64::from((value >> 24) & 0xff) / 255.0;
        return [r, g, b, a];
    }
    let red = node.get("r").and_then(Node::as_f64);
    let green = node.get("g").and_then(Node::as_f64);
    let blue = node.get("b").and_then(Node::as_f64);
    match (red, green, blue) {
        (Some(red), Some(green), Some(blue))
            if red.is_finite() && green.is_finite() && blue.is_finite() =>
        {
            let alpha = node
                .get("a")
                .and_then(Node::as_f64)
                .filter(|value| value.is_finite())
                .unwrap_or(1.0);
            let channels = [red, green, blue, alpha];
            if channels.iter().any(|value| *value > 1.0) {
                [
                    (red / 255.0).clamp(0.0, 1.0),
                    (green / 255.0).clamp(0.0, 1.0),
                    (blue / 255.0).clamp(0.0, 1.0),
                    (alpha / 255.0).clamp(0.0, 1.0),
                ]
            } else {
                [
                    red.clamp(0.0, 1.0),
                    green.clamp(0.0, 1.0),
                    blue.clamp(0.0, 1.0),
                    alpha.clamp(0.0, 1.0),
                ]
            }
        }
        _ => default,
    }
}

fn flag_or(node: Option<&Node>, default: bool) -> bool {
    match node.and_then(Node::as_f64) {
        Some(value) => value != 0.0,
        None => match node.and_then(Node::as_str) {
            Some("true" | "True" | "1") => true,
            Some("false" | "False" | "0") => false,
            _ => default,
        },
    }
}

fn has_non_empty_sequence(node: Option<&Node>) -> bool {
    node.and_then(Node::as_sequence)
        .is_some_and(|items| !items.is_empty())
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::fs;

    use super::{
        import_terrain_data_str, resolve_terrain_layers_from_index, DEFAULT_DETAIL_DENSITY,
        DEFAULT_DETAIL_DRY_COLOR, DEFAULT_DETAIL_HEALTHY_COLOR, DEFAULT_DETAIL_MAX_HEIGHT,
        DEFAULT_DETAIL_MAX_WIDTH, DEFAULT_DETAIL_MIN_HEIGHT, DEFAULT_DETAIL_MIN_WIDTH,
        DEFAULT_DETAIL_NOISE_SPREAD, DEFAULT_DETAIL_RENDER_MODE, DEFAULT_TERRAIN_RESOLUTION,
        DEFAULT_TERRAIN_SIZE, DEFAULT_TREE_BEND_FACTOR, DEFAULT_TREE_COLOR,
        DEFAULT_TREE_HEIGHT_SCALE, DEFAULT_TREE_ROTATION, DEFAULT_TREE_WIDTH_SCALE,
    };
    use crate::meta::GuidIndex;

    #[test]
    fn imports_float_sequence_heightmap_and_scale() -> Result<(), Box<dyn Error>> {
        let yaml = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_ObjectHideFlags: 0
  m_Name: Hills
  m_Heightmap:
    m_Width: 3
    m_Height: 3
    m_Scale: {x: 50, y: 200, z: 50}
    m_Heights:
    - 0
    - 0.25
    - 0.5
    - 0.5
    - 0.75
    - 1.0
    - 0.1
    - 0.2
    - 0.3
";
        let imported = import_terrain_data_str(yaml, "Hills.asset")?;
        assert_eq!(imported.name, "Hills");
        assert_eq!(imported.heightmap_resolution, 3);
        assert_eq!(imported.size, [100.0, 200.0, 100.0]);
        assert_eq!(imported.heights.len(), 9);
        assert!((imported.heights[1] - 0.25).abs() < 1e-6);
        assert!((imported.heights[4] - 0.75).abs() < 1e-6);
        assert!((imported.heights[5] - 1.0).abs() < 1e-6);
        assert!(imported.diagnostics.is_empty());
        assert!(imported.terrain_layers.is_empty());
        assert!(imported.tree_prototypes.is_empty());
        assert!(imported.detail_prototypes.is_empty());
        Ok(())
    }

    #[test]
    fn imports_hex_encoded_16bit_heightmap_and_explicit_size() -> Result<(), Box<dyn Error>> {
        let half_sample = 16383u16.to_le_bytes();
        let full_sample = 32766u16.to_le_bytes();
        let hex = format!(
            "0000{:02x}{:02x}{:02x}{:02x}0000",
            half_sample[0], half_sample[1], full_sample[0], full_sample[1]
        );
        let yaml = format!(
            "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: HexTerrain
  m_Heightmap:
    m_Resolution: 2
    m_Size: {{x: 400, y: 80, z: 400}}
    m_Heights: {hex}
"
        );
        let imported = import_terrain_data_str(&yaml, "HexTerrain.asset")?;
        assert_eq!(imported.heightmap_resolution, 2);
        assert_eq!(imported.size, [400.0, 80.0, 400.0]);
        assert_eq!(imported.heights.len(), 4);
        assert!((imported.heights[0] - 0.0).abs() < 1e-6);
        assert!((imported.heights[1] - 0.5).abs() < 1e-4);
        assert!((imported.heights[2] - 1.0).abs() < 1e-4);
        assert!((imported.heights[3] - 0.0).abs() < 1e-6);
        Ok(())
    }

    #[test]
    fn imports_splat_tree_and_detail_databases_with_documented_defaults(
    ) -> Result<(), Box<dyn Error>> {
        let yaml = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: RichTerrain
  m_Heightmap:
    m_Resolution: 2
    m_Size: {x: 64, y: 16, z: 64}
    m_Heights:
    - 0
    - 0
    - 0
    - 0
  m_SplatDatabase:
    m_TerrainLayers:
    - {fileID: 11400000, guid: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa, type: 2}
  m_DetailDatabase:
    m_TreePrototypes:
    - prefab: {fileID: 1000, guid: bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb, type: 3}
    m_TreeInstances:
    - position: {x: 0.25, y: 0.0, z: 0.75}
      widthScale: 1.5
      heightScale: 2.0
      rotation: 0.5
      color: {r: 255, g: 128, b: 64, a: 255}
      lightmapColor: {r: 255, g: 255, b: 255, a: 255}
      index: 0
    m_DetailPrototypes:
    - prototype: {fileID: 0}
      prototypeTexture: {fileID: 2800000, guid: cccccccccccccccccccccccccccccccc, type: 3}
      density: 0.8
      minWidth: 0.5
      maxWidth: 1.5
      minHeight: 0.4
      maxHeight: 1.2
      noiseSpread: 0.2
      healthyColor: {r: 0.2, g: 0.9, b: 0.1, a: 1}
      dryColor: {r: 0.8, g: 0.7, b: 0.2, a: 1}
      renderMode: 2
      usePrototypeMesh: 0
    m_Patches:
    - bounds:
        m_Center: {x: 8, y: 0, z: 8}
        m_Extent: {x: 8, y: 1, z: 8}
      layerIndices:
      - 0
      - 0
      numberOfObjects:
      - 3
      - 1
";
        let imported = import_terrain_data_str(yaml, "RichTerrain.asset")?;
        assert_eq!(imported.heightmap_resolution, 2);
        assert_eq!(imported.size, [64.0, 16.0, 64.0]);
        assert_eq!(imported.terrain_layers.len(), 1);
        assert_eq!(
            imported.terrain_layers[0].layer_guid.as_deref(),
            Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
        );
        assert_eq!(imported.tree_prototypes.len(), 1);
        assert_eq!(
            imported.tree_prototypes[0].prefab_guid.as_deref(),
            Some("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb")
        );
        assert!((imported.tree_prototypes[0].bend_factor - DEFAULT_TREE_BEND_FACTOR).abs() < 1e-9);
        assert_eq!(imported.tree_instances.len(), 1);
        let tree = &imported.tree_instances[0];
        assert_eq!(tree.prototype_index, 0);
        assert_eq!(tree.position, [0.25, 0.0, 0.75]);
        assert!((tree.width_scale - 1.5).abs() < 1e-9);
        assert!((tree.height_scale - 2.0).abs() < 1e-9);
        assert!((tree.rotation - 0.5).abs() < 1e-9);
        assert!((tree.color[0] - 1.0).abs() < 1e-9);
        assert!((tree.color[1] - 128.0 / 255.0).abs() < 1e-9);
        assert!((tree.color[2] - 64.0 / 255.0).abs() < 1e-9);
        assert_eq!(imported.detail_prototypes.len(), 1);
        let detail = &imported.detail_prototypes[0];
        assert_eq!(
            detail.prototype_texture_guid.as_deref(),
            Some("cccccccccccccccccccccccccccccccc")
        );
        assert!(detail.prototype_guid.is_none());
        assert!(!detail.use_prototype_mesh);
        assert!((detail.density - 0.8).abs() < 1e-9);
        assert_eq!(imported.detail_patches.len(), 1);
        assert_eq!(imported.detail_patches[0].center, [8.0, 0.0, 8.0]);
        assert_eq!(imported.detail_patches[0].extent, [8.0, 1.0, 8.0]);
        assert_eq!(imported.detail_patches[0].layer_indices, vec![0, 0]);
        assert_eq!(imported.detail_patches[0].number_of_objects, vec![3, 1]);
        assert!(
            imported.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            imported.diagnostics
        );
        Ok(())
    }

    #[test]
    fn pins_unity_defaults_when_splat_tree_detail_fields_are_omitted() -> Result<(), Box<dyn Error>>
    {
        let yaml = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: DefaultsTerrain
  m_DetailDatabase:
    m_TreePrototypes:
    - prefab: {fileID: 1000, guid: dddddddddddddddddddddddddddddddd, type: 3}
    m_TreeInstances:
    - position: {x: 0.1, y: 0.0, z: 0.2}
      index: 0
    m_DetailPrototypes:
    - prototypeTexture: {fileID: 2800000, guid: eeeeeeeeeeeeeeeeeeeeeeeeeeeeeeee, type: 3}
";
        let imported = import_terrain_data_str(yaml, "DefaultsTerrain.asset")?;
        assert_eq!(imported.heightmap_resolution, DEFAULT_TERRAIN_RESOLUTION);
        assert_eq!(imported.size, DEFAULT_TERRAIN_SIZE);
        assert!((imported.tree_prototypes[0].bend_factor - DEFAULT_TREE_BEND_FACTOR).abs() < 1e-9);
        let tree = &imported.tree_instances[0];
        assert!((tree.width_scale - DEFAULT_TREE_WIDTH_SCALE).abs() < 1e-9);
        assert!((tree.height_scale - DEFAULT_TREE_HEIGHT_SCALE).abs() < 1e-9);
        assert!((tree.rotation - DEFAULT_TREE_ROTATION).abs() < 1e-9);
        assert_eq!(tree.color, DEFAULT_TREE_COLOR);
        let detail = &imported.detail_prototypes[0];
        assert!((detail.density - DEFAULT_DETAIL_DENSITY).abs() < 1e-9);
        assert!((detail.min_width - DEFAULT_DETAIL_MIN_WIDTH).abs() < 1e-9);
        assert!((detail.max_width - DEFAULT_DETAIL_MAX_WIDTH).abs() < 1e-9);
        assert!((detail.min_height - DEFAULT_DETAIL_MIN_HEIGHT).abs() < 1e-9);
        assert!((detail.max_height - DEFAULT_DETAIL_MAX_HEIGHT).abs() < 1e-9);
        assert!((detail.noise_spread - DEFAULT_DETAIL_NOISE_SPREAD).abs() < 1e-9);
        assert_eq!(detail.healthy_color, DEFAULT_DETAIL_HEALTHY_COLOR);
        assert_eq!(detail.dry_color, DEFAULT_DETAIL_DRY_COLOR);
        assert_eq!(detail.render_mode, DEFAULT_DETAIL_RENDER_MODE);
        assert!(!detail.use_prototype_mesh);
        assert!(imported.diagnostics.is_empty());
        Ok(())
    }

    #[test]
    fn diagnoses_unsupported_detail_mesh_prototypes_by_field_name() -> Result<(), Box<dyn Error>> {
        let yaml = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: MeshDetailTerrain
  m_DetailDatabase:
    m_DetailPrototypes:
    - prototype: {fileID: 2000, guid: ffffffffffffffffffffffffffffffff, type: 3}
      prototypeTexture: {fileID: 0}
      usePrototypeMesh: 1
";
        let imported = import_terrain_data_str(yaml, "MeshDetailTerrain.asset")?;
        assert_eq!(imported.detail_prototypes.len(), 1);
        assert!(imported.detail_prototypes[0].use_prototype_mesh);
        assert_eq!(
            imported.diagnostics,
            vec![String::from(
                "TerrainData field usePrototypeMesh is not imported"
            )]
        );
        Ok(())
    }

    #[test]
    fn fixture_imports_all_three_databases_and_resolves_layer_textures(
    ) -> Result<(), Box<dyn Error>> {
        let temp_dir = std::env::temp_dir().join(format!(
            "unitas_terrain_import_fixture_{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&temp_dir);
        fs::create_dir_all(&temp_dir)?;

        let layer_guid = "11111111111111111111111111111111";
        let diffuse_guid = "22222222222222222222222222222222";
        let tree_guid = "33333333333333333333333333333333";
        let detail_tex_guid = "44444444444444444444444444444444";

        let terrain_yaml = format!(
            "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: FixtureTerrain
  m_Heightmap:
    m_Resolution: 2
    m_Size: {{x: 32, y: 8, z: 32}}
    m_Heights:
    - 0.1
    - 0.2
    - 0.3
    - 0.4
  m_SplatDatabase:
    m_TerrainLayers:
    - {{fileID: 11400000, guid: {layer_guid}, type: 2}}
  m_DetailDatabase:
    m_TreePrototypes:
    - prefab: {{fileID: 1000, guid: {tree_guid}, type: 3}}
      bendFactor: 0.25
    m_TreeInstances:
    - position: {{x: 0.4, y: 0.0, z: 0.6}}
      widthScale: 1
      heightScale: 1
      rotation: 0
      color: {{r: 1, g: 1, b: 1, a: 1}}
      index: 0
    m_DetailPrototypes:
    - prototype: {{fileID: 0}}
      prototypeTexture: {{fileID: 2800000, guid: {detail_tex_guid}, type: 3}}
      usePrototypeMesh: 0
    m_Patches:
    - bounds:
        m_Center: {{x: 4, y: 0, z: 4}}
        m_Extent: {{x: 4, y: 1, z: 4}}
      layerIndices: 00
      numberOfObjects: 02
"
        );
        let layer_yaml = format!(
            "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1953259897 &1
TerrainLayer:
  m_Name: MeadowGrass
  m_DiffuseTexture: {{fileID: 2800000, guid: {diffuse_guid}, type: 3}}
  m_TileSize: {{x: 15, y: 15}}
  m_TileOffset: {{x: 0, y: 0}}
"
        );

        let terrain_path = temp_dir.join("FixtureTerrain.asset");
        let layer_path = temp_dir.join("MeadowGrass.terrainlayer");
        fs::write(&terrain_path, terrain_yaml)?;
        fs::write(
            temp_dir.join("FixtureTerrain.asset.meta"),
            "fileFormatVersion: 2\nguid: 90000000000000000000000000000001\n",
        )?;
        fs::write(&layer_path, layer_yaml)?;
        fs::write(
            temp_dir.join("MeadowGrass.terrainlayer.meta"),
            format!("fileFormatVersion: 2\nguid: {layer_guid}\n"),
        )?;

        let index = GuidIndex::build(&temp_dir)?;
        let mut imported = super::import_terrain_data_file(&terrain_path)?;
        resolve_terrain_layers_from_index(&mut imported, &index);
        let _ = fs::remove_dir_all(&temp_dir);

        assert_eq!(imported.name, "FixtureTerrain");
        assert_eq!(imported.terrain_layers.len(), 1);
        assert_eq!(imported.terrain_layers[0].name, "MeadowGrass");
        assert_eq!(
            imported.terrain_layers[0].layer_guid.as_deref(),
            Some(layer_guid)
        );
        assert_eq!(
            imported.terrain_layers[0].diffuse_texture_guid.as_deref(),
            Some(diffuse_guid)
        );
        assert_eq!(
            imported.tree_prototypes[0].prefab_guid.as_deref(),
            Some(tree_guid)
        );
        assert!((imported.tree_prototypes[0].bend_factor - 0.25).abs() < 1e-9);
        assert_eq!(imported.tree_instances.len(), 1);
        assert_eq!(
            imported.detail_prototypes[0]
                .prototype_texture_guid
                .as_deref(),
            Some(detail_tex_guid)
        );
        assert_eq!(imported.detail_patches[0].layer_indices, vec![0]);
        assert_eq!(imported.detail_patches[0].number_of_objects, vec![2]);
        assert!(
            imported.diagnostics.is_empty(),
            "unexpected diagnostics: {:?}",
            imported.diagnostics
        );
        Ok(())
    }
}
