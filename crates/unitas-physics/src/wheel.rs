use unitas_core::EntityId;

use crate::body::{add, dot, multiply_rotation, normalize_rotation, rotate_vector, subtract};
use crate::query::normalize;
use crate::world::World;

const DEFAULT_RADIUS: f64 = 0.35;
const DEFAULT_WHEEL_MASS: f64 = 30.0;
const DEFAULT_SUSPENSION_DISTANCE: f64 = 0.3;
const MINIMUM_BODY_DIMENSION: f64 = 0.5;
const BUMP_STOP_FACTOR: f64 = 10.0;
const RAD_PER_MINUTE: f64 = 60.0 / std::f64::consts::TAU;
/// The most substeps the transient predictor runs for one tick.
const MAX_SUBSTEPS: usize = 15;
const MAX_TRANSIENT_ANGULAR_GROWTH: f64 = 2.0;
/// The wheel spread below which the wheels share one place and the vehicle
/// has no wheelbase to resist the drive reaction.
const COINCIDENT_WHEEL_SPREAD: f64 = 0.05;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum WheelError {
    InvalidWheelDesc,
    InvalidVehicle,
    InvalidDeltaTime(f64),
}

impl std::fmt::Display for WheelError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidWheelDesc => {
                write!(formatter, "invalid wheel collider description")
            }
            Self::InvalidVehicle => write!(formatter, "invalid vehicle configuration"),
            Self::InvalidDeltaTime(delta_seconds) => write!(
                formatter,
                "delta seconds {delta_seconds} is not a finite positive number"
            ),
        }
    }
}

impl std::error::Error for WheelError {}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelFrictionCurve {
    pub extremum_slip: f64,
    pub extremum_value: f64,
    pub asymptote_slip: f64,
    pub asymptote_value: f64,
    pub stiffness: f64,
}

impl WheelFrictionCurve {
    pub fn new(
        extremum_slip: f64,
        extremum_value: f64,
        asymptote_slip: f64,
        asymptote_value: f64,
        stiffness: f64,
    ) -> Self {
        Self {
            extremum_slip,
            extremum_value,
            asymptote_slip,
            asymptote_value,
            stiffness,
        }
    }

    pub fn evaluate(&self, slip: f64) -> f64 {
        let magnitude = slip.abs();
        if !magnitude.is_finite() {
            return 0.0;
        }
        if magnitude <= self.extremum_slip {
            return self.extremum_value;
        }
        if magnitude >= self.asymptote_slip {
            return self.asymptote_value;
        }
        let span = self.asymptote_slip - self.extremum_slip;
        if span <= 0.0 {
            return self.asymptote_value;
        }
        let blend = (magnitude - self.extremum_slip) / span;
        self.extremum_value + blend * (self.asymptote_value - self.extremum_value)
    }
}

