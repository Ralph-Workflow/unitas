from __future__ import annotations

import shutil
from pathlib import Path
from typing import TYPE_CHECKING
from unittest import mock

from tools import native_staging

if TYPE_CHECKING:
    from collections.abc import Callable

ACCEPTED_MAGICS = (
    b"\xfe\xed\xfa\xce",
    b"\xce\xfa\xed\xfe",
    b"\xfe\xed\xfa\xcf",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\xbe\xba\xfe\xca",
    b"\xca\xfe\xba\xbf",
    b"\xbf\xba\xfe\xca",
)
FAT64_MAGIC = b"\xca\xfe\xba\xbf"
INVALID_MAGIC = b"\x00\x01\x02\x03"
TRUNCATED_MAGIC = b"\xcf\xfa"
INSTALLED_BYTES = b"installed-library-bytes"
_COPIES_FOR_ONE_RETRY = 2
_SLEEPS_FOR_TWO_RETRIES = 2


def _library(tmp_path: Path, payload: bytes) -> Path:
    source = tmp_path / "libunitas_runtime.dylib"
    source.write_bytes(payload)
    return source


def _snapshot(tmp_path: Path) -> Path:
    return tmp_path / "native" / "libunitas_runtime.dylib"


def _staging_error(action: Callable[[], object]) -> str:
    try:
        action()
    except native_staging.StagingError as error:
        return str(error)
    message = "the staging did not raise a staging error"
    raise AssertionError(message)


def test_every_accepted_mach_o_magic_is_staged(tmp_path: Path) -> None:
    for magic in ACCEPTED_MAGICS:
        payload = magic + b"\x00" * 32
        source = _library(tmp_path, payload)
        snapshot = _snapshot(tmp_path)
        staged = native_staging.stage_native_library(source, snapshot)
        assert staged == snapshot, magic.hex()
        assert snapshot.read_bytes() == payload, magic.hex()


def test_a_fat64_universal_image_is_staged(tmp_path: Path) -> None:
    payload = FAT64_MAGIC + b"\x00" * 32
    source = _library(tmp_path, payload)
    snapshot = _snapshot(tmp_path)
    staged = native_staging.stage_native_library(source, snapshot)
    assert staged == snapshot
    assert snapshot.read_bytes() == payload


def test_an_invalid_magic_is_a_staging_error(tmp_path: Path) -> None:
    source = _library(tmp_path, INVALID_MAGIC + b"\x00" * 32)
    snapshot = _snapshot(tmp_path)
    message = _staging_error(
        lambda: native_staging.stage_native_library(source, snapshot, retry_delay_seconds=0.0)
    )
    assert "staging-error" in message
    assert not snapshot.exists()


def test_a_truncated_magic_is_a_staging_error(tmp_path: Path) -> None:
    source = _library(tmp_path, TRUNCATED_MAGIC)
    snapshot = _snapshot(tmp_path)
    message = _staging_error(
        lambda: native_staging.stage_native_library(source, snapshot, retry_delay_seconds=0.0)
    )
    assert "staging-error" in message
    assert not snapshot.exists()


def test_a_missing_source_is_a_staging_error(tmp_path: Path) -> None:
    snapshot = _snapshot(tmp_path)
    message = _staging_error(
        lambda: native_staging.stage_native_library(tmp_path / "absent.dylib", snapshot)
    )
    assert "staging-error" in message
    assert not snapshot.exists()


def test_a_corrupt_source_is_retried_until_it_stages_cleanly(tmp_path: Path) -> None:
    clean = ACCEPTED_MAGICS[0] + b"\x00" * 32
    source = _library(tmp_path, INVALID_MAGIC + b"\x00" * 32)
    snapshot = _snapshot(tmp_path)

    def repair(_seconds: float) -> None:
        source.write_bytes(clean)

    with mock.patch("time.sleep", side_effect=repair) as slept:
        staged = native_staging.stage_native_library(source, snapshot)
    assert staged == snapshot
    assert snapshot.read_bytes() == clean
    assert slept.call_count == 1


