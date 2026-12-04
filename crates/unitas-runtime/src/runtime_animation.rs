use std::collections::BTreeMap;
use std::path::PathBuf;
use std::sync::Arc;

use unitas_animation::humanoid::{
    HumanBoneMapping, HumanoidAvatar, HumanPose, MuscleChannel, apply_humanoid_layer_with_mask,
    sample_humanoid_clip,
};
use unitas_animation::{
    Animator, AnimatorController, AnimatorCullingMode, AnimatorFrame, AnimatorUpdateMode,
    AnimationClip, CurveBinding, CurveBindingTarget, FloatCurve, Keyframe, SampledBinding,
    WrapMode,
};
use unitas_asset::cooked_scene::{
    CookedAnimator, CookedController, CookedHumanoidAvatar, CookedHumanoidClip, CookedSpriteAsset,
};
use unitas_asset::model::fbx::humanoid_bone_for_name;
use unitas_asset::scene::AnimatorBinding;
use unitas_core::{EntityId, SceneGraph, Transform};

use super::Runtime;
use crate::animation::{
    AnimationRuntimeDiagnostic, AnimationWorld, AnimatorEvaluation, AnimatorIkPose,
    EntityAnimatorEntry, TwoBoneIkSkeletonChain, apply_bindings_to_transform,
    apply_transform_property,
};
use crate::runtime::AnimatorScriptCallbacks;

use crate::animation::AvatarIkGoal;
use unitas_animation::StateMachineCallbackKind;

impl Runtime {
    /// Register the animators of a cooked scene: the payload carries the
    /// controller bytes, so the runtime decodes them instead of resolving a
    /// controller asset by GUID.
    pub(crate) fn register_cooked_scene_animators(
        &mut self,
        bindings: &[AnimatorBinding],
        cooked: &[CookedAnimator],
        entity_base: u64,
        graph: &SceneGraph,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) -> Vec<EntityId> {
        self.register_animators(
            bindings,
            entity_base,
            graph,
            diagnostics,
            |runtime, entity, binding, out| {
                runtime.bind_cooked_animator_controller(entity, binding, cooked, out);
            },
        )
    }

    fn register_animators<F>(
        &mut self,
        bindings: &[AnimatorBinding],
        entity_base: u64,
        graph: &SceneGraph,
        diagnostics: &mut Vec<(EntityId, String)>,
        mut bind: F,
    ) -> Vec<EntityId>
    where
        F: FnMut(&mut Runtime, EntityId, &AnimatorBinding, &mut Vec<(EntityId, String)>),
    {
        let mut animator_entities = Vec::with_capacity(bindings.len());
        if bindings.is_empty() {
            return animator_entities;
        }
        for binding in bindings {
            let entity = EntityId::new(entity_base + binding.entity.as_u64());
            let transform = graph.transform(entity).cloned().unwrap_or_default();
            self.animation.ensure_animator(entity, transform);
            if let Some(mode) = animator_update_mode(binding.update_mode) {
                let _ = self.animation.set_update_mode(entity, mode);
            }
            if let Some(mode) = animator_culling_mode(binding.culling_mode) {
                let _ = self.animation.set_culling_mode(entity, mode);
            }
            if !binding.enabled {
                let _ = self.animation.disable_animator(entity);
            }
            animator_entities.push(entity);
        }
        for (entity, binding) in animator_entities.iter().zip(bindings.iter()) {
            bind(self, *entity, binding, diagnostics);
        }
        animator_entities
    }

    /// Bind the controller the payload baked for this animator.
    fn bind_cooked_animator_controller(
        &mut self,
        entity: EntityId,
        binding: &AnimatorBinding,
        cooked: &[CookedAnimator],
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        let Some(animator) = cooked
            .iter()
            .find(|animator| animator.entity == binding.entity.as_u64())
        else {
            diagnostics.push((
                entity,
                format!(
                    "Animator on entity {} names no baked controller",
                    entity.as_u64()
                ),
            ));
            return;
        };
        let (uanc, sprite_assets, humanoid) = match &animator.controller {
            CookedController::Baked { uanc, sprite_assets } => (uanc, sprite_assets, None),
            CookedController::Humanoid {
                uanc,
                sprite_assets,
                humanoid,
            } => (uanc, sprite_assets, Some(humanoid)),
            CookedController::Failed { diagnostic } => {
                diagnostics.push((entity, diagnostic.clone()));
                return;
            }
        };
        let controller = match AnimatorController::decode_binary(uanc) {
            Ok(controller) => controller,
            Err(error) => {
                diagnostics.push((
                    entity,
                    format!(
                        "Animator on entity {} could not decode its baked controller: {error}",
                        entity.as_u64()
                    ),
                ));
                return;
            }
        };
        self.register_baked_sprite_assets(sprite_assets);
        let handle = self.animation.register_controller(controller);
        if let Err(error) = self.animation.set_controller(entity, handle) {
            diagnostics.push((
                entity,
                format!(
                    "Animator on entity {} could not bind its controller: {error}",
                    entity.as_u64()
                ),
            ));
        }
        if let Some(humanoid) = humanoid {
            self.register_humanoid_animator(entity, humanoid, diagnostics);
        }
    }

