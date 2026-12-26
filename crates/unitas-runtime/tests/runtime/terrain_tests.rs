use unitas_asset::cooked_project::default_project;
use unitas_asset::cooked_scene::{
    CookedDetailPatch, CookedDetailPrototype, CookedNode, CookedScene, CookedTerrain,
    CookedTerrainLayer, CookedTreeInstance, CookedTreePrototype, scene_digest,
};
use unitas_core::EntityId;
use unitas_physics::navigation::NavMeshBuildSettings;
use unitas_physics::terrain::{
    DetailInstance, DetailPrototype, TerrainBody, TerrainData, TerrainError, TreeInstance,
    TreePrototype, WindZone,
};
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, PhysicsError, Shape, World};
use unitas_runtime::Runtime;
use unitas_runtime::terrain::{TerrainRuntimeError, TerrainWorld, far_position_impact};

type TestResult = Result<(), Box<dyn std::error::Error>>;

const TERRAIN_SIZE: [f64; 3] = [30.0, 10.0, 30.0];
const RESOLUTION: usize = 3;
const FLAT_HEIGHT: f64 = 5.0;
const HOLE_CELL_CENTRE: [f64; 3] = [-10.0, FLAT_HEIGHT, -10.0];

fn flat_data(resolution: usize, size: [f64; 3], height: f64) -> Result<TerrainData, TerrainError> {
    let data = TerrainData::new(resolution, size)?;
    let mut updates = Vec::new();
    for row in 0..resolution {
        for column in 0..resolution {
            updates.push(([column, row], height));
        }
    }
    data.set_heights(&updates);
    Ok(data)
}

fn sphere_desc(position: [f64; 3], radius: f64) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 1.0,
        velocity: [0.0; 3],
        use_gravity: false,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Sphere { radius }),
        layer: 0,
        role: BodyRole::Dynamic,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
    }
}

fn falling_sphere_desc(position: [f64; 3], radius: f64) -> BodyDesc {
    BodyDesc {
        use_gravity: true,
        ..sphere_desc(position, radius)
    }
}

fn body_position(world: &World, entity: EntityId) -> Result<[f64; 3], PhysicsError> {
    match world.position(entity) {
        Some(position) => Ok(position),
        None => Err(PhysicsError::InvalidBody(entity)),
    }
}

#[test]
fn set_heights_is_visible_to_every_terrain_using_the_shared_data() -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    let mut terrains = TerrainWorld::new();
    let first = EntityId::new(1);
    let second = EntityId::new(2);
    terrains.register_terrain(first, &data, [0.0, 0.0, 0.0])?;
    terrains.register_terrain(second, &data, [100.0, 0.0, 0.0])?;

    terrains.set_heights(first, &[([0, 0], 7.5)])?;

    assert_eq!(terrains.height_at(first, HOLE_CELL_CENTRE), Some(7.5));
    assert_eq!(
        terrains.height_at(
            second,
            [100.0 + HOLE_CELL_CENTRE[0], 0.0, HOLE_CELL_CENTRE[2]]
        ),
        Some(7.5)
    );
    assert_eq!(
        terrains.height_at(
            second,
            [100.0 + HOLE_CELL_CENTRE[0], 0.0, HOLE_CELL_CENTRE[2]]
        ),
        terrains.height_at(first, HOLE_CELL_CENTRE)
    );
    let shared_height = terrains
        .terrain(first)
        .map(|terrain| terrain.data().height_at(0, 0));
    assert_eq!(shared_height, Some(7.5));
    Ok(())
}

