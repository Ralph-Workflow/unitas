from __future__ import annotations

from dataclasses import replace
from typing import TYPE_CHECKING

from tools.emit_bindings import (
    ABI_APP_PAIR,
    ABI_CORE_PAIR,
    ABI_JOBS_APP_PAIR,
    ABI_OBJECTS_PAIR,
    ABI_SCENE_PAIR,
    ABI_SOURCE,
    BEGIN_MARKER,
    END_MARKER,
    JOBS_PAIR,
    JOBS_SOURCE,
    JOBS_TARGET,
    PAIRS,
    ExportMeta,
    check_target,
    cs_type,
    generated_exports,
    pair_functions,
    parse_description,
    render_import,
    render_pair_block,
    render_targets,
    skip_inventory,
)
from tools.runtime_abi_widths import collect_mismatches, parse_csharp_sources, parse_rust_sources

if TYPE_CHECKING:
    from pathlib import Path

JOBS_EXPORTS = (
    "unitas_runtime_jobs_schedule_parallel",
    "unitas_runtime_jobs_schedule",
    "unitas_runtime_jobs_complete",
    "unitas_runtime_jobs_is_complete",
)

DECLARED_RETURNS = {
    "unitas_runtime_jobs_schedule_parallel": "ulong",
    "unitas_runtime_jobs_schedule": "ulong",
    "unitas_runtime_jobs_complete": "void",
    "unitas_runtime_jobs_is_complete": "byte",
}

# The declaration set captured from the hand-written interop partials before the
# migration. Every generated declaration must reproduce its entry byte for byte.
CAPTURED_DECLARATIONS = {
    "unitas_runtime_jobs_schedule_parallel": (
        "        // BEGIN GENERATED: tools/emit_bindings.py"
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern ulong unitas_runtime_jobs_schedule_parallel("
        "            IntPtr cb,"
        "            IntPtr ctx,"
        "            long length,"
        "            long batch,"
        "            ulong dependency);"
    ),
    "unitas_runtime_jobs_schedule": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern ulong unitas_runtime_jobs_schedule("
        "            IntPtr cb,"
        "            IntPtr ctx,"
        "            ulong dependency);"
    ),
    "unitas_runtime_jobs_complete": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern void unitas_runtime_jobs_complete(ulong handle);"
    ),
    "unitas_runtime_jobs_is_complete": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern byte unitas_runtime_jobs_is_complete(ulong handle);"
    ),
    "unitas_runtime_new": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = \"unitas_runtime_new\")]"
        "        private static extern ulong unitas_runtime_new_native();"
    ),
    "unitas_runtime_path_buffer": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern IntPtr unitas_runtime_path_buffer(ulong runtime, ulong capacity);"
    ),
    "unitas_runtime_load_cooked_scene_file": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_load_cooked_scene_file(ulong runtime, IntPtr address, ulong length);"
    ),
    "unitas_runtime_load_cooked_scene_bytes": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_load_cooked_scene_bytes(ulong runtime, IntPtr address, ulong length);"
    ),
    "unitas_runtime_load_scene_bytes": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_load_scene_bytes(ulong runtime, IntPtr address, ulong length);"
    ),
    "unitas_runtime_load_cooked_scene_bytes_mode": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_load_cooked_scene_bytes_mode(ulong runtime, IntPtr address, ulong length, uint mode);"
    ),
    "unitas_runtime_root_count": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_root_count(ulong runtime);"
    ),
    "unitas_runtime_tick": (
        "        // deltaSeconds is the unscaled wall delta; the runtime applies its own time scale."
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_tick(ulong runtime, double deltaSeconds);"
    ),
    "unitas_runtime_destroy": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, EntryPoint = \"unitas_runtime_destroy\")]"
        "        private static extern int unitas_runtime_destroy_native(ulong runtime);"
    ),
    "unitas_runtime_error_message": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern IntPtr unitas_runtime_error_message(ulong runtime);"
    ),
    "unitas_runtime_fixed_timestep": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern double unitas_runtime_fixed_timestep(ulong runtime);"
    ),
    "unitas_runtime_set_time_scale": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_set_time_scale(ulong runtime, double timeScale);"
    ),
    "unitas_runtime_time_scale": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern double unitas_runtime_time_scale(ulong runtime);"
    ),
    "unitas_runtime_set_maximum_delta_time": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_set_maximum_delta_time(ulong runtime, double seconds);"
    ),
    "unitas_runtime_maximum_delta_time": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern double unitas_runtime_maximum_delta_time(ulong runtime);"
    ),
    "unitas_runtime_load_cooked_scene_file_mode": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_load_cooked_scene_file_mode(ulong runtime, IntPtr address, ulong length, uint mode);"
    ),
    "unitas_runtime_unload_scene": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_unload_scene(ulong runtime, IntPtr address, ulong length);"
    ),
    "unitas_runtime_scene_count": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_scene_count(ulong runtime);"
    ),
    "unitas_runtime_scene_name": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_scene_name(ulong runtime, uint index);"
    ),
    "unitas_runtime_set_active_scene": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_set_active_scene(ulong runtime, uint index);"
    ),
    "unitas_runtime_active_scene_index": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_active_scene_index(ulong runtime);"
    ),
    "unitas_runtime_dont_destroy_on_load": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_dont_destroy_on_load(ulong runtime, ulong entity);"
    ),
    "unitas_runtime_object_create": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern ulong unitas_runtime_object_create(ulong handle, ulong nameAddress, ulong nameLength);"
    ),
    "unitas_runtime_object_attach_script": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_object_attach_script(ulong handle, ulong entity, ulong guidHi, ulong guidLo);"
    ),
    "unitas_runtime_object_set_transform": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_object_set_transform("
        "            ulong handle,"
        "            ulong entity,"
        "            double positionX,"
        "            double positionY,"
        "            double positionZ,"
        "            double rotationX,"
        "            double rotationY,"
        "            double rotationZ,"
        "            double rotationW,"
        "            double scaleX,"
        "            double scaleY,"
        "            double scaleZ);"
    ),
    "unitas_runtime_object_set_parent": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_object_set_parent(ulong handle, ulong child, ulong parent);"
    ),
    "unitas_runtime_object_parent": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern ulong unitas_runtime_object_parent(ulong handle, ulong entity);"
    ),
    "unitas_runtime_object_create_body": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_object_create_body("
        "            ulong handle,"
        "            ulong entity,"
        "            uint shape,"
        "            double radius,"
        "            double halfX,"
        "            double halfY,"
        "            double halfZ,"
        "            double height,"
        "            uint isTrigger);"
    ),
    "unitas_runtime_company_name": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_company_name(ulong runtime);"
    ),
    "unitas_runtime_product_name": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_product_name(ulong runtime);"
    ),
    "unitas_runtime_project_version": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_project_version(ulong runtime);"
    ),
    "unitas_runtime_script_index_build": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_script_index_build(ulong runtime, IntPtr address, ulong length);"
    ),
    "unitas_runtime_resources_scan": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
        "        public static extern int unitas_runtime_resources_scan(ulong runtime, IntPtr address, ulong length);"
    ),
}

