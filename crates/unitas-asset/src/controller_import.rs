use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use unitas_animation::avatar_mask::AvatarMask;
use unitas_animation::curve::{AssetReference, ObjectReferenceCurve, ObjectReferenceKey};
use unitas_animation::{
    AnimationClip, AnimationEvent, AnimatorController, AnimatorControllerLayer, AnimatorState,
    BlendTree2DMode, ConditionOp, CurveBinding, CurveBindingTarget, FloatCurve, InterruptionSource,
    Keyframe, LayerBlendingMode, ParameterDef, PropertyCurve, StateMotion, StateTransition,
    TransitionCondition, TransitionTarget, WrapMode,
};

use super::{
    euler_curve_to_quaternion_curve, euler_rotation_conflicts, import_animation_clip, node_bool,
    node_f64, node_i32, node_sequence, normalize_multiline_flow_braces, AnimImportError,
    ImportedAnimationClip,
};
use crate::meta::GuidIndex;
use crate::unity_yaml::{parse, Document, YamlNode};

const ANIMATOR_CONTROLLER_CLASS_ID: u32 = 91;
const BLEND_TREE_CLASS_ID: u32 = 206;
const ANIMATOR_STATE_TRANSITION_CLASS_ID: u32 = 1101;
const ANIMATOR_STATE_CLASS_ID: u32 = 1102;
const ANIMATOR_STATE_MACHINE_CLASS_ID: u32 = 1107;
const AVATAR_MASK_CLASS_ID: u32 = 319;
const MAX_MACHINE_NESTING_DEPTH: usize = 32;

pub fn import_animator_controller(
    path: &Path,
    guids: &GuidIndex,
) -> Result<AnimatorController, AnimImportError> {
    let asset_label = path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or_else(|| path.to_str().unwrap_or("AnimatorController"))
        .to_string();
    let bytes = fs::read(path).map_err(|error| AnimImportError::Read {
        asset: asset_label.clone(),
        message: error.to_string(),
    })?;
    let without_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let raw_text = std::str::from_utf8(without_bom).map_err(|_| AnimImportError::InvalidUtf8)?;
    let normalized = normalize_multiline_flow_braces(raw_text);
    let stream = parse(&normalized)?;

    let mut docs_by_id: BTreeMap<i64, &Document> = BTreeMap::new();
    let mut controller_doc: Option<&Document> = None;
    let mut first_state_machine_id: Option<i64> = None;

    for doc in &stream.documents {
        let file_id = doc.file_id;
        if file_id != 0 {
            docs_by_id.insert(file_id, doc);
        }
        if doc.class_id == ANIMATOR_CONTROLLER_CLASS_ID
            || doc.root.get("AnimatorController").is_some()
        {
            controller_doc = Some(doc);
        } else if (doc.class_id == ANIMATOR_STATE_MACHINE_CLASS_ID
            || doc.root.get("AnimatorStateMachine").is_some())
            && first_state_machine_id.is_none()
            && file_id != 0
        {
            first_state_machine_id = Some(file_id);
        }
    }

    let controller_doc =
        controller_doc.ok_or_else(|| AnimImportError::MissingAnimatorControllerDocument {
            asset: asset_label.clone(),
        })?;
    let controller_node = controller_doc
        .root
        .get("AnimatorController")
        .unwrap_or(&controller_doc.root);
    if controller_node.as_mapping().is_none() {
        return Err(AnimImportError::MissingAnimatorControllerDocument { asset: asset_label });
    }

    let fallback_name = path
        .file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or(&asset_label)
        .to_string();
    let name = controller_node
        .get("m_Name")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s: &&str| !s.is_empty())
        .map(str::to_string)
        .unwrap_or(fallback_name);

    let parameters = parse_parameters(controller_node, &asset_label)?;
    let mut layer_specs = parse_layer_specs(controller_node, guids, &asset_label)?;
    let base_machine_id = resolve_base_machine_id(
        controller_node,
        &mut layer_specs,
        first_state_machine_id,
        &asset_label,
    )?;

    let base = parse_state_machine(
        base_machine_id,
        "AnimatorController.m_StateMachine",
        &docs_by_id,
        guids,
        &asset_label,
    )?;
    let mut controller = AnimatorController::new(
        name,
        parameters,
        base.states,
        base.entry_state,
        base.transitions,
    );
    if let Some(base_spec) = layer_specs.first() {
        controller.ik_pass = base_spec.ik_pass;
    }
    for (index, spec) in layer_specs.into_iter().enumerate().skip(1) {
        if spec.machine_id == 0 {
            return Err(AnimImportError::MalformedController {
                asset: asset_label,
                member: format!("m_AnimatorLayers[{index}].m_StateMachine"),
                reason: "animator layer has no state machine reference".to_string(),
            });
        }
        let parsed = parse_state_machine(
            spec.machine_id,
            "AnimatorController.m_StateMachine",
            &docs_by_id,
            guids,
            &asset_label,
        )?;
        controller.layers.push(AnimatorControllerLayer {
            name: spec.name,
            weight: spec.weight,
            mask: spec.mask,
            blending_mode: spec.blending_mode,
            ik_pass: spec.ik_pass,
            states: parsed.states,
            entry_state: parsed.entry_state,
            transitions: parsed.transitions,
        });
    }
    Ok(controller)
}

fn parse_parameters(
    controller_node: &YamlNode,
    asset_label: &str,
) -> Result<Vec<ParameterDef>, AnimImportError> {
    let Some(items) = node_sequence(controller_node.get("m_AnimatorParameters"))? else {
        return Ok(Vec::new());
    };
    let mut parameters = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        if item.as_mapping().is_none() {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("m_AnimatorParameters[{index}]"),
                reason: "parameter entry is not a mapping".to_string(),
            });
        }
        let param_name = item
            .get("m_Name")
            .and_then(YamlNode::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("m_AnimatorParameters[{index}].m_Name"),
                reason: "parameter name is empty".to_string(),
            })?
            .to_string();
        let param_type = node_i32(item, "m_Type", 0);
        let def = match param_type {
            1 => {
                let default = node_f64(item, "m_DefaultFloat", 0.0) as f32;
                ParameterDef::float(param_name, default)
            }
            3 => {
                let default = node_i32(item, "m_DefaultInt", 0);
                ParameterDef::int(param_name, default)
            }
            4 => {
                let default = node_bool(item, "m_DefaultBool", false);
                ParameterDef::bool(param_name, default)
            }
            9 => ParameterDef::trigger(param_name),
            other => {
                return Err(AnimImportError::UnsupportedConstruct {
                    asset: asset_label.to_string(),
                    member: format!("m_AnimatorParameters[{index}] ({param_name})"),
                    reason: format!("unsupported AnimatorControllerParameterType {other}"),
                });
            }
        };
        parameters.push(def);
    }
    Ok(parameters)
}

struct LayerSpec {
    name: String,
    weight: f32,
    mask: Option<AvatarMask>,
    blending_mode: LayerBlendingMode,
    ik_pass: bool,
    machine_id: i64,
}

