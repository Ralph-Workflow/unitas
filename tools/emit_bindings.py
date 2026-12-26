from __future__ import annotations

import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Mapping

REPO_ROOT = Path(__file__).resolve().parent.parent
BRIDGE = REPO_ROOT / "bridge/Unitas.Bridge"
JOBS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_jobs.rs"
JOBS_TARGET = BRIDGE / "RuntimeInteropJobs.cs"
ABI_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi.rs"
LOCALIZATION_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_localization.rs"
AUDIO_ANALYSIS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_audio_analysis.rs"
UI_EVENTS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_ui_events.rs"
UI_TOOLKIT_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_ui_toolkit.rs"
EFFECTORS2D_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_effectors2d.rs"
TRAILS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_trails.rs"
SCRIPTABLE_OBJECT_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/scriptable_object.rs"
INPUT_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_input.rs"
JOINTS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_joints.rs"
JOINTS2D_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_joints2d.rs"
PLAYER_LOOP_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_player_loop.rs"
QUERIES_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_queries.rs"
SIMULATION_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_simulation.rs"
PROFILER_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_profiler.rs"
RENDER_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_render.rs"
PHYSICS3D_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_physics3d.rs"
PHYSICS2D_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_physics2d.rs"
TERRAIN_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_terrain.rs"
PARTICLES_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_particles.rs"
CINEMACHINE_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/cinemachine.rs"
PRESENTER_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/presenter.rs"
UI_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_ui.rs"
VIDEO_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_video.rs"
NAVIGATION_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_navigation.rs"
WHEEL_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_wheel.rs"
IMGUI_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_imgui.rs"
ARTICULATION_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_articulation.rs"
PLAYABLE_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_playable.rs"
SKINNING_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_skinning.rs"

BEGIN_MARKER = "        // BEGIN GENERATED: tools/emit_bindings.py"
END_MARKER = "        // END GENERATED: tools/emit_bindings.py"
INDENT = "        "
LINE_LIMIT = 100
DECLARATION_LINE_LIMIT = 160
USAGE = "usage: emit_bindings.py [--check] [--only TARGET]\n"

FN_RE = re.compile(r'pub\s+extern\s+"C"\s+fn\s+(?P<name>\w+)\s*\(')
RETURN_RE = re.compile(r"\s*->\s*(?P<ret>[A-Za-z_][A-Za-z0-9_:]*)")

CS_TYPES = {
    "u8": "byte",
    "u16": "ushort",
    "u32": "uint",
    "u64": "ulong",
    "i8": "sbyte",
    "i16": "short",
    "i32": "int",
    "i64": "long",
    "f32": "float",
    "f64": "double",
    "usize": "UIntPtr",
    "isize": "IntPtr",
    "*mut c_void": "IntPtr",
    "*const c_void": "IntPtr",
    "*mut f32": "IntPtr",
    "*const f32": "IntPtr",
    "*mut u8": "IntPtr",
    "*const u8": "IntPtr",
    "*mut u16": "IntPtr",
    "*const u16": "IntPtr",
    "*mut u32": "IntPtr",
    "*const u32": "IntPtr",
}

FUNCTION_POINTER_PREFIX = 'extern "C" fn('

NO_MANAGED_DECLARATION = "no managed declaration: the native export is not surfaced to managed code"


@dataclass(frozen=True)
class RustFn:
    name: str
    params: tuple[tuple[str, str], ...]
    ret: str | None


@dataclass(frozen=True)
class ExportMeta:
    name: str | None = None
    accessibility: str | None = None
    entry_point: str | None = None
    comment: str | None = None
    types: Mapping[str, str] = field(default_factory=dict)
    params: Mapping[str, str] = field(default_factory=dict)
    skip: str | None = None


@dataclass(frozen=True)
class TargetPair:
    source: Path
    target: Path
    label: str = ""
    exports: tuple[str, ...] = ()
    prefix: str = ""
    indent: str = INDENT
    line_limit: int = LINE_LIMIT
    accessibility: str = "public"
    params: Mapping[str, str] = field(default_factory=dict)
    types: Mapping[str, str] = field(default_factory=dict)
    metadata: Mapping[str, ExportMeta] = field(default_factory=dict)

    @property
    def begin_marker(self) -> str:
        return f"{self.indent}// BEGIN GENERATED: tools/emit_bindings.py{self._label}"

    @property
    def end_marker(self) -> str:
        return f"{self.indent}// END GENERATED: tools/emit_bindings.py{self._label}"

    @property
    def _label(self) -> str:
        return f" {self.label}" if self.label else ""


