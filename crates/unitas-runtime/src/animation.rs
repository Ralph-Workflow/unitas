use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use unitas_animation::curve::AssetReference;
use unitas_animation::humanoid::{HumanPoseHandler, HumanoidAvatar};
use unitas_animation::{
    AnimatedValue, AnimationClip, AnimationDiagnostic, AnimationError, AnimationEvent, Animator,
    AnimatorController, AnimatorCullingMode, AnimatorFrame, AnimatorStateInfo, AnimatorStepResult,
    AnimatorUpdateMode, CurveBindingTarget, SampledBinding, StateMachineCallback,
    StateMachineCallbackKind, TransformChannel, TransformProperty,
};
use unitas_core::{EntityId, SceneGraph, Transform, normalize_rotation};
use unitas_jobs::JobSystem;
use unitas_render::image::Image;

pub use crate::animation_ik::{
    AnimatorHookWorld, AnimatorIkPose, AnimatorRootMotion, AnimatorScriptHooks, AvatarIkGoal,
    AvatarIkHint, IkGoalPose, IkHintPose, LegacyAnimationComponent, LegacyAnimationSample,
    LegacyAnimationState, LegacyClipEntry, LegacyCullingType, LookAtIkConfig, LookAtIkResult,
    TwoBoneIkChain, TwoBoneIkResult, TwoBoneIkSkeletonChain, solve_look_at_ik, solve_two_bone_ik,
    string_to_hash,
};

use crate::animation_math::{blend_quaternion, blend_vector, rotation_delta, subtract_vectors};
use crate::runtime::runtime_render::load_texture_image;

/// Every animator update mode, used by the whole-world tick entry points.
const ALL_UPDATE_MODES: [AnimatorUpdateMode; 3] = [
    AnimatorUpdateMode::Normal,
    AnimatorUpdateMode::AnimatePhysics,
    AnimatorUpdateMode::UnscaledTime,
];

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AnimationRuntimeDiagnostic {
    Controller(AnimationDiagnostic),
    UnsupportedBinding {
        entity: EntityId,
        object_path: String,
        component: String,
        property: String,
    },
    UnresolvedChildPath {
        entity: EntityId,
        object_path: String,
    },
    UnresolvedObjectReference {
        entity: EntityId,
        object_path: String,
        component: String,
        property: String,
        guid: String,
        file_id: i64,
    },
    LegacyAnimation {
        entity: EntityId,
        message: String,
    },
}

impl std::fmt::Display for AnimationRuntimeDiagnostic {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Controller(diag) => write!(formatter, "{diag}"),
            Self::UnsupportedBinding {
                object_path,
                component,
                property,
                ..
            } => write!(
                formatter,
                "binding '{object_path}:{component}.{property}' is not yet applied in runtime"
            ),
            Self::UnresolvedChildPath { object_path, .. } => write!(
                formatter,
                "child object path '{object_path}' could not be resolved in scene graph"
            ),
            Self::UnresolvedObjectReference {
                entity,
                object_path,
                component,
                property,
                guid,
                file_id,
            } => write!(
                formatter,
                "{component}.{property} on entity {} (path '{object_path}') references sprite asset guid {guid} (fileID {file_id}) that could not be resolved",
                entity.as_u64()
            ),
            Self::LegacyAnimation { message, .. } => {
                write!(formatter, "legacy animation: {message}")
            }
        }
    }
}

