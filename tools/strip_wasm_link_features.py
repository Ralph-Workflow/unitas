from __future__ import annotations

import shutil
import subprocess
import sys
import tempfile
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Callable

CODEGEN_HINT_FEATURES = (b"bulk-memory-opt", b"call-indirect-overlong")
ARGV_WITH_ARCHIVE = 2
USAGE_EXIT = 2


def find_llvm_ar(packs: Path | None = None) -> str:
    if packs is None:
        packs = Path.home() / ".dotnet" / "packs"
    candidates = sorted(
        [
            *packs.glob("Microsoft.NET.Runtime.Emscripten.*.Sdk.*/tools/bin/llvm-ar"),
            *packs.glob("Microsoft.NET.Runtime.Emscripten.*.Sdk.*/*/tools/bin/llvm-ar"),
        ],
        reverse=True,
    )
    for candidate in candidates:
        if candidate.is_file():
            return str(candidate)
    on_path = shutil.which("llvm-ar")
    if on_path is not None:
        return on_path
    sys.stderr.write(
        "strip_wasm_link_features: no llvm-ar found in the .NET emscripten packs or on PATH\n"
    )
    raise SystemExit(1)


def read_leb(data: bytes, pos: int) -> tuple[int, int]:
    result = 0
    shift = 0
    while True:
        byte = data[pos]
        pos += 1
        result |= (byte & 0x7F) << shift
        if not byte & 0x80:
            return result, pos
        shift += 7


def write_leb(value: int) -> bytes:
    out = bytearray()
    while True:
        byte = value & 0x7F
        value >>= 7
        if value:
            out.append(byte | 0x80)
        else:
            out.append(byte)
            return bytes(out)


def strip_object(obj_bytes: bytes) -> tuple[bytes, bool]:
    if obj_bytes[:4] != b"\0asm":
        return obj_bytes, False
    out = bytearray(obj_bytes[:8])
    pos = 8
    changed = False
    while pos < len(obj_bytes):
        section_id = obj_bytes[pos]
        pos += 1
        size, pos = read_leb(obj_bytes, pos)
        payload = obj_bytes[pos : pos + size]
        pos += size
        if section_id == 0:
            name_len, name_pos = read_leb(payload, 0)
            name = payload[name_pos : name_pos + name_len]
            if name == b"target_features":
                content = payload[name_pos + name_len :]
                count, cursor = read_leb(content, 0)
                entries = []
                for _ in range(count):
                    prefix = content[cursor : cursor + 1]
                    cursor += 1
                    field_len, cursor = read_leb(content, cursor)
                    field = content[cursor : cursor + field_len]
                    cursor += field_len
                    entries.append((prefix, field))
                kept = [entry for entry in entries if entry[1] not in CODEGEN_HINT_FEATURES]
                if len(kept) != len(entries):
                    changed = True
                    new_content = write_leb(len(kept))
                    for prefix, field in kept:
                        new_content += prefix + write_leb(len(field)) + field
                    new_payload = write_leb(len(name)) + name + new_content
                    out.append(section_id)
                    out += write_leb(len(new_payload))
                    out += new_payload
                    continue
        out.append(section_id)
        out += write_leb(size)
        out += payload
    return bytes(out), changed


def strip_archive(
    archive: Path,
    llvm_ar: str,
    run: Callable[..., subprocess.CompletedProcess[bytes]] = subprocess.run,
) -> int:
    archive = archive.resolve()
    with tempfile.TemporaryDirectory() as tmp:
        run([llvm_ar, "x", str(archive)], cwd=tmp, check=True)
        touched = 0
        for obj in Path(tmp).iterdir():
            new_data, changed = strip_object(obj.read_bytes())
            if changed:
                obj.write_bytes(new_data)
                touched += 1
        if touched:
            members = sorted(path.name for path in Path(tmp).iterdir())
            run([llvm_ar, "rcs", str(archive), *members], cwd=tmp, check=True)
        return touched


def main(
    argv: list[str],
    run: Callable[..., subprocess.CompletedProcess[bytes]] = subprocess.run,
) -> int:
    if len(argv) != ARGV_WITH_ARCHIVE:
        sys.stderr.write("usage: strip_wasm_link_features.py <staticlib.a>\n")
        return USAGE_EXIT
    archive = Path(argv[1])
    if not archive.is_file():
        sys.stderr.write(f"strip_wasm_link_features: no such archive: {archive}\n")
        return 1
    touched = strip_archive(archive, find_llvm_ar(), run)
    sys.stdout.write(
        f"strip_wasm_link_features: removed codegen-hint features "
        f"from {touched} objects in {archive}\n"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
