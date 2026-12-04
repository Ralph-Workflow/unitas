use unitas_asset::scene::UiBinding;
use unitas_core::{CoreError, EntityId, SceneGraph, multiply_rotation, normalize_rotation};
use unitas_physics::{
    BodyDesc, BodyRole, ColliderShape, CollisionDetectionMode3D, PhysicsError, Shape,
};

use crate::error::RuntimeError;
use crate::runtime::ui_components::UiComponents;
use crate::runtime::{
    LoadedScene, Runtime, SceneChangeReaders, ScriptInstance, world_to_local_translation,
};

impl Runtime {
    pub fn create_runtime_object(&mut self, name: &str) -> Result<EntityId, RuntimeError> {
        if self.active_scene.is_none() && self.scenes.is_empty() {
            let entity_base = self.next_entity_base();
            let mut graph = SceneGraph::new();
            graph.shift_entity_ids(entity_base);
            let mut ui = UiBinding::default();
            ui.shift_entity_ids(entity_base);
            let change_readers = SceneChangeReaders::register(&mut graph);
            self.scenes.push(LoadedScene {
                name: String::from("runtime"),
                graph,
                change_readers,
                scripts: Vec::new(),
                bodies: Vec::new(),
                body_offsets: Vec::new(),
                body_colliders: Vec::new(),
                character_controllers: Vec::new(),
                audio_sources: Vec::new(),
                animators: Vec::new(),
                particles: Vec::new(),
                trails: Vec::new(),
                ui: UiComponents::new(ui),
                diagnostics: Vec::new(),
                entity_base,
                entity_count: 0,
                rigid_bodies: std::collections::BTreeSet::new(),
                cameras: Vec::new(),
                urp_overlay_cameras: Vec::new(),
            });
            self.active_scene = Some(0);
        }
        let id_value = self.next_entity_base();
        let id = EntityId::new(id_value);
        self.create_runtime_object_with_id(id, name)
    }

    pub fn create_runtime_object_with_id(
        &mut self,
        id: EntityId,
        name: &str,
    ) -> Result<EntityId, RuntimeError> {
        let Some(active) = self.active_scene else {
            return Err(RuntimeError::InvalidSceneIndex(0));
        };
        let id_value = id.as_u64();
        for scene in &mut self.scenes {
            if scene.graph.contains(id) {
                return Err(RuntimeError::DuplicateEntityId(id));
            }
            scene.graph.reserve_entity_id(id_value);
        }
        let Some(scene) = self.scenes.get_mut(active) else {
            return Err(RuntimeError::InvalidSceneIndex(active));
        };
        if scene.graph.add_entity_with_id(id, name).is_none() {
            return Err(RuntimeError::DuplicateEntityId(id));
        }
        let end = id_value.saturating_add(1);
        if end > scene.entity_base + scene.entity_count {
            scene.entity_count = end.saturating_sub(scene.entity_base);
        }
        self.dynamic_entity_floor = self.dynamic_entity_floor.max(end);
        Ok(id)
    }

    pub fn attach_runtime_script(
        &mut self,
        entity: EntityId,
        guid_hi: u64,
        guid_lo: u64,
    ) -> Result<(), RuntimeError> {
        self.attach_runtime_script_with_hook(entity, guid_hi, guid_lo, |_, f| f())
    }

    pub fn attach_runtime_script_with_hook<H>(
        &mut self,
        entity: EntityId,
        guid_hi: u64,
        guid_lo: u64,
        mut hook: H,
    ) -> Result<(), RuntimeError>
    where
        H: FnMut(&mut Self, &mut dyn FnMut()),
    {
        if entity.as_u64() == 0 {
            return Err(RuntimeError::EntityNotFound(entity));
        }
        let scene_index = self
            .scenes
            .iter()
            .position(|scene| scene.graph.contains(entity));
        let is_persistent = self.persistent_entities.contains(&entity);
        if scene_index.is_none() && !is_persistent {
            return Err(RuntimeError::EntityNotFound(entity));
        }
        let mut script_handle = 0;
        if let Some(callbacks) = self.callbacks {
            hook(self, &mut || {
                script_handle = (callbacks.create_script)(entity.as_u64(), guid_hi, guid_lo);
            });
        }
        let instance = ScriptInstance {
            entity,
            guid: format!("{guid_hi:016x}{guid_lo:016x}"),
            guid_hi,
            guid_lo,
            script_handle,
            awake_called: false,
            on_enable_called: false,
            start_called: false,
        };
        if let Some(index) = scene_index {
            if let Some(scene) = self.scenes.get_mut(index) {
                scene.scripts.push(instance);
            }
        } else {
            self.persistent.push(instance);
        }
        self.refresh_script_view();
        Ok(())
    }