pub fn is_sprite_renderer_sprite_binding(target: &CurveBindingTarget) -> bool {
    target.component == "SpriteRenderer"
        && matches!(target.property.as_str(), "m_Sprite" | "sprite")
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AppliedObjectReference {
    pub target: CurveBindingTarget,
    pub reference: AssetReference,
    pub changes: u32,
}

struct ParallelAnimatorOutput {
    animator: Animator,
    result: AnimatorStepResult,
    worker: std::thread::ThreadId,
}

type ParallelAnimatorSlot = Arc<Mutex<Option<ParallelAnimatorOutput>>>;
type ParallelAnimatorTask = (EntityId, Mutex<Option<Animator>>);

#[derive(Clone, Debug, PartialEq)]
pub struct EntityAnimatorEntry {
    pub controller_handle: u64,
    pub animator: Option<Animator>,
    pub transform: Transform,
    pub speed: f32,
    pub fired_events: Vec<AnimationEvent>,
    pub typed_diagnostics: Vec<AnimationRuntimeDiagnostic>,
    pub diagnostics: Vec<String>,
    pub(crate) update_mode: AnimatorUpdateMode,
    pub culling_mode: AnimatorCullingMode,
    pub visible: bool,
    pub enabled: bool,
    pub keep_state_on_disable: bool,
    pub callbacks: Vec<StateMachineCallback>,
    pub root_motion: AnimatorRootMotion,
    pub apply_root_motion: bool,
    pub queued_states: Vec<usize>,
    pub ik_pose: AnimatorIkPose,
    pub writes_transforms: bool,
    pub applied_object_references: Vec<AppliedObjectReference>,
    pub(crate) pending_property_bindings: Vec<SampledBinding>,
}

impl EntityAnimatorEntry {
    pub fn new(initial_transform: Transform) -> Self {
        Self {
            controller_handle: 0,
            animator: None,
            transform: initial_transform,
            speed: 1.0,
            fired_events: Vec::new(),
            typed_diagnostics: Vec::new(),
            diagnostics: Vec::new(),
            update_mode: AnimatorUpdateMode::Normal,
            culling_mode: AnimatorCullingMode::AlwaysAnimate,
            visible: true,
            enabled: true,
            keep_state_on_disable: false,
            callbacks: Vec::new(),
            root_motion: AnimatorRootMotion::default(),
            apply_root_motion: true,
            queued_states: Vec::new(),
            ik_pose: AnimatorIkPose::default(),
            writes_transforms: true,
            applied_object_references: Vec::new(),
            pending_property_bindings: Vec::new(),
        }
    }

    pub fn push_diagnostic(&mut self, diagnostic: AnimationRuntimeDiagnostic) {
        if !self.typed_diagnostics.contains(&diagnostic) {
            let text = diagnostic.to_string();
            self.typed_diagnostics.push(diagnostic);
            self.diagnostics.push(text);
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimatorEvaluation {
    pub entity: EntityId,
    pub callbacks: Vec<StateMachineCallback>,
    pub root_motion: AnimatorRootMotion,
    pub previous_transform: Transform,
}

/// A humanoid animator's muscle-space state: the avatar that maps the rig's
/// bones to the muscle space, the muscle clip, and the clock the clip runs on.
#[derive(Clone, Debug, PartialEq)]
pub struct HumanoidAnimation {
    pub handler: HumanPoseHandler,
    pub clip: AnimationClip,
    pub time: f32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AnimatorPhaseResult {
    pub child_bindings: Vec<(EntityId, Vec<SampledBinding>)>,
    pub evaluations: Vec<AnimatorEvaluation>,
}

#[derive(Clone, Debug, Default)]
pub struct AnimationWorld {
    controllers: BTreeMap<u64, AnimatorController>,
    next_controller_handle: u64,
    pub(crate) entries: BTreeMap<EntityId, EntityAnimatorEntry>,
    legacy: BTreeMap<EntityId, LegacyAnimationComponent>,
    animated: BTreeSet<EntityId>,
    humanoids: BTreeMap<EntityId, HumanoidAnimation>,
    pub(crate) pending_transform_writes: BTreeSet<EntityId>,
    sprite_assets: BTreeMap<String, PathBuf>,
    sprite_textures: BTreeMap<PathBuf, Arc<Image>>,
    resolved_sprites: BTreeMap<(EntityId, CurveBindingTarget), Option<Arc<Image>>>,
    /// The render light each animated entity drives, so a clip that animates a
    /// light writes into the light the scene already owns.
    light_handles: BTreeMap<EntityId, u64>,
    last_job_workers: usize,
}

impl AnimationWorld {
    pub fn new() -> Self {
        Self {
            controllers: BTreeMap::new(),
            next_controller_handle: 1,
            entries: BTreeMap::new(),
            legacy: BTreeMap::new(),
            animated: BTreeSet::new(),
            humanoids: BTreeMap::new(),
            pending_transform_writes: BTreeSet::new(),
            sprite_assets: BTreeMap::new(),
            sprite_textures: BTreeMap::new(),
            resolved_sprites: BTreeMap::new(),
            light_handles: BTreeMap::new(),
            last_job_workers: 0,
        }
    }

    pub fn register_sprite_asset(&mut self, guid: &str, path: &Path) {
        let lower = guid.trim().to_ascii_lowercase();
        self.sprite_assets.insert(lower, path.to_path_buf());
    }

    pub fn register_sprite_texture(&mut self, guid: &str, path: &Path, texture: Arc<Image>) {
        let lower = guid.trim().to_ascii_lowercase();
        self.sprite_assets.insert(lower, path.to_path_buf());
        self.sprite_textures.insert(path.to_path_buf(), texture);
    }

    pub fn has_sprite_assets(&self) -> bool {
        !self.sprite_assets.is_empty()
    }

    pub fn resolved_sprite(
        &self,
        entity: EntityId,
        target: &CurveBindingTarget,
    ) -> Option<Option<&Arc<Image>>> {
        self.resolved_sprites
            .get(&(entity, target.clone()))
            .map(Option::as_ref)
    }

    pub fn clear_sprite_assets(&mut self) {
        self.sprite_assets.clear();
        self.sprite_textures.clear();
        self.resolved_sprites.clear();
    }

    pub fn last_job_workers(&self) -> usize {
        self.last_job_workers
    }

    pub fn register_controller(&mut self, controller: AnimatorController) -> u64 {
        let handle = if self.next_controller_handle == 0 {
            1
        } else {
            self.next_controller_handle
        };
        self.next_controller_handle = handle.saturating_add(1);
        self.controllers.insert(handle, controller);
        handle
    }

    pub fn decode_and_register_controller(&mut self, bytes: &[u8]) -> Result<u64, AnimationError> {
        let controller = AnimatorController::decode_binary(bytes)?;
        Ok(self.register_controller(controller))
    }

    /// Registers the avatar and the muscle clip a humanoid animator runs.
    pub fn register_humanoid(
        &mut self,
        entity: EntityId,
        avatar: HumanoidAvatar,
        clip: AnimationClip,
    ) {
        self.humanoids.insert(
            entity,
            HumanoidAnimation {
                handler: HumanPoseHandler::new(avatar),
                clip,
                time: 0.0,
            },
        );
    }

    pub fn humanoid(&self, entity: EntityId) -> Option<&HumanoidAnimation> {
        self.humanoids.get(&entity)
    }

    pub fn humanoid_mut(&mut self, entity: EntityId) -> Option<&mut HumanoidAnimation> {
        self.humanoids.get_mut(&entity)
    }

    pub fn humanoid_entities(&self) -> Vec<EntityId> {
        self.humanoids.keys().copied().collect()
    }

    pub fn remove_controller(&mut self, controller_handle: u64) -> bool {
        self.controllers.remove(&controller_handle).is_some()
    }

    pub fn controller(&self, controller_handle: u64) -> Option<&AnimatorController> {
        self.controllers.get(&controller_handle)
    }

    pub fn ensure_animator(
        &mut self,
        entity: EntityId,
        initial_transform: Transform,
    ) -> &mut EntityAnimatorEntry {
        self.pending_transform_writes.insert(entity);
        self.entries
            .entry(entity)
            .or_insert_with(|| EntityAnimatorEntry::new(initial_transform))
    }

    pub fn remove_animator(&mut self, entity: EntityId) -> bool {
        self.animated.remove(&entity);
        self.pending_transform_writes.remove(&entity);
        self.resolved_sprites
            .retain(|(owner, _), _| *owner != entity);
        self.entries.remove(&entity).is_some()
    }

    pub fn entry(&self, entity: EntityId) -> Option<&EntityAnimatorEntry> {
        self.entries.get(&entity)
    }

    pub fn entry_mut(&mut self, entity: EntityId) -> Option<&mut EntityAnimatorEntry> {
        self.entries.get_mut(&entity)
    }
    pub fn applied_object_reference(
        &self,
        entity: EntityId,
        target: &CurveBindingTarget,
    ) -> Option<&AppliedObjectReference> {
        self.entries
            .get(&entity)?
            .applied_object_references
            .iter()
            .find(|applied| applied.target == *target)
    }

    pub fn applied_object_references(&self, entity: EntityId) -> &[AppliedObjectReference] {
        self.entries
            .get(&entity)
            .map(|entry| entry.applied_object_references.as_slice())
            .unwrap_or_default()
    }

    pub fn entities(&self) -> Vec<EntityId> {
        self.entries.keys().copied().collect()
    }

    pub(crate) fn take_pending_transform_writes(&mut self) -> Vec<EntityId> {
        std::mem::take(&mut self.pending_transform_writes)
            .into_iter()
            .collect()
    }

    pub(crate) fn queue_transform_write(&mut self, entity: EntityId) {
        self.pending_transform_writes.insert(entity);
    }

    pub fn set_controller(
        &mut self,
        entity: EntityId,
        controller_handle: u64,
    ) -> Result<Vec<SampledBinding>, String> {
        if controller_handle == 0 {
            let Some(entry) = self.entries.get_mut(&entity) else {
                return Err(format!("animator not found for entity {}", entity.as_u64()));
            };
            entry.controller_handle = 0;
            entry.animator = None;
            self.animated.remove(&entity);
            entry.fired_events.clear();
            entry.typed_diagnostics.clear();
            entry.diagnostics.clear();
            return Ok(Vec::new());
        }
        let Some(controller) = self.controllers.get(&controller_handle).cloned() else {
            return Err(format!("animator controller {controller_handle} not found"));
        };
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let mut animator = Animator::new(controller);
        animator.set_speed(entry.speed);
        animator.set_update_mode(entry.update_mode);
        animator.set_culling_mode(entry.culling_mode);
        animator.set_visible(entry.visible);
        let initial_diags: Vec<AnimationDiagnostic> = animator.diagnostics().to_vec();
        entry.controller_handle = controller_handle;
        entry.fired_events.clear();
        entry.typed_diagnostics.clear();
        entry.diagnostics.clear();
        for diag in initial_diags {
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
        }
        let defaults = animator.captured_defaults().to_vec();
        let mut transform = entry.transform.clone();
        let mut default_children =
            apply_bindings_to_transform(entity, entry, &mut transform, &defaults);
        let step_result = animator.step(0.0);
        for diag in step_result.diagnostics {
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
        }
        entry.fired_events.extend(step_result.fired_events);
        entry.callbacks = step_result.callbacks;
        entry.animator = Some(animator);
        self.animated.insert(entity);
        let child_bindings =
            apply_bindings_to_transform(entity, entry, &mut transform, &step_result.bindings);
        entry.transform = transform;
        self.pending_transform_writes.insert(entity);
        default_children.extend(child_bindings);
        self.resolve_entity_object_references(entity);
        Ok(default_children)
    }

    pub fn set_speed(&mut self, entity: EntityId, speed: f32) -> Result<(), String> {
        if !speed.is_finite() {
            return Err("animator speed must be finite".to_string());
        }
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.speed = speed;
        if let Some(animator) = &mut entry.animator {
            animator.set_speed(speed);
        }
        Ok(())
    }

    pub fn speed(&self, entity: EntityId) -> Option<f32> {
        let entry = self.entries.get(&entity)?;
        Some(entry.animator.as_ref().map_or(entry.speed, Animator::speed))
    }

    pub fn set_float(&mut self, entity: EntityId, name: &str, value: f32) -> Result<(), String> {
        if !value.is_finite() {
            return Err("float parameter value must be finite".to_string());
        }
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        if let Err(diag) = animator.set_float(name, value) {
            let msg = diag.to_string();
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
            return Err(msg);
        }
        Ok(())
    }

    pub fn get_float(&self, entity: EntityId, name: &str) -> Result<f32, String> {
        let Some(entry) = self.entries.get(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        animator
            .get_float(name)
            .ok_or_else(|| format!("float parameter '{name}' not found"))
    }

    pub fn set_int(&mut self, entity: EntityId, name: &str, value: i32) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        if let Err(diag) = animator.set_int(name, value) {
            let msg = diag.to_string();
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
            return Err(msg);
        }
        Ok(())
    }

    pub fn get_int(&self, entity: EntityId, name: &str) -> Result<i32, String> {
        let Some(entry) = self.entries.get(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        animator
            .get_int(name)
            .ok_or_else(|| format!("int parameter '{name}' not found"))
    }

    pub fn set_bool(&mut self, entity: EntityId, name: &str, value: bool) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        if let Err(diag) = animator.set_bool(name, value) {
            let msg = diag.to_string();
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
            return Err(msg);
        }
        Ok(())
    }

    pub fn get_bool(&self, entity: EntityId, name: &str) -> Result<bool, String> {
        let Some(entry) = self.entries.get(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        animator
            .get_bool(name)
            .ok_or_else(|| format!("bool parameter '{name}' not found"))
    }

    pub fn set_trigger(&mut self, entity: EntityId, name: &str) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        if let Err(diag) = animator.set_trigger(name) {
            let msg = diag.to_string();
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
            return Err(msg);
        }
        Ok(())
    }

    pub fn reset_trigger(&mut self, entity: EntityId, name: &str) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        if let Err(diag) = animator.reset_trigger(name) {
            let msg = diag.to_string();
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
            return Err(msg);
        }
        Ok(())
    }

    pub fn state_info(&self, entity: EntityId) -> Result<AnimatorStateInfo, String> {
        let Some(entry) = self.entries.get(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        Ok(animator.current_state_info())
    }

    pub fn transform(&self, entity: EntityId) -> Option<&Transform> {
        self.entries.get(&entity).map(|entry| &entry.transform)
    }

    pub fn set_transform(&mut self, entity: EntityId, transform: Transform) {
        if let Some(entry) = self.entries.get_mut(&entity) {
            entry.transform = transform;
        }
        self.pending_transform_writes.insert(entity);
    }

    pub fn fired_events(&self, entity: EntityId) -> Option<&[AnimationEvent]> {
        self.entries
            .get(&entity)
            .map(|entry| entry.fired_events.as_slice())
    }

    pub fn fired_event_count(&self, entity: EntityId) -> Option<usize> {
        self.entries
            .get(&entity)
            .map(|entry| entry.fired_events.len())
    }

    pub fn take_fired_events(&mut self, entity: EntityId) -> Vec<AnimationEvent> {
        self.entries
            .get_mut(&entity)
            .map_or_else(Vec::new, |entry| std::mem::take(&mut entry.fired_events))
    }

    pub fn diagnostics(&self, entity: EntityId) -> Option<&[String]> {
        self.entries
            .get(&entity)
            .map(|entry| entry.diagnostics.as_slice())
    }

    pub fn typed_diagnostics(&self, entity: EntityId) -> Option<&[AnimationRuntimeDiagnostic]> {
        self.entries
            .get(&entity)
            .map(|entry| entry.typed_diagnostics.as_slice())
    }

    pub fn diagnostic_count(&self, entity: EntityId) -> Option<usize> {
        self.entries
            .get(&entity)
            .map(|entry| entry.diagnostics.len())
    }

    pub fn record_diagnostic(&mut self, entity: EntityId, diagnostic: AnimationRuntimeDiagnostic) {
        if let Some(entry) = self.entries.get_mut(&entity) {
            entry.push_diagnostic(diagnostic);
        }
    }

    pub fn tick_frame(&mut self, frame: &AnimatorFrame) -> Vec<(EntityId, Vec<SampledBinding>)> {
        self.tick_frame_modes_inner(frame, &ALL_UPDATE_MODES)
            .child_bindings
    }

    /// Advances only the animators whose update mode is listed, using exactly `frame`.
    pub fn tick_frame_modes(
        &mut self,
        frame: &AnimatorFrame,
        modes: &[AnimatorUpdateMode],
    ) -> AnimatorPhaseResult {
        self.tick_frame_modes_inner(frame, modes)
    }

    fn tick_frame_modes_inner(
        &mut self,
        frame: &AnimatorFrame,
        modes: &[AnimatorUpdateMode],
    ) -> AnimatorPhaseResult {
        let mut all_child_bindings = Vec::new();
        let mut evaluations = Vec::new();
        let animated: Vec<EntityId> = self.animated.iter().copied().collect();
        let mut written = Vec::new();
        for entity in animated {
            let Some(entry) = self.entries.get_mut(&entity) else {
                continue;
            };
            if !entry.enabled {
                continue;
            }
            if !modes.contains(&entry.update_mode) {
                continue;
            }
            let Some(animator) = &mut entry.animator else {
                continue;
            };
            let step_result = animator.step_frame(frame);
            if Self::commit_animator_step(
                entity,
                entry,
                step_result,
                &mut all_child_bindings,
                &mut evaluations,
            ) {
                written.push(entity);
            }
        }
        for entity in written {
            self.pending_transform_writes.insert(entity);
        }
        self.last_job_workers = usize::from(!self.animated.is_empty());
        self.tick_legacy_in_modes(frame, modes, &mut all_child_bindings);
        self.resolve_all_object_references();
        AnimatorPhaseResult {
            child_bindings: all_child_bindings,
            evaluations,
        }
    }

    fn collect_parallel_tasks(
        &mut self,
        modes: &[AnimatorUpdateMode],
    ) -> (Vec<ParallelAnimatorTask>, Vec<ParallelAnimatorSlot>) {
        let animated: Vec<EntityId> = self.animated.iter().copied().collect();
        let mut tasks = Vec::with_capacity(animated.len());
        let mut slots: Vec<ParallelAnimatorSlot> = Vec::with_capacity(animated.len());
        for entity in animated {
            let Some(entry) = self.entries.get_mut(&entity) else {
                continue;
            };
            if !entry.enabled {
                continue;
            }
            if !modes.contains(&entry.update_mode) {
                continue;
            }
            let Some(animator) = entry.animator.take() else {
                continue;
            };
            tasks.push((entity, Mutex::new(Some(animator))));
            slots.push(Arc::new(Mutex::new(None)));
        }
        (tasks, slots)
    }

    pub fn tick_frame_parallel(
        &mut self,
        frame: &AnimatorFrame,
        jobs: &JobSystem,
    ) -> Vec<(EntityId, Vec<SampledBinding>)> {
        self.tick_frame_parallel_modes_inner(frame, jobs, &ALL_UPDATE_MODES)
            .child_bindings
    }

    pub fn tick_frame_parallel_modes(
        &mut self,
        frame: &AnimatorFrame,
        jobs: &JobSystem,
        modes: &[AnimatorUpdateMode],
    ) -> AnimatorPhaseResult {
        self.tick_frame_parallel_modes_inner(frame, jobs, modes)
    }

    fn tick_frame_parallel_modes_inner(
        &mut self,
        frame: &AnimatorFrame,
        jobs: &JobSystem,
        modes: &[AnimatorUpdateMode],
    ) -> AnimatorPhaseResult {
        let mut all_child_bindings = Vec::new();
        let mut evaluations = Vec::new();
        let (tasks, slots) = self.collect_parallel_tasks(modes);
        let task_count = tasks.len();
        if task_count == 0 {
            self.last_job_workers = 0;
            self.tick_legacy_in_modes(frame, modes, &mut all_child_bindings);
            self.resolve_all_object_references();
            return AnimatorPhaseResult {
                child_bindings: all_child_bindings,
                evaluations,
            };
        }
        let shared_tasks = Arc::new(tasks);
        let shared_slots = Arc::new(slots);
        Self::dispatch_parallel_animator_jobs(
            jobs,
            *frame,
            task_count,
            Arc::clone(&shared_tasks),
            Arc::clone(&shared_slots),
        );
        self.commit_parallel_animator_outputs(
            &shared_tasks,
            &shared_slots,
            &mut all_child_bindings,
            &mut evaluations,
        );
        self.tick_legacy_in_modes(frame, modes, &mut all_child_bindings);
        self.resolve_all_object_references();
        AnimatorPhaseResult {
            child_bindings: all_child_bindings,
            evaluations,
        }
    }

    fn dispatch_parallel_animator_jobs(
        jobs: &JobSystem,
        frame_copy: AnimatorFrame,
        task_count: usize,
        job_tasks: Arc<Vec<ParallelAnimatorTask>>,
        job_slots: Arc<Vec<ParallelAnimatorSlot>>,
    ) {
        let workers = jobs.active_workers().max(1);
        let batch_size = if workers <= 1 {
            i64::try_from(task_count).unwrap_or(1)
        } else {
            let target_batches = (workers * 4).min(task_count).max(workers);
            let raw = (task_count / target_batches).max(1);
            i64::try_from(raw).unwrap_or(1)
        };
        let length = i64::try_from(task_count).unwrap_or(0);
        let handle = jobs.schedule_parallel_for(
            length,
            batch_size,
            move |start, count| {
                let worker = std::thread::current().id();
                let start_idx = usize::try_from(start).unwrap_or(0);
                let count_idx = usize::try_from(count).unwrap_or(0);
                let end_idx = start_idx.saturating_add(count_idx).min(job_tasks.len());
                for idx in start_idx..end_idx {
                    let taken = job_tasks[idx]
                        .1
                        .lock()
                        .unwrap_or_else(std::sync::PoisonError::into_inner)
                        .take();
                    if let Some(mut animator) = taken {
                        let result = animator.step_frame(&frame_copy);
                        let mut slot = job_slots[idx]
                            .lock()
                            .unwrap_or_else(std::sync::PoisonError::into_inner);
                        *slot = Some(ParallelAnimatorOutput {
                            animator,
                            result,
                            worker,
                        });
                    }
                }
            },
            &[],
        );
        jobs.complete(handle);
    }

    fn commit_parallel_animator_outputs(
        &mut self,
        shared_tasks: &[ParallelAnimatorTask],
        shared_slots: &[ParallelAnimatorSlot],
        all_child_bindings: &mut Vec<(EntityId, Vec<SampledBinding>)>,
        evaluations: &mut Vec<AnimatorEvaluation>,
    ) {
        let mut written = Vec::new();
        let mut observed_threads = Vec::new();
        for (idx, (entity, _)) in shared_tasks.iter().enumerate() {
            let outcome = shared_slots[idx]
                .lock()
                .unwrap_or_else(std::sync::PoisonError::into_inner)
                .take();
            let Some(output) = outcome else {
                continue;
            };
            if !observed_threads.contains(&output.worker) {
                observed_threads.push(output.worker);
            }
            let Some(entry) = self.entries.get_mut(entity) else {
                continue;
            };
            entry.animator = Some(output.animator);
            if Self::commit_animator_step(
                *entity,
                entry,
                output.result,
                all_child_bindings,
                evaluations,
            ) {
                written.push(*entity);
            }
        }
        for entity in written {
            self.pending_transform_writes.insert(entity);
        }
        self.last_job_workers = observed_threads.len();
    }

    fn commit_animator_step(
        entity: EntityId,
        entry: &mut EntityAnimatorEntry,
        step_result: AnimatorStepResult,
        all_child_bindings: &mut Vec<(EntityId, Vec<SampledBinding>)>,
        evaluations: &mut Vec<AnimatorEvaluation>,
    ) -> bool {
        for diag in step_result.diagnostics {
            entry.push_diagnostic(AnimationRuntimeDiagnostic::Controller(diag));
        }
        entry.fired_events.extend(step_result.fired_events);
        let callbacks = step_result.callbacks.clone();
        entry.callbacks = step_result.callbacks;
        entry.writes_transforms = step_result.writes_transforms;
        let previous = entry.transform.clone();
        let mut sampled = entry.transform.clone();
        let child_bindings =
            apply_bindings_to_transform(entity, entry, &mut sampled, &step_result.bindings);
        let root_motion = AnimatorRootMotion {
            delta_position: subtract_vectors(sampled.translation, previous.translation),
            delta_rotation: rotation_delta(previous.rotation, sampled.rotation),
        };
        entry.root_motion = root_motion;
        let wrote = step_result.writes_transforms && entry.apply_root_motion;
        if wrote {
            entry.transform = sampled;
        }
        Self::apply_queued_state(entity, entry, &step_result.state_info);
        if !child_bindings.is_empty() {
            all_child_bindings.push((entity, child_bindings));
        }
        evaluations.push(AnimatorEvaluation {
            entity,
            callbacks,
            root_motion,
            previous_transform: previous,
        });
        wrote
    }

    fn apply_queued_state(
        entity: EntityId,
        entry: &mut EntityAnimatorEntry,
        state_info: &AnimatorStateInfo,
    ) {
        if entry.queued_states.is_empty()
            || state_info.is_in_transition
            || state_info.normalized_time < 1.0
        {
            return;
        }
        let next_state = entry.queued_states.remove(0);
        let queued_bindings = if let Some(animator) = &mut entry.animator {
            animator.play(next_state);
            animator.step(0.0).bindings
        } else {
            Vec::new()
        };
        if queued_bindings.is_empty() {
            return;
        }
        let mut transform = entry.transform.clone();
        let _ = apply_bindings_to_transform(entity, entry, &mut transform, &queued_bindings);
        if entry.apply_root_motion {
            entry.transform = transform;
        }
    }

    // Legacy components carry no update mode, so they only advance with the
    // Normal phase; ticking them in a second phase would advance them twice.
    fn tick_legacy_in_modes(
        &mut self,
        frame: &AnimatorFrame,
        modes: &[AnimatorUpdateMode],
        all_child_bindings: &mut Vec<(EntityId, Vec<SampledBinding>)>,
    ) {
        if modes.contains(&AnimatorUpdateMode::Normal) {
            self.tick_legacy(frame, all_child_bindings);
        }
    }

    fn tick_legacy(
        &mut self,
        frame: &AnimatorFrame,
        all_child_bindings: &mut Vec<(EntityId, Vec<SampledBinding>)>,
    ) {
        let entities: Vec<EntityId> = self.legacy.keys().copied().collect();
        for entity in entities {
            let Some(component) = self.legacy.get_mut(&entity) else {
                continue;
            };
            let sample = component.step(frame.scaled_delta);
            let Some(entry) = self.entries.get_mut(&entity) else {
                continue;
            };
            for message in &sample.errors {
                entry.push_diagnostic(AnimationRuntimeDiagnostic::LegacyAnimation {
                    entity,
                    message: message.clone(),
                });
            }
            if sample.bindings.is_empty() {
                continue;
            }
            entry.fired_events.extend(sample.fired_events);
            let previous = entry.transform.clone();
            let mut sampled = entry.transform.clone();
            let child_bindings =
                apply_bindings_to_transform(entity, entry, &mut sampled, &sample.bindings);
            let weight = component.weight();
            if weight < 1.0 {
                sampled.translation =
                    blend_vector(previous.translation, sampled.translation, weight);
                sampled.rotation = blend_quaternion(previous.rotation, sampled.rotation, weight);
                sampled.scale = blend_vector(previous.scale, sampled.scale, weight);
            }
            entry.transform = sampled;
            self.pending_transform_writes.insert(entity);
            if !child_bindings.is_empty() {
                all_child_bindings.push((entity, child_bindings));
            }
        }
    }

    pub fn set_update_mode(
        &mut self,
        entity: EntityId,
        mode: AnimatorUpdateMode,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.update_mode = mode;
        if let Some(animator) = &mut entry.animator {
            animator.set_update_mode(mode);
        }
        Ok(())
    }

    pub fn update_mode(&self, entity: EntityId) -> Option<AnimatorUpdateMode> {
        self.entries.get(&entity).map(|entry| entry.update_mode)
    }

    pub fn set_culling_mode(
        &mut self,
        entity: EntityId,
        mode: AnimatorCullingMode,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.culling_mode = mode;
        if let Some(animator) = &mut entry.animator {
            animator.set_culling_mode(mode);
        }
        Ok(())
    }

    pub fn culling_mode(&self, entity: EntityId) -> Option<AnimatorCullingMode> {
        self.entries.get(&entity).map(|entry| entry.culling_mode)
    }

    pub fn set_visible(&mut self, entity: EntityId, visible: bool) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.visible = visible;
        if let Some(animator) = &mut entry.animator {
            animator.set_visible(visible);
        }
        Ok(())
    }

    pub fn is_visible(&self, entity: EntityId) -> Option<bool> {
        self.entries.get(&entity).map(|entry| entry.visible)
    }

    pub fn set_keep_state_on_disable(
        &mut self,
        entity: EntityId,
        keep: bool,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.keep_state_on_disable = keep;
        Ok(())
    }

    pub fn keep_state_on_disable(&self, entity: EntityId) -> Option<bool> {
        self.entries
            .get(&entity)
            .map(|entry| entry.keep_state_on_disable)
    }

    pub fn disable_animator(&mut self, entity: EntityId) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        if !entry.enabled {
            return Ok(());
        }
        entry.enabled = false;
        if entry.keep_state_on_disable {
            return Ok(());
        }
        let (machine, defaults) = {
            let Some(animator) = &mut entry.animator else {
                return Ok(());
            };
            let machine = animator.controller().name.clone();
            animator.reset();
            (machine, animator.captured_defaults().to_vec())
        };
        entry.callbacks = vec![StateMachineCallback {
            kind: StateMachineCallbackKind::OnStateMachineExit,
            state_index: 0,
            state_name: String::new(),
            machine: Some(machine),
        }];
        let mut transform = entry.transform.clone();
        apply_bindings_to_transform(entity, entry, &mut transform, &defaults);
        entry.transform = transform;
        self.pending_transform_writes.insert(entity);
        self.resolve_entity_object_references(entity);
        Ok(())
    }

    pub fn enable_animator(&mut self, entity: EntityId) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.enabled = true;
        Ok(())
    }

    pub fn is_enabled(&self, entity: EntityId) -> Option<bool> {
        self.entries.get(&entity).map(|entry| entry.enabled)
    }

    pub fn callbacks(&self, entity: EntityId) -> Option<&[StateMachineCallback]> {
        self.entries
            .get(&entity)
            .map(|entry| entry.callbacks.as_slice())
    }

    pub fn root_motion(&self, entity: EntityId) -> Option<AnimatorRootMotion> {
        self.entries.get(&entity).map(|entry| entry.root_motion)
    }

    pub fn apply_root_motion(&self, entity: EntityId) -> Option<bool> {
        self.entries
            .get(&entity)
            .map(|entry| entry.apply_root_motion)
    }

    pub fn set_apply_root_motion(&mut self, entity: EntityId, apply: bool) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        entry.apply_root_motion = apply;
        Ok(())
    }

    fn resolve_state_index(animator: &Animator, name: &str) -> Result<usize, String> {
        let candidate = name.strip_prefix("Base Layer.").unwrap_or(name);
        animator
            .state_index_by_name(name)
            .or_else(|| animator.state_index_by_name(candidate))
            .ok_or_else(|| format!("state '{name}' not found"))
    }

    fn resolve_state_index_by_hash(animator: &Animator, hash: i32) -> Result<usize, String> {
        animator
            .controller()
            .states
            .iter()
            .position(|state| {
                string_to_hash(&state.name) == hash
                    || string_to_hash(&format!("Base Layer.{}", state.name)) == hash
            })
            .ok_or_else(|| format!("state hash {hash} not found"))
    }

    pub fn play_state(&mut self, entity: EntityId, name: &str) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        let index = Self::resolve_state_index(animator, name)?;
        crate::runtime::runtime_animation::apply_immediate_play(entity, entry, index);
        self.pending_transform_writes.insert(entity);
        Ok(())
    }

    pub fn play_state_hash(&mut self, entity: EntityId, hash: i32) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        let index = Self::resolve_state_index_by_hash(animator, hash)?;
        crate::runtime::runtime_animation::apply_immediate_play(entity, entry, index);
        self.pending_transform_writes.insert(entity);
        Ok(())
    }

    pub fn play_queued_state(&mut self, entity: EntityId, name: &str) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        let index = Self::resolve_state_index(animator, name)?;
        entry.queued_states.push(index);
        Ok(())
    }

    pub fn cross_fade_state(
        &mut self,
        entity: EntityId,
        name: &str,
        duration: f32,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        let index = Self::resolve_state_index(animator, name)?;
        entry.queued_states.clear();
        animator.cross_fade(index, duration);
        Ok(())
    }

    pub fn cross_fade_state_hash(
        &mut self,
        entity: EntityId,
        hash: i32,
        duration: f32,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let Some(animator) = &mut entry.animator else {
            return Err(format!(
                "animator on entity {} has no controller attached",
                entity.as_u64()
            ));
        };
        let index = Self::resolve_state_index_by_hash(animator, hash)?;
        entry.queued_states.clear();
        animator.cross_fade(index, duration);
        Ok(())
    }

    fn get_or_error(&mut self, entity: EntityId) -> Result<&mut EntityAnimatorEntry, String> {
        self.entries
            .get_mut(&entity)
            .ok_or_else(|| format!("animator not found for entity {}", entity.as_u64()))
    }

    pub fn set_ik_position(
        &mut self,
        entity: EntityId,
        goal: AvatarIkGoal,
        position: [f32; 3],
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_ik_goal_position(goal, position);
        Ok(())
    }

    pub fn ik_position(&self, entity: EntityId, goal: AvatarIkGoal) -> Option<[f32; 3]> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.ik_goal_position(goal))
    }

    pub fn set_ik_position_weight(
        &mut self,
        entity: EntityId,
        goal: AvatarIkGoal,
        weight: f32,
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_ik_goal_position_weight(goal, weight);
        Ok(())
    }

    pub fn ik_position_weight(&self, entity: EntityId, goal: AvatarIkGoal) -> Option<f32> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.ik_goal_position_weight(goal))
    }

    pub fn set_ik_rotation(
        &mut self,
        entity: EntityId,
        goal: AvatarIkGoal,
        rotation: [f32; 4],
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_ik_goal_rotation(goal, rotation);
        Ok(())
    }

    pub fn ik_rotation(&self, entity: EntityId, goal: AvatarIkGoal) -> Option<[f32; 4]> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.ik_goal_rotation(goal))
    }

    pub fn set_ik_rotation_weight(
        &mut self,
        entity: EntityId,
        goal: AvatarIkGoal,
        weight: f32,
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_ik_goal_rotation_weight(goal, weight);
        Ok(())
    }

    pub fn ik_rotation_weight(&self, entity: EntityId, goal: AvatarIkGoal) -> Option<f32> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.ik_goal_rotation_weight(goal))
    }

    pub fn set_ik_hint_position(
        &mut self,
        entity: EntityId,
        hint: AvatarIkHint,
        position: [f32; 3],
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_ik_hint_position(hint, position);
        Ok(())
    }

    pub fn ik_hint_position(&self, entity: EntityId, hint: AvatarIkHint) -> Option<[f32; 3]> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.ik_hint_position(hint))
    }

    pub fn set_ik_hint_position_weight(
        &mut self,
        entity: EntityId,
        hint: AvatarIkHint,
        weight: f32,
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_ik_hint_position_weight(hint, weight);
        Ok(())
    }

    pub fn ik_hint_position_weight(&self, entity: EntityId, hint: AvatarIkHint) -> Option<f32> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.ik_hint_position_weight(hint))
    }

    pub fn set_look_at_position(
        &mut self,
        entity: EntityId,
        position: [f32; 3],
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_look_at_position(position);
        Ok(())
    }

    pub fn look_at_position(&self, entity: EntityId) -> Option<[f32; 3]> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.look_at().map_or([0.0, 0.0, 1.0], |c| c.target))
    }

    pub fn set_look_at_weight(
        &mut self,
        entity: EntityId,
        weights: [f32; 5],
    ) -> Result<(), String> {
        self.get_or_error(entity)?
            .ik_pose
            .set_look_at_weight(weights[0], weights[1], weights[2], weights[3], weights[4]);
        Ok(())
    }

    pub fn look_at_weight(&self, entity: EntityId) -> Option<f32> {
        self.entries
            .get(&entity)
            .map(|e| e.ik_pose.look_at().map_or(0.0, |c| c.weight))
    }

    pub fn set_legacy_animation(&mut self, entity: EntityId, component: LegacyAnimationComponent) {
        self.legacy.insert(entity, component);
    }

    pub fn legacy_animation(&self, entity: EntityId) -> Option<&LegacyAnimationComponent> {
        self.legacy.get(&entity)
    }

    pub fn legacy_animation_mut(
        &mut self,
        entity: EntityId,
    ) -> Option<&mut LegacyAnimationComponent> {
        self.legacy.get_mut(&entity)
    }

    pub fn remove_legacy_animation(&mut self, entity: EntityId) -> bool {
        self.legacy.remove(&entity).is_some()
    }

    fn resolve_all_object_references(&mut self) {
        let entities: Vec<EntityId> = self.entries.keys().copied().collect();
        for entity in entities {
            self.resolve_entity_object_references(entity);
        }
    }

    fn resolve_entity_object_references(&mut self, entity: EntityId) {
        let Some(applied_list) = self
            .entries
            .get(&entity)
            .map(|entry| entry.applied_object_references.clone())
        else {
            return;
        };
        for applied in applied_list {
            if !is_sprite_renderer_sprite_binding(&applied.target) {
                continue;
            }
            if applied.reference.is_null() {
                self.resolved_sprites.insert((entity, applied.target), None);
                continue;
            }
            let guid = applied.reference.guid_hex();
            let path = self.sprite_assets.get(&guid).cloned();
            let texture = match path {
                Some(ref asset_path) => {
                    if let Some(cached) = self.sprite_textures.get(asset_path) {
                        Some(Arc::clone(cached))
                    } else if let Some(loaded) = load_texture_image(Some(asset_path)) {
                        let arc = Arc::new(loaded);
                        self.sprite_textures
                            .insert(asset_path.clone(), Arc::clone(&arc));
                        Some(arc)
                    } else {
                        None
                    }
                }
                None => None,
            };
            if let Some(tex) = texture {
                self.resolved_sprites
                    .insert((entity, applied.target), Some(tex));
            } else if (path.is_some() || !self.sprite_assets.is_empty())
                && let Some(entry) = self.entries.get_mut(&entity)
            {
                entry.push_diagnostic(AnimationRuntimeDiagnostic::UnresolvedObjectReference {
                    entity,
                    object_path: applied.target.object_path.clone(),
                    component: applied.target.component.clone(),
                    property: applied.target.property.clone(),
                    guid,
                    file_id: applied.reference.file_id,
                });
            } else {
                // Without a sprite asset source the binding is an intentional
                // empty sprite, not an unresolved reference.
                self.resolved_sprites.insert((entity, applied.target), None);
            }
        }
    }
}

