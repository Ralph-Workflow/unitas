use std::error::Error;

use unitas_animation::avatar_mask::AvatarMask;
use unitas_animation::{
    AnimatedValue, AnimationClip, Animator, AnimatorController, AnimatorControllerLayer,
    AnimatorState, ConditionOp, CurveBinding, CurveBindingTarget, FloatCurve, Keyframe,
    LayerBlendingMode, ParameterDef, PropertyCurve, StateMotion, StateTransition,
    TransitionCondition, TransitionTarget, WrapMode,
};

fn pose_clip(name: &str, duration: f32, path: &str, value: f32) -> AnimationClip {
    AnimationClip::new(
        name,
        duration,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new(path, "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, value),
                Keyframe::linear(duration, value),
            ]),
        )],
        Vec::new(),
    )
}

fn ramp_clip(name: &str, duration: f32, path: &str, from: f32, to: f32) -> AnimationClip {
    AnimationClip::new(
        name,
        duration,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new(path, "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, from),
                Keyframe::linear(duration, to),
            ]),
        )],
        Vec::new(),
    )
}

fn linear_curve(from: f32, to: f32, duration: f32) -> FloatCurve {
    FloatCurve::new(vec![
        Keyframe::linear(0.0, from),
        Keyframe::linear(duration, to),
    ])
}

fn vector3_binding(
    path: &str,
    property: &str,
    from: [f32; 3],
    to: [f32; 3],
    duration: f32,
) -> CurveBinding {
    CurveBinding::new(
        CurveBindingTarget::new(path, "Transform", property),
        PropertyCurve::Vector3([
            linear_curve(from[0], to[0], duration),
            linear_curve(from[1], to[1], duration),
            linear_curve(from[2], to[2], duration),
        ]),
    )
}

fn quaternion_binding(
    path: &str,
    property: &str,
    from: [f32; 4],
    to: [f32; 4],
    duration: f32,
) -> CurveBinding {
    CurveBinding::new(
        CurveBindingTarget::new(path, "Transform", property),
        PropertyCurve::Quaternion([
            linear_curve(from[0], to[0], duration),
            linear_curve(from[1], to[1], duration),
            linear_curve(from[2], to[2], duration),
            linear_curve(from[3], to[3], duration),
        ]),
    )
}

// The base layer holds a constant pose; the additive layer ramps away from
// the reference frame its clip has at normalized time 0.
fn additive_controller(blending_mode: LayerBlendingMode, weight: f32) -> AnimatorController {
    let base = AnimationClip::new(
        "Base",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::new("Root", "Transform", "localPosition.x"),
                linear_curve(6.0, 6.0, 1.0),
            ),
            vector3_binding(
                "Root",
                "localPosition",
                [6.0, 0.0, 0.0],
                [6.0, 0.0, 0.0],
                1.0,
            ),
            quaternion_binding(
                "Root",
                "localRotation",
                [0.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 0.0, 1.0],
                1.0,
            ),
        ],
        Vec::new(),
    );
    let additive = AnimationClip::new(
        "Add",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::new("Root", "Transform", "localPosition.x"),
                linear_curve(0.0, 4.0, 1.0),
            ),
            vector3_binding(
                "Root",
                "localPosition",
                [0.0, 0.0, 0.0],
                [4.0, 0.0, 0.0],
                1.0,
            ),
            quaternion_binding(
                "Root",
                "localRotation",
                [0.0, 0.0, 0.0, 1.0],
                [0.0, 0.0, 1.0, 0.0],
                1.0,
            ),
        ],
        Vec::new(),
    );
    let mut controller = AnimatorController::new(
        "Locomotion",
        Vec::new(),
        vec![AnimatorState::new("Base", StateMotion::Clip(base))],
        0,
        Vec::new(),
    );
    controller.layers = vec![AnimatorControllerLayer {
        name: "Additive".to_string(),
        weight,
        mask: None,
        blending_mode,
        ik_pass: false,
        states: vec![AnimatorState::new("Add", StateMotion::Clip(additive))],
        entry_state: 0,
        transitions: Vec::new(),
    }];
    controller
}

fn sample_value(
    result: &unitas_animation::AnimatorStepResult,
    path: &str,
    property: &str,
) -> Option<AnimatedValue> {
    result
        .bindings
        .iter()
        .find(|binding| binding.target.object_path == path && binding.target.property == property)
        .map(|binding| binding.value)
}

fn sample_x(result: &unitas_animation::AnimatorStepResult, path: &str) -> Option<f32> {
    result
        .bindings
        .iter()
        .find(|binding| binding.target.object_path == path)
        .and_then(|binding| match &binding.value {
            unitas_animation::AnimatedValue::Float(v) => Some(*v),
            _ => None,
        })
}