    fn update_scene_object_transform(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
        rotation: [f64; 4],
        scale: [f64; 3],
    ) -> Option<[f32; 3]> {
        for scene in &mut self.scenes {
            if !scene.graph.contains(entity) {
                continue;
            }
            let world_translation = [position[0] as f32, position[1] as f32, position[2] as f32];
            let world_rotation = normalize_rotation([
                rotation[0] as f32,
                rotation[1] as f32,
                rotation[2] as f32,
                rotation[3] as f32,
            ]);
            let local_scale = [scale[0] as f32, scale[1] as f32, scale[2] as f32];
            let parent_world = scene
                .graph
                .parent(entity)
                .and_then(|parent| scene.graph.world_transform(parent));
            let (local_translation, local_rotation) = match parent_world {
                Some(ref parent) => {
                    let p_rot = normalize_rotation(parent.rotation);
                    let inv_p = [-p_rot[0], -p_rot[1], -p_rot[2], p_rot[3]];
                    (
                        world_to_local_translation(parent, world_translation),
                        normalize_rotation(multiply_rotation(inv_p, world_rotation)),
                    )
                }
                None => (world_translation, world_rotation),
            };
            if let Some(transform) = scene.graph.transform_mut(entity) {
                transform.translation = local_translation;
                transform.rotation = local_rotation;
                transform.scale = local_scale;
            }
            let found_offset = scene
                .body_offsets
                .iter()
                .find(|(id, _)| *id == entity)
                .map_or([0.0; 3], |(_, offset)| *offset);
            return Some(found_offset);
        }
        None
    }

    fn map_hierarchy_error(err: CoreError) -> RuntimeError {
        match err {
            CoreError::UnknownEntity(id) => RuntimeError::EntityNotFound(id),
            CoreError::AttachCycle { child, parent } => {
                RuntimeError::HierarchyCycle { child, parent }
            }
        }
    }

    pub fn set_runtime_object_parent(
        &mut self,
        child: EntityId,
        parent: EntityId,
    ) -> Result<(), RuntimeError> {
        if child.as_u64() == 0 {
            return Err(RuntimeError::EntityNotFound(child));
        }
        let scene_index = self
            .scenes
            .iter()
            .position(|scene| scene.graph.contains(child));
        let Some(index) = scene_index else {
            return Err(RuntimeError::EntityNotFound(child));
        };
        if parent.as_u64() == 0 {
            let Some(scene) = self.scenes.get_mut(index) else {
                return Err(RuntimeError::EntityNotFound(child));
            };
            return scene.graph.detach(child).map_err(Self::map_hierarchy_error);
        }
        let parent_scene = self
            .scenes
            .iter()
            .position(|scene| scene.graph.contains(parent));
        let Some(parent_index) = parent_scene else {
            return Err(RuntimeError::EntityNotFound(parent));
        };
        if parent_index != index {
            return Err(RuntimeError::HierarchyParentNotInScene { child, parent });
        }
        let Some(scene) = self.scenes.get_mut(index) else {
            return Err(RuntimeError::EntityNotFound(child));
        };
        if scene.graph.parent(child) == Some(parent) {
            return Ok(());
        }
        scene
            .graph
            .attach(child, parent)
            .map_err(Self::map_hierarchy_error)
    }

    pub fn runtime_object_parent(&self, entity: EntityId) -> u64 {
        if entity.as_u64() == 0 {
            return 0;
        }
        self.scenes
            .iter()
            .find_map(|scene| scene.graph.parent(entity))
            .map(|id| id.as_u64())
            .unwrap_or(0)
    }

