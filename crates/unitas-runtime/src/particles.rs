use std::collections::BTreeMap;

use unitas_asset::particle::{
    ParticleShapeBinding, ParticleSubEmitterTriggerBinding, ParticleSystemBinding,
    ParticleTextureSheetTypeBinding,
};
use unitas_core::EntityId;
use unitas_physics::World;
use unitas_physics::particles::{
    Curve, CustomParticleDataStream, EmitParams, Particle, ParticleBurst, ParticleCollisionEvent,
    ParticleCollisionEvent2D, ParticlePropertyCurves, ParticleShape, ParticleSystem,
    ParticleSystem2D, ParticleSystemForceField, ParticleSystemState, ParticleTriggerEvent,
    ParticleTriggerEvent2D, ParticleUv, StopAction, SubEmitterConfig, SubEmitterTrigger,
    TextureSheetAnimation, TextureSheetAnimationType,
};
use unitas_physics::two_d::World2D;
use unitas_render::{BlendMode, Material};

pub fn serialize_particle_system_modules(binding: &ParticleSystemBinding) -> String {
    let mut out = String::new();
    out.push_str("--- !u!198 &1000\nParticleSystem:\n");
    out.push_str(&format!("  m_Duration: {}\n", binding.duration));
    out.push_str(&format!("  m_Loop: {}\n", u8::from(binding.looping)));
    out.push_str(&format!("  m_MaxParticles: {}\n", binding.max_particles));
    out.push_str(&format!("  m_StartLifetime: {}\n", binding.start_lifetime));
    out.push_str(&format!("  m_StartSpeed: {}\n", binding.start_speed));
    out.push_str(&format!("  m_StartSize: {}\n", binding.start_size));
    out.push_str("  m_StartColor:\n");
    out.push_str(&format!("    r: {}\n", binding.start_color[0]));
    out.push_str(&format!("    g: {}\n", binding.start_color[1]));
    out.push_str(&format!("    b: {}\n", binding.start_color[2]));
    out.push_str(&format!("    a: {}\n", binding.start_color[3]));
    out.push_str(&format!("  m_EmissionRate: {}\n", binding.emission_rate));
    out.push_str(&format!(
        "  m_GravityModifier: {}\n",
        binding.gravity_modifier
    ));
    serialize_bursts(&mut out, binding);
    serialize_shape_module(&mut out, binding.shape);
    serialize_curve3_module(&mut out, "VelocityModule", binding.velocity_over_lifetime);
    serialize_curve3_module(&mut out, "ForceModule", binding.force_over_lifetime);
    serialize_color_module(&mut out, binding.color_over_lifetime);
    serialize_size_module(&mut out, binding.size_over_lifetime);
    serialize_sub_module(&mut out, &binding.sub_emitters);
    serialize_uv_module(&mut out, binding.texture_sheet_animation);
    out
}

fn serialize_bursts(out: &mut String, binding: &ParticleSystemBinding) {
    if binding.bursts.is_empty() {
        out.push_str("  m_Bursts: []\n");
        return;
    }
    out.push_str("  m_Bursts:\n");
    for burst in &binding.bursts {
        out.push_str(&format!("  - m_Time: {}\n", burst.time));
        out.push_str(&format!("    m_Count: {}\n", burst.count));
        out.push_str(&format!("    m_Cycles: {}\n", burst.cycles));
        out.push_str(&format!("    m_RepeatInterval: {}\n", burst.interval));
    }
}

