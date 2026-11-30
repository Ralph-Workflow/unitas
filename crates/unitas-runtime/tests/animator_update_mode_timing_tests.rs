use std::error::Error;
use std::path::Path;
use std::sync::Mutex;
use std::sync::MutexGuard;

use unitas_animation::{
    AnimationClip, AnimatorController, AnimatorState, AnimatorUpdateMode, CurveBinding,
    CurveBindingTarget, FloatCurve, Keyframe, StateMotion, WrapMode,
};
use unitas_core::EntityId;
use unitas_runtime::{AnimatorScriptCallbacks, Runtime};

const SCENE_WITH_SCRIPT: &str = "tests/fixtures/scene_with_script.unity";
const CLIP_LENGTH: f32 = 1.0;
const FIXED_TIMESTEP: f64 = 0.1;

static RUN_LOCK: Mutex<()> = Mutex::new(());
static STATE_EVENTS: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());
static MOVE_CALLS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

struct Probe {
    entity: EntityId,
}

fn move_controller(runtime: &mut Runtime) -> Result<u64, Box<dyn Error>> {
    let curve = FloatCurve::new(vec![Keyframe::linear(0.0, 0.0), Keyframe::linear(1.0, 1.0)]);
    let clip = AnimationClip::new(
        "Move",
        CLIP_LENGTH,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.x"),
            curve,
        )],
        Vec::new(),
    );
    let controller = AnimatorController::new(
        "Move",
        Vec::new(),
        vec![AnimatorState::new("Move", StateMotion::Clip(clip))],
        0,
        Vec::new(),
    );
    Ok(runtime.animation_mut().register_controller(controller))
}

fn attach_animator(
    runtime: &mut Runtime,
    update_mode: AnimatorUpdateMode,
) -> Result<Probe, Box<dyn Error>> {
    let entity = runtime.ensure_animator(0);
    let controller = move_controller(runtime)?;
    runtime
        .set_animator_controller(entity, controller)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    runtime
        .animation_mut()
        .set_update_mode(entity, update_mode)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    Ok(Probe { entity })
}

fn normalized_time(runtime: &Runtime, probe: &Probe) -> Result<f32, Box<dyn Error>> {
    match runtime.animation().state_info(probe.entity) {
        Ok(info) => Ok(info.normalized_time),
        Err(message) => Err(format!("state info unavailable: {message}").into()),
    }
}

fn position_x(runtime: &Runtime, probe: &Probe) -> Result<f32, Box<dyn Error>> {
    match runtime.animation().transform(probe.entity) {
        Some(transform) => Ok(transform.translation[0]),
        None => Err(String::from("animator transform missing").into()),
    }
}

fn approx(value: f32, expected: f32) -> bool {
    (value - expected).abs() < 1e-4
}

fn lock_run() -> MutexGuard<'static, ()> {
    RUN_LOCK.lock().unwrap_or_else(|p| p.into_inner())
}

fn reset_recorders() {
    STATE_EVENTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clear();
    MOVE_CALLS.lock().unwrap_or_else(|p| p.into_inner()).clear();
}

extern "C" fn record_state_event(
    _handle: u64,
    entity: u64,
    kind: u32,
    _layer_index: u32,
    _state_name: *const u8,
    _state_name_len: u32,
    _machine_name: *const u8,
    _machine_name_len: u32,
) {
    STATE_EVENTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push((entity, kind));
}

extern "C" fn record_animator_ik(_handle: u64, _entity: u64, _layer_index: u32) {}

extern "C" fn record_animator_move(
    _handle: u64,
    entity: u64,
    _delta_position: *const f32,
    _delta_rotation: *const f32,
) -> u32 {
    MOVE_CALLS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .push(entity);
    0
}

fn state_event_kinds(entity: EntityId) -> Vec<u32> {
    STATE_EVENTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(recorded, _)| *recorded == entity.as_u64())
        .map(|(_, kind)| *kind)
        .collect()
}

fn move_call_count(entity: EntityId) -> usize {
    MOVE_CALLS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|recorded| **recorded == entity.as_u64())
        .count()
}

fn scripted_animator(
    update_mode: AnimatorUpdateMode,
) -> Result<(Runtime, EntityId), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(SCENE_WITH_SCRIPT))?;
    runtime.set_maximum_delta_time(1.0);
    let probe = attach_animator(&mut runtime, update_mode)?;
    // The runtime's first tick only initializes scripts, so the player loop
    // that owns the animation phase starts with the second tick.
    runtime.tick(0.0)?;
    runtime.set_animator_script_callbacks(AnimatorScriptCallbacks {
        state_event: record_state_event,
        animator_ik: record_animator_ik,
        animator_move: record_animator_move,
    });
    Ok((runtime, probe.entity))
}