NEW_WRAPPER = """        public static ulong unitas_runtime_new()
        {
            ulong handle = unitas_runtime_new_native();
            TimeScaleHostImpl.Attach(handle);
            UnityEngine.Time.PushTimeScaleToHost();
            return handle;
        }"""


def region_body(text: str, begin: str, end: str) -> str:
    start = text.index(begin) + len(begin)
    return text[start : text.index(end)]


def test_description_is_the_single_source_for_the_four_jobs_exports() -> None:
    names = [fn.name for fn in parse_description(JOBS_SOURCE, JOBS_PAIR.prefix)]
    assert names == list(JOBS_EXPORTS)


def test_generated_block_describes_the_exported_abi() -> None:
    block = render_pair_block(JOBS_PAIR)
    assert "public static extern ulong unitas_runtime_jobs_schedule_parallel(" in block
    assert "public static extern ulong unitas_runtime_jobs_schedule(" in block
    assert "public static extern void unitas_runtime_jobs_complete(ulong handle);" in block
    assert "public static extern byte unitas_runtime_jobs_is_complete(ulong handle);" in block


def test_generated_block_excludes_out_of_slice_exports() -> None:
    block = render_pair_block(JOBS_PAIR)
    assert "script_index_build" not in block
    assert "resources_scan" not in block


def test_generated_block_pairs_with_the_rust_exports_by_name() -> None:
    csharp = parse_csharp_sources([JOBS_TARGET])
    rust = parse_rust_sources([JOBS_SOURCE])
    assert set(JOBS_EXPORTS) <= csharp.keys() & rust.keys()
    assert collect_mismatches([JOBS_TARGET], [JOBS_SOURCE]) == []


def test_generated_block_keeps_the_declared_return_types() -> None:
    block = render_pair_block(JOBS_PAIR)
    for name, managed in DECLARED_RETURNS.items():
        assert f"extern {managed} {name}" in block


def test_checked_in_file_matches_the_generator_output() -> None:
    for target, text in render_targets().items():
        assert text == target.read_text(encoding="utf-8")


def test_check_mode_reports_no_drift() -> None:
    assert all(check_target(pair) == 0 for pair in PAIRS)


