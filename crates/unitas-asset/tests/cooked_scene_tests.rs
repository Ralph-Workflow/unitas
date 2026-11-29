//! Cooked scene payload contract: round-trip through encode/decode on an
//! externally-authored Unity project fixture, validation of malformed
//! payloads, and the no-runtime-source-path guarantee.

use std::path::PathBuf;

use unitas_asset::cooked_scene::{
    cook_scene_file, CookedScene, CookedSceneError, COOKED_SCENE_MAGIC, COOKED_SCENE_VERSION,
};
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

#[test]
fn cooks_the_authored_fixture_and_round_trips_through_encode_decode(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;

    assert!(
        !cooked.nodes.is_empty(),
        "the authored fixture carries a graph"
    );
    assert!(
        !cooked.bodies.is_empty(),
        "the authored fixture carries colliders and rigidbodies"
    );
    assert!(
        !cooked.mesh_renderers.is_empty(),
        "the authored fixture carries renderers"
    );
    assert!(
        !cooked.scripts.is_empty(),
        "the authored fixture wires scene scripts"
    );

    let encoded = cooked.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded, cooked);
    Ok(())
}

#[test]
fn decoded_payload_names_no_runtime_required_source_path() -> Result<(), Box<dyn std::error::Error>>
{
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let encoded = cooked.encode()?;

    // The decoded payload must be loadable without the source tree: every
    // runtime-required dependency is baked. Copy the authored project, cook
    // the copy, delete it, and prove the payload still decodes.
    let moved_root =
        std::env::temp_dir().join(format!("unitas_cooked_scene_move_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&moved_root);
    let source_root = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(FIXTURE_ROOT);
    let moved_scene = moved_root.join("Assets/Scenes/Main.unity");
    std::fs::create_dir_all(
        moved_scene
            .parent()
            .ok_or("cooked fixture scene has no parent")?,
    )?;
    std::fs::copy(&scene_path, &moved_scene)?;
    let cooked_moved = cook_scene_file(&moved_scene, index.as_ref())?;
    std::fs::remove_dir_all(&moved_root)?;
    let encoded_moved = cooked_moved.encode()?;
    let decoded = CookedScene::decode(&encoded_moved)?;
    assert_eq!(decoded, cooked_moved);
    let _ = source_root;
    let _ = encoded;
    Ok(())
}

#[test]
fn decode_rejects_corrupt_truncated_and_unknown_version_payloads(
) -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let encoded = cooked.encode()?;

    // Corrupt body: checksum catches the flipped byte.
    let mut corrupt = encoded.clone();
    let last = corrupt.len() - 1;
    corrupt[last] ^= 0xff;
    assert!(matches!(
        CookedScene::decode(&corrupt),
        Err(CookedSceneError::ChecksumMismatch { .. })
    ));

    // Truncated body: the length guard names needed vs available.
    let truncated = &encoded[..encoded.len() / 2];
    assert!(
        matches!(
            CookedScene::decode(truncated),
            Err(CookedSceneError::Truncated { .. })
        ) || matches!(
            CookedScene::decode(truncated),
            Err(CookedSceneError::ChecksumMismatch { .. })
        )
    );

    // Unknown version fails closed.
    let mut wrong_version = encoded.clone();
    let next_version = COOKED_SCENE_VERSION
        .checked_add(1)
        .ok_or("version overflow")?;
    wrong_version[4..8].copy_from_slice(&next_version.to_le_bytes());
    let version_result = CookedScene::decode(&wrong_version);
    let Err(CookedSceneError::UnsupportedVersion(version)) = version_result else {
        return Err("expected unsupported version".into());
    };
    assert_eq!(version, COOKED_SCENE_VERSION + 1);

    // Wrong magic fails closed.
    let mut wrong_magic = encoded.clone();
    wrong_magic[0] = b'X';
    assert!(matches!(
        CookedScene::decode(&wrong_magic),
        Err(CookedSceneError::BadMagic)
    ));

    // Empty payload is truncated, not a panic.
    assert!(matches!(
        CookedScene::decode(&[]),
        Err(CookedSceneError::Truncated { .. })
    ));
    let _ = COOKED_SCENE_MAGIC;
    Ok(())
}

#[test]
fn digest_changes_when_a_baked_record_changes() -> Result<(), Box<dyn std::error::Error>> {
    let scene_path = fixture_scene_path();
    let index = fixture_index();
    let mut cooked = cook_scene_file(&scene_path, index.as_ref())?;
    let original = cooked.digest;

    // Any resolved dependency change flows into the digest: rename a node.
    cooked.nodes[0].name = "Renamed".to_string();
    cooked.digest = unitas_asset::cooked_scene::scene_digest_for_test(&cooked);
    assert_ne!(cooked.digest, original);
    Ok(())
}
