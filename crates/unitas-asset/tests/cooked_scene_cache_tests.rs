//! Cross-contract regression: the canonical whole-payload digest producer and
//! the fail-closed cache together cannot alias distinct cooked content or
//! surface invalid cache contents. Exercises only the public asset API.

use std::path::{Path, PathBuf};

use unitas_asset::cooked_scene::{cook_scene_file, scene_digest, CookedScene};
use unitas_asset::cooked_scene_cache::CookedSceneCache;
use unitas_asset::meta::GuidIndex;

const FIXTURE_SCENE: &str = "tests/fixtures/marble_rush_project/Assets/Scenes/Main.unity";
const FIXTURE_ROOT: &str = "tests/fixtures/marble_rush_project";

fn fixture_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_SCENE)
}

fn fixture_index() -> Option<GuidIndex> {
    let root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT);
    GuidIndex::build(&root).ok()
}

fn cache_dir(tag: &str) -> PathBuf {
    let directory = std::env::temp_dir().join(format!(
        "unitas_cooked_scene_cache_contract_{tag}_{}",
        std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&directory);
    directory
}

/// The path the cache hands out for a scene, when it hands one out.
fn verified_path(cache: &CookedSceneCache, scene: &CookedScene) -> Option<PathBuf> {
    cache.verified_payload(scene).map(|(path, _)| path)
}

/// Distinct non-graph baked records must bake distinct identities: a body
/// property beyond entity/layer and a project simulation setting.
fn mutate_body_property(scene: &mut CookedScene) -> Result<(), &'static str> {
    let rigid = scene
        .bodies
        .iter_mut()
        .find_map(|body| body.rigidbody.as_mut())
        .ok_or("fixture carries a rigidbody")?;
    rigid.mass += 1.0;
    Ok(())
}

