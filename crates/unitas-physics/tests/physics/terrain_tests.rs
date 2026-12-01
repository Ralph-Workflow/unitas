use unitas_core::EntityId;
use unitas_physics::terrain::{
    heightfield_collider, DetailInstance, DetailPrototype, DetailRenderMode, GrassWindSettings,
    Terrain, TerrainData, TerrainError, TerrainLayer, TreeInstance, TreePrototype, WindZone,
};
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, PhysicsError, Shape, World};

const STEP_SECONDS: f64 = 1.0 / 60.0;
const SETTLE_STEPS: usize = 180;
const TERRAIN_ENTITY: u64 = 900;

type TestResult = Result<(), Box<dyn std::error::Error>>;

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

fn cell_centre(resolution: usize, size: f64, column: usize, row: usize) -> [f64; 2] {
    let cell = size / resolution as f64;
    [
        -size * 0.5 + (column as f64 + 0.5) * cell,
        -size * 0.5 + (row as f64 + 0.5) * cell,
    ]
}

fn sphere_desc(position: [f64; 3], radius: f64) -> BodyDesc {
    BodyDesc {
        position,
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 1.0,
        velocity: [0.0; 3],
        use_gravity: true,
        is_trigger: false,
        collider_shape: ColliderShape::Primitive(Shape::Sphere { radius }),
        layer: 0,
        role: BodyRole::Dynamic,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
    }
}

fn body_position(world: &World, entity: EntityId) -> Result<[f64; 3], PhysicsError> {
    match world.position(entity) {
        Some(position) => Ok(position),
        None => Err(PhysicsError::InvalidBody(entity)),
    }
}

fn body_velocity(world: &World, entity: EntityId) -> Result<[f64; 3], PhysicsError> {
    match world.velocity(entity) {
        Some(velocity) => Ok(velocity),
        None => Err(PhysicsError::InvalidBody(entity)),
    }
}

fn terrain_body_desc(terrain: &Terrain) -> Result<BodyDesc, Box<dyn std::error::Error>> {
    let Some(shape) = heightfield_collider(terrain) else {
        return Err("terrain heightfield collider could not be built".into());
    };
    Ok(BodyDesc {
        position: terrain.position(),
        rotation: [0.0, 0.0, 0.0, 1.0],
        mass: 0.0,
        velocity: [0.0; 3],
        use_gravity: false,
        is_trigger: false,
        collider_shape: shape,
        layer: 1,
        role: BodyRole::Static,
        friction: 0.6,
        restitution: 0.0,
        collision_detection_mode: unitas_physics::CollisionDetectionMode3D::Discrete,
    })
}

#[test]
fn terrain_data_reports_resolution_size_and_per_position_height() -> TestResult {
    let data = TerrainData::new(9, [20.0, 10.0, 20.0])?;
    assert_eq!(data.heightmap_resolution(), 9);
    assert_eq!(data.size(), [20.0, 10.0, 20.0]);
    assert_eq!(data.height_at(0, 0), 0.0);
    assert_eq!(data.height_at(8, 8), 0.0);
    data.set_height(4, 7, 12.5);
    assert_eq!(data.height_at(4, 7), 12.5);
    assert_eq!(data.height_at(0, 0), 0.0);
    Ok(())
}

#[test]
fn terrain_data_handles_share_the_same_heights() -> TestResult {
    let data = TerrainData::new(4, [8.0, 4.0, 8.0])?;
    let second_handle = data.clone();
    data.set_height(2, 1, 3.25);
    assert_eq!(second_handle.height_at(2, 1), 3.25);
    second_handle.set_height(0, 0, -1.5);
    assert_eq!(data.height_at(0, 0), -1.5);
    assert_eq!(data.heights().len(), 16);
    Ok(())
}

#[test]
fn set_heights_changes_only_the_given_positions() -> TestResult {
    let resolution = 5usize;
    let data = flat_data(resolution, [10.0, 5.0, 10.0], 1.0)?;
    let before = data.heights();
    data.set_heights(&[([1, 2], 7.0), ([3, 4], -2.0)]);
    let after = data.heights();
    assert_eq!(after.len(), before.len());
    for row in 0..resolution {
        for column in 0..resolution {
            let index = row * resolution + column;
            match (column, row) {
                (1, 2) => assert_eq!(after[index], 7.0),
                (3, 4) => assert_eq!(after[index], -2.0),
                _ => assert_eq!(after[index], before[index]),
            }
        }
    }
    assert_eq!(data.height_at(1, 2), 7.0);
    assert_eq!(data.height_at(3, 4), -2.0);
    Ok(())
}