    /// Registers the avatar and the muscle clip a humanoid animator runs.
    fn register_humanoid_animator(
        &mut self,
        entity: EntityId,
        humanoid: &unitas_asset::cooked_scene::CookedHumanoid,
        diagnostics: &mut Vec<(EntityId, String)>,
    ) {
        let avatar = humanoid_avatar(&humanoid.avatar);
        let clip = humanoid_muscle_clip(&humanoid.clip);
        let (Some(avatar), Some(clip)) = (avatar, clip) else {
            diagnostics.push((
                entity,
                format!(
                    "Animator on entity {} carries a humanoid record the muscle path cannot read",
                    entity.as_u64()
                ),
            ));
            return;
        };
        self.animation.register_humanoid(entity, avatar, clip);
    }

    /// Register the sprite textures the payload baked, under the path the
    /// animation world keys its sprite assets by.
    fn register_baked_sprite_assets(&mut self, assets: &[CookedSpriteAsset]) {
        for asset in assets {
            let Some(texture) = crate::runtime_cooked::image_from_blob(&asset.texture) else {
                continue;
            };
            let path = PathBuf::from(format!("cooked-sprite://{}.png", asset.guid));
            self.animation
                .register_sprite_texture(&asset.guid, &path, Arc::new(texture));
        }
    }

    pub fn ensure_animator(&mut self, entity: u64) -> EntityId {
        let id = if entity == 0 {
            let allocated = self.next_entity_base();
            self.dynamic_entity_floor = allocated + 1;
            EntityId::new(allocated)
        } else {
            if entity >= self.dynamic_entity_floor {
                self.dynamic_entity_floor = entity + 1;
            }
            EntityId::new(entity)
        };
        let mut initial_transform = Transform::default();
        let mut in_scene = false;
        for scene in &mut self.scenes {
            if let Some(transform) = scene.graph.transform(id) {
                initial_transform = transform.clone();
                if !scene.animators.contains(&id) {
                    scene.animators.push(id);
                }
                in_scene = true;
                break;
            }
        }
        if !in_scene && !self.persistent_animators.contains(&id) {
            self.persistent_animators.push(id);
        }
        if let Some(existing) = self.animation.transform(id).cloned() {
            initial_transform = existing;
        }
        self.animation.ensure_animator(id, initial_transform);
        id
    }

    pub fn remove_animator(&mut self, entity: EntityId) -> bool {
        for scene in &mut self.scenes {
            scene.animators.retain(|id| *id != entity);
        }
        self.persistent_animators.retain(|id| *id != entity);
        self.animation.remove_animator(entity)
    }

    pub fn set_animator_controller(
        &mut self,
        entity: EntityId,
        controller_handle: u64,
    ) -> Result<(), String> {
        let child_bindings = self.animation.set_controller(entity, controller_handle)?;
        self.write_back_animator_transform(entity);
        self.apply_child_animator_bindings(entity, &child_bindings);
        Ok(())
    }

    pub fn animation(&self) -> &AnimationWorld {
        &self.animation
    }

    pub fn animation_mut(&mut self) -> &mut AnimationWorld {
        &mut self.animation
    }

    /// The avatar a humanoid animator runs.
    pub fn humanoid_avatar(&self, entity: EntityId) -> Option<&HumanoidAvatar> {
        self.animation
            .humanoid(entity)
            .map(|humanoid| humanoid.handler.avatar())
    }

    /// The muscle pose a humanoid animator last sampled.
    pub fn humanoid_pose(&self, entity: EntityId) -> Option<HumanPose> {
        self.animation
            .humanoid(entity)
            .map(|humanoid| humanoid.handler.human_pose().clone())
    }

    /// Advances Normal and UnscaledTime animators at the regular animation
    /// point with the frame's real scaled and unscaled render deltas.
    pub(crate) fn step_regular_animation_with_hook<F>(
        &mut self,
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let frame = AnimatorFrame::new(
            scaled_delta as f32,
            delta_seconds as f32,
            self.fixed_timestep as f32,
        );
        self.step_animation_phase_with_hook(
            frame,
            &[AnimatorUpdateMode::Normal, AnimatorUpdateMode::UnscaledTime],
            hook,
        );
    }

