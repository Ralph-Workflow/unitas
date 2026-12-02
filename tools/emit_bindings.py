from __future__ import annotations

import re
import sys
from dataclasses import dataclass, field
from pathlib import Path
from typing import TYPE_CHECKING

if TYPE_CHECKING:
    from collections.abc import Mapping

REPO_ROOT = Path(__file__).resolve().parent.parent
BRIDGE = REPO_ROOT / "bridge/Unitas.Bridge"
JOBS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_jobs.rs"
JOBS_TARGET = BRIDGE / "RuntimeInteropJobs.cs"
ABI_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi.rs"
LOCALIZATION_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_localization.rs"
AUDIO_ANALYSIS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_audio_analysis.rs"
UI_EVENTS_SOURCE = REPO_ROOT / "crates/unitas-runtime/src/abi_ui_events.rs"

BEGIN_MARKER = "        // BEGIN GENERATED: tools/emit_bindings.py"
END_MARKER = "        // END GENERATED: tools/emit_bindings.py"
INDENT = "        "
LINE_LIMIT = 100
DECLARATION_LINE_LIMIT = 160
USAGE = "usage: emit_bindings.py [--check] [--only TARGET]\n"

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
    "*mut f32": "IntPtr",
    "*const f32": "IntPtr",
}

FUNCTION_POINTER_PREFIX = 'extern "C" fn('

NO_MANAGED_DECLARATION = "no managed declaration: the native export is not surfaced to managed code"


@dataclass(frozen=True)
class RustFn:
    name: str
    params: tuple[tuple[str, str], ...]
    ret: str | None


@dataclass(frozen=True)
class ExportMeta:
    name: str | None = None
    accessibility: str = "public"
    entry_point: str | None = None
    comment: str | None = None
    params: Mapping[str, str] = field(default_factory=dict)
    types: Mapping[str, str] = field(default_factory=dict)
    skip: str | None = None


@dataclass(frozen=True)
class TargetPair:
    source: Path
    target: Path
    label: str = ""
    exports: tuple[str, ...] = ()
    prefix: str = ""
    indent: str = INDENT
    line_limit: int = LINE_LIMIT
    params: Mapping[str, str] = field(default_factory=dict)
    metadata: Mapping[str, ExportMeta] = field(default_factory=dict)

    @property
    def begin_marker(self) -> str:
        return f"{self.indent}// BEGIN GENERATED: tools/emit_bindings.py{self._label}"

    @property
    def end_marker(self) -> str:
        return f"{self.indent}// END GENERATED: tools/emit_bindings.py{self._label}"

    @property
    def _label(self) -> str:
        return f" {self.label}" if self.label else ""


@dataclass(frozen=True)
class SkippedExport:
    name: str
    signature: str
    reason: str


JOBS_PAIR = TargetPair(
    source=JOBS_SOURCE,
    target=JOBS_TARGET,
    prefix="unitas_runtime_jobs_",
)

ABI_CORE_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.cs",
    label="abi-core",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_new",
        "unitas_runtime_path_buffer",
        "unitas_runtime_load_scene",
        "unitas_runtime_load_cooked_scene_file",
        "unitas_runtime_load_cooked_scene_bytes",
        "unitas_runtime_load_scene_bytes",
        "unitas_runtime_load_scene_mode",
        "unitas_runtime_load_cooked_scene_bytes_mode",
        "unitas_runtime_root_count",
        "unitas_runtime_set_callbacks",
        "unitas_runtime_set_script_batch_dispatch",
        "unitas_runtime_tick",
        "unitas_runtime_destroy",
        "unitas_runtime_error_message",
        "unitas_runtime_fixed_timestep",
        "unitas_runtime_set_time_scale",
        "unitas_runtime_set_fixed_timestep",
        "unitas_runtime_time_scale",
        "unitas_runtime_set_maximum_delta_time",
        "unitas_runtime_maximum_delta_time",
    ),
    metadata={
        "unitas_runtime_new": ExportMeta(
            name="unitas_runtime_new_native",
            accessibility="private",
            entry_point="unitas_runtime_new",
        ),
        "unitas_runtime_path_buffer": ExportMeta(types={"return": "IntPtr"}),
        "unitas_runtime_load_scene": ExportMeta(skip=NO_MANAGED_DECLARATION),
        "unitas_runtime_load_cooked_scene_file": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_load_cooked_scene_bytes": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_load_scene_bytes": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_load_scene_mode": ExportMeta(skip=NO_MANAGED_DECLARATION),
        "unitas_runtime_load_cooked_scene_bytes_mode": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_set_callbacks": ExportMeta(
            skip="callback parameter: the managed signature takes the callback delegate table",
        ),
        "unitas_runtime_set_script_batch_dispatch": ExportMeta(
            skip="callback parameter: the managed signature takes a batch dispatch delegate",
        ),
        "unitas_runtime_tick": ExportMeta(
            comment=(
                "deltaSeconds is the unscaled wall delta; the runtime applies its own time scale."
            ),
        ),
        "unitas_runtime_destroy": ExportMeta(
            name="unitas_runtime_destroy_native",
            accessibility="private",
            entry_point="unitas_runtime_destroy",
        ),
        "unitas_runtime_error_message": ExportMeta(types={"return": "IntPtr"}),
        "unitas_runtime_set_fixed_timestep": ExportMeta(skip=NO_MANAGED_DECLARATION),
    },
)