pub(crate) fn apply_bindings_to_transform(
    entity: EntityId,
    entry: &mut EntityAnimatorEntry,
    transform: &mut Transform,
    bindings: &[SampledBinding],
) -> Vec<SampledBinding> {
    let mut child_bindings = Vec::new();
    for binding in bindings {
        if let AnimatedValue::ObjectReference(reference) = binding.value {
            apply_object_reference(entry, &binding.target, reference);
            continue;
        }
        if component_property(&binding.target, &binding.value).is_some() {
            match entry
                .pending_property_bindings
                .iter_mut()
                .find(|pending| pending.target == binding.target)
            {
                Some(pending) => *pending = binding.clone(),
                None => entry.pending_property_bindings.push(binding.clone()),
            }
            continue;
        }
        let Some((prop, ch)) = binding.target.parse_transform_property() else {
            entry.push_diagnostic(AnimationRuntimeDiagnostic::UnsupportedBinding {
                entity,
                object_path: binding.target.object_path.clone(),
                component: binding.target.component.clone(),
                property: binding.target.property.clone(),
            });
            continue;
        };
        if binding.target.object_path.is_empty() {
            apply_transform_property(transform, prop, ch, binding.value);
        } else {
            child_bindings.push(binding.clone());
        }
    }
    child_bindings
}