    /// Advances AnimatePhysics animators exactly once per actual fixed
    /// iteration. One fixed execution: Unity's FixedUpdate reports
    /// Time.deltaTime == fixedDeltaTime, so the controller's step-counting
    /// branch sees exactly one fixed delta here.
    pub(crate) fn step_fixed_animation_with_hook<F>(&mut self, hook: &mut F)
    where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let fixed = self.fixed_timestep as f32;
        self.step_animation_phase_with_hook(
            AnimatorFrame::new(fixed, 0.0, fixed),
            &[AnimatorUpdateMode::AnimatePhysics],
            hook,
        );
    }

    /// Advances the update modes assigned to one PlayerLoop point. The render
    /// phase supplies real scaled and unscaled deltas; the fixed phase runs once
    /// per actual fixed iteration with the configured fixed timestep.
    pub(crate) fn step_animation_phase_with_hook<F>(
        &mut self,
        frame: AnimatorFrame,
        modes: &[AnimatorUpdateMode],
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        self.step_animators_with_hook(frame, modes, hook);
    }

    pub(crate) fn step_animators_with_hook<F>(
        &mut self,
        frame: AnimatorFrame,
        modes: &[AnimatorUpdateMode],
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        for scene in &self.scenes {
            for entity in &scene.animators {
                if let Some(graph_transform) = scene.graph.transform(*entity)
                    && let Some(entry) = self.animation.entry_mut(*entity)
                {
                    entry.transform.parent = graph_transform.parent;
                    entry.transform.children = graph_transform.children.clone();
                }
            }
        }
        let phase = self
            .animation
            .tick_frame_parallel_modes(&frame, &self.job_system, modes);
        for entity in self.animation.take_pending_transform_writes() {
            if !self.write_back_animator_transform(entity) {
                self.animation.queue_transform_write(entity);
            }
        }
        for (entity, child_bindings) in phase.child_bindings {
            self.animator_child_bindings
                .insert(entity, child_bindings.clone());
            self.apply_child_animator_bindings(entity, &child_bindings);
        }
        self.evaluate_humanoids(&frame, modes);
        if self.animator_script_callbacks.is_some() {
            self.dispatch_animator_script_events(phase.evaluations, hook);
        }
    }

    /// Evaluates the muscle clips of the humanoid animators and writes the
    /// sampled pose to the rig's bones, the same transform bindings the
    /// generic path writes.
    fn evaluate_humanoids(&mut self, frame: &AnimatorFrame, modes: &[AnimatorUpdateMode]) {
        let mask = unitas_animation::avatar_mask::AvatarMask::new("Humanoid");
        for entity in self.animation.humanoid_entities() {
            let Some(mode) = self
                .animation
                .entry(entity)
                .map(|entry| entry.update_mode)
            else {
                continue;
            };
            if !modes.contains(&mode) {
                continue;
            }
            let delta = match mode {
                AnimatorUpdateMode::Normal => frame.scaled_delta,
                AnimatorUpdateMode::UnscaledTime => frame.unscaled_delta,
                AnimatorUpdateMode::AnimatePhysics => frame.fixed_delta,
            };
            let weight = self
                .animation
                .entry(entity)
                .and_then(|entry| entry.animator.as_ref())
                .map(|animator| animator.current_state_info().weight)
                .unwrap_or(1.0);
            let Some(humanoid) = self.animation.humanoid_mut(entity) else {
                continue;
            };
            humanoid.time = advance_humanoid_time(humanoid.time, delta, &humanoid.clip);
            let overlay = sample_humanoid_clip(&humanoid.clip, humanoid.time);
            let base = humanoid.handler.human_pose().clone();
            let pose = apply_humanoid_layer_with_mask(
                humanoid.handler.avatar(),
                &base,
                &overlay,
                weight,
                &mask,
                &[],
            );
            humanoid.handler.set_human_pose(&pose);
            let bindings = humanoid.handler.to_sampled_bindings();
            self.write_humanoid_bindings(entity, &bindings);
        }
    }

    /// Writes the sampled pose to the animator's own transform and to the
    /// rig's bones, the way the generic path writes its sampled bindings.
    fn write_humanoid_bindings(&mut self, entity: EntityId, bindings: &[SampledBinding]) {
        let Some(entry) = self.animation.entry_mut(entity) else {
            return;
        };
        let mut sampled = entry.transform.clone();
        let child_bindings = apply_bindings_to_transform(entity, entry, &mut sampled, bindings);
        entry.transform = sampled;
        self.apply_child_animator_bindings(entity, &child_bindings);
        self.write_back_animator_transform(entity);
    }

    fn dispatch_animator_script_events<F>(
        &mut self,
        evaluations: Vec<AnimatorEvaluation>,
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let Some(callbacks) = self.animator_script_callbacks else {
            return;
        };
        for evaluation in evaluations {
            let entity = evaluation.entity;
            let Some(entry) = self.animation.entry(entity) else {
                continue;
            };
            if !entry.enabled {
                continue;
            }
            let ik_pass_layers = entry
                .animator
                .as_ref()
                .map(Animator::ik_pass_layers)
                .unwrap_or_default();
            let apply_root_motion = entry.apply_root_motion;
            self.dispatch_animator_state_events(entity, callbacks, &evaluation, hook);
            if !ik_pass_layers.is_empty() {
                self.run_animator_ik_pass(entity, &ik_pass_layers, callbacks, hook);
            }
            if apply_root_motion {
                self.dispatch_animator_move(entity, callbacks, &evaluation, hook);
            }
        }
    }

    fn dispatch_animator_state_events<F>(
        &mut self,
        entity: EntityId,
        callbacks: AnimatorScriptCallbacks,
        evaluation: &AnimatorEvaluation,
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let handle = entity.as_u64();
        for callback in &evaluation.callbacks {
            let kind = match callback.kind {
                StateMachineCallbackKind::OnStateEnter => 0u32,
                StateMachineCallbackKind::OnStateUpdate => 1,
                StateMachineCallbackKind::OnStateExit => 2,
                StateMachineCallbackKind::OnStateMachineEnter => 5,
                StateMachineCallbackKind::OnStateMachineExit => 6,
                StateMachineCallbackKind::OnStateMove | StateMachineCallbackKind::OnStateIK => {
                    continue;
                }
            };
            let state_bytes = callback.state_name.as_bytes();
            let machine = callback.machine.clone();
            let (machine_bytes, machine_ptr) = match machine.as_deref() {
                Some(text) => {
                    let bytes = text.as_bytes();
                    let ptr = if bytes.is_empty() {
                        std::ptr::null()
                    } else {
                        bytes.as_ptr()
                    };
                    (bytes.len() as u32, ptr)
                }
                None => (0u32, std::ptr::null()),
            };
            let state_index = callback.state_index as u32;
            self.invoke_animator_script_hook(hook, move || {
                let state_ptr = if state_bytes.is_empty() {
                    std::ptr::null()
                } else {
                    state_bytes.as_ptr()
                };
                (callbacks.state_event)(
                    0,
                    handle,
                    kind,
                    state_index,
                    state_ptr,
                    state_bytes.len() as u32,
                    machine_ptr,
                    machine_bytes,
                );
            });
        }
    }

    fn dispatch_animator_move<F>(
        &mut self,
        entity: EntityId,
        callbacks: AnimatorScriptCallbacks,
        evaluation: &AnimatorEvaluation,
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let handle = entity.as_u64();
        let delta_pos = evaluation.root_motion.delta_position;
        let delta_rot = evaluation.root_motion.delta_rotation;
        let mut consumed = false;
        self.invoke_animator_script_hook(hook, || {
            let pos = [delta_pos[0], delta_pos[1], delta_pos[2]];
            let rot = [delta_rot[0], delta_rot[1], delta_rot[2], delta_rot[3]];
            consumed = (callbacks.animator_move)(0, handle, pos.as_ptr(), rot.as_ptr()) != 0;
        });
        if consumed && let Some(entry) = self.animation.entry_mut(entity) {
            entry.transform = evaluation.previous_transform.clone();
        }
    }

    fn invoke_animator_script_hook<F>(&mut self, hook: &mut F, body: impl FnOnce())
    where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let mut run = Some(body);
        hook(self, &mut || {
            if let Some(body) = run.take() {
                body();
            }
        });
    }

    fn run_animator_ik_pass<F>(
        &mut self,
        entity: EntityId,
        layers: &[u32],
        callbacks: AnimatorScriptCallbacks,
        hook: &mut F,
    ) where
        F: FnMut(&mut Runtime, &mut dyn FnMut()),
    {
        let chain_map: BTreeMap<AvatarIkGoal, TwoBoneIkSkeletonChain> = self
            .skeleton_ik_chains
            .iter()
            .filter(|((chain_entity, _), _)| *chain_entity == entity)
            .map(|((_, goal), chain)| (*goal, chain.clone()))
            .collect();
        for layer_index in layers {
            self.invoke_animator_script_hook(hook, || {
                (callbacks.animator_ik)(0, entity.as_u64(), *layer_index);
            });
            if chain_map.is_empty() {
                continue;
            }
            let Some(pose) = self.take_animator_ik_pose(entity) else {
                continue;
            };
            let bindings = self
                .animator_child_bindings
                .get(&entity)
                .cloned()
                .unwrap_or_default();
            let entity_bindings = [(entity, bindings)];
            let (solved, ik_bindings) =
                self.animation
                    .solve_production_ik(entity, pose, &chain_map, &entity_bindings);
            if let Some(entry) = self.animation.entry_mut(entity) {
                entry.ik_pose = solved;
            }
            if !ik_bindings.is_empty() {
                self.apply_child_animator_bindings(entity, &ik_bindings);
            }
        }
    }

    pub fn set_skeleton_ik_chain(
        &mut self,
        entity: EntityId,
        goal: AvatarIkGoal,
        chain: TwoBoneIkSkeletonChain,
    ) {
        self.skeleton_ik_chains.insert((entity, goal), chain);
    }

    fn take_animator_ik_pose(&mut self, entity: EntityId) -> Option<AnimatorIkPose> {
        let entry = self.animation.entry_mut(entity)?;
        let pose = std::mem::take(&mut entry.ik_pose);
        Some(pose)
    }

    pub(crate) fn write_back_animator_transform(&mut self, entity: EntityId) -> bool {
        let Some(anim_transform) = self.animation.transform(entity) else {
            return true;
        };
        for scene in &mut self.scenes {
            if let Some(graph_transform) = scene.graph.transform_mut(entity) {
                graph_transform.translation = anim_transform.translation;
                graph_transform.rotation = anim_transform.rotation;
                graph_transform.scale = anim_transform.scale;
                return true;
            }
        }
        false
    }

    pub(crate) fn flush_timeline_transform_writes(&mut self) {
        for entity in self.animation.take_pending_transform_writes() {
            if !self.write_back_animator_transform(entity) {
                self.animation.queue_transform_write(entity);
            }
        }
    }

    pub(crate) fn apply_child_animator_bindings(
        &mut self,
        entity: EntityId,
        child_bindings: &[SampledBinding],
    ) {
        for binding in child_bindings {
            let Some((prop, ch)) = binding.target.parse_transform_property() else {
                continue;
            };
            let mut applied = false;
            for scene in &mut self.scenes {
                if !scene.graph.contains(entity) {
                    continue;
                }
                if let Some(child_id) =
                    resolve_child_path_in_graph(&scene.graph, entity, &binding.target.object_path)
                    && let Some(child_transform) = scene.graph.transform_mut(child_id)
                {
                    apply_transform_property(child_transform, prop, ch, binding.value);
                    applied = true;
                }
                break;
            }
            if !applied {
                self.animation.record_diagnostic(
                    entity,
                    AnimationRuntimeDiagnostic::UnresolvedChildPath {
                        entity,
                        object_path: binding.target.object_path.clone(),
                    },
                );
            }
        }
    }
}