fn parse_layer_specs(
    controller_node: &YamlNode,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<Vec<LayerSpec>, AnimImportError> {
    let Some(items) = node_sequence(controller_node.get("m_AnimatorLayers"))? else {
        return Ok(Vec::new());
    };
    let mut specs = Vec::with_capacity(items.len());
    for (index, item) in items.iter().enumerate() {
        if item.as_mapping().is_none() {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("m_AnimatorLayers[{index}]"),
                reason: "layer entry is not a mapping".to_string(),
            });
        }
        if let Some(nested) = node_sequence(item.get("m_AnimatorLayers"))? {
            if !nested.is_empty() {
                return Err(AnimImportError::UnsupportedConstruct {
                    asset: asset_label.to_string(),
                    member: format!("m_AnimatorLayers[{index}].m_AnimatorLayers"),
                    reason: "nested animator layers are not supported".to_string(),
                });
            }
        }
        if node_i32(item, "m_SyncedLayerIndex", -1) >= 0 {
            return Err(AnimImportError::UnsupportedConstruct {
                asset: asset_label.to_string(),
                member: format!("m_AnimatorLayers[{index}].m_SyncedLayerIndex"),
                reason: "synced animator layers are not supported".to_string(),
            });
        }
        let name = item
            .get("m_Name")
            .and_then(YamlNode::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .unwrap_or_else(|| format!("Layer {index}"));
        let weight = node_f64(item, "m_DefaultWeight", 1.0) as f32;
        let blending_mode = match node_i32(item, "m_BlendingMode", 0) {
            0 => LayerBlendingMode::Override,
            1 => LayerBlendingMode::Additive,
            other => {
                return Err(AnimImportError::UnsupportedConstruct {
                    asset: asset_label.to_string(),
                    member: format!("m_AnimatorLayers[{index}].m_BlendingMode"),
                    reason: format!("unsupported AnimatorLayerBlendingMode {other}"),
                });
            }
        };
        let ik_pass = node_i32(item, "m_IKPass", 0) != 0;
        let mask = parse_layer_mask(item.get("m_Mask"), index, guids, asset_label)?;
        let machine_id = item.get("m_StateMachine").map(extract_file_id).unwrap_or(0);
        specs.push(LayerSpec {
            name,
            weight,
            mask,
            blending_mode,
            ik_pass,
            machine_id,
        });
    }
    Ok(specs)
}

fn parse_layer_mask(
    mask_node: Option<&YamlNode>,
    layer_index: usize,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<Option<AvatarMask>, AnimImportError> {
    let member = format!("m_AnimatorLayers[{layer_index}].m_Mask");
    let Some(mask_node) = mask_node else {
        return Ok(None);
    };
    let file_id = extract_file_id(mask_node);
    let Some(guid) = extract_guid(mask_node) else {
        return if file_id == 0 {
            Ok(None)
        } else {
            Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member,
                reason: "layer mask reference has a fileID but no guid".to_string(),
            })
        };
    };
    let trimmed = guid.trim();
    let mask_path: PathBuf = guids
        .get(trimmed)
        .or_else(|| guids.get(&trimmed.to_ascii_lowercase()))
        .map(Path::to_path_buf)
        .ok_or_else(|| AnimImportError::UnresolvedReference {
            asset: asset_label.to_string(),
            member: member.clone(),
            reference: format!("guid {trimmed}"),
        })?;
    let mask_label = mask_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(trimmed)
        .to_string();
    let bytes = fs::read(&mask_path).map_err(|error| AnimImportError::Read {
        asset: mask_label.clone(),
        message: error.to_string(),
    })?;
    let without_bom = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(&bytes);
    let text = std::str::from_utf8(without_bom).map_err(|_| AnimImportError::InvalidUtf8)?;
    let stream = parse(text)?;
    let mask_doc = stream
        .documents
        .iter()
        .find(|doc| doc.class_id == AVATAR_MASK_CLASS_ID || doc.root.get("AvatarMask").is_some())
        .ok_or_else(|| AnimImportError::MalformedController {
            asset: mask_label.clone(),
            member: member.clone(),
            reason: "mask asset has no AvatarMask document".to_string(),
        })?;
    let mask_root = mask_doc.root.get("AvatarMask").unwrap_or(&mask_doc.root);
    let mask_name = mask_root
        .get("m_Name")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or("AvatarMask");
    let mut mask = AvatarMask::new(mask_name);
    if let Some(elements) = node_sequence(mask_root.get("m_Elements"))? {
        for (index, element) in elements.iter().enumerate() {
            let path = element
                .get("m_Path")
                .and_then(YamlNode::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AnimImportError::MalformedController {
                    asset: mask_label.clone(),
                    member: format!("{member}.m_Elements[{index}]"),
                    reason: "mask element has an empty m_Path".to_string(),
                })?;
            if node_f64(element, "m_Weight", 0.0) != 0.0 {
                mask = mask.with_path(path);
            }
        }
    }
    Ok(Some(mask))
}

fn resolve_base_machine_id(
    controller_node: &YamlNode,
    layer_specs: &mut [LayerSpec],
    first_state_machine_id: Option<i64>,
    asset_label: &str,
) -> Result<i64, AnimImportError> {
    let top_level = top_level_machine_ids(controller_node)?;
    let layer_count = layer_specs.len().max(1);
    if top_level.len() > 1 && top_level.len() != layer_count {
        return Err(AnimImportError::UnsupportedConstruct {
            asset: asset_label.to_string(),
            member: "m_AnimatorStateMachines".to_string(),
            reason: format!(
                "{} top-level state machines cannot map onto {} animator layers; more than one state machine in a single layer is not supported",
                top_level.len(),
                layer_count
            ),
        });
    }
    if top_level.len() == layer_specs.len() {
        for (index, spec) in layer_specs.iter_mut().enumerate() {
            if spec.machine_id == 0 {
                spec.machine_id = top_level[index];
            }
        }
    }
    if let Some(spec) = layer_specs.first() {
        if spec.machine_id != 0 {
            return Ok(spec.machine_id);
        }
    }
    if let Some(first) = top_level.first() {
        if *first != 0 {
            return Ok(*first);
        }
    }
    first_state_machine_id.ok_or_else(|| AnimImportError::MalformedController {
        asset: asset_label.to_string(),
        member: "m_AnimatorLayers".to_string(),
        reason: "no AnimatorStateMachine (class 1107) referenced or present".to_string(),
    })
}

fn top_level_machine_ids(controller_node: &YamlNode) -> Result<Vec<i64>, AnimImportError> {
    let Some(items) = node_sequence(controller_node.get("m_AnimatorStateMachines"))? else {
        return Ok(Vec::new());
    };
    let mut ids = Vec::with_capacity(items.len());
    for item in items {
        ids.push(extract_file_id(item));
    }
    Ok(ids)
}

struct MachineInfo {
    default_state_id: i64,
    any_state_transitions: Vec<i64>,
    entry_transitions: Vec<i64>,
    machine_transitions: Vec<(i64, Vec<i64>)>,
}

#[derive(Default)]
struct MachineTree {
    order: Vec<i64>,
    machines: BTreeMap<i64, MachineInfo>,
    state_paths: BTreeMap<i64, String>,
    targets: BTreeMap<i64, usize>,
}

struct ParsedMachine {
    states: Vec<AnimatorState>,
    transitions: Vec<StateTransition>,
    entry_state: usize,
}

