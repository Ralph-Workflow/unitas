use std::error::Error;

use unitas_animation::{
    AnimatedValue, AnimationClip, AnimationDiagnostic, AnimationEvent, Animator,
    AnimatorController, AnimatorFrame, AnimatorState, AnimatorStepResult, AnimatorUpdateMode,
    BlendTree2DMode, ConditionOp, CurveBinding, CurveBindingTarget, FloatCurve, InterruptionSource,
    Keyframe, ParameterDef, PropertyCurve, StateMachineCallbackKind, StateMotion, StateTransition,
    TransitionCondition, TransitionTarget, WrapMode,
};

fn simple_clip(name: &str, duration: f32, x0: f32, x1: f32) -> AnimationClip {
    AnimationClip::new(
        name,
        duration,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, x0),
                Keyframe::linear(duration, x1),
            ]),
        )],
        Vec::new(),
    )
}

fn build_combat_controller() -> AnimatorController {
    AnimatorController::new(
        "Combat",
        vec![
            ParameterDef::bool("grounded", false),
            ParameterDef::int("stance", 0),
            ParameterDef::bool("override", false),
        ],
        vec![
            AnimatorState::new("Air", StateMotion::Clip(simple_clip("Air", 1.0, 0.0, 1.0))),
            AnimatorState::new(
                "Ready",
                StateMotion::Clip(simple_clip("Ready", 1.0, 5.0, 5.0)),
            ),
        ],
        0,
        vec![
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![
                    TransitionCondition::new("grounded", ConditionOp::If),
                    TransitionCondition::new("stance", ConditionOp::Equals(2)),
                ],
            ),
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![TransitionCondition::new("override", ConditionOp::If)],
            ),
            StateTransition::instant(
                1,
                TransitionTarget::State(0),
                vec![
                    TransitionCondition::new("grounded", ConditionOp::IfNot),
                    TransitionCondition::new("stance", ConditionOp::NotEqual(2)),
                ],
            ),
        ],
    )
}

fn build_blend_idle_clip() -> AnimationClip {
    AnimationClip::new(
        "Idle",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::new("", "Transform", "localPosition.x"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 0.0), Keyframe::linear(1.0, 0.0)]),
            ),
            CurveBinding::new(
                CurveBindingTarget::new("", "Transform", "localRotation"),
                PropertyCurve::Quaternion([
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, 1.0)]),
                ]),
            ),
        ],
        Vec::new(),
    )
}

fn build_blend_walk_clip(s: f32) -> AnimationClip {
    AnimationClip::new(
        "Walk",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::new("", "Transform", "localPosition.x"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 4.0), Keyframe::linear(1.0, 4.0)]),
            ),
            CurveBinding::new(
                CurveBindingTarget::new("", "Transform", "localRotation"),
                PropertyCurve::Quaternion([
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, s)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, s)]),
                ]),
            ),
        ],
        Vec::new(),
    )
}

fn build_blend_run_clip(s: f32) -> AnimationClip {
    AnimationClip::new(
        "Run",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::new("", "Transform", "localPosition.x"),
                FloatCurve::new(vec![
                    Keyframe::linear(0.0, 10.0),
                    Keyframe::linear(1.0, 10.0),
                ]),
            ),
            CurveBinding::new(
                CurveBindingTarget::new("", "Transform", "localRotation"),
                PropertyCurve::Quaternion([
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, s)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
                    FloatCurve::new(vec![Keyframe::linear(0.0, s)]),
                ]),
            ),
        ],
        Vec::new(),
    )
}

fn build_broken_controller() -> AnimatorController {
    let invalid_clip = AnimationClip::new(
        "BadClip",
        1.0,
        60.0,
        WrapMode::Once,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "", "localPosition.x"),
            FloatCurve::new(vec![Keyframe::linear(0.0, 1.0)]),
        )],
        Vec::new(),
    );

    AnimatorController::new(
        "Broken",
        vec![ParameterDef::float("speed", 0.0)],
        vec![
            AnimatorState::new("Entry", StateMotion::Clip(invalid_clip)),
            AnimatorState::new("EmptyMotion", StateMotion::None),
            AnimatorState::new(
                "BadBlend",
                StateMotion::BlendTree1D {
                    parameter: "missing_blend_param".to_string(),
                    thresholds: Vec::new(),
                },
            ),
            AnimatorState::new(
                "Orphan",
                StateMotion::Clip(simple_clip("OrphanClip", 1.0, 0.0, 1.0)),
            ),
        ],
        0,
        vec![
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![TransitionCondition::new(
                    "missing_cond_param",
                    ConditionOp::If,
                )],
            ),
            StateTransition::instant(0, TransitionTarget::State(1), Vec::new()),
            StateTransition::instant(0, TransitionTarget::State(2), Vec::new()),
        ],
    )
}

fn build_disjoint_fade_clip_a() -> AnimationClip {
    AnimationClip::new(
        "A",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::transform("", "localPosition.x"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
            ),
            CurveBinding::float(
                CurveBindingTarget::transform("", "localPosition.y"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 3.0)]),
            ),
        ],
        Vec::new(),
    )
}

fn build_disjoint_fade_clip_b() -> AnimationClip {
    AnimationClip::new(
        "B",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::transform("", "localPosition.x"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 10.0)]),
            ),
            CurveBinding::float(
                CurveBindingTarget::transform("", "localPosition.z"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 7.0)]),
            ),
        ],
        Vec::new(),
    )
}

fn build_outcome_28_parameters() -> Vec<ParameterDef> {
    vec![
        ParameterDef::float("vel_x", 1.0),
        ParameterDef::float("vel_y", 0.0),
        ParameterDef::float("w_right", 0.25),
        ParameterDef::float("w_up", 0.75),
        ParameterDef::bool("to_direct", false),
        ParameterDef::trigger("interrupt"),
    ]
}

fn build_outcome_28_states() -> Vec<AnimatorState> {
    let clip_center = simple_clip("Center", 1.0, 0.0, 0.0);
    let clip_right = simple_clip("Right", 1.0, 10.0, 10.0);
    let clip_up = simple_clip("Up", 1.0, 0.0, 20.0);

    let tree_2d = StateMotion::BlendTree2D {
        mode: BlendTree2DMode::SimpleDirectional,
        parameter_x: "vel_x".to_string(),
        parameter_y: "vel_y".to_string(),
        children: vec![
            ([0.0, 0.0], clip_center),
            ([1.0, 0.0], clip_right.clone()),
            ([0.0, 1.0], clip_up.clone()),
        ],
    };

    let tree_direct = StateMotion::BlendTreeDirect {
        children: vec![
            ("w_right".to_string(), clip_right.clone()),
            ("w_up".to_string(), clip_up.clone()),
        ],
    };

    vec![
        AnimatorState::new("State2D", tree_2d),
        AnimatorState::new("StateDirect", tree_direct),
        AnimatorState::new("InterruptedTarget", StateMotion::Clip(clip_right)),
    ]
}