/// The avatar a cooked record maps the rig's bones with.
fn humanoid_avatar(cooked: &CookedHumanoidAvatar) -> Option<HumanoidAvatar> {
    let mut avatar = HumanoidAvatar::new(cooked.name.clone());
    for cooked_bone in &cooked.bones {
        let Some(bone) = humanoid_bone_for_name(&cooked_bone.bone) else {
            continue;
        };
        avatar = avatar.with_bone(
            HumanBoneMapping::new(bone, cooked_bone.transform_path.clone())
                .with_bind_translation(cooked_bone.bind_translation)
                .with_bind_rotation(cooked_bone.bind_rotation),
        );
    }
    Some(avatar)
}

/// The muscle clip a cooked record carries, in the muscle space the runtime
/// samples.
fn humanoid_muscle_clip(cooked: &CookedHumanoidClip) -> Option<AnimationClip> {
    let mut bindings = Vec::with_capacity(cooked.curves.len());
    for curve in &cooked.curves {
        let Some(channel) = MuscleChannel::from_property_name(&curve.channel) else {
            continue;
        };
        let keys = curve
            .keyframes
            .iter()
            .map(|key| Keyframe::new(key[0], key[1], 0.0, 0.0))
            .collect();
        bindings.push(CurveBinding::float(
            CurveBindingTarget::new("", "Transform", format!("muscle.{}", channel.name())),
            FloatCurve::new(keys),
        ));
    }
    if bindings.is_empty() {
        return None;
    }
    Some(AnimationClip::new(
        cooked.name.clone(),
        cooked.duration,
        cooked.sample_rate,
        wrap_mode_from_code(cooked.wrap_mode),
        bindings,
        Vec::new(),
    ))
}

