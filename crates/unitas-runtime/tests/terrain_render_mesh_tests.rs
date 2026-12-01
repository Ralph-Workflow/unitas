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
//!
//! Second fixture: `tests/fixtures/project_nav_terrain/Assets/Scenes/NavRenderOffset.unity`
//! - GroundTerrain at (100, 0, 60) referencing the same MeadowData.asset, so
//!   the authored footprint spans x 100..130 and z 60..90.
//! - Main Camera above that terrain center at (115, 80, 75) with the same
//!   rotation and orthographic size, so the same 30×30 footprint lands on the
//!   same screen region as the origin fixture.

use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_core::EntityId;
use unitas_runtime::Runtime;

const SCENE_RELATIVE: &str = "tests/fixtures/project_nav_terrain/Assets/Scenes/NavRender.unity";
const OFFSET_SCENE_RELATIVE: &str =
    "tests/fixtures/project_nav_terrain/Assets/Scenes/NavRenderOffset.unity";
const TERRAIN_NAME: &str = "GroundTerrain";
const FRAME: u32 = 64;
const BACKGROUND: [u8; 4] = [0, 0, 0, 255];
const TERRAIN_RESOLUTION: usize = 3;
const TERRAIN_SIZE: [f64; 3] = [30.0, 40.0, 30.0];
const TERRAIN_QUAD_INDICES: usize = 24;
const TERRAIN_HOLE_QUAD_INDICES: usize = 18;
const EDIT_COUNT: u32 = 5;

fn fixture_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(SCENE_RELATIVE)
}

fn offset_scene_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join(OFFSET_SCENE_RELATIVE)
}

fn entity_by_name(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    runtime
        .find_entity_by_name(name)
        .ok_or_else(|| format!("entity {name} not found in scene graph").into())
}

fn id_at(frame: &unitas_render::CaptureFrame, x: u32, y: u32) -> u32 {
    frame.id_map[(y as usize) * (frame.image.width as usize) + (x as usize)]
}

fn load_scene_runtime(scene: &Path) -> Result<(Runtime, EntityId), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(scene)?;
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

fn load_nav_render_runtime() -> Result<(Runtime, EntityId), Box<dyn Error>> {
    load_scene_runtime(&fixture_scene_path())
}

/// The vertex and index counts of the one live renderable of the terrain.
fn live_mesh_counts(
    runtime: &Runtime,
    terrain: EntityId,
) -> Result<(usize, usize), Box<dyn Error>> {
    let renderable = runtime
        .scene_renderables()
        .into_iter()
        .find(|item| item.entity == terrain)
        .ok_or("live terrain renderable")?;
    Ok((
        renderable.mesh.positions.len(),
        renderable.mesh.indices.len(),
    ))
}

