//! Real Unity-authored physics settings fixtures must be fully classified by the
//! physics setting registry and must survive a byte-exact round trip.
#[path = "fixtures/unity_physics_settings/unity_physics_manifest.rs"]
mod unity_physics_manifest;

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use unitas_asset::project_settings::{
    parse_physics2d_settings, parse_physics2d_settings_stream, parse_physics_manager,
    parse_physics_manager_stream, physics_setting_keys_2d, physics_setting_keys_3d,
    PhysicsSettingKey,
};
use unitas_asset::scene_save;
use unitas_asset::unity_yaml::{self, Node, Stream};
use unity_physics_manifest::{PHYSICS_2D_MANAGER_2022_3_KEYS, PHYSICS_MANAGER_2022_3_KEYS};

type TestResult = Result<(), Box<dyn Error>>;

fn fixtures_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("tests")
        .join("fixtures")
        .join("unity_physics_settings")
}

fn temp_dir(name: &str) -> std::io::Result<PathBuf> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let path = std::env::temp_dir().join(format!(
        "unitas_unity_physics_settings_{name}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&path)?;
    Ok(path)
}

/// The settings body of a Unity project-settings asset, e.g. `PhysicsManager`.
fn settings_body<'a>(stream: &'a Stream, names: &[&str]) -> Option<&'a Node> {
    stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| names.iter().find_map(|name| document.root.get(name)))
}

/// Every key of the settings mapping, i.e. the settings the file itself declares.
fn top_level_keys(body: &Node) -> Vec<String> {
    body.as_mapping()
        .map(|entries| entries.iter().map(|(key, _)| key.clone()).collect())
        .unwrap_or_default()
}

fn registry_entry<'a>(
    registry: &'a [PhysicsSettingKey],
    key: &str,
) -> Option<&'a PhysicsSettingKey> {
    registry.iter().find(|entry| entry.names.contains(&key))
}

/// Every key of a real Unity file must be honoured, be a declared gap with a
/// reason, or be reported as an unknown key. Anything else is a hole in the
/// registry and fails the test.
fn assert_every_key_is_classified(
    fixture: &str,
    registry: &[PhysicsSettingKey],
    file_keys: &[String],
    gaps: &[(String, String)],
    unknown_keys: &[String],
) -> TestResult {
    for key in file_keys {
        match registry_entry(registry, key) {
            Some(entry) if entry.honoured => {}
            Some(_) => {
                let gap = gaps
                    .iter()
                    .find(|(gap_key, _)| gap_key == key)
                    .ok_or_else(|| {
                        format!("{fixture}: key {key} is a known gap but is missing from gaps")
                    })?;
                if gap.1.trim().is_empty() {
                    return Err(format!("{fixture}: key {key} has an empty gap reason").into());
                }
            }
            None => {
                if !unknown_keys.iter().any(|unknown| unknown == key) {
                    return Err(format!(
                        "{fixture}: key {key} is neither honoured, nor a gap, nor an unknown key"
                    )
                    .into());
                }
            }
        }
    }
    Ok(())
}

/// A fixture must survive a parse/emit and a parse/save without a single byte
/// changing.
/// `assert!` with the condition first, so a failed expectation keeps its message in the
/// failure output without using a constant-false assertion clippy denies.
fn expect_true(condition: bool, message: &str) {
    assert!(condition, "{message}");
}

fn assert_round_trips_byte_exactly(path: &Path) -> TestResult {
    let raw = fs::read(path)?;
    let stream = unity_yaml::parse_file(path)?;
    let emitted = scene_save::emit_stream(&stream);
    assert_eq!(
        emitted.as_bytes(),
        raw.as_slice(),
        "{} did not round-trip through the emitter",
        path.display()
    );

    let dir = temp_dir("roundtrip")?;
    let out = dir.join(path.file_name().ok_or("fixture has no file name")?);
    scene_save::save_stream(&out, &stream)?;
    assert_eq!(
        fs::read(&out)?,
        raw,
        "{} did not round-trip through the saver",
        path.display()
    );
    fs::remove_dir_all(&dir)?;
    Ok(())
}

