use std::error::Error;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use unitas_animation::{
    AnimationClip, AnimationEvent, AnimatorController, AnimatorCullingMode, AnimatorState,
    CurveBinding, CurveBindingTarget, FloatCurve, Keyframe, StateMotion, WrapMode,
};
use unitas_core::EntityId;
use unitas_render::cube;
use unitas_runtime::Runtime;

const SCENE_YAML: &str = "%YAML 1.1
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
--- !u!1 &2000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Animated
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
";

const CAMERA_Z: f32 = -10.0;
const CAMERA_Z_PAST_SUBJECT: f32 = 10.0;
const CLIP_LENGTH: f32 = 1.0;
const EVENT_TIME: f32 = 0.15;
const FRAME_DELTA: f64 = 0.1;

fn temp_scene(name: &str) -> Result<PathBuf, Box<dyn Error>> {
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|elapsed| elapsed.as_nanos())
        .unwrap_or(0);
    let root = std::env::temp_dir().join(format!(
        "unitas_animator_culling_{name}_{}_{nanos}",
        std::process::id()
    ));
    std::fs::create_dir_all(root.join("Assets").join("Scenes"))?;
    let path = root
        .join("Assets")
        .join("Scenes")
        .join("AnimatorCullingScene.unity");
    std::fs::write(&path, SCENE_YAML)?;
    Ok(path)
}

fn entity_named(runtime: &Runtime, name: &str) -> Result<EntityId, Box<dyn Error>> {
    runtime
        .find_entity_by_name(name)
        .ok_or_else(|| format!("scene entity {name} not found").into())
}

fn moving_controller() -> AnimatorController {
    let curve = FloatCurve::new(vec![
        Keyframe::linear(0.0, 0.0),
        Keyframe::linear(CLIP_LENGTH, 1.0),
    ]);
    let clip = AnimationClip::new(
        "Move",
        CLIP_LENGTH,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::transform("", "localPosition.x"),
            curve,
        )],
        vec![AnimationEvent::new(EVENT_TIME, "Step")],
    );
    AnimatorController::new(
        "Move",
        Vec::new(),
        vec![AnimatorState::new("Move", StateMotion::Clip(clip))],
        0,
        Vec::new(),
    )
}

fn attach_animator(
    runtime: &mut Runtime,
    entity: EntityId,
    culling: AnimatorCullingMode,
) -> Result<EntityId, Box<dyn Error>> {
    let animator = runtime.ensure_animator(entity.as_u64());
    let controller = runtime
        .animation_mut()
        .register_controller(moving_controller());
    runtime
        .set_animator_controller(animator, controller)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    runtime
        .animation_mut()
        .set_culling_mode(animator, culling)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    Ok(animator)
}

fn normalized_time(runtime: &Runtime, entity: EntityId) -> Result<f32, Box<dyn Error>> {
    let info = runtime
        .animation()
        .state_info(entity)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    Ok(info.normalized_time)
}

fn take_events(runtime: &mut Runtime, entity: EntityId) -> usize {
    runtime.animation_mut().take_fired_events(entity).len()
}

fn park_camera(runtime: &mut Runtime, camera: EntityId, z: f32) -> Result<(), Box<dyn Error>> {
    let graph = runtime
        .scene_graph_mut()
        .ok_or("the loaded scene has no graph")?;
    let transform = graph
        .transform_mut(camera)
        .ok_or("the camera has no transform")?;
    transform.translation = [0.0, 0.0, z];
    Ok(())
}

fn scene_runtime(name: &str) -> Result<(Runtime, EntityId, EntityId, PathBuf), Box<dyn Error>> {
    let scene = temp_scene(name)?;
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(&scene)?;
    runtime.set_maximum_delta_time(1.0);
    let camera = entity_named(&runtime, "MainCamera")?;
    let animated = entity_named(&runtime, "Animated")?;
    let mesh = cube(1.0);
    let mesh_handle = runtime.register_render_mesh(
        mesh.positions.clone(),
        mesh.normals.clone(),
        mesh.indices.clone(),
    );
    runtime.register_render_renderer(Some(animated), Some(mesh_handle), None);
    runtime.register_render_camera(Some(camera));
    Ok((runtime, camera, animated, scene))
}