#[test]
fn distinct_cooked_content_stores_loads_and_reopens_independently(
) -> Result<(), Box<dyn std::error::Error>> {
    let base = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let mut body_variant = base.clone();
    mutate_body_property(&mut body_variant)?;
    body_variant.digest = scene_digest(&body_variant);
    let mut settings_variant = base.clone();
    settings_variant.project_settings.fixed_timestep += 0.005;
    settings_variant.digest = scene_digest(&settings_variant);

    let base_digest = base.digest;
    assert_ne!(base_digest, body_variant.digest);
    assert_ne!(base_digest, settings_variant.digest);
    assert_ne!(body_variant.digest, settings_variant.digest);

    let directory = cache_dir("alias");
    let mut cache = CookedSceneCache::open(&directory);
    let base_path = cache.store(&base)?;
    let body_path = cache.store(&body_variant)?;
    let settings_path = cache.store(&settings_variant)?;
    assert_ne!(base_path, body_path);
    assert_ne!(base_path, settings_path);
    assert_ne!(body_path, settings_path);
    assert_eq!(cache.len(), 3);
    cache.save()?;

    // After reopen, each key returns exactly its own payload.
    let reloaded = CookedSceneCache::open(&directory);
    assert_eq!(reloaded.len(), 3);
    assert_eq!(reloaded.load_payload(base_digest)?, base);
    assert_eq!(reloaded.load_payload(body_variant.digest)?, body_variant);
    assert_eq!(
        reloaded.load_payload(settings_variant.digest)?,
        settings_variant
    );
    assert_eq!(
        verified_path(&reloaded, &body_variant)
            .ok_or("the body variant payload path is a live hit")?,
        body_path
    );

    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn corrupted_and_identity_mismatched_payloads_are_refused() -> Result<(), Box<dyn std::error::Error>>
{
    let scene = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let directory = cache_dir("integrity");
    let mut cache = CookedSceneCache::open(&directory);
    let path = cache.store(&scene)?;
    cache.save()?;

    // Tampered bytes behind a live index entry are a miss.
    let pristine = cache_store_bytes(&directory, scene.digest)?;
    let mut bytes = pristine.clone();
    bytes[0] ^= 0xff;
    std::fs::write(&path, &bytes)?;
    assert!(verified_path(&cache, &scene).is_none());
    assert!(cache.load_payload(scene.digest).is_err());

    // A legacy-style misfiled payload: real Alpha bytes indexed under a key
    // no payload content matches. Rewrite the on-disk index through JSON so
    // the hand-crafted entry survives a reopen.
    std::fs::write(&path, &pristine)?;
    let fake_key: u64 = 0xDEAD_BEEF_0000_0001;
    let index_path = directory.join("cooked-scenes.json");
    let mut index: serde_json::Value = serde_json::from_slice(&std::fs::read(&index_path)?)?;
    let entry = index["entries"][scene.digest.to_string()].clone();
    assert!(!entry.is_null(), "the stored entry is indexed");
    let mut misfiled = entry;
    misfiled["digest"] = serde_json::json!(fake_key);
    index["entries"][fake_key.to_string()] = misfiled;
    std::fs::write(&index_path, serde_json::to_vec(&index)?)?;
    // A legacy misfiling also has the bytes filed under the wrong name. The
    // bytes are intact, so only the identity check can refuse them.
    let impostor_path = directory.join(format!("scene-{fake_key:016x}.ucsn"));
    std::fs::write(&impostor_path, &pristine)?;

    let reopened = CookedSceneCache::open(&directory);
    let mut impostor = scene.clone();
    impostor.digest = fake_key;
    assert_ne!(
        verified_path(&reopened, &impostor),
        Some(impostor_path.clone()),
        "a payload misfiled under a foreign key is never served"
    );
    let Err(error) = reopened.load_payload(fake_key) else {
        return Err("a misfiled payload under a foreign key must not load".into());
    };
    let message = error.to_string();
    assert!(
        message.contains("identity mismatch"),
        "the diagnostic names the identity problem: {message}"
    );

    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

/// The bytes the cache wrote for a digest, re-read from its payload file.
fn cache_store_bytes(directory: &Path, digest: u64) -> Result<Vec<u8>, Box<dyn std::error::Error>> {
    let payload_path = directory.join(format!("scene-{digest:016x}.ucsn"));
    Ok(std::fs::read(payload_path)?)
}

#[test]
fn an_edited_scene_never_serves_the_payload_of_its_former_self(
) -> Result<(), Box<dyn std::error::Error>> {
    let base = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let directory = cache_dir("stale");
    let mut cache = CookedSceneCache::open(&directory);
    let stored = cache.store(&base)?;
    cache.save()?;

    // The scene changed but its digest field still names the old content:
    // the cache must not hand the edited scene the old payload.
    let mut edited = base.clone();
    edited.project_settings.fixed_timestep += 0.005;
    assert_eq!(
        edited.digest, base.digest,
        "the edited scene still carries the old digest field"
    );
    assert_ne!(scene_digest(&edited), base.digest);
    assert!(verified_path(&cache, &edited).is_none());

    let reopened = CookedSceneCache::open(&directory);
    assert!(verified_path(&reopened, &edited).is_none());
    assert_eq!(verified_path(&reopened, &base), Some(stored));

    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn a_misfiled_inner_digest_is_refused_everywhere() -> Result<(), Box<dyn std::error::Error>> {
    let scene = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let directory = cache_dir("misfiled");
    let mut cache = CookedSceneCache::open(&directory);
    cache.store(&scene)?;
    cache.save()?;

    // The entry filed under the scene's own key declares another identity:
    // its inner digest no longer matches the key it is filed under.
    let index_path = directory.join("cooked-scenes.json");
    let mut index: serde_json::Value = serde_json::from_slice(&std::fs::read(&index_path)?)?;
    let entry = index["entries"][scene.digest.to_string()].clone();
    assert!(!entry.is_null(), "the stored entry is indexed");
    index["entries"][scene.digest.to_string()]["digest"] = serde_json::json!(scene.digest ^ 0xFFFF);
    std::fs::write(&index_path, serde_json::to_vec(&index)?)?;

    let reopened = CookedSceneCache::open(&directory);
    assert!(
        reopened.entry(scene.digest).is_none(),
        "a misfiled entry is never handed out"
    );
    assert!(
        verified_path(&reopened, &scene).is_none(),
        "a misfiled entry never serves a payload path"
    );
    let Err(error) = reopened.load_payload(scene.digest) else {
        return Err("a misfiled entry must not load".into());
    };
    let message = error.to_string();
    assert!(
        message.contains("identity mismatch"),
        "the diagnostic names the identity problem: {message}"
    );

    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn prune_bounds_the_cache_and_deletes_the_evicted_payloads(
) -> Result<(), Box<dyn std::error::Error>> {
    let base = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let mut body_variant = base.clone();
    mutate_body_property(&mut body_variant)?;
    body_variant.digest = scene_digest(&body_variant);

    let directory = cache_dir("prune");
    let mut cache = CookedSceneCache::open(&directory);
    let base_path = cache.store(&base)?;
    let body_path = cache.store(&body_variant)?;
    assert_eq!(cache.len(), 2);

    assert_eq!(cache.prune(1)?, 1, "one entry is evicted");
    assert_eq!(cache.len(), 1);
    cache.save()?;

    let (survivor, evicted) = if base.digest < body_variant.digest {
        (body_variant.digest, base.digest)
    } else {
        (base.digest, body_variant.digest)
    };
    let (survivor_path, evicted_path) = if base.digest < body_variant.digest {
        (body_path, base_path)
    } else {
        (base_path, body_path)
    };
    assert!(
        !evicted_path.exists(),
        "the evicted payload file is deleted"
    );
    assert!(survivor_path.exists(), "the surviving payload file stays");

    let reopened = CookedSceneCache::open(&directory);
    assert_eq!(reopened.len(), 1);
    assert!(reopened.load_payload(survivor).is_ok());
    assert!(reopened.load_payload(evicted).is_err());

    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}

#[test]
fn legacy_v1_indexes_open_empty_and_rebuild() -> Result<(), Box<dyn std::error::Error>> {
    let scene = cook_scene_file(&fixture_scene_path(), fixture_index().as_ref())?;
    let directory = cache_dir("legacy");
    let mut cache = CookedSceneCache::open(&directory);
    cache.store(&scene)?;
    cache.save()?;
    assert_eq!(cache.len(), 1);

    // Demote the freshly written index: a legacy index on disk. Every index
    // version older than the current one fails closed instead of serving.
    let index_path = directory.join("cooked-scenes.json");
    let mut index: serde_json::Value = serde_json::from_slice(&std::fs::read(&index_path)?)?;
    for version in [1, 2] {
        index["format_version"] = serde_json::json!(version);
        std::fs::write(&index_path, serde_json::to_vec(&index)?)?;

        let reopened = CookedSceneCache::open(&directory);
        assert!(
            reopened.is_empty(),
            "a v{version} index retires, it never serves"
        );
        assert!(reopened.load_payload(scene.digest).is_err());
    }

    let _ = std::fs::remove_dir_all(&directory);
    Ok(())
}