fn parse_state_machine(
    machine_id: i64,
    root_member: &str,
    docs_by_id: &BTreeMap<i64, &Document>,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<ParsedMachine, AnimImportError> {
    let mut tree = MachineTree::default();
    collect_machine(
        machine_id,
        root_member,
        docs_by_id,
        &mut tree,
        asset_label,
        0,
        "",
    )?;
    if tree.order.is_empty() {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: "m_ChildStates".to_string(),
            reason: "AnimatorStateMachine defines no child states".to_string(),
        });
    }

    let mut state_index_by_id: BTreeMap<i64, usize> = BTreeMap::new();
    for (idx, state_id) in tree.order.iter().copied().enumerate() {
        state_index_by_id.insert(state_id, idx);
    }
    let mut target_index_by_id = state_index_by_id.clone();
    for (id, info) in &tree.machines {
        if info.default_state_id == 0 {
            continue;
        }
        let default_idx = resolve_default_state_index(
            info.default_state_id,
            &state_index_by_id,
            &tree.machines,
            asset_label,
        )?;
        target_index_by_id.insert(*id, default_idx);
    }
    tree.targets = target_index_by_id;

    let mut states = Vec::with_capacity(tree.order.len());
    let mut transitions = Vec::new();
    for (source_idx, state_id) in tree.order.iter().copied().enumerate() {
        let state_doc = docs_by_id.get(&state_id).copied().ok_or_else(|| {
            AnimImportError::UnresolvedReference {
                asset: asset_label.to_string(),
                member: "m_ChildStates".to_string(),
                reference: format!("fileID {state_id}"),
            }
        })?;
        if state_doc.class_id != 0
            && state_doc.class_id != ANIMATOR_STATE_CLASS_ID
            && state_doc.root.get("AnimatorState").is_none()
        {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("state {state_id}"),
                reason: format!(
                    "expected class 1102 AnimatorState, found class {}",
                    state_doc.class_id
                ),
            });
        }
        let state_node = state_doc
            .root
            .get("AnimatorState")
            .unwrap_or(&state_doc.root);
        let (state, state_transitions) = parse_state(
            &tree,
            state_id,
            source_idx,
            state_node,
            docs_by_id,
            guids,
            asset_label,
        )?;
        states.push(state);
        transitions.extend(state_transitions);
    }

    for info in tree.machines.values() {
        for trans_id in &info.any_state_transitions {
            transitions.push(parse_transition(
                *trans_id,
                None,
                docs_by_id,
                &tree.targets,
                asset_label,
            )?);
        }
    }
    for info in tree.machines.values() {
        for (first_id, trans_ids) in &info.machine_transitions {
            let source_idx = tree.targets.get(first_id).copied().ok_or_else(|| {
                AnimImportError::UnresolvedReference {
                    asset: asset_label.to_string(),
                    member: "AnimatorStateMachine.m_StateMachineTransitions".to_string(),
                    reference: format!("fileID {first_id}"),
                }
            })?;
            for trans_id in trans_ids {
                transitions.push(parse_transition(
                    *trans_id,
                    Some(source_idx),
                    docs_by_id,
                    &tree.targets,
                    asset_label,
                )?);
            }
        }
    }

    let root_info =
        tree.machines
            .get(&machine_id)
            .ok_or_else(|| AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: "m_StateMachine".to_string(),
                reason: format!("state machine fileID {machine_id} was not collected"),
            })?;
    let entry_state = if root_info.default_state_id != 0 {
        resolve_default_state_index(
            root_info.default_state_id,
            &state_index_by_id,
            &tree.machines,
            asset_label,
        )?
    } else {
        resolve_entry_state(root_info, docs_by_id, &tree.targets, asset_label)?
    };
    Ok(ParsedMachine {
        states,
        transitions,
        entry_state,
    })
}

fn collect_machine(
    machine_id: i64,
    member: &str,
    docs_by_id: &BTreeMap<i64, &Document>,
    tree: &mut MachineTree,
    asset_label: &str,
    depth: usize,
    parent_path: &str,
) -> Result<(), AnimImportError> {
    if depth > MAX_MACHINE_NESTING_DEPTH {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: member.to_string(),
            reason: "state machine nesting exceeds 32 levels (circular m_ChildStateMachines?)"
                .to_string(),
        });
    }
    let machine_doc = docs_by_id.get(&machine_id).copied().ok_or_else(|| {
        AnimImportError::UnresolvedReference {
            asset: asset_label.to_string(),
            member: member.to_string(),
            reference: format!("fileID {machine_id}"),
        }
    })?;
    if machine_doc.class_id != 0
        && machine_doc.class_id != ANIMATOR_STATE_MACHINE_CLASS_ID
        && machine_doc.root.get("AnimatorStateMachine").is_none()
    {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("state machine {machine_id}"),
            reason: format!(
                "expected class 1107 AnimatorStateMachine, found class {}",
                machine_doc.class_id
            ),
        });
    }
    let machine_node = machine_doc
        .root
        .get("AnimatorStateMachine")
        .unwrap_or(&machine_doc.root);
    let machine_name = machine_node
        .get("m_Name")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s: &&str| !s.is_empty())
        .unwrap_or("StateMachine")
        .to_string();
    let machine_path = if parent_path.is_empty() {
        machine_name
    } else {
        format!("{parent_path}.{machine_name}")
    };
    let mut info = MachineInfo {
        default_state_id: machine_node
            .get("m_DefaultState")
            .map(extract_file_id)
            .unwrap_or(0),
        any_state_transitions: Vec::new(),
        entry_transitions: Vec::new(),
        machine_transitions: Vec::new(),
    };
    if let Some(items) = node_sequence(machine_node.get("m_ChildStates"))? {
        for (index, item) in items.iter().enumerate() {
            let state_ref = item.get("m_State").unwrap_or(item);
            let state_id = extract_file_id(state_ref);
            if state_id == 0 {
                return Err(AnimImportError::MalformedController {
                    asset: asset_label.to_string(),
                    member: format!("m_ChildStates[{index}]"),
                    reason: "child state reference has missing or zero fileID".to_string(),
                });
            }
            tree.order.push(state_id);
            tree.state_paths.insert(
                state_id,
                state_qualified_name(state_id, docs_by_id, &machine_path),
            );
            collect_state_children(
                state_id,
                &machine_path,
                docs_by_id,
                tree,
                asset_label,
                depth + 1,
            )?;
        }
    }
    if let Some(items) = node_sequence(machine_node.get("m_ChildStateMachines"))? {
        for (index, item) in items.iter().enumerate() {
            let machine_ref = item.get("m_StateMachine").unwrap_or(item);
            let sub_id = extract_file_id(machine_ref);
            if sub_id == 0 {
                return Err(AnimImportError::MalformedController {
                    asset: asset_label.to_string(),
                    member: format!("m_ChildStateMachines[{index}]"),
                    reason: "child state machine reference has missing or zero fileID".to_string(),
                });
            }
            collect_machine(
                sub_id,
                "AnimatorStateMachine.m_ChildStateMachines",
                docs_by_id,
                tree,
                asset_label,
                depth + 1,
                &machine_path,
            )?;
        }
    }
    if let Some(items) = node_sequence(machine_node.get("m_AnyStateTransitions"))? {
        for item in items {
            let trans_id = extract_file_id(item);
            if trans_id != 0 {
                info.any_state_transitions.push(trans_id);
            }
        }
    }
    if let Some(items) = node_sequence(machine_node.get("m_EntryTransitions"))? {
        for item in items {
            let trans_id = extract_file_id(item);
            if trans_id != 0 {
                info.entry_transitions.push(trans_id);
            }
        }
    }
    if let Some(groups) = node_sequence(machine_node.get("m_StateMachineTransitions"))? {
        for group in groups {
            let first_id = group.get("first").map(extract_file_id).unwrap_or(0);
            let mut trans_ids = Vec::new();
            if let Some(seconds) = node_sequence(group.get("second"))? {
                for second in seconds {
                    let trans_id = extract_file_id(second);
                    if trans_id != 0 {
                        trans_ids.push(trans_id);
                    }
                }
            }
            info.machine_transitions.push((first_id, trans_ids));
        }
    }
    tree.machines.insert(machine_id, info);
    Ok(())
}

