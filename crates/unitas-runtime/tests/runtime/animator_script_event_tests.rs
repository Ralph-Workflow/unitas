use std::error::Error;
use std::path::Path;
use std::sync::Mutex;
use std::sync::MutexGuard;

use unitas_animation::{
    AnimationClip, AnimatorController, AnimatorControllerLayer, AnimatorState, AnimatorUpdateMode,
    ConditionOp, CurveBinding, CurveBindingTarget, FloatCurve, Keyframe, LayerBlendingMode,
    ParameterDef, StateMachineCallbackKind, StateMotion, StateTransition, TransitionCondition,
    TransitionTarget, WrapMode, decode_controller_binary, encode_controller_binary,
};
use unitas_runtime::animation::AvatarIkGoal as TestAvatarIkGoal;
use unitas_runtime::{
    AnimatorScriptCallbacks, Runtime, test_read_animator_goal_position, test_read_path_buffer,
    test_write_path_buffer, unitas_runtime_animator_attach,
    unitas_runtime_animator_controller_create, unitas_runtime_animator_set_controller,
    unitas_runtime_animator_set_ik_position, unitas_runtime_animator_set_trigger,
    unitas_runtime_animator_state_info, unitas_runtime_destroy, unitas_runtime_error_message,
    unitas_runtime_new, unitas_runtime_path_buffer, unitas_runtime_set_animator_script_callbacks,
    unitas_runtime_set_skeleton_ik_chain, unitas_runtime_tick,
};

const STATE_INFO_SIZE: usize = 80;
const SCENE_WITH_SCRIPT: &str = "tests/fixtures/scene_with_script.unity";

static RUN_LOCK: Mutex<()> = Mutex::new(());

fn lock_run() -> Result<MutexGuard<'static, ()>, Box<dyn Error>> {
    match RUN_LOCK.lock() {
        Ok(guard) => Ok(guard),
        Err(_) => Err(String::from("animator script event run lock poisoned").into()),
    }
}

fn buffer_address(handle: u64, capacity: usize) -> Result<usize, Box<dyn Error>> {
    let address = unitas_runtime_path_buffer(handle, capacity as u64);
    if address == 0 {
        return Err(String::from("path buffer allocation failed").into());
    }
    Ok(address)
}

fn write_bytes(handle: u64, data: &[u8]) -> Result<usize, Box<dyn Error>> {
    let address = buffer_address(handle, data.len())?;
    test_write_path_buffer(handle, data)?;
    Ok(address)
}

fn read_bytes(handle: u64, length: usize) -> Result<Vec<u8>, Box<dyn Error>> {
    let mut bytes = vec![0u8; length];
    if length > 0 {
        let _ = buffer_address(handle, length)?;
    }
    test_read_path_buffer(handle, &mut bytes)?;
    Ok(bytes)
}

fn last_error(handle: u64) -> String {
    let length = unitas_runtime_error_message(handle);
    if length == 0 {
        return String::new();
    }
    String::from_utf8(read_bytes(handle, length as usize).unwrap_or_default()).unwrap_or_default()
}

fn state_position(handle: u64, entity: u64) -> Result<[f32; 3], Box<dyn Error>> {
    let address = buffer_address(handle, STATE_INFO_SIZE)?;
    let code = unitas_runtime_animator_state_info(handle, entity, address as usize);
    if code != 0 {
        return Err(format!("animator state info failed with code {code}").into());
    }
    let bytes = read_bytes(handle, STATE_INFO_SIZE)?;
    let read_f32 = |offset: usize| {
        let mut raw = [0u8; 4];
        raw.copy_from_slice(&bytes[offset..offset + 4]);
        f32::from_le_bytes(raw)
    };
    Ok([read_f32(32), read_f32(36), read_f32(40)])
}

fn tick(handle: u64, delta: f64) -> Result<(), Box<dyn Error>> {
    let code = unitas_runtime_tick(handle, delta);
    if code != 0 {
        return Err(format!("runtime tick failed with code {code}").into());
    }
    Ok(())
}

