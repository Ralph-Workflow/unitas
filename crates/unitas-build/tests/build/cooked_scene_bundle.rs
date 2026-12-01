use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

use unitas_build::cooked::{
    cook_scene_file, scene_digest, CookedScene, CookedSceneManifest, GuidIndex, COOKED_DIR_NAME,
    COOKED_SCENE_MANIFEST_FILENAME,
};
use unitas_build::{sample::marble_rush_scene_yaml, stage_bundle_for_host, BuildConfiguration};

static TEMP_COUNTER: AtomicU64 = AtomicU64::new(0);

fn temp_dir(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let id = TEMP_COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!(
        "unitas_build_cooked_scene_test_{label}_{}_{id}",
        std::process::id()
    ));
    if dir.exists() {
        fs::remove_dir_all(&dir)?;
    }
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// The same scene with one baked record changed, so the cooker produces a
/// different payload.
fn changed_scene_yaml() -> String {
    marble_rush_scene_yaml().replace("m_Name: PlayerBall", "m_Name: PlayerBallChanged")
}

/// The digest, the staged payload file name, and the payload bytes of the
/// cooked scene the bundle carries.
fn staged_scene_payload(
    bundle_dir: &Path,
) -> Result<(u64, String, Vec<u8>), Box<dyn std::error::Error>> {
    let cooked_dir = bundle_dir.join(COOKED_DIR_NAME);
    assert!(cooked_dir.join(COOKED_SCENE_MANIFEST_FILENAME).is_file());
    let manifest = CookedSceneManifest::load_from_dir(&cooked_dir)
        .ok_or("expected a cooked scene manifest in the bundle")?;
    let entry = manifest
        .get_by_scene_path("Assets/Scenes/CookedScene.unity")
        .ok_or("expected the staged scene in the cooked scene manifest")?;
    let payload_path = cooked_dir.join(&entry.payload_path);
    assert!(payload_path.is_file());
    let bytes = fs::read(&payload_path)?;
    let decoded = CookedScene::decode(&bytes)?;
    assert_eq!(decoded.digest, entry.digest);
    assert_eq!(scene_digest(&decoded), entry.digest);
    Ok((entry.digest, entry.payload_path.clone(), bytes))
}

fn write_scene(project_root: &Path, content: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
    let scenes_dir = project_root.join("Assets").join("Scenes");
    fs::create_dir_all(&scenes_dir)?;
    let scene_path = scenes_dir.join("CookedScene.unity");
    fs::write(&scene_path, content)?;
    Ok(scene_path)
}

fn in_default_gate() -> bool {
    std::env::var_os("UNITAS_GATE_ROOT_PID").is_some()
}

#[test]
fn staged_bundle_carries_the_cooked_scene_payload_under_its_canonical_digest(
) -> Result<(), Box<dyn std::error::Error>> {
    if in_default_gate() {
        eprintln!(
            "skipping: stage/cook proof under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let workspace = temp_dir("cooked_scene_bundle")?;
    let project_root = workspace.join("project");
    let scene_path = write_scene(&project_root, marble_rush_scene_yaml())?;

    let config = BuildConfiguration::for_host(vec![scene_path.clone()], "CookedSceneGame");
    let bundle_dir = workspace.join("scene_bundle");
    stage_bundle_for_host(&config, &bundle_dir, None)?;

    let (staged_digest, staged_name, staged_bytes) = staged_scene_payload(&bundle_dir)?;
    assert_eq!(
        staged_name,
        format!("scene-{staged_digest:016x}.ucsn"),
        "the payload is filed under its canonical digest"
    );

    // The staged payload is the one the cooker produces for this scene.
    let index = GuidIndex::build(&project_root)?;
    let cooked = cook_scene_file(&scene_path, Some(&index))?;
    assert_eq!(scene_digest(&cooked), staged_digest);
    assert_eq!(cooked.encode()?, staged_bytes);

    fs::remove_dir_all(&workspace)?;
    Ok(())
}

#[test]
fn a_changed_scene_recooks_to_a_different_digest_and_payload(
) -> Result<(), Box<dyn std::error::Error>> {
    if in_default_gate() {
        eprintln!(
            "skipping: stage/cook proof under the default gate; run standalone for the full proof"
        );
        return Ok(());
    }
    let workspace = temp_dir("cooked_scene_changed")?;
    let project_root = workspace.join("project");
    let scene_path = write_scene(&project_root, marble_rush_scene_yaml())?;

    let config = BuildConfiguration::for_host(vec![scene_path.clone()], "CookedSceneGame");
    let first_bundle = workspace.join("scene_bundle_first");
    stage_bundle_for_host(&config, &first_bundle, None)?;
    let (first_digest, first_name, first_bytes) = staged_scene_payload(&first_bundle)?;

    fs::write(&scene_path, changed_scene_yaml())?;
    let second_bundle = workspace.join("scene_bundle_second");
    stage_bundle_for_host(&config, &second_bundle, None)?;
    let (second_digest, second_name, second_bytes) = staged_scene_payload(&second_bundle)?;

    assert_ne!(first_digest, second_digest);
    assert_ne!(first_name, second_name);
    assert_ne!(first_bytes, second_bytes);

    // The changed scene cooks through the same public path to the digest the
    // second bundle carries.
    let index = GuidIndex::build(&project_root)?;
    let cooked = cook_scene_file(&scene_path, Some(&index))?;
    assert_eq!(scene_digest(&cooked), second_digest);

    fs::remove_dir_all(&workspace)?;
    Ok(())
}