#[test]
fn unity_authored_dynamics_manager_v11_classifies_every_key() -> TestResult {
    let path = fixtures_dir().join("DynamicsManager.serializedVersion11.asset");
    let stream = unity_yaml::parse_file(&path)?;
    let settings = parse_physics_manager_stream(&stream)?;
    assert!(parse_physics_manager(&path)?.is_some());

    let body = settings_body(&stream, &["PhysicsManager", "DynamicsManager"])
        .ok_or("fixture has no PhysicsManager body")?;
    let file_keys = top_level_keys(body);
    assert!(!file_keys.is_empty(), "fixture declares no keys");

    let gaps: Vec<(String, String)> = settings
        .gaps
        .iter()
        .map(|gap| (gap.key.clone(), gap.reason.clone()))
        .collect();
    assert_every_key_is_classified(
        "DynamicsManager.serializedVersion11.asset",
        physics_setting_keys_3d(),
        &file_keys,
        &gaps,
        &settings.unknown_keys,
    )?;
    Ok(())
}

#[test]
fn unity_authored_dynamics_manager_v2_classifies_every_key() -> TestResult {
    let path = fixtures_dir().join("DynamicsManager.serializedVersion2.asset");
    let stream = unity_yaml::parse_file(&path)?;
    let settings = parse_physics_manager_stream(&stream)?;
    assert!(parse_physics_manager(&path)?.is_some());

    let body = settings_body(&stream, &["PhysicsManager", "DynamicsManager"])
        .ok_or("fixture has no PhysicsManager body")?;
    let file_keys = top_level_keys(body);
    assert!(!file_keys.is_empty(), "fixture declares no keys");

    let gaps: Vec<(String, String)> = settings
        .gaps
        .iter()
        .map(|gap| (gap.key.clone(), gap.reason.clone()))
        .collect();
    assert_every_key_is_classified(
        "DynamicsManager.serializedVersion2.asset",
        physics_setting_keys_3d(),
        &file_keys,
        &gaps,
        &settings.unknown_keys,
    )?;
    Ok(())
}

#[test]
fn unity_authored_physics2d_settings_v2_classifies_every_key() -> TestResult {
    let path = fixtures_dir().join("Physics2DSettings.serializedVersion2.asset");
    let stream = unity_yaml::parse_file(&path)?;
    let settings = parse_physics2d_settings_stream(&stream)?;
    assert!(parse_physics2d_settings(&path)?.is_some());

    let body = settings_body(&stream, &["Physics2DSettings", "Physics2DManager"])
        .ok_or("fixture has no Physics2DSettings body")?;
    let file_keys = top_level_keys(body);
    assert!(!file_keys.is_empty(), "fixture declares no keys");

    let gaps: Vec<(String, String)> = settings
        .gaps
        .iter()
        .map(|gap| (gap.key.clone(), gap.reason.clone()))
        .collect();
    assert_every_key_is_classified(
        "Physics2DSettings.serializedVersion2.asset",
        physics_setting_keys_2d(),
        &file_keys,
        &gaps,
        &settings.unknown_keys,
    )?;
    Ok(())
}

#[test]
fn unity_authored_physics_settings_round_trip_byte_exactly() -> TestResult {
    for name in [
        "DynamicsManager.serializedVersion11.asset",
        "DynamicsManager.serializedVersion2.asset",
        "Physics2DSettings.serializedVersion2.asset",
    ] {
        assert_round_trips_byte_exactly(&fixtures_dir().join(name))?;
    }
    Ok(())
}

/// Every key the Unity 2022.3 manual manifest lists must be classified by the
/// registry: honoured, or a declared gap with a named reason. The manifest is
/// the documentation-derived evidence recorded in
/// `fixtures/unity_physics_settings/PROVENANCE.md`.
#[test]
fn every_manifest_key_is_classified() {
    let cases = [
        (
            physics_setting_keys_3d(),
            PHYSICS_MANAGER_2022_3_KEYS,
            "DynamicsManager.asset",
        ),
        (
            physics_setting_keys_2d(),
            PHYSICS_2D_MANAGER_2022_3_KEYS,
            "Physics2DSettings.asset",
        ),
    ];
    for (registry, manifest, file) in cases {
        assert!(!manifest.is_empty(), "{file} manifest is empty");
        for key in manifest {
            let entry = registry.iter().find(|entry| entry.names.contains(key));
            expect_true(
                entry.is_some(),
                &format!("{file}: manifest key {key} is missing from the physics setting registry"),
            );
            if let Some(entry) = entry {
                assert_eq!(
                    entry.honoured,
                    entry.reason.is_none(),
                    "{file}: key {key} must state why it is not honoured"
                );
                if let Some(reason) = entry.reason {
                    assert!(
                        !reason.trim().is_empty(),
                        "{file}: key {key} has an empty reason"
                    );
                }
            }
        }
    }
}