fn serialize_shape_module(out: &mut String, shape: ParticleShapeBinding) {
    out.push_str("  ShapeModule:\n");
    match shape {
        ParticleShapeBinding::Point => {
            out.push_str("    enabled: 0\n");
        }
        ParticleShapeBinding::Sphere { radius } => {
            out.push_str("    enabled: 1\n");
            out.push_str("    type: 0\n");
            out.push_str(&format!("    radius: {radius}\n"));
        }
        ParticleShapeBinding::Cone { angle, radius } => {
            out.push_str("    enabled: 1\n");
            out.push_str("    type: 2\n");
            out.push_str(&format!("    angle: {angle}\n"));
            out.push_str(&format!("    radius: {radius}\n"));
        }
        ParticleShapeBinding::Box { size } => {
            out.push_str("    enabled: 1\n");
            out.push_str("    type: 5\n");
            out.push_str(&format!(
                "    scale: {{x: {}, y: {}, z: {}}}\n",
                size[0], size[1], size[2]
            ));
        }
        ParticleShapeBinding::Mesh { bounds } => {
            out.push_str("    enabled: 1\n");
            out.push_str("    type: 6\n");
            out.push_str(&format!(
                "    scale: {{x: {}, y: {}, z: {}}}\n",
                bounds[0], bounds[1], bounds[2]
            ));
        }
    }
}

fn serialize_curve3_module(
    out: &mut String,
    name: &str,
    curve: Option<unitas_asset::particle::ParticleCurve3Binding>,
) {
    out.push_str(&format!("  {name}:\n"));
    let Some(curve) = curve else {
        out.push_str("    enabled: 0\n");
        return;
    };
    out.push_str("    enabled: 1\n");
    out.push_str(&format!(
        "    start: {{x: {}, y: {}, z: {}}}\n",
        curve.start[0], curve.start[1], curve.start[2]
    ));
    out.push_str(&format!(
        "    end: {{x: {}, y: {}, z: {}}}\n",
        curve.end[0], curve.end[1], curve.end[2]
    ));
}

fn serialize_color_module(
    out: &mut String,
    curve: Option<unitas_asset::particle::ParticleCurve4Binding>,
) {
    out.push_str("  ColorModule:\n");
    let Some(curve) = curve else {
        out.push_str("    enabled: 0\n");
        return;
    };
    out.push_str("    enabled: 1\n");
    out.push_str(&format!(
        "    start: {{r: {}, g: {}, b: {}, a: {}}}\n",
        curve.start[0], curve.start[1], curve.start[2], curve.start[3]
    ));
    out.push_str(&format!(
        "    end: {{r: {}, g: {}, b: {}, a: {}}}\n",
        curve.end[0], curve.end[1], curve.end[2], curve.end[3]
    ));
}

fn serialize_size_module(
    out: &mut String,
    curve: Option<unitas_asset::particle::ParticleCurve1Binding>,
) {
    out.push_str("  SizeModule:\n");
    let Some(curve) = curve else {
        out.push_str("    enabled: 0\n");
        return;
    };
    out.push_str("    enabled: 1\n");
    out.push_str(&format!("    start: {}\n", curve.start[0]));
    out.push_str(&format!("    end: {}\n", curve.end[0]));
}

fn serialize_sub_module(
    out: &mut String,
    sub_emitters: &[unitas_asset::particle::ParticleSubEmitterBinding],
) {
    out.push_str("  SubModule:\n");
    out.push_str(&format!(
        "    enabled: {}\n",
        u8::from(!sub_emitters.is_empty())
    ));
    if sub_emitters.is_empty() {
        out.push_str("    subEmitters: []\n");
        return;
    }
    out.push_str("    subEmitters:\n");
    for sub in sub_emitters {
        let code = match sub.trigger {
            ParticleSubEmitterTriggerBinding::Birth => 0,
            ParticleSubEmitterTriggerBinding::Collision => 1,
            ParticleSubEmitterTriggerBinding::Death => 2,
            ParticleSubEmitterTriggerBinding::Trigger => 3,
        };
        out.push_str(&format!(
            "    - subEmitter: {{fileID: {}}}\n",
            sub.sub_emitter.as_u64()
        ));
        out.push_str(&format!("      type: {code}\n"));
        out.push_str(&format!(
            "      emitProbability: {}\n",
            sub.emit_probability
        ));
        out.push_str(&format!("      emitCount: {}\n", sub.emit_count));
    }
}