fn move_clip(name: &str, target_x: f32) -> AnimationClip {
    AnimationClip::new(
        name,
        1.0,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, 0.0),
                Keyframe::linear(1.0, target_x),
            ]),
        )],
        Vec::new(),
    )
}

fn two_state_controller() -> AnimatorController {
    AnimatorController::new(
        "ScriptEvents",
        vec![ParameterDef::trigger("go")],
        vec![
            AnimatorState::new("A", StateMotion::Clip(move_clip("A", 1.0))),
            AnimatorState::new("B", StateMotion::Clip(move_clip("B", 5.0))),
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

fn script_event_runtime(controller: &AnimatorController) -> Result<(u64, u64), Box<dyn Error>> {
    let handle = unitas_runtime_new();
    if handle == 0 {
        return Err(String::from("runtime handle creation failed").into());
    }
    *CURRENT_RUNTIME.lock().unwrap_or_else(|p| p.into_inner()) = Some(handle);
    let bytes = encode_controller_binary(controller);
    let decoded = decode_controller_binary(&bytes)?;
    assert_eq!(
        decoded, *controller,
        "wire round-trip must preserve the controller"
    );
    let address = write_bytes(handle, &bytes)?;
    let controller_handle =
        unitas_runtime_animator_controller_create(handle, address as usize, bytes.len() as u64);
    if controller_handle == 0 {
        return Err(format!(
            "animator controller creation failed: {}",
            last_error(handle)
        )
        .into());
    }
    let entity = unitas_runtime_animator_attach(handle, 0);
    if entity == 0 {
        return Err(String::from("animator attach failed").into());
    }
    if unitas_runtime_animator_set_controller(handle, entity, controller_handle) != 0 {
        return Err(format!(
            "animator controller assignment failed: {}",
            last_error(handle)
        )
        .into());
    }
    Ok((handle, entity))
}

struct RecordedEvent {
    entity: u64,
    kind: u32,
    state_index: u32,
    state_name: String,
    machine_name: String,
}

impl Clone for RecordedEvent {
    fn clone(&self) -> Self {
        Self {
            entity: self.entity,
            kind: self.kind,
            state_index: self.state_index,
            state_name: self.state_name.clone(),
            machine_name: self.machine_name.clone(),
        }
    }
}

impl std::fmt::Debug for RecordedEvent {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            formatter,
            "(entity={} kind={} index={} state={:?} machine={:?})",
            self.entity, self.kind, self.state_index, self.state_name, self.machine_name
        )
    }
}

static STATE_EVENTS: Mutex<Vec<RecordedEvent>> = Mutex::new(Vec::new());
static IK_CALLS: Mutex<Vec<(u64, u32)>> = Mutex::new(Vec::new());
static MOVE_CALLS: Mutex<Vec<(u64, [f32; 3])>> = Mutex::new(Vec::new());
static MOVE_CONSUME: Mutex<bool> = Mutex::new(false);
static IK_GOAL_POSITION: Mutex<Option<[f32; 3]>> = Mutex::new(None);
static CURRENT_RUNTIME: Mutex<Option<u64>> = Mutex::new(None);

fn reset_recorders() {
    STATE_EVENTS.lock().map(|mut v| v.clear()).ok();
    IK_CALLS.lock().map(|mut v| v.clear()).ok();
    MOVE_CALLS.lock().map(|mut v| v.clear()).ok();
    *MOVE_CONSUME.lock().unwrap_or_else(|p| p.into_inner()) = false;
    *IK_GOAL_POSITION.lock().unwrap_or_else(|p| p.into_inner()) = None;
    *CURRENT_RUNTIME.lock().unwrap_or_else(|p| p.into_inner()) = None;
}

fn record_state_events() -> Vec<RecordedEvent> {
    STATE_EVENTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .clone()
}

fn read_name(pointer: *const u8, length: u32) -> String {
    if pointer.is_null() || length == 0 {
        return String::new();
    }
    // SAFETY: the runtime passes a live UTF-8 buffer of `length` bytes for the
    // duration of the callback; the pointer is non-null and length non-zero here.
    let bytes = unsafe { std::slice::from_raw_parts(pointer, length as usize) };
    String::from_utf8_lossy(bytes).into_owned()
}

extern "C" fn recorder_state_event(
    _handle: u64,
    entity: u64,
    kind: u32,
    state_index: u32,
    state_name_ptr: *const u8,
    state_name_len: u32,
    machine_ptr: *const u8,
    machine_len: u32,
) {
    if let Ok(mut events) = STATE_EVENTS.lock() {
        events.push(RecordedEvent {
            entity,
            kind,
            state_index,
            state_name: read_name(state_name_ptr, state_name_len),
            machine_name: read_name(machine_ptr, machine_len),
        });
    }
}

extern "C" fn recorder_animator_ik(_handle: u64, entity: u64, layer_index: u32) {
    if let Ok(mut calls) = IK_CALLS.lock() {
        calls.push((entity, layer_index));
    }
    let goal = IK_GOAL_POSITION
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .take();
    if let (Some([x, y, z]), Some(handle)) = (
        goal,
        CURRENT_RUNTIME
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .map(|h| h),
    ) {
        let code = unitas_runtime_animator_set_ik_position(handle, entity, 2, x, y, z);
        if code != 0 {
            eprintln!("SetIKPosition in OnAnimatorIK failed: {code}");
        }
    }
}

extern "C" fn recorder_animator_move(
    _handle: u64,
    entity: u64,
    delta_pos: *const f32,
    _delta_rot: *const f32,
) -> u32 {
    let delta = if delta_pos.is_null() {
        [0.0; 3]
    } else {
        // SAFETY: the runtime passes a live `[f32; 3]` buffer for the duration
        // of the callback; the pointer is non-null here.
        let slice = unsafe { std::slice::from_raw_parts(delta_pos, 3) };
        [slice[0], slice[1], slice[2]]
    };
    if let Ok(mut calls) = MOVE_CALLS.lock() {
        calls.push((entity, delta));
    }
    u32::from(*MOVE_CONSUME.lock().unwrap_or_else(|p| p.into_inner()))
}

extern "C" fn noop_move(_handle: u64, _entity: u64, _pos: *const f32, _rot: *const f32) -> u32 {
    0
}

extern "C" fn noop_state_event(
    _handle: u64,
    _entity: u64,
    _kind: u32,
    _state_index: u32,
    _state_name: *const u8,
    _state_name_len: u32,
    _machine: *const u8,
    _machine_len: u32,
) {
}

extern "C" fn noop_ik(_handle: u64, _entity: u64, _layer_index: u32) {}

fn destroy(handle: u64) {
    *CURRENT_RUNTIME.lock().unwrap_or_else(|p| p.into_inner()) = None;
    let _ = unitas_runtime_destroy(handle);
}

#[test]
fn script_state_events_reach_the_registered_callbacks_during_play_mode_tick()
-> Result<(), Box<dyn Error>> {
    let _run = lock_run()?;
    reset_recorders();
    let (handle, entity) = script_event_runtime(&two_state_controller())?;
    assert_eq!(
        unitas_runtime_set_animator_script_callbacks(
            handle,
            recorder_state_event,
            noop_ik,
            noop_move
        ),
        0
    );

    tick(handle, 0.0)?;
    tick(handle, 0.25)?;
    tick(handle, 0.25)?;

    let events = record_state_events();
    assert!(
        !events.is_empty(),
        "production tick must deliver state events to registered script callbacks"
    );
    assert!(
        events.iter().all(|event| event.entity == entity),
        "events must carry the animator's entity handle, got {events:?}"
    );
    assert!(
        events.iter().any(
            |event| event.kind == StateMachineCallbackKind::OnStateUpdate as u32
                && event.state_name == "A"
        ),
        "expected OnStateUpdate(A) events, got {events:?}"
    );
    // The controller emits Enter only on transitions (its initial state emits
    // Updates from the second simulated frame onward), matching the pinned
    // trait-path ordering in animation_tests.rs.
    assert!(
        !events
            .iter()
            .any(|event| event.kind == StateMachineCallbackKind::OnStateEnter as u32),
        "no Enter before any transition, got {events:?}"
    );
    destroy(handle);
    Ok(())
}

#[test]
fn transition_emits_exit_then_enter_state_events_in_order() -> Result<(), Box<dyn Error>> {
    let _run = lock_run()?;
    reset_recorders();
    let (handle, entity) = script_event_runtime(&two_state_controller())?;
    assert_eq!(
        unitas_runtime_set_animator_script_callbacks(
            handle,
            recorder_state_event,
            noop_ik,
            noop_move
        ),
        0
    );
    tick(handle, 0.0)?;
    STATE_EVENTS.lock().map(|mut v| v.clear()).ok();

    let go = b"go";
    let address = write_bytes(handle, go)?;
    assert_eq!(
        unitas_runtime_animator_set_trigger(handle, entity, address, go.len() as u64),
        0
    );
    tick(handle, 0.4)?;
    tick(handle, 0.2)?;

    let events = record_state_events();
    let enter_index = events.iter().position(|event| {
        event.kind == StateMachineCallbackKind::OnStateEnter as u32 && event.state_name == "B"
    });
    let exit_index = events.iter().position(|event| {
        event.kind == StateMachineCallbackKind::OnStateExit as u32 && event.state_name == "A"
    });
    assert!(
        enter_index.is_some(),
        "expected Enter(B) when the transition starts, got {events:?}"
    );
    assert!(
        exit_index.is_some(),
        "expected Exit(A) when the transition completes, got {events:?}"
    );
    let Some(enter) = enter_index else {
        return Err(format!("expected Enter(B), got {events:?}").into());
    };
    let Some(exit) = exit_index else {
        return Err(format!("expected Exit(A), got {events:?}").into());
    };
    assert!(
        enter < exit,
        "Enter(B) must fire at transition start, Exit(A) at completion, got {events:?}"
    );
    destroy(handle);
    Ok(())
}

#[test]
fn ik_pass_layer_runs_on_animator_ik_and_script_goal_moves_the_entity() -> Result<(), Box<dyn Error>>
{
    let _run = lock_run()?;
    reset_recorders();
    let mut controller = two_state_controller();
    controller.ik_pass = true;
    controller.layers = vec![AnimatorControllerLayer {
        name: "IK".to_string(),
        weight: 1.0,
        mask: None,
        blending_mode: LayerBlendingMode::Override,
        ik_pass: true,
        states: vec![AnimatorState::new(
            "Pose",
            StateMotion::Clip(move_clip("Pose", 0.0)),
        )],
        entry_state: 0,
        transitions: Vec::new(),
    }];
    let (handle, entity) = script_event_runtime(&controller)?;

    let root = b"Hips";
    let mid = b"Hips/Leg";
    let tip = b"Hips/Leg/Foot";
    let root_addr = write_bytes(handle, root)?;
    let mid_addr = write_bytes(handle, mid)?;
    let tip_addr = write_bytes(handle, tip)?;
    assert_eq!(
        unitas_runtime_set_skeleton_ik_chain(
            handle,
            entity,
            0,
            root_addr,
            root.len() as u64,
            mid_addr,
            mid.len() as u64,
            tip_addr,
            tip.len() as u64
        ),
        0,
        "skeleton IK chain setup failed: {}",
        last_error(handle)
    );

    *IK_GOAL_POSITION.lock().unwrap_or_else(|p| p.into_inner()) = Some([2.0, 0.5, 0.0]);
    assert_eq!(
        unitas_runtime_set_animator_script_callbacks(
            handle,
            noop_state_event,
            recorder_animator_ik,
            noop_move
        ),
        0
    );

    tick(handle, 0.0)?;
    tick(handle, 0.25)?;
    let calls = IK_CALLS.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert!(
        calls.iter().any(|(e, layer)| *e == entity && *layer == 0),
        "expected OnAnimatorIK(layer 0) on entity {entity}, got {calls:?}"
    );

    // The script set SetIKPosition(LeftHand) during OnAnimatorIK. The goal is
    // now stored on the runtime animation world where the solver reads it.
    let goal_stored =
        test_read_animator_goal_position(handle, entity, TestAvatarIkGoal::LeftHand as u32);
    assert_eq!(
        goal_stored.ok().flatten(),
        Some([2.0, 0.5, 0.0]),
        "SetIKPosition called inside OnAnimatorIK must store the goal"
    );
    destroy(handle);
    Ok(())
}

#[test]
fn animator_move_override_receives_the_delta_and_suppresses_native_root_motion()
-> Result<(), Box<dyn Error>> {
    let _run = lock_run()?;
    reset_recorders();
    let controller = AnimatorController::new(
        "MoveOverride",
        Vec::new(),
        vec![AnimatorState::new(
            "Move",
            StateMotion::Clip(move_clip("Move", 4.0)),
        )],
        0,
        Vec::new(),
    );
    let (handle, entity) = script_event_runtime(&controller)?;
    assert_eq!(
        unitas_runtime_set_animator_script_callbacks(
            handle,
            noop_state_event,
            noop_ik,
            recorder_animator_move
        ),
        0
    );

    tick(handle, 0.0)?;
    *MOVE_CONSUME.lock().unwrap_or_else(|p| p.into_inner()) = true;
    tick(handle, 0.5)?;

    let calls = MOVE_CALLS.lock().unwrap_or_else(|p| p.into_inner()).clone();
    assert!(
        calls
            .iter()
            .any(|(e, delta)| *e == entity && delta[0] > 1.0),
        "OnAnimatorMove must receive the sampled root-motion delta, got {calls:?}"
    );
    let position = state_position(handle, entity)?;
    assert!(
        (position[0] - 0.0).abs() < 1e-4,
        "consumed OnAnimatorMove must suppress the native root-motion application, got {position:?}"
    );
    destroy(handle);
    Ok(())
}

#[test]
fn without_registered_animator_script_callbacks_the_tick_stays_noop() -> Result<(), Box<dyn Error>>
{
    let _run = lock_run()?;
    reset_recorders();
    let (handle, _entity) = script_event_runtime(&two_state_controller())?;
    tick(handle, 0.0)?;
    tick(handle, 0.3)?;
    assert!(record_state_events().is_empty());
    assert!(
        IK_CALLS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
    assert!(
        MOVE_CALLS
            .lock()
            .unwrap_or_else(|p| p.into_inner())
            .is_empty()
    );
    destroy(handle);
    Ok(())
}

#[test]
fn noop_default_animator_callbacks_must_not_fire_without_registration() -> Result<(), Box<dyn Error>>
{
    let _run = lock_run()?;
    reset_recorders();
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    // No animator attached and no script callbacks registered: the tick must not
    // deliver any animator event through the recorders.
    tick(handle, 0.0)?;
    assert!(record_state_events().is_empty());
    destroy(handle);
    Ok(())
}

fn scripted_animator_runtime(
    update_mode: AnimatorUpdateMode,
) -> Result<(Runtime, u64), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.load_cooked_scene_file(Path::new(SCENE_WITH_SCRIPT))?;
    runtime.set_maximum_delta_time(1.0);
    let entity = runtime.ensure_animator(0);
    let controller = AnimatorController::new(
        "Move",
        Vec::new(),
        vec![AnimatorState::new(
            "Move",
            StateMotion::Clip(move_clip("Move", 1.0)),
        )],
        0,
        Vec::new(),
    );
    let handle = runtime.animation_mut().register_controller(controller);
    runtime
        .set_animator_controller(entity, handle)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    runtime
        .animation_mut()
        .set_update_mode(entity, update_mode)
        .map_err(|message| -> Box<dyn Error> { message.into() })?;
    // The runtime's first tick only initializes scripts, so the player loop
    // that owns the animation phase starts with the second tick.
    runtime.tick(0.0)?;
    runtime.set_animator_script_callbacks(AnimatorScriptCallbacks {
        state_event: recorder_state_event,
        animator_ik: noop_ik,
        animator_move: recorder_animator_move,
    });
    Ok((runtime, entity.as_u64()))
}

fn move_deltas_for(entity: u64) -> Vec<f32> {
    MOVE_CALLS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|(recorded, _)| *recorded == entity)
        .map(|(_, delta)| delta[0])
        .collect()
}