def test_check_mode_detects_a_stale_generated_region(tmp_path: Path) -> None:
    stale = tmp_path / "RuntimeInteropJobs.cs"
    text = JOBS_TARGET.read_text(encoding="utf-8")
    stale.write_text(text.replace("ulong dependency", "uint dependency"), encoding="utf-8")
    assert check_target(replace(JOBS_PAIR, target=stale)) == 1


def test_checked_in_file_has_no_hand_written_duplicate_imports() -> None:
    text = JOBS_TARGET.read_text(encoding="utf-8")
    assert text.count("[DllImport(") == len(JOBS_EXPORTS)
    for name in JOBS_EXPORTS:
        declared = text.count(f"extern {DECLARED_RETURNS[name]} {name}(")
        assert declared == 1


def test_unknown_rust_type_is_rejected() -> None:
    raised = ""
    try:
        cs_type("u128")
    except ValueError as caught:
        raised = str(caught)
    assert "unsupported Rust type" in raised


def test_every_generated_export_reproduces_its_captured_declaration() -> None:
    for pair in PAIRS:
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is not None:
                continue
            assert render_import(fn, meta, pair) == CAPTURED_DECLARATIONS[fn.name]


def test_the_captured_declarations_cover_every_generated_export() -> None:
    assert set(CAPTURED_DECLARATIONS) == generated_exports()


def test_the_captured_declarations_sit_in_the_generated_regions() -> None:
    for pair in PAIRS:
        block = render_pair_block(pair)
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is not None:
                continue
            assert render_import(fn, meta, pair) in block


def test_new_is_generated_as_a_private_aliased_import_with_a_hand_written_wrapper() -> None:
    block = render_pair_block(ABI_CORE_PAIR)
    assert (
        '[DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, '
        'EntryPoint = "unitas_runtime_new")]' in block
    )
    assert "private static extern ulong unitas_runtime_new_native();" in block
    text = ABI_CORE_PAIR.target.read_text(encoding="utf-8")
    region = region_body(text, ABI_CORE_PAIR.begin_marker, ABI_CORE_PAIR.end_marker)
    assert NEW_WRAPPER not in region
    assert NEW_WRAPPER in text


def test_path_buffer_returns_a_native_pointer() -> None:
    block = render_pair_block(ABI_CORE_PAIR)
    assert (
        "public static extern IntPtr unitas_runtime_path_buffer(ulong runtime, ulong capacity);"
        in block
    )


def test_the_usize_address_positions_map_to_int_ptr() -> None:
    for pair, name in (
        (ABI_CORE_PAIR, "unitas_runtime_load_scene_bytes"),
        (ABI_SCENE_PAIR, "unitas_runtime_unload_scene"),
        (ABI_JOBS_APP_PAIR, "unitas_runtime_script_index_build"),
    ):
        block = render_pair_block(pair)
        assert "IntPtr address" in block
        assert name in block


def test_skip_inventory_is_not_empty() -> None:
    assert skip_inventory()


def test_skip_inventory_names_every_remaining_export() -> None:
    covered = {
        fn.name
        for pair in PAIRS
        for fn in pair_functions(pair, parse_description(pair.source))
    }
    inventory = {entry.name for entry in skip_inventory()}
    assert inventory == covered - generated_exports()
    assert "unitas_runtime_set_callbacks" in inventory
    assert "unitas_runtime_set_script_batch_dispatch" in inventory


def test_skip_inventory_entries_carry_a_signature_and_a_reason() -> None:
    for entry in skip_inventory():
        assert entry.name in entry.signature
        assert entry.reason


def test_region_markers_balance() -> None:
    for pair in PAIRS:
        text = pair.target.read_text(encoding="utf-8")
        assert text.count(pair.begin_marker) == 1
        assert text.count(pair.end_marker) == 1
        assert text.count(BEGIN_MARKER) == text.count(END_MARKER)


def test_the_jobs_pair_renders_byte_identically() -> None:
    block = render_pair_block(JOBS_PAIR)
    text = JOBS_TARGET.read_text(encoding="utf-8")
    assert region_body(text, BEGIN_MARKER, END_MARKER).strip("\n") == block
    for name in JOBS_EXPORTS:
        assert CAPTURED_DECLARATIONS[name] in block


def test_the_migrated_files_keep_one_declaration_per_export() -> None:
    for pair in PAIRS:
        text = pair.target.read_text(encoding="utf-8")
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is not None:
                continue
            assert text.count(render_import(fn, meta, pair)) == 1


def test_the_abi_source_exports_are_all_accounted_for() -> None:
    names = {fn.name for fn in parse_description(ABI_SOURCE)}
    generated = generated_exports()
    inventory = {entry.name for entry in skip_inventory()}
    assert names <= generated | inventory
