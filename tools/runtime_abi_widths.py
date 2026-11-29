"""Check that C# P/Invoke declarations and Rust exports agree on ABI widths.

The managed bridge declares ``unitas_runtime_*`` entry points with
``[DllImport]``; the native side exports them from ``crates/unitas-runtime``.
A width disagreement (for example C# ``IntPtr`` against Rust ``u64``) is
invisible on 64-bit hosts but traps on wasm32 with a ``call_indirect``
signature mismatch. This module parses both sides and reports every
position whose width class disagrees so the mismatch fails at gate time
instead of in the browser.

Limitation: delegate/fn-pointer parameters are compared only by position,
not by their inner signatures; the lane's boot exercises those.
"""

from __future__ import annotations

import re
from dataclasses import dataclass
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from pathlib import Path

_TWO = 2

# Width classes: "PTR" is pointer-width (usize on the Rust side, IntPtr on
# the C# side); integers are byte widths. Types outside this map are skipped
# per position (delegates, raw buffers with unknown marshalling, bool).
CS_WIDTHS = {
    "IntPtr": "PTR",
    "UIntPtr": "PTR",
    "ulong": "8",
    "long": "8",
    "uint": "4",
    "int": "4",
    "ushort": "2",
    "short": "2",
    "byte": "1",
    "sbyte": "1",
    "double": "8",
    "float": "4",
}

RS_WIDTHS = {
    "usize": "PTR",
    "isize": "PTR",
    "u64": "8",
    "i64": "8",
    "u32": "4",
    "i32": "4",
    "u16": "2",
    "i16": "2",
    "u8": "1",
    "i8": "1",
    "f64": "8",
    "f32": "4",
}

EXTERN_RE = re.compile(
    r"\[DllImport\((?P<attr>[^\]]*)\)\]"
    r"(?:\s*\[[^\]]*\])*"
    r"\s*public\s+static\s+extern\s+(?P<ret>[\w\.\[\]\*]+)\s+(?P<name>\w+)\s*"
    r"\((?P<params>.*?)\)\s*;",
    re.DOTALL,
)
ENTRY_POINT_RE = re.compile(r'EntryPoint\s*=\s*"([^"]+)"')
RUST_FN_RE = re.compile(r'pub\s+extern\s+"C"\s+fn\s+(?P<name>\w+)\s*\(')


@dataclass(frozen=True)
class Signature:
    """Width classes for one entry point: return plus each parameter."""

    ret: str | None
    params: tuple[str | None, ...]


def _split_top_level(text: str) -> list[str]:
    parts: list[str] = []
    depth = 0
    start = 0
    for index, char in enumerate(text):
        if char in "([<":
            depth += 1
        elif (char == ">" and (index == 0 or text[index - 1] != "-")) or char in ")]":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(text[start:index])
            start = index + 1
    parts.append(text[start:])
    return [part.strip() for part in parts if part.strip()]


def _cs_width(type_name: str) -> str | None:
    cleaned = type_name.strip()
    for prefix in ("ref ", "out ", "in "):
        cleaned = cleaned.removeprefix(prefix)
    if cleaned.endswith("[]") or "*" in cleaned:
        return "PTR"
    return CS_WIDTHS.get(cleaned)


def _rs_width(type_name: str) -> str | None:
    cleaned = " ".join(type_name.split())
    if cleaned.startswith(("*const ", "*mut ")):
        return "PTR"
    return RS_WIDTHS.get(cleaned)


def parse_csharp_sources(paths: list[Path]) -> dict[str, Signature]:
    signatures: dict[str, Signature] = {}
    for path in paths:
        text = path.read_text(encoding="utf-8")
        for match in EXTERN_RE.finditer(text):
            entry = ENTRY_POINT_RE.search(match.group("attr"))
            name = entry.group(1) if entry else match.group("name")
            if not name.startswith("unitas_runtime"):
                continue
            params = tuple(
                _cs_width(param.rsplit(None, 1)[0]) if len(param.rsplit(None, 1)) == _TWO else None
                for param in _split_top_level(match.group("params"))
            )
            ret = match.group("ret")
            signatures[name] = Signature(
                ret=None if ret == "void" else _cs_width(ret),
                params=params,
            )
    return signatures


def _balanced_params(text: str, open_index: int) -> tuple[str, int]:
    """Return the parameter list starting at ``open_index`` and the index after its close."""
    depth = 0
    for index in range(open_index, len(text)):
        char = text[index]
        if char == "(":
            depth += 1
        elif char == ")":
            depth -= 1
            if depth == 0:
                return text[open_index + 1 : index], index + 1
    return text[open_index + 1 :], len(text)


def parse_rust_sources(paths: list[Path]) -> dict[str, Signature]:
    signatures: dict[str, Signature] = {}
    for path in paths:
        text = path.read_text(encoding="utf-8")
        for match in RUST_FN_RE.finditer(text):
            name = match.group("name")
            if not name.startswith("unitas_runtime"):
                continue
            params_text, after = _balanced_params(text, match.end() - 1)
            rest = text[after:]
            ret_match = re.match(r"\s*->\s*([^{;]+)", rest)
            ret = ret_match.group(1) if ret_match else None
            params: list[str | None] = []
            for param in _split_top_level(params_text):
                if ":" not in param:
                    params.append(None)
                    continue
                params.append(_rs_width(param.split(":", 1)[1]))
            signatures[name] = Signature(
                ret=None if ret is None else _rs_width(ret),
                params=tuple(params),
            )
    return signatures


def collect_mismatches(csharp_paths: list[Path], rust_paths: list[Path]) -> list[str]:
    """Return one line per disagreeing position; empty means agreement."""
    csharp = parse_csharp_sources(csharp_paths)
    rust = parse_rust_sources(rust_paths)
    mismatches: list[str] = []
    for name in sorted(csharp.keys() & rust.keys()):
        managed = csharp[name]
        native = rust[name]
        if managed.ret is not None and native.ret is not None and managed.ret != native.ret:
            mismatches.append(f"{name} return: C# width {managed.ret} vs Rust width {native.ret}")
        if len(managed.params) != len(native.params):
            mismatches.append(
                f"{name}: C# takes {len(managed.params)} params, Rust takes {len(native.params)}"
            )
            continue
        positions = zip(managed.params, native.params, strict=True)
        for index, (cs_width, rs_width) in enumerate(positions):
            if cs_width is not None and rs_width is not None and cs_width != rs_width:
                mismatches.append(
                    f"{name} param {index}: C# width {cs_width} vs Rust width {rs_width}"
                )
    return mismatches
