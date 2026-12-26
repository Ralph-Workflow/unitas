//! A cooked scene's reverb zone reaches the runtime's audio world as a
//! world-space box the listener's distance drives.

use std::error::Error;

use unitas_asset::cooked_project::default_project;
use unitas_asset::cooked_scene::{CookedNode, CookedScene, scene_digest};
use unitas_asset::cooked_scene_components::CookedAudioReverbZone;
use unitas_runtime::Runtime;

const ZONE_ID: u64 = 7;

fn node(id: u64, name: &str, translation: [f32; 3]) -> CookedNode {
    CookedNode {
        id,
        name: name.to_string(),
        translation,
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    }
}

/// A cooked scene with one reverb zone whose game object sits at
/// (10, 0, 0) and whose box is centered on the game object.
fn cooked_zone_scene() -> CookedScene {
    CookedScene {
        scene_name: String::from("ReverbZone"),
        digest: 0,
        nodes: vec![node(ZONE_ID, "Hall", [10.0, 0.0, 0.0])],
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        rigidbodies_2d: Vec::new(),
        audio: Vec::new(),
        volume_profiles: Vec::new(),
        volumes: Vec::new(),
        reverb_zones: vec![CookedAudioReverbZone {
            entity: ZONE_ID,
            center: [1.0, 2.0, 3.0],
            size: [10.0, 10.0, 10.0],
            min_distance: 2.0,
            max_distance: 40.0,
            mix: 0.75,
            decay_time: 1.5,
            density: 0.5,
            room: 0.0,
            enabled: true,
        }],
        cameras: Vec::new(),
        mesh_renderers: Vec::new(),
        lights: Vec::new(),
        lights_2d: Vec::new(),
        environment: None,
        sprites: Vec::new(),
        particles: Vec::new(),
        trails: Vec::new(),
        animators: Vec::new(),
        nav_agents: Vec::new(),
        nav_obstacles: Vec::new(),
        nav_links: Vec::new(),
        nav_surfaces: Vec::new(),
        terrains: Vec::new(),
        canvases: Vec::new(),
        rect_transforms: Vec::new(),
        ui_elements: Vec::new(),
        layout_groups: Vec::new(),
        content_size_fitters: Vec::new(),
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        tilemaps: Vec::new(),
        cloths: Vec::new(),
        entity_layers: std::collections::BTreeMap::new(),
        project_settings: default_project(),
    }
}

#[test]
fn a_cooked_reverb_zone_registers_with_the_runtime_audio_world() -> Result<(), Box<dyn Error>> {
    let mut scene = cooked_zone_scene();
    scene.digest = scene_digest(&scene);
    let bytes = scene.encode()?;

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&bytes)?;

    let zones = runtime.audio_mut().reverb_zones();
    assert_eq!(zones.len(), 1, "the cooked zone reached the audio world");
    let (entity, zone) = zones[0];
    assert_ne!(entity.as_u64(), 0);
    // The box center is authored in the game object's local space, so it
    // moves with the game object's world transform: the graph holds the
    // node at (10, 0, 0), so the box sits at (11, 2, 3).
    assert_eq!(zone.position, [11.0, 2.0, 3.0]);
    assert_eq!(zone.size, [10.0, 10.0, 10.0]);
    assert_eq!(zone.min_distance, 2.0);
    assert_eq!(zone.max_distance, 40.0);
    assert!(zone.enabled);
    assert!((zone.wet_level - 0.75).abs() < 1e-6);
    Ok(())
}
