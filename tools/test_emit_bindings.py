from __future__ import annotations

import json
from dataclasses import replace
from typing import TYPE_CHECKING

from tools import emit_bindings
from tools.emit_bindings import (
    ABI_CORE_PAIR,
    ABI_JOBS_APP_PAIR,
    ABI_SCENE_PAIR,
    ALL_PAIRS,
    AUDIO_ANALYSIS_PAIR,
    BEGIN_MARKER,
    END_MARKER,
    JOBS_PAIR,
    JOBS_SOURCE,
    JOBS_TARGET,
    LOCALIZATION_PAIR,
    PAIRS,
    REPO_ROOT,
    TRAILS_PAIR,
    UI_EVENTS_PAIR,
    UI_TOOLKIT_PAIR,
    ExportMeta,
    TargetPair,
    check_target,
    cs_type,
    generated_exports,
    pair_functions,
    parse_description,
    present_pairs,
    render_import,
    render_pair_block,
    render_targets,
    select_pairs,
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

CAPTURED_DECLARATIONS: dict[str, str] = {
    **json.loads((REPO_ROOT / "tools" / "emit_bindings_captured.json").read_text(encoding="utf-8")),
    "unitas_runtime_localization_load_bundle": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern int unitas_runtime_localization_load_bundle(\n"
        "            ulong handle,\n"
        "            ulong blobPtr,\n"
        "            ulong blobLen);"
    ),
    "unitas_runtime_localization_set_locale": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern int unitas_runtime_localization_set_locale(\n"
        "            ulong handle,\n"
        "            ulong blobPtr,\n"
        "            ulong blobLen);"
    ),
    "unitas_runtime_localization_get_locale": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern long unitas_runtime_localization_get_locale(ulong handle);"
    ),
    "unitas_runtime_localization_get_localized_string": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern long unitas_runtime_localization_get_localized_string(\n"
        "            ulong handle,\n"
        "            ulong blobPtr,\n"
        "            ulong blobLen);"
    ),
    "unitas_runtime_localization_format_string": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern long unitas_runtime_localization_format_string(\n"
        "            ulong handle,\n"
        "            ulong blobPtr,\n"
        "            ulong blobLen);"
    ),
    "unitas_runtime_audio_analysis_output": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern int unitas_runtime_audio_analysis_output(\n"
        "            uint channel,\n"
        "            ulong outSamples,\n"
        "            uint count);"
    ),
    "unitas_runtime_audio_analysis_spectrum": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern int unitas_runtime_audio_analysis_spectrum(\n"
        "            ulong samples,\n"
        "            uint sampleCount,\n"
        "            ulong outBins,\n"
        "            uint binCount);"
    ),
    "unitas_runtime_audio_analysis_config_version": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern ulong unitas_runtime_audio_analysis_config_version();"
    ),
    "unitas_runtime_audio_analysis_spectrum_bins": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern uint unitas_runtime_audio_analysis_spectrum_bins();"
    ),
    "unitas_runtime_ui_events_poll": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern int unitas_runtime_ui_events_poll(\n"
        "            ulong handle,\n"
        "            ulong eventsPtr,\n"
        "            ulong capacity);"
    ),
    "unitas_runtime_object_create_mesh_body": (
        "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
        "        public static extern int unitas_runtime_object_create_mesh_body("
        "ulong handle, ulong entity, ulong mesh, uint convex, uint isTrigger);"
    ),
}

