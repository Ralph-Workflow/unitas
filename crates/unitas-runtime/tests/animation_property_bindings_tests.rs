use std::error::Error;

use unitas_animation::{
    AnimationClip, AnimatorController, AnimatorState, CurveBinding, CurveBindingTarget, FloatCurve,
    Keyframe, PropertyCurve, StateMotion, WrapMode,
};
use unitas_core::EntityId;
use unitas_runtime::Runtime;
use unitas_runtime::animation::AnimationRuntimeDiagnostic;

const CLIP_LENGTH: f32 = 1.0;
const FIRST_SAMPLE_TIME: f32 = 0.5;
const SECOND_SAMPLE_TIME: f32 = 0.75;

fn float_clip(component: &str, property: &str, start: f32, end: f32) -> AnimationClip {
    let curve = FloatCurve::new(vec![
        Keyframe::linear(0.0, start),
        Keyframe::linear(1.0, end),
    ]);
    AnimationClip::new(
        "FloatClip",
        CLIP_LENGTH,
        60.0,
        WrapMode::ClampForever,
        vec![CurveBinding::float(
            CurveBindingTarget::new("", component, property),
            curve,
        )],
        Vec::new(),
    )
}

fn color_clip(component: &str, property: &str, start: [f32; 4], end: [f32; 4]) -> AnimationClip {
    let channels = std::array::from_fn(|index| {
        FloatCurve::new(vec![
            Keyframe::linear(0.0, start[index]),
            Keyframe::linear(1.0, end[index]),
        ])
    });
    AnimationClip::new(
        "ColorClip",
        CLIP_LENGTH,
        60.0,
        WrapMode::ClampForever,
        vec![CurveBinding::new(
            CurveBindingTarget::new("", component, property),
            PropertyCurve::Color(channels),
        )],
        Vec::new(),
    )
}

fn attach_clip(
    runtime: &mut Runtime,
    entity: EntityId,
    clip: AnimationClip,
) -> Result<(), Box<dyn Error>> {
    let controller = AnimatorController::new(
        "PropertyController",
        Vec::new(),
        vec![AnimatorState::new("Play", StateMotion::Clip(clip))],
        0,
        Vec::new(),
    );
    let handle = runtime.animation_mut().register_controller(controller);
    runtime
        .set_animator_controller(entity, handle)
        .map_err(|message| -> Box<dyn Error> { message.into() })
}

fn approx(value: f32, expected: f32) -> bool {
    (value - expected).abs() < 1e-4
}

fn no_diagnostics(runtime: &Runtime, entity: EntityId) -> bool {
    runtime
        .animation()
        .diagnostics(entity)
        .is_none_or(|diagnostics| diagnostics.is_empty())
}

