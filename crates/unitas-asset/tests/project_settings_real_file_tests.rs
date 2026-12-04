//! The `m_DefaultMaxDepenetrationVelocity` handling must hold on the real
//! Unity-authored project settings of the sample project, not only on settings
//! files a test wrote.
//!
//! The fixture is `samples/marble-rush/ProjectSettings/DynamicsManager.asset`,
//! a Unity `PhysicsManager` document at `serializedVersion: 13`. The file does
//! not declare `m_DefaultMaxDepenetrationVelocity`, so Unity's semantics give
//! the engine default (10 m/s) and no diagnostic at all.

use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_asset::project_settings::{
    parse_physics_manager, physics3d_setting_diagnostics, PhysicsProjectSettings,
};
use unitas_asset::unity_yaml::{self, Node};

type TestResult<T = ()> = Result<T, Box<dyn Error>>;

const SAMPLE_SETTINGS_RELATIVE: &str =
    "../../samples/marble-rush/ProjectSettings/DynamicsManager.asset";
const MAX_DEPENETRATION_KEY: &str = "m_DefaultMaxDepenetrationVelocity";

fn sample_settings_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SAMPLE_SETTINGS_RELATIVE)
}

/// The `PhysicsManager` body of the settings file, read out of the file.
fn physics_manager_body(path: &Path) -> TestResult<Node> {
    let stream = unity_yaml::parse_file(path)?;
    stream
        .documents
        .iter()
        .filter(|document| !document.stripped)
        .find_map(|document| {
            document
                .root
                .get("PhysicsManager")
                .or_else(|| document.root.get("DynamicsManager"))
        })
        .cloned()
        .ok_or_else(|| "the settings file must hold a PhysicsManager document".into())
}

#[test]
fn the_real_settings_file_is_a_unity_physics_manager() -> TestResult {
    let path = sample_settings_path();
    assert!(path.exists(), "missing {}", path.display());
    let raw = fs::read_to_string(&path)?;
    assert!(
        raw.starts_with("%YAML 1.1"),
        "the file must be a Unity YAML file"
    );
    let body = physics_manager_body(&path)?;
    assert_eq!(
        body.get("serializedVersion").and_then(Node::as_i64),
        Some(13),
        "the file must be the Unity 2022.3 PhysicsManager at serializedVersion 13"
    );
    Ok(())
}

#[test]
fn the_real_settings_file_declares_no_max_depenetration_velocity() -> TestResult {
    let path = sample_settings_path();
    let raw = fs::read_to_string(&path)?;
    assert!(
        !raw.contains(MAX_DEPENETRATION_KEY),
        "the file must not declare {MAX_DEPENETRATION_KEY}"
    );
    let body = physics_manager_body(&path)?;
    assert!(
        body.get(MAX_DEPENETRATION_KEY).is_none(),
        "the file must not declare {MAX_DEPENETRATION_KEY}"
    );
    Ok(())
}

#[test]
fn the_real_settings_file_defaults_the_max_depenetration_velocity() -> TestResult {
    let path = sample_settings_path();
    let settings = parse_physics_manager(&path)?.ok_or("the settings file must parse")?;

    assert_eq!(
        settings.default_max_depenetration_velocity, 10.0,
        "an absent key takes the engine default"
    );
    assert_eq!(
        settings.default_max_depenetration_velocity,
        PhysicsProjectSettings::default().default_max_depenetration_velocity,
        "an absent key takes the engine default"
    );
    assert!(
        settings
            .default_max_depenetration_velocity_diagnostic
            .is_none(),
        "an absent key is not a problem and must not be diagnosed"
    );
    assert!(
        !settings
            .gaps
            .iter()
            .any(|gap| gap.key == MAX_DEPENETRATION_KEY),
        "an absent key is not a gap"
    );
    assert!(
        !settings
            .unknown_keys
            .iter()
            .any(|key| key == MAX_DEPENETRATION_KEY),
        "an absent key is not an unknown key"
    );
    let diagnostics = physics3d_setting_diagnostics(&settings);
    assert!(
        !diagnostics
            .iter()
            .any(|diagnostic| diagnostic.issue.contains(MAX_DEPENETRATION_KEY)),
        "an absent key must not be reported by the settings diagnostics"
    );
    Ok(())
}

#[test]
fn the_real_settings_file_keeps_its_honoured_values() -> TestResult {
    let path = sample_settings_path();
    let settings = parse_physics_manager(&path)?.ok_or("the settings file must parse")?;

    assert_eq!(settings.gravity, [0.0, -9.81, 0.0]);
    assert_eq!(settings.bounce_threshold, 2.0);
    assert_eq!(settings.default_contact_offset, 0.01);
    assert_eq!(settings.sleep_threshold, 0.005);
    assert_eq!(settings.default_max_angular_speed, 7.0);
    Ok(())
}
