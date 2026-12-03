use std::error::Error;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};
use unitas_core::EntityId;
use unitas_render::cube;
use unitas_runtime::{Runtime, scene_gpu_meshes};

const VISIBILITY_SCENE_YAML: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: MainCamera
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: -10}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1 &1500
GameObject:
  m_ObjectHideFlags: 0
  m_Name: OtherCamera
--- !u!4 &1501
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1500}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 100}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1 &2000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Visible
--- !u!4 &2001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1 &3000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Behind
--- !u!4 &3001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 3000}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: -50}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!1 &2500
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Wide
--- !u!4 &2501
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 2500}
  serializedVersion: 2
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 14, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
";

fn temp_scene(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "unitas_visibility_{name}_{}_{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("Assets").join("Scenes"))?;
    let path = root
        .join("Assets")
        .join("Scenes")
        .join("VisibilityScene.unity");
    std::fs::write(&path, VISIBILITY_SCENE_YAML)?;
    Ok(path)
}

fn entity_named(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    runtime
        .find_entity_by_name(name)
        .ok_or_else(|| format!("scene entity {name} not found").into())
}

#[test]
fn a_mesh_the_camera_cannot_see_is_not_staged() -> Result<(), Box<dyn Error>> {
    let scene = temp_scene("culled")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let camera = entity_named(&runtime, "MainCamera")?;
    let visible = entity_named(&runtime, "Visible")?;
    let behind = entity_named(&runtime, "Behind")?;
    let mesh = cube(1.0);
    let mesh_handle = runtime.register_render_mesh(
        mesh.positions.clone(),
        mesh.normals.clone(),
        mesh.indices.clone(),
    );
    runtime.register_render_renderer(Some(visible), Some(mesh_handle), None);
    runtime.register_render_renderer(Some(behind), Some(mesh_handle), None);
    runtime.register_render_camera(Some(camera));
    let staged: Vec<EntityId> = scene_gpu_meshes(&runtime)
        .iter()
        .filter_map(|binding| binding.entity)
        .collect();
    assert_eq!(
        staged,
        vec![visible],
        "the mesh behind the camera pays no staging cost"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}

#[test]
fn the_staged_meshes_follow_the_lowest_depth_camera() -> Result<(), Box<dyn Error>> {
    let scene = temp_scene("camera")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let camera = entity_named(&runtime, "MainCamera")?;
    let other = entity_named(&runtime, "OtherCamera")?;
    let visible = entity_named(&runtime, "Visible")?;
    let mesh = cube(1.0);
    let mesh_handle = runtime.register_render_mesh(
        mesh.positions.clone(),
        mesh.normals.clone(),
        mesh.indices.clone(),
    );
    runtime.register_render_renderer(Some(visible), Some(mesh_handle), None);
    // ecb4a73 resolves an equal-depth tie in favour of the last
    // registration, so the camera that draws the frame is registered last.
    let other_handle = runtime.register_render_camera(Some(other));
    let camera_handle = runtime.register_render_camera(Some(camera));
    // The staged meshes follow the camera with the lowest depth, so each
    // camera's own depth decides which one draws the frame.
    let base_params = runtime.ordered_scene_cameras()[0].1.params;
    let mut camera_params = base_params;
    camera_params.depth = -1.0;
    assert!(runtime.set_render_camera_params(camera_handle, camera_params));
    assert_eq!(
        scene_gpu_meshes(&runtime).len(),
        1,
        "the camera that sees the mesh stages it when it draws the frame"
    );
    let mut other_params = base_params;
    other_params.depth = -2.0;
    assert!(runtime.set_render_camera_params(other_handle, other_params));
    assert!(
        scene_gpu_meshes(&runtime).is_empty(),
        "the camera that looks away stages no mesh when it draws the frame"
    );
    let mut camera_params = base_params;
    camera_params.depth = -3.0;
    assert!(runtime.set_render_camera_params(camera_handle, camera_params));
    assert_eq!(
        scene_gpu_meshes(&runtime).len(),
        1,
        "the camera the frame draws with stages the mesh it sees"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}

#[test]
fn a_mesh_without_bounds_stays_visible() -> Result<(), Box<dyn Error>> {
    let scene = temp_scene("boundless")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let camera = entity_named(&runtime, "MainCamera")?;
    let behind = entity_named(&runtime, "Behind")?;
    let mesh_handle = runtime.register_render_mesh(Vec::new(), Vec::new(), Vec::new());
    runtime.register_render_renderer(Some(behind), Some(mesh_handle), None);
    runtime.register_render_camera(Some(camera));
    assert_eq!(
        scene_gpu_meshes(&runtime).len(),
        1,
        "a mesh without bounds stays visible"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}

#[test]
fn a_mesh_the_requested_camera_sees_is_staged() -> Result<(), Box<dyn Error>> {
    let scene = temp_scene("requested")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let camera = entity_named(&runtime, "MainCamera")?;
    let other = entity_named(&runtime, "OtherCamera")?;
    let visible = entity_named(&runtime, "Visible")?;
    let mesh = cube(1.0);
    let mesh_handle = runtime.register_render_mesh(
        mesh.positions.clone(),
        mesh.normals.clone(),
        mesh.indices.clone(),
    );
    runtime.register_render_renderer(Some(visible), Some(mesh_handle), None);
    let requested = runtime.register_render_camera(Some(camera));
    let highest = runtime.register_render_camera(Some(other));
    assert!(
        highest > requested,
        "the other camera must hold the higher camera handle"
    );
    assert_eq!(
        runtime.staged_meshes_for_camera(requested, 640, 480),
        vec![visible],
        "the camera the frame renders with stages the mesh it sees"
    );
    assert!(
        runtime
            .staged_meshes_for_camera(highest, 640, 480)
            .is_empty(),
        "the camera that looks away stages no mesh"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}

#[test]
fn a_first_wide_frame_stages_the_mesh_the_wide_frustum_sees() -> Result<(), Box<dyn Error>> {
    let scene = temp_scene("wide")?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    let camera = entity_named(&runtime, "MainCamera")?;
    let wide = entity_named(&runtime, "Wide")?;
    let mesh = cube(1.0);
    let mesh_handle = runtime.register_render_mesh(
        mesh.positions.clone(),
        mesh.normals.clone(),
        mesh.indices.clone(),
    );
    runtime.register_render_renderer(Some(wide), Some(mesh_handle), None);
    let handle = runtime.register_render_camera(Some(camera));
    assert_eq!(
        runtime.staged_meshes_for_camera(handle, 1920, 400),
        vec![wide],
        "the first wide frame stages the mesh the wide frustum sees"
    );
    assert!(
        runtime
            .staged_meshes_for_camera(handle, 640, 480)
            .is_empty(),
        "the narrow frustum leaves the wide edge mesh out"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}