fn root_motion_delta_x(runtime: &Runtime, entity: EntityId) -> Result<f32, Box<dyn Error>> {
    let root_motion = runtime
        .animation()
        .root_motion(entity)
        .ok_or("animator root motion missing")?;
    Ok(root_motion.delta_position[0])
}

#[test]
fn paused_time_scale_advances_only_unscaled_time_animators() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(SCENE_WITH_SCRIPT))?;
    runtime.set_maximum_delta_time(1.0);
    let normal = attach_animator(&mut runtime, AnimatorUpdateMode::Normal)?;
    let unscaled = attach_animator(&mut runtime, AnimatorUpdateMode::UnscaledTime)?;
    runtime.set_time_scale(0.0);
    runtime.tick(0.0)?;
    runtime.tick(0.25)?;
    assert!(
        approx(normalized_time(&runtime, &normal)?, 0.0),
        "a Normal animator must not advance while time scale is zero"
    );
    assert!(
        approx(normalized_time(&runtime, &unscaled)?, 0.25),
        "an UnscaledTime animator must advance by unscaled frame time while paused"
    );
    assert!(
        approx(position_x(&runtime, &unscaled)?, 0.25),
        "the unscaled advance must reach the sampled transform writeback"
    );
    assert!(approx(position_x(&runtime, &normal)?, 0.0));
    Ok(())
}

#[test]
fn animate_physics_animators_advance_once_per_actual_fixed_step() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(SCENE_WITH_SCRIPT))?;
    runtime.set_maximum_delta_time(1.0);
    let normal = attach_animator(&mut runtime, AnimatorUpdateMode::Normal)?;
    let physics = attach_animator(&mut runtime, AnimatorUpdateMode::AnimatePhysics)?;
    assert!(runtime.set_fixed_timestep(0.1));
    runtime.tick(0.0)?;
    runtime.tick(0.25)?;
    // One rendered frame of 0.25s with a 0.1s fixed timestep runs exactly two
    // fixed iterations, so the physics animator advances 0.2, not the 0.25s
    // render delta.
    assert!(
        approx(normalized_time(&runtime, &physics)?, 0.2),
        "an AnimatePhysics animator must advance exactly once per actual fixed step"
    );
    assert!(approx(position_x(&runtime, &physics)?, 0.2));
    assert!(
        approx(normalized_time(&runtime, &normal)?, 0.25),
        "a Normal animator advances by the scaled render delta at the animation point"
    );
    Ok(())
}

#[test]
fn animate_physics_animators_do_not_advance_without_fixed_steps() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(SCENE_WITH_SCRIPT))?;
    runtime.set_maximum_delta_time(1.0);
    let physics = attach_animator(&mut runtime, AnimatorUpdateMode::AnimatePhysics)?;
    assert!(runtime.set_fixed_timestep(0.2));
    runtime.tick(0.0)?;
    // A 0.15s scaled frame accumulates below the 0.2s fixed timestep, so no
    // fixed iteration runs and the physics animator must not advance even
    // though the render frame animated.
    runtime.tick(0.15)?;
    assert!(
        approx(normalized_time(&runtime, &physics)?, 0.0),
        "an AnimatePhysics animator must not advance at the regular animation point"
    );
    Ok(())
}

#[test]
fn runtime_mode_change_takes_effect_on_the_next_frame() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(SCENE_WITH_SCRIPT))?;
    runtime.set_maximum_delta_time(1.0);
    let physics = attach_animator(&mut runtime, AnimatorUpdateMode::AnimatePhysics)?;
    assert!(runtime.set_fixed_timestep(0.1));
    runtime.tick(0.0)?;
    // First frame: 0.05s accumulates below the 0.1s fixed timestep, so zero
    // fixed iterations run and the physics animator stays idle at the render
    // phase. The second frame of 0.2s runs two fixed iterations.
    runtime.tick(0.05)?;
    assert!(
        approx(normalized_time(&runtime, &physics)?, 0.0),
        "no fixed iteration, no physics-animator advance"
    );
    runtime.tick(0.2)?;
    let before = normalized_time(&runtime, &physics)?;
    assert!(
        before > 0.0,
        "the physics animator advances while in AnimatePhysics mode"
    );
    runtime
        .animation_mut()
        .set_update_mode(physics.entity, AnimatorUpdateMode::Normal)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    runtime.tick(0.2)?;
    let after = normalized_time(&runtime, &physics)?;
    assert!(
        approx(after, before + 0.2),
        "a runtime mode change to Normal must advance exactly the next render delta once, got {after} vs {}",
        before + 0.2
    );
    Ok(())
}

