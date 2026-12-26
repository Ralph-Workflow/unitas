use std::path::Path;
use std::sync::{Arc, Mutex};
use unitas_asset::project_settings::{QualityLevel, QualitySettings};
use unitas_asset::urp_pipeline::UrpRenderingMode;
use unitas_render::{
    CanvasUiItem, DEFAULT_MATERIAL, Mat4, Mesh, Renderer, ShadowCastingMode, ShadowSettings,
};

use super::{
    DESKTOP_QUALITY_TARGET_GROUP, EffectiveRenderPipeline, FrameInfo, GpuFramePresenter,
    GpuMeshBinding, WEB_QUALITY_TARGET_GROUP, apply_pending_display_quality,
    effective_render_pipeline, msaa_sample_count_for_runtime, shadow_settings_for_quality,
    shadow_settings_for_runtime, with_display_settings,
};
use crate::Runtime;
use crate::canvas_gpu::canvas_ui_items;

fn sample_quality_level(
    name: &str,
    shadows: u32,
    shadow_resolution: u32,
    shadow_distance: f64,
) -> QualityLevel {
    QualityLevel {
        name: name.to_string(),
        pixel_light_count: 2,
        shadows,
        shadow_resolution,
        shadow_cascades: 1,
        shadow_cascade2_split: 1.0 / 3.0,
        shadow_cascade4_split: [1.0 / 15.0, 0.2, 7.0 / 15.0],
        shadow_distance,
        texture_quality: 0,
        anisotropic_textures: 0,
        anti_aliasing: 0,
        v_sync_count: 1,
        lod_bias: 1.0,
        custom_render_pipeline_guid: None,
    }
}

#[test]
fn effective_render_pipeline_prefers_the_quality_override_and_reports_unresolved_guids() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let graphics_guid = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let override_guid = String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    let mut overridden = sample_quality_level("High", 2, 2, 50.0);
    overridden.custom_render_pipeline_guid = Some(override_guid.clone());
    runtime.quality_settings = QualitySettings {
        current_quality: 1,
        levels: vec![sample_quality_level("Low", 0, 0, 40.0), overridden],
        per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 1)],
    };
    let mut graphics = unitas_asset::project_settings::GraphicsSettings::default();
    assert!(
        graphics
            .set_custom_render_pipeline_guid(Some(&graphics_guid))
            .is_ok()
    );
    runtime.graphics_settings = Some(graphics);
    runtime.pipeline_assets = vec![imported_urp_asset(&override_guid, 1, Vec::new())];

    let resolved = effective_render_pipeline(&runtime, 1);
    assert!(
        matches!(resolved, EffectiveRenderPipeline::Urp { .. }),
        "the quality-level override must win over the GraphicsSettings default"
    );
    let unresolved = effective_render_pipeline(&runtime, 0);
    assert_eq!(
        unresolved,
        EffectiveRenderPipeline::Unresolved {
            guid: graphics_guid.clone()
        },
        "a referenced asset that did not import must stay unresolved, not fall back"
    );

    runtime.pipeline_assets = vec![imported_urp_asset(&graphics_guid, 1, Vec::new())];
    let default_resolved = effective_render_pipeline(&runtime, 0);
    assert!(
        matches!(default_resolved, EffectiveRenderPipeline::Urp { .. }),
        "without a quality override the GraphicsSettings default pipeline applies"
    );

    runtime.graphics_settings = None;
    let built_in = effective_render_pipeline(&runtime, 0);
    assert_eq!(built_in, EffectiveRenderPipeline::BuiltIn);
}

fn imported_urp_asset(
    guid: &str,
    msaa_sample_count: u32,
    renderer_data_guids: Vec<String>,
) -> unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
    unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
        guid: guid.to_string(),
        path: std::path::PathBuf::from("Assets/Pipeline.asset"),
        kind: unitas_asset::urp_pipeline::PipelineAssetKind::UrpPipelineAsset(
            unitas_asset::urp_pipeline::UrpPipelineAsset {
                script_guid: Some(String::from(
                    unitas_core::compat::URP_PIPELINE_ASSET_SCRIPT_GUID,
                )),
                default_renderer_index: 0,
                renderer_data_guids: renderer_data_guids.into_iter().map(Some).collect(),
                supports_hdr: true,
                msaa_sample_count,
                render_scale: 1.0,
                require_depth_texture: false,
                require_opaque_texture: false,
                additional_lights_per_object_limit: 4,
                shadow_distance: 50.0,
            },
        ),
    }
}

fn imported_urp_renderer_data(
    guid: &str,
    rendering_mode: UrpRenderingMode,
) -> unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
    unitas_asset::urp_pipeline::ImportedRenderPipelineAsset {
        guid: guid.to_string(),
        path: std::path::PathBuf::from("Assets/RendererData.asset"),
        kind: unitas_asset::urp_pipeline::PipelineAssetKind::UrpRendererData(
            unitas_asset::urp_pipeline::UrpRendererData {
                script_guid: Some(String::from(
                    unitas_core::compat::URP_RENDERER_DATA_SCRIPT_GUID,
                )),
                rendering_mode,
                renderer_feature_guids: Vec::new(),
            },
        ),
    }
}

