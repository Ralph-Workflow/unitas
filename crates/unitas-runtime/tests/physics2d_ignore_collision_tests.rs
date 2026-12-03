use unitas_runtime::{
    unitas_runtime_body2d_create, unitas_runtime_collider2d_create,
    unitas_runtime_collider2d_get_ignore_collision, unitas_runtime_collider2d_ignore_collision,
    unitas_runtime_collider2d_is_touching, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_tick,
};

const GROUND: u64 = 100;
const FALLING: u64 = 200;

fn create_ground_and_falling_box(handle: u64) {
    assert_eq!(
        unitas_runtime_body2d_create(handle, GROUND, 0.0, 0.0, 0.0, 1.0, 0.0, 2, 0, 1, 0, 0),
        0
    );
    assert_eq!(
        unitas_runtime_collider2d_create(handle, GROUND, GROUND, 0, 0.0, 0.0, 4.0, 0.5, 0.0, 0, 0),
        0
    );
    assert_eq!(
        unitas_runtime_body2d_create(handle, FALLING, 0.0, 0.9, 0.0, 1.0, 1.0, 0, 0, 1, 0, 0),
        0
    );
    assert_eq!(
        unitas_runtime_collider2d_create(
            handle, FALLING, FALLING, 0, 0.0, 0.0, 0.5, 0.5, 0.0, 0, 0
        ),
        0
    );
}

#[test]
fn abi_physics2d_ignore_collision_stops_contact_between_a_collider_pair() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    create_ground_and_falling_box(handle);

    assert_eq!(unitas_runtime_tick(handle, 0.0), 0);
    assert_eq!(
        unitas_runtime_collider2d_is_touching(handle, FALLING, GROUND),
        0
    );
    assert_eq!(
        unitas_runtime_collider2d_get_ignore_collision(handle, FALLING, GROUND),
        0
    );

    let mut touching = 0;
    for _ in 0..60 {
        assert_eq!(unitas_runtime_tick(handle, 0.02), 0);
        touching = unitas_runtime_collider2d_is_touching(handle, FALLING, GROUND);
        if touching == 1 {
            break;
        }
    }
    assert_eq!(touching, 1);

    assert_eq!(
        unitas_runtime_collider2d_ignore_collision(handle, FALLING, GROUND, 1),
        0
    );
    assert_eq!(
        unitas_runtime_collider2d_get_ignore_collision(handle, FALLING, GROUND),
        1
    );

    for _ in 0..5 {
        assert_eq!(unitas_runtime_tick(handle, 0.02), 0);
    }
    assert_eq!(
        unitas_runtime_collider2d_is_touching(handle, FALLING, GROUND),
        0
    );

    assert_eq!(
        unitas_runtime_collider2d_ignore_collision(handle, FALLING, GROUND, 0),
        0
    );
    assert_eq!(
        unitas_runtime_collider2d_get_ignore_collision(handle, FALLING, GROUND),
        0
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
}

#[test]
fn abi_physics2d_collider_pair_queries_report_missing_colliders() {
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);
    create_ground_and_falling_box(handle);

    assert!(unitas_runtime_collider2d_is_touching(handle, FALLING, 999) < 0);
    assert!(unitas_runtime_collider2d_get_ignore_collision(handle, 999, GROUND) < 0);
    assert!(unitas_runtime_collider2d_ignore_collision(handle, FALLING, 999, 1) < 0);

    assert_eq!(unitas_runtime_destroy(handle), 0);
}