fn serialize_uv_module(
    out: &mut String,
    sheet: Option<unitas_asset::particle::ParticleTextureSheetBinding>,
) {
    out.push_str("  UVModule:\n");
    let Some(sheet) = sheet else {
        out.push_str("    enabled: 0\n");
        return;
    };
    let anim_code = match sheet.animation_type {
        ParticleTextureSheetTypeBinding::WholeSheet => 0,
        ParticleTextureSheetTypeBinding::SingleRow => 1,
    };
    out.push_str("    enabled: 1\n");
    out.push_str(&format!("    tilesX: {}\n", sheet.tiles_x));
    out.push_str(&format!("    tilesY: {}\n", sheet.tiles_y));
    out.push_str(&format!("    animationType: {anim_code}\n"));
    out.push_str(&format!("    rowIndex: {}\n", sheet.row_index));
    out.push_str(&format!("    cycles: {}\n", sheet.cycles));
    out.push_str(&format!("    startFrame: {}\n", sheet.start_frame));
    out.push_str("    frameOverTime:\n");
    out.push_str(&format!(
        "      start: {}\n",
        sheet.frame_over_time.start[0]
    ));
    out.push_str(&format!("      end: {}\n", sheet.frame_over_time.end[0]));
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleSystemSnapshot {
    pub entity: EntityId,
    pub seed: u64,
    pub duration: f32,
    pub looping: bool,
    pub state: ParticleSystemState,
    pub emitting: bool,
    pub emission_rate: f32,
    pub shape: ParticleShape,
    pub live_particle_count: usize,
    pub stopped_count: u32,
    pub disabled: bool,
    pub destroyed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ParticleDrawItem {
    pub entity: EntityId,
    pub position: [f32; 3],
    pub size: f32,
    pub color: [f32; 4],
    pub uv_rect: [f32; 4],
    /// The blend the particle draws with: the blend of the material of its
    /// system.
    pub blend: BlendMode,
}

#[derive(Default)]
pub struct ParticleRuntimeWorld {
    systems: BTreeMap<EntityId, ParticleSystem>,
    materials: BTreeMap<EntityId, Material>,
    draw_list: Vec<ParticleDrawItem>,
}

impl ParticleRuntimeWorld {
    pub fn new() -> Self {
        Self {
            systems: BTreeMap::new(),
            materials: BTreeMap::new(),
            draw_list: Vec::new(),
        }
    }

    pub fn register_system(&mut self, entity: EntityId, seed: u64) -> &mut ParticleSystem {
        self.systems
            .entry(entity)
            .or_insert_with(|| ParticleSystem::new(seed))
    }

    pub fn ensure_system(&mut self, entity: EntityId) -> &mut ParticleSystem {
        let seed = entity.as_u64().wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.register_system(entity, seed)
    }

    pub fn has_system(&self, entity: EntityId) -> bool {
        self.systems.contains_key(&entity)
    }

    pub fn is_playing(&self, entity: EntityId) -> bool {
        self.systems
            .get(&entity)
            .is_some_and(|system| system.state() == ParticleSystemState::Playing)
    }

    pub fn is_paused(&self, entity: EntityId) -> bool {
        self.systems
            .get(&entity)
            .is_some_and(|system| system.state() == ParticleSystemState::Paused)
    }

    pub fn is_stopped(&self, entity: EntityId) -> bool {
        self.systems
            .get(&entity)
            .is_some_and(|system| system.state() == ParticleSystemState::Stopped)
    }

    pub fn particle_count(&self, entity: EntityId) -> usize {
        self.systems
            .get(&entity)
            .map_or(0, |system| system.get_particles().len())
    }

    pub fn register_binding(
        &mut self,
        entity: EntityId,
        seed: u64,
        binding: &ParticleSystemBinding,
    ) -> &mut ParticleSystem {
        let system = self
            .systems
            .entry(entity)
            .or_insert_with(|| ParticleSystem::new(seed));
        apply_particle_binding(system, binding);
        system
    }

    pub fn draw_list(&self) -> &[ParticleDrawItem] {
        &self.draw_list
    }

    /// The material the particles of a system draw in.
    pub fn system_material(&self, entity: EntityId) -> Option<&Material> {
        self.materials.get(&entity)
    }

    /// Sets the material the particles of a system draw in.
    ///
    /// The material of the system decides the texture and the blend of its
    /// particles. A system without a material draws them blended.
    pub fn set_system_material(&mut self, entity: EntityId, material: Material) -> bool {
        if !self.systems.contains_key(&entity) {
            return false;
        }
        self.materials.insert(entity, material);
        self.rebuild_draw_list();
        true
    }

    /// The blend the particles of a system draw with.
    pub fn system_blend(&self, entity: EntityId) -> BlendMode {
        self.materials
            .get(&entity)
            .map_or(BlendMode::Blend, |material| material.blend)
    }

    pub fn insert_system(&mut self, entity: EntityId, system: ParticleSystem) {
        self.systems.insert(entity, system);
    }

    pub fn remove_system(&mut self, entity: EntityId) -> bool {
        self.materials.remove(&entity);
        self.systems.remove(&entity).is_some()
    }

    pub fn system(&self, entity: EntityId) -> Option<&ParticleSystem> {
        self.systems.get(&entity)
    }

    pub fn system_mut(&mut self, entity: EntityId) -> Option<&mut ParticleSystem> {
        self.systems.get_mut(&entity)
    }

    pub fn system_count(&self) -> usize {
        self.systems.len()
    }

    pub fn snapshot(&self, entity: EntityId) -> Option<ParticleSystemSnapshot> {
        let system = self.systems.get(&entity)?;
        Some(ParticleSystemSnapshot {
            entity,
            seed: system.seed(),
            duration: system.duration(),
            looping: system.is_looping(),
            state: system.state(),
            emitting: system.is_emitting(),
            emission_rate: system.emission_rate(),
            shape: system.shape(),
            live_particle_count: system.get_particles().len(),
            stopped_count: system.stopped_count(),
            disabled: system.is_disabled(),
            destroyed: system.is_destroyed(),
        })
    }

    pub fn play(&mut self, entity: EntityId) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.play();
        true
    }

    pub fn pause(&mut self, entity: EntityId) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.pause();
        true
    }

    pub fn stop(&mut self, entity: EntityId, action: StopAction) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.stop(action);
        true
    }

    pub fn stop_with_behavior(&mut self, entity: EntityId, clear: bool) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.stop(StopAction::None);
        if clear {
            system.clear();
            self.rebuild_draw_list();
        }
        true
    }

    pub fn clear(&mut self, entity: EntityId) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.clear();
        self.rebuild_draw_list();
        true
    }

    pub fn simulate(&mut self, entity: EntityId, delta_time: f32, restart: bool) -> bool {
        if !delta_time.is_finite() || delta_time < 0.0 {
            return false;
        }
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        if restart {
            system.stop(StopAction::None);
            system.clear();
            system.play();
        } else if system.state() != ParticleSystemState::Playing {
            system.play();
        }
        if delta_time > 0.0 {
            system.simulate(delta_time);
        }
        let sub_events = system.drain_sub_emitter_events();
        system.pause();
        self.dispatch_sub_emitter_events(&sub_events);
        self.rebuild_draw_list();
        true
    }

    pub fn emit(&mut self, entity: EntityId, count: u32) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.emit(count);
        self.rebuild_draw_list();
        true
    }

    pub fn emit_with_params(&mut self, entity: EntityId, params: EmitParams, count: u32) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.emit_with_params(params, count);
        self.rebuild_draw_list();
        true
    }

    pub fn set_curves(&mut self, entity: EntityId, curves: ParticlePropertyCurves) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        if let Some(velocity) = curves.velocity {
            system.set_velocity_over_lifetime(velocity);
        }
        if let Some(force) = curves.force {
            system.set_force_over_lifetime(force);
        }
        if let Some(color) = curves.color {
            system.set_color_over_lifetime(color);
        }
        if let Some(size) = curves.size {
            system.set_size_over_lifetime(size);
        }
        true
    }

    pub fn set_velocity_curve(&mut self, entity: EntityId, curve: Curve<3>) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.set_velocity_over_lifetime(curve);
        true
    }

    pub fn particles(&self, entity: EntityId) -> Option<&[Particle]> {
        self.systems.get(&entity).map(ParticleSystem::get_particles)
    }

    pub fn set_particles(&mut self, entity: EntityId, particles: Vec<Particle>) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.set_particles(particles);
        true
    }

    pub fn set_custom_particle_data(
        &mut self,
        entity: EntityId,
        stream: CustomParticleDataStream,
        data: &[[f32; 4]],
    ) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.set_custom_particle_data(stream, data);
        true
    }

    pub fn get_custom_particle_data(
        &self,
        entity: EntityId,
        stream: CustomParticleDataStream,
    ) -> Option<&[[f32; 4]]> {
        self.systems
            .get(&entity)
            .map(|system| system.get_custom_particle_data(stream))
    }

    pub fn add_force_field(&mut self, entity: EntityId, field: ParticleSystemForceField) -> bool {
        let Some(system) = self.systems.get_mut(&entity) else {
            return false;
        };
        system.add_force_field(field);
        true
    }

    pub fn step_all(&mut self, delta_time: f32, physics_world: Option<&World>) {
        let mut destroyed_entities = Vec::new();
        let mut sub_events = Vec::new();
        for (entity, system) in &mut self.systems {
            if !system.is_disabled() && !system.is_destroyed() {
                system.simulate(delta_time);
                if let Some(world) = physics_world {
                    system.update_collisions(world);
                }
                sub_events.extend(system.drain_sub_emitter_events());
            }
            if system.is_destroyed() {
                destroyed_entities.push(*entity);
            }
        }
        self.dispatch_sub_emitter_events(&sub_events);
        for entity in destroyed_entities {
            self.systems.remove(&entity);
        }
        self.rebuild_draw_list();
    }

    fn dispatch_sub_emitter_events(
        &mut self,
        events: &[unitas_physics::particles::SubEmitterEvent],
    ) {
        for event in events {
            let Some(child) = self.systems.get_mut(&event.sub_emitter) else {
                continue;
            };
            if child.is_disabled() || child.is_destroyed() {
                continue;
            }
            child.set_emit_position(event.position);
            child.emit(event.emit_count);
        }
    }

    fn rebuild_draw_list(&mut self) {
        let mut draw_list = Vec::new();
        for (entity, system) in &self.systems {
            let uvs = system.particle_uvs();
            for (index, particle) in system.get_particles().iter().enumerate() {
                let uv_rect = uvs
                    .get(index)
                    .map_or(ParticleUv::default().uv_rect, |uv| uv.uv_rect);
                draw_list.push(ParticleDrawItem {
                    entity: *entity,
                    position: particle.position,
                    size: particle.size,
                    color: particle.color,
                    uv_rect,
                    blend: self.system_blend(*entity),
                });
            }
        }
        self.draw_list = draw_list;
    }

    pub fn collision_events(&self, entity: EntityId) -> Option<&[ParticleCollisionEvent]> {
        self.systems
            .get(&entity)
            .map(ParticleSystem::get_collision_events)
    }

    pub fn trigger_events(&self, entity: EntityId) -> Option<&[ParticleTriggerEvent]> {
        self.systems
            .get(&entity)
            .map(ParticleSystem::get_trigger_events)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn particle_runtime_world_control_and_state_queries() {
        let mut world = ParticleRuntimeWorld::new();
        let entity = EntityId::new(42);
        assert!(!world.has_system(entity));
        world.ensure_system(entity);
        assert!(world.has_system(entity));
        assert!(world.is_playing(entity));
        assert!(!world.is_paused(entity));
        assert!(!world.is_stopped(entity));
        assert_eq!(world.particle_count(entity), 0);

        assert!(world.emit(entity, 5));
        assert_eq!(world.particle_count(entity), 5);
        assert_eq!(world.draw_list().len(), 5);

        assert!(world.pause(entity));
        assert!(!world.is_playing(entity));
        assert!(world.is_paused(entity));
        assert!(!world.is_stopped(entity));

        assert!(world.play(entity));
        assert!(world.is_playing(entity));
        assert!(!world.is_paused(entity));

        assert!(world.stop_with_behavior(entity, false));
        assert!(!world.is_playing(entity));
        assert!(world.is_stopped(entity));
        assert_eq!(world.particle_count(entity), 5);

        assert!(world.stop_with_behavior(entity, true));
        assert_eq!(world.particle_count(entity), 0);
        assert!(world.draw_list().is_empty());

        assert!(world.emit(entity, 3));
        assert!(world.simulate(entity, 0.25, true));
        assert_eq!(world.particle_count(entity), 0);
        assert!(world.is_paused(entity));
    }
}