#[test]
fn terrain_height_and_normal_agree_with_the_registered_heightfield_collider() -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    let mut runtime = Runtime::new()?;
    let terrain_entity = EntityId::new(3);
    runtime
        .terrain_mut()
        .register_terrain(terrain_entity, &data, [0.0, 0.0, 0.0])?;

    let body_entity = EntityId::new(9);
    let radius = 0.5;
    runtime.physics_mut().world_3d_mut().add_body(
        body_entity,
        sphere_desc([0.0, FLAT_HEIGHT + 0.25, 0.0], radius),
    )?;
    runtime.terrain_mut().register_heightfield(
        terrain_entity,
        TerrainBody::new(body_entity, Shape::Sphere { radius }),
    )?;

    for _ in 0..120 {
        runtime.tick(1.0 / 60.0)?;
    }

    let resting = body_position(runtime.physics_mut().world_3d(), body_entity)?[1];
    assert!(
        (resting - (FLAT_HEIGHT + radius)).abs() < 0.05,
        "the body did not rest on the terrain collider: {resting}"
    );
    assert_eq!(
        runtime.terrain().height_at(terrain_entity, [0.0, 0.0, 0.0]),
        Some(FLAT_HEIGHT)
    );
    assert_eq!(
        runtime.terrain().normal_at(terrain_entity, [0.0, 0.0, 0.0]),
        Some([0.0, 1.0, 0.0])
    );
    Ok(())
}

#[test]
fn terrain_hole_cell_is_reported_and_blocks_the_heightfield_collider() -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    data.set_hole(0, 0, true);
    let mut runtime = Runtime::new()?;
    let terrain_entity = EntityId::new(4);
    runtime
        .terrain_mut()
        .register_terrain(terrain_entity, &data, [0.0, 0.0, 0.0])?;

    let body_entity = EntityId::new(10);
    let solid_entity = EntityId::new(12);
    let radius = 0.5;
    let resting = [HOLE_CELL_CENTRE[0], FLAT_HEIGHT + 0.25, HOLE_CELL_CENTRE[2]];
    let solid = [0.0, FLAT_HEIGHT + 0.25, 0.0];
    runtime
        .physics_mut()
        .world_3d_mut()
        .add_body(body_entity, falling_sphere_desc(resting, radius))?;
    runtime
        .physics_mut()
        .world_3d_mut()
        .add_body(solid_entity, falling_sphere_desc(solid, radius))?;
    runtime.terrain_mut().register_heightfield(
        terrain_entity,
        TerrainBody::new(body_entity, Shape::Sphere { radius }),
    )?;
    runtime.terrain_mut().register_heightfield(
        terrain_entity,
        TerrainBody::new(solid_entity, Shape::Sphere { radius }),
    )?;

    for _ in 0..120 {
        runtime.tick(1.0 / 60.0)?;
    }

    assert!(runtime.terrain().is_hole(terrain_entity, HOLE_CELL_CENTRE));
    let hole_position = body_position(runtime.physics_mut().world_3d(), body_entity)?;
    assert!(
        hole_position[1] < FLAT_HEIGHT,
        "the body did not fall through the holed cell: {hole_position:?}"
    );
    let solid_position = body_position(runtime.physics_mut().world_3d(), solid_entity)?;
    assert!(
        (solid_position[1] - (FLAT_HEIGHT + radius)).abs() < 0.05,
        "the body over solid ground is not supported: {solid_position:?}"
    );
    Ok(())
}

#[test]
fn set_heights_raises_the_terrain_and_lifts_the_resting_body() -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    let mut runtime = Runtime::new()?;
    let terrain_entity = EntityId::new(21);
    runtime
        .terrain_mut()
        .register_terrain(terrain_entity, &data, [0.0, 0.0, 0.0])?;
    let body_entity = EntityId::new(22);
    let radius = 0.5;
    runtime.physics_mut().world_3d_mut().add_body(
        body_entity,
        falling_sphere_desc([0.0, FLAT_HEIGHT + 0.25, 0.0], radius),
    )?;
    for _ in 0..120 {
        runtime.tick(1.0 / 60.0)?;
    }
    let resting = body_position(runtime.physics_mut().world_3d(), body_entity)?[1];
    assert!(
        (resting - (FLAT_HEIGHT + radius)).abs() < 0.05,
        "the body did not rest on the terrain collider: {resting}"
    );
    assert!(runtime.terrain().set_heights_block(
        terrain_entity,
        0,
        0,
        RESOLUTION,
        RESOLUTION,
        &[0.505; RESOLUTION * RESOLUTION]
    ));
    for _ in 0..120 {
        runtime.tick(1.0 / 60.0)?;
    }
    let raised = body_position(runtime.physics_mut().world_3d(), body_entity)?[1];
    assert!(
        raised > resting,
        "the raised terrain did not lift the resting body: {raised}"
    );
    Ok(())
}