fn build_outcome_28_transitions() -> Vec<StateTransition> {
    let mut tr_a_to_b = StateTransition::new(
        0,
        TransitionTarget::State(1),
        vec![TransitionCondition::new("to_direct", ConditionOp::If)],
        false,
        0.0,
        1.0,
    );
    tr_a_to_b.interruption_source = InterruptionSource::Source;

    let tr_a_to_c = StateTransition::new(
        0,
        TransitionTarget::State(2),
        vec![TransitionCondition::new("interrupt", ConditionOp::If)],
        false,
        0.0,
        0.0,
    );

    vec![tr_a_to_b, tr_a_to_c]
}

fn build_outcome_28_controller() -> AnimatorController {
    AnimatorController::new(
        "ANI001Outcome28",
        build_outcome_28_parameters(),
        build_outcome_28_states(),
        0,
        build_outcome_28_transitions(),
    )
}

fn build_outcome_29_clip_xy() -> AnimationClip {
    AnimationClip::new(
        "MoveXY",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![
            CurveBinding::float(
                CurveBindingTarget::transform("", "localPosition.x"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 1.0), Keyframe::linear(1.0, 5.0)]),
            ),
            CurveBinding::float(
                CurveBindingTarget::transform("", "localPosition.y"),
                FloatCurve::new(vec![Keyframe::linear(0.0, 2.0), Keyframe::linear(1.0, 8.0)]),
            ),
        ],
        Vec::new(),
    )
}

fn build_outcome_29_clip_x_only() -> AnimationClip {
    AnimationClip::new(
        "MoveXOnly",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::transform("", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, 10.0),
                Keyframe::linear(1.0, 10.0),
            ]),
        )],
        Vec::new(),
    )
}

fn build_outcome_29_controller() -> AnimatorController {
    AnimatorController::new(
        "ANI001Outcome29",
        vec![ParameterDef::int("phase", 0)],
        vec![
            AnimatorState::with_write_defaults(
                "FullXY",
                StateMotion::Clip(build_outcome_29_clip_xy()),
                true,
            ),
            AnimatorState::with_write_defaults(
                "NoDefaultsX",
                StateMotion::Clip(build_outcome_29_clip_x_only()),
                false,
            ),
            AnimatorState::with_write_defaults(
                "WithDefaultsX",
                StateMotion::Clip(build_outcome_29_clip_x_only()),
                true,
            ),
        ],
        0,
        vec![
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![TransitionCondition::new("phase", ConditionOp::Equals(1))],
            ),
            StateTransition::instant(
                1,
                TransitionTarget::State(2),
                vec![TransitionCondition::new("phase", ConditionOp::Equals(2))],
            ),
        ],
    )
}

fn build_outcome_27_controller() -> AnimatorController {
    let clip = AnimationClip::new(
        "ReverseEvents",
        1.0,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, 0.0),
                Keyframe::linear(1.0, 10.0),
            ]),
        )],
        vec![
            AnimationEvent::new(0.25, "Quarter"),
            AnimationEvent::new(0.45, "NearHalf"),
        ],
    );
    AnimatorController::new(
        "ReverseController",
        Vec::new(),
        vec![AnimatorState::new("Run", StateMotion::Clip(clip))],
        0,
        Vec::new(),
    )
}

fn fired_event_names(result: &AnimatorStepResult) -> Vec<&str> {
    result
        .fired_events
        .iter()
        .map(|e| e.function_name.as_str())
        .collect()
}

fn build_callback_order_controller() -> AnimatorController {
    AnimatorController::new(
        "CallbackOrder",
        vec![ParameterDef::trigger("go")],
        vec![
            AnimatorState::new("A", StateMotion::Clip(simple_clip("A", 1.0, 0.0, 1.0))),
            AnimatorState::new("B", StateMotion::Clip(simple_clip("B", 1.0, 2.0, 3.0))),
        ],
        0,
        vec![StateTransition::new(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("go", ConditionOp::If)],
            false,
            0.0,
            0.5,
        )],
    )
}

fn trace_callbacks(result: &AnimatorStepResult) -> Vec<String> {
    result
        .callbacks
        .iter()
        .map(|callback| format!("{:?}:{}", callback.kind, callback.state_index))
        .collect()
}

fn expected_callback_order() -> Vec<Vec<&'static str>> {
    vec![
        vec!["OnStateMachineEnter:0"],
        vec!["OnStateUpdate:0"],
        vec!["OnStateEnter:1", "OnStateUpdate:0"],
        vec!["OnStateUpdate:0", "OnStateUpdate:1"],
        vec!["OnStateUpdate:0", "OnStateUpdate:1"],
        vec!["OnStateUpdate:0", "OnStateUpdate:1"],
        vec!["OnStateExit:0"],
        vec!["OnStateUpdate:1"],
    ]
}

fn build_any_state_controller() -> AnimatorController {
    AnimatorController::new(
        "AnyState",
        vec![
            ParameterDef::trigger("react"),
            ParameterDef::bool("walk", false),
        ],
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 0.0)),
            ),
            AnimatorState::new(
                "Walk",
                StateMotion::Clip(simple_clip("Walk", 1.0, 1.0, 1.0)),
            ),
            AnimatorState::new(
                "React",
                StateMotion::Clip(simple_clip("React", 1.0, 2.0, 2.0)),
            ),
        ],
        0,
        vec![
            StateTransition::any_state(
                TransitionTarget::State(2),
                vec![TransitionCondition::new("react", ConditionOp::If)],
            ),
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![TransitionCondition::new("walk", ConditionOp::If)],
            ),
        ],
    )
}

fn build_any_state_self_controller(allow_self: bool) -> AnimatorController {
    AnimatorController::new(
        "AnyStateSelf",
        vec![ParameterDef::trigger("react")],
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 0.0)),
            ),
            AnimatorState::new(
                "React",
                StateMotion::Clip(simple_clip("React", 1.0, 2.0, 2.0)),
            ),
        ],
        0,
        vec![StateTransition::any_state(
            TransitionTarget::State(1),
            vec![TransitionCondition::new("react", ConditionOp::If)],
        )
        .with_can_transition_to_self(allow_self)],
    )
}

