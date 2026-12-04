use std::error::Error;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_animation::{Animator, AnimatorController, StateMachineCallbackKind, TransitionTarget};
use unitas_asset::anim_import::import_animator_controller;
use unitas_asset::cooked_scene::{cook_scene_from_stream, CookedController, CookedScene};
use unitas_asset::meta::GuidIndex;
use unitas_asset::unity_yaml;

const IDLE_CLIP_GUID: &str = "11000000000000000000000000000001";
const WALK_CLIP_GUID: &str = "22000000000000000000000000000002";
const RUN_CLIP_GUID: &str = "33000000000000000000000000000003";
const ATTACK_CLIP_GUID: &str = "44000000000000000000000000000004";
const CONTROLLER_GUID: &str = "55000000000000000000000000000005";

const NESTED_CONTROLLER: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!91 &9100000
AnimatorController:
  m_Name: Nested
  m_AnimatorParameters:
  - m_Name: enterMove
    m_Type: 9
  - m_Name: leaveMove
    m_Type: 9
  - m_Name: enterCombat
    m_Type: 9
  - m_Name: walk
    m_Type: 9
  m_AnimatorLayers:
  - m_Name: Base Layer
    m_DefaultWeight: 1
    m_BlendingMode: 0
    m_SyncedLayerIndex: -1
    m_Mask: {fileID: 0}
    m_StateMachine: {fileID: 110700000}
--- !u!1107 &110700000
AnimatorStateMachine:
  m_Name: Base Layer
  m_ChildStates:
  - m_State: {fileID: 110200000}
  m_ChildStateMachines:
  - m_StateMachine: {fileID: 110700001}
    m_Position: {x: 300, y: 0}
  m_AnyStateTransitions: []
  m_EntryTransitions: []
  m_StateMachineTransitions: []
  m_DefaultState: {fileID: 110200000}
--- !u!1102 &110200000
AnimatorState:
  m_Name: Idle
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 11000000000000000000000000000001, type: 2}
  m_Transitions:
  - {fileID: 110100000}
--- !u!1101 &110100000
AnimatorStateTransition:
  m_Name: IdleToMove
  m_DstState: {fileID: 110700001}
  m_Conditions:
  - m_ConditionMode: 1
    m_ConditionEvent: enterMove
  m_HasExitTime: 0
  m_TransitionDuration: 0
--- !u!1107 &110700001
AnimatorStateMachine:
  m_Name: Move
  m_ChildStates:
  - m_State: {fileID: 110200001}
  - m_State: {fileID: 110200002}
  m_ChildStateMachines:
  - m_StateMachine: {fileID: 110700002}
    m_Position: {x: 300, y: 0}
  m_AnyStateTransitions: []
  m_EntryTransitions: []
  m_StateMachineTransitions: []
  m_DefaultState: {fileID: 110200002}
--- !u!1102 &110200001
AnimatorState:
  m_Name: Walk
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 22000000000000000000000000000002, type: 2}
--- !u!1102 &110200002
AnimatorState:
  m_Name: Run
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 33000000000000000000000000000003, type: 2}
  m_Transitions:
  - {fileID: 110100001}
  - {fileID: 110100002}
  - {fileID: 110100004}
--- !u!1101 &110100001
AnimatorStateTransition:
  m_Name: MoveToIdle
  m_DstState: {fileID: 110200000}
  m_Conditions:
  - m_ConditionMode: 1
    m_ConditionEvent: leaveMove
  m_HasExitTime: 0
  m_TransitionDuration: 0
--- !u!1101 &110100002
AnimatorStateTransition:
  m_Name: MoveToCombat
  m_DstState: {fileID: 110700002}
  m_Conditions:
  - m_ConditionMode: 1
    m_ConditionEvent: enterCombat
  m_HasExitTime: 0
  m_TransitionDuration: 0
--- !u!1101 &110100004
AnimatorStateTransition:
  m_Name: MoveToWalk
  m_DstState: {fileID: 110200001}
  m_Conditions:
  - m_ConditionMode: 1
    m_ConditionEvent: walk
  m_HasExitTime: 0
  m_TransitionDuration: 0
--- !u!1107 &110700002
AnimatorStateMachine:
  m_Name: Combat
  m_ChildStates:
  - m_State: {fileID: 110200003}
  m_ChildStateMachines: []
  m_AnyStateTransitions: []
  m_EntryTransitions: []
  m_StateMachineTransitions: []
  m_DefaultState: {fileID: 110200003}