fn wrap_mode_from_code(code: u8) -> WrapMode {
    match code {
        1 => WrapMode::Loop,
        2 => WrapMode::PingPong,
        3 => WrapMode::ClampForever,
        _ => WrapMode::Once,
    }
}

/// The clock a muscle clip runs on, wrapped the way the clip wraps.
fn advance_humanoid_time(time: f32, delta: f32, clip: &AnimationClip) -> f32 {
    if !delta.is_finite() {
        return time;
    }
    let duration = clip.effective_duration();
    if duration <= 0.0 {
        return 0.0;
    }
    let advanced = time + delta;
    match clip.wrap_mode {
        WrapMode::Loop => advanced.rem_euclid(duration),
        WrapMode::PingPong => {
            let period = duration * 2.0;
            let phase = advanced.rem_euclid(period);
            if phase > duration {
                period - phase
            } else {
                phase
            }
        }
        WrapMode::Once | WrapMode::ClampForever => advanced.min(duration),
    }
}

fn animator_update_mode(value: i32) -> Option<AnimatorUpdateMode> {
    match value {
        0 => Some(AnimatorUpdateMode::Normal),
        1 => Some(AnimatorUpdateMode::AnimatePhysics),
        2 => Some(AnimatorUpdateMode::UnscaledTime),
        _ => None,
    }
}