fn build_keep_state_controller() -> AnimatorController {
    AnimatorController::new(
        "KeepState",
        vec![ParameterDef::bool("go", false)],
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 0.0)),
            ),
            AnimatorState::new("Run", StateMotion::Clip(simple_clip("Run", 1.0, 1.0, 1.0))),
        ],
        0,
        vec![StateTransition::instant(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("go", ConditionOp::If)],
        )],
    )
}

#[test]
fn animator_starts_in_entry_state_and_advances_normalized_time_with_speed() {
    let controller = AnimatorController::new(
        "Locomotion",
        Vec::new(),
        vec![AnimatorState::with_speed(
            "Idle",
            StateMotion::Clip(simple_clip("IdleClip", 2.0, 0.0, 4.0)),
            1.5,
        )],
        0,
        Vec::new(),
    );

    let mut animator = Animator::new(controller);
    animator.set_speed(2.0);
    assert!((animator.speed() - 2.0).abs() < 1e-6);

    let step = animator.step(0.25);
    let info = step.state_info;
    assert_eq!(info.state_index, 0);
    assert_eq!(info.state_name, "Idle");
    assert!((info.normalized_time - 0.375).abs() < 1e-5);
    assert_eq!(step.bindings.len(), 1);
    let AnimatedValue::Float(x) = step.bindings[0].value else {
        assert_eq!(step.bindings[0].value, AnimatedValue::Float(0.0));
        return;
    };
    assert!((x - 1.5).abs() < 1e-5);
}

#[test]
fn float_parameter_greater_and_less_conditions_drive_transition() {
    let controller = AnimatorController::new(
        "SpeedCtrl",
        vec![ParameterDef::float("speed", 0.0)],
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 0.0)),
            ),
            AnimatorState::new(
                "Run",
                StateMotion::Clip(simple_clip("Run", 1.0, 10.0, 20.0)),
            ),
        ],
        0,
        vec![
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![TransitionCondition::new("speed", ConditionOp::Greater(0.5))],
            ),
            StateTransition::instant(
                1,
                TransitionTarget::State(0),
                vec![TransitionCondition::new("speed", ConditionOp::Less(0.2))],
            ),
        ],
    );

    let mut animator = Animator::new(controller);
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_name, "Idle");

    assert_eq!(animator.set_float("speed", 1.0), Ok(()));
    assert_eq!(animator.get_float("speed"), Some(1.0));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_name, "Run");

    assert_eq!(animator.set_float("speed", 0.1), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_name, "Idle");
}

#[test]
fn int_and_bool_parameters_and_and_or_transition_semantics() {
    let controller = build_combat_controller();

    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_bool("grounded", true), Ok(()));
    assert_eq!(animator.get_bool("grounded"), Some(true));
    assert_eq!(animator.set_int("stance", 1), Ok(()));
    assert_eq!(animator.get_int("stance"), Some(1));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 0);

    assert_eq!(animator.set_int("stance", 2), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 1);

    assert_eq!(animator.set_bool("grounded", false), Ok(()));
    assert_eq!(animator.set_int("stance", 0), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 0);

    assert_eq!(animator.set_bool("override", true), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 1);
}

#[test]
fn trigger_parameter_is_consumed_when_transition_fires_and_can_be_reset() {
    let controller = AnimatorController::new(
        "JumpCtrl",
        vec![ParameterDef::trigger("jump")],
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 0.0)),
            ),
            AnimatorState::new(
                "Jump",
                StateMotion::Clip(simple_clip("Jump", 1.0, 1.0, 2.0)),
            ),
        ],
        0,
        vec![StateTransition::instant(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("jump", ConditionOp::If)],
        )],
    );

    let mut animator = Animator::new(controller);
    assert_eq!(animator.is_trigger_set("jump"), Some(false));
    assert_eq!(animator.set_trigger("jump"), Ok(()));
    assert_eq!(animator.is_trigger_set("jump"), Some(true));
    assert_eq!(animator.reset_trigger("jump"), Ok(()));
    assert_eq!(animator.is_trigger_set("jump"), Some(false));

    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 0);

    assert_eq!(animator.set_trigger("jump"), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 1);
    assert_eq!(animator.is_trigger_set("jump"), Some(false));
}

#[test]
fn has_exit_time_waits_for_normalized_time_threshold_and_exit_target_returns_to_entry() {
    let controller = AnimatorController::new(
        "AttackChain",
        Vec::new(),
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 0.0)),
            ),
            AnimatorState::new(
                "Attack",
                StateMotion::Clip(simple_clip("Attack", 2.0, 0.0, 10.0)),
            ),
        ],
        0,
        vec![
            StateTransition::with_exit_time(0, TransitionTarget::State(1), Vec::new(), 0.5, 0.0),
            StateTransition::with_exit_time(1, TransitionTarget::Exit, Vec::new(), 0.8, 0.0),
        ],
    );

    let mut animator = Animator::new(controller);
    animator.step(0.3);
    assert_eq!(animator.current_state_info().state_name, "Idle");

    animator.step(0.25);
    assert_eq!(animator.current_state_info().state_name, "Attack");

    animator.step(1.0);
    assert_eq!(animator.current_state_info().state_name, "Attack");

    animator.step(0.7);
    assert_eq!(animator.current_state_info().state_name, "Idle");
}

#[test]
fn crossfade_transition_duration_blends_source_and_destination_until_completion() {
    let controller = AnimatorController::new(
        "Crossfade",
        vec![ParameterDef::bool("go", false)],
        vec![
            AnimatorState::new("A", StateMotion::Clip(simple_clip("A", 10.0, 0.0, 0.0))),
            AnimatorState::new("B", StateMotion::Clip(simple_clip("B", 10.0, 10.0, 10.0))),
        ],
        0,
        vec![StateTransition::new(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("go", ConditionOp::If)],
            false,
            0.0,
            1.0,
        )],
    );

    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_bool("go", true), Ok(()));

    let mid = animator.step(0.4);
    assert!(mid.state_info.is_in_transition);
    assert_eq!(mid.state_info.state_index, 0);
    assert_eq!(mid.state_info.next_state_index, Some(1));
    assert!((mid.state_info.weight - 0.6).abs() < 1e-5);
    assert!((mid.state_info.next_state_weight - 0.4).abs() < 1e-5);
    let AnimatedValue::Float(val) = mid.bindings[0].value else {
        assert_eq!(mid.bindings[0].value, AnimatedValue::Float(0.0));
        return;
    };
    assert!((val - 4.0).abs() < 1e-4);

    let done = animator.step(0.7);
    assert!(!done.state_info.is_in_transition);
    assert_eq!(done.state_info.state_index, 1);
    assert_eq!(done.state_info.next_state_index, None);
    assert_eq!(done.state_info.weight, 1.0);
    assert_eq!(done.bindings[0].value, AnimatedValue::Float(10.0));
}