#[test]
fn hole_cells_are_neither_walkable_nor_collidable() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 2.0)?;
    let terrain = Terrain::new(data.clone());
    let solid = cell_centre(resolution, size, 2, 2);
    let hole = cell_centre(resolution, size, 1, 1);
    assert!(terrain.is_walkable([solid[0], 0.0, solid[1]]));
    assert!(terrain.is_collidable([solid[0], 0.0, solid[1]]));
    assert!(!terrain.is_hole([solid[0], 0.0, solid[1]]));
    data.set_hole(1, 1, true);
    assert!(terrain.is_hole([hole[0], 0.0, hole[1]]));
    assert!(!terrain.is_walkable([hole[0], 0.0, hole[1]]));
    assert!(!terrain.is_collidable([hole[0], 0.0, hole[1]]));
    assert!(terrain.is_walkable([solid[0], 0.0, solid[1]]));
    assert!(terrain.is_collidable([solid[0], 0.0, solid[1]]));
    assert!(!terrain.is_hole([solid[0], 0.0, solid[1]]));
    Ok(())
}

#[test]
fn a_hole_change_bumps_the_terrain_revision() -> TestResult {
    let resolution = 4usize;
    let data = TerrainData::new(resolution, [8.0, 4.0, 8.0])?;
    let revision = data.revision();
    data.set_hole(1, 1, true);
    assert!(
        data.revision() > revision,
        "a hole change must bump the revision, {} -> {}",
        revision,
        data.revision()
    );
    assert!(data.hole_at(1, 1));
    Ok(())
}

#[test]
fn terrain_height_follows_its_world_placement() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 3.0)?;
    let terrain = Terrain::new(data).with_position([10.0, 5.0, -20.0]);
    assert_eq!(terrain.position(), [10.0, 5.0, -20.0]);
    assert_eq!(terrain.size(), [size, 4.0, size]);
    assert_eq!(terrain.height_at([10.0, 0.0, -20.0]), Some(8.0));
    let cell = cell_centre(resolution, size, 0, 0);
    assert_eq!(
        terrain.height_at([10.0 + cell[0], 0.0, -20.0 + cell[1]]),
        Some(8.0)
    );
    assert_eq!(terrain.height_at([1000.0, 0.0, -20.0]), None);
    assert_eq!(terrain.height_at([10.0, 0.0, 1000.0]), None);
    Ok(())
}

#[test]
fn height_change_is_visible_to_every_terrain_using_the_data() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 1.0)?;
    let first = Terrain::new(data.clone()).with_position([0.0, 0.0, 0.0]);
    let second = Terrain::new(data.clone()).with_position([100.0, 0.0, 0.0]);
    data.set_heights(&[([0, 0], 6.0)]);
    let cell = cell_centre(resolution, size, 0, 0);
    assert_eq!(first.height_at([cell[0], 0.0, cell[1]]), Some(6.0));
    assert_eq!(second.height_at([100.0 + cell[0], 0.0, cell[1]]), Some(6.0));
    Ok(())
}

#[test]
fn dropped_sphere_rests_on_the_terrain_collider_and_reports_a_collision_event() -> TestResult {
    let data = flat_data(9, [20.0, 10.0, 20.0], 5.0)?;
    let terrain = Terrain::new(data);
    let mut world = World::new();
    let terrain_entity = EntityId::new(TERRAIN_ENTITY);
    world.add_body(terrain_entity, terrain_body_desc(&terrain)?)?;
    let entity = EntityId::new(7);
    let radius = 0.5;
    world.add_body(entity, sphere_desc([0.0, 12.0, 0.0], radius))?;
    let mut collided = false;
    for _ in 0..SETTLE_STEPS {
        world.step(STEP_SECONDS)?;
        for event in world.drain_events() {
            if event.a == terrain_entity || event.b == terrain_entity {
                collided = true;
            }
        }
    }
    let position = body_position(&world, entity)?;
    assert!(
        (position[1] - 5.5).abs() < 0.05,
        "resting height {position:?} differs from the authored height"
    );
    let velocity = body_velocity(&world, entity)?;
    assert!(
        velocity[1].abs() < 0.5,
        "resting body still moves: {velocity:?}"
    );
    assert!(collided, "the terrain collider produced no collision event");
    Ok(())
}

