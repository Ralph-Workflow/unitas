use unitas_core::EntityId;

use super::World;

fn combine_layer_overrides(
    body: (Option<u32>, Option<u32>, u32),
    collider: (Option<u32>, Option<u32>, u32),
) -> (Option<u32>, Option<u32>, u32) {
    let (body_include, body_exclude, body_priority) = body;
    let (collider_include, collider_exclude, collider_priority) = collider;
    let body_include = body_include.unwrap_or(0);
    let body_exclude = body_exclude.unwrap_or(0);
    let collider_include = collider_include.unwrap_or(0);
    let collider_exclude = collider_exclude.unwrap_or(0);
    let mut include = body_include | collider_include;
    let mut exclude = body_exclude | collider_exclude;
    let conflicts = include & exclude;
    if conflicts != 0 {
        let (winner_include, winner_exclude, loser_exclude) = if collider_priority > body_priority {
            (collider_include, collider_exclude, body_exclude)
        } else {
            (body_include, body_exclude, collider_exclude)
        };
        let excluded = conflicts & (winner_exclude | (loser_exclude & !winner_include));
        include &= !excluded;
        exclude &= !(conflicts & !excluded);
    }
    (
        if include == 0 { None } else { Some(include) },
        if exclude == 0 { None } else { Some(exclude) },
        body_priority.max(collider_priority),
    )
}

impl World {
    pub fn set_body_layer_overrides(
        &mut self,
        entity: EntityId,
        include: Option<u32>,
        exclude: Option<u32>,
        priority: u32,
    ) {
        let Some(index) = self.indices.get(&entity).copied() else {
            return;
        };
        self.bodies[index].layer_include = include;
        self.bodies[index].layer_exclude = exclude;
        self.bodies[index].layer_priority = priority;
        let handles = self.bodies[index].handles;
        self.backend
            .set_layer_overrides(handles, include, exclude, priority);
        self.apply_collider_layer_overrides(index);
    }

    pub fn set_collider_layer_overrides(
        &mut self,
        entity: EntityId,
        collider_index: usize,
        include: Option<u32>,
        exclude: Option<u32>,
        priority: u32,
    ) {
        let Some(index) = self.indices.get(&entity).copied() else {
            return;
        };
        let body = &mut self.bodies[index];
        if body.collider_layer_overrides.len() <= collider_index {
            body.collider_layer_overrides
                .resize(collider_index + 1, (None, None, 0));
        }
        body.collider_layer_overrides[collider_index] = (include, exclude, priority);
        self.apply_collider_layer_overrides(index);
    }

    fn apply_collider_layer_overrides(&mut self, index: usize) {
        let body = (
            self.bodies[index].layer_include,
            self.bodies[index].layer_exclude,
            self.bodies[index].layer_priority,
        );
        let handles = self.bodies[index].handles;
        let overrides = self.bodies[index].collider_layer_overrides.clone();
        for (collider_index, collider) in overrides.iter().enumerate() {
            let (include, exclude, priority) = combine_layer_overrides(body, *collider);
            self.backend.set_collider_layer_overrides(
                handles,
                collider_index,
                include,
                exclude,
                priority,
            );
        }
    }
}