#[test]
fn blend_tree_1d_interpolates_adjacent_clips_and_normalizes_quaternions() {
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let clip_idle = build_blend_idle_clip();
    let clip_walk = build_blend_walk_clip(s);
    let clip_run = build_blend_run_clip(s);

    let controller = AnimatorController::new(
        "BlendCtrl",
        vec![ParameterDef::float("speed", 0.5)],
        vec![AnimatorState::new(
            "Move",
            StateMotion::BlendTree1D {
                parameter: "speed".to_string(),
                thresholds: vec![(0.0, clip_idle), (1.0, clip_walk), (2.0, clip_run)],
            },
        )],
        0,
        Vec::new(),
    );

    let mut animator = Animator::new(controller);
    let step = animator.step(0.1);
    assert_eq!(step.bindings.len(), 2);
    assert_eq!(step.bindings[0].value, AnimatedValue::Float(2.0));
    let AnimatedValue::Quaternion(q) = step.bindings[1].value else {
        assert_eq!(step.bindings[1].value, AnimatedValue::Float(0.0));
        return;
    };
    let len = (q[0] * q[0] + q[1] * q[1] + q[2] * q[2] + q[3] * q[3]).sqrt();
    assert!((len - 1.0).abs() < 1e-5);

    assert_eq!(animator.set_float("speed", 1.5), Ok(()));
    let step2 = animator.step(0.1);
    assert_eq!(step2.bindings[0].value, AnimatedValue::Float(7.0));
}

#[test]
fn controller_validation_reports_all_five_diagnostic_categories() {
    let diagnostics = build_broken_controller().validate();
    assert!(diagnostics.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::MissingMotion { state_name } if state_name == "EmptyMotion"
    )));
    assert!(diagnostics.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::InvalidParameterReference { parameter, .. }
            if parameter == "missing_cond_param"
    )));
    assert!(diagnostics.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::InvalidParameterReference { parameter, .. }
            if parameter == "missing_blend_param"
    )));
    assert!(diagnostics.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::UnreachableState { state_name } if state_name == "Orphan"
    )));
    assert!(diagnostics.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::InvalidBinding { property, .. } if property == "localPosition.x"
    )));
    assert!(diagnostics.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::ConflictingTransition { source_state, .. } if source_state == "Entry"
    )));
}

#[test]
fn invalid_parameter_mutation_returns_typed_diagnostic() {
    let controller = AnimatorController::new(
        "Simple",
        vec![ParameterDef::float("speed", 1.0)],
        vec![AnimatorState::new(
            "Idle",
            StateMotion::Clip(simple_clip("Idle", 1.0, 0.0, 1.0)),
        )],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    let err = animator.set_float("nonexistent", 2.0);
    assert!(matches!(
        err,
        Err(AnimationDiagnostic::InvalidParameterReference { .. })
    ));
    let wrong_type = animator.set_bool("speed", true);
    assert!(matches!(
        wrong_type,
        Err(AnimationDiagnostic::InvalidParameterReference { .. })
    ));
}

#[test]
fn animator_step_collects_clip_events_from_active_state() {
    let clip = AnimationClip::new(
        "Action",
        1.0,
        60.0,
        WrapMode::Once,
        Vec::new(),
        vec![AnimationEvent::with_string(0.25, "OnHit", "sword")],
    );
    let controller = AnimatorController::new(
        "EvtCtrl",
        Vec::new(),
        vec![AnimatorState::new("Action", StateMotion::Clip(clip))],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    let step1 = animator.step(0.2);
    assert!(step1.fired_events.is_empty());
    let step2 = animator.step(0.1);
    assert_eq!(step2.fired_events.len(), 1);
    assert_eq!(step2.fired_events[0].function_name, "OnHit");
    assert_eq!(step2.fired_events[0].string_parameter, "sword");
}

#[test]
fn empty_controller_steps_gracefully_with_default_state_info() {
    let controller = AnimatorController::new("Empty", Vec::new(), Vec::new(), 0, Vec::new());
    let mut animator = Animator::new(controller);
    let res = animator.step(0.5);
    assert_eq!(res.state_info.state_index, 0);
    assert_eq!(res.state_info.state_name, "");
    assert!(res.bindings.is_empty());
    assert!(res.fired_events.is_empty());
}

#[test]
fn state_marked_is_exit_immediately_cycles_back_to_entry_state_on_transition() {
    let controller = AnimatorController::new(
        "ExitStateTest",
        vec![ParameterDef::trigger("finish")],
        vec![
            AnimatorState::new(
                "Main",
                StateMotion::Clip(simple_clip("Main", 1.0, 2.0, 2.0)),
            ),
            AnimatorState {
                name: "ExitNode".to_string(),
                motion: StateMotion::None,
                speed: 1.0,
                is_exit: true,
                write_defaults: true,
            },
        ],
        0,
        vec![StateTransition::instant(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("finish", ConditionOp::If)],
        )],
    );
    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_trigger("finish"), Ok(()));
    let step = animator.step(0.1);
    assert_eq!(step.state_info.state_index, 0);
    assert_eq!(step.state_info.state_name, "Main");
}

#[test]
fn blend_tree_1d_clamps_below_min_and_above_max_thresholds() {
    let controller = AnimatorController::new(
        "ClampBlend",
        vec![ParameterDef::float("blend", -10.0)],
        vec![AnimatorState::new(
            "Tree",
            StateMotion::BlendTree1D {
                parameter: "blend".to_string(),
                thresholds: vec![
                    (0.0, simple_clip("Low", 1.0, 1.0, 1.0)),
                    (1.0, simple_clip("High", 2.0, 5.0, 5.0)),
                ],
            },
        )],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    let low_step = animator.step(0.1);
    assert_eq!(low_step.bindings[0].value, AnimatedValue::Float(1.0));
    assert_eq!(low_step.state_info.length, 1.0);

    assert_eq!(animator.set_float("blend", 10.0), Ok(()));
    let high_step = animator.step(0.1);
    assert_eq!(high_step.bindings[0].value, AnimatedValue::Float(5.0));
    assert_eq!(high_step.state_info.length, 2.0);
}

#[test]
fn crossfade_transition_merges_disjoint_and_overlapping_bindings() {
    let clip_a = build_disjoint_fade_clip_a();
    let clip_b = build_disjoint_fade_clip_b();
    let controller = AnimatorController::new(
        "DisjointFade",
        vec![ParameterDef::bool("fade", true)],
        vec![
            AnimatorState::new("A", StateMotion::Clip(clip_a)),
            AnimatorState::new("B", StateMotion::Clip(clip_b)),
        ],
        0,
        vec![StateTransition::new(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("fade", ConditionOp::If)],
            false,
            0.0,
            1.0,
        )],
    );
    let mut animator = Animator::new(controller);
    let step = animator.step(0.5);
    assert_eq!(step.bindings.len(), 3);
    assert_eq!(step.bindings[0].value, AnimatedValue::Float(5.0));
    assert_eq!(step.bindings[1].value, AnimatedValue::Float(3.0));
    assert_eq!(step.bindings[2].value, AnimatedValue::Float(7.0));
}

