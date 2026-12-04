use unitas_core::EntityId;
use unitas_physics::two_d::{BodyDesc2D, BodyId2D, ColliderDesc2D, PlatformEffector2D, World2D};

const TIMESTEP: f32 = 0.02;
const REPLAY_STEPS: usize = 120;
const ONE_WAY_STEPS: usize = 160;
const RIDER_STEPS: usize = 100;

const SCRIPTED_NAMES: [&str; 5] = ["ground", "crate", "ball", "slider", "mover"];
const ONE_WAY_NAMES: [&str; 2] = ["bridge", "player"];
const RIDER_NAMES: [&str; 2] = ["platform", "rider"];

#[derive(Clone, Copy, Debug)]
struct BodyState2D {
    position: [f32; 2],
    rotation: f32,
    velocity: [f32; 2],
    angular_velocity: f32,
}

fn body_state(world: &World2D, id: BodyId2D) -> BodyState2D {
    let body = world.body(id);
    assert!(body.is_some(), "a tracked 2D body must exist");
    BodyState2D {
        position: body.map_or([0.0; 2], |body| body.position),
        rotation: body.map_or(0.0, |body| body.rotation),
        velocity: body.map_or([0.0; 2], |body| body.linear_velocity),
        angular_velocity: body.map_or(0.0, |body| body.angular_velocity),
    }
}

fn snapshot(world: &World2D, bodies: &[BodyId2D]) -> Vec<BodyState2D> {
    bodies.iter().map(|id| body_state(world, *id)).collect()
}

fn assert_bit_identical(
    first: &[Vec<BodyState2D>],
    second: &[Vec<BodyState2D>],
    names: &[&str],
    label: &str,
) {
    assert_eq!(
        first.len(),
        second.len(),
        "{label}: replay frame counts differ"
    );
    for (frame, (left, right)) in first.iter().zip(second.iter()).enumerate() {
        assert_eq!(
            left.len(),
            right.len(),
            "{label}: body counts differ at frame {frame}"
        );
        for (index, (left_state, right_state)) in left.iter().zip(right.iter()).enumerate() {
            let name = names.get(index).copied().unwrap_or("body");
            assert_eq!(
                left_state.position.map(f32::to_bits),
                right_state.position.map(f32::to_bits),
                "{label}: {name} position differs between replay runs at frame {frame}"
            );
            assert_eq!(
                left_state.rotation.to_bits(),
                right_state.rotation.to_bits(),
                "{label}: {name} rotation differs between replay runs at frame {frame}"
            );
            assert_eq!(
                left_state.velocity.map(f32::to_bits),
                right_state.velocity.map(f32::to_bits),
                "{label}: {name} velocity differs between replay runs at frame {frame}"
            );
            assert_eq!(
                left_state.angular_velocity.to_bits(),
                right_state.angular_velocity.to_bits(),
                "{label}: {name} angular velocity differs between replay runs at frame {frame}"
            );
        }
    }
}

struct ScriptedWorld {
    world: World2D,
    ground: BodyId2D,
    crate_body: BodyId2D,
    ball_body: BodyId2D,
    slider_body: BodyId2D,
    mover_body: BodyId2D,
}

impl ScriptedWorld {
    fn build() -> Self {
        let mut world = World2D::with_gravity([0.0, -9.81]);

        let ground = world.add_body(BodyDesc2D::static_body(EntityId::new(1), [0.0, -0.5]));
        world.add_collider(
            ColliderDesc2D::box_collider(EntityId::new(1), [8.0, 0.5]).with_attached_body(ground),
        );

        let crate_body = world
            .add_body(BodyDesc2D::dynamic(EntityId::new(2), [0.0, 0.5]).with_velocity([1.5, 0.0]));
        world.add_collider(
            ColliderDesc2D::box_collider(EntityId::new(2), [0.5, 0.5])
                .with_attached_body(crate_body),
        );

        let ball_body = world.add_body(
            BodyDesc2D::dynamic(EntityId::new(3), [2.5, 5.0])
                .with_velocity([-2.0, 0.0])
                .with_gravity_scale(0.0),
        );
        world.add_collider(
            ColliderDesc2D::circle_collider(EntityId::new(3), 0.4).with_attached_body(ball_body),
        );

        let slider_body = world.add_body(
            BodyDesc2D::dynamic(EntityId::new(4), [0.0, 4.0])
                .with_velocity([1.5, 0.0])
                .with_gravity_scale(0.0),
        );
        world.add_collider(
            ColliderDesc2D::box_collider(EntityId::new(4), [0.25, 0.25])
                .with_attached_body(slider_body),
        );

        let mover_body = world.add_body(BodyDesc2D::kinematic(EntityId::new(5), [-3.0, 2.5]));
        world.add_collider(
            ColliderDesc2D::box_collider(EntityId::new(5), [1.0, 0.25])
                .with_attached_body(mover_body),
        );

        Self {
            world,
            ground,
            crate_body,
            ball_body,
            slider_body,
            mover_body,
        }
    }