fn apply_particle_binding(system: &mut ParticleSystem, binding: &ParticleSystemBinding) {
    system.set_duration(binding.duration);
    system.set_looping(binding.looping);
    system.set_max_particles(binding.max_particles);
    system.set_emission_rate(binding.emission_rate);
    system.set_gravity_modifier(binding.gravity_modifier);
    system.set_shape(physics_shape(binding.shape));
    system.set_emit_params(EmitParams {
        start_speed: binding.start_speed,
        start_size: binding.start_size,
        start_lifetime: binding.start_lifetime,
        start_color: binding.start_color,
    });
    system.set_bursts(
        binding
            .bursts
            .iter()
            .map(|burst| ParticleBurst::new(burst.time, burst.count, burst.cycles, burst.interval))
            .collect(),
    );
    if let Some(curve) = binding.velocity_over_lifetime {
        system.set_velocity_over_lifetime(Curve::new(curve.start, curve.end));
    }
    if let Some(curve) = binding.force_over_lifetime {
        system.set_force_over_lifetime(Curve::new(curve.start, curve.end));
    }
    if let Some(curve) = binding.color_over_lifetime {
        system.set_color_over_lifetime(Curve::new(curve.start, curve.end));
    }
    if let Some(curve) = binding.size_over_lifetime {
        system.set_size_over_lifetime(Curve::new(curve.start, curve.end));
    }
    system.set_sub_emitters(
        binding
            .sub_emitters
            .iter()
            .map(|sub| {
                SubEmitterConfig::new(
                    physics_sub_trigger(sub.trigger),
                    sub.sub_emitter,
                    sub.emit_count,
                )
                .with_probability(sub.emit_probability)
            })
            .collect(),
    );
    system.set_texture_sheet_animation(binding.texture_sheet_animation.map(physics_sheet));
}