fn apply_object_reference(
    entry: &mut EntityAnimatorEntry,
    target: &CurveBindingTarget,
    reference: AssetReference,
) {
    if let Some(applied) = entry
        .applied_object_references
        .iter_mut()
        .find(|applied| applied.target == *target)
    {
        if applied.reference != reference {
            applied.reference = reference;
            applied.changes = applied.changes.saturating_add(1);
        }
        return;
    }
    entry
        .applied_object_references
        .push(AppliedObjectReference {
            target: target.clone(),
            reference,
            changes: 0,
        });
}

pub fn apply_transform_property(
    transform: &mut Transform,
    property: TransformProperty,
    channel: TransformChannel,
    value: AnimatedValue,
) {
    match (property, channel, value) {
        (TransformProperty::LocalPosition, TransformChannel::All, AnimatedValue::Vector3(v)) => {
            transform.translation = v;
        }
        (TransformProperty::LocalPosition, TransformChannel::X, AnimatedValue::Float(v)) => {
            transform.translation[0] = v;
        }
        (TransformProperty::LocalPosition, TransformChannel::Y, AnimatedValue::Float(v)) => {
            transform.translation[1] = v;
        }
        (TransformProperty::LocalPosition, TransformChannel::Z, AnimatedValue::Float(v)) => {
            transform.translation[2] = v;
        }
        (TransformProperty::LocalRotation, TransformChannel::All, AnimatedValue::Quaternion(q)) => {
            transform.rotation = normalize_rotation(q);
        }
        (TransformProperty::LocalRotation, TransformChannel::X, AnimatedValue::Float(v)) => {
            let mut q = transform.rotation;
            q[0] = v;
            transform.rotation = normalize_rotation(q);
        }
        (TransformProperty::LocalRotation, TransformChannel::Y, AnimatedValue::Float(v)) => {
            let mut q = transform.rotation;
            q[1] = v;
            transform.rotation = normalize_rotation(q);
        }
        (TransformProperty::LocalRotation, TransformChannel::Z, AnimatedValue::Float(v)) => {
            let mut q = transform.rotation;
            q[2] = v;
            transform.rotation = normalize_rotation(q);
        }
        (TransformProperty::LocalRotation, TransformChannel::W, AnimatedValue::Float(v)) => {
            let mut q = transform.rotation;
            q[3] = v;
            transform.rotation = normalize_rotation(q);
        }
        (TransformProperty::LocalScale, TransformChannel::All, AnimatedValue::Vector3(v)) => {
            transform.scale = v;
        }
        (TransformProperty::LocalScale, TransformChannel::X, AnimatedValue::Float(v)) => {
            transform.scale[0] = v;
        }
        (TransformProperty::LocalScale, TransformChannel::Y, AnimatedValue::Float(v)) => {
            transform.scale[1] = v;
        }
        (TransformProperty::LocalScale, TransformChannel::Z, AnimatedValue::Float(v)) => {
            transform.scale[2] = v;
        }
        _ => {}
    }
}

