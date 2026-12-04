//! ScriptableObject asset import: a MonoScript-backed `.asset` file parses into
//! a cooked record keyed by the file guid, its fields keep the values the asset
//! authors, a malformed asset reports the asset and the field at fault, and the
//! asset database reports the same problem on the asset it lists.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_asset::database::{identify_asset_family, RecognizedAssetFamily};
use unitas_asset::dependencies::AssetImportState;
use unitas_asset::scriptable_object::{
    parse_scriptable_object, ScriptableObjectField, ScriptableObjectRegistry, ScriptableObjectValue,
};
use unitas_asset::unity_yaml;

const ASSET_GUID: &str = "0123456789abcdef0123456789abcdef";
const SCRIPT_GUID: &str = "fedcba9876543210fedcba9876543210";

const SAMPLE_ASSET: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_ObjectHideFlags: 0
  m_CorrespondingSourceObject: {fileID: 0}
  m_PrefabInstance: {fileID: 0}
  m_PrefabAsset: {fileID: 0}
  m_GameObject: {fileID: 0}
  m_Enabled: 1
  m_EditorHideFlags: 0
  m_Script: {fileID: 11500000, guid: fedcba9876543210fedcba9876543210, type: 3}
  m_Name: BossConfig
  m_EditorClassIdentifier:
  maxHealth: 100
  speed: 2.5
  invincible: 1
  bossMode: true
  title: Boss
  spawn: {x: 1, y: 2}
  offset: {x: 1, y: 2, z: 3}
  tint: {r: 1, g: 0.5, b: 0.25, a: 1}
  phases:
  - 1
  - 2
";

const MALFORMED_ASSET: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_Script: {fileID: 11500000, guid: fedcba9876543210fedcba9876543210, type: 3}
  m_Name: BrokenConfig
  maxHealth: 100
  spawn:
    nested:
      deeper: 1
";

const ASSET_WITHOUT_SCRIPT: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!114 &11400000
MonoBehaviour:
  m_Name: NamelessConfig
  maxHealth: 100
";

fn field<'a>(
    fields: &'a [ScriptableObjectField],
    name: &str,
) -> Result<&'a ScriptableObjectValue, Box<dyn Error>> {
    for field in fields {
        if field.name == name {
            return Ok(&field.value);
        }
    }
    Err(format!("the asset names no field '{name}'").into())
}

#[test]
fn a_scriptable_object_asset_parses_the_fields_it_authors() -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(SAMPLE_ASSET)?;
    let record = parse_scriptable_object(ASSET_GUID, &stream);

    assert_eq!(record.guid, ASSET_GUID);
    assert_eq!(record.script_guid, SCRIPT_GUID);
    assert!(record.diagnostics.is_empty());

    assert_eq!(
        field(&record.fields, "maxHealth")?,
        &ScriptableObjectValue::Int(100)
    );
    assert_eq!(
        field(&record.fields, "speed")?,
        &ScriptableObjectValue::Float(2.5)
    );
    assert_eq!(
        field(&record.fields, "invincible")?,
        &ScriptableObjectValue::Int(1)
    );
    assert_eq!(
        field(&record.fields, "bossMode")?,
        &ScriptableObjectValue::Bool(true)
    );
    assert_eq!(
        field(&record.fields, "title")?,
        &ScriptableObjectValue::String(String::from("Boss"))
    );
    assert_eq!(
        field(&record.fields, "spawn")?,
        &ScriptableObjectValue::Vector2(1.0, 2.0)
    );
    assert_eq!(
        field(&record.fields, "offset")?,
        &ScriptableObjectValue::Vector3(1.0, 2.0, 3.0)
    );
    assert_eq!(
        field(&record.fields, "tint")?,
        &ScriptableObjectValue::Color(1.0, 0.5, 0.25, 1.0)
    );
    assert_eq!(
        field(&record.fields, "phases")?,
        &ScriptableObjectValue::List(vec![
            ScriptableObjectValue::Int(1),
            ScriptableObjectValue::Int(2)
        ])
    );

    let unity_keys: Vec<&str> = record
        .fields
        .iter()
        .map(|field| field.name.as_str())
        .collect();
    assert!(!unity_keys.contains(&"m_Script"));
    assert!(!unity_keys.contains(&"m_Name"));
    assert!(!unity_keys.contains(&"m_Enabled"));
    Ok(())
}