#[test]
fn terrain_far_position_helper_names_the_systems_that_must_update_a_distant_object() -> TestResult {
    let distant = far_position_impact([100_000.0, 0.0, 0.0]);

    assert!(distant.exceeds_threshold);
    assert_eq!(distant.threshold, 100_000.0);
    assert!(
        distant
            .affected_systems
            .iter()
            .any(|system| system.contains("physics"))
    );
    assert!(
        distant
            .affected_systems
            .iter()
            .any(|system| system.contains("rendering"))
    );
    assert!(
        distant
            .affected_systems
            .iter()
            .any(|system| system.contains("navigation"))
    );

    let near = far_position_impact([10.0, 0.0, 0.0]);

    assert!(!near.exceeds_threshold);
    assert!(near.affected_systems.is_empty());
    Ok(())
}

#[test]
fn terrain_registration_rejects_duplicate_and_unknown_entities() -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    let mut terrains = TerrainWorld::new();
    let entity = EntityId::new(5);
    let unknown = EntityId::new(6);
    terrains.register_terrain(entity, &data, [0.0, 0.0, 0.0])?;

    assert_eq!(
        terrains.register_terrain(entity, &data, [0.0, 0.0, 0.0]),
        Err(TerrainRuntimeError::DuplicateTerrain(entity))
    );
    assert_eq!(
        terrains.set_heights(unknown, &[([0, 0], 1.0)]),
        Err(TerrainRuntimeError::UnknownTerrain(unknown))
    );
    assert_eq!(
        terrains.register_heightfield(
            unknown,
            TerrainBody::new(EntityId::new(11), Shape::Sphere { radius: 0.5 })
        ),
        Err(TerrainRuntimeError::UnknownTerrain(unknown))
    );

    assert!(terrains.remove_terrain(entity).is_some());
    assert_eq!(terrains.height_at(entity, [0.0, 0.0, 0.0]), None);
    assert_eq!(
        terrains.set_heights(entity, &[([0, 0], 1.0)]),
        Err(TerrainRuntimeError::UnknownTerrain(entity))
    );
    Ok(())
}