#[test]
fn the_msaa_sample_count_follows_the_effective_pipeline() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let graphics_guid = String::from("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let renderer_guid = String::from("bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb");
    runtime.quality_settings = QualitySettings {
        current_quality: 0,
        levels: vec![sample_quality_level("High", 2, 2, 50.0)],
        per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 0)],
    };
    let mut graphics = unitas_asset::project_settings::GraphicsSettings::default();
    assert!(
        graphics
            .set_custom_render_pipeline_guid(Some(&graphics_guid))
            .is_ok()
    );
    runtime.graphics_settings = Some(graphics);
    runtime.pipeline_assets = vec![
        imported_urp_asset(&graphics_guid, 4, vec![renderer_guid.clone()]),
        imported_urp_renderer_data(&renderer_guid, UrpRenderingMode::Forward),
    ];
    assert_eq!(
        msaa_sample_count_for_runtime(&runtime),
        4,
        "a Forward pipeline that requests MSAA x4 renders multisampled"
    );

    runtime.pipeline_assets[1] =
        imported_urp_renderer_data(&renderer_guid, UrpRenderingMode::Deferred);
    assert_eq!(
        msaa_sample_count_for_runtime(&runtime),
        1,
        "a Deferred pipeline does not use MSAA"
    );
}

#[derive(Clone)]
struct PresentedCanvas {
    texts: Vec<String>,
    rects: usize,
}

fn attach_presented_canvas_sink(
    presenter: &mut GpuFramePresenter<'_>,
) -> Arc<Mutex<Option<PresentedCanvas>>> {
    let captured: Arc<Mutex<Option<PresentedCanvas>>> = Arc::new(Mutex::new(None));
    let sink = Arc::clone(&captured);
    presenter.surface_render = Some(Box::new(move |_renderer, frame| {
        let mut guard = sink.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        let mut texts = Vec::new();
        let mut rects = 0;
        for item in frame.canvas {
            match item {
                CanvasUiItem::Text(text) => texts.push(text.text.clone()),
                CanvasUiItem::Rect(_) => rects += 1,
            }
        }
        *guard = Some(PresentedCanvas { texts, rects });
        Ok(())
    }));
    captured
}

/// The Marble Rush scene, anchored to the crate dir so the test binary
/// runs from any cwd (testing-policy rules 17/18: no ambient cwd).
fn sample_marble_rush_scene() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../samples/marble-rush/Assets/Scenes/MarbleRush.unity")
}

/// Cooks the Marble Rush fixture the way the bundle lane does: the
/// sample's project GUID index resolves its audio, materials, and
/// quality settings into the payload.
fn cook_marble_rush_fixture() -> Option<Vec<u8>> {
    unitas_asset::cooked_scene::cook_scene_payload(&sample_marble_rush_scene()).ok()
}

#[test]
fn an_unchanged_scene_rebuilds_no_sprites_and_reads_no_transform() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let Some(cooked) = cook_marble_rush_fixture() else {
        return;
    };
    let Ok(_) = runtime.load_cooked_scene_bytes(&cooked) else {
        return;
    };
    let Ok(renderer) = Renderer::new() else {
        return;
    };
    let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
    presenter.bind_scene(&runtime);
    let info = FrameInfo {
        frame_index: 1,
        width: 800,
        height: 600,
        delta_seconds: 1.0 / 60.0,
    };
    presenter.present_window_frame(&runtime, &info);
    let first = runtime.presentation_stats();
    let _ = runtime.tick(1.0 / 60.0);
    presenter.present_window_frame(
        &runtime,
        &FrameInfo {
            frame_index: 2,
            ..info
        },
    );
    let second = runtime.presentation_stats();
    assert_eq!(
        first.sprite_rebuilds, second.sprite_rebuilds,
        "an unchanged scene must not rebuild the sprite instances"
    );
    assert_eq!(
        first.transform_queries, second.transform_queries,
        "an unchanged scene must not read the world transform again"
    );
}

