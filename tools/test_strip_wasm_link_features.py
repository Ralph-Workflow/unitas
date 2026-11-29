from __future__ import annotations

import contextlib
import io
import os
import subprocess
from pathlib import Path
from typing import TYPE_CHECKING
from unittest import mock

from tools import strip_wasm_link_features

if TYPE_CHECKING:
    from collections.abc import Callable

PACK_NAME = "Microsoft.NET.Runtime.Emscripten.3.1.34.Sdk.osx-arm64"
NEW_SDK_VERSION = "8.0.34"
OLD_SDK_VERSION = "8.0.20"
RELATIVE_ARCHIVE = "obj/unitas_runtime.a"
MEMBER_NAMES = ("member1.o", "member2.o")
HINT_FEATURES = (b"bulk-memory-opt", b"call-indirect-overlong")
TARGET_FEATURES = b"target_features"

STUB_LLVM_AR = """#!/bin/sh
set -eu
printf '%s\\n' "$*" >> "$AR_STUB_LOG"
mode="$1"
shift
if [ "$mode" = "x" ]; then
  archive="$1"
  if [ ! -f "$archive" ]; then
    printf "llvm-ar: error: unable to load '%s'\\n" "$archive" >&2
    exit 1
  fi
  for member in $AR_STUB_MEMBERS; do
    cp "$AR_STUB_MEMBER_SOURCE" "$member"
  done
elif [ "$mode" = "rcs" ]; then
  archive="$1"
  if [ ! -f "$archive" ]; then
    printf "llvm-ar: error: unable to load '%s'\\n" "$archive" >&2
    exit 1
  fi
  shift
  : > "$archive"
  for member in "$@"; do
    printf '%s\\n' "$member" >> "$archive"
  done
else
  exit 64
fi
"""


def _leb(value: int) -> bytes:
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def _wasm_object_with_hints() -> bytes:
    entries = b"".join(b"+" + _leb(len(feature)) + feature for feature in HINT_FEATURES)
    content = _leb(len(HINT_FEATURES)) + entries
    payload = _leb(len(TARGET_FEATURES)) + TARGET_FEATURES + content
    return b"\x00asm\x01\x00\x00\x00" + b"\x00" + _leb(len(payload)) + payload


def _write_pack_llvm_ar(packs: Path, sdk_version: str) -> Path:
    ar = packs / PACK_NAME / sdk_version / "tools" / "bin" / "llvm-ar"
    ar.parent.mkdir(parents=True, exist_ok=True)
    ar.write_text("#!/bin/sh\nexit 0\n")
    ar.chmod(0o755)
    return ar


def _recording_llvm_ar(
    calls: list[list[str]],
) -> Callable[..., subprocess.CompletedProcess[bytes]]:
    def run(argv: list[str], **kwargs: object) -> subprocess.CompletedProcess[bytes]:
        calls.append(list(argv))
        work = Path(str(kwargs.get("cwd", ".")))
        archive = Path(argv[2])
        resolved = archive if archive.is_absolute() else work / archive
        if not resolved.is_file():
            raise subprocess.CalledProcessError(
                1, argv, stderr=f"llvm-ar: error: unable to load '{archive}'"
            )
        if argv[1] == "x":
            for name in MEMBER_NAMES:
                (work / name).write_bytes(_wasm_object_with_hints())
        else:
            resolved.write_text("".join(f"{name}\n" for name in argv[3:]))
        return subprocess.CompletedProcess(argv, 0, b"", b"")

    return run


def test_find_llvm_ar_prefers_the_newest_versioned_pack(tmp_path: Path) -> None:
    packs = tmp_path / "packs"
    expected = _write_pack_llvm_ar(packs, NEW_SDK_VERSION)
    _write_pack_llvm_ar(packs, OLD_SDK_VERSION)

    found = strip_wasm_link_features.find_llvm_ar(packs)

    assert Path(found) == expected


def test_find_llvm_ar_falls_back_to_path(tmp_path: Path) -> None:
    packs = tmp_path / "packs"
    packs.mkdir()
    on_path = tmp_path / "bin" / "llvm-ar"
    on_path.parent.mkdir()
    on_path.write_text("#!/bin/sh\nexit 0\n")
    on_path.chmod(0o755)

    with mock.patch.dict(os.environ, {"PATH": str(on_path.parent)}):
        found = strip_wasm_link_features.find_llvm_ar(packs)

    assert Path(found) == on_path


def test_strip_archive_resolves_a_relative_archive_path(tmp_path: Path) -> None:
    project = tmp_path / "proj"
    (project / "obj").mkdir(parents=True)
    archive = project / "obj" / "unitas_runtime.a"
    archive.write_bytes(b"original archive")
    calls: list[list[str]] = []

    with (
        contextlib.chdir(project),
        mock.patch.object(subprocess, "run", _recording_llvm_ar(calls)),
    ):
        touched = strip_wasm_link_features.strip_archive(Path(RELATIVE_ARCHIVE), "llvm-ar")

    assert touched == len(MEMBER_NAMES)
    extract_call, rewrite_call = calls
    assert extract_call[1] == "x"
    assert rewrite_call[1] == "rcs"
    extract_archive = Path(extract_call[2])
    rewrite_archive = Path(rewrite_call[2])
    assert extract_archive.is_absolute()
    assert rewrite_archive.is_absolute()
    assert extract_archive == archive.resolve()
    assert rewrite_archive == archive.resolve()
    assert archive.read_text() == "member1.o\nmember2.o\n"


def test_main_strips_a_relative_archive_and_reports_the_count(tmp_path: Path) -> None:
    home = tmp_path / "home"
    stub = home / ".dotnet" / "packs" / PACK_NAME / NEW_SDK_VERSION / "tools" / "bin" / "llvm-ar"
    stub.parent.mkdir(parents=True)
    stub.write_text(STUB_LLVM_AR)
    stub.chmod(0o755)
    member_source = tmp_path / "member.o"
    member_source.write_bytes(_wasm_object_with_hints())
    log = tmp_path / "llvm-ar.log"
    project = tmp_path / "proj"
    (project / "obj").mkdir(parents=True)
    archive = project / "obj" / "unitas_runtime.a"
    archive.write_bytes(b"original archive")
    stdout = io.StringIO()

    with (
        mock.patch.object(Path, "home", return_value=home),
        mock.patch.dict(
            os.environ,
            {
                "AR_STUB_LOG": str(log),
                "AR_STUB_MEMBER_SOURCE": str(member_source),
                "AR_STUB_MEMBERS": " ".join(MEMBER_NAMES),
            },
        ),
        contextlib.chdir(project),
        contextlib.redirect_stdout(stdout),
    ):
        exit_code = strip_wasm_link_features.main(["strip_wasm_link_features.py", RELATIVE_ARCHIVE])

    assert exit_code == 0
    assert stdout.getvalue() == (
        "strip_wasm_link_features: removed codegen-hint features "
        f"from {len(MEMBER_NAMES)} objects in {RELATIVE_ARCHIVE}\n"
    )
    extract_call, rewrite_call = log.read_text().splitlines()
    assert Path(extract_call.split()[1]) == archive.resolve()
    assert Path(rewrite_call.split()[1]) == archive.resolve()
    assert archive.read_text() == "member1.o\nmember2.o\n"
