from __future__ import annotations

from tools.gen_wasm_import_stubs import collect_stub_names, render_js
from tools.strip_wasm_link_features import write_leb


def name_field(text: bytes) -> bytes:
    return write_leb(len(text)) + text


def import_entry(module: bytes, name: bytes) -> bytes:
    return name_field(module) + name_field(name) + bytes([0]) + write_leb(0)


def wasm_with_imports(entries: list[bytes]) -> bytes:
    payload = write_leb(len(entries)) + b"".join(entries)
    return b"\0asm" + bytes([1, 0, 0, 0]) + bytes([2]) + write_leb(len(payload)) + payload


def test_collect_stub_names_keeps_only_wbindgen_function_imports() -> None:
    wasm = wasm_with_imports(
        [
            import_entry(b"__wbindgen_placeholder__", b"__wbg_set_usage_abc"),
            import_entry(b"__wbindgen_externref_xform__", b"__wbindgen_externref_statics_end"),
            import_entry(b"env", b"emscripten_notify_memory_growth"),
        ]
    )
    assert collect_stub_names(wasm) == [
        "__wbg_set_usage_abc",
        "__wbindgen_externref_statics_end",
    ]


def test_collect_stub_names_ignores_non_wasm_and_import_free_objects() -> None:
    assert collect_stub_names(b"not wasm at all") == []
    assert collect_stub_names(b"\0asm" + bytes([1, 0, 0, 0])) == []


def test_render_js_emits_sorted_deduplicated_merge() -> None:
    js = render_js(["__wbg_b", "__wbg_a", "__wbg_b"])
    assert js == (
        "mergeInto(LibraryManager.library, {\n"
        "  __wbg_a: function () { return 0; },\n"
        "  __wbg_b: function () { return 0; },\n"
        "});\n"
    )