#[test]
fn raycast_hits_the_terrain_heightfield_collider() -> TestResult {
    let data = flat_data(9, [20.0, 10.0, 20.0], 5.0)?;
    let terrain = Terrain::new(data);
    let mut world = World::new();
    let terrain_entity = EntityId::new(TERRAIN_ENTITY);
    world.add_body(terrain_entity, terrain_body_desc(&terrain)?)?;
    let hits = world.raycast([0.0, 20.0, 0.0], [0.0, -1.0, 0.0], 100.0, 1 << 1);
    let Some(hit) = hits.first() else {
        return Err("the raycast did not hit the terrain collider".into());
    };
    assert_eq!(hit.entity, terrain_entity);
    assert!(
        (hit.point[1] - 5.0).abs() < 1e-3,
        "ray hit {hit:?} is not on the authored terrain surface"
    );
    assert!(
        hit.normal[1] > 0.99,
        "ray normal {hit:?} is not the terrain up normal"
    );
    Ok(())
}

#[test]
fn box_body_rests_on_the_terrain_collider() -> TestResult {
    let data = flat_data(9, [20.0, 10.0, 20.0], 5.0)?;
    let terrain = Terrain::new(data);
    let mut world = World::new();
    world.add_body(EntityId::new(TERRAIN_ENTITY), terrain_body_desc(&terrain)?)?;
    let entity = EntityId::new(19);
    let shape = Shape::Box {
        half_extents: [0.5, 0.5, 0.5],
    };
    world.add_body(
        entity,
        BodyDesc {
            collider_shape: ColliderShape::Primitive(shape),
            ..sphere_desc([0.0, 12.0, 0.0], 0.0)
        },
    )?;
    for _ in 0..SETTLE_STEPS {
        world.step(STEP_SECONDS)?;
    }
    let position = body_position(&world, entity)?;
    assert!(
        (position[1] - 5.5).abs() < 0.05,
        "box resting height {position:?} differs from the authored height"
    );
    Ok(())
}

#[test]
fn body_falls_through_a_hole_cell_in_the_terrain_collider() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 5.0)?;
    data.set_hole(1, 1, true);
    let terrain = Terrain::new(data.clone());
    let mut world = World::new();
    let terrain_entity = EntityId::new(TERRAIN_ENTITY);
    world.add_body(terrain_entity, terrain_body_desc(&terrain)?)?;
    let hole = cell_centre(resolution, size, 1, 1);
    let solid = cell_centre(resolution, size, 2, 2);
    let over_hole = EntityId::new(13);
    let over_solid = EntityId::new(14);
    let radius = 0.5;
    world.add_body(over_hole, sphere_desc([hole[0], 12.0, hole[1]], radius))?;
    world.add_body(over_solid, sphere_desc([solid[0], 12.0, solid[1]], radius))?;
    let mut hole_contact = false;
    for _ in 0..SETTLE_STEPS {
        world.step(STEP_SECONDS)?;
        for event in world.drain_events() {
            let touches_terrain = event.a == terrain_entity || event.b == terrain_entity;
            let touches_hole_body = event.a == over_hole || event.b == over_hole;
            if touches_terrain && touches_hole_body {
                hole_contact = true;
            }
        }
    }
    let hole_position = body_position(&world, over_hole)?;
    let solid_position = body_position(&world, over_solid)?;
    assert!(
        hole_position[1] < 5.0,
        "body did not fall through the hole: {hole_position:?}"
    );
    assert!(
        (solid_position[1] - 5.5).abs() < 0.05,
        "body over solid ground is not supported: {solid_position:?}"
    );
    assert!(!hole_contact, "the holed cell produced a contact");
    Ok(())
}