    fn tracked(&self) -> [BodyId2D; 5] {
        [
            self.ground,
            self.crate_body,
            self.ball_body,
            self.slider_body,
            self.mover_body,
        ]
    }

    fn step_scripted(&mut self, step: usize) {
        if step.is_multiple_of(5) {
            if let Some(body) = self.world.body_mut(self.crate_body) {
                body.add_impulse([3.0, 0.0]);
            }
            if let Some(body) = self.world.body_mut(self.slider_body) {
                body.add_impulse([0.35, 0.0]);
            }
        }
        if step.is_multiple_of(7) {
            if let Some(body) = self.world.body_mut(self.ball_body) {
                body.add_force([-1.5, 0.0]);
            }
        }
        let target = [-3.0 + 1.5 * step as f32 * TIMESTEP, 2.5];
        if let Some(body) = self.world.body_mut(self.mover_body) {
            body.move_position(target);
            body.move_rotation(1.2 * step as f32 * TIMESTEP);
        }
        self.world.step(TIMESTEP);
    }
}

fn scripted_replay() -> Vec<Vec<BodyState2D>> {
    let mut scripted = ScriptedWorld::build();
    let tracked = scripted.tracked();
    let mut frames = Vec::with_capacity(REPLAY_STEPS);
    for step in 0..REPLAY_STEPS {
        scripted.step_scripted(step);
        frames.push(snapshot(&scripted.world, &tracked));
    }
    frames
}

#[test]
fn replay_2d_scripted_forces_produce_bit_identical_body_states() {
    let first = scripted_replay();
    let second = scripted_replay();
    assert_bit_identical(&first, &second, &SCRIPTED_NAMES, "scripted forces");

    let final_frame = first.last().map_or(&[] as &[BodyState2D], Vec::as_slice);
    assert_eq!(final_frame.len(), 5, "the replay must track five bodies");

    assert!(
        final_frame[1].position[0] > 1.0,
        "the grounded crate must slide right under the scripted impulses, got x={}",
        final_frame[1].position[0]
    );
    assert!(
        (final_frame[3].position[0] - 14.1).abs() < 1e-3,
        "the free slider must travel 0.02 * (1.5 * 120 + 0.35 * 1500) = 14.1 under the 24 scripted impulses, got x={}",
        final_frame[3].position[0]
    );
    assert!(
        (final_frame[3].velocity[0] - 9.9).abs() < 1e-3,
        "the free slider must reach 1.5 + 0.35 * 24 = 9.9, got vx={}",
        final_frame[3].velocity[0]
    );
    assert!(
        (final_frame[3].position[1] - 4.0).abs() < 1e-6,
        "the free slider must hold its height without gravity, got y={}",
        final_frame[3].position[1]
    );
    assert!(
        (final_frame[2].velocity[0] + 2.54).abs() < 1e-3,
        "the free ball must reach -2.0 - 1.5 * 0.02 * 18 = -2.54 under the 18 scripted forces, got vx={}",
        final_frame[2].velocity[0]
    );
    assert!(
        (final_frame[2].position[1] - 5.0).abs() < 1e-6,
        "the free ball must hold its height without gravity, got y={}",
        final_frame[2].position[1]
    );
    assert!(
        (final_frame[4].position[0] - 0.57).abs() < 1e-3
            && (final_frame[4].position[1] - 2.5).abs() < 1e-6
            && (final_frame[4].rotation - 2.856).abs() < 1e-3,
        "the kinematic mover must follow -3.0 + 1.5 * 119 * 0.02 = 0.57 and spin 1.2 * 119 * 0.02 = 2.856, got position={:?} rotation={}",
        final_frame[4].position,
        final_frame[4].rotation
    );
}

