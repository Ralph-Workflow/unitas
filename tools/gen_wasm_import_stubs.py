from __future__ import annotations

import re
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
HASH_SUFFIX = re.compile(r"^(.+)_([0-9a-f]{16})$")
AUDIO_MARKER = b"createScriptProcessor"
PLAIN_NEW = re.compile(r"^__wbg_new_[0-9a-f]{16}$")
AUDIO_STEMS = frozenset(
    {
        "__wbg_addEventListener",
        "__wbg_close",
        "__wbg_connect",
        "__wbg_copyToChannel",
        "__wbg_createBuffer",
        "__wbg_createScriptProcessor",
        "__wbg_currentTime",
        "__wbg_decodeAudioData",
        "__wbg_destination",
        "__wbg_disconnect",
        "__wbg_instanceof_AudioBuffer",
        "__wbg_instanceof_AudioContext",
        "__wbg_instanceof_AudioDestinationNode",
        "__wbg_instanceof_AudioNode",
        "__wbg_instanceof_AudioProcessingEvent",
        "__wbg_instanceof_BaseAudioContext",
        "__wbg_instanceof_EventTarget",
        "__wbg_instanceof_ScriptProcessorNode",
        "__wbg_instanceof_Window",
        "__wbg_numberOfInputs",
        "__wbg_numberOfOutputs",
        "__wbg_onaudioprocess",
        "__wbg_outputBuffer",
        "__wbg_removeEventListener",
        "__wbg_resume",
        "__wbg_sampleRate",
        "__wbg_set_onaudioprocess",
        "__wbg_set_onstatechange",
        "__wbg_state",
        "__wbg_static_accessor_WINDOW",
        "__wbg_suspend",
        "__wbg_window",
    }
)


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


def collect_audio_context_news(wasm_bytes: bytes) -> set[str]:
    if AUDIO_MARKER not in wasm_bytes:
        return set()
    names = collect_stub_names(wasm_bytes)
    return {name for name in names if PLAIN_NEW.fullmatch(name)}


def import_stem(name: str) -> str:
    match = HASH_SUFFIX.fullmatch(name)
    if match is None:
        return name
    return match.group(1)


def is_audio_import(name: str, audio_news: set[str]) -> bool:
    if name in audio_news:
        return True
    stem = import_stem(name)
    if stem in AUDIO_STEMS:
        return True
    return stem.startswith("__wbg_instanceof_Audio")


def render_audio_body(name: str) -> str:
    stem = import_stem(name)
    return (
        f"  {name}: function () {{"
        f" return (typeof globalThis.__unitasAudioWbg === 'object' &&"
        f" globalThis.__unitasAudioWbg !== null)"
        f" ? globalThis.__unitasAudioWbg.invoke({stem!r}, arguments) : 0; }},"
    )


def render_stub_body(name: str) -> str:
    return f"  {name}: function () {{ return 0; }},"


def render_js(names: list[str], audio_news: set[str] | None = None) -> str:
    news = audio_news if audio_news is not None else set()
    unique = sorted(set(names))
    lines = [
        "mergeInto(LibraryManager.library, {",
    ]
    for name in unique:
        if is_audio_import(name, news):
            lines.append(render_audio_body(name))
        else:
            lines.append(render_stub_body(name))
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
    audio_news: set[str] = set()
    with tempfile.TemporaryDirectory() as tmp:
        subprocess.run([find_llvm_ar(), "x", str(archive)], cwd=tmp, check=True)
        for obj in sorted(Path(tmp).iterdir()):
            payload = obj.read_bytes()
            names.extend(collect_stub_names(payload))
            audio_news.update(collect_audio_context_news(payload))
    unique = set(names)
    audio_count = sum(1 for name in unique if is_audio_import(name, audio_news))
    out_path.write_text(render_js(names, audio_news))
    sys.stdout.write(
        f"gen_wasm_import_stubs: wrote {len(unique)} imports "
        f"({audio_count} audio-real, {len(unique) - audio_count} stubbed) to {out_path}\n"
    )
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
