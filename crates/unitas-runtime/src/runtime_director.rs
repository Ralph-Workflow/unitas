//! The runtime's frame director: the player-loop phases and the director
//! work they run.
//!
//! The phases live here so `runtime.rs` keeps the runtime's state and its
//! scene plumbing, while this module owns the order the frame runs in.

use crate::error::RuntimeError;
use crate::player_loop::{BuiltinWork, PlayerLoopStep, abi_profiler};
use crate::runtime::{
    Runtime, SCRIPT_PHASE_FIXED_UPDATE, SCRIPT_PHASE_LATE_UPDATE, SCRIPT_PHASE_UPDATE,
};

impl Runtime {
    pub(super) fn run_player_loop<H>(
        &mut self,
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let plan = self.player_loop.plan();
        let frame = abi_profiler::begin_frame();
        let result = self.run_player_loop_steps(&plan, scaled_delta, delta_seconds, hook);
        abi_profiler::end_frame(frame);
        result
    }

    pub(super) fn run_player_loop_steps<H>(
        &mut self,
        steps: &[PlayerLoopStep],
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        for step in steps {
            match step {
                PlayerLoopStep::Builtin(work) => {
                    self.run_player_loop_work(*work, scaled_delta, delta_seconds, hook)?;
                }
                PlayerLoopStep::Custom {
                    callback,
                    user_data,
                } => {
                    let callback = *callback;
                    let user_data = *user_data;
                    hook(self, &mut || {
                        callback(user_data, scaled_delta);
                    });
                    self.dispatch_physics_messages(hook);
                }
                PlayerLoopStep::Phase { name, steps } => {
                    let phase = abi_profiler::begin_phase(name);
                    let result =
                        self.run_player_loop_steps(steps, scaled_delta, delta_seconds, hook);
                    abi_profiler::end_phase(phase);
                    result?;
                }
                PlayerLoopStep::FixedPhase { steps } => {
                    self.run_fixed_update_phase(steps, scaled_delta, delta_seconds, hook)?;
                }
            }
        }
        Ok(())
    }

    pub(super) fn run_fixed_update_phase<H>(
        &mut self,
        steps: &[PlayerLoopStep],
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        const EPSILON: f64 = 1e-9;
        let fixed_step = self.fixed_timestep;
        while self.accumulator >= fixed_step - EPSILON {
            self.run_player_loop_steps(steps, scaled_delta, delta_seconds, hook)?;
            self.dispatch_physics_messages(hook);
            self.accumulator -= fixed_step;
            if self.accumulator < 0.0 {
                self.accumulator = 0.0;
            }
        }
        Ok(())
    }