fn collect_state_children(
    state_id: i64,
    state_path: &str,
    docs_by_id: &BTreeMap<i64, &Document>,
    tree: &mut MachineTree,
    asset_label: &str,
    depth: usize,
) -> Result<(), AnimImportError> {
    if depth > MAX_MACHINE_NESTING_DEPTH {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("AnimatorState({state_id}).m_ChildStates"),
            reason: "state machine nesting exceeds 32 levels (circular m_ChildStates?)".to_string(),
        });
    }
    let Some(state_doc) = docs_by_id.get(&state_id).copied() else {
        return Ok(());
    };
    let state_node = state_doc
        .root
        .get("AnimatorState")
        .unwrap_or(&state_doc.root);
    let Some(items) = node_sequence(state_node.get("m_ChildStates"))? else {
        return Ok(());
    };
    let parent_path = tree
        .state_paths
        .get(&state_id)
        .cloned()
        .unwrap_or_else(|| state_path.to_string());
    for (index, item) in items.iter().enumerate() {
        let state_ref = item.get("m_State").unwrap_or(item);
        let child_id = extract_file_id(state_ref);
        if child_id == 0 {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("AnimatorState({state_id}).m_ChildStates[{index}]"),
                reason: "child state reference has missing or zero fileID".to_string(),
            });
        }
        tree.order.push(child_id);
        tree.state_paths.insert(
            child_id,
            state_qualified_name(child_id, docs_by_id, &parent_path),
        );
        collect_state_children(
            child_id,
            &parent_path,
            docs_by_id,
            tree,
            asset_label,
            depth + 1,
        )?;
    }
    Ok(())
}

fn state_qualified_name(
    state_id: i64,
    docs_by_id: &BTreeMap<i64, &Document>,
    path: &str,
) -> String {
    let Some(state_doc) = docs_by_id.get(&state_id).copied() else {
        return format!("{path}.State_{state_id}");
    };
    let state_node = state_doc
        .root
        .get("AnimatorState")
        .unwrap_or(&state_doc.root);
    format!("{path}.{}", state_name_of(state_node, state_id))
}

fn state_name_of(state_node: &YamlNode, state_id: i64) -> String {
    state_node
        .get("m_Name")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s: &&str| !s.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| format!("State_{state_id}"))
}

fn resolve_default_state_index(
    default_id: i64,
    state_index_by_id: &BTreeMap<i64, usize>,
    machines: &BTreeMap<i64, MachineInfo>,
    asset_label: &str,
) -> Result<usize, AnimImportError> {
    if let Some(index) = state_index_by_id.get(&default_id) {
        return Ok(*index);
    }
    if let Some(info) = machines.get(&default_id) {
        if info.default_state_id != 0 {
            return resolve_default_state_index(
                info.default_state_id,
                state_index_by_id,
                machines,
                asset_label,
            );
        }
    }
    Err(AnimImportError::UnresolvedReference {
        asset: asset_label.to_string(),
        member: "AnimatorStateMachine.m_DefaultState".to_string(),
        reference: format!("fileID {default_id}"),
    })
}

fn resolve_entry_state(
    info: &MachineInfo,
    docs_by_id: &BTreeMap<i64, &Document>,
    target_index_by_id: &BTreeMap<i64, usize>,
    asset_label: &str,
) -> Result<usize, AnimImportError> {
    for trans_id in &info.entry_transitions {
        let trans_doc = docs_by_id.get(trans_id).copied().ok_or_else(|| {
            AnimImportError::UnresolvedReference {
                asset: asset_label.to_string(),
                member: "AnimatorStateMachine.m_EntryTransitions".to_string(),
                reference: format!("fileID {trans_id}"),
            }
        })?;
        let trans_node = trans_doc
            .root
            .get("AnimatorTransition")
            .or_else(|| trans_doc.root.get("AnimatorStateTransition"))
            .unwrap_or(&trans_doc.root);
        if let Some(dst_node) = trans_node
            .get("m_DstState")
            .or_else(|| trans_node.get("m_DestinationState"))
        {
            let dst_id = extract_file_id(dst_node);
            if dst_id != 0 {
                return target_index_by_id.get(&dst_id).copied().ok_or_else(|| {
                    AnimImportError::UnresolvedReference {
                        asset: asset_label.to_string(),
                        member: "AnimatorStateMachine.m_EntryTransitions.m_DestinationState"
                            .to_string(),
                        reference: format!("fileID {dst_id}"),
                    }
                });
            }
        }
    }
    Ok(0)
}

fn parse_state(
    tree: &MachineTree,
    state_id: i64,
    source_idx: usize,
    state_node: &YamlNode,
    docs_by_id: &BTreeMap<i64, &Document>,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<(AnimatorState, Vec<StateTransition>), AnimImportError> {
    let state_name = state_name_of(state_node, state_id);
    let qualified_name = tree
        .state_paths
        .get(&state_id)
        .cloned()
        .unwrap_or_else(|| state_name.clone());
    let speed = node_f64(state_node, "m_Speed", 1.0) as f32;
    let write_defaults = node_bool(state_node, "m_WriteDefaultValues", true);
    let state_loop_override = state_node
        .get("m_Loop")
        .or_else(|| state_node.get("m_LoopTime"))
        .map(|_| {
            node_bool(state_node, "m_Loop", false) || node_bool(state_node, "m_LoopTime", false)
        });

    let motion = parse_state_motion(
        &qualified_name,
        state_node.get("m_Motion"),
        state_loop_override,
        docs_by_id,
        guids,
        asset_label,
    )?;

    let mut state = AnimatorState::with_speed(state_name, motion, speed);
    state.write_defaults = write_defaults;

    let mut state_transitions = Vec::new();
    if let Some(trans_items) = node_sequence(state_node.get("m_Transitions"))? {
        for item in trans_items {
            let trans_id = extract_file_id(item);
            if trans_id == 0 {
                continue;
            }
            let transition = parse_transition(
                trans_id,
                Some(source_idx),
                docs_by_id,
                &tree.targets,
                asset_label,
            )?;
            state_transitions.push(transition);
        }
    }

    Ok((state, state_transitions))
}

fn parse_state_motion(
    state_name: &str,
    motion_node: Option<&YamlNode>,
    state_loop_override: Option<bool>,
    docs_by_id: &BTreeMap<i64, &Document>,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<StateMotion, AnimImportError> {
    let Some(motion_node) = motion_node else {
        return Ok(StateMotion::None);
    };
    let file_id = extract_file_id(motion_node);
    let guid = extract_guid(motion_node);

    if let Some(guid_str) = guid {
        let clip = load_clip_by_guid(
            &guid_str,
            state_loop_override,
            guids,
            asset_label,
            &format!("AnimatorState({state_name}).m_Motion"),
        )?;
        return Ok(StateMotion::Clip(clip));
    }

    if file_id == 0 {
        return Ok(StateMotion::None);
    }

    let target_doc =
        docs_by_id
            .get(&file_id)
            .copied()
            .ok_or_else(|| AnimImportError::UnresolvedReference {
                asset: asset_label.to_string(),
                member: format!("AnimatorState({state_name}).m_Motion"),
                reference: format!("fileID {file_id}"),
            })?;

    if target_doc.class_id == BLEND_TREE_CLASS_ID || target_doc.root.get("BlendTree").is_some() {
        let tree_node = target_doc.root.get("BlendTree").unwrap_or(&target_doc.root);
        return parse_blend_tree(
            state_name,
            file_id,
            tree_node,
            state_loop_override,
            guids,
            asset_label,
        );
    }

    Err(AnimImportError::UnsupportedConstruct {
        asset: asset_label.to_string(),
        member: format!("AnimatorState({state_name}).m_Motion"),
        reason: format!(
            "unsupported in-file motion class {} for fileID {file_id}",
            target_doc.class_id
        ),
    })
}

fn parse_blend_tree(
    state_name: &str,
    tree_id: i64,
    tree_node: &YamlNode,
    state_loop_override: Option<bool>,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<StateMotion, AnimImportError> {
    let tree_name = tree_node
        .get("m_Name")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(state_name);
    let blend_type = node_i32(tree_node, "m_BlendType", 0);
    match blend_type {
        1..=3 => {
            return parse_blend_tree_2d(
                tree_name,
                tree_node,
                blend_type_2d_mode(blend_type),
                state_loop_override,
                guids,
                asset_label,
            );
        }
        4 => {
            return parse_direct_blend_tree(
                tree_name,
                tree_node,
                state_loop_override,
                guids,
                asset_label,
            );
        }
        0 => {}
        _ => {
            return Err(AnimImportError::UnsupportedConstruct {
                asset: asset_label.to_string(),
                member: format!("BlendTree({tree_name}, fileID {tree_id}).m_BlendType"),
                reason: format!("blend tree type {blend_type} is not supported"),
            });
        }
    }

    let parameter = tree_node
        .get("m_BlendParameter")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_BlendParameter"),
            reason: "1D BlendTree has empty m_BlendParameter".to_string(),
        })?
        .to_string();

    let Some(children) = node_sequence(tree_node.get("m_Childs"))? else {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_Childs"),
            reason: "1D BlendTree has no children".to_string(),
        });
    };
    if children.is_empty() {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_Childs"),
            reason: "1D BlendTree has empty m_Childs".to_string(),
        });
    }

    let use_auto = node_bool(tree_node, "m_UseAutomaticThresholds", false);
    let min_threshold = node_f64(tree_node, "m_MinThreshold", 0.0) as f32;
    let max_threshold = node_f64(tree_node, "m_MaxThreshold", 1.0) as f32;
    let count = children.len();
    let mut thresholds = Vec::with_capacity(count);

    for (idx, child) in children.iter().enumerate() {
        let member = format!("BlendTree({tree_name}).m_Childs[{idx}]");
        let Some(motion_node) = child.get("m_Motion") else {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member,
                reason: "ChildMotion is missing m_Motion".to_string(),
            });
        };
        let Some(guid_str) = extract_guid(motion_node) else {
            let child_file_id = extract_file_id(motion_node);
            return Err(AnimImportError::UnsupportedConstruct {
                asset: asset_label.to_string(),
                member: format!("{member}.m_Motion"),
                reason: format!(
                    "BlendTree child motion must reference an AnimationClip GUID (found fileID {child_file_id})"
                ),
            });
        };
        let clip = load_clip_by_guid(
            &guid_str,
            state_loop_override,
            guids,
            asset_label,
            &format!("{member}.m_Motion"),
        )?;
        let threshold = if child.get("m_Threshold").is_some() {
            node_f64(child, "m_Threshold", 0.0) as f32
        } else if use_auto && count > 1 {
            let frac = (idx as f32) / ((count - 1) as f32);
            min_threshold + (max_threshold - min_threshold) * frac
        } else {
            min_threshold
        };
        thresholds.push((threshold, clip));
    }

    Ok(StateMotion::BlendTree1D {
        parameter,
        thresholds,
    })
}