#[test]
fn a_light_intensity_curve_drives_the_render_light() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.set_maximum_delta_time(1.0);
    let entity = runtime.ensure_animator(10);
    let light = runtime.register_render_light(Some(entity));
    runtime.bind_animated_light(entity, light);
    attach_clip(
        &mut runtime,
        entity,
        float_clip("Light", "m_Intensity", 1.0, 5.0),
    )?;

    runtime.tick(0.0)?;
    runtime.tick(f64::from(FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();
    let sampled = runtime.directional_light().intensity;
    assert!(
        approx(sampled, 3.0),
        "the sampled Light.m_Intensity must reach the render light, got {sampled}"
    );

    runtime.tick(f64::from(SECOND_SAMPLE_TIME - FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();
    let sampled = runtime.directional_light().intensity;
    assert!(
        approx(sampled, 4.0),
        "the second sampled Light.m_Intensity must reach the render light, got {sampled}"
    );
    assert!(
        no_diagnostics(&runtime, entity),
        "a supported Light.m_Intensity binding must not report a diagnostic"
    );
    Ok(())
}

#[test]
fn a_sprite_renderer_color_curve_drives_the_render_sprite() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.set_maximum_delta_time(1.0);
    let entity = runtime.ensure_animator(20);
    assert!(runtime.create_runtime_sprite(entity, None));
    attach_clip(
        &mut runtime,
        entity,
        color_clip(
            "SpriteRenderer",
            "m_Color",
            [0.0, 0.0, 0.0, 1.0],
            [1.0, 0.5, 0.25, 0.5],
        ),
    )?;

    runtime.tick(0.0)?;
    runtime.tick(f64::from(FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();
    let sampled = runtime
        .runtime_sprite_state(entity)
        .ok_or("the runtime sprite state is missing")?;
    assert!(
        approx(sampled[0], 0.5)
            && approx(sampled[1], 0.25)
            && approx(sampled[2], 0.125)
            && approx(sampled[3], 0.75),
        "the sampled SpriteRenderer.m_Color must reach the render sprite, got {sampled:?}"
    );

    runtime.tick(f64::from(SECOND_SAMPLE_TIME - FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();
    let sampled = runtime
        .runtime_sprite_state(entity)
        .ok_or("the runtime sprite state is missing")?;
    assert!(
        approx(sampled[0], 0.75)
            && approx(sampled[1], 0.375)
            && approx(sampled[2], 0.1875)
            && approx(sampled[3], 0.625),
        "the second sampled SpriteRenderer.m_Color must reach the render sprite, got {sampled:?}"
    );
    assert!(
        no_diagnostics(&runtime, entity),
        "a supported SpriteRenderer.m_Color binding must not report a diagnostic"
    );
    Ok(())
}

#[test]
fn a_camera_field_of_view_curve_drives_the_render_camera() -> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.set_maximum_delta_time(1.0);
    let entity = runtime.ensure_animator(25);
    let _camera = runtime.register_render_camera(Some(entity));
    attach_clip(
        &mut runtime,
        entity,
        float_clip("Camera", "field of view", 60.0, 90.0),
    )?;

    runtime.tick(0.0)?;
    runtime.tick(f64::from(FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();
    let sampled = runtime
        .scene_camera()
        .ok_or("the scene camera is missing")?
        .params
        .field_of_view;
    assert!(
        approx(sampled, 75.0),
        "the sampled Camera field of view must reach the render camera, got {sampled}"
    );

    runtime.tick(f64::from(SECOND_SAMPLE_TIME - FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();
    let sampled = runtime
        .scene_camera()
        .ok_or("the scene camera is missing")?
        .params
        .field_of_view;
    assert!(
        approx(sampled, 82.5),
        "the second sampled Camera field of view must reach the render camera, got {sampled}"
    );
    assert!(
        no_diagnostics(&runtime, entity),
        "a supported Camera field of view binding must not report a diagnostic"
    );
    Ok(())
}

#[test]
fn an_unknown_component_property_still_reports_the_unsupported_binding()
-> Result<(), Box<dyn Error>> {
    let mut runtime = Runtime::new()?;
    runtime.set_maximum_delta_time(1.0);
    let entity = runtime.ensure_animator(30);
    attach_clip(
        &mut runtime,
        entity,
        float_clip("UnknownComponent", "m_Mystery", 0.0, 1.0),
    )?;

    runtime.tick(0.0)?;
    runtime.tick(f64::from(FIRST_SAMPLE_TIME))?;
    runtime.apply_animation_property_bindings();

    let diagnostics = runtime
        .animation()
        .typed_diagnostics(entity)
        .ok_or("the animator diagnostics are missing")?;
    assert!(
        diagnostics.iter().any(|diagnostic| matches!(
            diagnostic,
            AnimationRuntimeDiagnostic::UnsupportedBinding {
                component,
                property,
                ..
            } if component == "UnknownComponent" && property == "m_Mystery"
        )),
        "an unknown component and property pair must report the unsupported binding diagnostic, got {diagnostics:?}"
    );
    Ok(())
}
