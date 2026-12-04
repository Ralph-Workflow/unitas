use std::collections::BTreeMap;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::unity_yaml::{self, Node, Stream};

const UNITY_FIELD_KEYS: [&str; 12] = [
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
    "m_AssetBundleName",
    "m_AssetBundleVariant",
];

/// The value one serialized field of a ScriptableObject asset carries.
///
/// The file names no type for its fields, so a whole number reads as a flag
/// when it is zero or one and as a number otherwise. A field the script types
/// as a boolean, a number or an enum takes the value the file holds either
/// way, so the reader of the cooked record converts by the type of the field
/// it fills.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ScriptableObjectValue {
    Int(i64),
    Float(f64),
    Bool(bool),
    String(String),
    Vector2(f32, f32),
    Vector3(f32, f32, f32),
    Color(f32, f32, f32, f32),
    List(Vec<ScriptableObjectValue>),
}

/// One serialized field of a ScriptableObject asset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptableObjectField {
    pub name: String,
    pub value: ScriptableObjectValue,
}

/// A problem found while importing a ScriptableObject asset.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ScriptableObjectDiagnostic {
    pub asset_guid: String,
    pub field_name: String,
    pub message: String,
}

/// A ScriptableObject asset, cooked into the values it holds.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CookedScriptableObject {
    pub guid: String,
    pub script_guid: String,
    pub fields: Vec<ScriptableObjectField>,
    pub diagnostics: Vec<ScriptableObjectDiagnostic>,
}

/// The ScriptableObject assets of a project, keyed by the guid of the file
/// that holds them.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ScriptableObjectRegistry {
    records: BTreeMap<String, CookedScriptableObject>,
}

impl ScriptableObjectRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    /// Imports an asset file and registers the cooked record under the guid of
    /// the file.
    pub fn import(&mut self, guid: &str, path: &Path) -> &CookedScriptableObject {
        let record = import_scriptable_object(guid, path);
        self.records.insert(record.guid.clone(), record);
        self.records
            .get(guid)
            .unwrap_or_else(|| unreachable!("the record was just registered"))
    }

    pub fn get(&self, guid: &str) -> Option<&CookedScriptableObject> {
        self.records.get(guid)
    }

    pub fn records(&self) -> impl Iterator<Item = &CookedScriptableObject> {
        self.records.values()
    }

    pub fn len(&self) -> usize {
        self.records.len()
    }

    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

/// Parses a ScriptableObject asset file into the values it holds.
pub fn import_scriptable_object(guid: &str, path: &Path) -> CookedScriptableObject {
    match unity_yaml::parse_file(path) {
        Ok(stream) => parse_scriptable_object(guid, &stream),
        Err(error) => CookedScriptableObject {
            guid: guid.to_string(),
            script_guid: String::new(),
            fields: Vec::new(),
            diagnostics: vec![diagnostic(
                guid,
                "",
                format!("the asset does not parse: {error}"),
            )],
        },
    }
}

/// Parses a ScriptableObject asset into the values it holds.
pub fn parse_scriptable_object(guid: &str, stream: &Stream) -> CookedScriptableObject {
    let mut record = CookedScriptableObject {
        guid: guid.to_string(),
        script_guid: String::new(),
        fields: Vec::new(),
        diagnostics: Vec::new(),
    };

    let Some(body) = scriptable_object_body(stream) else {
        record.diagnostics.push(diagnostic(
            guid,
            "",
            "the asset holds no script document, so no script type can be matched".to_string(),
        ));
        return record;
    };

    let Some(script_guid) = body
        .get("m_Script")
        .and_then(|script| script.get("guid"))
        .and_then(Node::as_str)
    else {
        record.diagnostics.push(diagnostic(
            guid,
            "m_Script",
            "the asset names no script, so no script type can be matched".to_string(),
        ));
        return record;
    };
    record.script_guid = script_guid.to_string();

    let Some(entries) = body.as_mapping() else {
        record.diagnostics.push(diagnostic(
            guid,
            "",
            "the script document of the asset holds no fields".to_string(),
        ));
        return record;
    };

    for (name, value) in entries {
        if UNITY_FIELD_KEYS.contains(&name.as_str()) {
            continue;
        }
        match classify_value(value) {
            Ok(classified) => record.fields.push(ScriptableObjectField {
                name: name.clone(),
                value: classified,
            }),
            Err(detail) => record.diagnostics.push(diagnostic(
                guid,
                name,
                format!("the field holds a value this importer does not know: {detail}"),
            )),
        }
    }

    record
}