/// The component properties a runtime clip drives, and the value each takes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ComponentProperty {
    LightColor,
    LightIntensity,
    CameraFieldOfView,
    SpriteColor,
}

/// The component property a sampled binding drives, or `None` when the
/// runtime does not apply that component and property pair.
fn component_property(
    target: &CurveBindingTarget,
    value: &AnimatedValue,
) -> Option<ComponentProperty> {
    match (target.component.as_str(), target.property.as_str(), value) {
        ("Light", "m_Color", AnimatedValue::Color(_)) => Some(ComponentProperty::LightColor),
        ("Light", "m_Intensity", AnimatedValue::Float(_)) => {
            Some(ComponentProperty::LightIntensity)
        }
        ("Camera", "field of view", AnimatedValue::Float(_)) => {
            Some(ComponentProperty::CameraFieldOfView)
        }
        ("SpriteRenderer", "m_Color", AnimatedValue::Color(_)) => {
            Some(ComponentProperty::SpriteColor)
        }
        _ => None,
    }
}

impl AnimationWorld {
    /// Drains all sampled non-transform render property bindings queued during evaluation.
    pub fn take_pending_property_bindings(&mut self) -> Vec<(EntityId, Vec<SampledBinding>)> {
        let mut out = Vec::new();
        for (&entity, entry) in &mut self.entries {
            if !entry.pending_property_bindings.is_empty() {
                out.push((entity, std::mem::take(&mut entry.pending_property_bindings)));
            }
        }
        out
    }