fn blend_type_2d_mode(blend_type: i32) -> BlendTree2DMode {
    match blend_type {
        2 => BlendTree2DMode::FreeformDirectional,
        3 => BlendTree2DMode::FreeformCartesian,
        _ => BlendTree2DMode::SimpleDirectional,
    }
}

fn blend_parameter_name(
    tree_node: &YamlNode,
    key: &str,
    tree_name: &str,
    asset_label: &str,
) -> Result<String, AnimImportError> {
    tree_node
        .get(key)
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).{key}"),
            reason: "2D BlendTree has an empty blend parameter".to_string(),
        })
}

fn blend_child_position(
    child: &YamlNode,
    member: &str,
    asset_label: &str,
) -> Result<[f32; 2], AnimImportError> {
    let Some(position) = child.get("m_Position") else {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("{member}.m_Position"),
            reason: "2D BlendTree child is missing m_Position".to_string(),
        });
    };
    Ok([
        node_f64(position, "x", 0.0) as f32,
        node_f64(position, "y", 0.0) as f32,
    ])
}

fn parse_blend_tree_2d(
    tree_name: &str,
    tree_node: &YamlNode,
    mode: BlendTree2DMode,
    state_loop_override: Option<bool>,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<StateMotion, AnimImportError> {
    let parameter_x = blend_parameter_name(tree_node, "m_BlendParameter", tree_name, asset_label)?;
    let parameter_y = blend_parameter_name(tree_node, "m_BlendParameterY", tree_name, asset_label)?;
    let Some(children) = node_sequence(tree_node.get("m_Childs"))? else {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_Childs"),
            reason: "2D BlendTree has no children".to_string(),
        });
    };
    if children.is_empty() {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_Childs"),
            reason: "2D BlendTree has empty m_Childs".to_string(),
        });
    }
    let mut parsed = Vec::with_capacity(children.len());
    for (idx, child) in children.iter().enumerate() {
        let member = format!("BlendTree({tree_name}).m_Childs[{idx}]");
        let Some(motion_node) = child.get("m_Motion") else {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member,
                reason: "ChildMotion is missing m_Motion".to_string(),
            });
        };
        let Some(guid_str) = extract_guid(motion_node) else {
            let child_file_id = extract_file_id(motion_node);
            return Err(AnimImportError::UnsupportedConstruct {
                asset: asset_label.to_string(),
                member: format!("{member}.m_Motion"),
                reason: format!(
                    "BlendTree child motion must reference an AnimationClip GUID (found fileID {child_file_id})"
                ),
            });
        };
        let clip = load_clip_by_guid(
            &guid_str,
            state_loop_override,
            guids,
            asset_label,
            &format!("{member}.m_Motion"),
        )?;
        let position = blend_child_position(child, &member, asset_label)?;
        parsed.push((position, clip));
    }
    Ok(StateMotion::BlendTree2D {
        mode,
        parameter_x,
        parameter_y,
        children: parsed,
    })
}

fn parse_direct_blend_tree(
    tree_name: &str,
    tree_node: &YamlNode,
    state_loop_override: Option<bool>,
    guids: &GuidIndex,
    asset_label: &str,
) -> Result<StateMotion, AnimImportError> {
    let Some(children) = node_sequence(tree_node.get("m_Childs"))? else {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_Childs"),
            reason: "Direct BlendTree has no children".to_string(),
        });
    };
    if children.is_empty() {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("BlendTree({tree_name}).m_Childs"),
            reason: "Direct BlendTree has empty m_Childs".to_string(),
        });
    }
    let mut parsed = Vec::with_capacity(children.len());
    for (idx, child) in children.iter().enumerate() {
        let member = format!("BlendTree({tree_name}).m_Childs[{idx}]");
        let Some(motion_node) = child.get("m_Motion") else {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member,
                reason: "ChildMotion is missing m_Motion".to_string(),
            });
        };
        let Some(guid_str) = extract_guid(motion_node) else {
            let child_file_id = extract_file_id(motion_node);
            return Err(AnimImportError::UnsupportedConstruct {
                asset: asset_label.to_string(),
                member: format!("{member}.m_Motion"),
                reason: format!(
                    "BlendTree child motion must reference an AnimationClip GUID (found fileID {child_file_id})"
                ),
            });
        };
        let clip = load_clip_by_guid(
            &guid_str,
            state_loop_override,
            guids,
            asset_label,
            &format!("{member}.m_Motion"),
        )?;
        let parameter = child
            .get("m_DirectBlendParameter")
            .and_then(YamlNode::as_str)
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("{member}.m_DirectBlendParameter"),
                reason: "Direct BlendTree child has empty m_DirectBlendParameter".to_string(),
            })?
            .to_string();
        parsed.push((parameter, clip));
    }
    Ok(StateMotion::BlendTreeDirect { children: parsed })
}