impl Default for WheelFrictionCurve {
    fn default() -> Self {
        Self::new(0.01, 1.0, 0.5, 0.75, 1.0)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SuspensionSpring {
    pub spring: f64,
    pub damper: f64,
    pub target_position: f64,
}

impl SuspensionSpring {
    pub fn new(spring: f64, damper: f64, target_position: f64) -> Self {
        Self {
            spring,
            damper,
            target_position,
        }
    }
}

impl Default for SuspensionSpring {
    fn default() -> Self {
        Self::new(40_000.0, 4_000.0, 0.5)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelDesc {
    pub radius: f64,
    pub mass: f64,
    pub suspension_distance: f64,
    pub suspension_spring: SuspensionSpring,
    pub motor_torque: f64,
    pub brake_torque: f64,
    pub steer_angle_deg: f64,
    pub has_motor: bool,
    pub has_steer: bool,
    pub forward_friction: WheelFrictionCurve,
    pub sideways_friction: WheelFrictionCurve,
}

impl WheelDesc {
    pub fn new(radius: f64, suspension_distance: f64) -> Result<Self, WheelError> {
        let desc = Self {
            radius,
            mass: DEFAULT_WHEEL_MASS,
            suspension_distance,
            suspension_spring: SuspensionSpring::default(),
            motor_torque: 0.0,
            brake_torque: 0.0,
            steer_angle_deg: 0.0,
            has_motor: false,
            has_steer: false,
            forward_friction: WheelFrictionCurve::default(),
            sideways_friction: WheelFrictionCurve::default(),
        };
        desc.validate()?;
        Ok(desc)
    }

    pub fn validate(&self) -> Result<(), WheelError> {
        let valid = self.radius.is_finite()
            && self.radius > 0.0
            && self.mass.is_finite()
            && self.mass > 0.0
            && self.suspension_distance.is_finite()
            && self.suspension_distance > 0.0
            && self.suspension_spring.spring.is_finite()
            && self.suspension_spring.spring >= 0.0
            && self.suspension_spring.damper.is_finite()
            && self.suspension_spring.damper >= 0.0
            && self.suspension_spring.target_position.is_finite()
            && (0.0..=1.0).contains(&self.suspension_spring.target_position)
            && self.motor_torque.is_finite()
            && self.brake_torque.is_finite()
            && self.brake_torque >= 0.0
            && self.steer_angle_deg.is_finite();
        if !valid {
            return Err(WheelError::InvalidWheelDesc);
        }
        Ok(())
    }

    pub fn with_mass(mut self, mass: f64) -> Self {
        self.mass = mass;
        self
    }

    pub fn with_suspension_spring(mut self, spring: SuspensionSpring) -> Self {
        self.suspension_spring = spring;
        self
    }

    pub fn with_motor_torque(mut self, motor_torque: f64) -> Self {
        self.motor_torque = motor_torque.max(0.0);
        self.has_motor = true;
        self
    }

    pub fn with_brake_torque(mut self, brake_torque: f64) -> Self {
        self.brake_torque = brake_torque.max(0.0);
        self
    }

    pub fn with_steer_angle(mut self, steer_angle_deg: f64) -> Self {
        self.steer_angle_deg = steer_angle_deg;
        self.has_steer = true;
        self
    }

    pub fn with_forward_friction(mut self, curve: WheelFrictionCurve) -> Self {
        self.forward_friction = curve;
        self
    }

    pub fn with_sideways_friction(mut self, curve: WheelFrictionCurve) -> Self {
        self.sideways_friction = curve;
        self
    }
}

impl Default for WheelDesc {
    fn default() -> Self {
        match Self::new(DEFAULT_RADIUS, DEFAULT_SUSPENSION_DISTANCE) {
            Ok(desc) => desc,
            Err(_) => Self {
                radius: DEFAULT_RADIUS,
                mass: DEFAULT_WHEEL_MASS,
                suspension_distance: DEFAULT_SUSPENSION_DISTANCE,
                suspension_spring: SuspensionSpring::default(),
                motor_torque: 0.0,
                brake_torque: 0.0,
                steer_angle_deg: 0.0,
                has_motor: false,
                has_steer: false,
                forward_friction: WheelFrictionCurve::default(),
                sideways_friction: WheelFrictionCurve::default(),
            },
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GroundHit {
    pub entity: EntityId,
    pub point: [f64; 3],
    pub normal: [f64; 3],
    pub forward_dir: [f64; 3],
    pub sideways_dir: [f64; 3],
    pub forward_slip: f64,
    pub sideways_slip: f64,
    pub compression: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct WheelCollider {
    desc: WheelDesc,
    local_position: [f64; 3],
    is_grounded: bool,
    compression: f64,
    angular_velocity: f64,
    rotation_angle: f64,
    sprung_mass: f64,
    ground_hit: Option<GroundHit>,
}

impl WheelCollider {
    pub fn new(desc: WheelDesc, local_position: [f64; 3]) -> Result<Self, WheelError> {
        desc.validate()?;
        if !local_position.iter().all(|component| component.is_finite()) {
            return Err(WheelError::InvalidWheelDesc);
        }
        Ok(Self {
            desc,
            local_position,
            is_grounded: false,
            compression: 0.0,
            angular_velocity: 0.0,
            rotation_angle: 0.0,
            sprung_mass: 0.0,
            ground_hit: None,
        })
    }

    pub fn desc(&self) -> &WheelDesc {
        &self.desc
    }

    pub fn desc_mut(&mut self) -> &mut WheelDesc {
        &mut self.desc
    }

    pub fn local_position(&self) -> [f64; 3] {
        self.local_position
    }

    pub fn is_grounded(&self) -> bool {
        self.is_grounded
    }

    pub fn compression(&self) -> f64 {
        self.compression
    }

    pub fn angular_velocity(&self) -> f64 {
        self.angular_velocity
    }

    pub fn rpm(&self) -> f64 {
        self.angular_velocity * RAD_PER_MINUTE
    }

    pub fn sprung_mass(&self) -> f64 {
        self.sprung_mass
    }

    pub fn ground_hit(&self) -> Option<&GroundHit> {
        self.ground_hit.as_ref()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Vehicle {
    mass: f64,
    inertia: [f64; 3],
    position: [f64; 3],
    velocity: [f64; 3],
    rotation: [f64; 4],
    angular_velocity: [f64; 3],
    wheels: Vec<WheelCollider>,
    excluded_entity: Option<EntityId>,
    layer_mask: u32,
    substep_speed_threshold: f64,
    steps_below_threshold: usize,
    steps_above_threshold: usize,
    contact_storage: ContactStorage,
}

/// The storage of the wheel contacts of a tick. The vehicle owns it so a
/// warmed tick reuses the buffer instead of allocating a new one. It holds
/// no simulation state of its own, so it takes no part in the equality of
/// a vehicle.
#[derive(Clone, Debug, Default)]
struct ContactStorage(Vec<Option<crate::query::QueryHit>>);

impl PartialEq for ContactStorage {
    fn eq(&self, _other: &Self) -> bool {
        true
    }
}

impl Vehicle {
    pub fn new(mass: f64, mut wheels: Vec<WheelCollider>) -> Result<Self, WheelError> {
        if !mass.is_finite() || mass <= 0.0 || wheels.is_empty() {
            return Err(WheelError::InvalidVehicle);
        }
        let per_wheel_sprung = mass / wheels.len() as f64;
        for wheel in &mut wheels {
            wheel.sprung_mass = per_wheel_sprung;
        }
        let inertia = body_inertia(mass, &wheels);
        Ok(Self {
            mass,
            inertia,
            position: [0.0; 3],
            velocity: [0.0; 3],
            rotation: crate::body::IDENTITY_ROTATION,
            angular_velocity: [0.0; 3],
            wheels,
            excluded_entity: None,
            layer_mask: u32::MAX,
            substep_speed_threshold: 5.0,
            steps_below_threshold: 1,
            steps_above_threshold: 1,
            contact_storage: ContactStorage::default(),
        })
    }

    pub fn configure_vehicle_substeps(
        &mut self,
        speed_threshold: f64,
        steps_below_threshold: usize,
        steps_above_threshold: usize,
    ) -> Result<(), WheelError> {
        if !speed_threshold.is_finite()
            || speed_threshold < 0.0
            || steps_below_threshold == 0
            || steps_above_threshold == 0
        {
            return Err(WheelError::InvalidVehicle);
        }
        self.substep_speed_threshold = speed_threshold;
        self.steps_below_threshold = steps_below_threshold;
        self.steps_above_threshold = steps_above_threshold;
        Ok(())
    }

    pub fn vehicle_substeps(&self) -> (f64, usize, usize) {
        (
            self.substep_speed_threshold,
            self.steps_below_threshold,
            self.steps_above_threshold,
        )
    }

    pub fn wheel_world_pose(&self, index: usize) -> Option<([f64; 3], [f64; 4])> {
        let wheel = self.wheels.get(index)?;
        let attachment = add(
            self.position,
            rotate_vector(self.rotation, wheel.local_position),
        );
        let down = rotate_vector(self.rotation, [0.0, -1.0, 0.0]);
        let extension = (wheel.desc.suspension_distance - wheel.compression).max(0.0);
        let world_pos = add(attachment, scale(down, extension));
        let steer_rad = if wheel.desc.has_steer {
            wheel.desc.steer_angle_deg.to_radians()
        } else {
            0.0
        };
        let steer_quat = [0.0, (steer_rad * 0.5).sin(), 0.0, (steer_rad * 0.5).cos()];
        let spin_quat = [
            (wheel.rotation_angle * 0.5).sin(),
            0.0,
            0.0,
            (wheel.rotation_angle * 0.5).cos(),
        ];
        let world_rot = normalize_rotation(multiply_rotation(
            self.rotation,
            multiply_rotation(steer_quat, spin_quat),
        ));
        Some((world_pos, world_rot))
    }

    pub fn with_position(mut self, position: [f64; 3]) -> Self {
        self.position = position;
        self
    }

    pub fn with_velocity(mut self, velocity: [f64; 3]) -> Self {
        self.velocity = velocity;
        self
    }

    pub fn with_rotation(mut self, rotation: [f64; 4]) -> Self {
        self.rotation = normalize_rotation(rotation);
        self
    }

    pub fn with_excluded_entity(mut self, entity: EntityId) -> Self {
        self.excluded_entity = Some(entity);
        self
    }

    pub fn with_ground_layer_mask(mut self, layer_mask: u32) -> Self {
        self.layer_mask = layer_mask;
        self
    }

    pub fn wheels(&self) -> &[WheelCollider] {
        &self.wheels
    }

    pub fn wheels_mut(&mut self) -> &mut [WheelCollider] {
        &mut self.wheels
    }

    pub fn wheel(&self, index: usize) -> Option<&WheelCollider> {
        self.wheels.get(index)
    }

    pub fn wheel_mut(&mut self, index: usize) -> Option<&mut WheelCollider> {
        self.wheels.get_mut(index)
    }

    pub fn position(&self) -> [f64; 3] {
        self.position
    }

    pub fn velocity(&self) -> [f64; 3] {
        self.velocity
    }

    pub fn rotation(&self) -> [f64; 4] {
        self.rotation
    }

    pub fn angular_velocity(&self) -> [f64; 3] {
        self.angular_velocity
    }

    pub fn mass(&self) -> f64 {
        self.mass
    }

    pub fn forward_direction(&self) -> [f64; 3] {
        rotate_vector(self.rotation, [0.0, 0.0, 1.0])
    }

    pub fn grounded_wheel_count(&self) -> usize {
        self.wheels.iter().filter(|wheel| wheel.is_grounded).count()
    }

    pub fn set_pose(&mut self, position: [f64; 3], rotation: [f64; 4]) {
        self.position = position;
        self.rotation = normalize_rotation(rotation);
    }

    pub fn set_motion(&mut self, velocity: [f64; 3], angular_velocity: [f64; 3]) {
        self.velocity = velocity;
        self.angular_velocity = angular_velocity;
    }

    pub fn suspension_forces(
        &mut self,
        world: &World,
        delta_seconds: f64,
    ) -> Result<([f64; 3], [f64; 3]), WheelError> {
        let gravity = world.gravity();
        let damping_scale = self.damping_scale(delta_seconds, self.inertia);
        self.wheel_forces(
            world,
            delta_seconds,
            scale(gravity, self.mass),
            damping_scale,
        )
    }

    /// The tire and suspension forces of a tick. The world owns the gravity
    /// on this path, so the returned force carries the tire and suspension
    /// forces alone.
    ///
    /// A damper force of `c * v` turns a body moving at `v` into
    /// `v * (1 - dt * c / m)`, which grows without bound once `dt * c / m`
    /// passes two. The runtime integrates the chassis explicitly, so the
    /// forces of a tick whose damper ratio passes that bound are evaluated
    /// on a transient chassis state instead: the predictor advances that
    /// state in substeps and hands the world the average of the substep
    /// forces, which carries the impulse the substepped run produced. The
    /// real body is never touched by the predictor.
    pub fn tire_and_suspension_forces(
        &mut self,
        world: &World,
        delta_seconds: f64,
    ) -> Result<([f64; 3], [f64; 3]), WheelError> {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return Err(WheelError::InvalidDeltaTime(delta_seconds));
        }
        let substeps = self.substep_count(delta_seconds, world);
        if substeps == 1 {
            let damping_scale = self.damping_scale(delta_seconds, self.inertia);
            return self.wheel_forces(world, delta_seconds, [0.0; 3], damping_scale);
        }
        self.substepped_forces(world, delta_seconds, substeps)
    }

    /// The inertia the world integrates the chassis with. The world owns the
    /// body the vehicle belongs to, so its inertia decides how fast the
    /// chassis reacts to a torque; the substep count and the transient state
    /// have to follow it, or the transient damps a mode the world does not
    /// have.
    fn effective_inertia(&self, world: &World) -> [f64; 3] {
        self.excluded_entity
            .and_then(|entity| world.angular_inertia(entity))
            .filter(|inertia| inertia.iter().all(|value| *value > 0.0))
            .unwrap_or(self.inertia)
    }

    /// The number of substeps the transient predictor runs for a tick: the
    /// worst of the vertical, pitch and roll damper modes decides how many
    /// substeps keep the explicit damper update inside its stable bound.
    fn substep_count(&self, delta_seconds: f64, world: &World) -> usize {
        let ratio = self.modal_ratio(delta_seconds, self.effective_inertia(world));
        if !ratio.is_finite() || ratio <= 1.0 {
            return 1;
        }
        (ratio.ceil() as usize).clamp(1, MAX_SUBSTEPS)
    }

    /// The worst of the three damper modes of the vehicle: the damper acts
    /// along the body's up axis at every wheel, so it damps the vertical,
    /// pitch and roll modes with different effective masses, and the worst
    /// mode sets the share the damper may take.
    fn modal_ratio(&self, delta_seconds: f64, inertia: [f64; 3]) -> f64 {
        let mut vertical = 0.0;
        let mut pitch = 0.0;
        let mut roll = 0.0;
        for wheel in &self.wheels {
            let damping = wheel.desc.suspension_spring.damper;
            let position = wheel.local_position;
            vertical += damping;
            pitch += damping * position[2] * position[2];
            roll += damping * position[0] * position[0];
        }
        if vertical <= 0.0 {
            return 0.0;
        }
        let mass = self.mass.max(1.0);
        let mut ratio = delta_seconds * vertical / mass;
        if inertia[0] > 0.0 {
            ratio = ratio.max(delta_seconds * pitch / inertia[0]);
        }
        if inertia[2] > 0.0 {
            ratio = ratio.max(delta_seconds * roll / inertia[2]);
        }
        ratio
    }

    /// The share of the damper force an explicit integrator may take at the
    /// step it is evaluated on: the full damper while the modal ratio stays
    /// inside the stable bound, and the implicit share beyond it.
    fn damping_scale(&self, delta_seconds: f64, inertia: [f64; 3]) -> f64 {
        let ratio = self.modal_ratio(delta_seconds, inertia);
        if ratio <= 1.0 {
            1.0
        } else {
            // The inertia estimate reads the body's shape from the wheel
            // spread, which can overstate it; halving the share keeps the
            // bound on the safe side of the estimate.
            1.0 / (1.0 + 2.0 * ratio)
        }
    }

    /// The angular speed the transient predictor may add to the chassis state
    /// it starts from. A vehicle whose wheels stand at the same place has no
    /// wheelbase to resist the drive reaction, so the chassis torque turns the
    /// predictor over and the runaway suspension force destroys the wheel
    /// contact geometry. The predictor bounds the rotation it adds to the
    /// chassis motion it starts from, so a runaway stays a bounded prediction.
    /// A vehicle with a wheelbase resists the reaction itself, so its
    /// prediction stays unbounded and its tire forces keep their own bound.
    fn transient_angular_limit(&self, snapshot: &VehicleFrame) -> f64 {
        if self.wheel_spread() <= COINCIDENT_WHEEL_SPREAD {
            magnitude(snapshot.angular_velocity) + MAX_TRANSIENT_ANGULAR_GROWTH
        } else {
            f64::INFINITY
        }
    }

    /// The largest distance between any two wheel attachment points.
    fn wheel_spread(&self) -> f64 {
        let mut spread: f64 = 0.0;
        for (index, wheel) in self.wheels.iter().enumerate() {
            for other in &self.wheels[index + 1..] {
                let delta = subtract(wheel.local_position(), other.local_position());
                spread = spread.max(magnitude(delta));
            }
        }
        spread
    }

    /// The tire and suspension forces of a tick, evaluated in substeps on a
    /// transient chassis state that the predictor advances and discards.
    fn substepped_forces(
        &mut self,
        world: &World,
        delta_seconds: f64,
        substeps: usize,
    ) -> Result<([f64; 3], [f64; 3]), WheelError> {
        let snapshot = VehicleFrame {
            position: self.position,
            velocity: self.velocity,
            rotation: self.rotation,
            angular_velocity: self.angular_velocity,
            excluded_entity: self.excluded_entity,
            layer_mask: self.layer_mask,
        };
        // One sphere cast per wheel per tick, taken from the snapshot
        // attachment points. The contacts live in the storage of the
        // vehicle, which is sized to the wheel count once and reused by
        // every later tick, so a warmed tick does not allocate.
        let wheel_count = self.wheels.len();
        self.contact_storage.0.resize(wheel_count, None);
        let storage = &mut self.contact_storage.0;
        for (index, wheel) in self.wheels.iter().enumerate() {
            storage[index] = cast_wheel(world, &snapshot, wheel);
        }
        let step = delta_seconds / substeps as f64;
        let inertia = self.effective_inertia(world);
        let damping_scale = self.damping_scale(step, inertia);
        let gravity = scale(world.gravity(), self.mass);
        let mass = self.mass;
        let inputs = StepInputs {
            damping_scale,
            contacts: self.wheels.len(),
        };
        let mut transient = snapshot.clone();
        let mut force = [0.0; 3];
        let mut torque = [0.0; 3];
        let hits = &self.contact_storage.0;
        for _ in 0..substeps {
            let mut wheel_force = [0.0; 3];
            let mut wheel_torque = [0.0; 3];
            for (index, wheel) in self.wheels.iter_mut().enumerate() {
                let (current_force, current_torque) = step_wheel(
                    wheel,
                    &snapshot,
                    &transient,
                    world,
                    step,
                    &inputs,
                    hits[index].as_ref(),
                );
                wheel_force = add(wheel_force, current_force);
                wheel_torque = add(wheel_torque, current_torque);
            }
            force = add(force, wheel_force);
            torque = add(torque, wheel_torque);
            // The transient carries the world gravity, which the runtime
            // world applies to the real body on its own.
            integrate_frame(
                &mut transient,
                add(gravity, wheel_force),
                wheel_torque,
                step,
                mass,
                inertia,
                self.transient_angular_limit(&snapshot),
            );
        }
        let count = substeps as f64;
        Ok((scale(force, 1.0 / count), scale(torque, 1.0 / count)))
    }

    fn wheel_forces(
        &mut self,
        world: &World,
        delta_seconds: f64,
        base: [f64; 3],
        damping_scale: f64,
    ) -> Result<([f64; 3], [f64; 3]), WheelError> {
        if !delta_seconds.is_finite() || delta_seconds <= 0.0 {
            return Err(WheelError::InvalidDeltaTime(delta_seconds));
        }
        let frame = VehicleFrame {
            position: self.position,
            velocity: self.velocity,
            rotation: self.rotation,
            angular_velocity: self.angular_velocity,
            excluded_entity: self.excluded_entity,
            layer_mask: self.layer_mask,
        };
        let mut force = base;
        let mut torque = [0.0; 3];
        let inputs = StepInputs {
            damping_scale,
            contacts: self.wheels.len(),
        };
        for wheel in &mut self.wheels {
            let hit = cast_wheel(world, &frame, wheel);
            let (wheel_force, wheel_torque) = step_wheel(
                wheel,
                &frame,
                &frame,
                world,
                delta_seconds,
                &inputs,
                hit.as_ref(),
            );
            force = add(force, wheel_force);
            torque = add(torque, wheel_torque);
        }
        Ok((force, torque))
    }

    pub fn step(&mut self, world: &World, delta_seconds: f64) -> Result<(), WheelError> {
        let (force, torque) = self.suspension_forces(world, delta_seconds)?;
        self.integrate(force, torque, delta_seconds);
        Ok(())
    }

    fn integrate(&mut self, force: [f64; 3], torque: [f64; 3], delta_seconds: f64) {
        let acceleration = [
            force[0] / self.mass,
            force[1] / self.mass,
            force[2] / self.mass,
        ];
        self.velocity = add(self.velocity, scale(acceleration, delta_seconds));
        self.position = add(self.position, scale(self.velocity, delta_seconds));

        let momentum = [
            self.inertia[0] * self.angular_velocity[0],
            self.inertia[1] * self.angular_velocity[1],
            self.inertia[2] * self.angular_velocity[2],
        ];
        let gyroscopic = cross(self.angular_velocity, momentum);
        let angular_acceleration = [
            (torque[0] - gyroscopic[0]) / self.inertia[0],
            (torque[1] - gyroscopic[1]) / self.inertia[1],
            (torque[2] - gyroscopic[2]) / self.inertia[2],
        ];
        self.angular_velocity = add(
            self.angular_velocity,
            scale(angular_acceleration, delta_seconds),
        );

        let derivative = rotation_derivative(self.rotation, self.angular_velocity);
        let integrated = [
            self.rotation[0] + 0.5 * delta_seconds * derivative[0],
            self.rotation[1] + 0.5 * delta_seconds * derivative[1],
            self.rotation[2] + 0.5 * delta_seconds * derivative[2],
            self.rotation[3] + 0.5 * delta_seconds * derivative[3],
        ];
        self.rotation = normalize_rotation(integrated);
    }
}

#[derive(Clone)]
struct VehicleFrame {
    position: [f64; 3],
    velocity: [f64; 3],
    rotation: [f64; 4],
    angular_velocity: [f64; 3],
    excluded_entity: Option<EntityId>,
    layer_mask: u32,
}

fn body_inertia(mass: f64, wheels: &[WheelCollider]) -> [f64; 3] {
    let mut extent_x = 0.0_f64;
    let mut extent_y = 0.0_f64;
    let mut extent_z = 0.0_f64;
    for wheel in wheels {
        let position = wheel.local_position();
        extent_x = extent_x.max(position[0].abs());
        extent_y = extent_y.max(position[1].abs());
        extent_z = extent_z.max(position[2].abs());
    }
    let width = (2.0 * extent_x).max(MINIMUM_BODY_DIMENSION);
    let height = (2.0 * extent_y).max(MINIMUM_BODY_DIMENSION);
    let depth = (2.0 * extent_z).max(MINIMUM_BODY_DIMENSION);
    [
        mass * (height * height + depth * depth) / 12.0,
        mass * (width * width + depth * depth) / 12.0,
        mass * (width * width + height * height) / 12.0,
    ]
}

/// The ground contact of one wheel, cast from the attachment point of a
/// chassis frame.
fn cast_wheel(
    world: &World,
    frame: &VehicleFrame,
    wheel: &WheelCollider,
) -> Option<crate::query::QueryHit> {
    let desc = wheel.desc;
    let attachment = add(
        frame.position,
        rotate_vector(frame.rotation, wheel.local_position),
    );
    let down = rotate_vector(frame.rotation, [0.0, -1.0, 0.0]);
    world
        .sphere_cast(
            attachment,
            desc.radius,
            down,
            desc.suspension_distance,
            frame.layer_mask,
            false,
        )
        .into_iter()
        .find(|candidate| Some(candidate.entity) != frame.excluded_entity)
}

/// The forces of one wheel against the chassis frame `frame`, which carries
/// the geometry of the wheel and the motion the tire reacts to, and the
/// chassis frame `motion`, which carries the motion the damper rate is
/// evaluated on. The two frames differ while the transient predictor
/// advances its own state: the wheel spin stays slaved to the motion of the
/// real body, and the contact the wheel was cast from stays the contact the
/// suspension measures.
fn step_wheel(
    wheel: &mut WheelCollider,
    frame: &VehicleFrame,
    motion: &VehicleFrame,
    world: &World,
    delta_seconds: f64,
    inputs: &StepInputs,
    hit: Option<&crate::query::QueryHit>,
) -> ([f64; 3], [f64; 3]) {
    let desc = wheel.desc;
    let inertia = desc.mass * desc.radius * desc.radius;
    let attachment = add(
        frame.position,
        rotate_vector(frame.rotation, wheel.local_position),
    );
    let down = rotate_vector(frame.rotation, [0.0, -1.0, 0.0]);
    let motor_torque = if desc.has_motor {
        desc.motor_torque
    } else {
        0.0
    };
    let Some(hit) = hit else {
        return step_airborne_wheel(wheel, motor_torque, inertia, delta_seconds);
    };
    step_grounded_wheel(
        wheel,
        frame,
        motion,
        world,
        delta_seconds,
        GroundedWheelInputs {
            motor_torque,
            inertia,
            attachment,
            down,
            damping_scale: inputs.damping_scale,
            contacts: inputs.contacts,
        },
        hit,
    )
}

// The numbers a grounded wheel step needs that the caller already computed.
#[derive(Clone, Copy)]
struct GroundedWheelInputs {
    motor_torque: f64,
    inertia: f64,
    attachment: [f64; 3],
    down: [f64; 3],
    damping_scale: f64,
    contacts: usize,
}

/// The share of the step a wheel may take: the share of the damper force the
/// explicit integrator allows and the number of contacts of the vehicle that
/// share the impulse that may arrest the sideways motion of the body.
struct StepInputs {
    damping_scale: f64,
    contacts: usize,
}

fn step_grounded_wheel(
    wheel: &mut WheelCollider,
    frame: &VehicleFrame,
    motion: &VehicleFrame,
    world: &World,
    delta_seconds: f64,
    inputs: GroundedWheelInputs,
    hit: &crate::query::QueryHit,
) -> ([f64; 3], [f64; 3]) {
    let GroundedWheelInputs {
        attachment,
        down,
        damping_scale,
        ..
    } = inputs;
    let desc = wheel.desc;
    let (normal, forward_dir, sideways_dir) = wheel_contact_axes(&desc, frame, down, hit.normal);
    let (compression, normal_force) =
        compute_wheel_suspension(&desc, motion, world, hit, attachment, down, damping_scale);
    let contact_lever = subtract(hit.point, frame.position);
    // The tire reacts to the motion of the real body, so the wheel spin
    // stays slaved to the forward speed the world integrates.
    let contact_velocity = add(frame.velocity, cross(frame.angular_velocity, contact_lever));
    let (forward_speed, sideways_speed) = (
        dot(contact_velocity, forward_dir),
        dot(contact_velocity, sideways_dir),
    );
    let (forward_slip, sideways_slip) = (
        wheel.angular_velocity * desc.radius - forward_speed,
        -sideways_speed,
    );
    let (longitudinal, lateral) = compute_wheel_tire_forces(
        wheel,
        &inputs,
        delta_seconds,
        normal_force.max(0.0),
        (forward_speed, sideways_speed),
        (forward_slip, sideways_slip),
    );
    wheel.is_grounded = true;
    wheel.compression = compression;
    wheel.ground_hit = Some(GroundHit {
        entity: hit.entity,
        point: hit.point,
        normal,
        forward_dir,
        sideways_dir,
        forward_slip,
        sideways_slip,
        compression,
    });
    let tire_force = add(
        scale(forward_dir, longitudinal),
        scale(sideways_dir, lateral),
    );
    // The suspension force acts along the suspension axis at the wheel
    // attachment; the tire forces act at the contact. Putting the suspension
    // force on the contact normal instead tips a leaning vehicle over.
    let suspension_force = scale([-down[0], -down[1], -down[2]], normal_force);
    let axle_lever = subtract(attachment, frame.position);
    let force = add(tire_force, suspension_force);
    let torque = add(
        cross(contact_lever, tire_force),
        cross(axle_lever, suspension_force),
    );
    (force, torque)
}

fn step_airborne_wheel(
    wheel: &mut WheelCollider,
    motor_torque: f64,
    inertia: f64,
    delta_seconds: f64,
) -> ([f64; 3], [f64; 3]) {
    wheel.is_grounded = false;
    wheel.compression = 0.0;
    wheel.ground_hit = None;
    let brake_torque = wheel.desc.brake_torque * sign_of(wheel.angular_velocity);
    wheel.angular_velocity += (motor_torque - brake_torque) / inertia * delta_seconds;
    wheel.rotation_angle += wheel.angular_velocity * delta_seconds;
    ([0.0; 3], [0.0; 3])
}

fn wheel_contact_axes(
    desc: &WheelDesc,
    frame: &VehicleFrame,
    down: [f64; 3],
    hit_normal: [f64; 3],
) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let up = [-down[0], -down[1], -down[2]];
    let contact_normal = normalize(hit_normal).unwrap_or(up);
    let normal = if dot(contact_normal, up) < 0.0 {
        [-contact_normal[0], -contact_normal[1], -contact_normal[2]]
    } else {
        contact_normal
    };
    let steer_radians = if desc.has_steer {
        desc.steer_angle_deg.to_radians()
    } else {
        0.0
    };
    let steered = rotate_vector(
        frame.rotation,
        [steer_radians.sin(), 0.0, steer_radians.cos()],
    );
    let forward_dir =
        normalize(subtract(steered, scale(normal, dot(steered, normal)))).unwrap_or(steered);
    let sideways_dir = normalize(cross(normal, forward_dir)).unwrap_or([1.0, 0.0, 0.0]);
    (normal, forward_dir, sideways_dir)
}

fn compute_wheel_suspension(
    desc: &WheelDesc,
    motion: &VehicleFrame,
    world: &World,
    hit: &crate::query::QueryHit,
    attachment: [f64; 3],
    down: [f64; 3],
    damping_scale: f64,
) -> (f64, f64) {
    let surface_height = dot(subtract(hit.point, attachment), down);
    let suspension_length = hit.distance.clamp(0.0, desc.suspension_distance);
    let compression =
        (desc.suspension_distance - suspension_length).clamp(0.0, desc.suspension_distance);
    let attachment_lever = subtract(attachment, motion.position);
    let attachment_velocity = add(
        motion.velocity,
        cross(motion.angular_velocity, attachment_lever),
    );
    let ground_velocity = world.velocity(hit.entity).unwrap_or([0.0; 3]);
    let compression_rate = dot(subtract(attachment_velocity, ground_velocity), down);

    let rest_compression = desc.suspension_spring.target_position * desc.suspension_distance;
    let penetration = (desc.radius - surface_height).max(0.0);
    let bump_stop = desc.suspension_spring.spring * BUMP_STOP_FACTOR * penetration;
    let normal_force = desc.suspension_spring.spring * (compression - rest_compression)
        + desc.suspension_spring.damper * damping_scale * compression_rate
        + bump_stop;
    (compression, normal_force)
}

fn compute_wheel_tire_forces(
    wheel: &mut WheelCollider,
    inputs: &GroundedWheelInputs,
    delta_seconds: f64,
    load: f64,
    speeds: (f64, f64),
    slips: (f64, f64),
) -> (f64, f64) {
    let motor_torque = inputs.motor_torque;
    let inertia = inputs.inertia;
    let contacts = inputs.contacts.max(1);
    let (forward_speed, sideways_speed) = speeds;
    let (forward_slip, sideways_slip) = slips;
    let desc = wheel.desc;
    let motion_sign = if forward_speed > 0.0 {
        1.0
    } else if forward_speed < 0.0 {
        -1.0
    } else {
        sign_of(wheel.angular_velocity)
    };
    let brake_force = -motion_sign * desc.brake_torque / desc.radius;
    let requested = motor_torque / desc.radius + brake_force;
    let grip =
        desc.forward_friction.evaluate(forward_slip.abs()) * load * desc.forward_friction.stiffness;
    let sliding = requested.abs() > grip;
    let longitudinal = if sliding {
        let slip_sign = sign_of(forward_slip);
        if slip_sign == 0.0 {
            sign_of(requested) * grip
        } else {
            slip_sign * grip
        }
    } else {
        requested
    };

    let lateral_grip = desc.sideways_friction.evaluate(sideways_slip.abs())
        * load
        * desc.sideways_friction.stiffness;
    // A tire with no drive torque sticks: the sideways force grows with the
    // slip until the friction curve reaches its extremum slip and the tire
    // slides at the limit. Holding the limit for any nonzero slip applies a
    // step impulse larger than the slip it reacts to, reverses the slip
    // inside the step and pumps the vehicle sideways.
    let stick = if desc.sideways_friction.extremum_slip > 0.0 {
        (sideways_slip.abs() / desc.sideways_friction.extremum_slip).min(1.0)
    } else {
        1.0
    };
    let raw_lateral = lateral_grip * stick;
    // A sideways impulse larger than the sideways speed it reacts to
    // reverses that speed inside the step, and the reversed slip drives the
    // tire the other way: the kart pumps itself sideways. The tire may only
    // take the impulse that arrests the sideways speed of its contact, and
    // the load share of the wheel is the mass that impulse acts on. The
    // contacts of the vehicle share the impulse that may arrest the sideways
    // motion of the body, so that no contact reverses its own sideways
    // speed and the shared damping stays inside the explicit bound.
    let max_arrest = if delta_seconds > 0.0 {
        (load / 9.81) * sideways_speed.abs() / (delta_seconds * contacts as f64)
    } else {
        raw_lateral
    };
    let lateral = -sign_of(sideways_speed) * raw_lateral.min(max_arrest);

    if sliding {
        let brake_torque = desc.brake_torque * sign_of(wheel.angular_velocity);
        let wheel_torque = motor_torque - brake_torque - longitudinal * desc.radius;
        wheel.angular_velocity += wheel_torque / inertia * delta_seconds;
    } else {
        wheel.angular_velocity = forward_speed / desc.radius;
    }
    wheel.rotation_angle += wheel.angular_velocity * delta_seconds;
    (longitudinal, lateral)
}

fn rotation_derivative(rotation: [f64; 4], angular_velocity: [f64; 3]) -> [f64; 4] {
    if angular_velocity == [0.0; 3] {
        return [0.0; 4];
    }
    multiply_rotation(
        [
            angular_velocity[0],
            angular_velocity[1],
            angular_velocity[2],
            0.0,
        ],
        rotation,
    )
}

/// The explicit step the transient predictor advances its chassis state
/// with: the same update the real body takes, so the average of the
/// substep forces carries the impulse the substepped run produced.
fn integrate_frame(
    frame: &mut VehicleFrame,
    force: [f64; 3],
    torque: [f64; 3],
    delta_seconds: f64,
    mass: f64,
    inertia: [f64; 3],
    angular_limit: f64,
) {
    let acceleration = [force[0] / mass, force[1] / mass, force[2] / mass];
    frame.velocity = add(frame.velocity, scale(acceleration, delta_seconds));
    frame.position = add(frame.position, scale(frame.velocity, delta_seconds));

    let momentum = [
        inertia[0] * frame.angular_velocity[0],
        inertia[1] * frame.angular_velocity[1],
        inertia[2] * frame.angular_velocity[2],
    ];
    let gyroscopic = cross(frame.angular_velocity, momentum);
    let angular_acceleration = [
        (torque[0] - gyroscopic[0]) / inertia[0],
        (torque[1] - gyroscopic[1]) / inertia[1],
        (torque[2] - gyroscopic[2]) / inertia[2],
    ];
    frame.angular_velocity = add(
        frame.angular_velocity,
        scale(angular_acceleration, delta_seconds),
    );
    // The rotation follows the angular velocity the step just produced, so
    // the velocity has to stay inside its bound before the rotation reads it.
    frame.angular_velocity = clamp_magnitude(frame.angular_velocity, angular_limit);

    let derivative = rotation_derivative(frame.rotation, frame.angular_velocity);
    let integrated = [
        frame.rotation[0] + 0.5 * delta_seconds * derivative[0],
        frame.rotation[1] + 0.5 * delta_seconds * derivative[1],
        frame.rotation[2] + 0.5 * delta_seconds * derivative[2],
        frame.rotation[3] + 0.5 * delta_seconds * derivative[3],
    ];
    frame.rotation = normalize_rotation(integrated);
}

fn cross(first: [f64; 3], second: [f64; 3]) -> [f64; 3] {
    [
        first[1] * second[2] - first[2] * second[1],
        first[2] * second[0] - first[0] * second[2],
        first[0] * second[1] - first[1] * second[0],
    ]
}

fn scale(vector: [f64; 3], factor: f64) -> [f64; 3] {
    [vector[0] * factor, vector[1] * factor, vector[2] * factor]
}

fn clamp_magnitude(vector: [f64; 3], maximum: f64) -> [f64; 3] {
    let length = magnitude(vector);
    if length > maximum && length > 0.0 {
        scale(vector, maximum / length)
    } else {
        vector
    }
}

fn magnitude(vector: [f64; 3]) -> f64 {
    (vector[0] * vector[0] + vector[1] * vector[1] + vector[2] * vector[2]).sqrt()
}

fn sign_of(value: f64) -> f64 {
    if value > 0.0 {
        1.0
    } else if value < 0.0 {
        -1.0
    } else {
        0.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{BodyDesc, BodyRole, ColliderShape, CollisionDetectionMode3D, Shape};

    const STEP: f64 = 1.0 / 120.0;
    const GROUND: EntityId = EntityId::new(1);
    const ALL_LAYERS: u32 = 1;

    fn test_wheel(local_position: [f64; 3]) -> Result<WheelCollider, WheelError> {
        let desc = WheelDesc::new(0.35, 0.3)?
            .with_mass(30.0)
            .with_suspension_spring(SuspensionSpring::new(40_000.0, 4_000.0, 0.5));
        WheelCollider::new(desc, local_position)
    }

    /// A vehicle whose damper modes put the modal ratio above one, so the
    /// tick takes the substepped path that keeps the wheel contacts.
    fn substepped_vehicle() -> Result<Vehicle, WheelError> {
        let wheels = vec![
            test_wheel([-0.8, 0.0, 1.2])?,
            test_wheel([0.8, 0.0, 1.2])?,
            test_wheel([-0.8, 0.0, -1.2])?,
            test_wheel([0.8, 0.0, -1.2])?,
        ];
        Ok(Vehicle::new(200.0, wheels)?.with_position([0.0, 0.45, 0.0]))
    }

    fn flat_ground_world() -> Result<World, crate::PhysicsError> {
        let mut world = World::new();
        world.add_body(
            GROUND,
            BodyDesc {
                position: [0.0, -0.5, 0.0],
                rotation: [0.0, 0.0, 0.0, 1.0],
                mass: 0.0,
                velocity: [0.0; 3],
                use_gravity: false,
                is_trigger: false,
                collider_shape: ColliderShape::Primitive(Shape::Box {
                    half_extents: [50.0, 0.5, 50.0],
                }),
                layer: ALL_LAYERS,
                role: BodyRole::Static,
                friction: 0.6,
                restitution: 0.0,
                collision_detection_mode: CollisionDetectionMode3D::Discrete,
            },
        )?;
        Ok(world)
    }

    /// The vehicle keeps the wheel contacts of a tick in a storage of its
    /// own, so a warmed tick reuses the buffer instead of allocating a new
    /// one. The storage holds one contact per wheel, and a warmed tick
    /// leaves its buffer, its size and its contents untouched.
    #[test]
    fn a_warmed_vehicle_tick_reuses_its_contact_storage() -> Result<(), Box<dyn std::error::Error>>
    {
        let world = flat_ground_world()?;
        let mut vehicle = substepped_vehicle()?;
        for _ in 0..8 {
            vehicle.tire_and_suspension_forces(&world, STEP)?;
        }
        let storage = vehicle.contact_storage.0.as_ptr();
        let capacity = vehicle.contact_storage.0.capacity();
        let contacts = vehicle.contact_storage.0.clone();
        vehicle.tire_and_suspension_forces(&world, STEP)?;
        assert_eq!(
            vehicle.contact_storage.0.len(),
            vehicle.wheels.len(),
            "the storage holds one contact per wheel"
        );
        assert_eq!(
            vehicle.contact_storage.0.as_ptr(),
            storage,
            "the warmed tick must reuse the contact storage"
        );
        assert_eq!(
            vehicle.contact_storage.0.capacity(),
            capacity,
            "the warmed tick must not grow the contact storage"
        );
        assert_eq!(
            vehicle.contact_storage.0, contacts,
            "the storage must hold the contacts of the last tick"
        );
        for index in 0..vehicle.wheels.len() {
            assert!(
                vehicle.contact_storage.0[index].is_some(),
                "the wheel {index} must keep the contact of the last tick"
            );
            if let Some(hit) = &vehicle.contact_storage.0[index] {
                assert_eq!(
                    hit.entity, GROUND,
                    "the wheel {index} must rest on the ground"
                );
            }
        }
        // The storage follows the tick: a vehicle lifted off the ground
        // stores no contact.
        vehicle.set_pose([0.0, 5.0, 0.0], [0.0, 0.0, 0.0, 1.0]);
        vehicle.tire_and_suspension_forces(&world, STEP)?;
        for index in 0..vehicle.wheels.len() {
            assert!(
                vehicle.contact_storage.0[index].is_none(),
                "the wheel {index} must store no contact while the vehicle flies"
            );
        }
        Ok(())
    }
}
