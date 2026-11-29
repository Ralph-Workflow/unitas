from __future__ import annotations

import subprocess
import sys
import tempfile
from pathlib import Path

from tools.strip_wasm_link_features import find_llvm_ar, read_leb

WASM_IMPORT_SECTION = 2
WASM_FUNC_IMPORT = 0
WASM_TABLE_IMPORT = 1
WASM_MEMORY_IMPORT = 2
WASM_GLOBAL_IMPORT = 3
LIMITS_FLAG_HAS_MAX = 1
STUB_IMPORT_MODULE_PREFIX = b"__wbindgen"
ARGV_COUNT = 3
USAGE_EXIT = 2


def skip_import_descriptor(kind: int, payload: bytes, cursor: int) -> int:
    if kind == WASM_FUNC_IMPORT:
        _, cursor = read_leb(payload, cursor)
    elif kind == WASM_TABLE_IMPORT:
        cursor += 1
        flags = payload[cursor]
        cursor += 1
        _, cursor = read_leb(payload, cursor)
        if flags & LIMITS_FLAG_HAS_MAX:
            _, cursor = read_leb(payload, cursor)
    elif kind == WASM_MEMORY_IMPORT:
        flags = payload[cursor]
        cursor += 1
        _, cursor = read_leb(payload, cursor)
        if flags & LIMITS_FLAG_HAS_MAX:
            _, cursor = read_leb(payload, cursor)
    elif kind == WASM_GLOBAL_IMPORT:
        cursor += 2
    return cursor


def collect_stub_names(wasm_bytes: bytes) -> list[str]:
    if wasm_bytes[:4] != b"\0asm":
        return []
    names: list[str] = []
    pos = 8
    while pos < len(wasm_bytes):
        section_id = wasm_bytes[pos]
        pos += 1
        size, pos = read_leb(wasm_bytes, pos)
        payload = wasm_bytes[pos : pos + size]
        pos += size
        if section_id != WASM_IMPORT_SECTION:
            continue
        cursor = 0
        count, cursor = read_leb(payload, cursor)
        for _ in range(count):
            module_len, cursor = read_leb(payload, cursor)
            module = payload[cursor : cursor + module_len]
            cursor += module_len
            name_len, cursor = read_leb(payload, cursor)
            name = payload[cursor : cursor + name_len]
            cursor += name_len
            kind = payload[cursor]
            cursor = skip_import_descriptor(kind, payload, cursor + 1)
            if module.startswith(STUB_IMPORT_MODULE_PREFIX):
                names.append(name.decode())
        break
    return names


def render_js(names: list[str]) -> str:
    lines = ["mergeInto(LibraryManager.library, {"]
    lines += [f"  {name}: function () {{ return 0; }}," for name in sorted(set(names))]
    lines.append("});")
    return "\n".join(lines) + "\n"


def main(argv: list[str]) -> int:
    if len(argv) != ARGV_COUNT:
        sys.stderr.write("usage: gen_wasm_import_stubs.py <staticlib.a> <out.js>\n")
        return USAGE_EXIT
    archive = Path(argv[1]).resolve()
    out_path = Path(argv[2])
    if not archive.is_file():
        sys.stderr.write(f"gen_wasm_import_stubs: no such archive: {archive}\n")
        return 1
    names: list[str] = []
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([find_llvm_ar(), "x", str(archive)], cwd=tmp, check=True)
        for obj in sorted(Path(tmp).iterdir()):
            names.extend(collect_stub_names(obj.read_bytes()))
    out_path.write_text(render_js(names))
    sys.stdout.write(f"gen_wasm_import_stubs: wrote {len(set(names))} stubs to {out_path}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