    pub fn set_runtime_object_transform(
        &mut self,
        entity: EntityId,
        position: [f64; 3],
        rotation: [f64; 4],
        scale: [f64; 3],
    ) -> Result<(), RuntimeError> {
        if entity.as_u64() == 0
            || !position.iter().all(|v| v.is_finite())
            || !rotation.iter().all(|v| v.is_finite())
            || !scale.iter().all(|v| v.is_finite())
        {
            return Err(RuntimeError::EntityNotFound(entity));
        }
        let Some(offset) = self.update_scene_object_transform(entity, position, rotation, scale)
        else {
            return Err(RuntimeError::EntityNotFound(entity));
        };
        if self.physics.world_3d().position(entity).is_some() {
            let body_pos = [
                position[0] + f64::from(offset[0]),
                position[1] + f64::from(offset[1]),
                position[2] + f64::from(offset[2]),
            ];
            let norm_rot = normalize_rotation([
                rotation[0] as f32,
                rotation[1] as f32,
                rotation[2] as f32,
                rotation[3] as f32,
            ]);
            let body_rot = [
                f64::from(norm_rot[0]),
                f64::from(norm_rot[1]),
                f64::from(norm_rot[2]),
                f64::from(norm_rot[3]),
            ];
            // Kinematic Transform writes must sweep, and position goes through
            // set_position so the snap limit rejects stale origin writes that
            // would yank a rotating platform out from under a resting marble.
            if self.physics.world_3d().body_role(entity) == Some(BodyRole::Kinematic) {
                let _ = self.physics.world_3d_mut().set_position(entity, body_pos);
                let _ = self.physics.world_3d_mut().move_rotation(entity, body_rot);
            } else {
                let _ = self
                    .physics
                    .world_3d_mut()
                    .teleport_position(entity, body_pos);
                let _ = self
                    .physics
                    .world_3d_mut()
                    .teleport_rotation(entity, body_rot);
            }
        }
        Ok(())
    }

    fn find_entity_world_transform(
        &self,
        entity: EntityId,
    ) -> Option<(usize, unitas_core::Transform)> {
        self.scenes
            .iter()
            .enumerate()
            .find_map(|(idx, scene)| scene.graph.world_transform(entity).map(|tf| (idx, tf)))
    }

    fn record_scene_body_offset(&mut self, scene_idx: usize, entity: EntityId) {
        if let Some(scene) = self.scenes.get_mut(scene_idx) {
            if !scene.bodies.contains(&entity) {
                scene.bodies.push(entity);
            }
            if let Some(entry) = scene.body_offsets.iter_mut().find(|(id, _)| *id == entity) {
                entry.1 = [0.0; 3];
            } else {
                scene.body_offsets.push((entity, [0.0; 3]));
            }
        }
    }

    pub fn create_runtime_body(
        &mut self,
        entity: EntityId,
        shape_kind: u32,
        radius: f64,
        half_extents: [f64; 3],
        height: f64,
        is_trigger: bool,
    ) -> Result<(), RuntimeError> {
        if entity.as_u64() == 0 {
            return Err(RuntimeError::EntityNotFound(entity));
        }
        let shape = match shape_kind {
            0 => Shape::Sphere { radius },
            1 => Shape::Box { half_extents },
            2 => Shape::Capsule {
                radius,
                height,
                direction: 1,
            },
            _ => return Err(RuntimeError::Physics(PhysicsError::InvalidBody(entity))),
        };
        self.install_runtime_body(entity, ColliderShape::Primitive(shape), is_trigger)
    }

    pub fn create_runtime_mesh_body(
        &mut self,
        entity: EntityId,
        mesh: u64,
        convex: bool,
        is_trigger: bool,
    ) -> Result<(), RuntimeError> {
        if entity.as_u64() == 0 {
            return Err(RuntimeError::EntityNotFound(entity));
        }
        let Some((vertices, indices)) = self.render_mesh_collision_geometry(mesh) else {
            return Err(RuntimeError::NotFound);
        };
        self.install_runtime_body(
            entity,
            ColliderShape::Mesh {
                vertices,
                indices,
                convex,
            },
            is_trigger,
        )
    }