#[test]
fn env_001_story_11_12_16_runtime_terrain_raycast_holes_wind_zone_and_instanced_draw() -> TestResult
{
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    data.set_hole(0, 0, true);
    let creator_proto = data.add_tree_prototype(TreePrototype::tree_creator("TreeCreator_Oak", 3));
    let speedtree_proto = data.add_tree_prototype(TreePrototype::speed_tree_8("SpeedTree8_Fir", 4));
    data.set_tree_instances(&[
        TreeInstance {
            prototype: creator_proto,
            normalized_position: [0.5, 0.5],
            height_offset: 0.0,
            rotation_y: 0.0,
            scale: 1.0,
        },
        TreeInstance {
            prototype: speedtree_proto,
            normalized_position: [0.8, 0.8],
            height_offset: 0.0,
            rotation_y: 0.25,
            scale: 1.2,
        },
    ]);
    data.add_detail_prototype(DetailPrototype::instanced_grass("RuntimeMeadowGrass"));
    data.set_detail_instances(&[DetailInstance {
        prototype: 0,
        normalized_position: [0.5, 0.5],
        height_offset: 0.0,
        scale: 1.0,
    }]);

    let mut terrains = TerrainWorld::new();
    let terrain_id = EntityId::new(20);
    let wind_id = EntityId::new(21);
    terrains.register_terrain(terrain_id, &data, [0.0, 0.0, 0.0])?;
    terrains.register_wind_zone(wind_id, WindZone::directional([1.0, 0.0, 0.0], 2.5, 0.4));

    assert!(
        terrains
            .raycast(
                terrain_id,
                [HOLE_CELL_CENTRE[0], 15.0, HOLE_CELL_CENTRE[2]],
                [0.0, -1.0, 0.0],
                30.0
            )
            .is_none(),
        "ENV-001 Story 11: runtime terrain raycast passes through hole cell"
    );
    let solid_hit = terrains
        .raycast(terrain_id, [0.0, 15.0, 0.0], [0.0, -1.0, 0.0], 30.0)
        .ok_or("ENV-001 Story 11: expected runtime terrain raycast hit on solid cell")?;
    assert!((solid_hit.point[1] - FLAT_HEIGHT).abs() < 1e-6);

    let wind_report = terrains.evaluate_wind(terrain_id, wind_id, 0.25)?;
    assert_eq!(wind_report.trees.len(), 2);
    assert!(
        wind_report.trees[0].bend_offset[0] > 0.1,
        "ENV-001 Story 12: runtime WindZone bends Tree Creator tree"
    );
    assert!(
        wind_report.trees[1].wind_excluded,
        "ENV-001 Story 12/16: SpeedTree 8 wind animation is reported as excluded"
    );
    assert_eq!(wind_report.details.len(), 1);
    assert!(
        wind_report.details[0].wave_offset[0].abs() > 0.01,
        "ENV-001 Story 12: runtime WindZone waves terrain grass"
    );

    let draw_data = terrains.instanced_draw_data(terrain_id)?;
    assert!(draw_data.draw_instanced);
    assert_eq!(
        draw_data.material_shader,
        "Universal Render Pipeline/Terrain/Lit"
    );
    assert_eq!(draw_data.tree_batches[1].lod_count, 4);
    assert!(draw_data.detail_batches[0].use_instancing);
    Ok(())
}

const PROBE_SCENE: &str = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &100\nGameObject:\n  m_Name: Probe\n  m_Layer: 0\n--- !u!4 &101\nTransform:\n  m_GameObject: {fileID: 100}\n  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}\n  m_LocalPosition: {x: 0.5, y: 0, z: 0.5}\n  m_LocalScale: {x: 1, y: 1, z: 1}\n  m_Children: []\n  m_Father: {fileID: 0}\n";

fn load_probe_runtime(name: &str) -> Result<Runtime, Box<dyn std::error::Error>> {
    let temp_dir =
        std::env::temp_dir().join(format!("unitas_terrain_{name}_{}", std::process::id()));
    std::fs::create_dir_all(&temp_dir)?;
    let temp_scene = temp_dir.join(format!("{name}.unity"));
    std::fs::write(&temp_scene, PROBE_SCENE)?;
    let mut runtime = Runtime::new()?;
    let load_result = runtime.load_cooked_scene_file(&temp_scene);
    let _ = std::fs::remove_dir_all(&temp_dir);
    load_result?;
    Ok(runtime)
}

fn probe_entity(runtime: &Runtime) -> Result<EntityId, Box<dyn std::error::Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or_else(|| String::from("no scene graph loaded"))?;
    graph
        .breadth_first_order()
        .into_iter()
        .find(|id| {
            graph
                .entity(*id)
                .is_some_and(|entity| entity.name == "Probe")
        })
        .ok_or_else(|| String::from("probe entity not found").into())
}

fn register_probe_heightfield(runtime: &mut Runtime) -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    let terrain_entity = EntityId::new(30);
    runtime
        .terrain_mut()
        .register_terrain(terrain_entity, &data, [0.0, 0.0, 0.0])?;
    let body_entity = EntityId::new(31);
    let radius = 0.5;
    runtime.physics_mut().world_3d_mut().add_body(
        body_entity,
        sphere_desc([0.0, FLAT_HEIGHT + 0.25, 0.0], radius),
    )?;
    runtime.terrain_mut().register_heightfield(
        terrain_entity,
        TerrainBody::new(body_entity, Shape::Sphere { radius }),
    )?;
    Ok(())
}