@dataclass(frozen=True)
class SkippedExport:
    name: str
    signature: str
    reason: str


JOBS_PAIR = TargetPair(
    source=JOBS_SOURCE,
    target=JOBS_TARGET,
    prefix="unitas_runtime_jobs_",
)

ABI_CORE_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.cs",
    label="abi-core",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_new",
        "unitas_runtime_path_buffer",
        "unitas_runtime_load_scene",
        "unitas_runtime_load_cooked_scene_file",
        "unitas_runtime_load_cooked_scene_bytes",
        "unitas_runtime_load_scene_bytes",
        "unitas_runtime_load_scene_mode",
        "unitas_runtime_load_cooked_scene_bytes_mode",
        "unitas_runtime_root_count",
        "unitas_runtime_set_script_callback",
        "unitas_runtime_set_script_batch_dispatch",
        "unitas_runtime_tick",
        "unitas_runtime_destroy",
        "unitas_runtime_error_message",
        "unitas_runtime_fixed_timestep",
        "unitas_runtime_set_time_scale",
        "unitas_runtime_set_fixed_timestep",
        "unitas_runtime_time_scale",
        "unitas_runtime_set_maximum_delta_time",
        "unitas_runtime_maximum_delta_time",
    ),
    metadata={
        "unitas_runtime_new": ExportMeta(
            name="unitas_runtime_new_native",
            accessibility="private",
            entry_point="unitas_runtime_new",
        ),
        "unitas_runtime_path_buffer": ExportMeta(types={"return": "IntPtr"}),
        "unitas_runtime_load_scene": ExportMeta(skip=NO_MANAGED_DECLARATION),
        "unitas_runtime_load_cooked_scene_file": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_load_cooked_scene_bytes": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_load_scene_bytes": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_load_scene_mode": ExportMeta(skip=NO_MANAGED_DECLARATION),
        "unitas_runtime_load_cooked_scene_bytes_mode": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_set_script_callback": ExportMeta(
            skip="callback parameter: the managed signature takes a script callback delegate",
        ),
        "unitas_runtime_set_script_batch_dispatch": ExportMeta(
            skip="callback parameter: the managed signature takes a batch dispatch delegate",
        ),
        "unitas_runtime_tick": ExportMeta(
            comment=(
                "deltaSeconds is the unscaled wall delta; the runtime applies its own time scale."
            ),
        ),
        "unitas_runtime_destroy": ExportMeta(
            name="unitas_runtime_destroy_native",
            accessibility="private",
            entry_point="unitas_runtime_destroy",
        ),
        "unitas_runtime_error_message": ExportMeta(types={"return": "IntPtr"}),
        "unitas_runtime_set_fixed_timestep": ExportMeta(skip=NO_MANAGED_DECLARATION),
    },
)

ABI_SCENE_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.Scene.cs",
    label="abi-scene",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_load_cooked_scene_file_mode",
        "unitas_runtime_unload_scene",
        "unitas_runtime_scene_count",
        "unitas_runtime_scene_name",
        "unitas_runtime_set_active_scene",
        "unitas_runtime_active_scene_index",
        "unitas_runtime_dont_destroy_on_load",
    ),
    metadata={
        "unitas_runtime_load_cooked_scene_file_mode": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_unload_scene": ExportMeta(types={"address": "IntPtr"}),
    },
)

ABI_OBJECTS_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.Objects.cs",
    label="abi-objects",
    line_limit=DECLARATION_LINE_LIMIT,
    exports=(
        "unitas_runtime_object_create",
        "unitas_runtime_object_attach_script",
        "unitas_runtime_object_set_transform",
        "unitas_runtime_object_get_transform",
        "unitas_runtime_object_set_parent",
        "unitas_runtime_object_parent",
        "unitas_runtime_object_create_body",
        "unitas_runtime_object_create_mesh_body",
    ),
    metadata={},
)

ABI_APP_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.App.cs",
    label="abi-app",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_company_name",
        "unitas_runtime_product_name",
        "unitas_runtime_project_version",
    ),
    metadata={},
)