#[test]
fn validation_catches_incompatible_condition_operators_and_non_float_blend_parameter() {
    let controller = AnimatorController::new(
        "TypeMismatch",
        vec![
            ParameterDef::bool("flag", false),
            ParameterDef::float("flt", 0.0),
        ],
        vec![AnimatorState::new(
            "Tree",
            StateMotion::BlendTree1D {
                parameter: "flag".to_string(),
                thresholds: vec![(0.0, simple_clip("C", 1.0, 0.0, 1.0))],
            },
        )],
        0,
        vec![
            StateTransition::instant(
                0,
                TransitionTarget::Exit,
                vec![TransitionCondition::new("flag", ConditionOp::Greater(0.5))],
            ),
            StateTransition::instant(
                0,
                TransitionTarget::Exit,
                vec![TransitionCondition::new("flt", ConditionOp::Equals(1))],
            ),
        ],
    );
    let diags = controller.validate();
    assert_eq!(
        diags
            .iter()
            .filter(|d| matches!(d, AnimationDiagnostic::InvalidParameterReference { .. }))
            .count(),
        3
    );
    for d in &diags {
        assert!(!d.to_string().is_empty());
    }
}

#[test]
fn validation_catches_invalid_transform_property_and_out_of_bounds_transition_states() {
    let bad_transform_clip = AnimationClip::new(
        "BadTransform",
        1.0,
        60.0,
        WrapMode::Once,
        vec![CurveBinding::float(
            CurveBindingTarget::transform("", "eulerAngles.x"),
            FloatCurve::new(vec![Keyframe::linear(0.0, 0.0)]),
        )],
        Vec::new(),
    );
    let controller = AnimatorController::new(
        "BoundsCheck",
        Vec::new(),
        vec![AnimatorState::new(
            "Only",
            StateMotion::Clip(bad_transform_clip),
        )],
        0,
        vec![
            StateTransition::instant(0, TransitionTarget::State(5), Vec::new()),
            StateTransition::instant(9, TransitionTarget::State(0), Vec::new()),
        ],
    );
    let diags = controller.validate();
    assert!(diags.iter().any(|d| matches!(
        d,
        AnimationDiagnostic::InvalidBinding { property, .. } if property == "eulerAngles.x"
    )));
    assert_eq!(
        diags
            .iter()
            .filter(|d| matches!(d, AnimationDiagnostic::ConflictingTransition { .. }))
            .count(),
        2
    );
}

#[test]
fn int_parameter_greater_and_less_conditions_evaluate_against_float_thresholds() {
    let controller = AnimatorController::new(
        "IntCompare",
        vec![ParameterDef::int("combo", 0)],
        vec![
            AnimatorState::new("S0", StateMotion::Clip(simple_clip("C0", 1.0, 0.0, 0.0))),
            AnimatorState::new("S1", StateMotion::Clip(simple_clip("C1", 1.0, 1.0, 1.0))),
        ],
        0,
        vec![
            StateTransition::instant(
                0,
                TransitionTarget::State(1),
                vec![TransitionCondition::new("combo", ConditionOp::Greater(2.5))],
            ),
            StateTransition::instant(
                1,
                TransitionTarget::State(0),
                vec![TransitionCondition::new("combo", ConditionOp::Less(1.5))],
            ),
        ],
    );
    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_int("combo", 3), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 1);

    assert_eq!(animator.set_int("combo", 1), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 0);
}

#[test]
fn trigger_if_not_condition_allows_transition_when_trigger_is_unset() {
    let controller = AnimatorController::new(
        "TriggerIfNot",
        vec![ParameterDef::trigger("block")],
        vec![
            AnimatorState::new("S0", StateMotion::Clip(simple_clip("C0", 1.0, 0.0, 0.0))),
            AnimatorState::new("S1", StateMotion::Clip(simple_clip("C1", 1.0, 1.0, 1.0))),
        ],
        0,
        vec![StateTransition::instant(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("block", ConditionOp::IfNot)],
        )],
    );
    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_trigger("block"), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 0);

    assert_eq!(animator.reset_trigger("block"), Ok(()));
    animator.step(0.1);
    assert_eq!(animator.current_state_info().state_index, 1);
}