#[test]
fn a_moved_entity_updates_its_proxy_and_a_settled_frame_reads_nothing() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let Some(cooked) = cook_marble_rush_fixture() else {
        return;
    };
    let Ok(_) = runtime.load_cooked_scene_bytes(&cooked) else {
        return;
    };
    let Ok(renderer) = Renderer::new() else {
        return;
    };
    let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
    presenter.bind_scene(&runtime);
    let info = FrameInfo {
        frame_index: 1,
        width: 800,
        height: 600,
        delta_seconds: 1.0 / 60.0,
    };
    presenter.present_window_frame(&runtime, &info);
    let _ = runtime.tick(1.0 / 60.0);

    // Move one entity the presenter tracks; the journal must name it.
    let Some(entity) = presenter.meshes().iter().find_map(|binding| binding.entity) else {
        return;
    };
    if let Some(transform) = runtime
        .scene_graph_mut()
        .and_then(|graph| graph.transform_mut(entity))
    {
        transform.translation = [25.0, 3.0, -7.0];
    }
    let _ = runtime.tick(1.0 / 60.0);
    let before_move = runtime.presentation_stats();
    presenter.present_window_frame(
        &runtime,
        &FrameInfo {
            frame_index: 2,
            ..info
        },
    );
    let after_move = runtime.presentation_stats();
    assert_eq!(
        after_move.sprite_rebuilds, before_move.sprite_rebuilds,
        "a transform change must not rebuild the sprite set"
    );
    let moved = after_move.transform_queries - before_move.transform_queries;
    assert!(
        moved <= 2,
        "the moved entity's frame read {moved} transforms; expected the one proxy"
    );

    // A settled frame after the move reads no transform at all.
    let _ = runtime.tick(1.0 / 60.0);
    let settled_before = runtime.presentation_stats();
    presenter.present_window_frame(
        &runtime,
        &FrameInfo {
            frame_index: 3,
            ..info
        },
    );
    let settled_after = runtime.presentation_stats();
    assert_eq!(
        settled_after.transform_queries, settled_before.transform_queries,
        "a settled frame must read no transform"
    );
    assert_eq!(
        settled_after.sprite_rebuilds, settled_before.sprite_rebuilds,
        "a settled frame must not rebuild the sprites"
    );
}

#[test]
fn windowed_present_carries_the_canvas_the_capture_path_composes() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let Some(cooked) = cook_marble_rush_fixture() else {
        return;
    };
    let Ok(_) = runtime.load_cooked_scene_bytes(&cooked) else {
        return;
    };
    let (width, height) = (800u32, 600u32);
    let items = runtime.ui_draw_items_for([width as f32, height as f32]);
    assert!(
        !items.is_empty(),
        "the scene has no canvas content to present"
    );
    let expected_texts: Vec<String> = items
        .iter()
        .filter_map(|item| item.text.as_ref().map(|text| text.text.clone()))
        .collect();
    let expected_rects = items.iter().filter(|item| item.text.is_none()).count();
    let Ok(renderer) = Renderer::new() else {
        return;
    };
    let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
    presenter.bind_scene(&runtime);
    let captured = attach_presented_canvas_sink(&mut presenter);
    let info = FrameInfo {
        frame_index: 1,
        width,
        height,
        delta_seconds: 1.0 / 60.0,
    };
    presenter.present_window_frame(&runtime, &info);
    let Some(presented) = captured.lock().ok().and_then(|guard| guard.clone()) else {
        return;
    };
    assert_eq!(
        presented.texts, expected_texts,
        "the presented frame lost the texts of the canvas"
    );
    assert_eq!(
        presented.rects, expected_rects,
        "the presented frame lost the elements of the canvas"
    );
}

#[test]
fn the_pending_display_quality_reaches_the_runtime() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    runtime.quality_settings = QualitySettings {
        current_quality: 2,
        levels: vec![
            sample_quality_level("Low", 0, 0, 40.0),
            sample_quality_level("Medium", 1, 1, 70.0),
            sample_quality_level("High", 2, 2, 50.0),
        ],
        per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 2)],
    };
    let mut applied = false;
    for _ in 0..4 {
        with_display_settings(|display| display.set_quality_level(0));
        if apply_pending_display_quality(&mut runtime) {
            applied = true;
            break;
        }
    }
    assert!(
        applied,
        "the pending display quality never reached the runtime"
    );
    assert_eq!(runtime.quality_settings.current_quality, 0);
    assert_eq!(
        shadow_settings_for_runtime(&runtime),
        ShadowSettings {
            enabled: false,
            soft: false,
            resolution_index: 0,
            distance: 40.0,
            cascade_count: 1,
            cascade2_split: 1.0 / 3.0,
            cascade4_splits: [1.0 / 15.0, 0.2, 7.0 / 15.0],
        }
    );
}

#[test]
fn quality_shadow_settings_mapping_covers_shadows_resolutions_and_distances() {
    for &(shadows, expected_enabled, expected_soft) in &[
        (0_u32, false, false),
        (1_u32, true, false),
        (2_u32, true, true),
    ] {
        for resolution_index in 0..=3 {
            for &distance in &[40.0_f64, 50.0_f64, 70.0_f64] {
                let level = sample_quality_level("Test", shadows, resolution_index, distance);
                let mapped = shadow_settings_for_quality(&level);
                assert_eq!(mapped.enabled, expected_enabled);
                assert_eq!(mapped.soft, expected_soft);
                assert_eq!(mapped.resolution_index, resolution_index);
                assert!((mapped.distance - distance as f32).abs() < 1e-5);
            }
        }
    }
}

