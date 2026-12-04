from __future__ import annotations

import contextlib
import io
from pathlib import Path
from unittest import mock

from tools import verify

MACHO_MAGIC = b"\xcf\xfa\xed\xfe"
LIBRARY_NAME = "libunitas_runtime.dylib"
LIBRARY_BYTES = MACHO_MAGIC + b"runtime-library-payload"
TORN_LIBRARY_BYTES = b"\x00" * 8 + LIBRARY_BYTES[8:]
INSTALLED_BYTES = MACHO_MAGIC + b"previously-installed-payload"
NOT_A_MACHO_IMAGE = b"not-a-mach-o-image"


def _library(tmp_path: Path) -> Path:
    source = tmp_path / LIBRARY_NAME
    source.write_bytes(LIBRARY_BYTES)
    return source


def _destination(tmp_path: Path) -> Path:
    return tmp_path / "gate-native" / LIBRARY_NAME


def test_install_native_library_installs_the_source_bytes(tmp_path: Path) -> None:
    source = _library(tmp_path)
    destination = _destination(tmp_path)
    verify.install_native_library(source, destination)
    assert destination.read_bytes() == LIBRARY_BYTES
    assert sorted(path.name for path in destination.parent.iterdir()) == [LIBRARY_NAME]


def test_install_native_library_keeps_the_installed_library_when_the_copy_is_torn(
    tmp_path: Path,
) -> None:
    assert len(TORN_LIBRARY_BYTES) == len(LIBRARY_BYTES)
    source = _library(tmp_path)
    destination = _destination(tmp_path)
    destination.parent.mkdir(parents=True)
    destination.write_bytes(INSTALLED_BYTES)

    def torn_copy(_src: str | Path, dst: str | Path, *, _follow_symlinks: bool = True) -> str:
        Path(dst).write_bytes(TORN_LIBRARY_BYTES)
        return ""

    failure = ""
    with mock.patch("shutil.copy2", torn_copy), mock.patch("time.sleep"):
        try:
            verify.install_native_library(source, destination)
        except OSError as error:
            failure = str(error)
    assert "could not install" in failure
    assert destination.read_bytes() == INSTALLED_BYTES
    assert sorted(path.name for path in destination.parent.iterdir()) == [LIBRARY_NAME]


def test_run_install_native_installs_a_mach_o_library(tmp_path: Path) -> None:
    source = _library(tmp_path)
    destination = _destination(tmp_path)
    stderr = io.StringIO()
    with contextlib.redirect_stderr(stderr):
        code = verify.run_install_native(["verify.py", str(source), str(destination)])
    assert code == 0
    assert stderr.getvalue() == ""
    assert destination.read_bytes() == LIBRARY_BYTES


def test_run_install_native_reports_a_failure_for_a_source_that_is_not_a_mach_o_image(
    tmp_path: Path,
) -> None:
    source = tmp_path / LIBRARY_NAME
    source.write_bytes(NOT_A_MACHO_IMAGE)
    destination = _destination(tmp_path)
    stderr = io.StringIO()
    with mock.patch("time.sleep"), contextlib.redirect_stderr(stderr):
        code = verify.run_install_native(["verify.py", str(source), str(destination)])
    assert code == 1
    assert "install-native failed: " in stderr.getvalue()
    assert not destination.exists()
    assert list(destination.parent.iterdir()) == []