fn require_x(
    result: &unitas_animation::AnimatorStepResult,
    path: &str,
) -> Result<f32, Box<dyn Error>> {
    sample_x(result, path).ok_or_else(|| format!("missing binding for {path}").into())
}

#[test]
fn upper_layer_overrides_base_with_weighted_masked_blend() -> Result<(), Box<dyn Error>> {
    let mut controller = AnimatorController::new(
        "Locomotion",
        vec![ParameterDef::float("wave", 0.0)],
        vec![AnimatorState::new(
            "Base",
            StateMotion::Clip(pose_clip("Base", 1.0, "Root", 0.0)),
        )],
        0,
        Vec::new(),
    );
    controller.layers = vec![AnimatorControllerLayer {
        name: "Upper Body".to_string(),
        weight: 0.5,
        mask: Some(AvatarMask::new("Upper").with_path("Root/Arm")),
        blending_mode: LayerBlendingMode::Override,
        ik_pass: false,
        states: vec![
            AnimatorState::new(
                "Still",
                StateMotion::Clip(pose_clip("Still", 1.0, "Root/Arm", 0.0)),
            ),
            AnimatorState::new(
                "Wave",
                StateMotion::Clip(pose_clip("Wave", 1.0, "Root/Arm", 10.0)),
            ),
        ],
        entry_state: 0,
        transitions: vec![StateTransition::instant(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("wave", ConditionOp::Greater(0.5))],
        )],
    }];

    let mut animator = Animator::new(controller);
    let step = animator.step(0.1);
    // Masked path blends 50/50 with the base layer; masked-out leg is absent.
    assert_eq!(sample_x(&step, "Root"), Some(0.0));
    assert_eq!(sample_x(&step, "Root/Arm"), Some(0.0));
    assert_eq!(sample_x(&step, "Root/Leg"), None);

    animator
        .set_float("wave", 1.0)
        .map_err(|d| format!("{d:?}"))?;
    let step = animator.step(0.1);
    assert_eq!(sample_x(&step, "Root"), Some(0.0));
    // Root/Arm is unique to the upper layer: at weight 0.5 it lerps from the
    // default value, so 10.0 lands halfway at 5.0.
    let arm = require_x(&step, "Root/Arm")?;
    assert!((arm - 5.0).abs() < 1e-4);
    Ok(())
}

#[test]
fn zero_weight_layer_advances_but_does_not_blend() -> Result<(), Box<dyn Error>> {
    let mut controller = AnimatorController::new(
        "Base",
        Vec::new(),
        vec![AnimatorState::new(
            "Base",
            StateMotion::Clip(pose_clip("Base", 1.0, "Root", 2.0)),
        )],
        0,
        Vec::new(),
    );
    controller.layers = vec![AnimatorControllerLayer {
        name: "Silent".to_string(),
        weight: 0.0,
        mask: None,
        blending_mode: LayerBlendingMode::Override,
        ik_pass: false,
        states: vec![AnimatorState::new(
            "Shout",
            StateMotion::Clip(pose_clip("Shout", 1.0, "Root", 99.0)),
        )],
        entry_state: 0,
        transitions: Vec::new(),
    }];

    let mut animator = Animator::new(controller);
    let step = animator.step(0.1);
    let root = require_x(&step, "Root")?;
    assert!((root - 2.0).abs() < 1e-4);
    Ok(())
}

#[test]
fn additive_layer_adds_the_delta_from_its_reference_pose_to_the_layers_below(
) -> Result<(), Box<dyn Error>> {
    let controller = additive_controller(LayerBlendingMode::Additive, 0.5);
    let mut animator = Animator::new(controller);
    // Half a second into the clip the additive layer samples 2.0 while its
    // reference frame (normalized time 0) holds 0.0, so the delta is 2.0 and
    // the layer adds half of it to the base layer's 6.0.
    let step = animator.step(0.5);
    let x = require_x(&step, "Root")?;
    assert!((x - 7.0).abs() < 1e-4, "float delta: {x}");
    let position = sample_value(&step, "Root", "localPosition").ok_or("missing vector3")?;
    let AnimatedValue::Vector3(position) = position else {
        return Err("vector3 binding has another kind".into());
    };
    assert!(
        (position[0] - 7.0).abs() < 1e-4 && position[1].abs() < 1e-4 && position[2].abs() < 1e-4,
        "vector3 delta: {position:?}"
    );
    let rotation = sample_value(&step, "Root", "localRotation").ok_or("missing quaternion")?;
    let AnimatedValue::Quaternion(rotation) = rotation else {
        return Err("quaternion binding has another kind".into());
    };
    // The layer samples the normalized [0,0,0.5,0.5] as [0,0,0.70711,0.70711];
    // identity + ([0,0,0.70711,0.70711] - [0,0,0,1]) * 0.5.
    let half_root = 0.5_f32.sqrt();
    assert!(
        (rotation[0]).abs() < 1e-4
            && (rotation[1]).abs() < 1e-4
            && (rotation[2] - half_root * 0.5).abs() < 1e-4
            && (rotation[3] - (1.0 + (half_root - 1.0) * 0.5)).abs() < 1e-4,
        "quaternion delta: {rotation:?}"
    );
    Ok(())
}