ABI_SCENE_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.Scene.cs",
    label="abi-scene",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_load_cooked_scene_file_mode",
        "unitas_runtime_unload_scene",
        "unitas_runtime_scene_count",
        "unitas_runtime_scene_name",
        "unitas_runtime_set_active_scene",
        "unitas_runtime_active_scene_index",
        "unitas_runtime_dont_destroy_on_load",
    ),
    metadata={
        "unitas_runtime_load_cooked_scene_file_mode": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_unload_scene": ExportMeta(types={"address": "IntPtr"}),
    },
)

ABI_OBJECTS_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.Objects.cs",
    label="abi-objects",
    line_limit=DECLARATION_LINE_LIMIT,
    exports=(
        "unitas_runtime_object_create",
        "unitas_runtime_object_attach_script",
        "unitas_runtime_object_set_transform",
        "unitas_runtime_object_set_parent",
        "unitas_runtime_object_parent",
        "unitas_runtime_object_create_body",
    ),
    metadata={},
)

ABI_APP_PAIR = TargetPair(
    source=ABI_SOURCE,
    target=BRIDGE / "RuntimeInterop.App.cs",
    label="abi-app",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_company_name",
        "unitas_runtime_product_name",
        "unitas_runtime_project_version",
    ),
    metadata={},
)

ABI_JOBS_APP_PAIR = TargetPair(
    source=JOBS_SOURCE,
    target=BRIDGE / "RuntimeInterop.App.cs",
    label="abi-jobs-app",
    line_limit=DECLARATION_LINE_LIMIT,
    params={"handle": "runtime"},
    exports=(
        "unitas_runtime_script_index_build",
        "unitas_runtime_resources_scan",
    ),
    metadata={
        "unitas_runtime_script_index_build": ExportMeta(types={"address": "IntPtr"}),
        "unitas_runtime_resources_scan": ExportMeta(types={"address": "IntPtr"}),
    },
)

LOCALIZATION_PAIR = TargetPair(
    source=LOCALIZATION_SOURCE,
    target=BRIDGE / "RuntimeInterop.Localization.cs",
    prefix="unitas_runtime_localization_",
)

AUDIO_ANALYSIS_PAIR = TargetPair(
    source=AUDIO_ANALYSIS_SOURCE,
    target=BRIDGE / "RuntimeInterop.AudioAnalysis.cs",
    prefix="unitas_runtime_audio_analysis_",
)

UI_EVENTS_PAIR = TargetPair(
    source=UI_EVENTS_SOURCE,
    target=BRIDGE / "RuntimeInterop.UiEvents.cs",
    prefix="unitas_runtime_ui_events_",
)

PAIRS = (
    JOBS_PAIR,
    ABI_CORE_PAIR,
    ABI_SCENE_PAIR,
    ABI_OBJECTS_PAIR,
    ABI_APP_PAIR,
    ABI_JOBS_APP_PAIR,
    LOCALIZATION_PAIR,
    AUDIO_ANALYSIS_PAIR,
    UI_EVENTS_PAIR,
)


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


def parse_description(path: Path, prefix: str = "") -> list[RustFn]:
    text = path.read_text(encoding="utf-8")
    functions: list[RustFn] = []
    for match in FN_RE.finditer(text):
        name = match.group("name")
        if prefix and not name.startswith(prefix):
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


def pair_functions(pair: TargetPair, functions: list[RustFn]) -> list[RustFn]:
    if pair.exports:
        by_name = {fn.name: fn for fn in functions}
        missing = [name for name in pair.exports if name not in by_name]
        if missing:
            message = f"{pair.source.name} has no export named {', '.join(missing)}"
            raise ValueError(message)
        return [by_name[name] for name in pair.exports]
    return [fn for fn in functions if fn.name.startswith(pair.prefix)]


def present_pairs(pairs: tuple[TargetPair, ...] = PAIRS) -> tuple[TargetPair, ...]:
    return tuple(pair for pair in pairs if pair.source.exists())


def cs_type(rust_type: str, override: str | None = None) -> str:
    if override is not None:
        return override
    normalized = " ".join(rust_type.split())
    if normalized.startswith(FUNCTION_POINTER_PREFIX):
        return "IntPtr"
    mapped = CS_TYPES.get(normalized)
    if mapped is None:
        message = f"unsupported Rust type: {normalized}"
        raise ValueError(message)
    return mapped


def managed_param_name(rust_name: str) -> str:
    head, *rest = rust_name.split("_")
    return head + "".join(part[:1].upper() + part[1:] for part in rest)


