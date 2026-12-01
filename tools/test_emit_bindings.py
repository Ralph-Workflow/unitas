from __future__ import annotations

from typing import TYPE_CHECKING

from tools.emit_bindings import (
    DESCRIPTION_PATH,
    TARGET_PATH,
    check_target,
    cs_type,
    parse_description,
    render_imports,
    render_target,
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


def test_description_is_the_single_source_for_the_four_jobs_exports() -> None:
    names = [fn.name for fn in parse_description(DESCRIPTION_PATH)]
    assert names == list(JOBS_EXPORTS)


def test_generated_block_describes_the_exported_abi() -> None:
    block = render_imports(parse_description(DESCRIPTION_PATH))
    assert "public static extern ulong unitas_runtime_jobs_schedule_parallel(" in block
    assert "public static extern ulong unitas_runtime_jobs_schedule(" in block
    assert "public static extern void unitas_runtime_jobs_complete(ulong handle);" in block
    assert "public static extern byte unitas_runtime_jobs_is_complete(ulong handle);" in block


def test_generated_block_excludes_out_of_slice_exports() -> None:
    block = render_imports(parse_description(DESCRIPTION_PATH))
    assert "script_index_build" not in block
    assert "resources_scan" not in block


def test_generated_block_pairs_with_the_rust_exports_by_name() -> None:
    csharp = parse_csharp_sources([TARGET_PATH])
    rust = parse_rust_sources([DESCRIPTION_PATH])
    assert set(JOBS_EXPORTS) <= csharp.keys() & rust.keys()
    assert collect_mismatches([TARGET_PATH], [DESCRIPTION_PATH]) == []


def test_generated_block_keeps_the_declared_return_types() -> None:
    block = render_imports(parse_description(DESCRIPTION_PATH))
    for name, managed in DECLARED_RETURNS.items():
        assert f"extern {managed} {name}" in block


def test_checked_in_file_matches_the_generator_output() -> None:
    assert render_target() == TARGET_PATH.read_text(encoding="utf-8")


def test_check_mode_reports_no_drift() -> None:
    assert check_target(DESCRIPTION_PATH, TARGET_PATH) == 0


def test_check_mode_detects_a_stale_generated_region(tmp_path: Path) -> None:
    stale = tmp_path / "RuntimeInteropJobs.cs"
    text = TARGET_PATH.read_text(encoding="utf-8")
    stale.write_text(text.replace("ulong dependency", "uint dependency"), encoding="utf-8")
    assert check_target(DESCRIPTION_PATH, stale) == 1


def test_checked_in_file_has_no_hand_written_duplicate_imports() -> None:
    text = TARGET_PATH.read_text(encoding="utf-8")
    assert text.count("[DllImport(") == len(JOBS_EXPORTS)
    for name in JOBS_EXPORTS:
        declared = text.count(f"extern {DECLARED_RETURNS[name]} {name}(")
        assert declared == 1


def test_unknown_rust_type_is_rejected() -> None:
    message: str | None = None
    try:
        cs_type("u128")
    except ValueError as error:
        message = str(error)
    assert message is not None
    assert "unsupported Rust type" in message