fn physics_shape(shape: ParticleShapeBinding) -> ParticleShape {
    match shape {
        ParticleShapeBinding::Point => ParticleShape::Point,
        ParticleShapeBinding::Sphere { radius } => ParticleShape::Sphere { radius },
        ParticleShapeBinding::Cone { angle, radius } => ParticleShape::Cone { angle, radius },
        ParticleShapeBinding::Box { size } => ParticleShape::Box { size },
        ParticleShapeBinding::Mesh { bounds } => ParticleShape::Mesh { bounds },
    }
}

fn physics_sub_trigger(trigger: ParticleSubEmitterTriggerBinding) -> SubEmitterTrigger {
    match trigger {
        ParticleSubEmitterTriggerBinding::Birth => SubEmitterTrigger::Birth,
        ParticleSubEmitterTriggerBinding::Collision => SubEmitterTrigger::Collision,
        ParticleSubEmitterTriggerBinding::Death => SubEmitterTrigger::Death,
        ParticleSubEmitterTriggerBinding::Trigger => SubEmitterTrigger::Trigger,
    }
}

fn physics_sheet(
    sheet: unitas_asset::particle::ParticleTextureSheetBinding,
) -> TextureSheetAnimation {
    let animation_type = match sheet.animation_type {
        ParticleTextureSheetTypeBinding::WholeSheet => TextureSheetAnimationType::WholeSheet,
        ParticleTextureSheetTypeBinding::SingleRow => TextureSheetAnimationType::SingleRow,
    };
    TextureSheetAnimation::new(sheet.tiles_x, sheet.tiles_y)
        .with_animation_type(animation_type)
        .with_row_index(sheet.row_index)
        .with_cycles(sheet.cycles)
        .with_start_frame(sheet.start_frame)
        .with_frame_over_time(Curve::new(
            sheet.frame_over_time.start,
            sheet.frame_over_time.end,
        ))
}