#[test]
fn normal_animator_receives_one_state_event_and_one_move_call_per_frame()
-> Result<(), Box<dyn Error>> {
    let _run = lock_run();
    reset_recorders();
    let (mut runtime, entity) = scripted_animator(AnimatorUpdateMode::Normal)?;
    assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
    // One rendered frame of 0.25s with a 0.1s fixed timestep runs two fixed
    // iterations and one regular evaluation, but a Normal animator is only
    // evaluated by the regular phase, so it must be told about exactly once.
    runtime.tick(0.25)?;
    let kinds = state_event_kinds(entity);
    let moves = move_call_count(entity);
    assert_eq!(
        (kinds.len(), moves),
        (1, 1),
        "a Normal animator must receive exactly one state event and one OnAnimatorMove call per frame, got {kinds:?} and {moves} move calls"
    );
    assert!(
        approx(root_motion_delta_x(&runtime, entity)?, 0.25),
        "a Normal animator must deliver the frame's own root-motion delta"
    );
    Ok(())
}

#[test]
fn unscaled_time_animator_receives_one_state_event_and_one_move_call_per_frame()
-> Result<(), Box<dyn Error>> {
    let _run = lock_run();
    reset_recorders();
    let (mut runtime, entity) = scripted_animator(AnimatorUpdateMode::UnscaledTime)?;
    assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
    runtime.tick(0.25)?;
    let kinds = state_event_kinds(entity);
    let moves = move_call_count(entity);
    assert_eq!(
        (kinds.len(), moves),
        (1, 1),
        "an UnscaledTime animator must receive exactly one state event and one OnAnimatorMove call per frame, got {kinds:?} and {moves} move calls"
    );
    assert!(
        approx(root_motion_delta_x(&runtime, entity)?, 0.25),
        "an UnscaledTime animator must deliver the frame's own root-motion delta"
    );
    Ok(())
}

#[test]
fn animate_physics_animator_receives_one_state_event_and_one_move_call_per_fixed_iteration()
-> Result<(), Box<dyn Error>> {
    let _run = lock_run();
    reset_recorders();
    let (mut runtime, entity) = scripted_animator(AnimatorUpdateMode::AnimatePhysics)?;
    assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
    // The frame runs two fixed iterations, and an AnimatePhysics animator is
    // evaluated by each of them, so it must be told about exactly twice.
    runtime.tick(0.25)?;
    let kinds = state_event_kinds(entity);
    let moves = move_call_count(entity);
    assert_eq!(
        (kinds.len(), moves),
        (2, 2),
        "an AnimatePhysics animator must receive exactly one state event and one OnAnimatorMove call per fixed iteration, got {kinds:?} and {moves} move calls"
    );
    assert!(
        approx(root_motion_delta_x(&runtime, entity)?, 0.1),
        "an AnimatePhysics animator must deliver the fixed-step root-motion delta"
    );
    Ok(())
}

#[test]
fn a_second_frame_does_not_replay_the_previous_frame_delivery() -> Result<(), Box<dyn Error>> {
    let _run = lock_run();
    reset_recorders();
    let (mut runtime, entity) = scripted_animator(AnimatorUpdateMode::Normal)?;
    assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
    runtime.tick(0.25)?;
    assert_eq!(
        (state_event_kinds(entity).len(), move_call_count(entity)),
        (1, 1),
        "the first frame must deliver one state event and one move call"
    );
    reset_recorders();
    // The second frame is longer, so its own root-motion delta is 0.5 and not
    // the 0.25 the first frame delivered. A delivery of the previous frame's
    // delta would show up as an extra state event or move call.
    runtime.tick(0.5)?;
    let kinds = state_event_kinds(entity);
    let moves = move_call_count(entity);
    assert_eq!(
        (kinds.len(), moves),
        (1, 1),
        "the second frame must deliver exactly one state event and one OnAnimatorMove call, got {kinds:?} and {moves} move calls"
    );
    assert!(
        approx(root_motion_delta_x(&runtime, entity)?, 0.5),
        "the second frame must deliver its own root-motion delta, not the first frame's"
    );
    Ok(())
}