#[test]
fn heightfield_apply_runs_once_and_idles_without_world_changes() -> TestResult {
    let mut runtime = load_probe_runtime("idle_gate")?;
    register_probe_heightfield(&mut runtime)?;

    runtime.tick(0.0)?;
    assert_eq!(runtime.terrain().apply_count(), 0);
    runtime.tick(0.0)?;
    assert_eq!(runtime.terrain().apply_count(), 1);
    for _ in 0..3 {
        runtime.tick(0.0)?;
    }
    assert_eq!(
        runtime.terrain().apply_count(),
        1,
        "unchanged ticks must not re-apply heightfields"
    );
    Ok(())
}

#[test]
fn heightfield_apply_repeats_after_a_scene_graph_change() -> TestResult {
    let mut runtime = load_probe_runtime("change_gate")?;
    register_probe_heightfield(&mut runtime)?;

    runtime.tick(0.0)?;
    runtime.tick(0.0)?;
    assert_eq!(runtime.terrain().apply_count(), 1);
    for _ in 0..2 {
        runtime.tick(0.0)?;
    }
    assert_eq!(runtime.terrain().apply_count(), 1);

    let probe = probe_entity(&runtime)?;
    {
        let graph = runtime
            .scene_graph_mut()
            .ok_or_else(|| String::from("no mutable scene graph"))?;
        let transform = graph
            .transform_mut(probe)
            .ok_or_else(|| String::from("probe has no transform"))?;
        transform.translation[0] += 1.0;
    }
    runtime.tick(0.0)?;
    assert_eq!(
        runtime.terrain().apply_count(),
        1,
        "the tick that drains the change only re-arms the apply"
    );
    runtime.tick(0.0)?;
    assert_eq!(
        runtime.terrain().apply_count(),
        2,
        "a drained scene change must re-arm the heightfield apply"
    );
    runtime.tick(0.0)?;
    assert_eq!(runtime.terrain().apply_count(), 2);
    Ok(())
}

#[test]
fn a_hole_change_marks_the_render_mesh_and_the_heightfield_dirty() -> TestResult {
    let data = flat_data(RESOLUTION, TERRAIN_SIZE, FLAT_HEIGHT)?;
    let mut terrains = TerrainWorld::new();
    let terrain_entity = EntityId::new(21);
    terrains.register_terrain(terrain_entity, &data, [0.0, 0.0, 0.0])?;
    terrains.register_heightfield(
        terrain_entity,
        TerrainBody::new(EntityId::new(22), Shape::Sphere { radius: 0.5 }),
    )?;
    let mut world = World::new();
    terrains.apply_heightfields(&mut world);
    terrains.apply_terrain_render_meshes(|_, _| {});
    assert!(
        !terrains.needs_render_mesh_apply(),
        "the render mesh starts clean"
    );
    assert!(
        !terrains.needs_heightfield_apply(),
        "the heightfield starts clean"
    );

    data.set_hole(0, 0, true);

    assert!(
        terrains.needs_render_mesh_apply(),
        "a hole change must dirty the render mesh"
    );
    assert!(
        terrains.needs_heightfield_apply(),
        "a hole change must dirty the heightfield"
    );
    Ok(())
}

#[test]
fn a_navigation_refresh_must_not_erase_the_terrains_change_input() -> TestResult {
    let mut runtime = load_probe_runtime("nav_no_erase")?;
    register_probe_heightfield(&mut runtime)?;

    runtime.tick(0.0)?;
    runtime.tick(0.0)?;
    assert_eq!(runtime.terrain().apply_count(), 1);

    let probe = probe_entity(&runtime)?;
    {
        let graph = runtime
            .scene_graph_mut()
            .ok_or_else(|| String::from("no mutable scene graph"))?;
        let transform = graph
            .transform_mut(probe)
            .ok_or_else(|| String::from("probe has no transform"))?;
        transform.translation[0] += 1.0;
    }
    // Under the old destructive take_changes() this consumed terrain's change
    // input and the heightfield below never re-applied.
    runtime.refresh_navmesh_surfaces();
    runtime.tick(0.0)?;
    assert_eq!(
        runtime.terrain().apply_count(),
        1,
        "the tick that drains the change only re-arms the apply"
    );
    runtime.tick(0.0)?;
    assert_eq!(
        runtime.terrain().apply_count(),
        2,
        "a navigation refresh must not erase terrain's change input"
    );
    Ok(())
}

