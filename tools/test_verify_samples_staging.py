from __future__ import annotations

from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_samples

if TYPE_CHECKING:
    from pathlib import Path

_MACHO_64 = b"\xcf\xfa\xed\xfe" + b"\x00" * 32
_NOT_MACHO = b"\x00\x01\x02\x03" + b"\x00" * 32


def _library(tmp_path: Path, payload: bytes) -> Path:
    source = tmp_path / "libunitas_runtime.dylib"
    source.write_bytes(payload)
    return source


def _snapshot(tmp_path: Path) -> Path:
    return tmp_path / "samples-lane" / "native" / "libunitas_runtime.dylib"


def test_the_lane_env_points_at_the_snapshot_and_not_at_the_cargo_output(
    tmp_path: Path,
) -> None:
    source = _library(tmp_path, _MACHO_64)
    snapshot = _snapshot(tmp_path)
    env: dict[str, str] = {}
    with (
        mock.patch.object(verify_samples, "RUNTIME_LIBRARY_SOURCE", source),
        mock.patch.object(verify_samples, "RUNTIME_LIBRARY", snapshot),
    ):
        staged = verify_samples.stage_runtime_library(env)
    assert staged is True
    assert env["UNITAS_RUNTIME_LIBRARY"] == str(snapshot)
    assert env["UNITAS_RUNTIME_LIBRARY"] != str(source)


def test_the_snapshot_holds_the_same_bytes_as_the_source(tmp_path: Path) -> None:
    source = _library(tmp_path, _MACHO_64)
    snapshot = _snapshot(tmp_path)
    env: dict[str, str] = {}
    with (
        mock.patch.object(verify_samples, "RUNTIME_LIBRARY_SOURCE", source),
        mock.patch.object(verify_samples, "RUNTIME_LIBRARY", snapshot),
    ):
        verify_samples.stage_runtime_library(env)
    assert snapshot.read_bytes() == source.read_bytes()


def test_a_corrupt_source_leaves_the_lane_env_unpointed(tmp_path: Path) -> None:
    source = _library(tmp_path, _NOT_MACHO)
    snapshot = _snapshot(tmp_path)
    env: dict[str, str] = {}
    with (
        mock.patch.object(verify_samples, "RUNTIME_LIBRARY_SOURCE", source),
        mock.patch.object(verify_samples, "RUNTIME_LIBRARY", snapshot),
        mock.patch("time.sleep"),
    ):
        staged = verify_samples.stage_runtime_library(env)
    assert staged is False
    assert "UNITAS_RUNTIME_LIBRARY" not in env
    assert not snapshot.exists()
