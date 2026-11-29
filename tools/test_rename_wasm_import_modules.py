from __future__ import annotations

from tools.rename_wasm_import_modules import rename_import_modules
from tools.strip_wasm_link_features import write_leb
from tools.test_gen_wasm_import_stubs import import_entry, wasm_with_imports


def test_wbindgen_modules_become_env_and_other_imports_survive() -> None:
    custom = bytes([0]) + write_leb(4) + b"name"
    wasm = (
        wasm_with_imports(
            [
                import_entry(b"__wbindgen_placeholder__", b"__wbg_set_usage_abc"),
                import_entry(b"__wbindgen_externref_xform__", b"__wbindgen_externref_statics_end"),
                import_entry(b"env", b"emscripten_notify_memory_growth"),
            ]
        )
        + custom
    )
    rewritten, renamed = rename_import_modules(wasm)
    wbindgen_imports = 2
    env_imports = 3
    assert renamed == wbindgen_imports
    assert b"__wbindgen_placeholder__" not in rewritten
    assert b"__wbindgen_externref_xform__" not in rewritten
    assert rewritten.count(b"env") == env_imports
    assert b"emscripten_notify_memory_growth" in rewritten
    assert rewritten.endswith(custom)


def test_non_wasm_input_is_returned_unchanged() -> None:
    rewritten, renamed = rename_import_modules(b"not wasm")
    assert (rewritten, renamed) == (b"not wasm", 0)
