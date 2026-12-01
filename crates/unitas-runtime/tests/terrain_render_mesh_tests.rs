//! Plan U-6: rendered terrain is proven through `capture_scene_frame`.
//!
//! Fixture: `tests/fixtures/project_nav_terrain/Assets/Scenes/NavRender.unity`
//! - GroundTerrain at the origin referencing MeadowData.asset
//!   (guid 90000000000000000000000000000099), heightmap resolution 3,
//!   size (30, 40, 30).
//! - Main Camera above the terrain center at (15, 80, 15), pitched to look
//!   straight down (+Z local → −Y world), orthographic size 20, black
//!   background. The 30×30 footprint therefore fills the central 75% of a
//!   square capture (roughly pixels 8..56 on a 64×64 frame).

use std::error::Error;
use std::path::PathBuf;

use unitas_core::EntityId;
use unitas_runtime::Runtime;

const SCENE_RELATIVE: &str = "tests/fixtures/project_nav_terrain/Assets/Scenes/NavRender.unity";
const TERRAIN_NAME: &str = "GroundTerrain";
const FRAME: u32 = 64;
const BACKGROUND: [u8; 4] = [0, 0, 0, 255];

fn fixture_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SCENE_RELATIVE)
}

fn entity_by_name(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    runtime
        .find_entity_by_name(name)
        .ok_or_else(|| format!("entity {name} not found in scene graph").into())
}

fn id_at(frame: &unitas_render::CaptureFrame, x: u32, y: u32) -> u32 {
    frame.id_map[(y as usize) * (frame.image.width as usize) + (x as usize)]
}

fn load_nav_render_runtime() -> Result<(Runtime, EntityId), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&fixture_scene_path())?;
    let terrain = entity_by_name(&runtime, TERRAIN_NAME)?;
    assert!(
        runtime.terrain().has_terrain(terrain),
        "scene terrain missing from the terrain world"
    );
    assert!(
        runtime
            .scene_renderables()
            .iter()
            .any(|item| item.entity == terrain),
        "terrain must publish a scene renderable at load"
    );
    Ok((runtime, terrain))
}

#[test]
fn capture_shows_terrain_entity_at_non_origin_screen_bounds() -> Result<(), Box<dyn Error>> {
    let (mut runtime, terrain) = load_nav_render_runtime()?;

    let frame = runtime.capture_scene_frame(FRAME, FRAME)?;
    assert_eq!(frame.id_map.len(), (FRAME * FRAME) as usize);

    let object = frame
        .objects
        .iter()
        .find(|object| object.name == TERRAIN_NAME)
        .ok_or("captured frame missing GroundTerrain object")?;
    assert!(
        object.bounds.width > 0 && object.bounds.height > 0,
        "terrain screen bounds must be non-empty: {:?}",
        object.bounds
    );
    assert!(
        object.bounds.x > 0 && object.bounds.y > 0,
        "top-down ortho fixture must place terrain away from the origin corner: {:?}",
        object.bounds
    );
    assert!(
        object.bounds.x + object.bounds.width < FRAME
            && object.bounds.y + object.bounds.height < FRAME,
        "terrain must stay inside the known central screen region: {:?}",
        object.bounds
    );

    let sample_x = object.bounds.x + object.bounds.width / 2;
    let sample_y = object.bounds.y + object.bounds.height / 2;
    assert_eq!(
        id_at(&frame, sample_x, sample_y),
        object.id,
        "id-map at terrain center must resolve to the captured object"
    );

    let center = frame.image.get_pixel(FRAME / 2, FRAME / 2);
    assert_ne!(
        center, BACKGROUND,
        "terrain pixels at frame center must differ from the camera background"
    );
    assert_eq!(
        frame.image.get_pixel(0, 0),
        BACKGROUND,
        "frame corner must remain the authored black background"
    );

    let stats = runtime
        .terrain_render_stats(terrain)
        .ok_or("terrain_render_stats missing after load")?;
    assert!(stats.rendered);
    assert_eq!(stats.vertices, 9);
    Ok(())
}

#[test]
fn set_heights_then_tick_changes_captured_terrain_pixels() -> Result<(), Box<dyn Error>> {
    let (mut runtime, terrain) = load_nav_render_runtime()?;

    let before = runtime.capture_scene_frame(FRAME, FRAME)?;
    let before_center = before.image.get_pixel(FRAME / 2, FRAME / 2);
    assert_ne!(
        before_center, BACKGROUND,
        "baseline capture must already show terrain pixels"
    );

    // Flatten the authored slope to a tall plateau so normals (and therefore
    // lit plain-material shading) change under the same camera.
    let resolution = runtime
        .terrain()
        .resolution(terrain)
        .ok_or("terrain resolution missing")?;
    let flat = vec![35.0_f32; resolution[0] * resolution[1]];
    assert!(
        runtime
            .terrain()
            .set_heights_block(terrain, 0, 0, resolution[0], resolution[1], &flat),
        "set_heights_block must accept the full heightmap"
    );
    runtime.tick(0.0)?;
    runtime.tick(0.0)?;

    let after = runtime.capture_scene_frame(FRAME, FRAME)?;
    let after_center = after.image.get_pixel(FRAME / 2, FRAME / 2);
    assert_ne!(
        after.image.as_bytes(),
        before.image.as_bytes(),
        "set_heights + tick must change the captured frame; before_center={before_center:?}, after_center={after_center:?}"
    );
    assert_ne!(
        after_center, BACKGROUND,
        "raised terrain must remain visible against the black background"
    );

    let object = after
        .objects
        .iter()
        .find(|object| object.name == TERRAIN_NAME)
        .ok_or("post-height capture missing GroundTerrain object")?;
    assert!(object.bounds.width > 0 && object.bounds.height > 0);
    Ok(())
}
