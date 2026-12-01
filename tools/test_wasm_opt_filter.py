from __future__ import annotations

from typing import TYPE_CHECKING
from unittest import mock

from tools import verify_web, wasm_opt_filter

if TYPE_CHECKING:
    from pathlib import Path

DROP_FLAGS = (
    "--enable-bulk-memory-opt",
    "--enable-call-indirect-overlong",
)


def test_filter_args_drops_codegen_hint_enable_flags() -> None:
    argv = [
        "-O2",
        "--enable-bulk-memory",
        "--enable-bulk-memory-opt",
        "--enable-call-indirect-overlong",
        "--enable-sign-ext",
        "in.wasm",
        "-o",
        "out.wasm",
    ]

    filtered = wasm_opt_filter.filter_args(argv)

    assert filtered == [
        "-O2",
        "--enable-bulk-memory",
        "--enable-sign-ext",
        "in.wasm",
        "-o",
        "out.wasm",
    ]
    for flag in DROP_FLAGS:
        assert flag not in filtered


def test_prepare_binaryen_compat_wraps_only_wasm_opt(tmp_path: Path) -> None:
    real_bin = tmp_path / "real" / "bin"
    real_bin.mkdir(parents=True)
    (real_bin / "wasm-opt").write_text("real-opt\n", encoding="utf-8")
    (real_bin / "wasm-emscripten-finalize").write_text("finalize\n", encoding="utf-8")
    wrapper = tmp_path / "wasm_opt_filter.py"
    wrapper.write_text("#!/usr/bin/env python3\n", encoding="utf-8")
    compat_root = tmp_path / "compat"

    prepared = wasm_opt_filter.prepare_binaryen_compat(compat_root, real_bin, wrapper)

    compat_bin = prepared / "bin"
    wasm_opt = compat_bin / "wasm-opt"
    finalize = compat_bin / "wasm-emscripten-finalize"
    assert prepared == compat_root.resolve()
    assert wasm_opt.is_symlink()
    assert wasm_opt.resolve() == wrapper.resolve()
    assert finalize.is_symlink()
    assert finalize.resolve() == (real_bin / "wasm-emscripten-finalize").resolve()


def test_emscripten_build_env_points_emcc_at_the_compat_binaryen_root(
    tmp_path: Path,
) -> None:
    real_bin = tmp_path / "bin-inner" / "bin"
    real_bin.mkdir(parents=True)
    (real_bin / "wasm-opt").write_text("real\n", encoding="utf-8")
    (real_bin / "wasm-emscripten-finalize").write_text("fin\n", encoding="utf-8")
    compat_root = tmp_path / "binaryen-compat"
    wrapper = tmp_path / "wasm_opt_filter.py"
    wrapper.write_text("#!/usr/bin/env python3\n", encoding="utf-8")

    with (
        mock.patch.object(verify_web, "BINARYEN_REAL_BIN", real_bin),
        mock.patch.object(verify_web, "BINARYEN_COMPAT_ROOT", compat_root),
        mock.patch.object(verify_web, "WASM_OPT_FILTER", wrapper),
    ):
        env = verify_web.emscripten_build_env()

    assert env["EM_BINARYEN_ROOT"] == str(compat_root.resolve())
    assert env[wasm_opt_filter.REAL_WASM_OPT_ENV] == str(real_bin / "wasm-opt")
    assert (compat_root / "bin" / "wasm-opt").resolve() == wrapper.resolve()