ABI_JOBS_APP_PAIR = TargetPair(
    source=JOBS_SOURCE,
    target=BRIDGE / "RuntimeInterop.App.cs",
    label="abi-jobs-app",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_script_index_build",
        "unitas_runtime_resources_scan",
    ),
    metadata={
        "unitas_runtime_script_index_build": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_resources_scan": ExportMeta(types={"address": "IntPtr"}),
    },
)

LOCALIZATION_PAIR = TargetPair(
    source=LOCALIZATION_SOURCE,
    target=BRIDGE / "RuntimeInterop.Localization.cs",
    prefix="unitas_runtime_localization_",
)

AUDIO_ANALYSIS_PAIR = TargetPair(
    source=AUDIO_ANALYSIS_SOURCE,
    target=BRIDGE / "RuntimeInterop.AudioAnalysis.cs",
    prefix="unitas_runtime_audio_analysis_",
)

UI_EVENTS_PAIR = TargetPair(
    source=UI_EVENTS_SOURCE,
    target=BRIDGE / "RuntimeInterop.UiEvents.cs",
    prefix="unitas_runtime_ui_events_",
)

PHYSICS2D_QUERIES_PAIR = TargetPair(
    source=PHYSICS2D_SOURCE,
    target=BRIDGE / "RuntimeInterop.Physics2D.Queries.cs",
    label="physics2d-queries",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime", "angle_deg": "angle"},
    exports=(
        "unitas_runtime_circle_cast2d",
        "unitas_runtime_capsule_cast2d",
    ),
)

EFFECTORS2D_PAIR = TargetPair(
    source=EFFECTORS2D_SOURCE,
    target=BRIDGE / "RuntimeInterop.Effectors2D.cs",
    label="effectors2d",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_collider2d_set_area_effector",
        "unitas_runtime_collider2d_set_point_effector",
        "unitas_runtime_collider2d_set_buoyancy_effector",
    ),
)

TRAILS_PAIR = TargetPair(
    source=TRAILS_SOURCE,
    target=BRIDGE / "RuntimeInterop.Trail.cs",
    label="trails",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    prefix="unitas_runtime_trail_",
    metadata={
        "unitas_runtime_trail_set_full_width_speed": ExportMeta(skip=NO_MANAGED_DECLARATION),
    },
)

SCRIPTABLE_OBJECT_PAIR = TargetPair(
    source=SCRIPTABLE_OBJECT_SOURCE,
    target=BRIDGE / "RuntimeInterop.ScriptableObject.cs",
    label="scriptable-object",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    prefix="unitas_runtime_scriptable_object_",
    metadata={
        "unitas_runtime_scriptable_object_name_buffer": ExportMeta(types={"return": "IntPtr"}),
    },
)

INPUT_GAMEPAD_PAIR = TargetPair(
    source=INPUT_SOURCE,
    target=BRIDGE / "RuntimeInterop.InputSystem.cs",
    label="input-gamepad",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    prefix="unitas_runtime_input_gamepad_",
)

JOINTS_3D_PAIR = TargetPair(
    source=JOINTS_SOURCE,
    target=BRIDGE / "RuntimeInterop.Joints.cs",
    label="joints-3d",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_joint3d_set",
        "unitas_runtime_joint3d_remove",
        "unitas_runtime_body_rotation",
    ),
)

JOINTS_2D_PAIR = TargetPair(
    source=JOINTS2D_SOURCE,
    target=BRIDGE / "RuntimeInterop.Joints.cs",
    label="joints-2d",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_joint2d_set",
        "unitas_runtime_joint2d_remove",
        "unitas_runtime_body2d_position",
    ),
)

PLAYER_LOOP_PAIR = TargetPair(
    source=PLAYER_LOOP_SOURCE,
    target=BRIDGE / "RuntimeInterop.PlayerLoop.cs",
    label="player-loop",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="private",
    params={"handle": "runtime"},
    prefix="unitas_runtime_player_loop_",
    metadata={
        "unitas_runtime_player_loop_buffer": ExportMeta(types={"return": "IntPtr"}),
        "unitas_runtime_player_loop_register_custom_system": ExportMeta(
            types={"callback": "PlayerLoopCustomCallback"},
        ),
    },
)