/// The number of live renderables the runtime publishes for the terrain.
fn live_renderable_count(runtime: &Runtime, terrain: EntityId) -> usize {
    runtime
        .scene_renderables()
        .iter()
        .filter(|item| item.entity == terrain)
        .count()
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

#[test]
fn translated_terrain_captures_at_its_authored_world_location() -> Result<(), Box<dyn Error>> {
    let (mut runtime, terrain) = load_scene_runtime(&offset_scene_path())?;

    let frame = runtime.capture_scene_frame(FRAME, FRAME)?;
    let object = frame
        .objects
        .iter()
        .find(|object| object.name == TERRAIN_NAME)
        .ok_or("captured frame missing the translated GroundTerrain object")?;

    // The authored camera looks straight down at the terrain center
    // (115, 0, 75) with an orthographic size of 20, so 40 world units fill
    // the 64 pixel frame and the authored 30 unit footprint covers the
    // central 48 pixels of it.
    assert_eq!(object.bounds.x, 8, "terrain left edge: {:?}", object.bounds);
    assert_eq!(object.bounds.y, 8, "terrain top edge: {:?}", object.bounds);
    assert_eq!(
        object.bounds.width, 48,
        "terrain screen width: {:?}",
        object.bounds
    );
    assert_eq!(
        object.bounds.height, 48,
        "terrain screen height: {:?}",
        object.bounds
    );

    let sample_x = object.bounds.x + object.bounds.width / 2;
    let sample_y = object.bounds.y + object.bounds.height / 2;
    assert_eq!(
        id_at(&frame, sample_x, sample_y),
        object.id,
        "id-map at terrain center must resolve to the captured object"
    );
    assert_ne!(
        frame.image.get_pixel(FRAME / 2, FRAME / 2),
        BACKGROUND,
        "the translated terrain must cover the frame center"
    );

    // The mesh the runtime uploads lives in the entity frame, so the entity
    // transform places the footprint exactly once.
    let (vertices, indices) = live_mesh_counts(&runtime, terrain)?;
    assert_eq!(vertices, TERRAIN_RESOLUTION * TERRAIN_RESOLUTION);
    assert_eq!(indices, TERRAIN_QUAD_INDICES);
    Ok(())
}

#[test]
fn translated_terrain_pixels_change_after_a_height_edit() -> Result<(), Box<dyn Error>> {
    let (mut runtime, terrain) = load_scene_runtime(&offset_scene_path())?;

    let before = runtime.capture_scene_frame(FRAME, FRAME)?;
    assert_ne!(
        before.image.get_pixel(FRAME / 2, FRAME / 2),
        BACKGROUND,
        "the translated terrain must be visible before the height edit"
    );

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
    assert_ne!(
        after.image.as_bytes(),
        before.image.as_bytes(),
        "the height edit must change the captured pixels of the translated terrain"
    );
    assert_ne!(
        after.image.get_pixel(FRAME / 2, FRAME / 2),
        BACKGROUND,
        "the edited terrain must stay visible against the black background"
    );
    Ok(())
}

#[test]
fn repeated_height_edits_keep_one_renderer_record() -> Result<(), Box<dyn Error>> {
    let (mut runtime, terrain) = load_nav_render_runtime()?;
    assert_eq!(
        runtime.renderer_record_count(),
        1,
        "the scene owns exactly one renderer record"
    );

    for edit in 0..EDIT_COUNT {
        runtime
            .terrain()
            .set_heights(terrain, &[([0, 0], 1.0 + f64::from(edit))])?;
        runtime.tick(0.0)?;
        runtime.tick(0.0)?;
    }

    assert_eq!(
        runtime.renderer_record_count(),
        1,
        "a height edit must replace the renderer record instead of adding one"
    );
    assert_eq!(
        live_renderable_count(&runtime, terrain),
        1,
        "the terrain must keep exactly one live renderable"
    );
    Ok(())
}

#[test]
fn terrain_render_stats_describe_the_live_mesh() -> Result<(), Box<dyn Error>> {
    let (mut runtime, terrain) = load_nav_render_runtime()?;

    for edit in 0..EDIT_COUNT {
        runtime
            .terrain()
            .set_heights(terrain, &[([1, 1], 2.0 + f64::from(edit))])?;
        runtime.tick(0.0)?;
        runtime.tick(0.0)?;
    }

    let stats = runtime
        .terrain_render_stats(terrain)
        .ok_or("terrain_render_stats missing after the height edits")?;
    let (vertices, indices) = live_mesh_counts(&runtime, terrain)?;
    assert!(stats.rendered, "a live renderer must draw the terrain");
    assert_eq!(stats.entity, terrain);
    assert_eq!(stats.resolution, TERRAIN_RESOLUTION);
    assert_eq!(stats.size, TERRAIN_SIZE);
    assert_eq!(stats.vertices, vertices);
    assert_eq!(stats.indices, indices);
    assert_eq!(stats.vertices, TERRAIN_RESOLUTION * TERRAIN_RESOLUTION);
    assert_eq!(stats.indices, TERRAIN_QUAD_INDICES);
    Ok(())
}

#[test]
fn rendered_terrain_mesh_keeps_resolution_normals_and_hole_invariants() -> Result<(), Box<dyn Error>>
{
    let (mut runtime, terrain) = load_nav_render_runtime()?;

    let (vertices, indices) = live_mesh_counts(&runtime, terrain)?;
    assert_eq!(vertices, TERRAIN_RESOLUTION * TERRAIN_RESOLUTION);
    assert_eq!(indices, TERRAIN_QUAD_INDICES);

    let flat = vec![0.5_f32; TERRAIN_RESOLUTION * TERRAIN_RESOLUTION];
    assert!(runtime.terrain().set_heights_block(
        terrain,
        0,
        0,
        TERRAIN_RESOLUTION,
        TERRAIN_RESOLUTION,
        &flat
    ));
    runtime.tick(0.0)?;
    runtime.tick(0.0)?;

    let renderable = runtime
        .scene_renderables()
        .into_iter()
        .find(|item| item.entity == terrain)
        .ok_or("live terrain renderable")?;
    for normal in &renderable.mesh.normals {
        assert!(
            (normal.x - 0.0).abs() < 1e-5 && (normal.y - 1.0).abs() < 1e-5,
            "flat terrain must keep up normals, got {normal:?}"
        );
    }

    {
        let world = runtime.terrain_mut();
        let terrain_ref = world.terrain_mut(terrain).ok_or("terrain")?;
        terrain_ref.data().set_hole(0, 0, true);
    }
    runtime.terrain().set_heights(terrain, &[([2, 2], 3.0)])?;
    runtime.tick(0.0)?;
    runtime.tick(0.0)?;

    let (vertices, indices) = live_mesh_counts(&runtime, terrain)?;
    assert_eq!(
        vertices,
        TERRAIN_RESOLUTION * TERRAIN_RESOLUTION,
        "a hole must not remove vertices"
    );
    assert_eq!(
        indices, TERRAIN_HOLE_QUAD_INDICES,
        "a hole must drop exactly one quad"
    );
    Ok(())
}