fn parse_transition(
    trans_id: i64,
    source_state: Option<usize>,
    docs_by_id: &BTreeMap<i64, &Document>,
    state_index_by_id: &BTreeMap<i64, usize>,
    asset_label: &str,
) -> Result<StateTransition, AnimImportError> {
    let trans_doc =
        docs_by_id
            .get(&trans_id)
            .copied()
            .ok_or_else(|| AnimImportError::UnresolvedReference {
                asset: asset_label.to_string(),
                member: "m_Transitions".to_string(),
                reference: format!("fileID {trans_id}"),
            })?;
    if trans_doc.class_id != 0
        && trans_doc.class_id != ANIMATOR_STATE_TRANSITION_CLASS_ID
        && trans_doc.root.get("AnimatorStateTransition").is_none()
    {
        return Err(AnimImportError::MalformedController {
            asset: asset_label.to_string(),
            member: format!("transition {trans_id}"),
            reason: format!(
                "expected class 1101 AnimatorStateTransition, found class {}",
                trans_doc.class_id
            ),
        });
    }
    let trans_node = trans_doc
        .root
        .get("AnimatorStateTransition")
        .unwrap_or(&trans_doc.root);
    let member_prefix = format!("AnimatorStateTransition({trans_id})");

    let is_exit = node_bool(trans_node, "m_IsExit", false);
    let target = if is_exit {
        TransitionTarget::Exit
    } else {
        let dst_node = trans_node
            .get("m_DstState")
            .or_else(|| trans_node.get("m_DestinationState"))
            .ok_or_else(|| AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("{member_prefix}.m_DestinationState"),
                reason: "transition has neither m_IsExit nor m_DestinationState/m_DstState"
                    .to_string(),
            })?;
        let dst_id = extract_file_id(dst_node);
        if dst_id == 0 {
            return Err(AnimImportError::MalformedController {
                asset: asset_label.to_string(),
                member: format!("{member_prefix}.m_DestinationState"),
                reason: "destination state fileID is 0".to_string(),
            });
        }
        let dst_index = state_index_by_id.get(&dst_id).copied().ok_or_else(|| {
            AnimImportError::UnresolvedReference {
                asset: asset_label.to_string(),
                member: format!("{member_prefix}.m_DestinationState"),
                reference: format!("fileID {dst_id}"),
            }
        })?;
        TransitionTarget::State(dst_index)
    };

    let has_exit_time = node_bool(trans_node, "m_HasExitTime", false);
    let exit_time = node_f64(trans_node, "m_ExitTime", 0.0) as f32;
    let duration = if trans_node.get("m_TransitionDuration").is_some() {
        node_f64(trans_node, "m_TransitionDuration", 0.0) as f32
    } else {
        node_f64(trans_node, "m_Duration", 0.0) as f32
    };
    let can_transition_to_self = node_bool(trans_node, "m_CanTransitionToSelf", true);
    let interruption_source = match node_i32(trans_node, "m_InterruptionSource", 0) {
        0 => InterruptionSource::None,
        1 => InterruptionSource::Source,
        2 => InterruptionSource::Destination,
        3 => InterruptionSource::SourceThenDestination,
        4 => InterruptionSource::DestinationThenSource,
        other => {
            return Err(AnimImportError::UnsupportedConstruct {
                asset: asset_label.to_string(),
                member: format!("{member_prefix}.m_InterruptionSource"),
                reason: format!("unsupported TransitionInterruptionSource {other}"),
            });
        }
    };

    let mut conditions = Vec::new();
    if let Some(cond_items) = node_sequence(trans_node.get("m_Conditions"))? {
        for (idx, cond_node) in cond_items.iter().enumerate() {
            let cond_member = format!("{member_prefix}.m_Conditions[{idx}]");
            let parameter = cond_node
                .get("m_ConditionEvent")
                .and_then(YamlNode::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .ok_or_else(|| AnimImportError::MalformedController {
                    asset: asset_label.to_string(),
                    member: format!("{cond_member}.m_ConditionEvent"),
                    reason: "condition parameter name is empty".to_string(),
                })?
                .to_string();
            let mode = node_i32(cond_node, "m_ConditionMode", 0);
            let threshold_f = node_f64(cond_node, "m_ConditionThreshold", 0.0);
            let op = match mode {
                1 => ConditionOp::If,
                2 => ConditionOp::IfNot,
                3 => ConditionOp::Greater(threshold_f as f32),
                4 => ConditionOp::Less(threshold_f as f32),
                6 => ConditionOp::Equals(threshold_f.round() as i32),
                7 => ConditionOp::NotEqual(threshold_f.round() as i32),
                other => {
                    return Err(AnimImportError::UnsupportedConstruct {
                        asset: asset_label.to_string(),
                        member: format!("{cond_member}.m_ConditionMode"),
                        reason: format!("unsupported AnimatorConditionMode {other}"),
                    });
                }
            };
            conditions.push(TransitionCondition::new(parameter, op));
        }
    }

    let mut transition = match source_state {
        Some(src_idx) => StateTransition::new(
            src_idx,
            target,
            conditions,
            has_exit_time,
            exit_time,
            duration,
        ),
        None => {
            if has_exit_time {
                StateTransition::any_state_with_exit_time(target, conditions, exit_time, duration)
            } else {
                let mut t = StateTransition::any_state(target, conditions);
                t.duration = if duration.is_finite() {
                    duration.max(0.0)
                } else {
                    0.0
                };
                t
            }
        }
    };
    transition.interruption_source = interruption_source;
    transition = transition.with_can_transition_to_self(can_transition_to_self);
    Ok(transition)
}

fn load_clip_by_guid(
    guid: &str,
    state_loop_override: Option<bool>,
    guids: &GuidIndex,
    asset_label: &str,
    member: &str,
) -> Result<AnimationClip, AnimImportError> {
    let trimmed = guid.trim();
    let clip_path: PathBuf = guids
        .get(trimmed)
        .or_else(|| guids.get(&trimmed.to_ascii_lowercase()))
        .map(Path::to_path_buf)
        .ok_or_else(|| AnimImportError::UnresolvedReference {
            asset: asset_label.to_string(),
            member: member.to_string(),
            reference: format!("guid {trimmed}"),
        })?;
    let clip_label = clip_path
        .file_name()
        .and_then(|name| name.to_str())
        .unwrap_or(trimmed)
        .to_string();
    let clip_bytes = fs::read(&clip_path).map_err(|error| AnimImportError::Read {
        asset: clip_label.clone(),
        message: error.to_string(),
    })?;
    let imported = import_animation_clip(&clip_bytes, &clip_label)?;
    convert_imported_clip(imported, state_loop_override, &clip_label)
}

