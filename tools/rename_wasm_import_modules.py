from __future__ import annotations

import sys
from pathlib import Path

from tools.gen_wasm_import_stubs import (
    STUB_IMPORT_MODULE_PREFIX,
    WASM_IMPORT_SECTION,
    skip_import_descriptor,
)
from tools.strip_wasm_link_features import read_leb, write_leb

REPLACEMENT_MODULE = b"env"
WASM_HEADER_LEN = 8
ARGV_COUNT = 2
USAGE_EXIT = 2


def rename_import_modules(wasm_bytes: bytes) -> tuple[bytes, int]:
    if wasm_bytes[:4] != b"\0asm":
        return wasm_bytes, 0
    out = bytearray(wasm_bytes[:WASM_HEADER_LEN])
    pos = WASM_HEADER_LEN
    renamed = 0
    while pos < len(wasm_bytes):
        section_id = wasm_bytes[pos]
        pos += 1
        size, pos = read_leb(wasm_bytes, pos)
        payload = wasm_bytes[pos : pos + size]
        pos += size
        if section_id != WASM_IMPORT_SECTION:
            out.append(section_id)
            out += write_leb(size)
            out += payload
            continue
        cursor = 0
        count, cursor = read_leb(payload, cursor)
        body = bytearray(write_leb(count))
        for _ in range(count):
            module_len, cursor = read_leb(payload, cursor)
            module = payload[cursor : cursor + module_len]
            cursor += module_len
            name_len, cursor = read_leb(payload, cursor)
            name = payload[cursor : cursor + name_len]
            cursor += name_len
            descriptor_start = cursor
            cursor = skip_import_descriptor(payload[cursor], payload, cursor + 1)
            if module.startswith(STUB_IMPORT_MODULE_PREFIX):
                module = REPLACEMENT_MODULE
                renamed += 1
            body += write_leb(len(module)) + module
            body += write_leb(len(name)) + name
            body += payload[descriptor_start:cursor]
        out.append(section_id)
        out += write_leb(len(body))
        out += body
    return bytes(out), renamed


def main(argv: list[str]) -> int:
    if len(argv) != ARGV_COUNT:
        sys.stderr.write("usage: rename_wasm_import_modules.py <module.wasm>\n")
        return USAGE_EXIT
    wasm_path = Path(argv[1])
    if not wasm_path.is_file():
        sys.stderr.write(f"rename_wasm_import_modules: no such file: {wasm_path}\n")
        return 1
    rewritten, renamed = rename_import_modules(wasm_path.read_bytes())
    if renamed:
        wasm_path.write_bytes(rewritten)
    sys.stdout.write(
        f"rename_wasm_import_modules: rewrote {renamed} imports to "
        f"{REPLACEMENT_MODULE.decode()} in {wasm_path}\n"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