--- !u!1102 &110200003
AnimatorState:
  m_Name: Attack
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 44000000000000000000000000000004, type: 2}
  m_Transitions:
  - {fileID: 110100003}
--- !u!1101 &110100003
AnimatorStateTransition:
  m_Name: CombatToMove
  m_DstState: {fileID: 110200002}
  m_Conditions:
  - m_ConditionMode: 1
    m_ConditionEvent: leaveMove
  m_HasExitTime: 0
  m_TransitionDuration: 0
";

const LAYERED_CONTROLLER: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!91 &9100000
AnimatorController:
  m_Name: Layered
  m_AnimatorParameters: []
  m_AnimatorLayers:
  - m_Name: Base Layer
    m_DefaultWeight: 1
    m_BlendingMode: 0
    m_SyncedLayerIndex: -1
    m_Mask: {fileID: 0}
  - m_Name: Upper Body
    m_DefaultWeight: 0.5
    m_BlendingMode: 0
    m_SyncedLayerIndex: -1
    m_Mask: {fileID: 0}
  m_AnimatorStateMachines:
  - {fileID: 110700000}
  - {fileID: 110700001}
--- !u!1107 &110700000
AnimatorStateMachine:
  m_Name: Base Layer
  m_ChildStates:
  - m_State: {fileID: 110200000}
  m_ChildStateMachines: []
  m_AnyStateTransitions: []
  m_EntryTransitions: []
  m_StateMachineTransitions: []
  m_DefaultState: {fileID: 110200000}
--- !u!1102 &110200000
AnimatorState:
  m_Name: Idle
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 11000000000000000000000000000001, type: 2}
--- !u!1107 &110700001
AnimatorStateMachine:
  m_Name: Upper Body
  m_ChildStates:
  - m_State: {fileID: 110200001}
  m_ChildStateMachines: []
  m_AnyStateTransitions: []
  m_EntryTransitions: []
  m_StateMachineTransitions: []
  m_DefaultState: {fileID: 110200001}
--- !u!1102 &110200001
AnimatorState:
  m_Name: Upper
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 22000000000000000000000000000002, type: 2}
";

const TWO_MACHINES_IN_ONE_LAYER_CONTROLLER: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!91 &9100000
AnimatorController:
  m_Name: TwoMachines
  m_AnimatorParameters: []
  m_AnimatorLayers:
  - m_Name: Base Layer
    m_DefaultWeight: 1
    m_BlendingMode: 0
    m_SyncedLayerIndex: -1
    m_Mask: {fileID: 0}
  m_AnimatorStateMachines:
  - {fileID: 110700000}
  - {fileID: 110700001}
--- !u!1107 &110700000
AnimatorStateMachine:
  m_Name: Base Layer
  m_ChildStates:
  - m_State: {fileID: 110200000}
  m_ChildStateMachines: []
  m_DefaultState: {fileID: 110200000}
--- !u!1102 &110200000
AnimatorState:
  m_Name: Idle
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 11000000000000000000000000000001, type: 2}
--- !u!1107 &110700001
AnimatorStateMachine:
  m_Name: Second
  m_ChildStates:
  - m_State: {fileID: 110200001}
  m_ChildStateMachines: []
  m_DefaultState: {fileID: 110200001}
--- !u!1102 &110200001
AnimatorState:
  m_Name: Other
  m_Speed: 1
  m_Motion: {fileID: 7400000, guid: 22000000000000000000000000000002, type: 2}
";

const SCENE: &str = "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!1 &1000
GameObject:
  m_ObjectHideFlags: 0
  m_Name: Hero
  m_Layer: 0
  m_IsActive: 1
--- !u!4 &1001
Transform:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_LocalRotation: {x: 0, y: 0, z: 0, w: 1}
  m_LocalPosition: {x: 0, y: 0, z: 0}
  m_LocalScale: {x: 1, y: 1, z: 1}
  m_Children: []
  m_Father: {fileID: 0}
--- !u!95 &1002
Animator:
  m_ObjectHideFlags: 0
  m_GameObject: {fileID: 1000}
  m_Enabled: 1
  m_Controller: {fileID: 9100000, guid: 55000000000000000000000000000005, type: 2}
  m_ApplyRootMotion: 1
  m_CullingMode: 1
  m_UpdateMode: 2
";