fn convert_imported_clip(
    imported: ImportedAnimationClip,
    state_loop_override: Option<bool>,
    clip_label: &str,
) -> Result<AnimationClip, AnimImportError> {
    let settings_span = (imported.settings.stop_time - imported.settings.start_time) as f32;
    let duration = if settings_span.is_finite() && settings_span > 0.0 {
        settings_span
    } else {
        0.0
    };
    let sample_rate = imported.sample_rate as f32;
    let is_loop = match state_loop_override {
        Some(flag) => flag && imported.settings.loop_time,
        None => imported.settings.loop_time,
    };
    let wrap_mode = if is_loop || imported.wrap_mode == 2 {
        WrapMode::Loop
    } else if imported.wrap_mode == 4 {
        WrapMode::PingPong
    } else if imported.wrap_mode == 8 {
        WrapMode::ClampForever
    } else {
        WrapMode::Once
    };

    let mut bindings = Vec::new();
    for pos in &imported.position_curves {
        bindings.push(CurveBinding::new(
            CurveBindingTarget::transform(pos.path.clone(), "localPosition"),
            PropertyCurve::Vector3(vec3_keyframes_to_curves(&pos.keyframes)),
        ));
    }
    for rot in &imported.rotation_curves {
        bindings.push(CurveBinding::new(
            CurveBindingTarget::transform(rot.path.clone(), "localRotation"),
            PropertyCurve::Quaternion(quat_keyframes_to_curves(&rot.keyframes)),
        ));
    }
    let conflicts = euler_rotation_conflicts(&imported);
    for euler in &imported.euler_curves {
        if conflicts.contains(&euler.path) {
            continue;
        }
        let quaternion = euler_curve_to_quaternion_curve(euler);
        bindings.push(CurveBinding::new(
            CurveBindingTarget::transform(euler.path.clone(), "localRotation"),
            PropertyCurve::Quaternion(quat_keyframes_to_curves(&quaternion.keyframes)),
        ));
    }
    for scale in &imported.scale_curves {
        bindings.push(CurveBinding::new(
            CurveBindingTarget::transform(scale.path.clone(), "localScale"),
            PropertyCurve::Vector3(vec3_keyframes_to_curves(&scale.keyframes)),
        ));
    }
    for fc in &imported.float_curves {
        let component = class_id_to_component_name(fc.class_id, clip_label, &fc.attribute)?;
        let keys = fc
            .keyframes
            .iter()
            .map(|kf| {
                Keyframe::new(
                    kf.time as f32,
                    kf.value as f32,
                    kf.in_slope as f32,
                    kf.out_slope as f32,
                )
            })
            .collect();
        bindings.push(CurveBinding::float(
            CurveBindingTarget::new(fc.path.clone(), component, fc.attribute.clone()),
            FloatCurve::new(keys),
        ));
    }
    for pptr in &imported.pptr_curves {
        let component = class_id_to_component_name(pptr.class_id, clip_label, &pptr.attribute)?;
        let mut keys = Vec::with_capacity(pptr.keyframes.len());
        for (idx, kf) in pptr.keyframes.iter().enumerate() {
            let reference = match kf.guid.as_deref() {
                Some(guid_str) => {
                    AssetReference::from_hex(guid_str, kf.file_id).ok_or_else(|| {
                        AnimImportError::MalformedController {
                            asset: clip_label.to_string(),
                            member: format!("m_PPtrCurves[{}].curve[{idx}]", pptr.attribute),
                            reason: format!("invalid asset GUID '{guid_str}'"),
                        }
                    })?
                }
                None if kf.file_id == 0 => AssetReference::NULL,
                None => {
                    return Err(AnimImportError::MalformedController {
                        asset: clip_label.to_string(),
                        member: format!("m_PPtrCurves[{}].curve[{idx}]", pptr.attribute),
                        reason: format!(
                            "PPtr keyframe with non-zero fileID {} is missing a GUID",
                            kf.file_id
                        ),
                    });
                }
            };
            keys.push(ObjectReferenceKey::new(kf.time as f32, reference));
        }
        bindings.push(CurveBinding::new(
            CurveBindingTarget::new(pptr.path.clone(), component, pptr.attribute.clone()),
            PropertyCurve::ObjectReference(ObjectReferenceCurve::new(keys)),
        ));
    }

    let events = imported
        .events
        .into_iter()
        .map(|ev| AnimationEvent {
            time: ev.time as f32,
            function_name: ev.function_name,
            float_parameter: ev.float_parameter as f32,
            int_parameter: ev.int_parameter,
            string_parameter: ev.data,
        })
        .collect();

    Ok(AnimationClip::new(
        imported.name,
        duration,
        sample_rate,
        wrap_mode,
        bindings,
        events,
    ))
}

fn class_id_to_component_name(
    class_id: i32,
    clip_label: &str,
    attribute: &str,
) -> Result<&'static str, AnimImportError> {
    match class_id {
        1 => Ok("GameObject"),
        4 | 224 => Ok("Transform"),
        23 => Ok("MeshRenderer"),
        25 => Ok("Renderer"),
        108 => Ok("Light"),
        114 => Ok("MonoBehaviour"),
        137 => Ok("SkinnedMeshRenderer"),
        212 => Ok("SpriteRenderer"),
        225 => Ok("CanvasGroup"),
        other => Err(AnimImportError::UnsupportedConstruct {
            asset: clip_label.to_string(),
            member: format!("curve({attribute}).classID"),
            reason: format!("unsupported curve classID {other}"),
        }),
    }
}

fn vec3_keyframes_to_curves(keyframes: &[super::AnimKeyframeVec3]) -> [FloatCurve; 3] {
    let mut x = Vec::with_capacity(keyframes.len());
    let mut y = Vec::with_capacity(keyframes.len());
    let mut z = Vec::with_capacity(keyframes.len());
    for kf in keyframes {
        let t = kf.time as f32;
        x.push(Keyframe::new(
            t,
            kf.value[0] as f32,
            kf.in_slope[0] as f32,
            kf.out_slope[0] as f32,
        ));
        y.push(Keyframe::new(
            t,
            kf.value[1] as f32,
            kf.in_slope[1] as f32,
            kf.out_slope[1] as f32,
        ));
        z.push(Keyframe::new(
            t,
            kf.value[2] as f32,
            kf.in_slope[2] as f32,
            kf.out_slope[2] as f32,
        ));
    }
    [FloatCurve::new(x), FloatCurve::new(y), FloatCurve::new(z)]
}

fn quat_keyframes_to_curves(keyframes: &[super::AnimKeyframeQuat]) -> [FloatCurve; 4] {
    let mut x = Vec::with_capacity(keyframes.len());
    let mut y = Vec::with_capacity(keyframes.len());
    let mut z = Vec::with_capacity(keyframes.len());
    let mut w = Vec::with_capacity(keyframes.len());
    for kf in keyframes {
        let t = kf.time as f32;
        x.push(Keyframe::new(
            t,
            kf.value[0] as f32,
            kf.in_slope[0] as f32,
            kf.out_slope[0] as f32,
        ));
        y.push(Keyframe::new(
            t,
            kf.value[1] as f32,
            kf.in_slope[1] as f32,
            kf.out_slope[1] as f32,
        ));
        z.push(Keyframe::new(
            t,
            kf.value[2] as f32,
            kf.in_slope[2] as f32,
            kf.out_slope[2] as f32,
        ));
        w.push(Keyframe::new(
            t,
            kf.value[3] as f32,
            kf.in_slope[3] as f32,
            kf.out_slope[3] as f32,
        ));
    }
    [
        FloatCurve::new(x),
        FloatCurve::new(y),
        FloatCurve::new(z),
        FloatCurve::new(w),
    ]
}

fn extract_file_id(node: &YamlNode) -> i64 {
    node.get("fileID").and_then(YamlNode::as_i64).unwrap_or(0)
}

fn extract_guid(node: &YamlNode) -> Option<String> {
    node.get("guid")
        .and_then(YamlNode::as_str)
        .map(str::trim)
        .filter(|g| !g.is_empty())
        .map(str::to_string)
}

#[cfg(test)]
mod tests {
    use super::*;
    use unitas_animation::controller::TransitionSource;
    use unitas_animation::{Animator, ParameterValue};