#[test]
fn a_raised_terrain_collider_lifts_the_resting_body() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 5.0)?;
    let terrain = Terrain::new(data.clone());
    let mut world = World::new();
    let terrain_entity = EntityId::new(TERRAIN_ENTITY);
    world.add_body(terrain_entity, terrain_body_desc(&terrain)?)?;
    let entity = EntityId::new(17);
    let radius = 0.5;
    world.add_body(entity, sphere_desc([0.0, 12.0, 0.0], radius))?;
    for _ in 0..SETTLE_STEPS {
        world.step(STEP_SECONDS)?;
    }
    let resting = body_position(&world, entity)?;
    assert!(
        (resting[1] - 5.5).abs() < 0.05,
        "resting height {resting:?} differs from the authored height"
    );
    let mut updates = Vec::new();
    for row in 0..resolution {
        for column in 0..resolution {
            updates.push(([column, row], 5.05));
        }
    }
    data.set_heights(&updates);
    world.remove_body(terrain_entity);
    world.add_body(terrain_entity, terrain_body_desc(&terrain)?)?;
    world.step(STEP_SECONDS)?;
    let lifted = body_position(&world, entity)?;
    assert!(
        lifted[1] > resting[1],
        "the raised terrain did not lift the resting body: {lifted:?}"
    );
    for _ in 0..SETTLE_STEPS {
        world.step(STEP_SECONDS)?;
    }
    let settled = body_position(&world, entity)?;
    assert!(
        (settled[1] - 5.55).abs() < 0.1,
        "body did not follow the raised terrain: {settled:?}"
    );
    Ok(())
}

#[test]
fn large_world_terrain_is_accepted_and_reports_affected_systems() -> TestResult {
    let data = flat_data(9, [100_000.0, 500.0, 100_000.0], 10.0)?;
    let terrain = Terrain::new(data).with_position([100_000.0, 0.0, 0.0]);
    let impact = terrain.large_world_impact();
    assert!(impact.exceeds_threshold);
    assert_eq!(impact.threshold, 100_000.0);
    assert_eq!(impact.position, [100_000.0, 0.0, 0.0]);
    assert!(!impact.affected_systems.is_empty());
    assert!(impact
        .affected_systems
        .iter()
        .any(|system| system.contains("float-precision")));
    assert!(impact.summary().contains("float-precision"));
    assert_eq!(terrain.height_at([100_000.0, 0.0, 0.0]), Some(10.0));
    Ok(())
}

#[test]
fn vegetation_follows_the_terrain_height() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 2.0)?;
    let prototype = data.add_tree_prototype(TreePrototype {
        name: "SpeedTree8_Oak".to_string(),
        wind_excluded: true,
        lod_count: 4,
    });
    data.add_tree_prototype(TreePrototype {
        name: "Simple_Tree".to_string(),
        wind_excluded: false,
        lod_count: 2,
    });
    data.set_tree_instances(&[TreeInstance {
        prototype,
        normalized_position: [0.125, 0.375],
        height_offset: 0.0,
        rotation_y: 0.5,
        scale: 1.25,
    }]);
    data.set_detail_instances(&[DetailInstance {
        prototype: 0,
        normalized_position: [0.125, 0.375],
        height_offset: 0.1,
        scale: 1.0,
    }]);
    let terrain = Terrain::new(data.clone()).with_position([10.0, 4.0, -20.0]);
    let cell = cell_centre(resolution, size, 0, 1);
    let trees = terrain.tree_world_positions();
    let details = terrain.detail_world_positions();
    assert_eq!(trees.len(), 1);
    assert_eq!(details.len(), 1);
    assert_eq!(trees[0][0], 10.0 + cell[0]);
    assert_eq!(trees[0][2], -20.0 + cell[1]);
    assert_eq!(trees[0][1], 4.0 + 2.0);
    assert_eq!(details[0][1], 4.0 + 2.0 + 0.1);
    data.set_heights(&[([0, 1], 6.0)]);
    let trees = terrain.tree_world_positions();
    let details = terrain.detail_world_positions();
    assert_eq!(trees[0][1], 4.0 + 6.0);
    assert_eq!(details[0][1], 4.0 + 6.0 + 0.1);
    assert_eq!(data.wind_excluded_prototypes(), vec![prototype]);
    let prototypes = data.tree_prototypes();
    assert_eq!(prototypes.len(), 2);
    assert_eq!(prototypes[prototype].lod_count, 4);
    assert!(prototypes[prototype].wind_excluded);
    assert!(!prototypes[1].wind_excluded);
    Ok(())
}

#[test]
fn invalid_terrain_data_is_rejected() {
    assert!(TerrainData::new(0, [1.0, 1.0, 1.0]).is_err());
    assert!(TerrainData::new(4, [0.0, 1.0, 1.0]).is_err());
    assert!(TerrainData::new(4, [-1.0, 1.0, 1.0]).is_err());
    assert!(TerrainData::new(4, [f64::NAN, 1.0, 1.0]).is_err());
    assert!(TerrainData::new(4, [f64::INFINITY, 1.0, 1.0]).is_err());
}