    fn install_runtime_body(
        &mut self,
        entity: EntityId,
        collider_shape: ColliderShape,
        is_trigger: bool,
    ) -> Result<(), RuntimeError> {
        let Some((scene_idx, world_tf)) = self.find_entity_world_transform(entity) else {
            return Err(RuntimeError::EntityNotFound(entity));
        };
        let norm_rot = normalize_rotation(world_tf.rotation);
        let desc = BodyDesc {
            position: [
                f64::from(world_tf.translation[0]),
                f64::from(world_tf.translation[1]),
                f64::from(world_tf.translation[2]),
            ],
            rotation: [
                f64::from(norm_rot[0]),
                f64::from(norm_rot[1]),
                f64::from(norm_rot[2]),
                f64::from(norm_rot[3]),
            ],
            mass: 0.0,
            velocity: [0.0; 3],
            use_gravity: false,
            is_trigger,
            collider_shape,
            layer: 1,
            role: BodyRole::Static,
            friction: 0.6,
            restitution: 0.0,
            collision_detection_mode: CollisionDetectionMode3D::Discrete,
        };
        self.physics.world_3d_mut().remove_body(entity);
        self.physics
            .world_3d_mut()
            .add_body_with_default_material(entity, desc)?;
        self.record_scene_body_offset(scene_idx, entity);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::runtime::Runtime;

    #[test]
    fn set_parent_attaches_detaches_idempotent_and_rejects_unknown()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut runtime = Runtime::new()?;
        let parent = runtime.create_runtime_object("Parent")?;
        let first = runtime.create_runtime_object("First")?;
        let second = runtime.create_runtime_object("Second")?;
        let third = runtime.create_runtime_object("Third")?;

        runtime.set_runtime_object_parent(first, parent)?;
        runtime.set_runtime_object_parent(second, parent)?;
        runtime.set_runtime_object_parent(third, parent)?;
        assert_eq!(runtime.runtime_object_parent(second), parent.as_u64());

        let graph = runtime.scene_graph().ok_or("missing graph")?;
        assert_eq!(graph.children(parent), &[first, second, third][..]);
        let version_before = graph
            .world_version(second)
            .ok_or("missing world version before same-parent set")?;

        runtime.set_runtime_object_parent(second, parent)?;
        assert_eq!(runtime.runtime_object_parent(second), parent.as_u64());
        let graph = runtime.scene_graph().ok_or("missing graph")?;
        assert_eq!(graph.children(parent), &[first, second, third][..]);
        assert_eq!(graph.world_version(second), Some(version_before));

        runtime.set_runtime_object_parent(second, EntityId::new(0))?;
        assert_eq!(runtime.runtime_object_parent(second), 0);

        let unknown = EntityId::new(999_999);
        assert!(runtime.set_runtime_object_parent(unknown, parent).is_err());
        assert_eq!(runtime.runtime_object_parent(unknown), 0);
        Ok(())
    }

    #[test]
    fn object_parent_abi_attaches_detaches_and_rejects_unknown() {
        let handle = crate::unitas_runtime_new();
        assert_ne!(handle, 0);

        let parent = crate::unitas_runtime_object_create(handle, 0, 0);
        let child = crate::unitas_runtime_object_create(handle, 0, 0);
        assert_ne!(parent, 0);
        assert_ne!(child, 0);

        assert_eq!(
            crate::unitas_runtime_object_set_parent(handle, child, parent),
            0
        );
        assert_eq!(crate::unitas_runtime_object_parent(handle, child), parent);

        assert_eq!(
            crate::unitas_runtime_object_set_parent(handle, child, parent),
            0
        );
        assert_eq!(crate::unitas_runtime_object_parent(handle, child), parent);

        assert_eq!(crate::unitas_runtime_object_set_parent(handle, child, 0), 0);
        assert_eq!(crate::unitas_runtime_object_parent(handle, child), 0);

        assert_ne!(
            crate::unitas_runtime_object_set_parent(handle, 999_999, parent),
            0
        );
        assert_eq!(crate::unitas_runtime_object_parent(handle, 999_999), 0);

        assert_eq!(crate::unitas_runtime_destroy(handle), 0);
    }
}
