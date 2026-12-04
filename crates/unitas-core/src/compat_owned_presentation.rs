use super::compat_owned::OwnedCapabilityPart;

pub const REN_003_PARTS: &[OwnedCapabilityPart] = &[
            OwnedCapabilityPart {
                behavior: "a real-time directional shadow map is rendered from the project's quality level (enablement and hard or 3x3 PCF soft filtering from shadows, map size from Unity 2022.3's Built-in-RP shadowResolution multiplier rule NextPowerOfTwo(pixel_size * multiplier * 3.8), and camera-centered orthographic extent from shadowDistance, with per-platform default quality selection from m_PerPlatformDefaultQuality falling back to m_CurrentQuality)",
                location: "crates/unitas-render/src/gpu.rs",
                evidence: &[
                    "crates/unitas-render/src/gpu_tests.rs::directional_shadow_darkens_occluded_surface_and_tracks_map_size",
                    "crates/unitas-render/src/shadow.rs::shadow_map_size_matches_unity_multiplier_table",
                    "crates/unitas-runtime/src/presenter_tests.rs::quality_shadow_settings_mapping_covers_shadows_resolutions_and_distances",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "a post chain of a bright pass, a separable blur, and an ACES-fit tone map runs as render-graph passes on the offscreen, capture, and surface paths, and is enabled per quality level; the chain now carries the whole effect set per camera, so a camera's own post settings choose the tone curve (none, the neutral curve, or the ACES fit), the bloom threshold and intensity, the colour adjustments (the per-channel colour filter, the contrast around the mid grey, the post exposure, the white balance temperature and tint, and the lift, gamma and gain of each channel) and the vignette (intensity and smoothness), while every field but the enable keeps its identity value by default, so the default chain is the bloom and tone map chain of today; the colour adjustments and the vignette add a pass only when their group leaves the neutral setting, a camera that does not enable post of its own falls back to the renderer global settings, and each camera's chain runs on its own camera-private intermediate and is composited into the shared target, so two cameras in one frame never share a tone curve or a colour adjustment; a CPU mirror of the same effect maths sits beside the WGSL, so every field can be asserted without a GPU",
                location: "crates/unitas-render/src/post.rs",
                evidence: &[
                    "crates/unitas-render/src/post.rs::bright_pass_keeps_pixels_above_the_threshold_and_drops_the_rest",
                    "crates/unitas-render/src/post.rs::aces_fit_maps_zero_to_zero_and_one_to_one",
                    "crates/unitas-render/src/post.rs::aces_fit_stays_monotonic",
                    "crates/unitas-render/src/post.rs::the_blur_weights_sum_to_one",
                    "crates/unitas-render/src/post.rs::tonemap_applies_the_exposure_before_the_curve",
                    "crates/unitas-render/src/post.rs::the_post_params_fill_the_uniform_buffer_exactly",
                    "crates/unitas-render/src/post_effects_tests.rs::the_default_settings_keep_the_identity_values_of_every_effect",
                    "crates/unitas-render/src/post_effects_tests.rs::the_default_chain_matches_the_bloom_tonemap_chain_of_today",
                    "crates/unitas-render/src/post_effects_tests.rs::the_contrast_mirror_pivots_around_the_mid_grey",
                    "crates/unitas-render/src/post_effects_tests.rs::the_colour_filter_mirror_scales_each_channel",
                    "crates/unitas-render/src/post_effects_tests.rs::the_post_exposure_mirror_scales_the_colour",
                    "crates/unitas-render/src/post_effects_tests.rs::the_white_balance_mirror_warms_with_the_temperature_and_greens_with_the_tint",
                    "crates/unitas-render/src/post_effects_tests.rs::the_lift_gamma_gain_mirror_is_the_identity_for_the_default_values",
                    "crates/unitas-render/src/post_effects_tests.rs::the_vignette_mirror_darkens_the_corners_and_leaves_the_centre_alone",
                    "crates/unitas-render/src/post_effects_tests.rs::the_neutral_tonemap_mirror_maps_one_to_a_half",
                    "crates/unitas-render/src/post_effects_tests.rs::a_vignette_only_settings_leaves_the_colour_and_tonemap_maths_untouched",
                    "crates/unitas-render/src/post_effects_tests.rs::a_colour_only_settings_leaves_the_vignette_and_the_tonemap_alone",
                    "crates/unitas-render/src/post_effects_tests.rs::a_disabled_tonemap_replaces_the_tone_curve_with_a_plain_composite",
                    "crates/unitas-render/src/post_effects_tests.rs::the_two_cameras_keep_their_own_post_settings",
                    "crates/unitas-render/src/post_effects_tests.rs::the_extended_default_renders_the_same_frame_as_the_plain_default",
                ],
                missing: Some(
                    "depth of field, motion blur, ambient occlusion, film grain, chromatic aberration, screen-space reflections, colour curves, and lens and flare distortion are not implemented; recorded approximation: the post chain of a camera applies to its whole intermediate, so the region outside the viewport of a sub-viewport camera counts as background, while full viewport cameras are exact",
                ),
            },
            OwnedCapabilityPart {
                behavior: "a scene's authored VolumeProfile assets and its Volume, PostProcessVolume and PostProcessLayer components import into typed cooked artifacts, so a profile's tonemapping mode, bloom intensity and threshold, colour adjustments (post exposure, contrast, colour filter, white balance temperature and tint, lift, gamma and gain) and vignette (intensity and smoothness) arrive as typed overrides, a volume component keeps its profile reference, weight, priority, blend distance and global flag, and a camera layer keeps its antialiasing and rendering layer mask; an override whose schema the importer does not know is never dropped but kept as an unknown override and reported as a diagnostic that names the profile and the override, and a profile that no asset backs is reported as a diagnostic that names the profile, so a scene never silently loses a post-processing intent",
                location: "crates/unitas-asset/src/volume_import.rs",
                evidence: &[
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_parses_a_profile_to_typed_overrides",
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_reports_an_unknown_override_schema_naming_profile_and_override",
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_accepts_the_shadows_midtones_highlights_spelling",
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_parses_the_scene_volume_and_camera_components",
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_reads_the_overrides_a_profile_lists_by_guid",
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_cooks_the_volumes_and_the_profiles_into_the_scene",
                    "crates/unitas-asset/tests/volume_import_tests.rs::volume_import_keeps_the_volumes_through_the_cooked_scene_cache",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "a scene's authored RenderSettings (Unity !u!104) is imported by crates/unitas-asset/src/scene.rs, carried through the cooked scene payload at COOKED_SCENE_VERSION = 4 by crates/unitas-asset/src/cooked_scene.rs, and applied at runtime by crates/unitas-runtime/src/runtime_render.rs: tri-light and flat ambient, Linear, Exponential and ExponentialSquared fog, a procedural gradient skybox with a sun disc, and the parsed kind, range and spot angles of point and spot lights, which stay script-reachable through UnityEngine.Light.type, range and spotAngle; the importer maps Unity 2022.3's RenderSettings.ambientMode (0 Skybox, 1 Trilight, 3 Flat, 4 Custom) onto unitas's own scene-side ambient modes (0 Skybox, 1 Flat, 2 Trilight, 3 Custom), reading the RenderSettings document's ambientSkyColor, ambientEquatorColor and ambientGroundColor, and Unity's scene-side Light m_Type (0 Spot, 1 Directional, 2 Point, 3 Area) with range, spotAngle and innerSpotAngle; unitas exposes no managed RenderSettings API, the procedural sky is drawn by one shared pass in the headless offscreen path, the windowed surface path and the capture path, so the editor, the packaged player and a reference capture show the same sky, and the sun disc sits on the same toward-light vector the shading uses, so a directional light and the sky agree on where the sun is; unitas exposes no managed RenderSettings API, so the environment is scene-document data only, and the managed UnityEngine.LightType keeps unitas's own order (0 Directional, 1 Point, 2 Spot, 3 Area) rather than Unity's",
                location: "crates/unitas-render/src/skybox.rs",
                evidence: &[
                    "crates/unitas-asset/tests/cooked_scene_tests.rs::imports_the_authored_environment_and_the_real_light_parameters",
                    "crates/unitas-asset/tests/cooked_scene_tests.rs::the_cooked_payload_round_trips_the_environment_and_the_light_parameters",
                    "crates/unitas-asset/tests/cooked_scene_tests.rs::scenes_without_render_settings_keep_the_light_defaults",
                    "crates/unitas-asset/tests/cooked_scene_tests.rs::the_cooked_environment_payload_rejects_a_future_version",
                    "crates/unitas-render/src/skybox.rs::fog_kind_codes_match_the_shader_order",
                    "crates/unitas-render/src/skybox.rs::disabled_settings_are_inert",
                    "crates/unitas-render/src/skybox.rs::a_zero_sun_direction_falls_back_to_up",
                    "crates/unitas-render/src/gpu_tests.rs::point_spot_and_ambient_lights_accumulate_and_empty_matches_single_directional",
                    "crates/unitas-runtime/src/runtime_render_tests.rs::point_and_spot_lights_are_collected_without_runtime_unsupported_diagnostics",
                    "bridge/Unitas.Bridge.Tests/RenderTests.cs::TestLightTypeRangeAndSpotAngle",
                    "crates/unitas-asset/tests/scene_tests.rs::a_scene_naming_a_skybox_material_carries_its_guid",
                    "crates/unitas-runtime/tests/scene_environment_tests.rs::a_scene_naming_a_skybox_material_reports_the_material_guid",
                    "crates/unitas-render/src/gpu_capture.rs::the_surface_and_capture_paths_draw_the_sky_the_offscreen_path_draws",
                    "crates/unitas-render/src/gpu_capture.rs::the_capture_path_keeps_the_background_object_id_at_zero_under_the_sky",
                    "crates/unitas-runtime/tests/scene_environment_tests.rs::authored_environment_and_light_parameters_survive_the_cooked_load",
                    "crates/unitas-runtime/tests/scene_environment_tests.rs::the_sun_disc_sits_on_the_hemisphere_the_directional_light_lights",
                    "crates/unitas-asset/tests/asset_import/render_environment_project_tests.rs::the_authored_environment_project_carries_its_render_settings",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "a scene that names a cross-layout cubemap skybox material resolves the material to its cooked six-face artifact and renders the sky by sampling that cube texture, while a missing or malformed material keeps the clear colour and reports a diagnostic that names the asset",
                location: "crates/unitas-runtime/src/runtime_render.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/skybox_cubemap_tests.rs::a_scene_naming_a_cubemap_skybox_material_draws_the_cubemap",
                    "crates/unitas-runtime/tests/skybox_cubemap_tests.rs::a_scene_naming_a_missing_skybox_material_keeps_the_clear_colour_and_says_why",
                    "crates/unitas-render/src/gpu_tests.rs::skybox_cubemap_samples_directional_faces",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "light probes and reflection probes are sampled, 6-Sided, Panoramic and Procedural skybox materials are resolved and rendered beside the cross-layout cubemap, realtime area lights contribute light, runtime RenderSettings changes and DynamicGI.UpdateEnvironment recompute the environment, and split shadow cascades with the URP shadow-atlas resolution source and tent filter ladder are rendered",
                location: "crates/unitas-runtime/src/skybox_material.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/skybox_material_tests.rs::a_six_sided_skybox_material_assembles_its_faces_into_the_cube",
                    "crates/unitas-runtime/tests/skybox_material_tests.rs::a_panoramic_skybox_material_bakes_its_texture_into_the_cube",
                    "crates/unitas-runtime/tests/skybox_material_tests.rs::a_procedural_skybox_material_synthesizes_the_gradient_sky",
                    "crates/unitas-runtime/tests/skybox_material_tests.rs::a_cubemap_skybox_material_keeps_its_cubemap_texture",
                    "crates/unitas-runtime/tests/skybox_material_tests.rs::a_skybox_material_that_names_nothing_keeps_the_clear_colour_and_says_why",
                ],
                missing: Some(
                    "light probes, reflection probes and baked lightmaps are not sampled; realtime area lights do not contribute light; runtime RenderSettings mutation and DynamicGI.UpdateEnvironment are not implemented, so the environment is fixed at scene load; TMP font assets, SDF shaders and sprite assets remain missing (recorded in the TXT-001 row); cascade splitting for shadowCascades 2/4, per-renderer ShadowCastingMode, URP 14's UniversalRenderPipelineAsset shadow-atlas resolution source and cascade model, and URP's 5x5 and 7x7 tent filter ladder are not implemented; recorded approximations: Skybox-mode ambient is approximated because there is no cubemap probe, a light that serializes no inner spot angle (Unity's m_InnerSpotAngle) falls back to the outer spot angle, Unity's custom ambient mode is approximated by a flat ambient taken from the ambient sky colour, sprites and UI are unfogged, and a skybox material the resolver cannot map - one that names no texture at all, or one whose texture the cooker rejects - leaves the skybox disabled and reports a diagnostic that names the material by its Unity asset guid, while Unity's built-in default skybox material is treated as the procedural default; the skybox, fog, ambient and light-falloff evidence is numeric pixel assertion over real offscreen GPU captures, because the render crate holds no stored golden reference image; owed red gates: make verify-perf (owner: content and simulation; trigger: every milestone touching import, scene load, physics or animation; next action: run it against the import change), make verify-web (owner: platforms; trigger: web bootstrap, web packaging or wasm runtime surface; next action: run it, because the WGSL Globals layout and the Opaque pass changed), and make verify-samples (owner: editor and engine proof; trigger: bridge script compilation or the play pipeline, or samples/; next action: run it with the scenario selection tools/verify_samples.py now accepts (--project NAME, --id ID), because the unselected full lane still runs every scenario of all three games with unbounded lane time)",
                ),
            },
            OwnedCapabilityPart {
                behavior: "a staged or packaged unitas player carries the project's ProjectSettings directory next to the staged Assets directory, so the runtime resolves the Standalone quality level and renders the directional shadow; a project with no quality settings keeps the documented shadows-off fallback, only the Standalone target group is wired end to end today, and the WebGL group is unreachable because no web player crate exists",
                location: "crates/unitas-build/src/bundle.rs",
                evidence: &[
                    "crates/unitas-build/tests/build/project_settings_bundle.rs::bundled_player_carries_project_quality_settings",
                    "crates/unitas-build/tests/build/project_settings_bundle.rs::packaged_player_carries_project_quality_settings",
                    "crates/unitas-build/tests/build/project_settings_bundle.rs::bundle_without_project_settings_keeps_the_shadow_fallback",
                ],
                missing: Some(
                    "the WebGL target group stays unreachable until a web player crate exists",
                ),
            },
            OwnedCapabilityPart {
                behavior: "the shadow map's texel count follows a quality level's max_texels cap down to a 64-texel floor, and the orthographic light volume is fitted as a cube of half-extent shadowDistance around the camera position",
                location: "crates/unitas-render/src/shadow.rs",
                evidence: &[],
                missing: Some(
                    "the shadow map never falls below 64 texels even when the quality level's max_texels cap is lower, and the orthographic light volume keeps an aspect of 1.0, so a scene wider than the camera aspect can clip sideways out of the shadow volume",
                ),
            },
];

pub const UI_001_PARTS: &[OwnedCapabilityPart] = &[
            OwnedCapabilityPart {
                behavior: "Canvas, CanvasScaler, and RectTransform anchor and pivot layout resolve screen-space overlay rectangles and composite UI quads, text, and object IDs onto rendered frames",
                location: "crates/unitas-runtime/src/canvas.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/canvas_tests.rs::canvas_anchor_math_matches_unity_layout",
                    "crates/unitas-runtime/tests/canvas_tests.rs::canvas_scale_factor_follows_the_unity_match_rule",
                    "crates/unitas-runtime/tests/canvas_tests.rs::canvas_draw_items_follow_the_scaler_and_the_anchors",
                    "crates/unitas-runtime/tests/canvas_tests.rs::canvas_fixture_draws_ui_items_with_draw_order_ids",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "RectTransform anchors, pivot, sizeDelta, and anchoredPosition are settable at runtime, and the resolved world corners are readable from the same native rect model that composites the UI quads",
                location: "crates/unitas-runtime/src/canvas.rs",
                evidence: &[
                    "crates/unitas-runtime/src/rect_transform_tests.rs::rect_transform_set_and_corners_round_trip_the_unity_anchor_math",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "buttons, labels, pointer hit-testing, keyboard and gamepad focus navigation, and Button.onClick dispatch work across the runtime and C# bridge",
                location: "crates/unitas-runtime/src/ui_components.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/ui_components.rs::a_pointer_click_on_a_button_is_dispatched",
                    "crates/unitas-runtime/tests/ui_components.rs::keyboard_focus_and_enter_submit_the_focused_button",
                    "crates/unitas-runtime/tests/ui_components.rs::the_ui_abi_sets_the_text_and_reports_the_click",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "InputField focus, character entry, caret movement, backspace/delete editing, submit/cancel events, and headless canvas text and caret rendering work across the runtime and C# bridge",
                location: "crates/unitas-runtime/src/canvas.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/canvas_tests.rs::input_field_handles_char_entry_caret_movement_deletion_and_submit_cancel_events",
                    "crates/unitas-runtime/tests/canvas_tests.rs::input_field_headless_canvas_capture_renders_entered_text_and_caret",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "a uGUI Image in Sliced mode draws the nine quads of the sprite's imported border and in Tiled mode repeats the sprite, while Simple still draws one stretched quad",
                location: "crates/unitas-runtime/src/canvas.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/ui_sliced_tests.rs::sliced_image_with_an_eight_pixel_border_draws_nine_quads_with_the_border_uvs",
                    "crates/unitas-runtime/tests/ui_sliced_tests.rs::simple_image_stays_one_stretched_quad_and_tiled_repeats_the_sprite",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "screen-space camera canvases (render mode 1) resolve layout through screen_space_canvas_layouts and emit draw items and element rects like overlay canvases",
                location: "crates/unitas-runtime/src/canvas.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/canvas_tests.rs::screen_space_camera_canvas_layouts_and_draws_like_overlay",
                    "crates/unitas-runtime/tests/canvas_state_tests.rs::screen_space_camera_state_emits_draw_items_and_element_rects",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "CanvasGroup alpha and interactable gating, ScrollRect normalized scrolling with viewport clipping, RectMask2D-style rect masks, Slider and Toggle controls, and HorizontalLayoutGroup, VerticalLayoutGroup, and ContentSizeFitter layout resolve across the runtime and C# bridge",
                location: "crates/unitas-runtime/src/canvas.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/canvas_tests.rs::canvas_groups_multiply_alpha_and_gate_interaction_down_the_hierarchy",
                    "crates/unitas-runtime/src/canvas_tests.rs::normalized_position_clamps_to_unit_range",
                    "crates/unitas-runtime/src/canvas_tests.rs::content_rect_offsets_by_normalized_position",
                    "crates/unitas-runtime/src/canvas_tests.rs::viewport_mask_clips_content_draw_items",
                    "crates/unitas-runtime/tests/canvas_tests.rs::rect_masks_clip_draw_items_and_pointer_hits_to_the_mask_area",
                    "crates/unitas-runtime/tests/canvas_tests.rs::sliders_clamp_round_and_follow_the_pointer_while_dragged",
                    "crates/unitas-runtime/tests/canvas_tests.rs::toggles_flip_and_groups_keep_a_single_toggle_on",
                    "crates/unitas-runtime/tests/canvas_state_tests.rs::vertical_and_horizontal_layout_groups_with_content_size_fitter_resolve_unity_child_rects",
                    "crates/unitas-runtime/tests/ui_components.rs::the_ui_abi_drives_toggles_sliders_scalers_groups_and_masks",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "world-space canvases resolve their layout through the camera transform and emit draw items and hit-test rectangles that the window's presenter feeds every frame",
                location: "crates/unitas-runtime/src/presenter.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/canvas_tests.rs::world_space_canvas_emits_draw_items_and_hit_tests_through_camera",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "GridLayoutGroup, AspectRatioFitter, and dropdowns resolve across the runtime and the C# bridge, and GraphicRaycaster and PhysicsRaycaster dispatch pointer events natively",
                location: "crates/unitas-runtime/src/canvas_dropdown.rs",
                evidence: &[
                    "crates/unitas-runtime/tests/canvas_dropdown_tests.rs::dropdown_renders_its_option_list_and_reports_the_selection",
                    "crates/unitas-runtime/tests/canvas_dropdown_tests.rs::clicking_an_option_selects_it_and_closes_the_list",
                    "crates/unitas-runtime/tests/canvas_dropdown_tests.rs::a_pointer_over_a_closed_dropdown_targets_the_dropdown",
                    "crates/unitas-runtime/tests/canvas_dropdown_tests.rs::grid_layout_group_places_children_on_its_cells",
                    "crates/unitas-runtime/tests/canvas_dropdown_tests.rs::aspect_ratio_fitter_width_controls_height",
                    "crates/unitas-runtime/tests/canvas_dropdown_tests.rs::aspect_ratio_fitter_fits_inside_the_parent",
                ],
                missing: Some(
                    "stencil Mask, which needs a stencil buffer path in the UI pass, and UI Toolkit runtime (UIDocument, UXML, USS) are not implemented; GraphicRaycaster and PhysicsRaycaster exist as classes and the pointer events they deliver are dispatched natively, so the former line that named them as missing is retired",
                ),
            },
];

pub const AUD_001_PARTS: &[OwnedCapabilityPart] = &[
            OwnedCapabilityPart {
                behavior: "WAV, AIFF, Ogg Vorbis, and MP3 decoding, streamed Ogg music playback, AudioSource playback states and SilenceReason diagnostics, 3D distance attenuation, stereo panning, Doppler pitch shift, sample-accurate play_scheduled, and Sfx/Music/Menu mixer group buses and device handoff are executed",
                location: "crates/unitas-audio/src/lib.rs",
                evidence: &[
                    "crates/unitas-audio/tests/audio_decode_tests.rs::decoded_clip_mixes_through_audio_world",
                    "crates/unitas-audio/src/tests.rs::group_gains_apply_only_to_their_own_bus",
                    "crates/unitas-audio/src/tests.rs::doppler_raises_pitch_for_an_approaching_source_and_lowers_it_for_a_receding_one",
                    "crates/unitas-audio/src/tests.rs::sources_scheduled_at_adjacent_samples_render_without_gap_or_overlap",
                    "crates/unitas-audio/src/output.rs::handoff_drains_the_exact_frames_that_were_pushed",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "AudioSource.PlayClipAtPoint spawns a temporary spatial voice at a world position, mixes with distance attenuation and stereo panning, and removes the voice when the clip ends",
                location: "crates/unitas-audio/src/lib.rs",
                evidence: &[
                    "crates/unitas-audio/src/tests.rs::play_clip_at_point_emits_energy_spatially_and_removes_temp_voice",
                    "crates/unitas-runtime/src/abi_audio.rs::play_clip_at_point_abi_mixes_spatially_and_removes_temp_voice",
                    "bridge/Unitas.Bridge.Tests/PlayClipAtPointTests.cs::TestMixShowsEnergyAtPosition",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "AudioListener and AudioSource output analysis (GetOutputData and GetSpectrumData over a preallocated post-mix tap with Unity's FFTWindow scaling) and the device configuration change event are supported",
                location: "crates/unitas-audio/src/tap.rs",
                evidence: &[
                    "crates/unitas-audio/src/tap.rs::tap_keeps_the_newest_frames_of_a_channel",
                    "crates/unitas-audio/src/tap.rs::spectrum_reports_the_peak_of_a_tone",
                    "crates/unitas-audio/src/output.rs::write_output_emits_the_mixed_samples_verbatim",
                    "crates/unitas-runtime/tests/audio_analysis_tests.rs::the_spectrum_call_reports_the_tone_it_reads",
                    "crates/unitas-runtime/tests/audio_analysis_tests.rs::the_configuration_version_is_stable_between_changes",
                    "bridge/Unitas.Bridge.Tests/AudioAnalysisTests.cs::TheListenerAndTheSourceReadThePostMixOutput",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "an authored AudioReverbZone cooks into the scene, registers with the runtime audio world, and drives the wet send from the LISTENER's distance to the zone box, so the reverb tail belongs to the room the listener hears rather than to a source's place",
                location: "crates/unitas-audio/src/lib.rs",
                evidence: &[
                    "crates/unitas-audio/src/lib.rs::the_wet_send_follows_the_listener_not_the_source",
                    "crates/unitas-runtime/tests/reverb_zone_scene_tests.rs::a_cooked_reverb_zone_registers_with_the_runtime_audio_world",
                ],
                missing: None,
            },
            OwnedCapabilityPart {
                behavior: "AudioMixer asset import with its group tree, snapshots, exposed parameters and snapshot transitions, mixer-group effect chains, and the distortion, reverb and chorus source filters",
                location: "crates/unitas-audio/src/mixer.rs",
                evidence: &[
                    "crates/unitas-audio/src/mixer.rs::a_group_effect_chain_rides_the_group_bus",
                    "crates/unitas-audio/src/fx.rs::the_filter_chain_applies_the_chorus_after_the_other_effects",
                    "crates/unitas-audio/src/dsp.rs::the_depth_modulates_the_delay_over_time",
                    "crates/unitas-audio/tests/audio_dsp_audibility_tests.rs::a_distortion_filter_raises_the_spectral_energy_of_the_tone",
                    "crates/unitas-audio/tests/audio_dsp_audibility_tests.rs::a_chorus_filter_moves_the_spectral_peak_of_the_tone_into_the_sidebands",
                    "crates/unitas-audio/tests/audio_dsp_audibility_tests.rs::the_mixer_group_effect_chain_rides_the_group_bus",
                    "crates/unitas-runtime/tests/audio_probe_tap_tests.rs::a_headless_tick_publishes_the_mixed_signal_to_the_post_mix_tap",
                    "crates/unitas-runtime/tests/audio_probe_tap_tests.rs::a_muted_source_publishes_silence_to_the_post_mix_tap",
                    "bridge/Unitas.Bridge.Tests/AudioFilterPushTests.cs::The distortion filter pushes its level",
                    "bridge/Unitas.Bridge.Tests/AudioFilterPushTests.cs::The chorus filter pushes its delay",
                ],
                missing: Some(
                    "OnAudioFilterRead, ambisonic decoding, and Microphone capture are not implemented; every source observes the single shared post-mix bus rather than an isolated per-source tap, and the stream rebuild after a device error is not yet driven from the presenter's per-tick path",
                ),
            },
            OwnedCapabilityPart {
                behavior: "AudioLowPassFilter, AudioHighPassFilter, and AudioEchoFilter on an AudioSource process the source's audio with a biquad low-pass, a biquad high-pass, and a feedback-delay echo on the real mix path",
                location: "crates/unitas-audio/src/fx.rs",
                evidence: &[
                    "crates/unitas-audio/tests/audio_fx_tests.rs::low_pass_filter_attenuates_8khz_by_30db_and_passes_200hz",
                    "crates/unitas-audio/tests/audio_fx_tests.rs::high_pass_filter_attenuates_200hz_by_30db_and_passes_8khz",
                    "crates/unitas-audio/tests/audio_fx_tests.rs::echo_filter_repeats_after_the_delay_and_decays",
                    "crates/unitas-runtime/tests/audio_filter_abi_tests.rs::runtime_abi_audio_filters_round_trip",
                ],
                missing: None,
            },
];
