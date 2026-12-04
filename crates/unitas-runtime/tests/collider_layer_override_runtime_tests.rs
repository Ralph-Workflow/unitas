use std::error::Error;
use std::path::{Path, PathBuf};

use unitas_asset::cooked_scene::{CookedCollider, CookedColliderKind};
use unitas_core::EntityId;
use unitas_physics::matrix::CollisionMatrix;
use unitas_runtime::Runtime;

type TestResult = Result<(), Box<dyn Error>>;

const BALL_NAME: &str = "Ball";
const STEP_SECONDS: f64 = 1.0 / 60.0;
const STEPS: usize = 240;

fn collider_payload() -> CookedCollider {
    CookedCollider {
        kind: CookedColliderKind::Box {
            size: [1.0, 1.0, 1.0],
            center: [0.0, 0.0, 0.0],
        },
        is_trigger: false,
        material: None,
        material_diagnostic: None,
        geometry_diagnostic: None,
        include_layers: None,
        exclude_layers: None,
        layer_override_priority: None,
    }
}

#[test]
fn a_cooked_collider_payload_without_layer_overrides_still_decodes() -> TestResult {
    let json = r#"{
        "kind": { "Box": { "size": [1.0, 1.0, 1.0], "center": [0.0, 0.0, 0.0] } },
        "is_trigger": false,
        "material": null,
        "material_diagnostic": null,
        "geometry_diagnostic": null
    }"#;
    let decoded: CookedCollider = serde_json::from_str(json)?;
    assert_eq!(decoded.include_layers, None);
    assert_eq!(decoded.exclude_layers, None);
    assert_eq!(decoded.layer_override_priority, None);
    Ok(())
}

#[test]
fn a_cooked_collider_without_layer_overrides_keeps_its_payload() -> TestResult {
    let json = serde_json::to_string(&collider_payload())?;
    assert!(!json.contains("include_layers"));
    assert!(!json.contains("exclude_layers"));
    assert!(!json.contains("layer_override_priority"));
    Ok(())
}

#[test]
fn a_cooked_collider_carries_its_layer_overrides() -> TestResult {
    let collider = CookedCollider {
        include_layers: Some(1 << 2),
        exclude_layers: Some(1 << 3),
        layer_override_priority: Some(5),
        ..collider_payload()
    };
    let json = serde_json::to_string(&collider)?;
    let decoded: CookedCollider = serde_json::from_str(&json)?;
    assert_eq!(decoded.include_layers, Some(1 << 2));
    assert_eq!(decoded.exclude_layers, Some(1 << 3));
    assert_eq!(decoded.layer_override_priority, Some(5));
    Ok(())
}

fn override_scene(include_layers: bool) -> Result<PathBuf, Box<dyn Error>> {
    let temp_dir = std::env::temp_dir().join(format!(
        "unitas_collider_layer_override_{}",
        std::process::id()
    ));
    std::fs::create_dir_all(&temp_dir)?;
    let scene_path = temp_dir.join(if include_layers {
        "collider_layer_override_include.unity"
    } else {
        "collider_layer_override_no_include.unity"
    });
    let mut yaml = include_str!("fixtures/scene_physics_collision_no_script.unity")
        .replace(
            "  m_Layer: 0\n  m_Name: Crate",
            "  m_Layer: 1\n  m_Name: Crate",
        )
        .replace(
            "m_LocalPosition: {x: 0, y: 0.2, z: 0}",
            "m_LocalPosition: {x: 0, y: 1.2, z: 0}",
        );
    if include_layers {
        yaml = yaml.replace(
            "  m_Radius: 0.5\n  m_Center: {x: 0, y: 0, z: 0}",
            "  m_Radius: 0.5\n  m_Center: {x: 0, y: 0, z: 0}\n  m_IncludeLayers:\n    serializedVersion: 2\n    m_Bits: 2",
        );
    }
    std::fs::write(&scene_path, yaml)?;
    Ok(scene_path)
}

fn ball_entity(runtime: &Runtime) -> Result<EntityId, Box<dyn Error>> {
    let graph = runtime
        .scene_graph()
        .ok_or("the runtime exposes no scene graph after the load")?;
    for id in graph.breadth_first_order() {
        if let Some(entity) = graph.entity(id)
            && entity.name == BALL_NAME
        {
            return Ok(entity.id);
        }
    }
    Err(format!("the scene has no entity named {BALL_NAME}").into())
}

fn ball_height(runtime: &mut Runtime) -> Result<f64, Box<dyn Error>> {
    let entity = ball_entity(runtime)?;
    for _ in 0..STEPS {
        runtime.physics_mut().step_3d(STEP_SECONDS)?;
    }
    let position = runtime
        .physics_mut()
        .position_of(entity)
        .ok_or("the ball carries no physics body")?;
    Ok(position[1])
}

fn load_scene(path: &Path) -> Result<Runtime, Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(path)?;
    let mut matrix = CollisionMatrix::new();
    matrix.disable_pair(0, 1);
    runtime.physics_mut().set_layer_collision_matrix_3d(&matrix);
    Ok(runtime)
}

#[test]
fn a_collider_include_layer_adds_a_matrix_separated_layer() -> TestResult {
    let scene_path = override_scene(true)?;
    let mut runtime = load_scene(&scene_path)?;
    let height = ball_height(&mut runtime)?;
    assert!(
        height >= 0.9,
        "expected the ball to rest on the crate through includeLayers, got {height}"
    );
    Ok(())
}

#[test]
fn the_same_scene_without_the_override_drops_the_ball() -> TestResult {
    let scene_path = override_scene(false)?;
    let mut runtime = load_scene(&scene_path)?;
    let height = ball_height(&mut runtime)?;
    assert!(
        height < 0.0,
        "expected the ball to fall through the separated layer, got {height}"
    );
    Ok(())
}