#[test]
fn override_layer_replaces_the_layers_below_where_an_additive_layer_adds_a_delta(
) -> Result<(), Box<dyn Error>> {
    let controller = additive_controller(LayerBlendingMode::Override, 0.5);
    let mut animator = Animator::new(controller);
    let step = animator.step(0.5);
    // The override blend lerps the base layer's 6.0 towards the layer's 2.0.
    let x = require_x(&step, "Root")?;
    assert!((x - 4.0).abs() < 1e-4, "override float: {x}");
    let position = sample_value(&step, "Root", "localPosition").ok_or("missing vector3")?;
    let AnimatedValue::Vector3(position) = position else {
        return Err("vector3 binding has another kind".into());
    };
    assert!(
        (position[0] - 4.0).abs() < 1e-4 && position[1].abs() < 1e-4 && position[2].abs() < 1e-4,
        "override vector3: {position:?}"
    );
    let rotation = sample_value(&step, "Root", "localRotation").ok_or("missing quaternion")?;
    let AnimatedValue::Quaternion(rotation) = rotation else {
        return Err("quaternion binding has another kind".into());
    };
    // The override blend normalizes the halfway quaternion, the additive
    // delta blend does not.
    let magnitude = (rotation[0] * rotation[0]
        + rotation[1] * rotation[1]
        + rotation[2] * rotation[2]
        + rotation[3] * rotation[3])
        .sqrt();
    assert!(
        (magnitude - 1.0).abs() < 1e-4,
        "override quaternion is normalized: {rotation:?}"
    );
    let half_root = 0.5_f32.sqrt();
    assert!(
        (rotation[2] - half_root * 0.5).abs() > 1e-3,
        "override quaternion differs from the additive delta: {rotation:?}"
    );
    Ok(())
}

#[test]
fn additive_layer_with_zero_weight_leaves_the_layers_below_untouched() -> Result<(), Box<dyn Error>>
{
    let controller = additive_controller(LayerBlendingMode::Additive, 0.0);
    let mut animator = Animator::new(controller);
    let step = animator.step(0.5);
    let x = require_x(&step, "Root")?;
    assert!((x - 6.0).abs() < 1e-4, "float untouched: {x}");
    let position = sample_value(&step, "Root", "localPosition").ok_or("missing vector3")?;
    let AnimatedValue::Vector3(position) = position else {
        return Err("vector3 binding has another kind".into());
    };
    assert!(
        (position[0] - 6.0).abs() < 1e-4 && position[1].abs() < 1e-4 && position[2].abs() < 1e-4,
        "vector3 untouched: {position:?}"
    );
    let rotation = sample_value(&step, "Root", "localRotation").ok_or("missing quaternion")?;
    let AnimatedValue::Quaternion(rotation) = rotation else {
        return Err("quaternion binding has another kind".into());
    };
    assert!(
        (rotation[0]).abs() < 1e-4
            && (rotation[1]).abs() < 1e-4
            && (rotation[2]).abs() < 1e-4
            && (rotation[3] - 1.0).abs() < 1e-4,
        "quaternion untouched: {rotation:?}"
    );
    Ok(())
}

#[test]
fn play_on_a_layer_replaces_the_transition_running_on_that_layer() -> Result<(), Box<dyn Error>> {
    let mut controller = AnimatorController::new(
        "Locomotion",
        vec![ParameterDef::float("go", 0.0)],
        vec![AnimatorState::new(
            "Base",
            StateMotion::Clip(pose_clip("Base", 1.0, "Root", 5.0)),
        )],
        0,
        Vec::new(),
    );
    controller.layers = vec![AnimatorControllerLayer {
        name: "Arms".to_string(),
        weight: 1.0,
        mask: None,
        blending_mode: LayerBlendingMode::Override,
        ik_pass: false,
        states: vec![
            AnimatorState::new(
                "Rest",
                StateMotion::Clip(pose_clip("Rest", 1.0, "Root/Arm", 10.0)),
            ),
            AnimatorState::new(
                "Wave",
                StateMotion::Clip(pose_clip("Wave", 1.0, "Root/Arm", 20.0)),
            ),
        ],
        entry_state: 0,
        transitions: vec![StateTransition::new(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("go", ConditionOp::Greater(0.5))],
            false,
            0.0,
            1.0,
        )],
    }];

    let mut animator = Animator::new(controller);
    animator
        .set_float("go", 1.0)
        .map_err(|d| format!("{d:?}"))?;
    // The transition runs for a second and blends the arm pose halfway.
    let step = animator.step(0.5);
    let arm = require_x(&step, "Root/Arm")?;
    assert!((arm - 15.0).abs() < 1e-4, "transition blend: {arm}");

    // A play on layer 1 replaces the transition that runs on layer 1.
    animator.play_on_layer(1, 1, None);
    let step = animator.step(0.0);
    let arm = require_x(&step, "Root/Arm")?;
    assert!((arm - 20.0).abs() < 1e-4, "replaced transition: {arm}");
    // The base layer keeps its state and its pose.
    assert_eq!(animator.current_state_info().state_index, 0);
    let root = require_x(&step, "Root")?;
    assert!((root - 5.0).abs() < 1e-4, "base layer pose: {root}");
    Ok(())
}