#[test]
fn terrain_bounds_report_the_placed_extent() -> TestResult {
    let data = flat_data(4, [20.0, 10.0, 20.0], 5.0)?;
    let terrain = Terrain::new(data).with_position([10.0, 1.0, -4.0]);
    let bounds = terrain.bounds();
    assert_eq!(bounds.min[0], 0.0);
    assert_eq!(bounds.max[0], 20.0);
    assert_eq!(bounds.min[2], -14.0);
    assert_eq!(bounds.max[2], 6.0);
    assert_eq!(bounds.min[1], 6.0);
    assert_eq!(bounds.max[1], 6.0);
    Ok(())
}

#[test]
fn env_001_story_11_splat_layers_delayed_heights_and_raycast_through_terrain_holes() -> TestResult {
    let resolution = 4usize;
    let size = 8.0;
    let data = flat_data(resolution, [size, 4.0, size], 3.0)?;
    let grass_layer = data.add_terrain_layer(TerrainLayer::new("Grass", [2.0, 2.0]));
    let rock_layer = data.add_terrain_layer(TerrainLayer::new("Rock", [4.0, 4.0]));
    assert_eq!(grass_layer, 0);
    assert_eq!(rock_layer, 1);
    data.set_alphamap_weights(1, 1, &[0.25, 0.75]);

    let terrain = Terrain::new(data.clone());
    let hole_pos = cell_centre(resolution, size, 1, 1);
    let solid_pos = cell_centre(resolution, size, 2, 2);

    let weights = terrain
        .splat_weights_at([hole_pos[0], 0.0, hole_pos[1]])
        .ok_or("missing splat weights")?;
    assert!((weights[0] - 0.25).abs() < 1e-9);
    assert!((weights[1] - 0.75).abs() < 1e-9);

    let solid_hit = terrain
        .raycast([solid_pos[0], 10.0, solid_pos[1]], [0.0, -1.0, 0.0], 20.0)
        .ok_or("ENV-001 Story 11: expected raycast hit on solid terrain cell")?;
    assert!((solid_hit.point[1] - 3.0).abs() < 1e-6);

    data.set_hole(1, 1, true);
    let hole_hit = terrain.raycast([hole_pos[0], 10.0, hole_pos[1]], [0.0, -1.0, 0.0], 20.0);
    assert!(
        hole_hit.is_none(),
        "ENV-001 Story 11: raycast must pass through terrain hole cell"
    );

    data.set_heights_delay_lod(&[([2, 2], 7.0)]);
    assert_eq!(
        data.height_at(2, 2),
        3.0,
        "ENV-001 Story 11: SetHeightsDelayLOD defers height commit until SyncHeightmap"
    );
    data.sync_heightmap();
    assert_eq!(
        data.height_at(2, 2),
        7.0,
        "ENV-001 Story 11: SyncHeightmap commits delayed height updates"
    );
    Ok(())
}

