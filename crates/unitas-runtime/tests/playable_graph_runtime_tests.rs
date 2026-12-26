use std::error::Error;

use unitas_animation::{
    AnimationClip, CurveBinding, CurveBindingTarget, FloatCurve, Keyframe, WrapMode,
    wire::encode_clip_binary,
};
use unitas_runtime::{
    test_read_path_buffer, test_write_path_buffer, unitas_runtime_destroy, unitas_runtime_new,
    unitas_runtime_object_create, unitas_runtime_object_get_transform, unitas_runtime_path_buffer,
    unitas_runtime_playable_connect, unitas_runtime_playable_create_animation_output,
    unitas_runtime_playable_create_clip, unitas_runtime_playable_create_mixer,
    unitas_runtime_playable_graph_create, unitas_runtime_playable_graph_play, unitas_runtime_tick,
};

const TRANSFORM_BYTES: usize = 80;
const TRANSFORM_VALUES: usize = 10;
const GRAPH_NAME: &[u8] = b"RuntimeGraph";
const OUTPUT_NAME: &[u8] = b"Animation";
const CLIP_DURATION: f32 = 1.0;
const CLIP_END_X: f32 = 4.0;
const FRAME_SECONDS: f64 = 0.5;
const EXPECTED_X: f64 = 2.0;
const TOLERANCE: f64 = 1e-4;

fn moving_clip() -> AnimationClip {
    AnimationClip::new(
        "Move",
        CLIP_DURATION,
        60.0,
        WrapMode::Loop,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", "Transform", "localPosition.x"),
            FloatCurve::new(vec![
                Keyframe::linear(0.0, 0.0),
                Keyframe::linear(CLIP_DURATION, CLIP_END_X),
            ]),
        )],
        Vec::new(),
    )
}

fn read_transform(
    handle: u64,
    entity: u64,
    buffer: usize,
) -> Result<[f64; TRANSFORM_VALUES], Box<dyn Error>> {
    if unitas_runtime_object_get_transform(handle, entity, buffer) != 0 {
        return Err(String::from("the transform could not be read").into());
    }
    let mut raw = [0u8; TRANSFORM_BYTES];
    test_read_path_buffer(handle, &mut raw)?;
    let mut values = [0.0_f64; TRANSFORM_VALUES];
    for (index, value) in values.iter_mut().enumerate() {
        let start = index * 8;
        let bytes: [u8; 8] = raw[start..start + 8].try_into()?;
        *value = f64::from_le_bytes(bytes);
    }
    Ok(values)
}

#[test]
fn a_playable_graph_writes_its_sampled_pose_onto_the_bound_scene_entity()
-> Result<(), Box<dyn Error>> {
    let bytes = encode_clip_binary(&moving_clip());
    let handle = unitas_runtime_new();
    assert_ne!(handle, 0, "the runtime was not created");
    let entity = unitas_runtime_object_create(handle, 0, 0);
    assert_ne!(entity, 0, "the scene entity was not created");

    let capacity = bytes.len().max(TRANSFORM_BYTES);
    let buffer = unitas_runtime_path_buffer(handle, capacity as u64);
    assert_ne!(buffer, 0, "the runtime buffer was not allocated");

    test_write_path_buffer(handle, GRAPH_NAME)?;
    let graph = unitas_runtime_playable_graph_create(handle, buffer, GRAPH_NAME.len() as u64);
    assert_ne!(graph, 0, "the playable graph was not created");

    test_write_path_buffer(handle, &bytes)?;
    let clip = unitas_runtime_playable_create_clip(handle, graph, buffer, bytes.len() as u64);
    assert_ne!(clip, 0, "the clip playable was not created");

    let mixer = unitas_runtime_playable_create_mixer(handle, graph, 1);
    assert_ne!(mixer, 0, "the mixer was not created");
    assert_eq!(
        unitas_runtime_playable_connect(handle, graph, clip, 0, mixer, 0, 1.0),
        0,
        "the clip did not connect into the mixer"
    );

    test_write_path_buffer(handle, OUTPUT_NAME)?;
    let output = unitas_runtime_playable_create_animation_output(
        handle,
        graph,
        buffer,
        OUTPUT_NAME.len() as u64,
        mixer,
        entity,
    );
    assert_ne!(output, 0, "the animation output was not created");
    assert_eq!(
        unitas_runtime_playable_graph_play(handle, graph),
        0,
        "the playable graph did not start"
    );

    assert_eq!(
        unitas_runtime_tick(handle, 0.0),
        0,
        "the first frame failed"
    );
    assert_eq!(
        unitas_runtime_tick(handle, FRAME_SECONDS),
        0,
        "the second frame failed"
    );

    let values = read_transform(handle, entity, buffer)?;
    assert!(
        (values[0] - EXPECTED_X).abs() < TOLERANCE,
        "the sampled pose did not reach the entity: x is {}",
        values[0]
    );
    assert_eq!(values[1], 0.0, "the pose moved the entity on y");
    assert_eq!(values[2], 0.0, "the pose moved the entity on z");
    assert_eq!(values[3], 0.0, "the pose changed the rotation x");
    assert_eq!(values[4], 0.0, "the pose changed the rotation y");
    assert_eq!(values[5], 0.0, "the pose changed the rotation z");
    assert_eq!(values[6], 1.0, "the pose changed the rotation w");
    assert_eq!(values[7], 1.0, "the pose changed the scale x");
    assert_eq!(values[8], 1.0, "the pose changed the scale y");
    assert_eq!(values[9], 1.0, "the pose changed the scale z");

    assert_eq!(
        unitas_runtime_destroy(handle),
        0,
        "the runtime did not shut down"
    );
    Ok(())
}