fn one_way_replay() -> Vec<Vec<BodyState2D>> {
    let mut world = World2D::with_gravity([0.0, -10.0]);

    let bridge_body = world.add_body(BodyDesc2D::static_body(EntityId::new(10), [0.0, 1.45]));
    let bridge_collider = world.add_collider(
        ColliderDesc2D::box_collider(EntityId::new(10), [3.0, 0.25])
            .with_attached_body(bridge_body)
            .with_used_by_effector(true),
    );
    world.attach_effector(bridge_collider, PlatformEffector2D::default());

    let player_body = world
        .add_body(BodyDesc2D::dynamic(EntityId::new(11), [0.0, 0.0]).with_velocity([0.0, 12.0]));
    world.add_collider(
        ColliderDesc2D::capsule_collider(EntityId::new(11), 0.375, 1.375, 1)
            .with_attached_body(player_body),
    );

    let tracked = [bridge_body, player_body];
    let mut frames = Vec::with_capacity(ONE_WAY_STEPS);
    for step in 0..ONE_WAY_STEPS {
        if step == 20 {
            if let Some(body) = world.body_mut(player_body) {
                body.add_impulse([0.5, 0.0]);
            }
        }
        world.step(TIMESTEP);
        frames.push(snapshot(&world, &tracked));
    }
    frames
}

#[test]
fn replay_2d_one_way_platform_traversal_is_bit_identical() {
    let first = one_way_replay();
    let second = one_way_replay();
    assert_bit_identical(&first, &second, &ONE_WAY_NAMES, "one-way platform");

    let mut max_y = f32::NEG_INFINITY;
    for frame in &first {
        max_y = max_y.max(frame[1].position[1]);
    }
    assert!(
        max_y > 5.0,
        "the player must jump 0.02 * (12 * 60 - 0.2 * 1830) = 7.08 above its start and clear the bridge, got max_y={max_y}"
    );

    let final_frame = first.last().map_or(&[] as &[BodyState2D], Vec::as_slice);
    assert_eq!(final_frame.len(), 2, "the replay must track two bodies");
    assert!(
        (final_frame[1].position[1] - 2.3875).abs() < 0.05,
        "the player must land on top of the bridge at 1.7 + 0.6875 = 2.3875, got y={}",
        final_frame[1].position[1]
    );
}

fn rider_replay() -> Vec<Vec<BodyState2D>> {
    let mut world = World2D::with_gravity([0.0, -10.0]);

    let platform_body = world.add_body(BodyDesc2D::kinematic(EntityId::new(20), [0.0, 2.0]));
    world.add_collider(
        ColliderDesc2D::box_collider(EntityId::new(20), [2.0, 0.2])
            .with_attached_body(platform_body),
    );

    let rider_body = world.add_body(BodyDesc2D::dynamic(EntityId::new(21), [0.0, 2.8875]));
    world.add_collider(
        ColliderDesc2D::capsule_collider(EntityId::new(21), 0.375, 1.375, 1)
            .with_attached_body(rider_body),
    );
    assert!(
        world.stick_rider(rider_body, platform_body),
        "the rider must stick to the moving platform"
    );

    let tracked = [platform_body, rider_body];
    let mut frames = Vec::with_capacity(RIDER_STEPS);
    for step in 0..RIDER_STEPS {
        let target = [2.0 * (step + 1) as f32 * TIMESTEP, 2.0];
        if let Some(body) = world.body_mut(platform_body) {
            body.move_position(target);
        }
        world.step(TIMESTEP);
        frames.push(snapshot(&world, &tracked));
    }
    frames
}

#[test]
fn replay_2d_moving_platform_rider_is_bit_identical() {
    let first = rider_replay();
    let second = rider_replay();
    assert_bit_identical(&first, &second, &RIDER_NAMES, "moving platform rider");

    let final_frame = first.last().map_or(&[] as &[BodyState2D], Vec::as_slice);
    assert_eq!(final_frame.len(), 2, "the replay must track two bodies");
    assert!(
        (final_frame[0].position[0] - 4.0).abs() < 1e-3,
        "the platform must travel 2.0 * 100 * 0.02 = 4.0, got x={}",
        final_frame[0].position[0]
    );
    assert!(
        (final_frame[1].position[0] - 4.0).abs() < 1e-3,
        "the rider must be carried to the platform position, got x={}",
        final_frame[1].position[0]
    );
    assert!(
        (final_frame[1].position[1] - 2.8875).abs() < 1e-3,
        "the rider must hold its 0.8875 offset above the platform centre, got y={}",
        final_frame[1].position[1]
    );
    assert!(
        (final_frame[1].velocity[0] - 2.0).abs() < 0.01,
        "the rider must inherit the platform velocity of 2.0, got vx={}",
        final_frame[1].velocity[0]
    );
}