#[test]
fn quality_shadow_settings_mapping_covers_the_cascade_splits() {
    let mut level = sample_quality_level("Test", 1, 2, 50.0);
    level.shadow_cascades = 4;
    level.shadow_cascade2_split = 0.25;
    level.shadow_cascade4_split = [0.1, 0.3, 0.6];
    let mapped = shadow_settings_for_quality(&level);
    assert_eq!(mapped.cascade_count, 4);
    assert!((mapped.cascade2_split - 0.25).abs() < 1e-6);
    assert!((mapped.cascade4_splits[0] - 0.1).abs() < 1e-6);
    assert!((mapped.cascade4_splits[1] - 0.3).abs() < 1e-6);
    assert!((mapped.cascade4_splits[2] - 0.6).abs() < 1e-6);

    let mut two = sample_quality_level("Two", 1, 1, 40.0);
    two.shadow_cascades = 2;
    two.shadow_cascade2_split = 0.4;
    let mapped = shadow_settings_for_quality(&two);
    assert_eq!(mapped.cascade_count, 2);
    assert!((mapped.cascade2_split - 0.4).abs() < 1e-6);
}

#[test]
fn a_binding_carries_its_shadow_casting_mode_into_the_gpu_instances() {
    use unitas_core::EntityId;

    use super::gpu_scene::collect_gpu_material_instances_from;

    let Ok(runtime) = Runtime::new() else {
        return;
    };
    let mesh = Mesh::from_buffers(
        &[[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        &[[0.0, 0.0, 1.0], [0.0, 0.0, 1.0], [0.0, 0.0, 1.0]],
        &[0, 1, 2],
    );
    let attributes = mesh.attributes_with_uvs(vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]]);
    for mode in [
        ShadowCastingMode::Off,
        ShadowCastingMode::On,
        ShadowCastingMode::TwoSided,
        ShadowCastingMode::ShadowsOnly,
    ] {
        let binding = GpuMeshBinding::for_scene(
            EntityId::new(3),
            mesh.clone(),
            attributes.clone(),
            [1.0, 1.0, 1.0],
            DEFAULT_MATERIAL.clone(),
            None,
            mode,
        );
        let models = [Some(Mat4::identity())];
        let bindings = [binding];
        let instances = collect_gpu_material_instances_from(&bindings, &models, &runtime);
        assert_eq!(instances.len(), 1);
        assert_eq!(instances[0].shadow_casting_mode, mode);
    }
}

#[test]
fn quality_level_for_target_prefers_per_platform_and_falls_back_to_current_quality() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    assert_eq!(runtime.quality_settings(), &QualitySettings::default());
    assert!(
        runtime
            .quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP)
            .is_none()
    );
    assert_eq!(
        shadow_settings_for_runtime(&runtime),
        ShadowSettings::disabled()
    );

    runtime.quality_settings = QualitySettings {
        current_quality: 0,
        levels: vec![
            sample_quality_level("Low", 0, 0, 40.0),
            sample_quality_level("Medium", 1, 1, 70.0),
            sample_quality_level("High", 2, 2, 50.0),
        ],
        per_platform_default_quality: vec![
            (WEB_QUALITY_TARGET_GROUP.to_string(), 1),
            (DESKTOP_QUALITY_TARGET_GROUP.to_string(), 2),
        ],
    };

    let standalone = runtime.quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP);
    assert_eq!(standalone.map(|level| level.name.as_str()), Some("High"));

    let web = runtime.quality_level_for_target(WEB_QUALITY_TARGET_GROUP);
    assert_eq!(web.map(|level| level.name.as_str()), Some("Medium"));

    let fallback = runtime.quality_level_for_target("UnknownPlatform");
    assert_eq!(fallback.map(|level| level.name.as_str()), Some("Low"));
}