fn animator_culling_mode(value: i32) -> Option<AnimatorCullingMode> {
    match value {
        0 => Some(AnimatorCullingMode::AlwaysAnimate),
        1 => Some(AnimatorCullingMode::CullUpdateTransforms),
        2 => Some(AnimatorCullingMode::CullCompletely),
        _ => None,
    }
}

fn resolve_child_path_in_graph(
    graph: &SceneGraph,
    root: EntityId,
    object_path: &str,
) -> Option<EntityId> {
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

pub(crate) fn apply_immediate_play(
    entity: EntityId,
    entry: &mut EntityAnimatorEntry,
    index: usize,
) {
    entry.queued_states.clear();
    let bindings = if let Some(animator) = &mut entry.animator {
        animator.play(index);
        animator.step(0.0).bindings
    } else {
        Vec::new()
    };
    if !bindings.is_empty() {
        let mut transform = entry.transform.clone();
        let _ = apply_bindings_to_transform(entity, entry, &mut transform, &bindings);
        if entry.apply_root_motion {
            entry.transform = transform;
        }
    }
}

fn apply_immediate_play_on_layer(
    entity: EntityId,
    entry: &mut EntityAnimatorEntry,
    index: usize,
    layer: usize,
    normalized_time: f32,
) {
    entry.queued_states.clear();
    let bindings = if let Some(animator) = &mut entry.animator {
        animator.play_on_layer(index, layer, normalized_time_offset(normalized_time));
        animator.step(0.0).bindings
    } else {
        Vec::new()
    };
    if !bindings.is_empty() {
        let mut transform = entry.transform.clone();
        let _ = apply_bindings_to_transform(entity, entry, &mut transform, &bindings);
        if entry.apply_root_motion {
            entry.transform = transform;
        }
    }
}

// Resolves a state name to a controller layer (Unity layer index, 0 = base
// layer) and a state index inside that layer. A negative layer resolves
// the layer from the "<layer>.<state>" name prefix.
fn resolve_layer_state(
    animator: &Animator,
    name: &str,
    layer: i32,
) -> Result<(usize, usize), String> {
    let controller = animator.controller();
    let (layer_index, candidate) = if layer >= 0 {
        (layer as usize, name.to_string())
    } else {
        match name.split_once('.') {
            Some((prefix, rest)) => match controller.layers.iter().position(|l| l.name == prefix) {
                Some(index) => (index + 1, rest.to_string()),
                None => (0, name.to_string()),
            },
            None => (0, name.to_string()),
        }
    };
    let states = if layer_index == 0 {
        &controller.states
    } else {
        let layer = controller
            .layers
            .get(layer_index - 1)
            .ok_or_else(|| format!("animator layer {layer_index} not found"))?;
        let prefix = format!("{}.", layer.name);
        let candidate = candidate.strip_prefix(&prefix).unwrap_or(&candidate);
        let index = layer
            .states
            .iter()
            .position(|state| state.name == candidate)
            .ok_or_else(|| format!("state '{name}' not found"))?;
        return Ok((layer_index, index));
    };
    let candidate = candidate
        .strip_prefix("Base Layer.")
        .unwrap_or(&candidate)
        .to_string();
    let index = states
        .iter()
        .position(|state| state.name == candidate)
        .ok_or_else(|| format!("state '{name}' not found"))?;
    Ok((layer_index, index))
}

impl AnimationWorld {
    /// Plays a state on `layer` (Unity layer index, 0 = base layer) starting
    /// at `normalized_time`, a fraction of the state length. A negative layer
    /// resolves the layer from the state name and a negative normalized time
    /// starts the state at its beginning.
    pub fn play_state_on_layer(
        &mut self,
        entity: EntityId,
        name: &str,
        layer: i32,
        normalized_time: f32,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let (layer_index, index) = {
            let Some(animator) = &entry.animator else {
                return Err(format!(
                    "animator on entity {} has no controller attached",
                    entity.as_u64()
                ));
            };
            resolve_layer_state(animator, name, layer)?
        };
        apply_immediate_play_on_layer(entity, entry, index, layer_index, normalized_time);
        self.pending_transform_writes.insert(entity);
        Ok(())
    }

    /// Cross-fades to a state on `layer` (Unity layer index, 0 = base layer)
    /// starting the destination at `normalized_time`, a fraction of the state
    /// length.
    pub fn cross_fade_state_on_layer(
        &mut self,
        entity: EntityId,
        name: &str,
        duration: f32,
        layer: i32,
        normalized_time: f32,
    ) -> Result<(), String> {
        let Some(entry) = self.entries.get_mut(&entity) else {
            return Err(format!("animator not found for entity {}", entity.as_u64()));
        };
        let (layer_index, index) = {
            let Some(animator) = &entry.animator else {
                return Err(format!(
                    "animator on entity {} has no controller attached",
                    entity.as_u64()
                ));
            };
            resolve_layer_state(animator, name, layer)?
        };
        entry.queued_states.clear();
        if let Some(animator) = &mut entry.animator {
            animator.cross_fade_on_layer(
                index,
                layer_index,
                duration,
                normalized_time_offset(normalized_time),
            );
        }
        Ok(())
    }
}

// A normalized time the caller did not ask for is negative; a state then
// starts at its beginning.
fn normalized_time_offset(normalized_time: f32) -> Option<f32> {
    if normalized_time.is_finite() && normalized_time >= 0.0 {
        Some(normalized_time)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error;
    use std::sync::Mutex;

    use unitas_animation::{
        AnimationClip, AnimatorController, AnimatorState, CurveBinding, CurveBindingTarget,
        FloatCurve, Keyframe, StateMotion, WrapMode,
    };

    use super::*;
    use crate::runtime::AnimatorScriptCallbacks;

    const FIXED_TIMESTEP: f64 = 0.1;

    static RUN_LOCK: Mutex<()> = Mutex::new(());
    static STATE_EVENTS: Mutex<Vec<u64>> = Mutex::new(Vec::new());
    static MOVE_CALLS: Mutex<Vec<u64>> = Mutex::new(Vec::new());

    extern "C" fn record_state_event(
        _handle: u64,
        entity: u64,
        _kind: u32,
        _layer_index: u32,
        _state_name: *const u8,
        _state_name_len: u32,
        _machine_name: *const u8,
        _machine_name_len: u32,
    ) {
        STATE_EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(entity);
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
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .push(entity);
        0
    }

    fn move_controller() -> AnimatorController {
        let curve =
            || FloatCurve::new(vec![Keyframe::linear(0.0, 0.0), Keyframe::linear(1.0, 1.0)]);
        let clip = AnimationClip::new(
            "Move",
            1.0,
            60.0,
            WrapMode::Loop,
            vec![CurveBinding::float(
                CurveBindingTarget::new("", "Transform", "localPosition.x"),
                curve(),
            )],
            Vec::new(),
        );
        AnimatorController::new(
            "Move",
            Vec::new(),
            vec![AnimatorState::new("Move", StateMotion::Clip(clip))],
            0,
            Vec::new(),
        )
    }

    fn lock_run() -> std::sync::MutexGuard<'static, ()> {
        RUN_LOCK
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn scripted_runtime(mode: AnimatorUpdateMode) -> Result<(Runtime, EntityId), Box<dyn Error>> {
        let mut runtime = Runtime::new()?;
        let entity = runtime.ensure_animator(0);
        let controller = runtime
            .animation_mut()
            .register_controller(move_controller());
        runtime.set_animator_controller(entity, controller)?;
        runtime.animation_mut().set_update_mode(entity, mode)?;
        runtime.set_animator_script_callbacks(AnimatorScriptCallbacks {
            state_event: record_state_event,
            animator_ik: record_animator_ik,
            animator_move: record_animator_move,
        });
        Ok((runtime, entity))
    }

    fn reset_recorders() {
        STATE_EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
        MOVE_CALLS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .clear();
    }

    fn state_events(entity: EntityId) -> Vec<u64> {
        STATE_EVENTS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .copied()
            .filter(|recorded| *recorded == entity.as_u64())
            .collect()
    }

    fn move_calls(entity: EntityId) -> Vec<u64> {
        MOVE_CALLS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
            .iter()
            .copied()
            .filter(|recorded| *recorded == entity.as_u64())
            .collect()
    }

    fn root_motion_delta_x(runtime: &Runtime, entity: EntityId) -> Option<f32> {
        runtime
            .animation()
            .root_motion(entity)
            .map(|motion| motion.delta_position[0])
    }

    #[test]
    fn normal_animator_receives_one_state_event_and_one_move_call_per_frame()
    -> Result<(), Box<dyn Error>> {
        let _run = lock_run();
        let (mut runtime, entity) = scripted_runtime(AnimatorUpdateMode::Normal)?;
        assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
        runtime.tick(0.0)?;
        reset_recorders();
        runtime.tick(0.25)?;

        assert_eq!(
            state_events(entity).len(),
            1,
            "a Normal animator must receive exactly one state event per frame"
        );
        assert_eq!(
            move_calls(entity).len(),
            1,
            "a Normal animator must receive exactly one OnAnimatorMove call per frame"
        );
        let delta = root_motion_delta_x(&runtime, entity);
        assert!(
            delta.is_some_and(|delta| (delta - 0.25).abs() < 1e-4),
            "the delivered root-motion delta must be the frame's own delta, got {delta:?}"
        );
        Ok(())
    }

    #[test]
    fn unscaled_time_animator_receives_one_state_event_and_one_move_call_per_frame()
    -> Result<(), Box<dyn Error>> {
        let _run = lock_run();
        let (mut runtime, entity) = scripted_runtime(AnimatorUpdateMode::UnscaledTime)?;
        assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
        runtime.tick(0.0)?;
        reset_recorders();
        runtime.tick(0.25)?;

        assert_eq!(
            state_events(entity).len(),
            1,
            "an UnscaledTime animator must receive exactly one state event per frame"
        );
        assert_eq!(
            move_calls(entity).len(),
            1,
            "an UnscaledTime animator must receive exactly one OnAnimatorMove call per frame"
        );
        Ok(())
    }

    #[test]
    fn animate_physics_animator_receives_one_state_event_and_one_move_call_per_fixed_iteration()
    -> Result<(), Box<dyn Error>> {
        let _run = lock_run();
        let (mut runtime, entity) = scripted_runtime(AnimatorUpdateMode::AnimatePhysics)?;
        assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
        runtime.tick(0.0)?;
        reset_recorders();
        runtime.tick(0.25)?;

        assert_eq!(
            state_events(entity).len(),
            2,
            "an AnimatePhysics animator must receive one state event per fixed iteration"
        );
        assert_eq!(
            move_calls(entity).len(),
            2,
            "an AnimatePhysics animator must receive one OnAnimatorMove call per fixed iteration"
        );
        let delta = root_motion_delta_x(&runtime, entity);
        assert!(
            delta.is_some_and(|delta| (delta - FIXED_TIMESTEP as f32).abs() < 1e-4),
            "every fixed iteration must deliver the fixed delta, got {delta:?}"
        );
        Ok(())
    }

    #[test]
    fn a_second_frame_does_not_replay_the_previous_frame_delivery() -> Result<(), Box<dyn Error>> {
        let _run = lock_run();
        let (mut runtime, entity) = scripted_runtime(AnimatorUpdateMode::Normal)?;
        assert!(runtime.set_fixed_timestep(FIXED_TIMESTEP));
        runtime.tick(0.0)?;
        reset_recorders();
        runtime.tick(0.25)?;
        assert_eq!(state_events(entity).len(), 1);
        assert_eq!(move_calls(entity).len(), 1);

        reset_recorders();
        runtime.tick(0.5)?;

        assert_eq!(
            state_events(entity).len(),
            1,
            "the second frame must deliver exactly one state event"
        );
        assert_eq!(
            move_calls(entity).len(),
            1,
            "the second frame must deliver exactly one OnAnimatorMove call"
        );
        let delta = root_motion_delta_x(&runtime, entity);
        assert!(
            delta.is_some_and(|delta| (delta - 0.5).abs() < 1e-4),
            "the second frame must deliver its own root-motion delta, got {delta:?}"
        );
        Ok(())
    }
}