#[derive(Default)]
pub struct ParticleRuntimeWorld2D {
    systems: BTreeMap<EntityId, ParticleSystem2D>,
}

impl ParticleRuntimeWorld2D {
    pub fn new() -> Self {
        Self {
            systems: BTreeMap::new(),
        }
    }

    pub fn register_system(&mut self, entity: EntityId, seed: u64) -> &mut ParticleSystem2D {
        self.systems
            .entry(entity)
            .or_insert_with(|| ParticleSystem2D::new(seed))
    }

    pub fn insert_system(&mut self, entity: EntityId, system: ParticleSystem2D) {
        self.systems.insert(entity, system);
    }

    pub fn remove_system(&mut self, entity: EntityId) -> bool {
        self.systems.remove(&entity).is_some()
    }

    pub fn system(&self, entity: EntityId) -> Option<&ParticleSystem2D> {
        self.systems.get(&entity)
    }

    pub fn system_mut(&mut self, entity: EntityId) -> Option<&mut ParticleSystem2D> {
        self.systems.get_mut(&entity)
    }

    pub fn system_count(&self) -> usize {
        self.systems.len()
    }

    pub fn step_all(&mut self, delta_time: f32, physics_world: Option<&World2D>) {
        let mut destroyed_entities = Vec::new();
        let mut sub_events = Vec::new();
        for (entity, system) in &mut self.systems {
            if !system.is_disabled() && !system.is_destroyed() {
                system.system_mut().simulate(delta_time);
                if let Some(world) = physics_world {
                    system.update_collisions(world);
                }
                sub_events.extend(system.system_mut().drain_sub_emitter_events());
            }
            if system.is_destroyed() {
                destroyed_entities.push(*entity);
            }
        }
        for event in sub_events {
            let Some(child) = self.systems.get_mut(&event.sub_emitter) else {
                continue;
            };
            if child.is_disabled() || child.is_destroyed() {
                continue;
            }
            child.system_mut().set_emit_position(event.position);
            child.system_mut().emit(event.emit_count);
        }
        for entity in destroyed_entities {
            self.systems.remove(&entity);
        }
    }

    pub fn collision_events(&self, entity: EntityId) -> Option<&[ParticleCollisionEvent2D]> {
        self.systems
            .get(&entity)
            .map(ParticleSystem2D::get_collision_events)
    }

    pub fn trigger_events(&self, entity: EntityId) -> Option<&[ParticleTriggerEvent2D]> {
        self.systems
            .get(&entity)
            .map(ParticleSystem2D::get_trigger_events)
    }
}