fn state_event_count_for(entity: u64) -> usize {
    STATE_EVENTS
        .lock()
        .unwrap_or_else(|p| p.into_inner())
        .iter()
        .filter(|event| event.entity == entity)
        .count()
}

#[test]
fn animator_move_receives_the_frame_delta_once_per_evaluation() -> Result<(), Box<dyn Error>> {
    // The observations are collected under the run lock and asserted outside
    // it, so a failing expectation cannot poison the lock the other animator
    // script event tests share.
    let (first, second) = {
        let _run = lock_run()?;
        reset_recorders();
        let (mut runtime, entity) = scripted_animator_runtime(AnimatorUpdateMode::Normal)?;
        if !runtime.set_fixed_timestep(0.1) {
            return Err(String::from("fixed timestep rejected").into());
        }
        runtime.tick(0.25)?;
        let first = (state_event_count_for(entity), move_deltas_for(entity));
        reset_recorders();
        // The second frame is longer, so its own delta is 0.5 and not the 0.25
        // the first frame delivered. Replaying the previous frame's delta would
        // show up as an extra delivery carrying 0.25.
        runtime.tick(0.5)?;
        let second = (state_event_count_for(entity), move_deltas_for(entity));
        (first, second)
    };
    let (first_events, first_deltas) = first;
    assert_eq!(
        (first_events, first_deltas.len()),
        (1, 1),
        "a Normal animator must receive one state event and one OnAnimatorMove call per frame, got {first_deltas:?}"
    );
    assert!(
        (first_deltas[0] - 0.25).abs() < 1e-4,
        "the delivered root-motion delta must be the frame's own delta, got {first_deltas:?}"
    );
    let (second_events, second_deltas) = second;
    assert_eq!(
        (second_events, second_deltas.len()),
        (1, 1),
        "the second frame must deliver one state event and one OnAnimatorMove call, got {second_deltas:?}"
    );
    assert!(
        (second_deltas[0] - 0.5).abs() < 1e-4,
        "the second frame must deliver its own delta, not the previous frame's, got {second_deltas:?}"
    );
    Ok(())
}

#[test]
fn animate_physics_animator_move_receives_the_fixed_delta_once_per_fixed_iteration()
-> Result<(), Box<dyn Error>> {
    let observed = {
        let _run = lock_run()?;
        reset_recorders();
        let (mut runtime, entity) = scripted_animator_runtime(AnimatorUpdateMode::AnimatePhysics)?;
        if !runtime.set_fixed_timestep(0.1) {
            return Err(String::from("fixed timestep rejected").into());
        }
        runtime.tick(0.25)?;
        (state_event_count_for(entity), move_deltas_for(entity))
    };
    let (events, deltas) = observed;
    assert_eq!(
        (events, deltas.len()),
        (2, 2),
        "an AnimatePhysics animator must receive one state event and one OnAnimatorMove call per fixed iteration, got {deltas:?}"
    );
    for delta in &deltas {
        assert!(
            (*delta - 0.1).abs() < 1e-4,
            "every delivered root-motion delta must be the fixed-step delta, got {deltas:?}"
        );
    }
    Ok(())
}