#[test]
fn quality_settings_loaded_from_marble_rush_scene() -> Result<(), Box<dyn std::error::Error>> {
    let Ok(mut runtime) = Runtime::new() else {
        return Ok(());
    };
    let cooked = cook_marble_rush_fixture().ok_or("marble rush fixture cooks")?;
    let load_result = runtime.load_cooked_scene_bytes(&cooked);
    assert!(load_result.is_ok());
    assert_eq!(runtime.quality_settings().levels.len(), 3);
    assert_eq!(runtime.quality_settings().current_quality, 2);

    let standalone = runtime.quality_level_for_target(DESKTOP_QUALITY_TARGET_GROUP);
    assert!(standalone.is_some());
    if let Some(level) = standalone {
        assert_eq!(level.name, "High");
        assert_eq!(level.shadows, 2);
        assert_eq!(level.shadow_resolution, 2);
        assert!((level.shadow_distance - 50.0).abs() < 1e-6);
        assert_eq!(
            shadow_settings_for_quality(level),
            ShadowSettings {
                enabled: true,
                soft: true,
                resolution_index: 2,
                distance: 50.0,
                cascade_count: 1,
                cascade2_split: 1.0 / 3.0,
                cascade4_splits: [1.0 / 15.0, 0.2, 7.0 / 15.0],
            }
        );
    }

    let web = runtime.quality_level_for_target(WEB_QUALITY_TARGET_GROUP);
    assert!(web.is_some());
    if let Some(level) = web {
        assert_eq!(level.name, "Medium");
        assert_eq!(level.shadows, 1);
        assert_eq!(level.shadow_resolution, 1);
        assert!((level.shadow_distance - 70.0).abs() < 1e-6);
        assert_eq!(
            shadow_settings_for_quality(level),
            ShadowSettings {
                enabled: true,
                soft: false,
                resolution_index: 1,
                distance: 70.0,
                cascade_count: 1,
                cascade2_split: 1.0 / 3.0,
                cascade4_splits: [1.0 / 15.0, 0.2, 7.0 / 15.0],
            }
        );
    }
    Ok(())
}

#[test]
fn switching_quality_level_dynamically_reapplies_shadow_settings_and_v_sync_count() {
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let mut low = sample_quality_level("Low", 0, 0, 40.0);
    low.v_sync_count = 0;
    let mut medium = sample_quality_level("Medium", 1, 1, 70.0);
    medium.v_sync_count = 1;
    let mut high = sample_quality_level("High", 2, 2, 50.0);
    high.v_sync_count = 2;
    runtime.quality_settings = QualitySettings {
        current_quality: 2,
        levels: vec![low, medium, high],
        per_platform_default_quality: vec![(DESKTOP_QUALITY_TARGET_GROUP.to_string(), 2)],
    };
    let Ok(renderer) = Renderer::new() else {
        return;
    };
    let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
    presenter.bind_scene(&runtime);
    let expect_shadow = |enabled, soft, resolution_index, distance| ShadowSettings {
        enabled,
        soft,
        resolution_index,
        distance,
        cascade_count: 1,
        cascade2_split: 1.0 / 3.0,
        cascade4_splits: [1.0 / 15.0, 0.2, 7.0 / 15.0],
    };
    assert_eq!(
        presenter.shadow_settings(),
        expect_shadow(true, true, 2, 50.0)
    );
    assert_eq!(presenter.v_sync_count(), 2);

    assert!(presenter.apply_quality_level(&mut runtime, 0));
    assert_eq!(runtime.quality_settings().current_quality, 0);
    assert_eq!(
        presenter.shadow_settings(),
        expect_shadow(false, false, 0, 40.0)
    );
    assert_eq!(presenter.v_sync_count(), 0);

    assert!(presenter.apply_quality_level(&mut runtime, 1));
    assert_eq!(runtime.quality_settings().current_quality, 1);
    assert_eq!(
        presenter.shadow_settings(),
        expect_shadow(true, false, 1, 70.0)
    );
    assert_eq!(presenter.v_sync_count(), 1);

    presenter.set_v_sync_count(0);
    assert_eq!(presenter.v_sync_count(), 0);
    assert_eq!(super::v_sync_count_for_runtime(&runtime), 1);

    assert!(!presenter.apply_quality_level(&mut runtime, 99));
    assert_eq!(runtime.quality_settings().current_quality, 1);
}

#[test]
fn display_settings_state_tracks_resolution_fullscreen_pacing_and_quit() {
    let mut display = super::DisplaySettingsState::new(1280, 720, false, 1, -1, 0);
    assert_eq!(display.width(), 1280);
    assert_eq!(display.height(), 720);
    assert!(!display.full_screen());
    assert_eq!(display.v_sync_count(), 1);
    assert_eq!(display.target_frame_rate(), -1);
    assert_eq!(display.frame_interval(), None);
    assert!(!display.quit_requested());

    assert!(display.set_resolution(1920, 1080, true));
    assert_eq!(display.width(), 1920);
    assert_eq!(display.height(), 1080);
    assert!(display.full_screen());
    assert_eq!(
        display.take_pending_window_reconfigure(),
        Some((1920, 1080, true))
    );
    assert_eq!(display.take_pending_window_reconfigure(), None);

    assert!(!display.set_resolution(0, 1080, false));
    assert!(!display.set_resolution(1920, 0, false));
    assert_eq!(display.width(), 1920);
    assert_eq!(display.height(), 1080);

    display.set_full_screen(false);
    assert!(!display.full_screen());
    assert_eq!(
        display.take_pending_window_reconfigure(),
        Some((1920, 1080, false))
    );

    display.set_target_frame_rate(60);
    assert_eq!(display.target_frame_rate(), 60);
    assert_eq!(display.frame_interval(), None);

    display.set_v_sync_count(0);
    assert_eq!(display.v_sync_count(), 0);
    let interval = display.frame_interval().unwrap_or_default();
    assert!((interval.as_secs_f64() - (1.0 / 60.0)).abs() < 1e-6);

    display.set_target_frame_rate(0);
    assert_eq!(display.frame_interval(), None);
    display.set_target_frame_rate(-1);
    assert_eq!(display.frame_interval(), None);

    display.request_quit();
    assert!(display.quit_requested());
    display.clear_quit_request();
    assert!(!display.quit_requested());
}

