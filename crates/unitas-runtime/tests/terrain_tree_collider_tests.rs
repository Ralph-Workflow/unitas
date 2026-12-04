use unitas_asset::terrain_import::import_terrain_data_str;
use unitas_core::EntityId;
use unitas_physics::terrain::{TerrainData, TreeInstance, TreePrototype};
use unitas_physics::World;
use unitas_runtime::terrain::TerrainWorld;

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn import_parses_enable_tree_colliders_with_default_false() -> TestResult {
    let yaml_default = r#"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: DefaultTerrain
  m_Heightmap:
    m_Resolution: 9
    m_Size: {x: 100, y: 20, z: 100}
"#;
    let imported_default = import_terrain_data_str(yaml_default, "DefaultTerrain")?;
    assert!(!imported_default.enable_tree_colliders);

    let yaml_enabled = r#"%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!156 &15600000
TerrainData:
  m_Name: TreeColliderTerrain
  m_EnableTreeColliders: 1
  m_Heightmap:
    m_Resolution: 9
    m_Size: {x: 100, y: 20, z: 100}
"#;
    let imported_enabled = import_terrain_data_str(yaml_enabled, "TreeColliderTerrain")?;
    assert!(imported_enabled.enable_tree_colliders);
    Ok(())
}

#[test]
fn terrain_world_adds_and_removes_tree_colliders_on_revision_bump() -> TestResult {
    let data = TerrainData::new(9, [100.0, 20.0, 100.0])?;
    data.add_tree_prototype(TreePrototype::tree_creator("Oak", 1));
    data.set_tree_instances(&[
        TreeInstance {
            prototype: 0,
            normalized_position: [0.25, 0.25],
            height_offset: 0.0,
            rotation_y: 0.0,
            scale: 1.0,
        },
        TreeInstance {
            prototype: 0,
            normalized_position: [0.75, 0.75],
            height_offset: 0.0,
            rotation_y: 0.0,
            scale: 1.5,
        },
    ]);

    let entity = EntityId::new(42);
    let mut terrain_world = TerrainWorld::new();
    terrain_world.register_terrain(entity, &data, [0.0, 0.0, 0.0])?;

    let mut physics_world = World::new();
    terrain_world.apply_heightfields(&mut physics_world);
    assert_eq!(
        terrain_world.tree_collider_count(entity),
        0,
        "tree colliders must be absent when enable_tree_colliders is false"
    );

    let rev_before = data.revision();
    data.set_enable_tree_colliders(true);
    assert!(data.revision() > rev_before);
    assert!(terrain_world.needs_heightfield_apply());

    terrain_world.apply_heightfields(&mut physics_world);
    assert_eq!(terrain_world.tree_collider_count(entity), 2);

    data.set_enable_tree_colliders(false);
    terrain_world.apply_heightfields(&mut physics_world);
    assert_eq!(terrain_world.tree_collider_count(entity), 0);
    Ok(())
}