#[test]
fn a_malformed_field_reports_the_asset_and_the_field_at_fault() -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(MALFORMED_ASSET)?;
    let record = parse_scriptable_object(ASSET_GUID, &stream);

    assert_eq!(record.fields.len(), 1);
    assert_eq!(record.diagnostics.len(), 1);
    let diagnostic = &record.diagnostics[0];
    assert_eq!(diagnostic.asset_guid, ASSET_GUID);
    assert_eq!(diagnostic.field_name, "spawn");
    assert!(diagnostic.message.contains(ASSET_GUID));
    assert!(diagnostic.message.contains("spawn"));
    Ok(())
}

#[test]
fn an_asset_without_a_script_reference_reports_the_missing_script() -> Result<(), Box<dyn Error>> {
    let stream = unity_yaml::parse(ASSET_WITHOUT_SCRIPT)?;
    let record = parse_scriptable_object(ASSET_GUID, &stream);

    assert!(record.script_guid.is_empty());
    assert_eq!(record.diagnostics.len(), 1);
    assert_eq!(record.diagnostics[0].field_name, "m_Script");
    assert!(record.diagnostics[0].message.contains(ASSET_GUID));
    Ok(())
}

#[test]
fn an_asset_file_imports_into_a_record_registered_under_its_file_guid() -> Result<(), Box<dyn Error>>
{
    let directory =
        std::env::temp_dir().join(format!("unitas_scriptable_object_{}", std::process::id()));
    fs::create_dir_all(&directory)?;
    let path = directory.join("BossConfig.asset");
    fs::write(&path, SAMPLE_ASSET)?;

    let mut registry = ScriptableObjectRegistry::new();
    let record = registry.import(ASSET_GUID, &path);

    assert_eq!(record.guid, ASSET_GUID);
    assert_eq!(record.script_guid, SCRIPT_GUID);
    assert_eq!(record.fields.len(), 9);

    let registered = match registry.get(ASSET_GUID) {
        Some(registered) => registered,
        None => return Err("the record is not registered under its file guid".into()),
    };
    assert_eq!(registered.script_guid, SCRIPT_GUID);
    assert_eq!(registry.len(), 1);

    fs::remove_dir_all(&directory)?;
    Ok(())
}

#[test]
fn the_asset_database_reports_the_field_at_fault_of_a_malformed_asset() -> Result<(), Box<dyn Error>>
{
    let meta = format!("fileFormatVersion: 2\nguid: {ASSET_GUID}\n");
    let identified = match identify_asset_family(
        Path::new("Assets/BrokenConfig.asset"),
        MALFORMED_ASSET.as_bytes(),
        Some(&meta),
    ) {
        Some(identified) => identified,
        None => return Err("the asset database does not identify the asset".into()),
    };

    assert_eq!(identified.family, RecognizedAssetFamily::ScriptableObject);
    assert_eq!(
        identified.outcome.state,
        AssetImportState::ReadyWithLimitations
    );
    assert_eq!(identified.outcome.diagnostics.len(), 1);
    let diagnostic = &identified.outcome.diagnostics[0];
    assert_eq!(diagnostic.sub_object.as_deref(), Some("spawn"));
    assert!(diagnostic.issue.contains("spawn"));
    Ok(())
}

#[test]
fn the_asset_database_reports_a_clean_scriptable_object_asset_as_ready(
) -> Result<(), Box<dyn Error>> {
    let meta = format!("fileFormatVersion: 2\nguid: {ASSET_GUID}\n");
    let identified = match identify_asset_family(
        Path::new("Assets/BossConfig.asset"),
        SAMPLE_ASSET.as_bytes(),
        Some(&meta),
    ) {
        Some(identified) => identified,
        None => return Err("the asset database does not identify the asset".into()),
    };

    assert_eq!(identified.family, RecognizedAssetFamily::ScriptableObject);
    assert_eq!(identified.outcome.state, AssetImportState::Ready);
    Ok(())
}

#[test]
fn a_missing_asset_file_reports_the_asset_that_cannot_be_read() -> Result<(), Box<dyn Error>> {
    let directory: PathBuf = std::env::temp_dir().join(format!(
        "unitas_scriptable_object_missing_{}",
        std::process::id()
    ));
    let mut registry = ScriptableObjectRegistry::new();
    let record = registry.import(ASSET_GUID, &directory.join("Absent.asset"));

    assert_eq!(record.diagnostics.len(), 1);
    assert!(record.diagnostics[0].message.contains(ASSET_GUID));
    Ok(())
}