UI_TOOLKIT_SIGNATURES = (
    "unitas_runtime_uitk_document_create(handle: u64, entity_id: u64, sorting_order: i32) -> u64",
    "unitas_runtime_uitk_document_root(handle: u64, doc_id: u64) -> u64",
    "unitas_runtime_uitk_document_load_cooked_uxml(handle: u64, doc_id: u64, ptr: u64, "
    "len: u64) -> i32",
    "unitas_runtime_uitk_document_add_cooked_uss(handle: u64, doc_id: u64, ptr: u64, "
    "len: u64) -> i32",
    "unitas_runtime_uitk_element_create(handle: u64, doc_id: u64, parent_id: u64, "
    "kind: u32, name_ptr: u64, name_len: u64) -> u64",
    "unitas_runtime_uitk_element_query(handle: u64, root_id: u64, name_offset: u64, "
    "name_len: u64, class_offset: u64, class_len: u64, kind_filter: u32) -> u64",
    "unitas_runtime_uitk_element_set_text(handle: u64, elem_id: u64, ptr: u64, len: u64) -> i32",
    "unitas_runtime_uitk_element_get_text(handle: u64, elem_id: u64) -> i32",
    "unitas_runtime_uitk_element_set_style_f32(handle: u64, elem_id: u64, prop_id: u32, "
    "value: f32) -> i32",
    "unitas_runtime_uitk_element_set_style_color(handle: u64, elem_id: u64, prop_id: u32, "
    "r: f32, g: f32, b: f32, a: f32) -> i32",
    "unitas_runtime_uitk_element_add_class(handle: u64, elem_id: u64, ptr: u64, len: u64) -> i32",
    "unitas_runtime_uitk_element_layout_rect(handle: u64, elem_id: u64, out_ptr: u64) -> i32",
    "unitas_runtime_uitk_dispatch_click(handle: u64, x: f32, y: f32, out_ptr: u64, "
    "max_ids: u32) -> i32",
)

