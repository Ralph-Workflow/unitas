use unitas_runtime::{
    unitas_runtime_create, unitas_runtime_destroy, unitas_runtime_director_create,
    unitas_runtime_director_destroy, unitas_runtime_director_evaluate,
    unitas_runtime_director_get_duration, unitas_runtime_director_get_state,
    unitas_runtime_director_get_time, unitas_runtime_director_get_wrap_mode,
    unitas_runtime_director_pause, unitas_runtime_director_play,
    unitas_runtime_director_set_time, unitas_runtime_director_set_wrap_mode,
    unitas_runtime_director_stop,
};

#[test]
fn director_lifecycle_and_error_paths() {
    assert_eq!(unitas_runtime_director_create(0), 0);
    assert_eq!(unitas_runtime_director_destroy(0, 1), -1);

    let handle = unitas_runtime_create();
    assert_ne!(handle, 0);

    let director = unitas_runtime_director_create(handle);
    assert_ne!(director, 0);

    assert_eq!(unitas_runtime_director_destroy(handle, 999_999), -4);
    assert_eq!(unitas_runtime_director_destroy(handle, director), 0);
    assert_eq!(unitas_runtime_director_destroy(handle, director), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
}

#[test]
fn director_playback_state_and_evaluate() {
    let handle = unitas_runtime_create();
    assert_ne!(handle, 0);

    let director = unitas_runtime_director_create(handle);
    assert_ne!(director, 0);

    assert_eq!(unitas_runtime_director_get_state(handle, director), 0);
    assert_eq!(unitas_runtime_director_play(handle, director), 0);
    assert_eq!(unitas_runtime_director_get_state(handle, director), 1);
    assert_eq!(unitas_runtime_director_pause(handle, director), 0);
    assert_eq!(unitas_runtime_director_get_state(handle, director), 2);
    assert_eq!(unitas_runtime_director_evaluate(handle, director), 0);
    assert_eq!(unitas_runtime_director_get_state(handle, director), 2);
    assert_eq!(unitas_runtime_director_stop(handle, director), 0);
    assert_eq!(unitas_runtime_director_get_state(handle, director), 0);

    assert_eq!(unitas_runtime_director_play(handle, 999_999), -4);
    assert_eq!(unitas_runtime_director_pause(handle, 999_999), -4);
    assert_eq!(unitas_runtime_director_stop(handle, 999_999), -4);
    assert_eq!(unitas_runtime_director_evaluate(handle, 999_999), -4);
    assert_eq!(unitas_runtime_director_get_state(handle, 999_999), -4);

    assert_eq!(unitas_runtime_destroy(handle), 0);
}

#[test]
fn director_time_duration_and_wrap_mode() {
    let handle = unitas_runtime_create();
    assert_ne!(handle, 0);

    let director = unitas_runtime_director_create(handle);
    assert_ne!(director, 0);

    assert!((unitas_runtime_director_get_duration(handle, director) - 0.0).abs() < 1e-9);
    assert!((unitas_runtime_director_get_time(handle, director) - 0.0).abs() < 1e-9);
    assert_eq!(unitas_runtime_director_set_time(handle, director, 0.0), 0);
    assert_eq!(
        unitas_runtime_director_set_time(handle, director, f64::NAN),
        -2
    );
    assert!(unitas_runtime_director_get_time(handle, 999_999) < 0.0);
    assert!(unitas_runtime_director_get_duration(handle, 999_999) < 0.0);

    assert_eq!(unitas_runtime_director_get_wrap_mode(handle, director), 4);
    for mode in 0..=4 {
        assert_eq!(
            unitas_runtime_director_set_wrap_mode(handle, director, mode),
            0
        );
        assert_eq!(
            unitas_runtime_director_get_wrap_mode(handle, director),
            mode
        );
    }
    assert_eq!(
        unitas_runtime_director_set_wrap_mode(handle, director, 99),
        -2
    );

    assert_eq!(unitas_runtime_destroy(handle), 0);
}
