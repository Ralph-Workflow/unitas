//! Local physics scenes: a scene loaded with a local physics mode owns a
//! world of its own, so it simulates apart from the default physics scene.

use std::collections::HashMap;

use unitas_asset::scene::RigidbodyComponent;
use unitas_core::EntityId;
use unitas_physics::PhysicsError;

use super::Runtime;
use super::runtime_physics::BodySpec;
use crate::error::RuntimeError;
use crate::physics::LocalPhysicsMode;
use crate::runtime::PhysicsMessages;

impl Runtime {
    /// Registers the bodies of a scene load into the world of the pending
    /// local physics scene, or into the default world when the scene shares
    /// the default physics scene.
    pub(super) fn register_scene_bodies_in_local_world(
        &mut self,
        bodies: &[EntityId],
        descs: &[(EntityId, BodySpec)],
        rigidbodies: &HashMap<EntityId, RigidbodyComponent>,
        local_scene: Option<u32>,
    ) -> Result<(), RuntimeError> {
        if let Some(id) = local_scene {
            self.physics.begin_local_world_load(id);
        }
        let result = self.register_scene_bodies(bodies, descs, rigidbodies);
        self.physics.end_local_world_load();
        result?;
        if let Some(id) = local_scene {
            self.physics.note_local_world_entities(id);
        }
        Ok(())
    }

    /// Creates a local physics scene and returns the handle the host
    /// simulates it with.
    pub fn create_local_physics_scene(&mut self, mode: LocalPhysicsMode) -> u32 {
        self.physics.create_local_scene(mode)
    }

    /// Marks a local physics scene as the target of the next scene load.
    pub fn set_pending_local_physics_scene(&mut self, id: u32) -> bool {
        self.physics.set_pending_local_scene(id)
    }

    /// Advances a local physics scene by one step, on the world it owns.
    pub fn simulate_local_physics_scene(
        &mut self,
        id: u32,
        delta_seconds: f64,
        hook: &mut dyn FnMut(&mut Self, &mut dyn FnMut()),
    ) -> Result<(), RuntimeError> {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return Err(RuntimeError::Physics(PhysicsError::InvalidDeltaTime(
                delta_seconds,
            )));
        }
        let saved = self.pending_physics_messages.take();
        let result = self.step_local_world(id, delta_seconds);
        if result.is_ok() {
            self.dispatch_physics_messages(hook);
        }
        self.pending_physics_messages = saved;
        result
    }

    /// Drops a local physics scene and the world it owns.
    pub fn remove_local_physics_scene(&mut self, id: u32) {
        self.physics.remove_local_scene(id);
    }

    fn step_local_world(&mut self, id: u32, delta_seconds: f64) -> Result<(), RuntimeError> {
        let (events, trigger_events) = {
            let Some(world) = self.physics.local_world_mut(id) else {
                return Err(RuntimeError::NotFound);
            };
            world.step(delta_seconds).map_err(RuntimeError::Physics)?;
            (world.drain_events(), world.drain_trigger_events())
        };
        match &mut self.pending_physics_messages {
            Some(messages) => {
                messages.events.extend(events);
                messages.trigger_events.extend(trigger_events);
            }
            None => {
                self.pending_physics_messages = Some(PhysicsMessages {
                    events,
                    trigger_events,
                    contacts_2d: Vec::new(),
                });
            }
        }
        self.write_back_dynamic_transforms();
        Ok(())
    }
}