    /// Binds the render light an animated entity drives, so a clip that
    /// animates `Light.m_Intensity` writes into the light the scene owns.
    pub(crate) fn bind_light(&mut self, entity: EntityId, handle: u64) {
        self.light_handles.insert(entity, handle);
    }

    /// The render light an animated entity drives.
    pub(crate) fn light_handle(&self, entity: EntityId) -> Option<u64> {
        self.light_handles.get(&entity).copied()
    }
}

impl crate::runtime::Runtime {
    /// Binds the render light an animator drives, so a clip that animates a
    /// light writes into that light.
    pub fn bind_animated_light(&mut self, entity: EntityId, handle: u64) {
        self.animation.bind_light(entity, handle);
    }

    /// Writes the sampled component property values into the runtime render state.
    pub fn apply_animation_property_bindings(&mut self) {
        let pending = self.animation.take_pending_property_bindings();
        for (entity, bindings) in pending {
            for binding in bindings {
                let Some(property) = component_property(&binding.target, &binding.value) else {
                    continue;
                };
                let Some(target) =
                    self.animation_property_target(entity, &binding.target.object_path)
                else {
                    self.animation.record_diagnostic(
                        entity,
                        AnimationRuntimeDiagnostic::UnresolvedChildPath {
                            entity,
                            object_path: binding.target.object_path.clone(),
                        },
                    );
                    continue;
                };
                match property {
                    ComponentProperty::LightColor => {
                        if let AnimatedValue::Color(rgba) = &binding.value {
                            self.set_animated_light(
                                target,
                                Some([rgba[0], rgba[1], rgba[2]]),
                                None,
                            );
                        }
                    }
                    ComponentProperty::LightIntensity => {
                        if let AnimatedValue::Float(intensity) = &binding.value {
                            self.set_animated_light(target, None, Some(*intensity));
                        }
                    }
                    ComponentProperty::CameraFieldOfView => {
                        if let AnimatedValue::Float(field_of_view) = &binding.value {
                            self.set_animated_camera_field_of_view(target, *field_of_view);
                        }
                    }
                    ComponentProperty::SpriteColor => {
                        if let AnimatedValue::Color(rgba) = &binding.value {
                            self.set_runtime_sprite_color(target, *rgba);
                        }
                    }
                }
            }
        }
    }