QUERIES_PAIR = TargetPair(
    source=QUERIES_SOURCE,
    target=BRIDGE / "RuntimeInterop.Queries.cs",
    label="queries",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_capsule_cast",
        "unitas_runtime_overlap_box",
        "unitas_runtime_overlap_capsule",
        "unitas_runtime_check_box",
        "unitas_runtime_check_sphere",
        "unitas_runtime_check_capsule",
    ),
)

SIMULATION_PAIR = TargetPair(
    source=SIMULATION_SOURCE,
    target=BRIDGE / "RuntimeInterop.Simulation.cs",
    label="simulation",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    prefix="unitas_runtime_physics",
)

PROFILER_PAIR = TargetPair(
    source=PROFILER_SOURCE,
    target=BRIDGE / "RuntimeInterop.Profiler.cs",
    label="profiler",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="private",
    exports=(
        "unitas_runtime_profiler_start_capture",
        "unitas_runtime_profiler_stop_capture",
        "unitas_runtime_profiler_capture_size",
        "unitas_runtime_profiler_capture_buffer",
        "unitas_runtime_profiler_scratch_buffer",
        "unitas_runtime_profiler_begin_sample",
        "unitas_runtime_profiler_end_sample",
    ),
    metadata={
        "unitas_runtime_profiler_capture_buffer": ExportMeta(types={"return": "IntPtr"}),
        "unitas_runtime_profiler_scratch_buffer": ExportMeta(types={"return": "IntPtr"}),
    },
)

SPRITE_PAIR = TargetPair(
    source=RENDER_SOURCE,
    target=BRIDGE / "RuntimeInterop.Sprite.cs",
    label="sprite",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    exports=(
        "unitas_runtime_sprite_create",
        "unitas_runtime_sprite_set_color",
        "unitas_runtime_sprite_set_sorting",
        "unitas_runtime_sprite_set_flip",
        "unitas_runtime_sprite_set_enabled",
        "unitas_runtime_sprite_set_draw_mode",
        "unitas_runtime_sprite_get_state",
    ),
)

PHYSICS_SETTINGS_3D_PAIR = TargetPair(
    source=PHYSICS3D_SOURCE,
    target=BRIDGE / "RuntimeInterop.Physics.Settings.cs",
    label="physics-settings-3d",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime", "enabled": "autoSync"},
    exports=(
        "unitas_runtime_sync_transforms_3d",
        "unitas_runtime_physics_set_auto_sync_transforms",
        "unitas_runtime_physics_get_auto_sync_transforms",
        "unitas_runtime_physics_set_queries_hit_triggers",
        "unitas_runtime_physics_get_queries_hit_triggers",
    ),
)

PHYSICS_SETTINGS_2D_PAIR = TargetPair(
    source=PHYSICS2D_SOURCE,
    target=BRIDGE / "RuntimeInterop.Physics.Settings.cs",
    label="physics-settings-2d",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime", "enabled": "autoSync"},
    exports=(
        "unitas_runtime_sync_transforms_2d",
        "unitas_runtime_physics2d_set_auto_sync_transforms",
        "unitas_runtime_physics2d_get_auto_sync_transforms",
        "unitas_runtime_physics2d_set_queries_hit_triggers",
        "unitas_runtime_physics2d_get_queries_hit_triggers",
    ),
)

TERRAIN_PAIR = TargetPair(
    source=TERRAIN_SOURCE,
    target=BRIDGE / "RuntimeInterop.Terrain.cs",
    label="terrain",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    prefix="unitas_runtime_terrain_",
    types={"out_buffer": "IntPtr", "in_buffer": "IntPtr"},
)

PARTICLES_PAIR = TargetPair(
    source=PARTICLES_SOURCE,
    target=BRIDGE / "RuntimeInterop.Particles.cs",
    label="particles",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    prefix="unitas_runtime_particle_system_",
)

CINEMACHINE_PAIR = TargetPair(
    source=CINEMACHINE_SOURCE,
    target=BRIDGE / "RuntimeInterop.Cinemachine.cs",
    label="cinemachine",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    params={"delta": "deltaSeconds"},
    prefix="unitas_cinemachine_",
)

DISPLAY_PAIR = TargetPair(
    source=PRESENTER_SOURCE,
    target=BRIDGE / "RuntimeInterop.Display.cs",
    label="display",
    line_limit=DECLARATION_LINE_LIMIT,
    prefix="unitas_runtime_display_",
)

