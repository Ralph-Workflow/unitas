from __future__ import annotations

from pathlib import Path
from unittest import mock

from tools import verify


def test_install_native_library_installs_the_source_bytes(tmp_path: Path) -> None:
    source = tmp_path / "libunitas_runtime.dylib"
    source.write_bytes(b"complete-library-bytes")
    destination = tmp_path / "gate-native" / "libunitas_runtime.dylib"
    verify.install_native_library(source, destination)
    assert destination.read_bytes() == b"complete-library-bytes"
    assert sorted(path.name for path in destination.parent.iterdir()) == ["libunitas_runtime.dylib"]


def test_install_native_library_keeps_the_installed_library_when_the_copy_is_torn(
    tmp_path: Path,
) -> None:
    source = tmp_path / "libunitas_runtime.dylib"
    source.write_bytes(b"complete-library-bytes")
    destination = tmp_path / "gate-native" / "libunitas_runtime.dylib"
    destination.parent.mkdir(parents=True)
    destination.write_bytes(b"installed-library-bytes")

    def torn_copy(_src: str | Path, dst: str | Path, *, _follow_symlinks: bool = True) -> str:
        Path(dst).write_bytes(b"half")
        return ""

    failure = ""
    with mock.patch("shutil.copy2", torn_copy):
        try:
            verify.install_native_library(source, destination)
        except OSError as error:
            failure = str(error)
    assert "changed while it was copied" in failure
    assert destination.read_bytes() == b"installed-library-bytes"
    assert sorted(path.name for path in destination.parent.iterdir()) == ["libunitas_runtime.dylib"]
