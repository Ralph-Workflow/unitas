use std::error::Error;
use std::path::Path;

use unitas_animation::{
    AnimationClip, AnimatorController, AnimatorState, AnimatorUpdateMode, CurveBinding,
    CurveBindingTarget, FloatCurve, Keyframe, StateMotion, WrapMode,
};
use unitas_core::EntityId;
use unitas_runtime::Runtime;

const SCENE_WITH_SCRIPT: &str = "tests/fixtures/scene_with_script.unity";
const CLIP_LENGTH: f32 = 1.0;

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

#[test]
fn paused_time_scale_advances_only_unscaled_time_animators() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_scene(Path::new(SCENE_WITH_SCRIPT))?;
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
    runtime.load_scene(Path::new(SCENE_WITH_SCRIPT))?;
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
    runtime.load_scene(Path::new(SCENE_WITH_SCRIPT))?;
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
    runtime.load_scene(Path::new(SCENE_WITH_SCRIPT))?;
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