#[test]
fn negative_or_nan_step_delta_time_does_not_corrupt_state_time() {
    let controller = AnimatorController::new(
        "SafeStep",
        Vec::new(),
        vec![AnimatorState::new(
            "Idle",
            StateMotion::Clip(simple_clip("Idle", 2.0, 0.0, 4.0)),
        )],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    animator.step(0.5);
    let t_before = animator.current_state_info().normalized_time;
    animator.step(-1.0);
    animator.step(f32::NAN);
    assert_eq!(animator.current_state_info().normalized_time, t_before);
}

#[test]
fn animator_speed_zero_pauses_state_and_crossfade_progression() {
    let controller = AnimatorController::new(
        "PauseCtrl",
        vec![ParameterDef::bool("go", true)],
        vec![
            AnimatorState::new("S0", StateMotion::Clip(simple_clip("C0", 1.0, 0.0, 10.0))),
            AnimatorState::new("S1", StateMotion::Clip(simple_clip("C1", 1.0, 10.0, 20.0))),
        ],
        0,
        vec![StateTransition::new(
            0,
            TransitionTarget::State(1),
            vec![TransitionCondition::new("go", ConditionOp::If)],
            false,
            0.0,
            1.0,
        )],
    );
    let mut animator = Animator::new(controller);
    animator.step(0.25);
    assert!(animator.current_state_info().is_in_transition);
    let w_before = animator.current_state_info().next_state_weight;

    animator.set_speed(0.0);
    animator.step(1.0);
    assert!(animator.current_state_info().is_in_transition);
    assert_eq!(animator.current_state_info().next_state_weight, w_before);
}

#[test]
fn parameter_getters_return_none_on_unknown_or_mismatched_type() {
    let controller = AnimatorController::new(
        "Getters",
        vec![
            ParameterDef::float("f", 1.0),
            ParameterDef::int("i", 2),
            ParameterDef::bool("b", true),
            ParameterDef::trigger("t"),
        ],
        Vec::new(),
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    assert_eq!(animator.get_float("i"), None);
    assert_eq!(animator.get_int("f"), None);
    assert_eq!(animator.get_bool("t"), None);
    assert_eq!(animator.is_trigger_set("b"), None);
    assert_eq!(animator.get_float("missing"), None);
    assert!(animator.set_int("f", 1).is_err());
    assert!(animator.set_trigger("b").is_err());
    assert!(animator.reset_trigger("b").is_err());
    assert!(animator.set_trigger("missing").is_err());
    assert!(animator.reset_trigger("missing").is_err());
    assert_eq!(animator.controller().name, "Getters");
    assert!(animator.diagnostics().is_empty());
}

#[test]
fn ani_001_outcome_28_2d_and_direct_blend_trees_interruption_sources_and_callback_order() {
    let controller = build_outcome_28_controller();

    assert!(
        controller.validate().is_empty(),
        "ANI-001 outcome 28: 2D and Direct blend tree controller must validate cleanly"
    );

    let mut animator = Animator::new(controller);
    let s1 = animator.step(0.1);
    assert_eq!(
        s1.bindings[0].value,
        AnimatedValue::Float(10.0),
        "ANI-001 outcome 28: 2D blend tree at (1, 0) must sample Right clip"
    );
    assert_eq!(
        s1.callbacks[0].kind,
        StateMachineCallbackKind::OnStateMachineEnter,
        "ANI-001 outcome 28: OnStateMachineEnter fires on initial evaluation"
    );

    assert_eq!(animator.set_bool("to_direct", true), Ok(()));
    let s2 = animator.step(0.2);
    assert!(s2.state_info.is_in_transition);
    assert_eq!(s2.state_info.next_state_index, Some(1));
    assert!(
        s2.callbacks
            .iter()
            .any(|cb| cb.kind == StateMachineCallbackKind::OnStateEnter && cb.state_index == 1),
        "ANI-001 outcome 28: OnStateEnter fires on destination state when transition starts"
    );

    assert_eq!(animator.set_trigger("interrupt"), Ok(()));
    let s3 = animator.step(0.1);
    assert_eq!(
        s3.state_info.state_index, 2,
        "ANI-001 outcome 28: transition with InterruptionSource::Source must allow source transition to interrupt active transition"
    );
    assert!(
        s3.callbacks
            .iter()
            .any(|cb| cb.kind == StateMachineCallbackKind::OnStateExit && cb.state_index == 0),
        "ANI-001 outcome 28: OnStateExit fires when source state is left"
    );
}

#[test]
fn ani_001_outcome_29_write_defaults_on_vs_off_across_transitions() {
    let controller = build_outcome_29_controller();

    let mut animator = Animator::new(controller);
    let step0 = animator.step(0.5);
    let y0 = step0
        .bindings
        .iter()
        .find(|b| b.target.property == "localPosition.y")
        .map(|b| b.value);
    assert_eq!(y0, Some(AnimatedValue::Float(5.0)));

    assert_eq!(animator.set_int("phase", 1), Ok(()));
    let step1 = animator.step(0.1);
    let has_y_in_no_defaults = step1
        .bindings
        .iter()
        .any(|b| b.target.property == "localPosition.y");
    assert!(
        !has_y_in_no_defaults,
        "ANI-001 outcome 29: Write Defaults off must not emit default binding for unanimated property"
    );

    assert_eq!(animator.set_int("phase", 2), Ok(()));
    let step2 = animator.step(0.1);
    let y2 = step2
        .bindings
        .iter()
        .find(|b| b.target.property == "localPosition.y")
        .map(|b| b.value);
    assert_eq!(
        y2,
        Some(AnimatedValue::Float(2.0)),
        "ANI-001 outcome 29: Write Defaults on must restore captured default value (2.0) for unanimated property"
    );
}

#[test]
fn ani_001_outcome_27_negative_animator_speed_plays_a_state_in_reverse_and_fires_events_backwards()
{
    let controller = build_outcome_27_controller();
    let mut animator = Animator::new(controller);

    let forward = animator.step(0.6);
    assert_eq!(
        fired_event_names(&forward),
        vec!["Quarter", "NearHalf"],
        "ANI-001 outcome 27: forward playback must fire events in ascending time order"
    );

    animator.set_speed(-1.0);
    assert_eq!(
        animator.speed(),
        -1.0,
        "ANI-001 outcome 27: a negative animator speed must be kept so the state plays in reverse"
    );
    let backward = animator.step(0.5);
    assert_eq!(
        fired_event_names(&backward),
        vec!["NearHalf", "Quarter"],
        "ANI-001 outcome 27: reverse playback must fire events in descending time order"
    );
    assert!(
        (backward.state_info.normalized_time - 0.1).abs() < 1e-5,
        "ANI-001 outcome 27: reverse playback must rewind the normalized time"
    );

    let clamped = animator.step(0.5);
    assert!(
        clamped.fired_events.is_empty(),
        "ANI-001 outcome 27: reverse playback past the clip start must not fire events"
    );
    assert!(
        clamped.state_info.normalized_time.abs() < 1e-6,
        "ANI-001 outcome 27: reverse playback must hold at the clip start"
    );
}

#[test]
fn ani_001_outcome_28_state_transition_trigger_callback_order_is_observable() {
    let controller = build_callback_order_controller();

    let mut animator = Animator::new(controller);
    let mut order: Vec<Vec<String>> = Vec::new();

    order.push(trace_callbacks(&animator.step(0.1)));
    order.push(trace_callbacks(&animator.step(0.1)));

    assert_eq!(animator.set_trigger("go"), Ok(()));
    let transition_start = animator.step(0.1);
    order.push(trace_callbacks(&transition_start));
    assert!(
        transition_start.state_info.is_in_transition,
        "ANI-001 outcome 28: a trigger condition must start the transition in the same evaluation"
    );
    assert_eq!(
        animator.is_trigger_set("go"),
        Some(false),
        "ANI-001 outcome 28: the transition must consume the trigger it fired on"
    );

    order.push(trace_callbacks(&animator.step(0.1)));
    order.push(trace_callbacks(&animator.step(0.1)));
    order.push(trace_callbacks(&animator.step(0.1)));
    order.push(trace_callbacks(&animator.step(0.1)));
    order.push(trace_callbacks(&animator.step(0.1)));

    assert_eq!(
        order,
        expected_callback_order(),
        "ANI-001 outcome 28: state machine behaviour callbacks must fire in the documented order"
    );

    let last = animator.step(0.1);
    assert!(
        last.callbacks
            .iter()
            .all(|callback| callback.kind == StateMachineCallbackKind::OnStateUpdate),
        "ANI-001 outcome 28: after the transition only the destination state reports updates"
    );
}

#[test]
fn ani_001_any_state_transition_fires_from_multiple_source_states() -> Result<(), Box<dyn Error>> {
    let controller = build_any_state_controller();

    assert_eq!(
        controller.transitions[0].source(),
        unitas_animation::controller::TransitionSource::AnyState,
        "ANI-001: an any state transition reports the any state source"
    );

    let decoded = AnimatorController::decode_binary(&controller.encode_binary())?;
    assert_eq!(
        decoded.transitions[0].source(),
        unitas_animation::controller::TransitionSource::AnyState,
        "ANI-001: the binary controller format keeps the any state source"
    );

    let mut animator = Animator::new(controller);
    for source in [0usize, 1] {
        animator.play(source);
        animator.step(0.1);
        assert_eq!(
            animator.current_state_info().state_index,
            source,
            "ANI-001: the animator must sit in the requested source state"
        );
        assert_eq!(animator.set_trigger("react"), Ok(()));
        animator.step(0.1);
        assert_eq!(
            animator.current_state_info().state_index,
            2,
            "ANI-001: the any state transition must fire from source state {source}"
        );
    }
    Ok(())
}

#[test]
fn ani_001_any_state_transition_honours_can_transition_to_self() {
    let mut blocked = Animator::new(build_any_state_self_controller(false));
    assert_eq!(blocked.set_trigger("react"), Ok(()));
    blocked.step(0.1);
    assert_eq!(blocked.current_state_info().state_index, 1);
    blocked.step(0.25);
    let running = blocked.current_state_info();
    assert!((running.normalized_time - 0.25).abs() < 1e-5);
    assert_eq!(blocked.set_trigger("react"), Ok(()));
    blocked.step(0.1);
    let held = blocked.current_state_info();
    assert_eq!(held.state_index, 1);
    assert!(
        (held.normalized_time - 0.35).abs() < 1e-5,
        "ANI-001: with Can Transition To Self disabled the any state transition must not restart the destination state"
    );

    let mut allowed = Animator::new(build_any_state_self_controller(true));
    assert_eq!(allowed.set_trigger("react"), Ok(()));
    allowed.step(0.1);
    assert_eq!(allowed.current_state_info().state_index, 1);
    allowed.step(0.25);
    let running = allowed.current_state_info();
    assert!((running.normalized_time - 0.25).abs() < 1e-5);
    assert_eq!(allowed.set_trigger("react"), Ok(()));
    allowed.step(0.1);
    let restarted = allowed.current_state_info();
    assert_eq!(restarted.state_index, 1);
    assert!(
        (restarted.normalized_time - 0.0).abs() < 1e-5,
        "ANI-001: with Can Transition To Self enabled the any state transition restarts the destination state"
    );
}

#[test]
fn ani_001_any_state_transition_with_exit_time_waits_for_the_normalized_time() {
    let controller = AnimatorController::new(
        "AnyStateExitTime",
        vec![ParameterDef::trigger("react")],
        vec![
            AnimatorState::new(
                "Idle",
                StateMotion::Clip(simple_clip("Idle", 2.0, 0.0, 0.0)),
            ),
            AnimatorState::new(
                "React",
                StateMotion::Clip(simple_clip("React", 1.0, 2.0, 2.0)),
            ),
        ],
        0,
        vec![StateTransition::any_state_with_exit_time(
            TransitionTarget::State(1),
            vec![TransitionCondition::new("react", ConditionOp::If)],
            0.5,
            0.0,
        )],
    );

    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_trigger("react"), Ok(()));
    animator.step(0.5);
    assert_eq!(
        animator.current_state_info().state_index,
        0,
        "ANI-001: an any state transition with an exit time waits for the normalized time"
    );
    animator.step(0.5);
    assert_eq!(
        animator.current_state_info().state_index,
        1,
        "ANI-001: an any state transition with an exit time fires once the normalized time is reached"
    );
}

#[test]
fn ani_001_keep_animator_state_on_disable_preserves_state_and_time() {
    let controller = build_keep_state_controller();

    let mut animator = Animator::new(controller);
    assert_eq!(animator.set_bool("go", true), Ok(()));
    animator.step(0.25);
    assert_eq!(animator.current_state_info().state_index, 1);
    animator.step(0.5);
    let running = animator.current_state_info();
    assert!((running.normalized_time - 0.5).abs() < 1e-5);

    animator.set_keep_state_on_disable(true);
    assert!(animator.keep_state_on_disable());
    animator.reset();
    let kept = animator.current_state_info();
    assert_eq!(
        kept.state_index, 1,
        "ANI-001: keepAnimatorStateOnDisable must preserve the current state across a reset"
    );
    assert!(
        (kept.normalized_time - running.normalized_time).abs() < 1e-5,
        "ANI-001: keepAnimatorStateOnDisable must preserve the state time across a reset"
    );
    assert_eq!(
        animator.get_bool("go"),
        Some(true),
        "ANI-001: keepAnimatorStateOnDisable must preserve parameter values across a reset"
    );

    animator.set_keep_state_on_disable(false);
    assert!(!animator.keep_state_on_disable());
    animator.reset();
    let reset = animator.current_state_info();
    assert_eq!(
        reset.state_index, 0,
        "ANI-001: without keepAnimatorStateOnDisable a reset returns to the entry state"
    );
    assert!(
        (reset.normalized_time - 0.0).abs() < 1e-5,
        "ANI-001: without keepAnimatorStateOnDisable a reset clears the state time"
    );
    assert_eq!(
        animator.get_bool("go"),
        Some(false),
        "ANI-001: without keepAnimatorStateOnDisable a reset restores the default parameter values"
    );
}

#[test]
fn play_with_a_normalized_time_starts_the_state_at_that_fraction_of_the_clip() {
    let controller = AnimatorController::new(
        "Run",
        Vec::new(),
        vec![AnimatorState::new(
            "Run",
            StateMotion::Clip(simple_clip("Run", 2.0, 0.0, 10.0)),
        )],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    animator.play_on_layer(0, 0, Some(0.5));
    let step = animator.step(0.0);
    let x = step
        .bindings
        .iter()
        .find(|binding| binding.target.property == "localPosition.x")
        .and_then(|binding| match binding.value {
            AnimatedValue::Float(value) => Some(value),
            _ => None,
        })
        .unwrap_or(f32::NAN);
    assert!((x - 5.0).abs() < 1e-5, "normalized time start: {x}");
    let info = animator.current_state_info();
    assert!(
        (info.normalized_time - 0.5).abs() < 1e-5,
        "normalized time: {}",
        info.normalized_time
    );
}

#[test]
fn play_with_a_normalized_time_beyond_the_clip_length_loops_the_clip() {
    let controller = AnimatorController::new(
        "Run",
        Vec::new(),
        vec![AnimatorState::new(
            "Run",
            StateMotion::Clip(simple_clip("Run", 2.0, 0.0, 10.0)),
        )],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    animator.play_on_layer(0, 0, Some(1.5));
    let step = animator.step(0.0);
    let x = step
        .bindings
        .iter()
        .find(|binding| binding.target.property == "localPosition.x")
        .and_then(|binding| match binding.value {
            AnimatedValue::Float(value) => Some(value),
            _ => None,
        })
        .unwrap_or(f32::NAN);
    assert!((x - 5.0).abs() < 1e-5, "looped normalized time: {x}");
}

fn animate_physics_controller() -> AnimatorController {
    AnimatorController::new(
        "Move",
        Vec::new(),
        vec![AnimatorState::new(
            "Move",
            StateMotion::Clip(simple_clip("Move", 1.0, 0.0, 1.0)),
        )],
        0,
        Vec::new(),
    )
}

fn sampled_x(result: &AnimatorStepResult) -> f32 {
    result
        .bindings
        .iter()
        .find(|binding| binding.target.property == "localPosition.x")
        .and_then(|binding| match binding.value {
            AnimatedValue::Float(value) => Some(value),
            _ => None,
        })
        .unwrap_or(f32::NAN)
}

#[test]
fn animate_physics_advances_exactly_one_fixed_step_per_evaluation() {
    let mut animator = Animator::new(animate_physics_controller());
    animator.set_update_mode(AnimatorUpdateMode::AnimatePhysics);

    let fixed_phase = AnimatorFrame::new(0.02, 0.0, 0.02);
    let step = animator.step_frame(&fixed_phase);

    assert!(
        (step.state_info.normalized_time - 0.02).abs() < 1e-5,
        "a fixed-phase frame advances one fixed step: {}",
        step.state_info.normalized_time
    );
    assert!(
        (sampled_x(&step) - 0.02).abs() < 1e-5,
        "the sampled output advances one fixed step: {}",
        sampled_x(&step)
    );
}

#[test]
fn animate_physics_ignores_a_render_sized_scaled_delta() {
    let mut animator = Animator::new(animate_physics_controller());
    animator.set_update_mode(AnimatorUpdateMode::AnimatePhysics);

    let render_sized = AnimatorFrame::new(0.25, 0.25, 0.02);
    let step = animator.step_frame(&render_sized);

    assert!(
        (step.state_info.normalized_time - 0.02).abs() < 1e-5,
        "the AnimatePhysics advance comes from the fixed delta, not the render delta: {}",
        step.state_info.normalized_time
    );
    assert!(
        (sampled_x(&step) - 0.02).abs() < 1e-5,
        "the sampled output advances one fixed step: {}",
        sampled_x(&step)
    );
}

fn constant_clip(name: &str, value: f32) -> AnimationClip {
    AnimationClip::new(
        name,
        1.0,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, value),
                Keyframe::linear(1.0, value),
            ]),
        )],
        Vec::new(),
    )
}