#[test]
fn runtime_display_ffi_controls_resolution_vsync_frame_rate_quality_and_quit() {
    super::unitas_runtime_display_reset();
    assert_eq!(super::unitas_runtime_display_width(), 1280);
    assert_eq!(super::unitas_runtime_display_height(), 720);
    assert_eq!(super::unitas_runtime_display_full_screen(), 0);
    assert_eq!(super::unitas_runtime_display_v_sync_count(), 1);
    assert_eq!(super::unitas_runtime_display_target_frame_rate(), -1);
    assert_eq!(super::unitas_runtime_display_quit_requested(), 0);

    assert_eq!(
        super::unitas_runtime_display_set_resolution(1600, 900, 1),
        0
    );
    assert_eq!(super::unitas_runtime_display_width(), 1600);
    assert_eq!(super::unitas_runtime_display_height(), 900);
    assert_eq!(super::unitas_runtime_display_full_screen(), 1);
    assert_eq!(super::unitas_runtime_display_set_resolution(0, 900, 0), -2);

    assert_eq!(super::unitas_runtime_display_set_full_screen(0), 0);
    assert_eq!(super::unitas_runtime_display_full_screen(), 0);

    assert_eq!(super::unitas_runtime_display_set_v_sync_count(0), 0);
    assert_eq!(super::unitas_runtime_display_v_sync_count(), 0);
    assert_eq!(super::unitas_runtime_display_set_v_sync_count(2), 0);
    assert_eq!(super::unitas_runtime_display_v_sync_count(), 2);

    assert_eq!(super::unitas_runtime_display_set_target_frame_rate(120), 0);
    assert_eq!(super::unitas_runtime_display_target_frame_rate(), 120);

    assert_eq!(super::unitas_runtime_display_set_quality_level(1), 0);
    assert_eq!(super::unitas_runtime_display_quality_level(), 1);

    assert_eq!(super::unitas_runtime_display_request_quit(), 0);
    assert_eq!(super::unitas_runtime_display_quit_requested(), 1);
    super::unitas_runtime_display_reset();
    assert_eq!(super::unitas_runtime_display_quit_requested(), 0);
}