RIGIDBODY_DEPTH_PAIR = TargetPair(
    source=PHYSICS3D_SOURCE,
    target=BRIDGE / "RuntimeInterop.RigidbodyDepth.cs",
    label="rigidbody-depth",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    exports=(
        "unitas_runtime_body_angular_velocity",
        "unitas_runtime_set_body_angular_velocity",
        "unitas_runtime_add_body_torque",
        "unitas_runtime_add_body_relative_force",
        "unitas_runtime_add_body_relative_torque",
        "unitas_runtime_add_body_force_at_position",
        "unitas_runtime_add_body_explosion_force",
        "unitas_runtime_body_sleep",
        "unitas_runtime_body_wake_up",
        "unitas_runtime_body_is_sleeping",
        "unitas_runtime_body_set_interpolation",
        "unitas_runtime_body_get_interpolation",
        "unitas_runtime_body_set_constraints",
        "unitas_runtime_body_get_constraints",
    ),
)

UI_INPUT_FIELD_PAIR = TargetPair(
    source=UI_SOURCE,
    target=BRIDGE / "RuntimeInterop.UiInputField.cs",
    label="ui-input-field",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_input_char_event",
        "unitas_runtime_ui_input_field_create",
        "unitas_runtime_ui_input_field_set_text",
        "unitas_runtime_ui_input_field_get_text",
        "unitas_runtime_ui_input_field_set_placeholder",
        "unitas_runtime_ui_input_field_set_interactable",
        "unitas_runtime_ui_input_field_set_character_limit",
        "unitas_runtime_ui_input_field_get_caret_position",
        "unitas_runtime_ui_input_field_set_caret_position",
        "unitas_runtime_ui_input_field_focus",
        "unitas_runtime_ui_input_field_is_focused",
        "unitas_runtime_ui_input_field_was_canceled",
        "unitas_runtime_ui_input_field_take_value_changed",
        "unitas_runtime_ui_input_field_take_end_edit",
    ),
    metadata={
        "unitas_runtime_ui_input_field_set_text": ExportMeta(
            params={"ptr": "textPointer", "len": "textLength"},
        ),
        "unitas_runtime_ui_input_field_set_placeholder": ExportMeta(
            params={"ptr": "textPointer", "len": "textLength"},
        ),
    },
)

VIDEO_PAIR = TargetPair(
    source=VIDEO_SOURCE,
    target=BRIDGE / "RuntimeInterop.Video.cs",
    label="video",
    line_limit=DECLARATION_LINE_LIMIT,
    prefix="unitas_runtime_video_",
)

UI_PAIR = TargetPair(
    source=UI_SOURCE,
    target=BRIDGE / "RuntimeInterop.UI.cs",
    label="ui",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_ui_text_set",
        "unitas_runtime_ui_text_style",
        "unitas_runtime_ui_text_layout",
        "unitas_runtime_ui_text_rich_set",
        "unitas_runtime_ui_set_text_font",
        "unitas_runtime_ui_register_font",
        "unitas_runtime_ui_pointer_over",
        "unitas_runtime_ui_element_enabled_set",
        "unitas_runtime_ui_layout_group_set",
        "unitas_runtime_ui_content_size_fitter_set",
        "unitas_runtime_ui_rect_transform_set",
        "unitas_runtime_ui_rect_transform_get",
        "unitas_runtime_ui_rect_transform_corners_get",
        "unitas_runtime_ui_canvas_group_set",
        "unitas_runtime_ui_canvas_scaler_set",
        "unitas_runtime_ui_slider_create",
        "unitas_runtime_ui_slider_set_value",
        "unitas_runtime_ui_slider_get_value",
        "unitas_runtime_ui_slider_take_value_changed",
        "unitas_runtime_ui_toggle_create",
        "unitas_runtime_ui_toggle_set_value",
        "unitas_runtime_ui_toggle_get",
        "unitas_runtime_ui_toggle_take_value_changed",
        "unitas_runtime_ui_scroll_rect_create",
        "unitas_runtime_ui_scroll_rect_set_normalized",
        "unitas_runtime_ui_scroll_rect_get_horizontal",
        "unitas_runtime_ui_scroll_rect_get_vertical",
        "unitas_runtime_ui_dropdown_set_options",
        "unitas_runtime_ui_dropdown_set_value",
        "unitas_runtime_ui_dropdown_set_open",
        "unitas_runtime_ui_dropdown_take_value_changed",
        "unitas_runtime_ui_grid_layout_group_set",
        "unitas_runtime_ui_aspect_ratio_fitter_set",
    ),
    metadata={
        "unitas_runtime_ui_text_set": ExportMeta(
            params={"ptr": "textPointer", "len": "textLength"},
        ),
        "unitas_runtime_ui_rect_transform_get": ExportMeta(params={"out_ptr": "outPointer"}),
        "unitas_runtime_ui_rect_transform_corners_get": ExportMeta(
            params={"out_ptr": "outPointer"},
        ),
    },
)