UI_TOOLKIT_DECLARATIONS = (
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern ulong unitas_runtime_uitk_document_create("
    "ulong runtime, ulong entityId, int sortingOrder);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern ulong unitas_runtime_uitk_document_root("
    "ulong runtime, ulong docId);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_document_load_cooked_uxml("
    "ulong runtime, ulong docId, ulong ptr, ulong len);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_document_add_cooked_uss("
    "ulong runtime, ulong docId, ulong ptr, ulong len);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern ulong unitas_runtime_uitk_element_create("
    "ulong runtime, ulong docId, ulong parentId, uint kind, ulong namePtr, ulong nameLen);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern ulong unitas_runtime_uitk_element_query(\n"
    "            ulong runtime,\n"
    "            ulong rootId,\n"
    "            ulong nameOffset,\n"
    "            ulong nameLen,\n"
    "            ulong classOffset,\n"
    "            ulong classLen,\n"
    "            uint kindFilter);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_element_set_text("
    "ulong runtime, ulong elemId, ulong ptr, ulong len);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_element_get_text("
    "ulong runtime, ulong elemId);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_element_set_style_f32("
    "ulong runtime, ulong elemId, uint propId, float value);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_element_set_style_color("
    "ulong runtime, ulong elemId, uint propId, float r, float g, float b, float a);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_element_add_class("
    "ulong runtime, ulong elemId, ulong ptr, ulong len);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_element_layout_rect("
    "ulong runtime, ulong elemId, ulong outPtr);",
    "        [DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]\n"
    "        public static extern int unitas_runtime_uitk_dispatch_click("
    "ulong runtime, float x, float y, ulong outPtr, uint maxIds);",
)

NEW_WRAPPER = """        public static ulong unitas_runtime_new()
        {
            ulong handle = unitas_runtime_new_native();
            TimeScaleHostImpl.Attach(handle);
            QualityHostInstance.Attach(handle);
            UnityEngine.Time.PushTimeScaleToHost();
            return handle;
        }"""


def region_body(text: str, begin: str, end: str) -> str:
    start = text.index(begin) + len(begin)
    return text[start : text.index(end)]


def _write_skeleton(path: Path, begin: str = BEGIN_MARKER, end: str = END_MARKER) -> None:
    path.write_text(
        "using System;\n"
        "using System.Runtime.InteropServices;\n"
        "\n"
        "namespace Unitas.Bridge\n"
        "{\n"
        "    public static partial class RuntimeInterop\n"
        "    {\n"
        f"{begin}\n"
        f"{end}\n"
        "    }\n"
        "}\n",
        encoding="utf-8",
    )


def _second_pair(tmp_path: Path) -> TargetPair:
    description = tmp_path / "abi_second.rs"
    description.write_text(
        'pub extern "C" fn unitas_runtime_second_probe(value: u32) -> u32 {\n    value\n}\n',
        encoding="utf-8",
    )
    target = tmp_path / "RuntimeInteropSecond.cs"
    _write_skeleton(target)
    return TargetPair(source=description, target=target, prefix="unitas_runtime_second_")


def _ui_toolkit_source(path: Path) -> Path:
    exports: list[str] = []
    for signature in UI_TOOLKIT_SIGNATURES:
        name, rest = signature.split("(", 1)
        params, ret = rest.rsplit(") -> ", 1)
        body = "".join(f"    {param},\n" for param in params.split(", "))
        exports.append(f'pub extern "C" fn {name}(\n{body}) -> {ret} {{\n    0\n}}\n')
    path.write_text("ffi_export! {\n" + "".join(exports) + "}\n", encoding="utf-8")
    return path


def _ui_toolkit_pair(tmp_path: Path) -> TargetPair:
    source = _ui_toolkit_source(tmp_path / "abi_ui_toolkit.rs")
    target = tmp_path / "RuntimeInterop.UiToolkit.cs"
    _write_skeleton(target, UI_TOOLKIT_PAIR.begin_marker, UI_TOOLKIT_PAIR.end_marker)
    return replace(UI_TOOLKIT_PAIR, source=source, target=target)


def _declared_pairs() -> list[TargetPair]:
    return [value for value in vars(emit_bindings).values() if isinstance(value, TargetPair)]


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


def test_check_mode_reports_no_drift_across_the_full_generated_pair_set() -> None:
    assert emit_bindings.main(["emit_bindings.py", "--check"]) == 0


def test_every_declared_pair_is_covered_by_the_check_mode_oracle() -> None:
    declared = _declared_pairs()
    assert declared
    for pair in declared:
        assert any(pair is covered for covered in ALL_PAIRS)


def test_check_mode_detects_a_stale_extended_generated_region(tmp_path: Path) -> None:
    stale = tmp_path / TRAILS_PAIR.target.name
    text = TRAILS_PAIR.target.read_text(encoding="utf-8")
    stale.write_text(text.replace("ulong entity", "uint entity"), encoding="utf-8")
    assert check_target(replace(TRAILS_PAIR, target=stale)) == 1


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
    for pair in present_pairs(PAIRS):
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is not None:
                continue
            assert render_import(fn, meta, pair) == CAPTURED_DECLARATIONS[fn.name]


def test_the_captured_declarations_cover_every_generated_export() -> None:
    assert set(CAPTURED_DECLARATIONS) == generated_exports()


def test_the_captured_declarations_sit_in_the_generated_regions() -> None:
    for pair in present_pairs(PAIRS):
        block = render_pair_block(pair)
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is not None:
                continue
            assert render_import(fn, meta, pair) in block


def test_new_is_generated_as_a_private_aliased_import_with_a_hand_written_wrapper() -> None:
    block = render_pair_block(ABI_CORE_PAIR)
    assert (
        "[DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl, "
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
        for pair in present_pairs(PAIRS)
        for fn in pair_functions(pair, parse_description(pair.source))
    }
    inventory = {entry.name for entry in skip_inventory()}
    assert inventory == covered - generated_exports()
    assert "unitas_runtime_set_script_callback" in inventory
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
    for pair in present_pairs(PAIRS):
        text = pair.target.read_text(encoding="utf-8")
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is not None:
                continue
            assert text.count(render_import(fn, meta, pair)) == 1


def test_every_covered_source_export_is_generated_or_skipped() -> None:
    generated = generated_exports()
    inventory = {entry.name for entry in skip_inventory()}
    for pair in present_pairs(PAIRS):
        names = {fn.name for fn in parse_description(pair.source)}
        assert names <= generated | inventory, pair.source.name


def test_jobs_pair_is_the_first_table_row() -> None:
    assert PAIRS[0] is JOBS_PAIR
    assert JOBS_PAIR.prefix == "unitas_runtime_jobs_"
    assert JOBS_PAIR.target.name == "RuntimeInteropJobs.cs"


def test_the_pair_table_covers_the_new_native_api_families() -> None:
    rows = {(pair.source.name, pair.target.name, pair.prefix) for pair in PAIRS}
    assert (
        "abi_localization.rs",
        "RuntimeInterop.Localization.cs",
        "unitas_runtime_localization_",
    ) in rows
    assert (
        "abi_audio_analysis.rs",
        "RuntimeInterop.AudioAnalysis.cs",
        "unitas_runtime_audio_analysis_",
    ) in rows
    assert (
        "abi_ui_events.rs",
        "RuntimeInterop.UiEvents.cs",
        "unitas_runtime_ui_events_",
    ) in rows


def test_float_pointer_types_map_to_intptr() -> None:
    assert cs_type("*const f32") == "IntPtr"
    assert cs_type("*mut f32") == "IntPtr"


def test_new_family_targets_ship_generated_regions() -> None:
    for pair in (LOCALIZATION_PAIR, AUDIO_ANALYSIS_PAIR, UI_EVENTS_PAIR):
        text = pair.target.read_text(encoding="utf-8")
        begin = text.index(BEGIN_MARKER)
        end = text.index(END_MARKER)
        assert begin < end
        assert check_target(pair) == 0


def test_only_flag_selects_a_single_target_family() -> None:
    selected = select_pairs("RuntimeInterop.Localization.cs")
    assert [pair.target.name for pair in selected] == ["RuntimeInterop.Localization.cs"]
    assert select_pairs("RuntimeInteropAbsent.cs") == ()
    assert len(select_pairs(None)) == len(PAIRS)


def test_second_pair_generates_only_its_own_rows(tmp_path: Path) -> None:
    pair = _second_pair(tmp_path)
    text = render_targets((pair,))[pair.target]
    assert "public static extern uint unitas_runtime_second_probe(uint value);" in text
    assert "unitas_runtime_jobs_schedule" not in text
    pair.target.write_text(text, encoding="utf-8")
    assert check_target(pair) == 0


def test_check_mode_detects_drift_in_a_second_pair(tmp_path: Path) -> None:
    pair = _second_pair(tmp_path)
    text = render_targets((pair,))[pair.target]
    pair.target.write_text(text.replace("uint value", "ushort value"), encoding="utf-8")
    assert check_target(pair) == 1


def test_missing_description_file_is_skipped(tmp_path: Path) -> None:
    target = tmp_path / "RuntimeInteropAbsent.cs"
    pair = TargetPair(
        source=tmp_path / "abi_absent.rs",
        target=target,
        prefix="unitas_runtime_absent_",
    )
    assert check_target(pair) == 0
    assert render_targets((pair,)) == {}
    assert not target.exists()


def test_the_ui_toolkit_pair_is_registered_in_the_generator_table() -> None:
    rows = {(pair.source.name, pair.target.name, pair.prefix) for pair in ALL_PAIRS}
    assert (
        "abi_ui_toolkit.rs",
        "RuntimeInterop.UiToolkit.cs",
        "unitas_runtime_uitk_",
    ) in rows


def test_the_ui_toolkit_pair_renders_the_managed_abi_contract(tmp_path: Path) -> None:
    pair = _ui_toolkit_pair(tmp_path)
    assert render_pair_block(pair) == "\n\n".join(UI_TOOLKIT_DECLARATIONS)


def test_the_ui_toolkit_pair_fills_its_labelled_generated_region(tmp_path: Path) -> None:
    pair = _ui_toolkit_pair(tmp_path)
    text = render_targets((pair,))[pair.target]
    assert text.count(pair.begin_marker) == 1
    assert text.count(pair.end_marker) == 1
    pair.target.write_text(text, encoding="utf-8")
    assert check_target(pair) == 0