pub(crate) fn write_hud_canvas_scene(dir: &Path, sprite_guid: &str) -> Option<std::path::PathBuf> {
    use std::fs;
    let _ = fs::remove_dir_all(dir);
    let assets_dir = dir.join("Assets");
    let scenes_dir = assets_dir.join("Scenes");
    let settings_dir = dir.join("ProjectSettings");
    fs::create_dir_all(&scenes_dir).ok()?;
    fs::create_dir_all(&settings_dir).ok()?;
    // Cooked UI images bake from the project texture; write a 2x2 TGA the
    // cook path can resolve by GUID so the canvas keeps the sprite.
    let mut tga = vec![0u8; 18 + 2 * 2 * 3];
    tga[2] = 2;
    tga[12..14].copy_from_slice(&2u16.to_le_bytes());
    tga[14..16].copy_from_slice(&2u16.to_le_bytes());
    tga[16] = 24;
    tga[17] = 0x20;
    for chunk in tga[18..].chunks_exact_mut(3) {
        chunk[0] = 64;
        chunk[1] = 128;
        chunk[2] = 255;
    }
    let texture_path = assets_dir.join("Badge.tga");
    fs::write(&texture_path, tga).ok()?;
    fs::write(
        assets_dir.join("Badge.tga.meta"),
        format!("fileFormatVersion: 2\nguid: {sprite_guid}\nTextureImporter:\n  sRGBTexture: 1\n"),
    )
    .ok()?;
    let mut sprite_rgba = unitas_render::Rgba8::new(2, 2);
    sprite_rgba.pixels.copy_from_slice(&[
        255, 128, 64, 255, 255, 128, 64, 255, 255, 128, 64, 255, 255, 128, 64, 255,
    ]);
    unitas_render::ui_pass::register_ui_sprite_image(sprite_guid, sprite_rgba);
    let scene_yaml = format!(
        "%YAML 1.1\n%TAG !u! tag:unity3d.com,2011:\n--- !u!1 &1\nGameObject:\n  m_Name: HudCanvas\n--- !u!224 &2\nRectTransform:\n  m_GameObject: {{fileID: 1}}\n  m_Father: {{fileID: 0}}\n  m_AnchorMin: {{x: 0, y: 0}}\n  m_AnchorMax: {{x: 1, y: 1}}\n  m_AnchoredPosition: {{x: 0, y: 0}}\n  m_SizeDelta: {{x: 0, y: 0}}\n  m_Pivot: {{x: 0.5, y: 0.5}}\n--- !u!223 &3\nCanvas:\n  m_GameObject: {{fileID: 1}}\n  m_Enabled: 1\n  m_RenderMode: 0\n  m_SortingOrder: 0\n--- !u!1 &5\nGameObject:\n  m_Name: BadgeImage\n--- !u!224 &6\nRectTransform:\n  m_GameObject: {{fileID: 5}}\n  m_Father: {{fileID: 2}}\n  m_AnchorMin: {{x: 0, y: 1}}\n  m_AnchorMax: {{x: 0, y: 1}}\n  m_AnchoredPosition: {{x: 20, y: -20}}\n  m_SizeDelta: {{x: 40, y: 40}}\n  m_Pivot: {{x: 0, y: 1}}\n--- !u!114 &7\nMonoBehaviour:\n  m_GameObject: {{fileID: 5}}\n  m_Enabled: 1\n  m_Script: {{fileID: 11500000, guid: fe87c0e1cc204ed48ad3b37840f39efc, type: 3}}\n  m_Color: {{r: 1, g: 0.5, b: 0.25, a: 0.75}}\n  m_Sprite: {{fileID: 21300000, guid: {sprite_guid}, type: 3}}\n--- !u!1 &8\nGameObject:\n  m_Name: HeaderLabel\n--- !u!224 &9\nRectTransform:\n  m_GameObject: {{fileID: 8}}\n  m_Father: {{fileID: 2}}\n  m_AnchorMin: {{x: 0, y: 1}}\n  m_AnchorMax: {{x: 0, y: 1}}\n  m_AnchoredPosition: {{x: 80, y: -20}}\n  m_SizeDelta: {{x: 120, y: 24}}\n  m_Pivot: {{x: 0, y: 1}}\n--- !u!114 &10\nMonoBehaviour:\n  m_GameObject: {{fileID: 8}}\n  m_Enabled: 1\n  m_Script: {{fileID: 11500000, guid: 5f7201a12d95ffc409449d95f23cf332, type: 3}}\n  m_Text: \"Line 1\\nLine 2\"\n  m_FontSize: 18\n  m_Color: {{r: 1, g: 1, b: 1, a: 1}}\n"
    );
    let scene_path = scenes_dir.join("Hud.unity");
    fs::write(&scene_path, scene_yaml).ok()?;
    Some(scene_path)
}

#[test]
fn canvas_ui_items_map_sprites_alignment_wrap_and_clip_rect_one_to_one() {
    use std::fs;
    use unitas_render::glyphs::{HorizontalAlign, VerticalAlign};

    let dir = std::env::temp_dir().join(format!(
        "unitas_presenter_canvas_ui_items_{}",
        std::process::id()
    ));
    let sprite_guid = "22222222222222222222222222222222";
    let Some(scene_path) = write_hud_canvas_scene(&dir, sprite_guid) else {
        return;
    };
    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let payload = match unitas_asset::cooked_scene::cook_scene_payload(&scene_path) {
        Ok(payload) => payload,
        Err(_) => return,
    };
    if runtime.load_cooked_scene_bytes(&payload).is_err() {
        return;
    }
    let label_id = runtime
        .find_entity_by_name("HeaderLabel")
        .map_or(0, |entity| entity.as_u64());
    assert!(runtime.set_ui_text_layout(
        label_id,
        crate::canvas::TextLayoutConfig {
            alignment: crate::canvas::TextAnchor::MiddleCenter,
            horizontal_overflow: crate::canvas::HorizontalWrapMode::Wrap,
            vertical_overflow: crate::canvas::VerticalWrapMode::Truncate,
            line_spacing: 1.5,
        },
    ));
    let draw_items = runtime.ui_draw_items_for([800.0, 600.0]);
    let items = canvas_ui_items(&runtime, 800, 600);
    let _ = fs::remove_dir_all(&dir);

    assert_eq!(
        items.len(),
        draw_items.len(),
        "the canvas items must keep the runtime draw items one to one"
    );
    let mut rects = Vec::new();
    let mut texts = Vec::new();
    for (item, draw) in items.iter().zip(draw_items.iter()) {
        match item {
            CanvasUiItem::Rect(rect) => {
                assert!(
                    draw.text.is_none(),
                    "the canvas items lost the runtime draw order"
                );
                rects.push(rect);
            }
            CanvasUiItem::Text(text) => {
                assert!(
                    draw.text.is_some(),
                    "the canvas items lost the runtime draw order"
                );
                texts.push(text);
            }
        }
    }

    assert_eq!(rects.len(), 1);
    assert_eq!(rects[0].rect, [20.0, 20.0, 40.0, 40.0]);
    assert_eq!(rects[0].color, [1.0, 0.5, 0.25, 0.75]);
    assert!(
        rects[0].sprite.is_some(),
        "canvas_ui_items dropped the UI sprite texture"
    );
    if let Some(sprite) = &rects[0].sprite {
        assert_eq!(sprite.width, 2);
        assert_eq!(sprite.height, 2);
    }

    assert_eq!(texts.len(), 1);
    assert_eq!(texts[0].text, "Line 1\nLine 2");
    assert_eq!(texts[0].rect, [80.0, 20.0, 120.0, 24.0]);
    assert_eq!(texts[0].horizontal_align, HorizontalAlign::Center);
    assert_eq!(texts[0].vertical_align, VerticalAlign::Middle);
    assert!(texts[0].wrap);
    assert_eq!(texts[0].max_width, Some(120.0));
    assert_eq!(texts[0].line_spacing, 1.5);
    assert_eq!(texts[0].clip_rect, Some([80.0, 20.0, 120.0, 24.0]));
}

