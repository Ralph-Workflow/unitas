from __future__ import annotations

from pathlib import Path

STUBS = Path(__file__).resolve().parent / "emscripten_egl_platform_stubs.js"


def test_egl_platform_stubs_forward_to_emscripten_egl1_4() -> None:
    text = STUBS.read_text(encoding="utf-8")
    assert "eglGetPlatformDisplay" in text
    assert "eglCreatePlatformWindowSurface" in text
    assert "_eglGetDisplay" in text
    assert "_eglCreateWindowSurface" in text
    assert "mergeInto(LibraryManager.library" in text
