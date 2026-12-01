from __future__ import annotations

import re
import sys
from dataclasses import dataclass
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
DESCRIPTION_PATH = REPO_ROOT / "crates/unitas-runtime/src/abi_jobs.rs"
TARGET_PATH = REPO_ROOT / "bridge/Unitas.Bridge/RuntimeInteropJobs.cs"
SYMBOL_PREFIX = "unitas_runtime_jobs_"
BEGIN_MARKER = "        // BEGIN GENERATED: tools/emit_bindings.py"
END_MARKER = "        // END GENERATED: tools/emit_bindings.py"
INDENT = "        "
LINE_LIMIT = 100
USAGE = "usage: emit_bindings.py [--check]\n"

FN_RE = re.compile(r'pub\s+extern\s+"C"\s+fn\s+(?P<name>\w+)\s*\(')
RETURN_RE = re.compile(r"\s*->\s*(?P<ret>[A-Za-z_][A-Za-z0-9_:]*)")

CS_TYPES = {
    "u8": "byte",
    "u16": "ushort",
    "u32": "uint",
    "u64": "ulong",
    "i8": "sbyte",
    "i16": "short",
    "i32": "int",
    "i64": "long",
    "f32": "float",
    "f64": "double",
    "usize": "UIntPtr",
    "isize": "IntPtr",
    "*mut c_void": "IntPtr",
    "*const c_void": "IntPtr",
}

FUNCTION_POINTER_PREFIX = 'extern "C" fn('


@dataclass(frozen=True)
class RustFn:
    name: str
    params: tuple[tuple[str, str], ...]
    ret: str | None


def _balanced(text: str, open_index: int) -> tuple[str, int]:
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


def _split_params(text: str) -> list[str]:
    parts: list[str] = []
    depth = 0
    start = 0
    for index, char in enumerate(text):
        if char in "([":
            depth += 1
        elif char in ")]":
            depth -= 1
        elif char == "," and depth == 0:
            parts.append(text[start:index])
            start = index + 1
    parts.append(text[start:])
    return [part.strip() for part in parts if part.strip()]


def parse_description(path: Path) -> list[RustFn]:
    text = path.read_text(encoding="utf-8")
    functions: list[RustFn] = []
    for match in FN_RE.finditer(text):
        name = match.group("name")
        if not name.startswith(SYMBOL_PREFIX):
            continue
        params_text, after = _balanced(text, match.end() - 1)
        ret_match = RETURN_RE.match(text[after:])
        params: list[tuple[str, str]] = []
        for param in _split_params(params_text):
            if ":" not in param:
                message = f"unparsable parameter in {name}: {param}"
                raise ValueError(message)
            param_name, param_type = param.split(":", 1)
            params.append((param_name.strip(), " ".join(param_type.split())))
        functions.append(
            RustFn(
                name=name,
                params=tuple(params),
                ret=ret_match.group("ret") if ret_match else None,
            )
        )
    return functions


def cs_type(rust_type: str) -> str:
    normalized = " ".join(rust_type.split())
    if normalized.startswith(FUNCTION_POINTER_PREFIX):
        return "IntPtr"
    mapped = CS_TYPES.get(normalized)
    if mapped is None:
        message = f"unsupported Rust type in jobs description: {normalized}"
        raise ValueError(message)
    return mapped


def render_import(fn: RustFn) -> str:
    ret = "void" if fn.ret is None else cs_type(fn.ret)
    params = [(name, cs_type(rust_type)) for name, rust_type in fn.params]
    attribute = f"{INDENT}[DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl)]"
    single = (
        f"{INDENT}public static extern {ret} {fn.name}("
        + ", ".join(f"{managed} {name}" for name, managed in params)
        + ");"
    )
    if len(single) <= LINE_LIMIT:
        return f"{attribute}\n{single}"
    body = ",\n".join(f"{INDENT}    {managed} {name}" for name, managed in params)
    return f"{attribute}\n{INDENT}public static extern {ret} {fn.name}(\n{body});"


def render_imports(functions: list[RustFn]) -> str:
    return "\n\n".join(render_import(fn) for fn in functions)


def replace_generated_region(text: str, block: str) -> str:
    begin = text.find(BEGIN_MARKER)
    end = text.find(END_MARKER)
    if begin < 0 or end < 0:
        message = "generated region markers are missing from the interop file"
        raise ValueError(message)
    head = text[: begin + len(BEGIN_MARKER)]
    return f"{head}\n{block}\n{text[end:]}"


def render_target(
    description: Path = DESCRIPTION_PATH,
    target: Path = TARGET_PATH,
) -> str:
    block = render_imports(parse_description(description))
    return replace_generated_region(target.read_text(encoding="utf-8"), block)


def check_target(description: Path, target: Path) -> int:
    block = render_imports(parse_description(description))
    current = target.read_text(encoding="utf-8")
    if replace_generated_region(current, block) == current:
        return 0
    sys.stderr.write(
        "emit_bindings: generated region is stale; run python3 tools/emit_bindings.py\n"
    )
    return 1


def main(argv: list[str]) -> int:
    args = argv[1:]
    if any(arg != "--check" for arg in args):
        sys.stderr.write(USAGE)
        return 2
    if "--check" in args:
        return check_target(DESCRIPTION_PATH, TARGET_PATH)
    updated = render_target()
    current = TARGET_PATH.read_text(encoding="utf-8")
    if updated != current:
        TARGET_PATH.write_text(updated, encoding="utf-8")
        sys.stdout.write(f"emit_bindings: refreshed {TARGET_PATH}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