#[test]
fn play_on_a_layer_selects_the_state_on_that_layer() -> Result<(), Box<dyn Error>> {
    let mut controller = AnimatorController::new(
        "Locomotion",
        Vec::new(),
        vec![
            AnimatorState::new(
                "Base0",
                StateMotion::Clip(pose_clip("Base0", 1.0, "Root", 5.0)),
            ),
            AnimatorState::new(
                "Base1",
                StateMotion::Clip(pose_clip("Base1", 1.0, "Root", 7.0)),
            ),
        ],
        0,
        Vec::new(),
    );
    controller.layers = vec![AnimatorControllerLayer {
        name: "Arms".to_string(),
        weight: 1.0,
        mask: None,
        blending_mode: LayerBlendingMode::Override,
        ik_pass: false,
        states: vec![
            AnimatorState::new(
                "Rest",
                StateMotion::Clip(pose_clip("Rest", 1.0, "Root/Arm", 10.0)),
            ),
            AnimatorState::new(
                "Wave",
                StateMotion::Clip(pose_clip("Wave", 1.0, "Root/Arm", 20.0)),
            ),
        ],
        entry_state: 0,
        transitions: Vec::new(),
    }];

    let mut animator = Animator::new(controller);
    // State index 1 exists on both layers; the play targets layer 1 only.
    animator.play_on_layer(1, 1, None);
    let step = animator.step(0.0);
    let arm = require_x(&step, "Root/Arm")?;
    assert!((arm - 20.0).abs() < 1e-4, "layer state: {arm}");
    assert_eq!(animator.current_state_info().state_index, 0);
    let root = require_x(&step, "Root")?;
    assert!((root - 5.0).abs() < 1e-4, "base layer pose: {root}");
    Ok(())
}

#[test]
fn layer_controller_survives_binary_wire_roundtrip() -> Result<(), Box<dyn Error>> {
    let mut controller = AnimatorController::new(
        "Roundtrip",
        vec![ParameterDef::float("w", 0.0)],
        vec![AnimatorState::new(
            "Base",
            StateMotion::Clip(pose_clip("Base", 1.0, "Root", 0.0)),
        )],
        0,
        Vec::new(),
    );
    controller.layers = vec![
        AnimatorControllerLayer {
            name: "Masked".to_string(),
            weight: 0.25,
            mask: Some(AvatarMask::new("M").with_path("Root/Arm")),
            blending_mode: LayerBlendingMode::Override,
            ik_pass: false,
            states: vec![AnimatorState::new(
                "A",
                StateMotion::BlendTreeDirect {
                    children: vec![("w".to_string(), pose_clip("A1", 1.0, "Root/Arm", 8.0))],
                },
            )],
            entry_state: 0,
            transitions: Vec::new(),
        },
        AnimatorControllerLayer {
            name: "Additive".to_string(),
            weight: 1.0,
            mask: None,
            blending_mode: LayerBlendingMode::Additive,
            ik_pass: false,
            states: vec![AnimatorState::new(
                "B",
                StateMotion::Clip(ramp_clip("B", 1.0, "Root/Leg", 0.0, 4.0)),
            )],
            entry_state: 0,
            transitions: Vec::new(),
        },
    ];

    let bytes = controller.encode_binary();
    let decoded = AnimatorController::decode_binary(&bytes)?;
    assert_eq!(decoded, controller);

    let mut animator = Animator::new(decoded);
    animator.set_float("w", 1.0).map_err(|d| format!("{d:?}"))?;
    let step = animator.step(0.1);
    // Layer 0 contributes Root/Arm at weight 0.25 (8.0 * 0.25 = 2.0, lerped
    // from the default); layer 1 is additive, so it adds the delta between
    // its sampled pose (0.4 at 0.1 s) and its reference frame (0.0), which
    // the lower layers do not animate at all.
    let arm = require_x(&step, "Root/Arm")?;
    assert!((arm - 2.0).abs() < 1e-3);
    let leg = require_x(&step, "Root/Leg")?;
    assert!((leg - 0.4).abs() < 1e-3);
    Ok(())
}