    fn unique_temp_dir(label: &str) -> Result<PathBuf, Box<dyn std::error::Error>> {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos())
            .unwrap_or(0);
        let dir = std::env::temp_dir().join(format!(
            "unitas_controller_import_{label}_{}_{nanos}",
            std::process::id()
        ));
        std::fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn imports_wick_controller_from_2d_platformer_sample() -> Result<(), Box<dyn std::error::Error>>
    {
        let sample_root =
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../samples/2d-platformer/Assets");
        let guids = GuidIndex::build(&sample_root)?;
        let controller_path = sample_root.join("Animation/Wick.controller");

        let controller = import_animator_controller(&controller_path, &guids)?;
        assert_eq!(controller.name, "Wick");
        assert_eq!(
            controller.parameters,
            vec![
                ParameterDef::float("Speed", 0.0),
                ParameterDef::bool("Grounded", true),
                ParameterDef::trigger("Hurt"),
                ParameterDef::trigger("Cheer"),
            ]
        );
        assert_eq!(controller.entry_state, 0);
        let state_names: Vec<&str> = controller.states.iter().map(|s| s.name.as_str()).collect();
        assert_eq!(
            state_names,
            vec!["Idle", "Run", "Jump", "Fall", "Land", "Hurt", "Cheer"]
        );

        match &controller.states[1].motion {
            StateMotion::BlendTree1D {
                parameter,
                thresholds,
            } => {
                assert_eq!(parameter, "Speed");
                assert_eq!(thresholds.len(), 2);
                assert_eq!(thresholds[0].0, 0.0);
                assert_eq!(thresholds[0].1.name, "Idle");
                assert_eq!(thresholds[1].0, 1.0);
                assert_eq!(thresholds[1].1.name, "Run");
                assert_eq!(thresholds[1].1.events.len(), 2);
                assert_eq!(thresholds[1].1.events[0].function_name, "OnFootstep");
                assert!((thresholds[1].1.events[0].time - 0.125).abs() < 1e-6);
                assert!((thresholds[1].1.events[1].time - 0.375).abs() < 1e-6);
            }
            other => return Err(format!("expected 1D blend tree on Run, found {other:?}").into()),
        }

        assert!(controller.validate().is_empty());

        let mut animator = Animator::new(controller);
        let _ = animator.set_float("Speed", 1.0);
        let mut fired = Vec::new();
        for _ in 0..30 {
            let step = animator.step(0.02);
            fired.extend(step.fired_events.into_iter().map(|e| e.function_name));
        }
        assert!(fired.iter().any(|name| name == "OnFootstep"));
        Ok(())
    }

    #[test]
    fn diagnoses_incomplete_2d_blend_tree_and_unresolved_sub_machine_and_unresolved_guid(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let dir = unique_temp_dir("diagnostics")?;
        let guids = GuidIndex::default();

        let blend_2d_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!91 &9100000\nAnimatorController:\n  m_Name: TwoD\n  m_AnimatorParameters:\n  - m_Name: MoveX\n    m_Type: 1\n    m_DefaultFloat: 0\n  - m_Name: MoveY\n    m_Type: 1\n    m_DefaultFloat: 0\n  m_AnimatorLayers:\n  - m_Name: Base Layer\n    m_StateMachine: {fileID: 110700000}\n--- !u!1107 &110700000\nAnimatorStateMachine:\n  m_Name: Base Layer\n  m_ChildStates:\n  - m_State: {fileID: 110200000}\n  m_DefaultState: {fileID: 110200000}\n  m_ChildStateMachines: []\n--- !u!1102 &110200000\nAnimatorState:\n  m_Name: Move\n  m_Speed: 1\n  m_Motion: {fileID: 206000000}\n--- !u!206 &206000000\nBlendTree:\n  m_Name: Move2D\n  m_BlendType: 1\n  m_BlendParameter: MoveX\n  m_BlendParameterY: MoveY\n  m_Childs:\n  - m_Motion: {fileID: 7400000, guid: 70000000000000000000000000000098, type: 2}\n    m_Threshold: 0\n    m_Position: {x: 0, y: 0}\n    m_TimeScale: 1\n    m_CycleOffset: 0\n    m_Mirror: 0\n  - m_Motion: {fileID: 7400000, guid: 70000000000000000000000000000099, type: 2}\n    m_Threshold: 0\n    m_Position: {x: 1, y: 0}\n    m_TimeScale: 1\n    m_CycleOffset: 0\n    m_Mirror: 0\n";
        let blend_2d_path = dir.join("TwoD.controller");
        std::fs::write(&blend_2d_path, blend_2d_yaml)?;
        let err = import_animator_controller(&blend_2d_path, &guids);
        match err {
            Err(AnimImportError::UnresolvedReference {
                asset,
                member,
                reference,
            }) => {
                assert_eq!(asset, "TwoD.controller");
                assert!(member.contains("Move2D"), "{member}");
                assert!(member.contains("m_Childs[0].m_Motion"), "{member}");
                assert!(reference.contains("70000000000000000000000000000098"));
            }
            other => {
                return Err(format!(
                    "expected UnresolvedReference for the 2D blend tree child motion, got {other:?}"
                )
                .into())
            }
        }

        let sub_sm_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!91 &9100000\nAnimatorController:\n  m_Name: SubSm\n  m_AnimatorParameters: []\n  m_AnimatorLayers:\n  - m_Name: Base Layer\n    m_StateMachine: {fileID: 110700000}\n--- !u!1107 &110700000\nAnimatorStateMachine:\n  m_Name: Base Layer\n  m_ChildStates: []\n  m_ChildStateMachines:\n  - m_StateMachine: {fileID: 110700001}\n";
        let sub_sm_path = dir.join("SubSm.controller");
        std::fs::write(&sub_sm_path, sub_sm_yaml)?;
        match import_animator_controller(&sub_sm_path, &guids) {
            Err(AnimImportError::UnresolvedReference {
                asset,
                member,
                reference,
            }) => {
                assert_eq!(asset, "SubSm.controller");
                assert!(member.contains("m_ChildStateMachines"));
                assert!(reference.contains("110700001"));
            }
            other => {
                return Err(format!(
                    "expected UnresolvedReference for missing sub-state machine, got {other:?}"
                )
                .into())
            }
        }

        let missing_guid_yaml = "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!91 &9100000\nAnimatorController:\n  m_Name: MissingClip\n  m_AnimatorParameters: []\n  m_AnimatorLayers:\n  - m_Name: Base Layer\n    m_StateMachine: {fileID: 110700000}\n--- !u!1107 &110700000\nAnimatorStateMachine:\n  m_Name: Base Layer\n  m_ChildStates:\n  - {fileID: 110200000}\n  m_DefaultState: {fileID: 110200000}\n--- !u!1102 &110200000\nAnimatorState:\n  m_Name: Idle\n  m_Motion: {fileID: 7400000, guid: 70000000000000000000000000000099, type: 2}\n";
        let missing_path = dir.join("MissingClip.controller");
        std::fs::write(&missing_path, missing_guid_yaml)?;
        match import_animator_controller(&missing_path, &guids) {
            Err(AnimImportError::UnresolvedReference {
                asset,
                member,
                reference,
            }) => {
                assert_eq!(asset, "MissingClip.controller");
                assert!(member.contains("Idle"));
                assert!(reference.contains("70000000000000000000000000000099"));
            }
            other => return Err(format!("expected UnresolvedReference, got {other:?}").into()),
        }

        let _ = std::fs::remove_dir_all(&dir);
        let _ = ParameterValue::Float(0.0);
        let _ = TransitionSource::AnyState;
        Ok(())
    }
}