#[test]
fn a_tick_consumes_the_navmesh_refreshes_change_input_and_reports_it_stale() -> TestResult {
    let mut runtime = load_probe_runtime("tick_no_erase_nav")?;

    let surface = EntityId::new(30);
    runtime
        .navigation_mut()
        .register_navmesh_surface(surface, floor_quad(), settings());

    let probe = probe_entity(&runtime)?;
    {
        let graph = runtime
            .scene_graph_mut()
            .ok_or_else(|| String::from("no mutable scene graph"))?;
        let transform = graph
            .transform_mut(probe)
            .ok_or_else(|| String::from("probe has no transform"))?;
        transform.translation[0] += 1.0;
    }
    // The tick drains terrain's reader and the navigation reader: the tick
    // reports the touched surface stale instead of leaving it for a later
    // refresh.
    runtime.tick(0.0)?;
    runtime.tick(0.0)?;
    assert!(
        runtime
            .navigation_mut()
            .stale_navmesh_surfaces()
            .contains(&surface),
        "a tick must report the touched navmesh surface stale"
    );
    assert_eq!(
        runtime.refresh_navmesh_surfaces(),
        0,
        "the tick already consumed the navigation change input"
    );
    Ok(())
}

fn floor_quad() -> Vec<[[f64; 3]; 3]> {
    vec![
        [[0.0, 0.0, 0.0], [0.0, 0.0, 4.0], [4.0, 0.0, 0.0]],
        [[4.0, 0.0, 0.0], [0.0, 0.0, 4.0], [4.0, 0.0, 4.0]],
    ]
}

fn settings() -> NavMeshBuildSettings {
    NavMeshBuildSettings {
        cell_size: 0.25,
        ..NavMeshBuildSettings::default()
    }
}

fn empty_cooked_scene(name: &str) -> CookedScene {
    CookedScene {
        dropdowns: Vec::new(),
        grid_layout_groups: Vec::new(),
        aspect_ratio_fitters: Vec::new(),
        scene_name: name.to_string(),
        digest: 0,
        nodes: Vec::new(),
        scripts: Vec::new(),
        bodies: Vec::new(),
        colliders_2d: Vec::new(),
        effectors_2d: Vec::new(),
        rigidbodies_2d: Vec::new(),
        audio: Vec::new(),
        reverb_zones: Vec::new(),
        volume_profiles: Vec::new(),
        volumes: Vec::new(),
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
        tilemaps: Vec::new(),
        cloths: Vec::new(),
        entity_layers: std::collections::BTreeMap::new(),
        project_settings: default_project(),
    }
}