NAVIGATION_PAIR = TargetPair(
    source=NAVIGATION_SOURCE,
    target=BRIDGE / "RuntimeInterop.Navigation.cs",
    label="navigation",
    line_limit=DECLARATION_LINE_LIMIT,
    accessibility="internal",
    prefix="unitas_runtime_navmesh_",
    types={"out_buffer": "IntPtr", "in_buffer": "IntPtr"},
    metadata={
        "unitas_runtime_navmesh_bake_surface": ExportMeta(skip=NO_MANAGED_DECLARATION),
        "unitas_runtime_navmesh_refresh_surfaces": ExportMeta(skip=NO_MANAGED_DECLARATION),
    },
)

WHEEL_PAIR = TargetPair(
    source=WHEEL_SOURCE,
    target=BRIDGE / "RuntimeInterop.Wheel.cs",
    label="wheel",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    prefix="unitas_runtime_wheel_",
)

IMGUI_PAIR = TargetPair(
    source=IMGUI_SOURCE,
    target=BRIDGE / "RuntimeInterop.Imgui.cs",
    label="imgui",
    prefix="unitas_runtime_imgui_",
)

ARTICULATION_PAIR = TargetPair(
    source=ARTICULATION_SOURCE,
    target=BRIDGE / "RuntimeInterop.Articulation.cs",
    label="articulation",
    line_limit=DECLARATION_LINE_LIMIT,
    prefix="unitas_runtime_articulation_",
)

DIRECTOR_PAIR = TargetPair(
    source=PLAYABLE_SOURCE,
    target=BRIDGE / "RuntimeInterop.Director.cs",
    label="director",
    line_limit=DECLARATION_LINE_LIMIT,
    prefix="unitas_runtime_director_",
)

SKINNING_PAIR = TargetPair(
    source=SKINNING_SOURCE,
    target=BRIDGE / "RuntimeInterop.Skinning.cs",
    label="skinning",
    line_limit=DECLARATION_LINE_LIMIT,
    prefix="unitas_runtime_skinned_mesh_",
)

RENDER_MESH_PAIR = TargetPair(
    source=RENDER_SOURCE,
    target=BRIDGE / "RuntimeInterop.RenderMesh.cs",
    label="render-mesh",
    line_limit=DECLARATION_LINE_LIMIT,
    exports=("unitas_runtime_render_mesh_create_with_uvs",),
)

UI_TOOLKIT_PAIR = TargetPair(
    source=UI_TOOLKIT_SOURCE,
    target=BRIDGE / "RuntimeInterop.UiToolkit.cs",
    label="ui-toolkit",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    prefix="unitas_runtime_uitk_",
)

EXTENDED_PAIRS = (
    PHYSICS2D_QUERIES_PAIR,
    EFFECTORS2D_PAIR,
    TRAILS_PAIR,
    SCRIPTABLE_OBJECT_PAIR,
    INPUT_GAMEPAD_PAIR,
    JOINTS_3D_PAIR,
    JOINTS_2D_PAIR,
    PLAYER_LOOP_PAIR,
    QUERIES_PAIR,
    SIMULATION_PAIR,
    PROFILER_PAIR,
    SPRITE_PAIR,
    PHYSICS_SETTINGS_3D_PAIR,
    PHYSICS_SETTINGS_2D_PAIR,
    TERRAIN_PAIR,
    PARTICLES_PAIR,
    CINEMACHINE_PAIR,
    DISPLAY_PAIR,
    RIGIDBODY_DEPTH_PAIR,
    UI_INPUT_FIELD_PAIR,
    VIDEO_PAIR,
    UI_PAIR,
    NAVIGATION_PAIR,
    IMGUI_PAIR,
    RENDER_MESH_PAIR,
    ARTICULATION_PAIR,
    DIRECTOR_PAIR,
    SKINNING_PAIR,
    UI_TOOLKIT_PAIR,
)