/// Reads the body of the document that holds the fields of the asset.
fn scriptable_object_body(stream: &Stream) -> Option<&Node> {
    for document in &stream.documents {
        if document.stripped {
            continue;
        }
        let Node::Mapping(entries) = &document.root else {
            continue;
        };
        if let Some((_, body)) = entries
            .iter()
            .find(|(key, _)| key == "MonoBehaviour" || key == "ScriptableObject")
        {
            return Some(body);
        }
    }
    None
}

/// Reads one serialized value of a field.
fn classify_value(node: &Node) -> Result<ScriptableObjectValue, String> {
    match node {
        Node::Scalar(text) => Ok(classify_scalar(text)),
        Node::Mapping(entries) => {
            let members: BTreeMap<&str, &str> = entries
                .iter()
                .filter_map(|(key, value)| value.as_str().map(|text| (key.as_str(), text)))
                .collect();
            if let (Some(x), Some(y)) = (members.get("x"), members.get("y")) {
                if members.len() == 2 {
                    return Ok(ScriptableObjectValue::Vector2(number(x)?, number(y)?));
                }
            }
            if let (Some(x), Some(y), Some(z)) =
                (members.get("x"), members.get("y"), members.get("z"))
            {
                if members.len() == 3 {
                    return Ok(ScriptableObjectValue::Vector3(
                        number(x)?,
                        number(y)?,
                        number(z)?,
                    ));
                }
            }
            if let (Some(r), Some(g), Some(b)) =
                (members.get("r"), members.get("g"), members.get("b"))
            {
                let alpha = members.get("a").copied().unwrap_or("1");
                if members.len() == 3 || members.len() == 4 {
                    return Ok(ScriptableObjectValue::Color(
                        number(r)?,
                        number(g)?,
                        number(b)?,
                        number(alpha)?,
                    ));
                }
            }
            Err(format!(
                "the mapping names {}",
                members.keys().copied().collect::<Vec<&str>>().join(", ")
            ))
        }
        Node::Sequence(items) => {
            let mut values = Vec::with_capacity(items.len());
            for item in items {
                values.push(classify_value(item)?);
            }
            Ok(ScriptableObjectValue::List(values))
        }
    }
}

/// Reads one scalar of a field.
fn classify_scalar(text: &str) -> ScriptableObjectValue {
    let trimmed = text.trim();
    match trimmed {
        "true" | "True" | "TRUE" => return ScriptableObjectValue::Bool(true),
        "false" | "False" | "FALSE" => return ScriptableObjectValue::Bool(false),
        _ => {}
    }
    if let Ok(number) = trimmed.parse::<i64>() {
        return ScriptableObjectValue::Int(number);
    }
    if let Ok(number) = trimmed.parse::<f64>() {
        return ScriptableObjectValue::Float(number);
    }
    ScriptableObjectValue::String(trimmed.to_string())
}

/// Reads one number of a vector or a color.
fn number(text: &str) -> Result<f32, String> {
    text.trim()
        .parse::<f32>()
        .map_err(|_| format!("'{text}' is not a number"))
}

/// Builds the diagnostic of one problem.
fn diagnostic(guid: &str, field_name: &str, detail: String) -> ScriptableObjectDiagnostic {
    let message = if field_name.is_empty() {
        format!("the asset {guid}: {detail}")
    } else {
        format!("the asset {guid}: the field '{field_name}': {detail}")
    };
    ScriptableObjectDiagnostic {
        asset_guid: guid.to_string(),
        field_name: field_name.to_string(),
        message,
    }
}