#[cfg(feature = "device")]
#[test]
fn audio_underflow_query_reports_zero_without_a_device_output() {
    let Ok(renderer) = Renderer::new() else {
        return;
    };
    let presenter = GpuFramePresenter::new(Arc::new(renderer));
    assert_eq!(presenter.total_audio_underflow_frames(), 0);
    assert_eq!(presenter.total_audio_frames_pushed(), 0);
}

#[cfg(feature = "device")]
#[test]
fn audio_mix_hook_replaces_the_bound_runtime_mix() -> Result<(), Box<dyn std::error::Error>> {
    let Ok(renderer) = Renderer::new() else {
        return Ok(());
    };
    let mut presenter = GpuFramePresenter::new(Arc::new(renderer));
    let mut runtime = Runtime::new()?;
    runtime.audio_mut().set_device_sample_rate(8);
    let clip = runtime
        .audio_mut()
        .register_clip(unitas_audio::AudioClip::new(1, 8, vec![1.0; 16]));
    let entity = unitas_core::EntityId::new(9);
    runtime.audio_mut().ensure_source(entity);
    runtime.audio_mut().set_source_clip(entity, Some(clip));
    runtime.audio_mut().play(entity, false);

    presenter.set_audio_mix_hook(|_rate, frames, output| {
        assert_eq!(output.len(), frames * unitas_audio::OUTPUT_CHANNELS);
        output.fill(0.125);
        Ok(())
    });
    presenter.update_window_frame(
        &mut runtime,
        &FrameInfo {
            frame_index: 0,
            width: 64,
            height: 64,
            delta_seconds: 0.5,
        },
    )?;
    assert!(
        presenter
            .last_mixed_samples()
            .iter()
            .all(|sample| (*sample - 0.125).abs() < f32::EPSILON),
        "the hook must fill the device mix buffer instead of the bound runtime"
    );
    assert_eq!(
        runtime.audio().mixer_sample(),
        0,
        "the orphan runtime must not advance when a mix hook owns the producer"
    );
    Ok(())
}

#[test]
fn particle_billboards_draw_as_quads_with_their_own_alpha_and_uv_rect() {
    use unitas_core::EntityId;
    use unitas_physics::particles::EmitParams;
    use unitas_render::particle_quad;

    use super::gpu_scene::collect_gpu_material_instances_from;

    let Ok(mut runtime) = Runtime::new() else {
        return;
    };
    let entity = EntityId::new(7);
    runtime.particles_mut().ensure_system(entity);
    let params = EmitParams {
        start_color: [1.0, 0.5, 0.25, 0.25],
        start_size: 2.0,
        ..EmitParams::default()
    };
    assert!(runtime.particles_mut().emit_with_params(entity, params, 3));
    let items = runtime.particle_draw_list();
    assert_eq!(items.len(), 3);

    let instances = collect_gpu_material_instances_from(&[], &[], &runtime);
    let (quad, _) = particle_quad();
    let effect_mesh = runtime.effect_mesh();
    let billboards: Vec<_> = instances
        .iter()
        .filter(|instance| std::ptr::eq(instance.mesh, quad))
        .collect();
    assert_eq!(
        billboards.len(),
        items.len(),
        "every particle draws a billboard quad, instances {instances:?}"
    );
    for (instance, item) in billboards.iter().zip(items) {
        assert!(
            !std::ptr::eq(instance.mesh, effect_mesh),
            "a particle must not draw the effect cube"
        );
        assert_eq!(instance.color[3], item.color[3]);
        assert_eq!(instance.uv_rect, item.uv_rect);
    }
    assert!(
        !instances
            .iter()
            .any(|instance| std::ptr::eq(instance.mesh, effect_mesh)),
        "the particle cube path must be gone from the presenter"
    );
}