PAIRS = (
    JOBS_PAIR,
    ABI_CORE_PAIR,
    ABI_SCENE_PAIR,
    ABI_OBJECTS_PAIR,
    ABI_APP_PAIR,
    ABI_JOBS_APP_PAIR,
    LOCALIZATION_PAIR,
    AUDIO_ANALYSIS_PAIR,
    UI_EVENTS_PAIR,
    WHEEL_PAIR,
)

ALL_PAIRS = PAIRS + EXTENDED_PAIRS


def _balanced(text: str, open_index: int) -> tuple[str, int]:
    depth = 0
    for index in range(open_index, len(text)):
        char = text[index]
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if depth == 0:
                return text[open_index + 1 : index], index + 1
    return text[open_index + 1 :], len(text)


def _split_params(text: str) -> list[str]:
    parts: list[str] = []
    depth = 0
    start = 0
    for index, char in enumerate(text):
        if char in "([":
            depth += 1
        elif char in ")]":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(text[start:index])
            start = index + 1
    parts.append(text[start:])
    return [part.strip() for part in parts if part.strip()]


def parse_description(path: Path, prefix: str = "") -> list[RustFn]:
    text = path.read_text(encoding="utf-8")
    functions: list[RustFn] = []
    for match in FN_RE.finditer(text):
        name = match.group("name")
        if prefix and not name.startswith(prefix):
            continue
        params_text, after = _balanced(text, match.end() - 1)
        ret_match = RETURN_RE.match(text[after:])
        params: list[tuple[str, str]] = []
        for param in _split_params(params_text):
            if ":" not in param:
                message = f"unparsable parameter in {name}: {param}"
                raise ValueError(message)
            param_name, param_type = param.split(":", 1)
            params.append((param_name.strip(), " ".join(param_type.split())))
        functions.append(
            RustFn(
                name=name,
                params=tuple(params),
                ret=ret_match.group("ret") if ret_match else None,
            )
        )
    return functions


def pair_functions(pair: TargetPair, functions: list[RustFn]) -> list[RustFn]:
    if pair.exports:
        by_name = {fn.name: fn for fn in functions}
        missing = [name for name in pair.exports if name not in by_name]
        if missing:
            message = f"{pair.source.name} has no export named {', '.join(missing)}"
            raise ValueError(message)
        return [by_name[name] for name in pair.exports]
    return [fn for fn in functions if fn.name.startswith(pair.prefix)]


def present_pairs(pairs: tuple[TargetPair, ...] = PAIRS) -> tuple[TargetPair, ...]:
    return tuple(pair for pair in pairs if pair.source.exists())


def cs_type(rust_type: str, override: str | None = None) -> str:
    if override is not None:
        return override
    normalized = " ".join(rust_type.split())
    if normalized.startswith(FUNCTION_POINTER_PREFIX):
        return "IntPtr"
    mapped = CS_TYPES.get(normalized)
    if mapped is None:
        message = f"unsupported Rust type: {normalized}"
        raise ValueError(message)
    return mapped


def managed_param_name(rust_name: str) -> str:
    head, *rest = rust_name.split("_")
    return head + "".join(part[:1].upper() + part[1:] for part in rest)


def render_import(fn: RustFn, meta: ExportMeta, pair: TargetPair) -> str:
    indent = pair.indent
    accessibility = meta.accessibility or pair.accessibility
    ret = (
        "void"
        if fn.ret is None
        else cs_type(fn.ret, meta.types.get("return") or pair.types.get("return"))
    )
    params = [
        (
            pair.params.get(rust_name)
            or meta.params.get(rust_name)
            or managed_param_name(rust_name),
            cs_type(rust_type, meta.types.get(rust_name) or pair.types.get(rust_name)),
        )
        for rust_name, rust_type in fn.params
    ]
    attribute = f"{indent}[DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl"
    if meta.entry_point:
        attribute += f', EntryPoint = "{meta.entry_point}"'
    attribute += ")]"
    if meta.comment:
        attribute = f"{indent}// {meta.comment}\n{attribute}"
    name = meta.name or fn.name
    declaration = (
        f"{indent}{accessibility} static extern {ret} {name}("
        + ", ".join(f"{managed} {param}" for param, managed in params)
        + ");"
    )
    if len(declaration) <= pair.line_limit:
        return f"{attribute}\n{declaration}"
    body = ",\n".join(f"{indent}    {managed} {param}" for param, managed in params)
    return f"{attribute}\n{indent}{accessibility} static extern {ret} {name}(\n{body});"