fn clip_yaml(name: &str, value: f32) -> String {
    format!(
        "%YAML 1.1
%TAG !u! tag:unity3d.com,2011:
--- !u!74 &7400000
AnimationClip:
  m_Name: {name}
  serializedVersion: 7
  m_Legacy: 0
  m_Compressed: 0
  m_UseHighQualityCurve: 1
  m_RotationCurves: []
  m_CompressedRotationCurves: []
  m_EulerCurves: []
  m_PositionCurves: []
  m_ScaleCurves: []
  m_FloatCurves:
  - curve:
      serializedVersion: 2
      m_Curve:
      - time: 0
        value: {value}
        inSlope: 0
        outSlope: 0
      - time: 1
        value: {value}
        inSlope: 0
        outSlope: 0
      m_PreInfinity: 2
      m_PostInfinity: 2
      m_RotationOrder: 4
    attribute: localPosition.x
    path: Root
    classID: 4
    script: {{fileID: 0}}
  m_PPtrCurves: []
  m_SampleRate: 60
  m_WrapMode: 0
  m_AnimationClipSettings:
    serializedVersion: 2
    m_StartTime: 0
    m_StopTime: 1
    m_LoopTime: 1
  m_Events: []
"
    )
}

fn unique_temp_dir(label: &str) -> Result<PathBuf, Box<dyn Error>> {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!(
        "unitas_nested_state_machine_{label}_{}_{nanos}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn write_assets(dir: &Path) -> Result<GuidIndex, Box<dyn Error>> {
    let assets: [(&str, &str, String); 5] = [
        ("Idle.anim", IDLE_CLIP_GUID, clip_yaml("Idle", 0.0)),
        ("Walk.anim", WALK_CLIP_GUID, clip_yaml("Walk", 1.0)),
        ("Run.anim", RUN_CLIP_GUID, clip_yaml("Run", 2.0)),
        (
            "Attack.anim",
            ATTACK_CLIP_GUID,
            clip_yaml("Attack", 3.0),
        ),
        (
            "Nested.controller",
            CONTROLLER_GUID,
            NESTED_CONTROLLER.to_string(),
        ),
    ];
    for (file_name, guid, body) in assets {
        fs::write(dir.join(file_name), body)?;
        fs::write(
            dir.join(format!("{file_name}.meta")),
            format!("guid: {guid}\n"),
        )?;
    }
    Ok(GuidIndex::build(dir)?)
}

fn write_controller(dir: &Path, name: &str, body: &str) -> Result<PathBuf, Box<dyn Error>> {
    let path = dir.join(name);
    fs::write(&path, body)?;
    Ok(path)
}

fn transition_target(
    controller: &AnimatorController,
    source: usize,
    parameter: &str,
) -> TransitionTarget {
    controller
        .transitions
        .iter()
        .find(|t| {
            t.source_state == source && t.conditions.iter().any(|c| c.parameter == parameter)
        })
        .map(|t| t.target)
        .unwrap_or(TransitionTarget::Exit)
}

#[test]
fn nested_state_machine_cooks_decodes_and_delivers_machine_callbacks() -> Result<(), Box<dyn Error>>
{
    let dir = unique_temp_dir("nested")?;
    let guids = write_assets(&dir)?;
    let controller = import_animator_controller(&dir.join("Nested.controller"), &guids)?;

    let names: Vec<&str> = controller.states.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, vec!["Idle", "Walk", "Run", "Attack"]);
    assert_eq!(controller.entry_state, 0);
    assert!(controller.validate().is_empty());

    assert_eq!(
        transition_target(&controller, 0, "enterMove"),
        TransitionTarget::State(2)
    );
    assert_eq!(
        transition_target(&controller, 2, "leaveMove"),
        TransitionTarget::State(0)
    );
    assert_eq!(
        transition_target(&controller, 2, "enterCombat"),
        TransitionTarget::State(3)
    );
    assert_eq!(
        transition_target(&controller, 2, "walk"),
        TransitionTarget::State(1)
    );
    assert_eq!(
        transition_target(&controller, 3, "leaveMove"),
        TransitionTarget::State(2)
    );

    let scene_path = dir.join("Nested.unity");
    fs::write(&scene_path, SCENE)?;
    let stream = unity_yaml::parse_file(&scene_path)?;
    let assembled = unitas_asset::scene::assemble_scene_with_index(&stream, &guids)?;
    let cooked =
        cook_scene_from_stream("Nested", &stream, &assembled, &scene_path, Some(&guids))?;
    let CookedController::Baked { uanc, .. } = &cooked.animators[0].controller else {
        return Err("a nested state machine controller must bake".into());
    };
    assert!(uanc.starts_with(b"UANC"));

    let decoded = AnimatorController::decode_binary(uanc)?;
    assert_eq!(decoded, controller);

    let encoded = cooked.encode()?;
    let recooked = CookedScene::decode(&encoded)?;
    let CookedController::Baked { uanc: recooked_uanc, .. } = &recooked.animators[0].controller else {
        return Err("a recooked animator must stay baked".into());
    };
    assert_eq!(recooked_uanc, uanc);
    assert_eq!(
        AnimatorController::decode_binary(recooked_uanc)?,
        decoded
    );

    let mut animator = Animator::new(decoded);
    let first = animator.step(0.1);
    assert_eq!(first.state_info.state_name, "Idle");
    assert_eq!(first.callbacks.len(), 1);
    assert_eq!(
        first.callbacks[0].kind,
        StateMachineCallbackKind::OnStateMachineEnter
    );
    assert_eq!(first.callbacks[0].machine.as_deref(), Some("Nested"));

    animator
        .set_trigger("enterMove")
        .map_err(|d| format!("{d:?}"))?;
    let into_move = animator.step(0.1);
    assert_eq!(into_move.state_info.state_name, "Run");
    assert_eq!(
        into_move.callbacks[0].kind,
        StateMachineCallbackKind::OnStateEnter
    );
    assert_eq!(
        into_move.callbacks[1].kind,
        StateMachineCallbackKind::OnStateExit
    );
    assert_eq!(into_move.callbacks[0].state_index, 2);
    assert_eq!(into_move.callbacks[1].state_index, 0);

    animator
        .set_trigger("leaveMove")
        .map_err(|d| format!("{d:?}"))?;
    let out_of_move = animator.step(0.1);
    assert_eq!(out_of_move.state_info.state_name, "Idle");
    assert_eq!(out_of_move.callbacks[0].state_index, 0);
    assert_eq!(out_of_move.callbacks[1].state_index, 2);

    animator
        .set_trigger("enterMove")
        .map_err(|d| format!("{d:?}"))?;
    let into_move_again = animator.step(0.1);
    assert_eq!(into_move_again.state_info.state_name, "Run");

    animator
        .set_trigger("enterCombat")
        .map_err(|d| format!("{d:?}"))?;
    let into_combat = animator.step(0.1);
    assert_eq!(into_combat.state_info.state_name, "Attack");
    assert_eq!(into_combat.callbacks[0].state_index, 3);
    assert_eq!(into_combat.callbacks[1].state_index, 2);

    animator
        .set_trigger("leaveMove")
        .map_err(|d| format!("{d:?}"))?;
    let out_of_combat = animator.step(0.1);
    assert_eq!(out_of_combat.state_info.state_name, "Run");
    assert_eq!(out_of_combat.callbacks[0].state_index, 2);
    assert_eq!(out_of_combat.callbacks[1].state_index, 3);

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn layered_top_level_state_machines_become_layers() -> Result<(), Box<dyn Error>> {
    let dir = unique_temp_dir("layered")?;
    let guids = write_assets(&dir)?;
    let path = write_controller(&dir, "Layered.controller", LAYERED_CONTROLLER)?;

    let controller = import_animator_controller(&path, &guids)?;

    assert_eq!(controller.name, "Layered");
    assert_eq!(controller.states.len(), 1);
    assert_eq!(controller.states[0].name, "Idle");
    assert_eq!(controller.layers.len(), 1);
    assert_eq!(controller.layers[0].name, "Upper Body");
    assert_eq!(controller.layers[0].states.len(), 1);
    assert_eq!(controller.layers[0].states[0].name, "Upper");
    assert!(controller.validate().is_empty());

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn more_than_one_state_machine_in_a_single_layer_stays_unsupported() -> Result<(), Box<dyn Error>>
{
    let dir = unique_temp_dir("two_machines")?;
    let guids = write_assets(&dir)?;
    let path = write_controller(
        &dir,
        "TwoMachines.controller",
        TWO_MACHINES_IN_ONE_LAYER_CONTROLLER,
    )?;

    match import_animator_controller(&path, &guids) {
        Err(unitas_asset::anim_import::AnimImportError::UnsupportedConstruct { member, .. }) => {
            assert!(member.contains("m_AnimatorStateMachines"), "{member}");
        }
        other => return Err(format!("expected UnsupportedConstruct, got {other:?}").into()),
    }

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