#[test]
fn cooked_terrain_splat_tree_detail_round_trips_into_runtime_world() -> TestResult {
    let mut scene = empty_cooked_scene("terrain-surface-roundtrip");
    scene.nodes.push(CookedNode {
        id: 40,
        name: String::from("DressedTerrain"),
        translation: [0.0; 3],
        rotation: [0.0, 0.0, 0.0, 1.0],
        scale: [1.0; 3],
        parent: None,
    });
    scene.terrains.push(CookedTerrain {
        entity: 40,
        enabled: true,
        heightmap_resolution: 2,
        size: [64.0, 16.0, 64.0],
        heights: vec![0.0, 0.25, 0.5, 1.0],
        diagnostics: Vec::new(),
        terrain_layers: vec![
            CookedTerrainLayer {
                name: String::from("Grass"),
                layer_guid: Some(String::from("layer-grass")),
                diffuse_texture_guid: Some(String::from("diff-grass")),
            },
            CookedTerrainLayer {
                name: String::from("Dirt"),
                layer_guid: Some(String::from("layer-dirt")),
                diffuse_texture_guid: None,
            },
            CookedTerrainLayer {
                name: String::from("Rock"),
                layer_guid: None,
                diffuse_texture_guid: Some(String::from("diff-rock")),
            },
        ],
        tree_prototypes: vec![
            CookedTreePrototype {
                prefab_guid: Some(String::from("tree-oak")),
                bend_factor: 0.25,
                has_collider: None,
            },
            CookedTreePrototype {
                prefab_guid: Some(String::from("tree-fir")),
                bend_factor: 0.0,
                has_collider: None,
            },
        ],
        tree_instances: vec![
            CookedTreeInstance {
                prototype_index: 0,
                position: [0.25, 0.0, 0.75],
                width_scale: 1.0,
                height_scale: 1.2,
                rotation: 0.5,
                color: [1.0; 4],
            },
            CookedTreeInstance {
                prototype_index: 1,
                position: [0.8, 0.1, 0.2],
                width_scale: 1.5,
                height_scale: 2.0,
                rotation: 1.0,
                color: [0.9, 0.8, 0.7, 1.0],
            },
        ],
        detail_prototypes: vec![CookedDetailPrototype {
            prototype_guid: None,
            prototype_texture_guid: Some(String::from("grass-tex")),
            density: 0.8,
            min_width: 0.5,
            max_width: 1.5,
            min_height: 0.4,
            max_height: 1.2,
            noise_spread: 0.2,
            healthy_color: [0.2, 0.9, 0.1, 1.0],
            dry_color: [0.8, 0.7, 0.2, 1.0],
            render_mode: 2,
            use_prototype_mesh: false,
        }],
        detail_patches: vec![CookedDetailPatch {
            center: [8.0, 0.0, 8.0],
            extent: [8.0, 1.0, 8.0],
            layer_indices: vec![0, 0],
            number_of_objects: vec![3, 1],
        }],
    });
    scene.digest = scene_digest(&scene);
    let encoded = scene.encode()?;
    let decoded = CookedScene::decode(&encoded)?;
    assert_eq!(decoded.terrains[0].terrain_layers.len(), 3);
    assert_eq!(decoded.terrains[0].tree_instances.len(), 2);
    assert_eq!(decoded.terrains[0].detail_patches.len(), 1);

    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_bytes(&encoded)?;
    // The runtime shifts cooked entity ids by its own entity base, so the
    // terrain entity is found through the scene graph by its authored name.
    let terrain_entity = runtime
        .scene_graph()
        .and_then(|graph| {
            graph.breadth_first_order().into_iter().find(|id| {
                graph
                    .entity(*id)
                    .is_some_and(|entity| entity.name == "DressedTerrain")
            })
        })
        .ok_or("dressed terrain node missing from the scene graph")?;
    let terrain = runtime
        .terrain()
        .terrain(terrain_entity)
        .ok_or("dressed terrain missing from runtime world")?;
    let data = terrain.data();
    assert_eq!(data.terrain_layers().len(), 3);
    assert_eq!(data.alphamap_weights(0, 0).len(), 3);
    assert!((data.alphamap_weights(0, 0)[0] - 1.0).abs() < 1e-9);
    assert_eq!(data.tree_prototypes().len(), 2);
    let trees = data.tree_instances();
    assert_eq!(trees.len(), 2);
    assert_eq!(trees[0].prototype, 0);
    assert_eq!(trees[0].normalized_position, [0.25, 0.75]);
    assert_eq!(trees[1].prototype, 1);
    assert!((trees[1].scale - 2.0).abs() < 1e-9);
    assert_eq!(data.detail_prototypes().len(), 1);
    let details = data.detail_instances();
    assert_eq!(details.len(), 4);
    assert!((details[0].normalized_position[0] - 0.125).abs() < 1e-9);
    assert!((details[0].normalized_position[1] - 0.125).abs() < 1e-9);
    Ok(())
}