def render_pair_block(pair: TargetPair, functions: list[RustFn] | None = None) -> str:
    if functions is None:
        functions = parse_description(pair.source)
    blocks = []
    for fn in pair_functions(pair, functions):
        meta = pair.metadata.get(fn.name, ExportMeta())
        if meta.skip is not None:
            continue
        blocks.append(render_import(fn, meta, pair))
    return "\n\n".join(blocks)


def rust_signature(fn: RustFn) -> str:
    params = ", ".join(f"{name}: {rust_type}" for name, rust_type in fn.params)
    ret = "" if fn.ret is None else f" -> {fn.ret}"
    return f"{fn.name}({params}){ret}"


def generated_exports(pairs: tuple[TargetPair, ...] = PAIRS) -> set[str]:
    names: set[str] = set()
    for pair in present_pairs(pairs):
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is None:
                names.add(fn.name)
    return names


def skip_inventory(pairs: tuple[TargetPair, ...] = PAIRS) -> list[SkippedExport]:
    entries: list[SkippedExport] = []
    for pair in present_pairs(pairs):
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is None:
                continue
            entries.append(SkippedExport(fn.name, rust_signature(fn), meta.skip))
    return entries


def replace_generated_region(
    text: str,
    block: str,
    begin: str = BEGIN_MARKER,
    end: str = END_MARKER,
) -> str:
    begin_index = text.find(begin)
    end_index = text.find(end)
    if begin_index < 0 or end_index < 0:
        message = "generated region markers are missing from the interop file"
        raise ValueError(message)
    head = text[: begin_index + len(begin)]
    return f"{head}\n{block}\n{text[end_index:]}"


def render_targets(pairs: tuple[TargetPair, ...] = PAIRS) -> dict[Path, str]:
    rendered: dict[Path, str] = {}
    for pair in present_pairs(pairs):
        current = rendered.get(pair.target)
        if current is None:
            current = pair.target.read_text(encoding="utf-8")
        block = render_pair_block(pair)
        rendered[pair.target] = replace_generated_region(
            current, block, pair.begin_marker, pair.end_marker
        )
    return rendered


def check_target(pair: TargetPair) -> int:
    if not pair.source.exists():
        return 0
    current = pair.target.read_text(encoding="utf-8")
    if (
        replace_generated_region(
            current, render_pair_block(pair), pair.begin_marker, pair.end_marker
        )
        == current
    ):
        return 0
    sys.stderr.write(
        f"emit_bindings: generated region is stale in {pair.target}; "
        "run python3 tools/emit_bindings.py\n"
    )
    return 1


def select_pairs(only: str | None, pairs: tuple[TargetPair, ...] = PAIRS) -> tuple[TargetPair, ...]:
    if only is None:
        return pairs
    selected = tuple(pair for pair in pairs if pair.target.name == only)
    if not selected:
        sys.stderr.write(f"emit_bindings: no generated target named {only}\n")
        return ()
    return selected


def main(argv: list[str]) -> int:
    args = argv[1:]
    only = None
    check = False
    index = 0
    while index < len(args):
        arg = args[index]
        if arg == "--check":
            check = True
        elif arg == "--only":
            index += 1
            if index >= len(args):
                sys.stderr.write(USAGE)
                return 2
            only = args[index]
        else:
            sys.stderr.write(USAGE)
            return 2
        index += 1
    pairs = select_pairs(only, ALL_PAIRS)
    if only is not None and not pairs:
        return 2
    if check:
        return max(check_target(pair) for pair in pairs)
    for target, text in render_targets(pairs).items():
        if text != target.read_text(encoding="utf-8"):
            target.write_text(text, encoding="utf-8")
            sys.stdout.write(f"emit_bindings: refreshed {target}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