    /// The entity a sampled property binding drives: the animator's own
    /// entity, or the child the binding's object path names.
    fn animation_property_target(&self, entity: EntityId, object_path: &str) -> Option<EntityId> {
        if object_path.trim().is_empty() {
            return Some(entity);
        }
        for scene in &self.scenes {
            if !scene.graph.contains(entity) {
                continue;
            }
            return resolve_object_path(&scene.graph, entity, object_path);
        }
        None
    }

    /// Writes the sampled colour and intensity into the render light of an
    /// entity, keeping the values the clip does not animate.
    fn set_animated_light(
        &mut self,
        entity: EntityId,
        color: Option<[f32; 3]>,
        intensity: Option<f32>,
    ) {
        let Some(handle) = self.animation.light_handle(entity) else {
            return;
        };
        let (current_color, current_intensity, direction) = self.animated_light_state(entity);
        self.update_render_light(
            handle,
            direction,
            color.unwrap_or(current_color),
            intensity.unwrap_or(current_intensity),
        );
    }

    /// The colour, intensity and direction the render light of an entity
    /// draws with.
    fn animated_light_state(&self, entity: EntityId) -> ([f32; 3], f32, [f32; 3]) {
        for (light_entity, light) in self.lights_with_entities() {
            if light_entity == Some(entity) {
                return (
                    light.color,
                    light.intensity,
                    [light.direction.x, light.direction.y, light.direction.z],
                );
            }
        }
        let primary = self.directional_light();
        (
            primary.color,
            primary.intensity,
            [
                primary.direction.x,
                primary.direction.y,
                primary.direction.z,
            ],
        )
    }

    /// Writes the sampled field of view into the render camera of an entity.
    fn set_animated_camera_field_of_view(&mut self, entity: EntityId, field_of_view: f32) {
        let Some((handle, camera)) = self
            .ordered_scene_cameras()
            .into_iter()
            .find(|(_, camera)| camera.entity == Some(entity))
        else {
            return;
        };
        let mut params = camera.params;
        params.field_of_view = field_of_view;
        self.update_render_camera(handle, params);
    }
}

