use std::error::Error;

use unitas_animation::{
    AnimationClip, CurveBinding, CurveBindingTarget, FloatCurve, Keyframe, WrapMode,
};
use unitas_core::{EntityId, Transform};
use unitas_runtime::timeline::{
    TimelineClip, TimelineClipPayload, TimelineSequence, TimelineTrack, TimelineTrackKind,
    TimelineWrapMode,
};
use unitas_runtime::{
    Runtime, unitas_runtime_destroy, unitas_runtime_director_create,
    unitas_runtime_director_destroy, unitas_runtime_director_evaluate,
    unitas_runtime_director_get_duration, unitas_runtime_director_get_state,
    unitas_runtime_director_get_time, unitas_runtime_director_get_wrap_mode,
    unitas_runtime_director_pause, unitas_runtime_director_play, unitas_runtime_director_set_time,
    unitas_runtime_director_set_wrap_mode, unitas_runtime_director_stop, unitas_runtime_new,
};

fn move_clip() -> AnimationClip {
    AnimationClip::new(
        "move",
        1.0,
        60.0,
        WrapMode::ClampForever,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.y"),
            FloatCurve::new(vec![Keyframe::linear(0.0, 5.0), Keyframe::linear(1.0, 6.0)]),
        )],
        Vec::new(),
    )
}

fn animation_sequence(entity: EntityId, clip: &str) -> TimelineSequence {
    TimelineSequence {
        name: "cutscene".to_string(),
        tracks: vec![TimelineTrack {
            kind: TimelineTrackKind::Animation,
            clips: vec![TimelineClip {
                name: clip.to_string(),
                start: 0.0,
                duration: 2.0,
                payload: TimelineClipPayload::Animation {
                    entity,
                    clip: clip.to_string(),
                },
            }],
        }],
    }
}

#[test]
fn director_lifecycle_and_error_paths() {
    assert_eq!(unitas_runtime_director_create(0), 0);
    assert_eq!(unitas_runtime_director_destroy(0, 1), -1);

    let handle = unitas_runtime_new();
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
    let handle = unitas_runtime_new();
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
    let handle = unitas_runtime_new();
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

#[test]
fn timeline_director_create_and_destroy_leaves_the_sequence_count_unchanged()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    let before = runtime.timeline().sequence_count();
    for _ in 0..3 {
        let director = runtime.create_director();
        assert_ne!(director, 0);
        assert!(runtime.destroy_director(director));
        assert!(!runtime.destroy_director(director));
    }
    assert_eq!(
        runtime.timeline().sequence_count(),
        before,
        "a destroyed director must free the sequence it owns"
    );
    Ok(())
}

#[test]
fn timeline_director_evaluate_poses_the_bound_entity_without_advancing_time()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    let entity = runtime.ensure_animator(20);
    runtime.timeline_mut().register_clip("move", move_clip());
    let sequence = runtime
        .timeline_mut()
        .register_sequence(animation_sequence(entity, "move"));
    let director = runtime
        .timeline_mut()
        .create_player(sequence, TimelineWrapMode::Once)?;
    runtime
        .timeline_mut()
        .player_mut(director)
        .ok_or("director missing")?
        .seek(0.5);
    let before = runtime
        .timeline()
        .player(director)
        .ok_or("director missing")?
        .time();
    assert!(runtime.evaluate_director(director));
    let after = runtime
        .timeline()
        .player(director)
        .ok_or("director missing")?
        .time();
    assert!(
        (after - before).abs() < 1e-9,
        "evaluate must not advance the playhead, it moved from {before} to {after}"
    );
    let transform = runtime
        .animation()
        .transform(entity)
        .ok_or("entity transform missing")?;
    assert!(
        (transform.translation[1] - 5.5).abs() < 1e-6,
        "evaluate must pose the entity from the clip at the current time, got {}",
        transform.translation[1]
    );
    Ok(())
}

#[test]
fn timeline_stopped_director_does_not_overwrite_the_entity_transform_on_a_frame()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    let entity = runtime.ensure_animator(30);
    runtime.timeline_mut().register_clip("move", move_clip());
    let sequence = runtime
        .timeline_mut()
        .register_sequence(animation_sequence(entity, "move"));
    let director = runtime
        .timeline_mut()
        .create_player(sequence, TimelineWrapMode::Once)?;
    runtime
        .timeline_mut()
        .player_mut(director)
        .ok_or("director missing")?
        .play();
    runtime.tick(0.0)?;
    runtime.tick(0.0)?;
    let transform = runtime
        .animation()
        .transform(entity)
        .ok_or("entity transform missing")?;
    assert!(
        (transform.translation[1] - 5.0).abs() < 1e-6,
        "a playing director must pose its bound entity, got {}",
        transform.translation[1]
    );
    runtime
        .timeline_mut()
        .player_mut(director)
        .ok_or("director missing")?
        .stop();
    let parked = Transform {
        translation: [0.0, 1.0, 0.0],
        ..Transform::default()
    };
    runtime.animation_mut().set_transform(entity, parked);
    runtime.tick(0.016)?;
    let transform = runtime
        .animation()
        .transform(entity)
        .ok_or("entity transform missing")?;
    assert!(
        (transform.translation[1] - 1.0).abs() < 1e-6,
        "a stopped director must not overwrite the entity transform, got {}",
        transform.translation[1]
    );
    Ok(())
}

#[test]
fn director_invalid_handle_and_edge_inputs() {
    assert_eq!(unitas_runtime_director_play(0, 1), -1);
    assert_eq!(unitas_runtime_director_pause(0, 1), -1);
    assert_eq!(unitas_runtime_director_stop(0, 1), -1);
    assert_eq!(unitas_runtime_director_evaluate(0, 1), -1);
    assert!(unitas_runtime_director_get_time(0, 1) < 0.0);
    assert_eq!(unitas_runtime_director_set_time(0, 1, f64::NAN), -1);
    assert!(unitas_runtime_director_get_duration(0, 1) < 0.0);
    assert_eq!(unitas_runtime_director_get_state(0, 1), -1);
    assert_eq!(unitas_runtime_director_get_wrap_mode(0, 1), -1);
    assert_eq!(unitas_runtime_director_set_wrap_mode(0, 1, 99), -1);

    let handle = unitas_runtime_new();
    assert_ne!(handle, 0);

    assert_eq!(unitas_runtime_director_destroy(handle, 0), -4);
    assert_eq!(unitas_runtime_director_play(handle, 0), -4);
    assert_eq!(unitas_runtime_director_evaluate(handle, 0), -4);
    assert_eq!(
        unitas_runtime_director_set_time(handle, 1, f64::INFINITY),
        -2
    );
    assert_eq!(
        unitas_runtime_director_set_time(handle, 1, f64::NEG_INFINITY),
        -2
    );
    assert_eq!(unitas_runtime_director_set_wrap_mode(handle, 1, -1), -2);

    assert_eq!(unitas_runtime_destroy(handle), 0);
}