def test_a_source_rewritten_during_the_copy_is_retried(tmp_path: Path) -> None:
    source = _library(tmp_path, ACCEPTED_MAGICS[0] + b"\x00" * 32)
    snapshot = _snapshot(tmp_path)
    rewritten = ACCEPTED_MAGICS[0] + b"\x01" * 64
    real_copy = shutil.copy2
    copies: list[Path] = []

    def rewriting_copy(
        src: str | Path, dst: str | Path, *, follow_symlinks: bool = True
    ) -> str | Path:
        result = real_copy(src, dst, follow_symlinks=follow_symlinks)
        copies.append(Path(dst))
        if len(copies) == 1:
            source.write_bytes(rewritten)
        return result

    with mock.patch("shutil.copy2", rewriting_copy):
        staged = native_staging.stage_native_library(source, snapshot, retry_delay_seconds=0.0)
    assert staged == snapshot
    assert snapshot.read_bytes() == rewritten
    assert len(copies) == _COPIES_FOR_ONE_RETRY


def test_a_truncated_copy_is_not_published(tmp_path: Path) -> None:
    clean = ACCEPTED_MAGICS[0] + b"\x00" * 32
    source = _library(tmp_path, clean)
    snapshot = _snapshot(tmp_path)
    snapshot.parent.mkdir(parents=True)
    snapshot.write_bytes(INSTALLED_BYTES)

    def truncating_copy(_src: str | Path, dst: str | Path, *, _follow_symlinks: bool = True) -> str:
        Path(dst).write_bytes(clean[:8])
        return ""

    with mock.patch("shutil.copy2", truncating_copy):
        message = _staging_error(
            lambda: native_staging.stage_native_library(source, snapshot, retry_delay_seconds=0.0)
        )
    assert "staging-error" in message
    assert "length" in message
    assert "changed while it was copied" in message
    assert snapshot.read_bytes() == INSTALLED_BYTES
    assert sorted(path.name for path in snapshot.parent.iterdir()) == ["libunitas_runtime.dylib"]


def test_a_vanished_source_is_absorbed_by_the_retry(tmp_path: Path) -> None:
    clean = ACCEPTED_MAGICS[0] + b"\x00" * 32
    source = _library(tmp_path, clean)
    snapshot = _snapshot(tmp_path)
    real_copy = shutil.copy2
    copies: list[Path] = []

    def vanishing_copy(
        src: str | Path, dst: str | Path, *, follow_symlinks: bool = True
    ) -> str | Path:
        copies.append(Path(dst))
        if len(copies) == 1:
            Path(src).unlink()
        return real_copy(src, dst, follow_symlinks=follow_symlinks)

    def restore(_seconds: float) -> None:
        source.write_bytes(clean)

    with (
        mock.patch("shutil.copy2", vanishing_copy),
        mock.patch("time.sleep", side_effect=restore) as slept,
    ):
        staged = native_staging.stage_native_library(source, snapshot, retry_delay_seconds=0.0)
    assert staged == snapshot
    assert snapshot.read_bytes() == clean
    assert slept.call_count == 1


def test_a_vanished_source_fails_after_the_bounded_attempts(tmp_path: Path) -> None:
    source = _library(tmp_path, ACCEPTED_MAGICS[0] + b"\x00" * 32)
    snapshot = _snapshot(tmp_path)
    real_copy = shutil.copy2

    def vanishing_copy(
        src: str | Path, dst: str | Path, *, follow_symlinks: bool = True
    ) -> str | Path:
        Path(src).unlink()
        return real_copy(src, dst, follow_symlinks=follow_symlinks)

    with mock.patch("shutil.copy2", vanishing_copy), mock.patch("time.sleep") as slept:
        message = _staging_error(
            lambda: native_staging.stage_native_library(source, snapshot, attempts=3)
        )
    assert "staging-error" in message
    assert slept.call_count == _SLEEPS_FOR_TWO_RETRIES
    assert not snapshot.exists()


def test_the_retry_budget_is_bounded(tmp_path: Path) -> None:
    source = _library(tmp_path, INVALID_MAGIC + b"\x00" * 32)
    snapshot = _snapshot(tmp_path)
    with mock.patch("time.sleep") as slept:
        message = _staging_error(
            lambda: native_staging.stage_native_library(source, snapshot, attempts=3)
        )
    assert "staging-error" in message
    assert slept.call_count == _SLEEPS_FOR_TWO_RETRIES