#[test]
fn env_001_story_12_wind_zone_moves_tree_creator_trees_and_grass_while_excluding_speedtree(
) -> TestResult {
    let data = flat_data(4, [20.0, 10.0, 20.0], 2.0)?;
    let tree_creator = data.add_tree_prototype(TreePrototype::tree_creator("TreeCreator_Pine", 3));
    let speed_tree = data.add_tree_prototype(TreePrototype::speed_tree_8("SpeedTree8_Birch", 4));
    data.set_tree_instances(&[
        TreeInstance {
            prototype: tree_creator,
            normalized_position: [0.25, 0.25],
            height_offset: 0.0,
            rotation_y: 0.0,
            scale: 1.0,
        },
        TreeInstance {
            prototype: speed_tree,
            normalized_position: [0.75, 0.75],
            height_offset: 0.0,
            rotation_y: 0.0,
            scale: 1.0,
        },
    ]);
    data.add_detail_prototype(DetailPrototype::instanced_grass("MeadowGrass"));
    data.set_detail_instances(&[DetailInstance {
        prototype: 0,
        normalized_position: [0.5, 0.5],
        height_offset: 0.0,
        scale: 1.0,
    }]);
    data.set_grass_wind_settings(GrassWindSettings {
        speed: 1.0,
        size: 0.5,
        bending: 0.8,
        tint: [0.9, 0.9, 0.9],
    });

    let terrain = Terrain::new(data);
    let wind_zone = WindZone::directional([1.0, 0.0, 0.0], 2.0, 0.5).with_pulse(0.4, 1.0);
    let report = terrain.evaluate_wind(&wind_zone, 0.25);

    assert_eq!(report.trees.len(), 2);
    let creator_sample = &report.trees[0];
    assert!(!creator_sample.wind_excluded);
    assert!(
        creator_sample.bend_offset[0] > 0.1,
        "ENV-001 Story 12: Tree Creator tree must bend in WindZone direction"
    );
    assert!(creator_sample.excluded_reason.is_none());

    let speedtree_sample = &report.trees[1];
    assert!(speedtree_sample.wind_excluded);
    assert_eq!(
        speedtree_sample.bend_offset,
        [0.0, 0.0, 0.0],
        "ENV-001 Story 12: SpeedTree 8 wind animation is excluded"
    );
    assert!(
        speedtree_sample
            .excluded_reason
            .as_deref()
            .is_some_and(|msg| msg.contains("excluded") && msg.contains("SpeedTree8_Birch")),
        "ENV-001 Story 12: excluded SpeedTree wind reports affected prototype"
    );

    assert_eq!(report.details.len(), 1);
    let grass_sample = &report.details[0];
    assert!(
        grass_sample.wave_offset[0].abs() > 0.01,
        "ENV-001 Story 12: terrain grass waves in response to WindZone and grass wind settings"
    );
    Ok(())
}

#[test]
fn env_001_story_16_terrain_instanced_drawing_urp_lit_and_speedtree_8_lods() -> TestResult {
    let data = flat_data(4, [20.0, 10.0, 20.0], 2.0)?;
    let tree_creator = data.add_tree_prototype(TreePrototype::tree_creator("TreeCreator_Elm", 2));
    let speed_tree = data.add_tree_prototype(TreePrototype::speed_tree_8("SpeedTree8_Redwood", 4));
    data.set_tree_instances(&[
        TreeInstance {
            prototype: tree_creator,
            normalized_position: [0.25, 0.25],
            height_offset: 0.0,
            rotation_y: 0.5,
            scale: 1.1,
        },
        TreeInstance {
            prototype: speed_tree,
            normalized_position: [0.75, 0.75],
            height_offset: 0.0,
            rotation_y: 1.0,
            scale: 1.5,
        },
    ]);
    data.add_detail_prototype(DetailPrototype::instanced_grass("InstancedDetailGrass"));
    data.set_detail_instances(&[DetailInstance {
        prototype: 0,
        normalized_position: [0.5, 0.5],
        height_offset: 0.0,
        scale: 1.0,
    }]);

    let terrain = Terrain::new(data)
        .with_draw_instanced(true)
        .with_material_shader("Universal Render Pipeline/Terrain/Lit")
        .with_billboard_start(45.0);
    let draw = terrain.instanced_draw_data();

    assert!(
        draw.draw_instanced,
        "ENV-001 Story 16: terrain uses instanced drawing"
    );
    assert_eq!(
        draw.material_shader, "Universal Render Pipeline/Terrain/Lit",
        "ENV-001 Story 16: terrain renders with URP Terrain Lit material"
    );
    assert_eq!(draw.tree_batches.len(), 2);
    assert!(draw.tree_batches[0].billboard_active);
    assert_eq!(draw.tree_batches[1].prototype_name, "SpeedTree8_Redwood");
    assert_eq!(
        draw.tree_batches[1].lod_count, 4,
        "ENV-001 Story 16: SpeedTree 8 asset reports imported mesh LODs"
    );
    assert!(draw.tree_batches[1].wind_excluded);
    assert_eq!(draw.wind_exclusion_diagnostics.len(), 1);
    assert!(draw.wind_exclusion_diagnostics[0].contains("SpeedTree8_Redwood"));

    assert_eq!(draw.detail_batches.len(), 1);
    assert_eq!(draw.detail_batches[0].render_mode, DetailRenderMode::Grass);
    assert!(
        draw.detail_batches[0].use_instancing,
        "ENV-001 Story 16: detail grass prototype provides instanced drawing data"
    );
    assert_eq!(draw.detail_batches[0].world_positions.len(), 1);
    Ok(())
}