/// The entity a binding's object path names, the way the transform child
/// bindings resolve theirs.
fn resolve_object_path(graph: &SceneGraph, root: EntityId, object_path: &str) -> Option<EntityId> {
    let mut current = root;
    for segment in object_path.split('/') {
        let trimmed = segment.trim();
        if trimmed.is_empty() {
            continue;
        }
        let mut next = None;
        for child_id in graph.children(current) {
            if let Some(entity) = graph.entity(*child_id)
                && entity.name == trimmed
            {
                next = Some(*child_id);
                break;
            }
        }
        current = next?;
    }
    if current == root { None } else { Some(current) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use unitas_animation::{
        AnimationClip, AnimatorState, CurveBinding, FloatCurve, Keyframe, StateMotion, WrapMode,
    };

    const NORMAL: EntityId = EntityId::new(1);
    const PHYSICS: EntityId = EntityId::new(2);
    const UNSCALED: EntityId = EntityId::new(3);
    const LEGACY: EntityId = EntityId::new(4);

    fn move_clip() -> AnimationClip {
        let curve =
            || FloatCurve::new(vec![Keyframe::linear(0.0, 0.0), Keyframe::linear(1.0, 1.0)]);
        AnimationClip::new(
            "Move",
            1.0,
            60.0,
            WrapMode::Loop,
            vec![
                CurveBinding::float(
                    CurveBindingTarget::new("", "Transform", "localPosition.x"),
                    curve(),
                ),
                CurveBinding::float(
                    CurveBindingTarget::new("Child", "Transform", "localPosition.x"),
                    curve(),
                ),
            ],
            Vec::new(),
        )
    }

    fn fixture() -> AnimationWorld {
        let mut world = AnimationWorld::new();
        let controller = world.register_controller(AnimatorController::new(
            "Move",
            Vec::new(),
            vec![AnimatorState::new("Move", StateMotion::Clip(move_clip()))],
            0,
            Vec::new(),
        ));
        for (entity, mode) in [
            (NORMAL, AnimatorUpdateMode::Normal),
            (PHYSICS, AnimatorUpdateMode::AnimatePhysics),
            (UNSCALED, AnimatorUpdateMode::UnscaledTime),
        ] {
            world.ensure_animator(entity, Transform::default());
            assert!(world.set_update_mode(entity, mode).is_ok());
            assert!(world.set_controller(entity, controller).is_ok());
        }
        world
    }

    fn assert_normalized_time(world: &AnimationWorld, entity: EntityId, expected: f32) {
        assert!(
            matches!(world.state_info(entity), Ok(info) if (info.normalized_time - expected).abs() < 1e-5)
        );
    }

    fn assert_position_x(world: &AnimationWorld, entity: EntityId, expected: f32) {
        assert!(
            matches!(world.transform(entity), Some(transform) if (transform.translation[0] - expected).abs() < 1e-5)
        );
    }

    fn assert_idle(world: &AnimationWorld, entity: EntityId) {
        assert_normalized_time(world, entity, 0.0);
        assert_position_x(world, entity, 0.0);
    }

    #[test]
    fn normal_only_pass_advances_only_normal_animators() {
        let mut world = fixture();
        let frame = AnimatorFrame::new(0.25, 0.05, 0.05);
        world.tick_frame_modes(&frame, &[AnimatorUpdateMode::Normal]);

        assert_normalized_time(&world, NORMAL, 0.25);
        assert_position_x(&world, NORMAL, 0.25);
        assert_idle(&world, PHYSICS);
        assert_idle(&world, UNSCALED);
    }

    #[test]
    fn unscaled_only_pass_advances_by_unscaled_delta() {
        let mut world = fixture();
        let frame = AnimatorFrame::new(0.0, 0.25, 0.05);
        world.tick_frame_modes(&frame, &[AnimatorUpdateMode::UnscaledTime]);

        assert_normalized_time(&world, UNSCALED, 0.25);
        assert_position_x(&world, UNSCALED, 0.25);
        assert_idle(&world, NORMAL);
        assert_idle(&world, PHYSICS);
    }

    #[test]
    fn animate_physics_only_pass_advances_by_the_supplied_fixed_step() {
        let mut world = fixture();
        let frame = AnimatorFrame::new(0.05, 0.05, 0.05);
        world.tick_frame_modes(&frame, &[AnimatorUpdateMode::AnimatePhysics]);

        assert_normalized_time(&world, PHYSICS, 0.05);
        assert_position_x(&world, PHYSICS, 0.05);
        assert_idle(&world, NORMAL);
        assert_idle(&world, UNSCALED);
    }

    #[test]
    fn empty_mode_list_advances_nothing() {
        let mut world = fixture();
        let frame = AnimatorFrame::new(0.25, 0.25, 0.25);
        let bindings = world.tick_frame_modes(&frame, &[]);

        assert!(bindings.child_bindings.is_empty());
        for entity in [NORMAL, PHYSICS, UNSCALED] {
            assert_idle(&world, entity);
        }
    }

    #[test]
    fn legacy_components_only_advance_in_normal_mode() {
        let mut world = fixture();
        let mut component = LegacyAnimationComponent::new();
        component.add_clip("Move", move_clip(), true);
        assert!(component.play("Move").is_ok());
        world.ensure_animator(LEGACY, Transform::default());
        world.set_legacy_animation(LEGACY, component);

        let frame = AnimatorFrame::new(0.25, 0.05, 0.05);
        world.tick_frame_modes(&frame, &[AnimatorUpdateMode::UnscaledTime]);
        assert!(matches!(world.legacy_animation(LEGACY), Some(legacy) if legacy.time() == 0.0));

        world.tick_frame_modes(&frame, &[AnimatorUpdateMode::Normal]);
        assert!(
            matches!(world.legacy_animation(LEGACY), Some(legacy) if (legacy.time() - 0.25).abs() < 1e-5)
        );
    }

    #[test]
    fn parallel_mode_selection_keeps_whole_world_ordering() {
        let jobs = JobSystem::new(2);
        let mut world = fixture();
        let frame = AnimatorFrame::new(0.25, 0.25, 0.25);

        let whole_world = world.tick_frame_parallel(&frame, &jobs);
        let whole_world_ids: Vec<EntityId> =
            whole_world.iter().map(|(entity, _)| *entity).collect();
        assert_eq!(whole_world_ids, vec![NORMAL, PHYSICS, UNSCALED]);

        let selective = world.tick_frame_parallel_modes(
            &frame,
            &jobs,
            &[
                AnimatorUpdateMode::Normal,
                AnimatorUpdateMode::AnimatePhysics,
                AnimatorUpdateMode::UnscaledTime,
            ],
        );
        let selective_ids: Vec<EntityId> = selective
            .child_bindings
            .iter()
            .map(|(entity, _)| *entity)
            .collect();
        assert_eq!(selective_ids, whole_world_ids);

        let normal_only =
            world.tick_frame_parallel_modes(&frame, &jobs, &[AnimatorUpdateMode::Normal]);
        let normal_ids: Vec<EntityId> = normal_only
            .child_bindings
            .iter()
            .map(|(entity, _)| *entity)
            .collect();
        assert_eq!(normal_ids, vec![NORMAL]);
        assert_normalized_time(&world, PHYSICS, 0.5);
        assert_normalized_time(&world, UNSCALED, 0.5);
        assert_normalized_time(&world, NORMAL, 0.75);
    }
}