def render_import(fn: RustFn, meta: ExportMeta, pair: TargetPair) -> str:
    indent = pair.indent
    ret = "void" if fn.ret is None else cs_type(fn.ret, meta.types.get("return"))
    params = [
        (
            meta.params.get(rust_name)
            or pair.params.get(rust_name)
            or managed_param_name(rust_name),
            cs_type(rust_type, meta.types.get(rust_name)),
        )
        for rust_name, rust_type in fn.params
    ]
    attribute = f"{indent}[DllImport(LibraryName, CallingConvention = CallingConvention.Cdecl"
    if meta.entry_point:
        attribute += f', EntryPoint = "{meta.entry_point}"'
    attribute += ")]"
    if meta.comment:
        attribute = f"{indent}// {meta.comment}\n{attribute}"
    name = meta.name or fn.name
    declaration = (
        f"{indent}{meta.accessibility} static extern {ret} {name}("
        + ", ".join(f"{managed} {param}" for param, managed in params)
        + ");"
    )
    if len(declaration) <= pair.line_limit:
        return f"{attribute}\n{declaration}"
    body = ",\n".join(f"{indent}    {managed} {param}" for param, managed in params)
    return f"{attribute}\n{indent}{meta.accessibility} static extern {ret} {name}(\n{body});"


def render_pair_block(pair: TargetPair, functions: list[RustFn] | None = None) -> str:
    if functions is None:
        functions = parse_description(pair.source)
    blocks = []
    for fn in pair_functions(pair, functions):
        meta = pair.metadata.get(fn.name, ExportMeta())
        if meta.skip is not None:
            continue
        blocks.append(render_import(fn, meta, pair))
    return "\n\n".join(blocks)


def rust_signature(fn: RustFn) -> str:
    params = ", ".join(f"{name}: {rust_type}" for name, rust_type in fn.params)
    ret = "" if fn.ret is None else f" -> {fn.ret}"
    return f"{fn.name}({params}){ret}"


def generated_exports(pairs: tuple[TargetPair, ...] = PAIRS) -> set[str]:
    names: set[str] = set()
    for pair in present_pairs(pairs):
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is None:
                names.add(fn.name)
    return names


def skip_inventory(pairs: tuple[TargetPair, ...] = PAIRS) -> list[SkippedExport]:
    entries: list[SkippedExport] = []
    for pair in present_pairs(pairs):
        for fn in pair_functions(pair, parse_description(pair.source)):
            meta = pair.metadata.get(fn.name, ExportMeta())
            if meta.skip is None:
                continue
            entries.append(SkippedExport(fn.name, rust_signature(fn), meta.skip))
    return entries


def replace_generated_region(
    text: str,
    block: str,
    begin: str = BEGIN_MARKER,
    end: str = END_MARKER,
) -> str:
    begin_index = text.find(begin)
    end_index = text.find(end)
    if begin_index < 0 or end_index < 0:
        message = "generated region markers are missing from the interop file"
        raise ValueError(message)
    head = text[: begin_index + len(begin)]
    return f"{head}\n{block}\n{text[end_index:]}"


def render_targets(pairs: tuple[TargetPair, ...] = PAIRS) -> dict[Path, str]:
    rendered: dict[Path, str] = {}
    for pair in present_pairs(pairs):
        current = rendered.get(pair.target)
        if current is None:
            current = pair.target.read_text(encoding="utf-8")
        block = render_pair_block(pair)
        rendered[pair.target] = replace_generated_region(
            current, block, pair.begin_marker, pair.end_marker
        )
    return rendered


def check_target(pair: TargetPair) -> int:
    if not pair.source.exists():
        return 0
    current = pair.target.read_text(encoding="utf-8")
    if (
        replace_generated_region(
            current, render_pair_block(pair), pair.begin_marker, pair.end_marker
        )
        == current
    ):
        return 0
    sys.stderr.write(
        f"emit_bindings: generated region is stale in {pair.target}; "
        "run python3 tools/emit_bindings.py\n"
    )
    return 1


def select_pairs(only: str | None, pairs: tuple[TargetPair, ...] = PAIRS) -> tuple[TargetPair, ...]:
    if only is None:
        return pairs
    selected = tuple(pair for pair in pairs if pair.target.name == only)
    if not selected:
        sys.stderr.write(f"emit_bindings: no generated target named {only}\n")
        return ()
    return selected


def main(argv: list[str]) -> int:
    args = argv[1:]
    only = None
    check = False
    index = 0
    while index < len(args):
        arg = args[index]
        if arg == "--check":
            check = True
        elif arg == "--only":
            index += 1
            if index >= len(args):
                sys.stderr.write(USAGE)
                return 2
            only = args[index]
        else:
            sys.stderr.write(USAGE)
            return 2
        index += 1
    pairs = select_pairs(only)
    if only is not None and not pairs:
        return 2
    if check:
        return max(check_target(pair) for pair in pairs)
    for target, text in render_targets(pairs).items():
        if text != target.read_text(encoding="utf-8"):
            target.write_text(text, encoding="utf-8")
            sys.stdout.write(f"emit_bindings: refreshed {target}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv))