    pub(super) fn invoke_script_delta_callback<H>(&mut self, kind: u32, delta: f64, hook: &mut H)
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        let Some(callbacks) = self.callbacks else {
            return;
        };
        let handles = self.all_script_handles();
        self.script_batch_handles.clear();
        self.script_batch_handles.extend(handles);
        self.script_batch_deltas.clear();
        self.script_batch_deltas
            .resize(self.script_batch_handles.len(), delta);
        if self.script_batch_handles.is_empty() {
            return;
        }
        let len = self.script_batch_handles.len() as u64;
        let batch = callbacks.script_batch_dispatch;
        // A host that installed a custom batch dispatcher owns the per-frame dispatch;
        // without one the runtime drives the per-phase slots itself. The flag answers
        // that question because a function address comparison cannot: the wasm target
        // stores function pointers as table indices that do not compare equal for the
        // same function, so the comparison there always failed and the runtime called
        // the default no-op dispatcher instead of the per-phase slots.
        if !self.script_batch_dispatch_installed {
            let phase = match kind {
                SCRIPT_PHASE_FIXED_UPDATE => callbacks.fixed_update,
                SCRIPT_PHASE_UPDATE => callbacks.update,
                _ => callbacks.late_update,
            };
            for index in 0..self.script_batch_handles.len() {
                let handle = self.script_batch_handles[index];
                let phase_delta = self.script_batch_deltas[index];
                hook(self, &mut || phase(handle, phase_delta));
            }
            return;
        }
        let handles = self.script_batch_handles.as_ptr();
        let deltas = self.script_batch_deltas.as_ptr();
        hook(self, &mut || {
            batch(kind, handles as usize, deltas as usize, len);
        });
    }

    pub(super) fn run_vfx_update(&mut self, scaled_delta: f64) {
        self.particles
            .step_all(scaled_delta as f32, Some(self.physics.world_3d()));
        self.particles_2d
            .step_all(scaled_delta as f32, Some(self.physics.world_2d()));
        self.step_trails(scaled_delta as f32);
        if scaled_delta >= 0.0 {
            let _ = self.navigation.step(scaled_delta);
            self.write_back_navigation_transforms();
        }
        if self.terrain.needs_heightfield_apply() {
            self.terrain.apply_heightfields(self.physics.world_3d_mut());
        }
        if self.terrain.needs_render_mesh_apply() {
            self.apply_terrain_render_meshes();
        }
        let _ = self.refresh_navmesh_surfaces();
    }

    pub(super) fn run_player_loop_work<H>(
        &mut self,
        work: BuiltinWork,
        scaled_delta: f64,
        delta_seconds: f64,
        hook: &mut H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        match work {
            BuiltinWork::PlayerUpdateTime => {
                self.published_time += delta_seconds;
                self.accumulator = (self.accumulator + scaled_delta).min(self.maximum_delta_time);
            }
            BuiltinWork::SynchronizeInputs => self.input.begin_frame(scaled_delta),
            BuiltinWork::PhysicsFixedUpdate => self.run_physics_fixed_update_3d()?,
            BuiltinWork::Physics2DFixedUpdate => self.run_physics_fixed_update_2d(),
            BuiltinWork::PhysicsUpdateStep3D => self.run_physics_update_3d(scaled_delta, hook)?,
            BuiltinWork::Physics2DUpdateStep => self.run_physics_update_2d(scaled_delta, hook),
            BuiltinWork::ScriptRunBehaviourFixedUpdate => {
                self.invoke_script_delta_callback(
                    SCRIPT_PHASE_FIXED_UPDATE,
                    self.fixed_timestep,
                    hook,
                );
            }
            BuiltinWork::ScriptRunBehaviourUpdate => {
                self.invoke_script_delta_callback(SCRIPT_PHASE_UPDATE, scaled_delta, hook);
            }
            BuiltinWork::LegacyAnimationUpdate => {
                self.step_regular_animation_with_hook(scaled_delta, delta_seconds, hook);
            }
            BuiltinWork::LegacyFixedAnimationUpdate => self.step_fixed_animation_with_hook(hook),
            BuiltinWork::DirectorUpdate => self.run_director_update(scaled_delta, delta_seconds),
            BuiltinWork::DirectorDeferredEvaluate => self.run_director_deferred_evaluate(),
            BuiltinWork::VFXUpdate => self.run_vfx_update(scaled_delta),
            BuiltinWork::UpdateAudio => {
                // The transport follows the unscaled clock: `Time.timeScale`
                // never changes audio pitch or playback rate. A frozen game
                // stops the mix through the gameplay pause instead.
                self.advance_audio_transport(delta_seconds);
            }
            BuiltinWork::UpdateCanvas => self.route_ui_pointer(),
            BuiltinWork::UpdateVideo => self.advance_all_video_players(delta_seconds),
            BuiltinWork::ScriptLateUpdate => {
                self.invoke_script_delta_callback(SCRIPT_PHASE_LATE_UPDATE, scaled_delta, hook);
            }
            BuiltinWork::InitPendingScripts if self.pending_scripts => {
                if let Some(callbacks) = self.callbacks {
                    self.init_pending_scripts(callbacks, hook);
                }
                self.refresh_script_view();
            }
            BuiltinWork::InitPendingScripts => {}
            BuiltinWork::NetworkUpdate => {
                self.network.tick(self.published_time);
                self.extra_diagnostics
                    .extend(self.network.drain_diagnostics());
            }
        }
        Ok(())
    }

    /// The frame's director work: the timeline directors advance on the
    /// scaled clock, and the hosted playable graphs advance on the clock
    /// their own time update mode selects.
    pub(super) fn run_director_update(&mut self, scaled_delta: f64, unscaled_delta: f64) {
        self.step_timeline_directors(scaled_delta);
        self.advance_playable_graphs(scaled_delta, unscaled_delta);
    }

    /// The frame's deferred director evaluation: the poses the directors
    /// produced are written onto the entities they drive.
    pub(super) fn run_director_deferred_evaluate(&mut self) {
        self.apply_timeline_animation();
        self.apply_playable_graph_poses();
    }
}