fn blend_tree_2d_mode_sample(mode: BlendTree2DMode, px: f32, py: f32) -> f32 {
    let children = vec![
        ([0.0, 0.0], constant_clip("Center", 0.0)),
        ([1.0, 0.0], constant_clip("Right", 100.0)),
        ([0.0, 1.0], constant_clip("Up", 10.0)),
    ];
    let controller = AnimatorController::new(
        "BlendTree2DModes",
        vec![
            ParameterDef::float("vel_x", px),
            ParameterDef::float("vel_y", py),
        ],
        vec![AnimatorState::new(
            "Locomotion",
            StateMotion::BlendTree2D {
                mode,
                parameter_x: "vel_x".to_string(),
                parameter_y: "vel_y".to_string(),
                children,
            },
        )],
        0,
        Vec::new(),
    );
    let mut animator = Animator::new(controller);
    let step = animator.step(0.0);
    let AnimatedValue::Float(v) = step.bindings[0].value else {
        assert_eq!(step.bindings[0].value, AnimatedValue::Float(0.0));
        return 0.0;
    };
    v
}

#[test]
fn blend_tree_2d_modes_yield_distinct_weights_for_identical_children() {
    let px = 0.5;
    let py = 0.5;
    let simple = blend_tree_2d_mode_sample(BlendTree2DMode::SimpleDirectional, px, py);
    let free_dir = blend_tree_2d_mode_sample(BlendTree2DMode::FreeformDirectional, px, py);
    let free_cart = blend_tree_2d_mode_sample(BlendTree2DMode::FreeformCartesian, px, py);

    assert!(
        (simple - 55.0).abs() < 1e-3,
        "SimpleDirectional at (0.5,0.5) blends Right/Up equally (no center): {simple}"
    );
    assert!(
        (free_cart - (110.0 / 3.0)).abs() < 1e-3,
        "FreeformCartesian at (0.5,0.5) equal gradient-band thirds: {free_cart}"
    );
    assert!(
        (simple - free_dir).abs() > 1e-3,
        "SimpleDirectional and FreeformDirectional must differ: {simple} vs {free_dir}"
    );
    assert!(
        (simple - free_cart).abs() > 1e-3,
        "SimpleDirectional and FreeformCartesian must differ: {simple} vs {free_cart}"
    );
    assert!(
        (free_dir - free_cart).abs() > 1e-3,
        "FreeformDirectional and FreeformCartesian must differ: {free_dir} vs {free_cart}"
    );
}

#[test]
fn blend_tree_2d_freeform_cartesian_uses_gradient_band_not_inverse_distance() {
    let sample = blend_tree_2d_mode_sample(BlendTree2DMode::FreeformCartesian, 0.25, 0.1);
    let expected = 100.0 * (0.25 / 1.1) + 10.0 * (0.1 / 1.1);
    assert!(
        (sample - expected).abs() < 1e-3,
        "FreeformCartesian gradient-band at (0.25,0.1): got {sample}, expected {expected}"
    );
}
