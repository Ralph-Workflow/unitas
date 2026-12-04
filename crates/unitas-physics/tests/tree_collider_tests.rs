use unitas_core::EntityId;
use unitas_physics::terrain::{Terrain, TerrainData, TreeInstance, TreePrototype};
use unitas_physics::{BodyDesc, BodyRole, ColliderShape, CollisionDetectionMode3D, Shape, World};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn enable_tree_colliders_defaults_false_and_bumps_revision_on_flip() -> TestResult {
    let data = TerrainData::new(9, [100.0, 20.0, 100.0])?;
    assert!(!data.enable_tree_colliders());
    let rev0 = data.revision();

    data.set_enable_tree_colliders(true);
    assert!(data.enable_tree_colliders());
    let rev1 = data.revision();
    assert!(rev1 > rev0, "enabling tree colliders must bump revision");

    // Setting to the same value should not spuriously bump revision.
    data.set_enable_tree_colliders(true);
    assert_eq!(data.revision(), rev1);

    data.set_enable_tree_colliders(false);
    assert!(!data.enable_tree_colliders());
    assert!(
        data.revision() > rev1,
        "disabling tree colliders must bump revision"
    );
    Ok(())
}

#[test]
fn tree_collider_capsules_gated_by_enable_tree_colliders_and_block_dynamic_body() -> TestResult {
    let data = TerrainData::new(9, [100.0, 20.0, 100.0])?;
    data.add_tree_prototype(TreePrototype::tree_creator("Pine", 1));
    data.set_tree_instances(&[TreeInstance {
        prototype: 0,
        normalized_position: [0.5, 0.5],
        height_offset: 0.0,
        rotation_y: 0.0,
        scale: 1.0,
    }]);

    let terrain = Terrain::new(data.clone()).with_position([0.0, 0.0, 0.0]);
    assert!(
        terrain.tree_collider_capsules().is_empty(),
        "capsules must be empty when enable_tree_colliders is false"
    );

    data.set_enable_tree_colliders(true);
    let capsules = terrain.tree_collider_capsules();
    assert_eq!(capsules.len(), 1);
    let cap = capsules[0];
    assert!(cap.radius > 0.0);
    assert!(cap.height >= cap.radius * 2.0);

    // Verify a capsule body at the reported position blocks a dynamic sphere in World.
    let mut world = World::new();
    world.add_body(
        EntityId::new(100),
        BodyDesc {
            position: cap.world_position,
            rotation: [0.0, 0.0, 0.0, 1.0],
            mass: 0.0,
            velocity: [0.0; 3],
            use_gravity: false,
            is_trigger: false,
            collider_shape: ColliderShape::Primitive(Shape::Capsule {
                radius: cap.radius,
                height: cap.height,
                direction: 1,
            }),
            layer: 1,
            role: BodyRole::Static,
            friction: 0.6,
            restitution: 0.0,
            collision_detection_mode: CollisionDetectionMode3D::Discrete,
        },
    )?;

    world.add_body(
        EntityId::new(200),
        BodyDesc {
            position: [
                cap.world_position[0] - 2.0,
                cap.world_position[1],
                cap.world_position[2],
            ],
            rotation: [0.0, 0.0, 0.0, 1.0],
            mass: 1.0,
            velocity: [10.0, 0.0, 0.0],
            use_gravity: false,
            is_trigger: false,
            collider_shape: ColliderShape::Primitive(Shape::Sphere { radius: 0.5 }),
            layer: 1,
            role: BodyRole::Dynamic,
            friction: 0.6,
            restitution: 0.0,
            collision_detection_mode: CollisionDetectionMode3D::Discrete,
        },
    )?;

    for _ in 0..30 {
        world.step(1.0 / 60.0)?;
    }
    let pos = world.position(EntityId::new(200)).ok_or("sphere exists")?;
    assert!(
        pos[0] < cap.world_position[0],
        "sphere should be blocked by tree capsule, got x={}",
        pos[0]
    );
    Ok(())
}