fn approx(value: f32, expected: f32) -> bool {
    (value - expected).abs() < 1e-4
}

#[test]
fn cull_completely_freezes_state_and_events_while_offscreen_and_resumes()
-> Result<(), Box<dyn Error>> {
    let (mut runtime, camera, animated, scene) = scene_runtime("complete")?;
    let animator = attach_animator(&mut runtime, animated, AnimatorCullingMode::CullCompletely)?;
    runtime.tick(0.0)?;
    runtime.tick(FRAME_DELTA)?;
    runtime.tick(FRAME_DELTA)?;
    let on_screen = normalized_time(&runtime, animator)?;
    assert!(
        approx(on_screen, 0.2),
        "the animator advances while the camera sees it, got {on_screen}"
    );
    let events = take_events(&mut runtime, animator);
    assert_eq!(
        events, 1,
        "the clip event fires while the camera sees the animator"
    );
    park_camera(&mut runtime, camera, CAMERA_Z_PAST_SUBJECT)?;
    runtime.tick(FRAME_DELTA)?;
    runtime.tick(FRAME_DELTA)?;
    let off_screen = normalized_time(&runtime, animator)?;
    assert!(
        approx(off_screen, on_screen),
        "a Cull Completely animator must not advance off screen, got {off_screen} against {on_screen}"
    );
    let events = take_events(&mut runtime, animator);
    assert_eq!(
        events, 0,
        "a Cull Completely animator must not fire events off screen"
    );
    park_camera(&mut runtime, camera, CAMERA_Z)?;
    runtime.tick(FRAME_DELTA)?;
    let resumed = normalized_time(&runtime, animator)?;
    assert!(
        approx(resumed, on_screen + FRAME_DELTA as f32),
        "the animator resumes exactly one frame of animation on return, got {resumed}"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}

#[test]
fn cull_update_transforms_fires_events_offscreen() -> Result<(), Box<dyn Error>> {
    let (mut runtime, camera, animated, scene) = scene_runtime("transforms")?;
    let animator = attach_animator(
        &mut runtime,
        animated,
        AnimatorCullingMode::CullUpdateTransforms,
    )?;
    runtime.tick(0.0)?;
    runtime.tick(FRAME_DELTA)?;
    park_camera(&mut runtime, camera, CAMERA_Z_PAST_SUBJECT)?;
    runtime.tick(FRAME_DELTA)?;
    let off_screen = normalized_time(&runtime, animator)?;
    assert!(
        approx(off_screen, 0.2),
        "a Cull Update Transforms animator advances off screen, got {off_screen}"
    );
    let events = take_events(&mut runtime, animator);
    assert_eq!(
        events, 1,
        "a Cull Update Transforms animator fires events off screen"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}

#[test]
fn always_animate_unaffected_by_visibility() -> Result<(), Box<dyn Error>> {
    let (mut runtime, camera, animated, scene) = scene_runtime("always")?;
    let animator = attach_animator(&mut runtime, animated, AnimatorCullingMode::AlwaysAnimate)?;
    runtime.tick(0.0)?;
    park_camera(&mut runtime, camera, CAMERA_Z_PAST_SUBJECT)?;
    runtime.tick(FRAME_DELTA)?;
    runtime.tick(FRAME_DELTA)?;
    let off_screen = normalized_time(&runtime, animator)?;
    assert!(
        approx(off_screen, 0.2),
        "an Always Animate animator advances off screen, got {off_screen}"
    );
    let events = take_events(&mut runtime, animator);
    assert_eq!(
        events, 1,
        "an Always Animate animator fires events off screen"
    );
    let _ = std::fs::remove_dir_all(scene.parent().unwrap_or(&scene));
    Ok(())
}
