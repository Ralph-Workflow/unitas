//! The runtime's cloth: the cooked cloths a scene materializes into, and the
//! controls the C ABI drives on them.

use crate::runtime::Runtime;
use unitas_asset::cooked_scene::CookedScene;
use unitas_asset::cooked_scene_components::CookedClothCollider;
use unitas_core::{EntityId, SceneGraph};
use unitas_physics::cloth::{Cloth, ClothCollider, ClothDesc};

/// The number of parameters the C ABI passes for one cloth.
pub(crate) const CLOTH_PARAM_COUNT: usize = 7;

/// The entity a cooked cloth entry names. The cooked payload carries the
/// node index, so the entity id comes from the cooked node list.
fn cloth_entity(cooked: &CookedScene, index: usize, entity_base: u64) -> Option<EntityId> {
    let node = cooked.nodes.get(index)?;
    Some(EntityId::new(entity_base + node.id))
}

fn cloth_position(graph: &SceneGraph, entity: EntityId) -> [f64; 3] {
    graph
        .world_transform(entity)
        .map(|transform| {
            [
                f64::from(transform.translation[0]),
                f64::from(transform.translation[1]),
                f64::from(transform.translation[2]),
            ]
        })
        .unwrap_or([0.0; 3])
}

impl Runtime {
    /// Materializes the cloths a cooked scene carries: one cloth per entry,
    /// placed at the entity's world transform, colliding with the capsule
    /// colliders the entry names.
    pub(crate) fn materialize_cooked_cloths(
        &mut self,
        cooked: &CookedScene,
        entity_base: u64,
        graph: &SceneGraph,
    ) {
        for entry in &cooked.cloths {
            let Some(entity) = cloth_entity(cooked, entry.entity, entity_base) else {
                continue;
            };
            let desc = ClothDesc {
                position: cloth_position(graph, entity),
                width: entry.width,
                height: entry.height,
                resolution_x: entry.resolution_x as usize,
                resolution_y: entry.resolution_y as usize,
                mass: entry.mass,
                damping: entry.damping,
                particle_radius: entry.particle_radius,
            };
            let Ok(mut cloth) = Cloth::new(desc) else {
                continue;
            };
            for collider in &entry.colliders {
                let Some(entity) = cloth_entity(cooked, collider.entity, entity_base) else {
                    continue;
                };
                let _ = cloth.assign_collider(capsule_collider(entity, collider));
            }
            self.physics_mut().set_cloth(entity, cloth);
        }
    }

    /// Creates the cloth an entity owns from the parameters the C ABI
    /// passes.
    pub(crate) fn create_cloth(&mut self, entity: EntityId, params: &[f64]) -> bool {
        if params.len() < CLOTH_PARAM_COUNT {
            return false;
        }
        let position = self
            .entity_transform(entity)
            .map(|transform| {
                [
                    f64::from(transform.translation[0]),
                    f64::from(transform.translation[1]),
                    f64::from(transform.translation[2]),
                ]
            })
            .unwrap_or([0.0; 3]);
        let desc = ClothDesc {
            position,
            width: params[0],
            height: params[1],
            resolution_x: params[2].max(0.0) as usize,
            resolution_y: params[3].max(0.0) as usize,
            mass: params[4],
            damping: params[5],
            particle_radius: params[6],
        };
        let Ok(cloth) = Cloth::new(desc) else {
            return false;
        };
        self.physics_mut().set_cloth(entity, cloth);
        true
    }

    /// Assigns a capsule collider a cloth collides with.
    pub(crate) fn assign_cloth_capsule_collider(
        &mut self,
        entity: EntityId,
        collider: EntityId,
        radius: f64,
        height: f64,
        direction: u8,
    ) -> bool {
        let Some(cloth) = self.physics_mut().cloth_mut(entity) else {
            return false;
        };
        cloth
            .assign_collider(
                ClothCollider::capsule(collider, radius, height).with_direction(direction),
            )
            .is_ok()
    }
}

/// The capsule collider a cooked cloth entry names.
fn capsule_collider(entity: EntityId, collider: &CookedClothCollider) -> ClothCollider {
    ClothCollider::capsule(entity, collider.radius, collider.height)
        .with_direction(collider.direction)
}
